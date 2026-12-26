//! `quipu import sessions`: the transcripts of past sessions, taken as the
//! hook would have taken them (docs/DESIGN.md §2.4).
//!
//! What is read waits in a queue of its own, not in the spool: a drain moves
//! one part in at a time, behind live work.

use std::collections::HashSet;
use std::fs;
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::capture::{self, Kind};
use crate::cli::{Args, fail, open_space};
use crate::drain::{EVENTS_DIR, Lock, MAX_BATCH_CHARS, PARKED_DIR};
use crate::index::Index;
use crate::{agents, coverage, freeze, hook, project, space, spool, time};

const QUEUE_DIR: &str = "state/old-sessions/queue";
/// A file for each session taken.
const DONE_DIR: &str = "state/old-sessions/done";
const TMP_DIR: &str = "state/old-sessions/tmp";
const LOCK_FILE: &str = "state/old-sessions/lock";
/// A part ends at the first turn end past this many events, and a turn that
/// never ends is cut at five times as many.
const PART_EVENTS: usize = 200;
/// A transcript written this lately may be of a session that still runs.
const RUNNING: Duration = Duration::from_secs(600);

struct Take<'a> {
    dir: &'a Path,
    config: &'a space::Config,
    private: Vec<PathBuf>,
    since: u64,
    project: Option<&'a str>,
    dry_run: bool,
}

/// What a run found.
#[derive(Debug, Default, PartialEq)]
struct Found {
    sessions: usize,
    turns: usize,
    events: usize,
    bytes: usize,
    calls: usize,
    /// Left out: taken before, captured live, refused, maybe running.
    taken: usize,
    live: usize,
    refused: usize,
    running: usize,
    /// Lines over the hook's limit for one payload, or not text.
    lines_skipped: usize,
    unreadable: usize,
}

pub fn run(args: &Args) -> i32 {
    let usage = "usage: quipu import sessions claude --space <name> [--since YYYY-MM-DD] [--project <key>] [--dry-run]";
    match args.rest.get(1).map(String::as_str) {
        Some("claude") => {}
        Some("codex") => {
            return fail(
                "old Codex sessions cannot be imported yet: the form of their messages and tool results is not known here",
            );
        }
        _ => return fail(usage),
    }
    let since = match args.get("since") {
        Some(date) => match time::parse_iso_utc(&format!("{date}T00:00:00Z")) {
            Some(since) if date.len() == 10 => since,
            _ => return fail(usage),
        },
        None => 0,
    };
    let dir = match open_space(args) {
        Ok(dir) => dir,
        Err(code) => return code,
    };
    let config = match space::read_config(&dir) {
        Ok(config) => config,
        Err(e) => return fail(&format!("the space's config cannot be read: {e}")),
    };
    let name = args.get("space").unwrap_or("");
    let take = Take {
        dir: &dir,
        config: &config,
        private: hook::private_roots(),
        since,
        project: args.get("project"),
        dry_run: args.has("dry-run"),
    };
    let found = match take.all(&coverage::claude_roots(&agents::user_home(), name)) {
        Ok(found) => found,
        Err(e) => return fail(&format!("import stopped: {e}")),
    };
    println!(
        "{}: {} session(s), {} turn(s), {} event(s), {} KB; about {} model call(s)",
        if take.dry_run { "would take" } else { "queued" },
        found.sessions,
        found.turns,
        found.events,
        found.bytes.div_ceil(1024),
        found.calls
    );
    println!(
        "left out: {} taken before, {} captured live, {} refused by the space, {} maybe still running",
        found.taken, found.live, found.refused, found.running
    );
    if found.lines_skipped + found.unreadable > 0 {
        println!(
            "not read: {} transcript line(s) too long or not text, {} transcript(s) that could not be read",
            found.lines_skipped, found.unreadable
        );
    }
    if !take.dry_run && found.sessions > 0 {
        println!(
            "the drain works them off behind live work, a few parts at a time; `quipu drain --space {name}` goes on"
        );
        crate::drain::start_detached(name);
    }
    0
}

/// The names in `dir`, sorted; none when there is no such folder.
fn entries(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .collect();
    out.sort();
    out
}

/// The sessions of every event file under `dir`.
fn sessions_in(dir: &Path, out: &mut HashSet<String>) {
    for path in entries(dir) {
        if path.is_dir() {
            sessions_in(&path, out);
        } else if let Some(event) = fs::read_to_string(&path)
            .ok()
            .and_then(|text| capture::Event::from_json(&text))
        {
            out.insert(event.session);
        }
    }
}

/// The next line into `line`: `false` when it is longer than a hook payload
/// may be, and then it was passed over without being held. `None` at the end.
fn next_line(from: &mut impl BufRead, line: &mut Vec<u8>, most: usize) -> io::Result<Option<bool>> {
    line.clear();
    let (mut any, mut whole) = (false, true);
    loop {
        let chunk = from.fill_buf()?;
        if chunk.is_empty() {
            return Ok(any.then_some(whole));
        }
        any = true;
        let end = chunk.iter().position(|b| *b == b'\n');
        let used = end.map_or(chunk.len(), |n| n + 1);
        whole &= line.len() + used <= most;
        if whole {
            line.extend_from_slice(&chunk[..used]);
        }
        from.consume(used);
        if end.is_some() {
            return Ok(Some(whole));
        }
    }
}

/// One session on its way into the queue.
#[derive(Default)]
struct Pass {
    /// The folder the session began in, and when.
    cwd: String,
    first: u64,
    last: u64,
    seq: u64,
    part: usize,
    in_part: usize,
    events: usize,
    turns: usize,
    bytes: usize,
    refused: bool,
}

impl Take<'_> {
    fn all(&self, roots: &[PathBuf]) -> io::Result<Found> {
        let _lock = if self.dry_run {
            None
        } else {
            let lock = Lock::take(&self.dir.join(LOCK_FILE))?;
            let Some(lock) = lock else {
                return Err(io::Error::other("another import of this space is running"));
            };
            // Left by an import that was killed.
            let _ = fs::remove_dir_all(self.dir.join(TMP_DIR));
            Some(lock)
        };
        let mut live = HashSet::new();
        for dir in [space::SPOOL_DIR, PARKED_DIR, EVENTS_DIR] {
            sessions_in(&self.dir.join(dir), &mut live);
        }
        let queued: HashSet<String> = entries(&self.dir.join(QUEUE_DIR))
            .iter()
            .filter_map(|p| p.file_name()?.to_str()?.split_once('-'))
            .map(|(_, session)| session.to_string())
            .collect();
        let mut index = Index::open(self.dir)?;
        let mut found = Found::default();
        for file in roots
            .iter()
            .flat_map(|r| entries(r))
            .flat_map(|f| entries(&f))
        {
            if file.extension().is_none_or(|e| e != "jsonl") {
                continue;
            }
            let Some(session) = file.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let name = space::safe_name(session);
            if queued.contains(&name) || self.dir.join(DONE_DIR).join(&name).exists() {
                found.taken += 1;
                continue;
            }
            if live.contains(session) || !index.ask(|i| i.by_session(session))?.is_empty() {
                found.live += 1;
                continue;
            }
            let Ok(changed) = fs::metadata(&file).and_then(|m| m.modified()) else {
                found.unreadable += 1;
                continue;
            };
            if SystemTime::now()
                .duration_since(changed)
                .is_ok_and(|age| age < RUNNING)
            {
                found.running += 1;
                continue;
            }
            self.session(&file, session, &mut found)?;
        }
        Ok(found)
    }

    /// Reads one transcript into the queue, whole or not at all.
    fn session(&self, file: &Path, session: &str, found: &mut Found) -> io::Result<()> {
        let Ok(open) = fs::File::open(file) else {
            found.unreadable += 1;
            return Ok(());
        };
        let name = space::safe_name(session);
        let tmp = self.dir.join(TMP_DIR).join(&name);
        let mut from = BufReader::new(open);
        let mut frozen = freeze::Session::new();
        let mut pass = Pass::default();
        let mut line = Vec::new();
        loop {
            let whole = match next_line(&mut from, &mut line, hook::MAX_PAYLOAD as usize) {
                Ok(Some(whole)) => whole,
                Ok(None) => break,
                Err(_) => {
                    found.unreadable += 1;
                    let _ = fs::remove_dir_all(&tmp);
                    return Ok(());
                }
            };
            match std::str::from_utf8(&line) {
                Ok(text) if whole => {
                    for payload in frozen.push_line(text) {
                        self.payload(&payload, session, &tmp, &mut pass)?;
                    }
                }
                _ => found.lines_skipped += 1,
            }
            if pass.refused {
                break;
            }
        }
        if !pass.refused {
            for payload in frozen.finish().0 {
                self.payload(&payload, session, &tmp, &mut pass)?;
            }
        }
        let wanted = self.project.is_none_or(|key| {
            let own = project::key_for(Path::new(&pass.cwd)).project(self.config.machine_id);
            own.eq_ignore_ascii_case(key)
        });
        if pass.refused {
            found.refused += 1;
        } else if pass.events > 0 && wanted && pass.last >= self.since {
            found.sessions += 1;
            found.turns += pass.turns;
            found.events += pass.events;
            found.bytes += pass.bytes;
            found.calls += pass.bytes.div_ceil(MAX_BATCH_CHARS).max(1);
            if !self.dry_run {
                let queue = self.dir.join(QUEUE_DIR);
                fs::create_dir_all(&queue)?;
                // The name sorts by the session's start: oldest first.
                fs::rename(&tmp, queue.join(format!("{:020}-{name}", pass.first)))?;
                fs::create_dir_all(self.dir.join(DONE_DIR))?;
                fs::write(self.dir.join(DONE_DIR).join(&name), "")?;
            }
            return Ok(());
        }
        let _ = fs::remove_dir_all(&tmp);
        Ok(())
    }

    /// What the hook does with a payload, but for where the event goes.
    fn payload(
        &self,
        payload: &crate::json::Value,
        session: &str,
        tmp: &Path,
        pass: &mut Pass,
    ) -> io::Result<()> {
        let at = match payload.get(capture::AT_FIELD) {
            Some(crate::json::Value::Num(at)) if *at > 0.0 => *at as u64,
            _ => return Ok(()),
        };
        let Some(captured) = capture::read_payload("claude", payload, &self.private, at) else {
            return Ok(());
        };
        let mut event = captured.event;
        // The file names the session, whatever a copied line inside says.
        event.session = session.to_string();
        let admitted = hook::admits(&event, &captured.raw, self.config, self.dir, !self.dry_run);
        if !admitted {
            pass.refused = true;
        }
        if pass.refused || captured.private {
            return Ok(());
        }
        capture::mark_outside(&mut event, &captured.raw);
        if pass.events == 0 {
            (pass.cwd, pass.first) = (event.cwd.clone(), at);
        }
        pass.last = pass.last.max(at);
        pass.events += 1;
        pass.turns += usize::from(event.kind == Kind::TurnEnd);
        pass.bytes += event.input.len() + event.output.len() + event.target.len();
        pass.seq += 1;
        if !self.dry_run {
            let part = tmp.join(format!("{:05}", pass.part));
            fs::create_dir_all(&part)?;
            // Events of one second keep their order in the name.
            let nanos = u128::from(at) * 1_000_000_000 + u128::from(pass.seq);
            spool::write_at(&part, nanos, &event.to_json())?;
        }
        pass.in_part += 1;
        if pass.in_part >= 5 * PART_EVENTS
            || (pass.in_part >= PART_EVENTS && event.kind == Kind::TurnEnd)
        {
            (pass.part, pass.in_part) = (pass.part + 1, 0);
        }
        Ok(())
    }
}

/// Moves the next queued part into the spool; `false` when there is none. A
/// drain calls it while it holds the space's lock. A kill part-way leaves
/// the rest queued.
pub fn feed(space_dir: &Path) -> bool {
    let spool_dir = space_dir.join(space::SPOOL_DIR);
    for session in entries(&space_dir.join(QUEUE_DIR)) {
        for part in entries(&session) {
            let mut moved = false;
            for file in spool::list(&part).unwrap_or_default() {
                let to = spool_dir.join(file.file_name().unwrap_or_default());
                moved |= fs::create_dir_all(&spool_dir).is_ok() && fs::rename(&file, to).is_ok();
            }
            let _ = fs::remove_dir(&part);
            if moved {
                let _ = fs::remove_dir(&session);
                return true;
            }
        }
        let _ = fs::remove_dir(&session);
    }
    false
}

/// The time new records of a session are dated by: an imported one's records
/// are as old as the work, so they do not pass for the latest.
pub fn dated(space_dir: &Path, session: &str, now: u64, worked_at: u64) -> u64 {
    let imported = space_dir.join(DONE_DIR).join(space::safe_name(session));
    if worked_at > 0 && imported.exists() {
        worked_at.min(now)
    } else {
        now
    }
}

/// For `quipu status`: what still waits.
pub fn status(space_dir: &Path) -> Option<String> {
    let waiting = entries(&space_dir.join(QUEUE_DIR)).len();
    (waiting > 0).then(|| format!("import: {waiting} old session(s) wait behind live work"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chain::Chain;
    use crate::chain::tests::Scripted;
    use crate::drain::Options;
    use crate::json::{self, Value};

    fn quoted(text: &str) -> String {
        json::to_string(&Value::Str(text.to_string()))
    }

    /// A transcript of one turn that edits a file, written in the past.
    fn transcript(root: &Path, session: &str, cwd: &Path, day: &str) {
        let cwd = quoted(&cwd.to_string_lossy());
        let head = |kind: &str, at: u8| {
            format!(
                r#""type":"{kind}","sessionId":"{session}","cwd":{cwd},"timestamp":"{day}T10:00:0{at}Z""#
            )
        };
        let lines = [
            format!(
                r#"{{{},"message":{{"content":"Move the acme staging port"}}}}"#,
                head("user", 1)
            ),
            format!(
                r#"{{{},"message":{{"content":[{{"type":"tool_use","id":"t1","name":"Edit","input":{{"file_path":"staging.toml","old_string":"port = 80","new_string":"port = 8443"}}}}]}}}}"#,
                head("assistant", 2)
            ),
            format!(
                r#"{{{},"message":{{"content":[{{"type":"tool_result","tool_use_id":"t1","content":"done"}}]}}}}"#,
                head("user", 3)
            ),
            format!(
                r#"{{{},"message":{{"content":[{{"type":"text","text":"The staging server listens on 8443 now; the old port is closed and the health check was moved with it."}}]}}}}"#,
                head("assistant", 4)
            ),
        ];
        let folder = root.join("-Users-me-acme");
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join(format!("{session}.jsonl"));
        fs::write(&path, lines.join("\n")).unwrap();
        let file = fs::File::options().write(true).open(path).unwrap();
        file.set_modified(SystemTime::now() - 2 * RUNNING).unwrap();
    }

    fn take<'a>(dir: &'a Path, config: &'a space::Config, dry_run: bool) -> Take<'a> {
        Take {
            dir,
            config,
            private: Vec::new(),
            since: 0,
            project: None,
            dry_run,
        }
    }

    #[test]
    fn a_session_is_queued_once_and_fed_with_its_own_time() {
        let base = crate::newfile::scratch("old-sessions");
        let (dir, root, cwd) = (base.join("space"), base.join("claude"), base.join("acme"));
        fs::create_dir_all(&dir).unwrap();
        fs::create_dir_all(&cwd).unwrap();
        transcript(&root, "s2", &cwd, "2026-03-02");
        transcript(&root, "s1", &cwd, "2026-03-01");
        // One captured live stays out.
        transcript(&root, "live", &cwd, "2026-03-01");
        let spooled = capture::Event {
            session: "live".into(),
            ..capture::Event::default()
        };
        fs::create_dir_all(dir.join(space::SPOOL_DIR)).unwrap();
        spool::write(&dir.join(space::SPOOL_DIR), &spooled.to_json()).unwrap();
        let config = space::Config::default();
        let roots = [root];

        let dry = take(&dir, &config, true).all(&roots).unwrap();
        assert_eq!((dry.sessions, dry.turns, dry.live, dry.calls), (2, 2, 1, 2));
        assert!(!dir.join("state").exists(), "a dry run writes nothing");

        let real = take(&dir, &config, false).all(&roots).unwrap();
        assert_eq!(real, dry);
        let again = take(&dir, &config, false).all(&roots).unwrap();
        assert_eq!((again.sessions, again.taken), (0, 2));
        assert_eq!(spool::list(&dir.join(space::SPOOL_DIR)).unwrap().len(), 1);

        // Oldest session first, under names that say when it happened.
        assert!(feed(&dir));
        let files = spool::list(&dir.join(space::SPOOL_DIR)).unwrap();
        let first = capture::Event::from_json(&fs::read_to_string(&files[0]).unwrap()).unwrap();
        assert_eq!(first.session, "s1");
        let name = files[0].file_name().unwrap().to_string_lossy().into_owned();
        let at = time::parse_iso_utc("2026-03-01T10:00:01Z").unwrap();
        assert!(name.starts_with(&format!("{:020}", u128::from(at) * 1_000_000_000 + 1)));
        assert_eq!(dated(&dir, "s1", at + 999, at), at);
        assert_eq!(dated(&dir, "live", at + 999, at), at + 999);
        assert!(feed(&dir));
        assert!(!feed(&dir));
        assert_eq!(status(&dir), None);
    }

    #[test]
    fn a_locked_drain_works_the_queue_off_and_dates_by_the_work() {
        let base = crate::newfile::scratch("old-sessions-drain");
        let (dir, root, cwd) = (base.join("space"), base.join("claude"), base.join("acme"));
        fs::create_dir_all(&dir).unwrap();
        fs::create_dir_all(&cwd).unwrap();
        transcript(&root, "s1", &cwd, "2026-03-01");
        let config = space::Config::default();
        take(&dir, &config, false).all(&[root]).unwrap();

        let reply = || Ok(r#"{"records":[]}"#);
        let script = vec![reply(), reply(), reply()];
        let model = Box::new(Scripted::new("fake:1", script));
        let chain = Chain::new(vec![model], &dir);
        let opts = Options {
            space_dir: &dir,
            machine: 7,
            language: "English",
            dry_run: false,
            now: time::now_secs(),
            judge: None,
            user_check: None,
            writer: Default::default(),
            pace: Default::default(),
        };
        crate::drain::run_locked(&opts, &chain).unwrap();

        assert_eq!(status(&dir), None);
        let index = Index::open(&dir).unwrap();
        let records = index.by_session("s1").unwrap();
        assert!(!records.is_empty());
        let ended = time::parse_iso_utc("2026-03-01T10:00:04Z").unwrap();
        assert!(records.iter().all(|r| r.hlc / 1000 == ended), "{records:?}");
    }

    #[test]
    fn a_refused_folder_or_one_that_is_gone_leaves_nothing() {
        let base = crate::newfile::scratch("old-sessions-fence");
        let (dir, root) = (base.join("space"), base.join("claude"));
        let (secret, gone) = (base.join("secret"), base.join("gone"));
        fs::create_dir_all(&dir).unwrap();
        fs::create_dir_all(&secret).unwrap();
        transcript(&root, "s1", &secret, "2026-03-01");
        transcript(&root, "s2", &gone, "2026-03-01");
        let rules = format!(
            "deny_paths = {}\ndeny_remotes = acme.example/*\n",
            secret.display()
        );
        fs::write(dir.join("config"), rules).unwrap();
        let config = space::read_config(&dir).unwrap();
        let found = take(&dir, &config, false).all(&[root]).unwrap();
        assert_eq!((found.sessions, found.refused), (0, 2));
        assert!(entries(&dir.join(QUEUE_DIR)).is_empty());
        assert!(entries(&dir.join(TMP_DIR)).is_empty());
    }

    #[test]
    fn a_line_past_the_limit_is_passed_over() {
        let mut from = BufReader::with_capacity(4, &b"short\nfar too long a line\nlast"[..]);
        let mut line = Vec::new();
        let mut got = Vec::new();
        while let Some(whole) = next_line(&mut from, &mut line, 8).unwrap() {
            got.push(whole.then(|| String::from_utf8(line.clone()).unwrap()));
        }
        assert_eq!(got, [Some("short\n".into()), None, Some("last".into())]);
    }
}
