//! The one door for memory that comes from elsewhere, whichever program wrote
//! it: every importer builds versions and hands them to [`Intake::take`],
//! which refuses what the space refuses, skips what is already here, passes
//! every text through the redactor and writes the rest to the log. A record in
//! another language than the space's waits for a translation instead
//! ([`translate`]). A record that lets an agent act without asking waits for
//! the person's yes ([`permission`]).

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use super::translate;
use crate::drain::Lock;
use crate::language::{self, Language};
use crate::record::{BY_HAND, EXCHANGE, USER_KINDS, USER_SCOPE, Version};
use crate::{index::Index, log, permission, project, redact, space, sync, time};

/// Origin of a record that came from another memory.
pub const IMPORTED: &str = "imported";
const SEGMENT_VERSIONS: usize = 1000;

/// Records that wait for a translation, oldest first.
pub type Waiting = BTreeMap<(u64, u128), Version>;

pub struct Intake {
    dir: PathBuf,
    pub config: space::Config,
    index: Index,
    /// Every record the space has or had, and those in the suggestions kept
    /// beside it: one forgotten or refused does not come back.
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
    /// The person said at a terminal that the permissions which
    /// [`Intake::to_confirm`] names stand.
    pub confirmed: bool,
    pub taken: Taken,
    _lock: Option<Lock>,
}

/// What becomes of one record handed in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Fate {
    Enters,
    Waits,
    /// A permission: it waits for the person's yes.
    Held,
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
    /// Permissions that are not in force before the person says yes.
    pub held: usize,
    pub refused: usize,
    pub ahead: usize,
    pub shortened: usize,
}

/// Whether the person themself allows something here, by the record's own word.
fn by_the_person(v: &Version) -> bool {
    v.agreed || v.origin == BY_HAND
}

/// Whether the space takes nothing from this project's repository.
pub fn refuses(config: &space::Config, project: &str) -> bool {
    let denied = &config.deny_remotes;
    denied.iter().any(|p| project::matches(p, project))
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
        let mut index = Index::open(dir).map_err(|e| format!("cannot read the log: {e}"))?;
        let mut known: HashSet<u128> = index
            .ask(|index| index.current())
            .map_err(|e| format!("cannot read the log: {e}"))?
            .iter()
            .map(|entry| entry.meta.id)
            .collect();
        known.extend(
            permission::kept_ids(dir)
                .map_err(|e| format!("cannot read the permissions that wait: {e}"))?,
        );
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
            index,
            known,
            limit,
            dry,
            own: false,
            any_language: false,
            confirmed: false,
            taken: Taken::default(),
            _lock: lock,
        })
    }

    pub fn has(&self, id: u128) -> bool {
        self.known.contains(&id) || self.waiting.values().any(|v| v.id == id)
    }

    /// The permissions among the person's own records that they gave
    /// themself. Anyone can write such a file, so they stand only when the
    /// person says so.
    pub fn to_confirm<'a>(&self, versions: &'a [Version]) -> Vec<&'a Version> {
        let gives = |v: &&Version| by_the_person(v) && (v.agreed || permission::permits(v));
        let new = |v: &&Version| self.own && !self.has(v.id);
        versions.iter().filter(new).filter(gives).collect()
    }

    /// Whether a record waits for the person's yes: a permission in a record
    /// about the user or in one they wrote, in any decision from another
    /// memory, which does not say whose words it holds, and in any other
    /// record from there that says who may.
    fn hold_permission(&mut self, version: &mut Version) -> Result<bool, String> {
        let agreed = std::mem::take(&mut version.agreed);
        let by_person = agreed || version.origin == BY_HAND;
        if by_person && self.own && self.confirmed {
            version.agreed = agreed;
            return Ok(false);
        }
        if !by_person
            && version.project != USER_SCOPE
            && !USER_KINDS.contains(&version.kind.as_str())
            && (self.own || (version.kind != "decision" && !permission::permits_someone(version)))
        {
            return Ok(false);
        }
        let (dir, dry, now) = (&self.dir, self.dry, time::now_secs());
        self.index
            .ask(|index| permission::hold(dir, index, version, agreed, dry, now))
            .map_err(|e| format!("cannot keep a permission for the person's yes: {e}"))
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
            } else if refuses(&self.config, &version.project) {
                self.taken.refused += 1;
                Fate::Refused
            } else if version.hlc > latest {
                self.taken.ahead += 1;
                Fate::Ahead
            } else {
                let mut version = self.clean(version);
                if self.speaks(&version) {
                    self.known.insert(version.id);
                    if self.hold_permission(&mut version)? {
                        self.taken.held += 1;
                        Fate::Held
                    } else {
                        fresh.push(version);
                        Fate::Enters
                    }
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
        v.ends_when = crate::record::event_line(&v.ends_when);
        self.taken.shortened += usize::from(shortened);
        v
    }

    /// What happened, one line for each thing that did.
    pub fn report(&self) -> Vec<String> {
        let t = &self.taken;
        let verb = if self.dry { "would enter" } else { "imported" };
        let mut out = vec![format!("{verb}: {} record(s)", t.entered)];
        for (n, what) in [
            (
                t.here_already,
                "already in this space, or forgotten or refused in it",
            ),
            (
                t.held,
                "not in force: they let an agent act without asking. The page of `quipu ui` asks \
                 the person, unless they have answered already",
            ),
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
