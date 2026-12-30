//! The drain: turns spooled events into records (docs/DESIGN.md §3).
//!
//! One round:
//!
//! 1. Claims left behind by a dead process go back to the spool.
//! 2. Events are grouped by session. A session is ready when its turn has
//!    ended, when it has many events, or when its oldest event is old.
//! 3. A ready session is **claimed by rename** into a private directory.
//!    Rename succeeds for exactly one process, so two drains never work on
//!    the same event (a lock keeps a second round from starting at all).
//! 4. Its events are split by project and sent to the model in chunks whose
//!    size does not depend on how much is already stored.
//! 5. What the model returns is merged with what exists (§3.4) and appended
//!    to the log. The chunk's events then move to the archive at once, so a
//!    later failure never redoes a finished chunk.
//! 6. A session that fails goes back to the spool, behind those that wait.
//!    After three failures that may be its own fault (see [`Cause`]) it is
//!    parked and reported.

use std::collections::HashMap;
use std::path::Path;
use std::{fs, io};

use crate::capture::Kind;
use crate::chain::Chain;
use crate::index::Index;
use crate::pace::{self, Pace};
use crate::record::Version;
use crate::writer::Writer;
use crate::{kept_answer, space, spool, time, worth};

use events::{
    CLAIM_PREFIX, Event, Read, move_into, prune_archive, read_event, recover_stale_claims, release,
    stem,
};
use exchanges::exchanges_written;
use failures::{ATTEMPTS_DIR, Cause, Failures, set_back};
use session::{OUTSIDE_DIR, Session};

pub(crate) mod calls;
pub(crate) mod checks;
pub(crate) mod events;
pub(crate) mod exchanges;
mod failures;
pub(crate) mod merge;
pub(crate) mod process;
pub(crate) mod request;
pub(crate) mod session;
pub(crate) mod waiting;

pub use calls::{Calls, calls_by_day, calls_since};
pub use events::EVENT_RETENTION_DAYS;
pub(crate) use events::EVENTS_DIR;
pub(crate) use failures::PARKED_DIR;
pub use process::{Lock, exclusive, own_program, start_detached};
pub use waiting::{Health, Pending, pending};

/// A still-running turn is flushed once it has this many changes.
const MAX_EVENTS: usize = 40;
/// A session with changes is flushed when its newest event is this old.
const IDLE_SECS: u64 = 600;
/// A session with no change and no end is taken as it is after this long.
const ABANDONED_SECS: u64 = 24 * 3600;
/// A temporary file this old was left by a process that died.
const LEFTOVER_SECS: u64 = 3600;
const BAD_DIR: &str = ".bad";

#[derive(Debug, Default, PartialEq)]
pub struct Report {
    pub sessions: usize,
    pub calls: usize,
    /// Record versions written (or, in a dry run, that would be).
    pub records: usize,
    pub dropped: usize,
    pub parked: usize,
    /// Tokens of the calls that succeeded: input (cached included), the
    /// cached part of it, output.
    pub tokens: (u64, u64, u64),
    /// Why the round could not finish, if no backend could answer: from
    /// there on it called no model.
    pub no_model: Option<String>,
    /// Sessions that failed and went back to the spool.
    pub failed: usize,
    /// In a dry run: what would have been written.
    pub preview: Vec<Version>,
}

impl Report {
    fn add(&mut self, other: Report) {
        self.sessions += other.sessions;
        self.calls += other.calls;
        self.records += other.records;
        self.dropped += other.dropped;
        self.parked += other.parked;
        self.failed += other.failed;
        self.tokens.0 += other.tokens.0;
        self.tokens.1 += other.tokens.1;
        self.tokens.2 += other.tokens.2;
        self.no_model = other.no_model.or(self.no_model.take());
        self.preview.extend(other.preview);
    }
}

pub struct Options<'a> {
    pub space_dir: &'a Path,
    pub machine: u64,
    pub language: &'a str,
    pub dry_run: bool,
    /// Unix seconds.
    pub now: u64,
    /// Marks the records it doubts; `None` in a space that has not asked
    /// for a second opinion.
    pub judge: Option<&'a worth::Judge>,
    /// Must also find a record about the user to be a lasting rule the user
    /// stated; `None` in a space without a `user_check` line.
    pub user_check: Option<&'a worth::Judge>,
    pub writer: Writer,
    pub pace: Pace,
}

/// Runs one round over the spool of a space.
pub fn drain(opts: &Options, chain: &Chain) -> io::Result<Report> {
    round(opts, chain, false)
}

/// `alone` is true when the caller holds the space's drain lock: every claim
/// found then belongs to a drain that died, and goes back to the spool at
/// once instead of after half an hour.
fn round(opts: &Options, chain: &Chain, alone: bool) -> io::Result<Report> {
    let spool = opts.space_dir.join(space::SPOOL_DIR);
    let mut report = Report {
        no_model: pace::rest(opts, chain),
        ..Report::default()
    };
    recover_stale_claims(&spool, opts.now, alone);
    if !opts.dry_run {
        // Left by a process that was killed mid-write or mid-call.
        let not_temporary = |path: &Path| path.extension().is_none_or(|e| e != "tmp");
        crate::newfile::sweep(&spool, LEFTOVER_SECS, not_temporary);
        for dir in ["state/scratch", "state/codex-work", "state/claude-work"] {
            crate::newfile::sweep(&opts.space_dir.join(dir), LEFTOVER_SECS, |_| false);
        }
        // Half-written log segments and runs of killed writers: never read
        // (only finished names are), but they would pile up for ever.
        let mut dirs = vec![opts.space_dir.join("index/runs")];
        if let Ok(machines) = fs::read_dir(opts.space_dir.join("log")) {
            dirs.extend(machines.filter_map(Result::ok).map(|e| e.path()));
        }
        for dir in dirs {
            crate::newfile::sweep(&dir, LEFTOVER_SECS, not_temporary);
        }
    }

    let config = match space::read_config(opts.space_dir) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => space::Config::default(),
        config => config?,
    };
    let mut sessions: Vec<(String, Vec<Event>)> = Vec::new();
    for path in spool::list(&spool)? {
        match read_event(&path) {
            Read::Event(event) => match sessions.iter_mut().find(|(id, _)| *id == event.session) {
                Some((_, list)) => list.push(*event),
                None => sessions.push((event.session.clone(), vec![*event])),
            },
            // Set aside, not retried and not deleted.
            Read::Unknown => {
                let _ = move_into(&path, &spool.join(BAD_DIR));
            }
            // A read that failed says nothing about the file: it stays for
            // the next round.
            Read::Unreadable => {}
        }
    }
    if !opts.dry_run {
        // Turns that never ended. One that still waits may end later.
        let waits = |note: &Path| {
            let mut ids = sessions.iter().map(|(id, _)| space::safe_name(id));
            ids.any(|id| note.ends_with(id))
        };
        for dir in [OUTSIDE_DIR, ATTEMPTS_DIR] {
            crate::newfile::sweep(&opts.space_dir.join(dir), 7 * ABANDONED_SECS, waits);
        }
        // Words of the work: not kept longer than the work itself waits.
        crate::newfile::sweep(&opts.space_dir.join(kept_answer::DIR), 0, waits);
    }

    // One that failed waits from then on. Behind those that waited already:
    // a session that always times out does not take every round for itself.
    // Before those that come later: where the hourly limit leaves some over
    // in every round, it would not be asked for again.
    sessions.sort_by_cached_key(|(id, events)| {
        let first = events.first().map_or(0, |e| e.at);
        // An old session that was imported goes behind live work.
        let old = events
            .first()
            .is_some_and(|e| crate::old_sessions::is_old(&e.path));
        (old, first.max(Failures::of(opts.space_dir, id).last_at))
    });

    // Tells, when there is no model, what is written already.
    let mut written: Option<Index> = None;
    for (n, (id, mut events)) in sessions.into_iter().enumerate() {
        let changes = events.iter().filter(|e| e.kind == Kind::Change).count();
        // Idle is time since the newest event: a long turn that is still
        // going is not cut in two. And a session with a prompt but neither a
        // change nor an end waits: flushing it would archive the prompt
        // before the work it asked for arrives.
        let newest = events.iter().map(|e| e.at).max().unwrap_or(opts.now);
        let ended = events.iter().any(|e| e.kind == Kind::TurnEnd);
        let idle = opts.now.saturating_sub(newest) >= IDLE_SECS;
        // A turn cut short (Esc sends no Stop) or a read-only session never
        // ends and has no change: after a day it is taken as it is, or it
        // would be read again on every round for ever.
        let abandoned = opts.now.saturating_sub(newest) >= ABANDONED_SECS;
        // Only a model has to take a long turn in parts.
        let in_parts = changes >= MAX_EVENTS || (idle && changes > 0);
        let ready = ended || abandoned || (in_parts && opts.writer.needs_model());
        if !ready {
            continue;
        }

        // A prompt typed after the last end opens the next turn, and waits
        // for it with all that follows: taken now, the question would be
        // missing from the exchange of its answer. Without a model all that
        // follows waits: it would be recorded nowhere.
        if let Some(end) = events.iter().rposition(|e| e.kind == Kind::TurnEnd)
            && let Some(next) = events[end..]
                .iter()
                .skip(1)
                .position(|e| e.kind == Kind::Prompt || !opts.writer.needs_model())
        {
            events.truncate(end + 1 + next);
        }

        // A part whose answers are kept is finished before what came later.
        if report.no_model.is_none()
            && let Some(last) = kept_answer::last_event(opts.space_dir, &id)
            && let Some(at) = events.iter().rposition(|e| stem(e) == last)
        {
            events.truncate(at + 1);
        }

        // Without a model only the exchanges can be written. A session that
        // has its own waits where it is: in a long outage every event would
        // be moved there and back once a minute.
        if report.no_model.is_some() {
            if written.is_none() {
                written = Some(Index::open(opts.space_dir)?);
            }
            if let Some(index) = &mut written
                && exchanges_written(index, &id, &events)?
            {
                continue;
            }
        }

        // What the space has come to refuse since is not sent, and closes
        // the session as it would at the hook.
        match crate::hook::refused_since(events.iter().map(|e| &e.event), &config) {
            Ok(None) => {}
            Ok(Some(_)) if opts.dry_run => continue,
            Ok(Some(rule)) => {
                crate::hook::refuse(opts.space_dir, &id, &rule);
                for event in &events {
                    let day = &time::iso_utc(opts.now)[..10];
                    move_into(&event.path, &opts.space_dir.join(EVENTS_DIR).join(day))?;
                }
                Failures::settle(opts.space_dir, &id);
                continue;
            }
            // The disk did not answer: asked again in the next round.
            Err(()) => {
                report.failed += 1;
                continue;
            }
        }

        // Claim: whichever process renames a file owns it.
        let claim = spool.join(format!(
            "{CLAIM_PREFIX}{}-{:x}-{n}",
            std::process::id(),
            crate::time::random_u64()
        ));
        fs::create_dir_all(&claim)?;
        let mut claimed = Vec::new();
        for mut event in events {
            let to = claim.join(event.path.file_name().unwrap_or_default());
            if fs::rename(&event.path, &to).is_ok() {
                event.path = to;
                claimed.push(event);
            }
        }
        if claimed.is_empty() {
            let _ = fs::remove_dir(&claim);
            continue;
        }

        report.sessions += 1;
        let result = Session {
            opts,
            chain,
            id: id.clone(),
            report: &mut report,
            hlc: 0,
            worked_at: 0,
            last_event: String::new(),
            first_end: String::new(),
            asked: String::new(),
            begun: false,
            outside: false,
            branches: HashMap::new(),
            answers: Vec::new(),
            heard: Vec::new(),
            written: Vec::new(),
            outdated: Vec::new(),
        }
        .run(claimed);
        match result {
            Ok(()) => {
                if opts.dry_run {
                    release(&claim, &spool);
                } else {
                    // Anything left became records but could not be moved
                    // to the archive. It is set aside, not run a second time.
                    release(&claim, &spool.join(BAD_DIR));
                }
            }
            Err(fail) => {
                set_back(opts, &mut report, &id, &claim, &fail);
                // When the model may be at fault the others go on without
                // one, since their exchanges need none, and are asked for
                // before this session in the next round.
                if !fail.cause.model_works() {
                    report.no_model = Some(fail.why);
                }
                // Without a disk nothing goes on.
                if matches!(fail.cause, Cause::Store) {
                    break;
                }
            }
        }
    }
    if !opts.dry_run {
        prune_archive(opts.space_dir, opts.now);
        crate::antigravity::prune(opts.space_dir, opts.now);
    }
    Ok(report)
}

/// Rounds one locked drain makes at most, so that a session whose turn ended
/// while the spool was being read is not left for the next trigger.
const MAX_ROUNDS: usize = 5;

/// Runs [`drain`] unless another drain of this space is running. The lock
/// keeps several processes from calling the model at once and tells a drain
/// that the claims it finds are orphans. Returns `None` when another drain
/// holds the lock.
pub fn run_locked(opts: &Options, chain: &Chain) -> io::Result<Option<Report>> {
    let Some(_lock) = exclusive(opts.space_dir)? else {
        return Ok(None);
    };
    // Not over events that an erasure has still to remove.
    if !crate::erase::caught_up(opts.space_dir, crate::sync::exclusive)? {
        return Ok(None);
    }
    let mut total = Report::default();
    let mut result = Ok(());
    for n in 0..MAX_ROUNDS {
        match round(opts, chain, true) {
            Ok(report) => {
                let worked = report.sessions > 0 && report.failed == 0 && report.no_model.is_none();
                let healthy = report.failed == 0 && report.no_model.is_none();
                total.add(report);
                // Old sessions come in one part at a time, behind live work.
                let more = healthy && !opts.dry_run && n + 1 < MAX_ROUNDS;
                if more && crate::old_sessions::feed(opts.space_dir) {
                    continue;
                }
                if !worked || opts.dry_run {
                    break;
                }
            }
            Err(e) => {
                result = Err(e);
                break;
            }
        }
    }
    if total.calls > 0 && !opts.dry_run {
        opts.pace.note(opts.space_dir, opts.now);
    }
    // A backup that went a day unused is tried once with a small request,
    // so a lost sign-in or a refused key shows before it is needed. A dry
    // run or a drain that failed leaves it.
    if result.is_ok() && !opts.dry_run {
        chain.check_idle(opts.now, &|reply| {
            crate::prompt::parse(reply, false, 0).map(|_| ())
        });
        // Small old log segments become larger ones (docs/DESIGN.md §4.1).
        // A failure leaves the log as it was; the next drain tries again.
        let _ = crate::log::compact(opts.space_dir, &crate::log::Policy::default());
    }
    result.map(|()| Some(total))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::capture;
    use crate::chain::Class;
    use crate::chain::tests::Scripted;
    use crate::drain::calls::CALLS_FILE;
    use crate::drain::exchanges::words_alone;
    use crate::json;
    use crate::json::Value;
    use crate::log;
    use crate::record;
    use crate::record::CAPTURED;
    use crate::record::EXCHANGE;
    use crate::record::id_hex;
    use std::path::PathBuf;

    pub(super) const NOW: u64 = 1_795_427_887;

    pub(crate) fn temp_space() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "quipu-drain-test-{}-{:x}",
            std::process::id(),
            crate::time::random_u64()
        ));
        fs::create_dir_all(dir.join(space::SPOOL_DIR)).unwrap();
        dir
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn spool(
        space: &Path,
        n: usize,
        session: &str,
        kind: &str,
        tool: &str,
        target: &str,
        input: &str,
        output: &str,
    ) {
        let body = capture::Event {
            agent: "claude".into(),
            kind: Kind::parse(kind).unwrap(),
            session: session.into(),
            cwd: "/nowhere".into(),
            tool: tool.into(),
            target: target.into(),
            input: input.into(),
            output: output.into(),
            outside: false,
            program: false,
            failed: false,
            at: NOW - 60 + n as u64,
        }
        .to_json();
        fs::write(
            space
                .join(space::SPOOL_DIR)
                .join(format!("{n:020}-1-aaaa.json")),
            body,
        )
        .unwrap();
    }

    /// A prompt as the hook writes it down, whoever wrote it.
    pub(super) fn handed(space: &Path, n: usize, text: &str) {
        let text = json::to_string(&Value::Str(text.to_string()));
        let members = format!(r#""hook_event_name":"UserPromptSubmit","prompt":{text}"#);
        hooked(space, n, &members);
    }

    /// What the hook makes of a payload with these members.
    pub(super) fn hooked(space: &Path, n: usize, members: &str) {
        hooked_by("claude", space, n, members);
    }

    pub(super) fn hooked_by(agent: &str, space: &Path, n: usize, members: &str) {
        let payload = format!(r#"{{"session_id":"s1","cwd":"/nowhere",{members}}}"#);
        let payload = json::parse(&payload).unwrap();
        let event = capture::from_payload(agent, &payload, &[], NOW - 60 + n as u64).unwrap();
        let file = format!("{n:020}-1-aaaa.json");
        fs::write(space.join(space::SPOOL_DIR).join(file), event.to_json()).unwrap();
    }

    /// A turn: a prompt, two edits, the end.
    pub(crate) fn turn(space: &Path, session: &str, first: usize) {
        spool(
            space,
            first,
            session,
            "prompt",
            "",
            "",
            "make the hook fast",
            "",
        );
        spool(
            space,
            first + 1,
            session,
            "event",
            "Edit",
            "/nowhere/src/spool.rs",
            "- sync_all\n+ rename only",
            "",
        );
        spool(
            space,
            first + 2,
            session,
            "event",
            "Bash",
            "",
            "cargo test",
            "ok",
        );
        spool(space, first + 3, session, "turn_end", "", "", "", "Done.");
    }

    pub(crate) const REPLY: &str = r#"{"records":[{"kind":"decision","title":"Hook does not fsync","what":"The capture hook renames the spool file without a flush.","why":"A flush costs milliseconds per tool call.","keywords":["fsync","spool"],"topic_key":"decision/hook-fsync","sources":[1]},
      {"kind":"config","title":"Tests run with cargo test","what":"The project is tested with cargo test.","sources":[2]}],
      "summary":{"goal":"Make the hook fast","accomplished":["Removed the flush"],"files":["src/spool.rs"]}}"#;

    pub(super) fn opts(space: &Path, dry_run: bool) -> Options<'_> {
        Options {
            space_dir: space,
            machine: 7,
            language: "English",
            dry_run,
            now: NOW,
            judge: None,
            user_check: None,
            writer: Writer::Model,
            pace: Pace::default(),
        }
    }

    /// A round `minutes` later.
    pub(crate) fn opts_after(space: &Path, minutes: u64) -> Options<'_> {
        Options {
            now: NOW + 60 * minutes,
            ..opts(space, false)
        }
    }

    pub(super) fn chain(space: &Path, script: Vec<Result<&str, Class>>) -> Chain {
        Chain::new(vec![Box::new(Scripted::new("fake:1", script))], space)
    }

    pub(super) fn titles(space: &Path) -> Vec<String> {
        let index = Index::open(space).unwrap();
        let mut out: Vec<String> = index
            .by_session("s1")
            .unwrap()
            .into_iter()
            .filter(|r| !r.deleted && !words_alone(r))
            .map(|r| r.title)
            .collect();
        out.sort();
        out
    }

    pub(super) fn files(dir: &Path) -> usize {
        spool::list(dir).unwrap().len()
    }

    #[test]
    fn a_finished_turn_becomes_records_and_its_events_are_archived() {
        let space = temp_space();
        turn(&space, "s1", 1);
        let report = drain(&opts(&space, false), &chain(&space, vec![Ok(REPLY)])).unwrap();
        assert_eq!(
            (
                report.sessions,
                report.calls,
                report.records,
                report.parked,
                report.failed
            ),
            (1, 1, 3, 0, 0)
        );
        assert_eq!(
            titles(&space),
            [
                "Hook does not fsync",
                "Session summary: Make the hook fast",
                "Tests run with cargo test"
            ]
        );

        let record = Index::open(&space)
            .unwrap()
            .by_prefix(&id_hex(record::keyed_id(&["", "decision/hook-fsync"])))
            .unwrap()
            .unwrap();
        assert_eq!(
            (
                record.origin.as_str(),
                record.machine,
                record.session.as_str(),
                record.sources.len()
            ),
            ("captured", 7, "s1", 1)
        );
        assert!(
            record.sources[0].starts_with("00000000000000000002"),
            "sources name the event files: {:?}",
            record.sources
        );

        assert_eq!(files(&space.join(space::SPOOL_DIR)), 0);
        assert_eq!(
            files(&space.join(EVENTS_DIR).join(&time::iso_utc(NOW)[..10])),
            4
        );
        let calls = fs::read_to_string(space.join(CALLS_FILE)).unwrap();
        assert!(
            calls.lines().count() == 1
                && calls.contains("\"records\":3")
                && calls.contains("\"backend\":\"fake:1\"")
        );
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn what_was_refused_after_its_capture_is_neither_sent_nor_recorded() {
        let space = temp_space();
        turn(&space, "s1", 1);
        turn(&space, "s2", 11);
        let work = space.join("work");
        let file = work.join("a.rs").display().to_string();
        spool(&space, 5, "s1", "event", "Edit", &file, "+ a", "");
        fs::write(
            space.join("config"),
            format!("deny_paths = {}\n", work.display()),
        )
        .unwrap();
        let dry = drain(&opts(&space, true), &chain(&space, vec![Ok(REPLY)])).unwrap();
        assert_eq!((dry.sessions, files(&space.join("spool"))), (1, 9));
        let report = drain(&opts(&space, false), &chain(&space, vec![Ok(REPLY)])).unwrap();
        assert_eq!((report.sessions, report.failed), (1, 0));
        assert_eq!(titles(&space), [""; 0]);
        assert_eq!(files(&space.join("spool")), 0);
        let closed = crate::hook::closed(&space);
        assert_eq!(closed.len(), 1);
        assert_eq!(closed[0].session, "s1");
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn a_damaged_index_file_does_not_stop_the_writing() {
        let space = temp_space();
        for n in 1..=4u64 {
            let earlier = Version {
                id: u128::from(n),
                hlc: n,
                machine: 7,
                kind: "config".into(),
                origin: CAPTURED.into(),
                session: "s0".into(),
                title: format!("Hook setting {n}"),
                what: "The hook has a setting.".into(),
                ..Version::default()
            };
            log::append(&space, 7, &[earlier]).unwrap();
        }
        Index::open(&space).unwrap().maintain().unwrap();
        crate::index::damage_runs(&space);
        turn(&space, "s1", 1);
        let report = drain(&opts(&space, false), &chain(&space, vec![Ok(REPLY)])).unwrap();
        assert_eq!((report.records, report.no_model), (3, None));
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn a_running_turn_waits_and_a_dry_run_writes_nothing() {
        let space = temp_space();
        spool(&space, 1, "s1", "event", "Edit", "/nowhere/a.rs", "+x", "");
        let report = drain(&opts(&space, false), &chain(&space, vec![Ok(REPLY)])).unwrap();
        assert_eq!(
            (report.sessions, files(&space.join(space::SPOOL_DIR))),
            (0, 1),
            "one fresh event is not a ready session"
        );

        turn(&space, "s1", 2);
        let report = drain(&opts(&space, true), &chain(&space, vec![Ok(REPLY)])).unwrap();
        assert_eq!((report.records, report.preview.len()), (3, 4));
        assert!(
            titles(&space).is_empty() && exchanges(&space, "s1") == 0,
            "a dry run must not write records"
        );
        assert_eq!(
            files(&space.join(space::SPOOL_DIR)),
            5,
            "a dry run must give every event back"
        );
        let silent = chain(&space, vec![Err(Class::Transient)]);
        drain(&opts(&space, true), &silent).unwrap();
        assert!(!space.join(ATTEMPTS_DIR).exists(), "nor count a failure");
        fs::remove_dir_all(&space).unwrap();
    }

    /// A turn (see [`turn`]) whose last message is worth keeping. Its end is
    /// not in the lines that other sessions are shown of it.
    pub(super) fn long_turn(space: &Path, session: &str, first: usize) {
        turn(space, session, first);
        let answer = "The spool file is renamed and never flushed to the disk. ".repeat(3);
        let answer = format!("{answer}Signed: {session}.");
        spool(space, first + 3, session, "turn_end", "", "", "", &answer);
    }

    pub(super) fn exchanges(space: &Path, session: &str) -> usize {
        let records = Index::open(space).unwrap().by_session(session).unwrap();
        records.iter().filter(|r| r.kind == EXCHANGE).count()
    }

    #[test]
    fn a_session_with_no_end_and_no_change_is_open_and_left_for_a_day() {
        let space = temp_space();
        spool(&space, 1, "cut", "prompt", "", "", "look at this", "");
        spool(&space, 2, "cut", "touch", "Read", "/nowhere/a.rs", "", "");
        spool(&space, 3, "busy", "prompt", "", "", "fix it", "");
        spool(&space, 4, "busy", "event", "Edit", "/nowhere/a.rs", "", "");
        let open = |id: &str| {
            pending(&space, 100)
                .iter()
                .find(|p| p.session == id)
                .unwrap()
                .open
        };
        assert!(open("cut") && !open("busy"));
        // Ten minutes of silence take the session with a change, not the other.
        let mut later = opts(&space, false);
        later.now = NOW + IDLE_SECS;
        let report = drain(&later, &chain(&space, vec![])).unwrap();
        assert_eq!(report.sessions, 1);
        assert!(open("cut"));
        later.now = NOW + ABANDONED_SECS;
        drain(&later, &chain(&space, vec![])).unwrap();
        assert!(pending(&space, 100).iter().all(|p| p.session != "cut"));
        fs::remove_dir_all(&space).unwrap();
    }

    /// A repository for a test; without a name it has no remote.
    pub(super) fn repository(base: &Path, folder: &str, remote: Option<&str>) -> PathBuf {
        let root = base.join(folder);
        fs::create_dir_all(root.join(".git")).unwrap();
        let config = remote.map_or("[core]\n".to_string(), |name| {
            format!("[remote \"origin\"]\n\turl = https://github.com/acme/{name}.git\n")
        });
        fs::write(root.join(".git/config"), config).unwrap();
        root
    }

    /// Keeps the prompts it is sent and answers each with [`REPLY`].
    pub(super) struct Listening(pub(super) std::rc::Rc<std::cell::RefCell<Vec<String>>>);

    impl crate::chain::Backend for Listening {
        fn name(&self) -> &str {
            "fake:ear"
        }
        fn provider(&self) -> &str {
            "fake"
        }
        fn call(
            &self,
            _system: &str,
            user: &str,
        ) -> Result<crate::chain::Reply, crate::chain::Failure> {
            self.0.borrow_mut().push(user.to_string());
            Ok(crate::chain::Reply {
                text: REPLY.into(),
                input_tokens: 1,
                cached_tokens: 0,
                output_tokens: 1,
            })
        }
    }
}
