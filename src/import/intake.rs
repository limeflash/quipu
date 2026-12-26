//! The one door for memory that comes from elsewhere, whichever program wrote
//! it: every importer builds versions and hands them to [`Intake::take`],
//! which refuses what the space refuses, skips what is already here, passes
//! every text through the redactor and writes the rest to the log.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::drain::Lock;
use crate::record::Version;
use crate::{index::Index, log, project, redact, space, sync, time};

/// Origin of a record that came from another memory.
pub const IMPORTED: &str = "imported";
const SEGMENT_VERSIONS: usize = 1000;

pub struct Intake {
    dir: PathBuf,
    pub config: space::Config,
    /// Every record the space has or had: a forgotten one does not come back.
    known: HashSet<u128>,
    /// The most characters kept of one field.
    limit: usize,
    dry: bool,
    pub taken: Taken,
    _lock: Option<Lock>,
}

/// What became of the records handed in.
#[derive(Debug, Default, PartialEq)]
pub struct Taken {
    pub entered: usize,
    pub here_already: usize,
    pub refused: usize,
    pub ahead: usize,
    pub shortened: usize,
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
        let known = Index::open(dir)
            .and_then(|mut index| index.ask(|index| index.current()))
            .map_err(|e| format!("cannot read the log: {e}"))?
            .iter()
            .map(|entry| entry.meta.id)
            .collect();
        Ok(Intake {
            dir: dir.to_path_buf(),
            config,
            known,
            limit,
            dry,
            taken: Taken::default(),
            _lock: lock,
        })
    }

    pub fn has(&self, id: u128) -> bool {
        self.known.contains(&id)
    }

    /// Takes the versions in, as this machine's and as imported.
    pub fn take(&mut self, versions: Vec<Version>) -> Result<(), String> {
        let latest = (time::now_secs() + sync::FUTURE_SECS) * 1000;
        let mut fresh = Vec::new();
        for version in versions {
            if self.has(version.id) {
                self.taken.here_already += 1;
            } else if self
                .config
                .deny_remotes
                .iter()
                .any(|p| project::matches(p, &version.project))
            {
                self.taken.refused += 1;
            } else if version.hlc > latest {
                self.taken.ahead += 1;
            } else {
                self.known.insert(version.id);
                fresh.push(self.clean(version));
            }
        }
        if !self.dry {
            for chunk in fresh.chunks(SEGMENT_VERSIONS) {
                log::append(&self.dir, self.config.machine_id, chunk)
                    .map_err(|e| format!("cannot write the records: {e}"))?;
            }
        }
        self.taken.entered += fresh.len();
        Ok(())
    }

    fn clean(&mut self, mut v: Version) -> Version {
        v.origin = IMPORTED.to_string();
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
        if self.dry {
            out.push("dry run: nothing was written".into());
        }
        out
    }
}
