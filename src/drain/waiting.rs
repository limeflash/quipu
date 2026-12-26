//! What is not a record yet, for whoever asks: the sessions that wait or are
//! parked, and whether a space's memory is being written.

use std::path::{Path, PathBuf};
use std::{fs, io};

use crate::chain::Chain;
use crate::pace::Pace;
use crate::writer::Writer;
use crate::{capture, space, spool, trust, worth};

use super::Options;
use super::events::{CLAIM_PREFIX, Read, project_of, read_event, release};
use super::failures::{Failures, PARKED_DIR};
use super::session::OUTSIDE_DIR;

/// Sessions waiting in the spool and sessions parked, for `quipu status`.
pub(super) fn backlog(space_dir: &Path) -> (usize, usize) {
    let spool = space_dir.join(space::SPOOL_DIR);
    // Events a drain holds right now are waiting too.
    let claimed: usize = fs::read_dir(&spool).map_or(0, |entries| {
        entries
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().starts_with(CLAIM_PREFIX))
            .map(|e| spool::list(&e.path()).map_or(0, |f| f.len()))
            .sum()
    });
    let waiting = spool::list(&spool).map_or(0, |f| f.len()) + claimed;
    let parked =
        fs::read_dir(space_dir.join(PARKED_DIR)).map_or(0, |d| d.filter_map(Result::ok).count());
    (waiting, parked)
}

/// A session with captured events that are not records yet.
pub struct Pending {
    pub session: String,
    pub project: String,
    /// Unix seconds of its first and last waiting event.
    pub first_at: u64,
    pub last_at: u64,
    /// Its last waiting event closed a turn.
    pub ended: bool,
    /// None of its waiting events closed a turn or changed a file: the
    /// drain leaves it until its newest event is a day old.
    pub open: bool,
    /// Set aside after failing three times.
    pub parked: bool,
}

/// The folders with events that are not records yet, each with whether it is
/// a parked session's.
fn waiting_dirs(space_dir: &Path) -> Vec<(PathBuf, bool)> {
    let spool = space_dir.join(space::SPOOL_DIR);
    let mut dirs = vec![(spool.clone(), false)];
    for (root, parked) in [(spool, false), (space_dir.join(PARKED_DIR), true)] {
        for entry in fs::read_dir(&root).into_iter().flatten().flatten() {
            let held = entry
                .file_name()
                .to_string_lossy()
                .starts_with(CLAIM_PREFIX);
            if entry.path().is_dir() && (parked || held) {
                dirs.push((entry.path(), parked));
            }
        }
    }
    dirs
}

/// Whether the session has read text from outside this machine in work that
/// is not a record yet. What is one says so itself (`Version::trust`).
pub(crate) fn waiting_outside(space_dir: &Path, session: &str) -> bool {
    let read = |path: &PathBuf| matches!(read_event(path), Read::Event(e) if e.session == session && trust::from_outside(&e));
    waiting_dirs(space_dir)
        .iter()
        .any(|(dir, _)| spool::list(dir).unwrap_or_default().iter().any(read))
        || space_dir
            .join(OUTSIDE_DIR)
            .join(space::safe_name(session))
            .exists()
}

/// The sessions whose events wait in the spool, are held by a drain, or are
/// parked. Reads at most `limit` event files, newest sessions last.
pub fn pending(space_dir: &Path, limit: usize) -> Vec<Pending> {
    let machine = space::read_config(space_dir).map_or(0, |config| config.machine_id);
    let dirs = waiting_dirs(space_dir);
    let mut out: Vec<Pending> = Vec::new();
    let mut left = limit;
    for (dir, parked) in dirs {
        for path in spool::list(&dir).unwrap_or_default() {
            if left == 0 {
                return out;
            }
            left -= 1;
            let Read::Event(event) = read_event(&path) else {
                continue;
            };
            let ended = event.kind == capture::Kind::TurnEnd;
            let open = !ended && event.kind != capture::Kind::Change;
            match out
                .iter_mut()
                .find(|p| p.session == event.session && p.parked == parked)
            {
                Some(p) => {
                    p.first_at = p.first_at.min(event.at);
                    if event.at >= p.last_at {
                        (p.last_at, p.ended) = (event.at, ended);
                    }
                    p.open &= open;
                    if p.project.is_empty() {
                        p.project = project_of(&event, machine);
                    }
                }
                None => out.push(Pending {
                    session: event.session.clone(),
                    project: project_of(&event, machine),
                    first_at: event.at,
                    last_at: event.at,
                    ended,
                    open,
                    parked,
                }),
            }
        }
    }
    out.sort_by_key(|p| p.last_at);
    out
}

/// Puts every parked session back in the spool for another try, and says
/// how many. Parking is for a batch that failed three times; once its cause
/// is gone — a model fixed, a prompt changed — nothing else brings it back.
/// It is still a session that failed: others may have worked since.
pub fn unpark(space_dir: &Path) -> io::Result<usize> {
    let parked = space_dir.join(PARKED_DIR);
    let spool = space_dir.join(space::SPOOL_DIR);
    let mut count = 0;
    let entries = match fs::read_dir(&parked) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(0),
        Err(e) => return Err(e),
    };
    for entry in entries.filter_map(Result::ok) {
        let dir = entry.path();
        if dir.is_dir() {
            // First, or a drain that takes it at once would not know.
            let name = entry.file_name().to_string_lossy().into_owned();
            if let Some((session, at)) = name.rsplit_once('-') {
                let last_at = at.parse().unwrap_or(0);
                let failed = Failures {
                    last_at,
                    ..Failures::default()
                };
                failed.save(space_dir, session);
            }
            let _ = fs::remove_file(dir.join("why.txt"));
            release(&dir, &spool);
            count += 1;
        }
    }
    Ok(count)
}

/// Whether memory is being written in a space. `status`, the session-start
/// block and the MCP server all ask this, and all get it here.
pub struct Health {
    /// Events in the spool, not yet records.
    pub waiting: usize,
    /// Sessions set aside after failing three times.
    pub parked: usize,
    pub chain: Chain,
    /// Config lines that could not be used, or why the config was not read.
    pub problems: Vec<String>,
    /// The second opinion this space asked for, if any.
    pub judge: Option<worth::Judge>,
    /// The check on records about the user this space asked for, if any.
    pub user_check: Option<worth::Judge>,
    pub writer: Writer,
    /// How often the program starts a round by itself.
    pub pace: Pace,
    config: Option<space::Config>,
}

impl Health {
    pub fn of(space_dir: &Path) -> Health {
        let (waiting, parked) = backlog(space_dir);
        let (config, backends, mut problems) = match space::read_config(space_dir) {
            Ok(config) => {
                let backends = config.backends.clone();
                (Some(config), backends, Vec::new())
            }
            Err(e) => (
                None,
                Vec::new(),
                vec![format!("the space's config cannot be read: {e}")],
            ),
        };
        let line = config.as_ref().map_or("", |c| c.writer.as_str());
        let writer = Writer::from_config(line);
        problems.extend(writer.clone().err());
        let writer = writer.unwrap_or_default();
        let (chain, unusable) = crate::chain::from_config(writer.backends(&backends), space_dir);
        problems.extend(unusable);
        let line = config.as_ref().map_or("", |c| c.second_opinion.as_str());
        let judge = worth::from_config(line, space_dir).unwrap_or_else(|problem| {
            problems.push(problem);
            None
        });
        let line = config.as_ref().map_or("", |c| c.user_check.as_str());
        let user_check = worth::user_check_from_config(line, space_dir).unwrap_or_else(|problem| {
            problems.push(problem);
            None
        });
        let pace = Pace::of(config.as_ref(), &mut problems);
        Health {
            waiting,
            parked,
            chain,
            problems,
            judge,
            user_check,
            writer,
            pace,
            config,
        }
    }

    /// Something is stuck: sessions are parked, or events wait with no
    /// model to turn them into records.
    pub fn stuck(&self) -> bool {
        self.parked > 0 || (self.wait_for_model() > 0 && self.chain.is_empty())
    }

    /// Events that only a model can turn into records.
    pub fn wait_for_model(&self) -> usize {
        self.waiting * usize::from(self.writer.needs_model())
    }

    /// What a drain of this space runs with, or why it cannot run.
    pub fn options<'a>(
        &'a self,
        space_dir: &'a Path,
        dry_run: bool,
        now: u64,
    ) -> Result<Options<'a>, &'static str> {
        let config = self
            .config
            .as_ref()
            .ok_or("the space's config cannot be read")?;
        if config.machine_id == 0 {
            return Err("the space's config has no machine_id");
        }
        Ok(Options {
            space_dir,
            machine: config.machine_id,
            language: config.language(),
            dry_run,
            now,
            judge: self.judge.as_ref(),
            user_check: self.user_check.as_ref(),
            writer: self.writer,
            pace: self.pace,
        })
    }
}
