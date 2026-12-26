//! The one door for memory that comes from elsewhere, whichever program wrote
//! it: every importer builds versions and hands them to [`Intake::take`],
//! which refuses what the space refuses, skips what is already here, passes
//! every text through the redactor and writes the rest to the log. A record in
//! another language than the space's waits for a translation instead
//! ([`translate`]).

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use super::translate;
use crate::drain::Lock;
use crate::language::{self, Language};
use crate::record::{EXCHANGE, Version};
use crate::{index::Index, log, project, redact, space, sync, time};

/// Origin of a record that came from another memory.
pub const IMPORTED: &str = "imported";
const SEGMENT_VERSIONS: usize = 1000;

/// Records that wait for a translation, oldest first.
pub type Waiting = BTreeMap<(u64, u128), Version>;

pub struct Intake {
    dir: PathBuf,
    pub config: space::Config,
    /// Every record the space has or had: a forgotten one does not come back.
    known: HashSet<u128>,
    pub waiting: Waiting,
    /// The space's language; `None` when it is not one that can be told.
    language: Option<Language>,
    /// The most characters kept of one field.
    limit: usize,
    dry: bool,
    /// The person says these are their own records coming home: what each says
    /// of its origin stands.
    pub own: bool,
    /// The records are taken in the language they are in.
    pub any_language: bool,
    pub taken: Taken,
    _lock: Option<Lock>,
}

/// What becomes of one record handed in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Fate {
    Enters,
    Waits,
    HereAlready,
    Refused,
    Ahead,
}

/// What became of the records handed in.
#[derive(Debug, Default, PartialEq)]
pub struct Taken {
    pub entered: usize,
    pub here_already: usize,
    pub waiting: usize,
    /// How much text there is to translate, in characters.
    pub waiting_chars: usize,
    pub refused: usize,
    pub ahead: usize,
    pub shortened: usize,
}

/// The place for the hold on lasting permissions. A rule that came with an
/// import and allows an agent to push, publish or delete must not be in force
/// before the person says yes. There is no such hold yet, so every record goes
/// on as it is; every import passes here, translated and kept records too.
fn hold_permissions(version: Version) -> Version {
    version
}

impl Intake {
    /// `dry`: everything is counted and nothing is written.
    pub fn open(dir: &Path, limit: usize, dry: bool) -> Result<Intake, String> {
        let config = space::read_config(dir)
            .map_err(|e| format!("the space's config cannot be read: {e}"))?;
        if config.machine_id == 0 {
            return Err("the space's config has no machine_id".into());
        }
        let lock = if dry {
            None
        } else {
            Some(
                Lock::take(&dir.join("state/import.lock"))
                    .map_err(|e| format!("the import cannot be locked: {e}"))?
                    .ok_or("another import into this space is running")?,
            )
        };
        let mut known: HashSet<u128> = Index::open(dir)
            .and_then(|mut index| index.ask(|index| index.current()))
            .map_err(|e| format!("cannot read the log: {e}"))?
            .iter()
            .map(|entry| entry.meta.id)
            .collect();
        // What was erased here does not come back from another memory.
        known.extend(log::erased(dir).map_err(|e| format!("cannot read the log: {e}"))?);
        let mut waiting = translate::load(dir).map_err(|e| e.to_string())?;
        // A run that ended between the log and this file left both.
        waiting.retain(|_, v| !known.contains(&v.id));
        Ok(Intake {
            language: language::named(config.language()),
            waiting,
            dir: dir.to_path_buf(),
            config,
            known,
            limit,
            dry,
            own: false,
            any_language: false,
            taken: Taken::default(),
            _lock: lock,
        })
    }

    pub fn has(&self, id: u128) -> bool {
        self.known.contains(&id) || self.waiting.values().any(|v| v.id == id)
    }

    /// Takes the versions in, as this machine's and, unless they are the
    /// person's own, as imported. Says of each, in their order, what becomes
    /// of it.
    pub fn take(&mut self, versions: Vec<Version>) -> Result<Vec<Fate>, String> {
        let latest = (time::now_secs() + sync::FUTURE_SECS) * 1000;
        let mut fresh = Vec::new();
        let mut fates = Vec::with_capacity(versions.len());
        for version in versions {
            fates.push(if self.has(version.id) {
                self.taken.here_already += 1;
                Fate::HereAlready
            } else if self
                .config
                .deny_remotes
                .iter()
                .any(|p| project::matches(p, &version.project))
            {
                self.taken.refused += 1;
                Fate::Refused
            } else if version.hlc > latest {
                self.taken.ahead += 1;
                Fate::Ahead
            } else {
                let version = self.clean(version);
                if self.speaks(&version) {
                    self.known.insert(version.id);
                    fresh.push(hold_permissions(version));
                    Fate::Enters
                } else {
                    self.taken.waiting += 1;
                    self.taken.waiting_chars += translate::prose_of(&version).chars().count();
                    self.waiting.insert((version.hlc, version.id), version);
                    Fate::Waits
                }
            });
        }
        if !self.dry {
            for chunk in fresh.chunks(SEGMENT_VERSIONS) {
                log::append(&self.dir, self.config.machine_id, chunk)
                    .map_err(|e| format!("cannot write the records: {e}"))?;
            }
            // After the log: a record is in both for a moment, never in none.
            translate::store(&self.dir, &self.waiting)
                .map_err(|e| format!("cannot write the waiting records: {e}"))?;
        }
        self.taken.entered += fresh.len();
        Ok(fates)
    }

    /// Whether a record's prose is in the space's language. An exchange is what
    /// was said, word for word, in whatever language that was.
    fn speaks(&self, version: &Version) -> bool {
        self.any_language
            || version.kind == EXCHANGE
            || self
                .language
                .as_ref()
                .is_none_or(|language| language.holds(&translate::prose_of(version)))
    }

    fn clean(&mut self, mut v: Version) -> Version {
        if !self.own {
            v.origin = IMPORTED.to_string();
        }
        v.machine = self.config.machine_id;
        let mut shortened = false;
        let texts = [
            &mut v.project,
            &mut v.session,
            &mut v.title,
            &mut v.what,
            &mut v.why,
            &mut v.place,
            &mut v.learned,
            &mut v.topic_key,
            &mut v.branch,
            &mut v.until,
        ];
        let lists = v.keywords.iter_mut().chain(v.sources.iter_mut());
        for text in texts.into_iter().chain(lists) {
            // Redacted with what follows in view: a secret on the limit goes whole.
            let end = text
                .char_indices()
                .nth(self.limit)
                .map_or(text.len(), |(i, _)| i);
            shortened |= end < text.len();
            *text = redact::redact_part(text, 0, end, self.limit);
        }
        self.taken.shortened += usize::from(shortened);
        v
    }

    /// What happened, one line for each thing that did.
    pub fn report(&self) -> Vec<String> {
        let t = &self.taken;
        let verb = if self.dry { "would enter" } else { "imported" };
        let mut out = vec![format!("{verb}: {} record(s)", t.entered)];
        for (n, what) in [
            (t.here_already, "already in this space, or forgotten in it"),
            (t.refused, "left out: the space refuses their repository"),
            (t.ahead, "left out: dated more than a day ahead"),
            (t.shortened, "shortened: a field was over the limit"),
        ] {
            if n > 0 {
                out.push(format!("{n} {what}"));
            }
        }
        if t.waiting > 0 {
            out.push(format!(
                "{} not in {}: they wait for a translation (quipu import translate), {} characters in all",
                t.waiting,
                self.config.language(),
                t.waiting_chars
            ));
        }
        if self.language.is_none() && !self.any_language {
            out.push(format!(
                "the language of the records was not checked: {:?} is not one Quipu can tell",
                self.config.language()
            ));
        }
        if self.dry {
            out.push("dry run: nothing was written".into());
        }
        out
    }
}
