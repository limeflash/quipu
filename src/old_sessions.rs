//! `quipu import sessions`: the transcripts of past sessions, taken as the
//! hook would have taken them (docs/DESIGN.md §2.4).
//!
//! What is read waits in a queue of its own, not in the spool: a drain moves
//! one part in at a time, behind live work.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::capture;
use crate::cli::{Args, fail, open_space};
use crate::drain::events::captured_at;
use crate::drain::session::MAX_BATCH_CHARS;
use crate::drain::{EVENT_RETENTION_DAYS, EVENTS_DIR, Lock, PARKED_DIR};
use crate::index::Index;
use crate::{
    agents, coverage, freeze, helper_commands, hook, log, newfile, project, record, space, spool,
    time,
};

pub const QUEUE_DIR: &str = "state/old-sessions/queue";
/// Sessions something of was erased, a name each: never taken again.
const ERASED_FILE: &str = "state/old-sessions/erased";
/// A file for each session gone through: the end of its last turn, then the
/// lines it held.
const DONE_DIR: &str = "state/old-sessions/done";
pub const TMP_DIR: &str = "state/old-sessions/tmp";
const LOCK_FILE: &str = "state/old-sessions/lock";
/// A part ends at the first turn end past this many events, and a turn that
/// never ends is cut at five times as many.
const PART_EVENTS: usize = 200;
/// A transcript written this lately may be of a session that still runs.
const RUNNING: Duration = Duration::from_secs(600);
/// How far a captured event may lie from the turn that made it.
const BEFORE: u64 = 5;
const AFTER: u64 = 10;
/// The end of the name of an imported event's file.
const OLD: &str = "-old";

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
    /// Turns of sessions taken in part that the memory had already.
    had: usize,
    /// Left out: taken before, captured live, refused, maybe running.
    taken: usize,
    live: usize,
    refused: usize,
    running: usize,
    /// Left out whole.
    forgotten: usize,
    erased: usize,
    /// Lines over the hook's limit for one payload, or not text.
    lines_skipped: usize,
    unreadable: usize,
}

pub fn run(args: &Args) -> i32 {
    let usage = "usage: quipu import sessions claude --space <name> [--since YYYY-MM-DD] [--project <key>] [--dry-run | --cancel]";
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
    if args.has("cancel") {
        return match cancel(&dir) {
            Ok(count) => {
                println!(
                    "{count} old session(s) taken out of the queue; what is in the spool stays"
                );
                0
            }
            Err(e) => fail(&format!("cancel failed: {e}")),
        };
    }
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
    if found.had > 0 {
        println!(
            "in these, {} turn(s) the memory has already stay out",
            found.had
        );
    }
    println!(
        "left out: {} taken before, {} captured live, {} refused by the space, {} maybe still running",
        found.taken, found.live, found.refused, found.running
    );
    if found.forgotten + found.erased > 0 {
        println!(
            "left out whole: {} session(s) with a forgotten record, {} with something erased",
            found.forgotten, found.erased
        );
    }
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

/// What the memory already holds of a session.
#[derive(Default)]
struct Known {
    /// When its captured events came, from the event files and from what the
    /// records were made of.
    times: Vec<u64>,
    records: bool,
    /// One of its records was forgotten, or something of it erased: none of
    /// it may come back.
    forgotten: bool,
    erased: bool,
}

impl Known {
    fn any(&self) -> bool {
        self.records || self.erased || self.forgotten || !self.times.is_empty()
    }

    /// Whether the turn from `start` to `end` is in the memory. Before
    /// `horizon` the event files are gone, and a turn without a record looks
    /// like one that was never captured: between captured turns it counts.
    fn covers(&self, start: u64, end: u64, horizon: u64) -> bool {
        let near = |t: &u64| *t + BEFORE >= start && *t <= end + AFTER;
        let first = self.times.iter().min();
        let last = self.times.iter().max();
        let inside = first.is_some_and(|t| *t <= start) && last.is_some_and(|t| *t >= end);
        // Records that say nothing of their time: the whole session.
        self.forgotten
            || self.erased
            || (self.records && self.times.is_empty())
            || self.times.iter().any(near)
            || (end < horizon && inside)
    }
}

/// The times of every event file under `dir`, by session.
fn times_in(dir: &Path, out: &mut HashMap<String, Known>) {
    for path in entries(dir) {
        if path.is_dir() {
            times_in(&path, out);
        } else if let Some(event) = fs::read_to_string(&path)
            .ok()
            .and_then(|text| capture::Event::from_json(&text))
        {
            out.entry(event.session).or_default().times.push(event.at);
        }
    }
}

/// The sessions with a record that is forgotten now. The index does not give
/// these out, so the log is read.
fn forgotten(space_dir: &Path) -> io::Result<HashSet<String>> {
    let mut newest: HashMap<u128, ((u64, u64), bool, String)> = HashMap::new();
    log::visit(space_dir, &|_| false, &mut |_, read| {
        for v in log::decode(&read?).0 {
            let at = v.identity();
            if newest.get(&v.id).is_none_or(|(seen, ..)| *seen < at) {
                newest.insert(v.id, (at, v.deleted, v.session));
            }
        }
        Ok(())
    })?;
    let gone = newest.into_values().filter(|(_, deleted, _)| *deleted);
    Ok(gone.map(|(.., session)| session).collect())
}

/// A session's marker.
struct Done {
    until: u64,
    lines: Vec<u64>,
    written: SystemTime,
}

fn read_done(path: &Path) -> Option<Done> {
    let text = fs::read_to_string(path).ok()?;
    let written = fs::metadata(path).and_then(|m| m.modified());
    let mut words = text.lines();
    Some(Done {
        until: words.next().and_then(|w| w.parse().ok()).unwrap_or(0),
        lines: words
            .filter_map(|w| u64::from_str_radix(w, 16).ok())
            .collect(),
        written: written.unwrap_or(UNIX_EPOCH),
    })
}

fn write_done(space_dir: &Path, name: &str, until: u64, lines: &HashSet<u64>) -> io::Result<()> {
    let mut body = format!("{until}\n");
    for line in lines {
        body.push_str(&format!("{line:x}\n"));
    }
    fs::create_dir_all(space_dir.join(DONE_DIR))?;
    newfile::replace_private(&space_dir.join(DONE_DIR).join(name), &body)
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

/// The turn being read.
#[derive(Default)]
struct Turn {
    start: u64,
    end: u64,
    events: usize,
    bytes: usize,
    files: Vec<PathBuf>,
}

/// One session on its way into the queue.
#[derive(Default)]
struct Pass {
    /// The folder the session began in, and the first turn taken.
    cwd: String,
    first: u64,
    /// The end of its last turn, taken or not.
    last: u64,
    seq: u64,
    part: usize,
    in_part: usize,
    events: usize,
    turns: usize,
    bytes: usize,
    had: usize,
    turn: Turn,
    lines: HashSet<u64>,
    refused: bool,
}

/// One transcript and what is held of its session.
struct Session<'a> {
    name: String,
    id: &'a str,
    tmp: PathBuf,
    known: Known,
    until: u64,
}

impl Take<'_> {
    fn all(&self, roots: &[PathBuf]) -> io::Result<Found> {
        let _lock = if self.dry_run {
            None
        } else {
            let lock = take_lock(self.dir)?;
            // Left by an import that was killed.
            let _ = fs::remove_dir_all(self.dir.join(TMP_DIR));
            Some(lock)
        };
        let mut known = HashMap::new();
        for dir in [space::SPOOL_DIR, PARKED_DIR, EVENTS_DIR] {
            times_in(&self.dir.join(dir), &mut known);
        }
        let queued: HashSet<String> = entries(&self.dir.join(QUEUE_DIR))
            .iter()
            .filter_map(|p| queued_session(p))
            .collect();
        // Who holds each line already.
        let mut seen = HashMap::new();
        for path in entries(&self.dir.join(DONE_DIR)) {
            let owner = path.file_name().unwrap_or_default().to_string_lossy();
            for line in read_done(&path).map(|d| d.lines).unwrap_or_default() {
                seen.insert(line, owner.to_string());
            }
        }
        let mut index = Index::open(self.dir)?;
        let erased = barred(self.dir)?;
        let forgotten = forgotten(self.dir)?;
        let mut files = Vec::new();
        for file in roots
            .iter()
            .flat_map(|r| entries(r))
            .flat_map(|f| entries(&f))
        {
            if file.extension().is_none_or(|e| e != "jsonl") {
                continue;
            }
            let Some(id) = file.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let id = id.to_string();
            let mut held: Known = known.remove(&id).unwrap_or_default();
            held.erased = erased.contains(&space::safe_name(&id));
            held.forgotten = forgotten.contains(&id);
            for record in index.ask(|i| i.by_session(&id))? {
                held.records = true;
                let times = record.sources.iter().filter_map(|s| captured_at(s));
                held.times.extend(times.map(|nanos| nanos / 1_000_000_000));
            }
            let changed = fs::metadata(&file).and_then(|m| m.modified()).ok();
            files.push((!held.any(), changed, file, id, held));
        }
        // Captured sessions first, then oldest: a line that two hold is
        // judged where the memory knows it, else in the one written first.
        files.sort_by(|a, b| (a.0, a.1, &a.2).cmp(&(b.0, b.1, &b.2)));
        let mut found = Found::default();
        for (_, changed, file, id, held) in files {
            let name = space::safe_name(&id);
            let done = read_done(&self.dir.join(DONE_DIR).join(&name));
            let Some(changed) = changed else {
                found.unreadable += 1;
                continue;
            };
            // Gone through before, and not written since.
            let same = done
                .as_ref()
                .is_some_and(|d| d.until > 0 && changed <= d.written);
            if same || queued.contains(&name) {
                found.taken += 1;
            } else if SystemTime::now()
                .duration_since(changed)
                .is_ok_and(|age| age < RUNNING)
            {
                found.running += 1;
            } else {
                let session = Session {
                    tmp: self.dir.join(TMP_DIR).join(&name),
                    name,
                    id: &id,
                    known: held,
                    until: done.map_or(0, |d| d.until),
                };
                self.session(&file, &session, &mut seen, &mut found)?;
            }
        }
        Ok(found)
    }

    /// Reads one transcript into the queue, whole or not at all.
    fn session(
        &self,
        file: &Path,
        session: &Session,
        seen: &mut HashMap<u64, String>,
        found: &mut Found,
    ) -> io::Result<()> {
        let Ok(open) = fs::File::open(file) else {
            found.unreadable += 1;
            return Ok(());
        };
        let tmp = &session.tmp;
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
                    let _ = fs::remove_dir_all(tmp);
                    return Ok(());
                }
            };
            match std::str::from_utf8(&line) {
                Ok(text) if whole => {
                    let payloads = frozen.push_line(text, |uuid| {
                        let line = record::keyed_id(&[uuid]) as u64;
                        let other = seen.get(&line).is_some_and(|o| *o != session.name);
                        if !other {
                            pass.lines.insert(line);
                        }
                        other
                    });
                    for payload in payloads {
                        self.payload(&payload, session, &mut pass)?;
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
                self.payload(&payload, session, &mut pass)?;
            }
            self.turn_ends(session, &mut pass)?;
        }
        let wanted = self.project.is_none_or(|key| {
            let own = project::key_for(Path::new(&pass.cwd)).project(self.config.machine_id);
            own.eq_ignore_ascii_case(key)
        });
        if pass.refused {
            found.refused += 1;
        } else if wanted && pass.last >= self.since {
            // Erased while it was read: none of it enters.
            if pass.events > 0 && barred(self.dir)?.contains(&session.name) {
                found.erased += 1;
                let _ = fs::remove_dir_all(tmp);
                return Ok(());
            }
            if session.known.erased {
                found.erased += 1;
            } else if session.known.forgotten {
                found.forgotten += 1;
            } else if pass.events > 0 {
                found.sessions += 1;
                found.turns += pass.turns;
                found.events += pass.events;
                found.bytes += pass.bytes;
                found.calls += pass.bytes.div_ceil(MAX_BATCH_CHARS).max(1);
                found.had += pass.had;
            } else if session.until > 0 {
                found.taken += 1;
            } else if pass.had > 0 {
                found.live += 1;
            }
            for line in &pass.lines {
                seen.insert(*line, session.name.clone());
            }
            if !self.dry_run {
                if pass.events > 0 {
                    let queue = self.dir.join(QUEUE_DIR);
                    fs::create_dir_all(&queue)?;
                    let _ = fs::remove_dir(tmp.join("turn"));
                    // The name sorts by when what is taken began: oldest first.
                    fs::rename(
                        tmp,
                        queue.join(format!("{:020}-{}", pass.first, session.name)),
                    )?;
                }
                if pass.last > 0 {
                    let until = pass.last.max(session.until);
                    write_done(self.dir, &session.name, until, &pass.lines)?;
                }
            }
        }
        let _ = fs::remove_dir_all(tmp);
        Ok(())
    }

    /// What the hook does with a payload, but for where the event goes.
    fn payload(
        &self,
        payload: &crate::json::Value,
        session: &Session,
        pass: &mut Pass,
    ) -> io::Result<()> {
        let stop = payload.str_at("hook_event_name") == Some("Stop");
        let at = match payload.get(capture::AT_FIELD) {
            Some(crate::json::Value::Num(at)) if *at > 0.0 => *at as u64,
            _ => return Ok(()),
        };
        if let Some(captured) = capture::read_payload("claude", payload, &self.private, at) {
            let mut event = captured.event;
            // The file names the session, whatever a copied line inside says.
            event.session = session.id.to_string();
            let admitted =
                hook::admits(&event, &captured.raw, self.config, self.dir, !self.dry_run);
            pass.refused |= !admitted;
            if pass.cwd.is_empty() {
                pass.cwd = event.cwd.clone();
            }
            capture::mark_outside(&mut event, &captured.raw);
            let mode = helper_commands::Mode::of(self.config);
            if !pass.refused
                && !captured.private
                && helper_commands::keep(mode, &mut event, &captured.raw)
            {
                let turn = &mut pass.turn;
                if turn.events == 0 {
                    turn.start = at;
                }
                turn.end = turn.end.max(at);
                turn.events += 1;
                turn.bytes += event.input.len() + event.output.len() + event.target.len();
                if !self.dry_run {
                    let dir = session.tmp.join("turn");
                    fs::create_dir_all(&dir)?;
                    pass.seq += 1;
                    // Events of one second keep their order in the name.
                    let nanos = u128::from(at) * 1_000_000_000 + u128::from(pass.seq);
                    let stem = format!("{}{OLD}", newfile::stem(nanos));
                    spool::write_named(&dir, &stem, &event.to_json())?;
                    turn.files.push(dir.join(format!("{stem}.json")));
                }
            }
        }
        if stop && !pass.refused {
            self.turn_ends(session, pass)?;
        }
        Ok(())
    }

    /// Takes the turn read, unless the memory has it.
    fn turn_ends(&self, session: &Session, pass: &mut Pass) -> io::Result<()> {
        let turn = std::mem::take(&mut pass.turn);
        if turn.events == 0 {
            return Ok(());
        }
        pass.last = pass.last.max(turn.end);
        let horizon = time::now_secs().saturating_sub(EVENT_RETENTION_DAYS * 86_400);
        if turn.end <= session.until || session.known.covers(turn.start, turn.end, horizon) {
            pass.had += 1;
            for file in &turn.files {
                fs::remove_file(file)?;
            }
            return Ok(());
        }
        if pass.events == 0 {
            pass.first = turn.start;
        }
        pass.events += turn.events;
        pass.turns += 1;
        pass.bytes += turn.bytes;
        // A turn that never ends is cut, so a drain can hold a part.
        for file in &turn.files {
            if pass.in_part >= 5 * PART_EVENTS {
                (pass.part, pass.in_part) = (pass.part + 1, 0);
            }
            let part = session.tmp.join(format!("{:05}", pass.part));
            fs::create_dir_all(&part)?;
            fs::rename(file, part.join(file.file_name().unwrap_or_default()))?;
            pass.in_part += 1;
        }
        if pass.in_part >= PART_EVENTS {
            (pass.part, pass.in_part) = (pass.part + 1, 0);
        }
        Ok(())
    }
}

/// The lock of whoever reads old sessions, `None` while one does.
pub fn hold(space_dir: &Path) -> io::Result<Option<Lock>> {
    Lock::take(&space_dir.join(LOCK_FILE))
}

/// A list that cannot be read stops an import: it may name anything.
fn barred(space_dir: &Path) -> io::Result<HashSet<String>> {
    match fs::read_to_string(space_dir.join(ERASED_FILE)) {
        Ok(text) => Ok(text.lines().map(str::to_string).collect()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(HashSet::new()),
        Err(e) => Err(e),
    }
}

/// Notes the sessions `ids` and those of the event files as erased from. Only
/// their names are kept.
pub fn bar<'a>(
    space_dir: &Path,
    ids: impl Iterator<Item = &'a str>,
    events: &[PathBuf],
) -> io::Result<()> {
    let mut all = barred(space_dir)?;
    let before = all.len();
    let of_events = events.iter().filter_map(|path| {
        let text = fs::read_to_string(path).ok()?;
        Some(capture::Event::from_json(&text)?.session)
    });
    let ids = ids.map(str::to_string).chain(of_events);
    all.extend(
        ids.filter(|id| !id.is_empty())
            .map(|id| space::safe_name(&id)),
    );
    if all.len() == before {
        return Ok(());
    }
    fs::create_dir_all(space_dir.join(QUEUE_DIR))?;
    let body: String = all.iter().map(|name| format!("{name}\n")).collect();
    newfile::replace_private(&space_dir.join(ERASED_FILE), &body)
}

/// Takes what waits of the erased sessions out of the queue.
pub fn drop_barred(space_dir: &Path) -> io::Result<()> {
    let barred = barred(space_dir)?;
    let queued = entries(&space_dir.join(QUEUE_DIR));
    let reading = entries(&space_dir.join(TMP_DIR));
    let of_barred = |path: &PathBuf| {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        queued_session(path).is_some_and(|s| barred.contains(&s)) || barred.contains(&*name)
    };
    for path in queued.iter().chain(&reading).filter(|p| of_barred(p)) {
        fs::remove_dir_all(path)?;
    }
    Ok(())
}

fn take_lock(space_dir: &Path) -> io::Result<Lock> {
    hold(space_dir)?.ok_or_else(|| io::Error::other("another import of this space is running"))
}

/// The session a folder of the queue holds.
fn queued_session(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_str()?;
    Some(name.split_once('-')?.1.to_string())
}

/// Empties the queue of old sessions and says how many there were. Their
/// turns may be taken again; a part already in the spool stays there.
fn cancel(space_dir: &Path) -> io::Result<usize> {
    let _lock = take_lock(space_dir)?;
    let tmp = space_dir.join(TMP_DIR);
    fs::create_dir_all(&tmp)?;
    let mut count = 0;
    for path in entries(&space_dir.join(QUEUE_DIR)) {
        let Some(name) = queued_session(&path) else {
            continue;
        };
        // Out of the queue in one step: a drain cannot take half of it.
        let gone = tmp.join(&name);
        let _ = fs::remove_dir_all(&gone);
        if fs::rename(&path, &gone).is_err() {
            continue;
        }
        write_done(space_dir, &name, 0, &HashSet::new())?;
        fs::remove_dir_all(&gone)?;
        count += 1;
    }
    Ok(count)
}

/// Whether an event file is of an imported session.
pub fn is_old(path: &Path) -> bool {
    path.file_stem()
        .is_some_and(|s| s.to_string_lossy().ends_with(OLD))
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

/// How many imported sessions wait, a file each.
pub fn waiting(space_dir: &Path) -> usize {
    entries(&space_dir.join(QUEUE_DIR)).len()
}

/// For `quipu status`: what still waits.
pub fn status(space_dir: &Path) -> Option<String> {
    let waiting = waiting(space_dir);
    (waiting > 0).then(|| format!("import: {waiting} old session(s) wait behind live work"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chain::Chain;
    use crate::chain::tests::Scripted;
    use crate::drain::Options;
    use crate::json::{self, Value};
    use crate::record::Version;

    fn quoted(text: &str) -> String {
        json::to_string(&Value::Str(text.to_string()))
    }

    /// One turn that edits a file, at ten o'clock of `day`; `of` names its
    /// lines.
    fn turn(session: &str, cwd: &Path, day: &str, of: &str) -> String {
        let cwd = quoted(&cwd.to_string_lossy());
        let head = |kind: &str, at: u8| {
            format!(
                r#""type":"{kind}","uuid":"{of}-{day}-{at}","sessionId":"{session}","cwd":{cwd},"timestamp":"{day}T10:00:0{at}Z""#
            )
        };
        [
            format!(
                r#"{{{},"message":{{"content":"Move the acme staging port"}}}}"#,
                head("user", 1)
            ),
            format!(
                r#"{{{},"message":{{"content":[{{"type":"tool_use","id":"t{day}","name":"Edit","input":{{"file_path":"staging.toml","old_string":"port = 80","new_string":"port = 8443"}}}}]}}}}"#,
                head("assistant", 2)
            ),
            format!(
                r#"{{{},"message":{{"content":[{{"type":"tool_result","tool_use_id":"t{day}","content":"done"}}]}}}}"#,
                head("user", 3)
            ),
            format!(
                r#"{{{},"message":{{"content":[{{"type":"text","text":"The staging server listens on 8443 now; the old port is closed and the health check was moved with it."}}]}}}}"#,
                head("assistant", 4)
            ),
        ]
        .join("\n")
    }

    /// Writes a transcript last changed long enough ago to have ended.
    fn write(root: &Path, session: &str, turns: &[String]) {
        let folder = root.join("-Users-me-acme");
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join(format!("{session}.jsonl"));
        fs::write(&path, turns.join("\n")).unwrap();
        let file = fs::File::options().write(true).open(path).unwrap();
        file.set_modified(SystemTime::now() - 2 * RUNNING).unwrap();
    }

    fn transcript(root: &Path, session: &str, cwd: &Path, day: &str) {
        write(root, session, &[turn(session, cwd, day, session)]);
    }

    fn at(time: &str) -> u64 {
        time::parse_iso_utc(time).unwrap()
    }

    fn space_and_folder(name: &str) -> (PathBuf, PathBuf, PathBuf) {
        let base = crate::newfile::scratch(name);
        let (dir, root, cwd) = (base.join("space"), base.join("claude"), base.join("acme"));
        fs::create_dir_all(dir.join(space::SPOOL_DIR)).unwrap();
        fs::create_dir_all(&cwd).unwrap();
        (dir, root, cwd)
    }

    /// A captured event waiting in the spool.
    fn captured(dir: &Path, session: &str, time: &str) {
        let event = capture::Event {
            session: session.into(),
            at: at(time),
            ..capture::Event::default()
        };
        spool::write(&dir.join(space::SPOOL_DIR), &event.to_json()).unwrap();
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
        fs::create_dir_all(dir.join(space::SPOOL_DIR)).unwrap();
        captured(&dir, "live", "2026-03-01T10:00:01Z");
        let config = space::Config::default();
        let roots = [root];

        let dry = take(&dir, &config, true).all(&roots).unwrap();
        assert_eq!((dry.sessions, dry.turns, dry.live, dry.calls), (2, 2, 1, 2));
        assert!(!dir.join("state").exists(), "a dry run writes nothing");

        let real = take(&dir, &config, false).all(&roots).unwrap();
        assert_eq!(real, dry);
        let again = take(&dir, &config, false).all(&roots).unwrap();
        assert_eq!((again.sessions, again.taken), (0, 3));
        assert_eq!(spool::list(&dir.join(space::SPOOL_DIR)).unwrap().len(), 1);
        fs::remove_dir_all(dir.join(space::SPOOL_DIR)).unwrap();

        // Oldest session first, under names that say when it happened.
        assert!(feed(&dir));
        let files = spool::list(&dir.join(space::SPOOL_DIR)).unwrap();
        let first = capture::Event::from_json(&fs::read_to_string(&files[0]).unwrap()).unwrap();
        assert_eq!(first.session, "s1");
        let name = files[0].file_name().unwrap().to_string_lossy().into_owned();
        let at = time::parse_iso_utc("2026-03-01T10:00:01Z").unwrap();
        assert!(name.starts_with(&format!("{:020}", u128::from(at) * 1_000_000_000 + 1)));
        assert_eq!(dated(&dir, "s1", at + 999, at), at);
        assert_eq!(dated(&dir, "never", at + 999, at), at + 999);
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
        let opts = options(&dir);
        crate::drain::run_locked(&opts, &chain).unwrap();

        assert_eq!(status(&dir), None);
        let index = Index::open(&dir).unwrap();
        let records = index.by_session("s1").unwrap();
        assert!(!records.is_empty());
        let ended = time::parse_iso_utc("2026-03-01T10:00:04Z").unwrap();
        assert!(records.iter().all(|r| r.hlc / 1000 == ended), "{records:?}");
    }

    #[test]
    fn only_the_turns_the_memory_lacks_are_taken() {
        let (dir, root, cwd) = space_and_folder("old-sessions-part");
        let days = ["2026-03-01", "2026-03-02", "2026-03-03"];
        write(&root, "s1", &days.map(|d| turn("s1", &cwd, d, "s1")));
        // Captured from the second turn on: an event of it, and an exchange
        // alone of the third.
        captured(&dir, "s1", "2026-03-02T10:00:04Z");
        let end = u128::from(at("2026-03-03T10:00:05Z")) * 1_000_000_000;
        let exchange = crate::record::Version {
            id: 9,
            hlc: 9,
            machine: 7,
            kind: "exchange".into(),
            session: "s1".into(),
            title: "Move the acme staging port".into(),
            sources: vec![newfile::stem(end)],
            ..crate::record::Version::default()
        };
        crate::log::append(&dir, 7, &[exchange]).unwrap();
        let config = space::Config::default();

        let found = take(&dir, &config, false).all(&[root]).unwrap();

        assert_eq!((found.sessions, found.turns, found.had), (1, 1, 2));
    }

    #[test]
    fn a_fork_brings_only_what_it_added_and_a_cancel_forgets_the_queue() {
        let (dir, root, cwd) = space_and_folder("old-sessions-fork");
        let first = turn("s1", &cwd, "2026-03-01", "a");
        write(&root, "s1", std::slice::from_ref(&first));
        // The fork copies the history under its own id, lines and all.
        let copy = first.replace(r#""sessionId":"s1""#, r#""sessionId":"s2""#);
        write(&root, "s2", &[copy, turn("s2", &cwd, "2026-03-02", "b")]);
        let config = space::Config::default();
        let roots = [root];

        let found = take(&dir, &config, false).all(&roots).unwrap();
        assert_eq!((found.sessions, found.turns), (2, 2));
        let again = take(&dir, &config, false).all(&roots).unwrap();
        assert_eq!((again.sessions, again.taken), (0, 2));

        captured(&dir, "other", "2026-03-05T10:00:00Z");
        assert_eq!(cancel(&dir).unwrap(), 2);
        assert_eq!(status(&dir), None);
        assert_eq!(spool::list(&dir.join(space::SPOOL_DIR)).unwrap().len(), 1);
        let after = take(&dir, &config, false).all(&roots).unwrap();
        assert_eq!((after.sessions, after.turns), (2, 2));
    }

    #[test]
    fn the_backlog_waits_for_the_limit_of_the_models() {
        let (dir, root, cwd) = space_and_folder("old-sessions-limit");
        transcript(&root, "s1", &cwd, "2026-03-01");
        transcript(&root, "s2", &cwd, "2026-03-02");
        let config = space::Config::default();
        take(&dir, &config, false).all(&[root]).unwrap();
        let script = vec![Ok(r#"{"records":[]}"#); 4];
        let model = Box::new(Scripted::new("fake:1", script));
        let limits = crate::pace::Limits {
            hourly: 1,
            daily: 0,
        };
        let chain = Chain::new(vec![model], &dir).limited(vec![limits]);

        // As the timer of `quipu mcp` does, again and again.
        for _ in 0..3 {
            crate::drain::run_locked(&options(&dir), &chain).unwrap();
        }

        assert!(
            status(&dir).is_some() || !spool::list(&dir.join(space::SPOOL_DIR)).unwrap().is_empty()
        );
        let index = Index::open(&dir).unwrap();
        assert!(
            index
                .by_session("s2")
                .unwrap()
                .iter()
                .all(|r| r.kind == "exchange")
        );
    }

    fn options(dir: &Path) -> Options<'_> {
        Options {
            space_dir: dir,
            machine: 7,
            language: "English",
            dry_run: false,
            now: time::now_secs(),
            judge: None,
            user_check: None,
            writer: Default::default(),
            pace: Default::default(),
        }
    }

    /// The sentence each made-up turn ends with.
    const TOLD: &str = "The staging server listens on 8443 now; the old port is closed";

    fn remembered(dir: &Path, session: &str) -> Version {
        let record = Version {
            id: 9,
            hlc: 9,
            machine: 7,
            kind: "decision".into(),
            session: session.into(),
            title: "Where staging listens".into(),
            what: TOLD.into(),
            ..Version::default()
        };
        crate::log::append(dir, 7, std::slice::from_ref(&record)).unwrap();
        record
    }

    fn holds(dir: &Path, text: &str) -> Vec<PathBuf> {
        let mut out = Vec::new();
        for path in entries(dir) {
            if path.is_dir() {
                out.extend(holds(&path, text));
            } else if fs::read(&path)
                .unwrap()
                .windows(text.len())
                .any(|w| w == text.as_bytes())
            {
                out.push(path);
            }
        }
        out
    }

    #[test]
    fn what_was_erased_leaves_the_queue_and_does_not_come_back() {
        let base = crate::newfile::scratch("old-sessions-erase");
        let dir = space::init_in(&base, "personal").unwrap();
        let (root, cwd) = (base.join("claude"), base.join("acme"));
        fs::create_dir_all(&cwd).unwrap();
        transcript(&root, "s1", &cwd, "2026-03-01");
        let config = space::read_config(&dir).unwrap();
        let roots = [root];
        take(&dir, &config, false).all(&roots).unwrap();
        remembered(&dir, "elsewhere");
        assert!(!holds(&dir, TOLD).is_empty());

        let request = crate::erase::Request {
            id: 9,
            ..Default::default()
        };
        let plan = crate::erase::plan(&dir, &request).unwrap();
        crate::erase::run(&dir, &request, &plan.seen).unwrap();

        assert_eq!(status(&dir), None);
        assert_eq!(holds(&dir, TOLD), Vec::<PathBuf>::new());
        // The marker would skip it unread: as after a cancel.
        fs::remove_dir_all(dir.join(DONE_DIR)).unwrap();
        let again = take(&dir, &config, false).all(&roots).unwrap();
        assert_eq!((again.sessions, again.erased), (0, 1));
        assert_eq!(holds(&dir, TOLD), Vec::<PathBuf>::new());
    }

    #[test]
    fn a_mark_from_another_machine_closes_the_session_and_a_forgotten_one_is_counted() {
        let base = crate::newfile::scratch("old-sessions-mark");
        let dir = space::init_in(&base, "personal").unwrap();
        let (root, cwd) = (base.join("claude"), base.join("acme"));
        fs::create_dir_all(&cwd).unwrap();
        transcript(&root, "s1", &cwd, "2026-03-01");
        transcript(&root, "s2", &cwd, "2026-03-02");
        let config = space::read_config(&dir).unwrap();
        remembered(&dir, "s1");
        let gone = Version {
            id: 11,
            deleted: true,
            session: "s2".into(),
            ..remembered(&dir, "s1")
        };
        crate::log::append(&dir, 7, &[gone]).unwrap();

        crate::erase::received(&dir, &[Version::mark(9, 99, 7)]).unwrap();
        let found = take(&dir, &config, false).all(&[root]).unwrap();

        assert_eq!((found.sessions, found.erased, found.forgotten), (0, 1, 1));
    }

    #[test]
    fn with_a_pace_the_backlog_moves_once_in_each_interval() {
        let (dir, root, cwd) = space_and_folder("old-sessions-pace");
        let config = space::Config::default();
        let roots = [root];
        transcript(&roots[0], "s1", &cwd, "2026-03-01");
        take(&dir, &config, false).all(&roots).unwrap();
        let script = vec![Ok(r#"{"records":[]}"#); 8];
        let model = Box::new(Scripted::new("fake:1", script));
        let chain = Chain::new(vec![model], &dir);
        let paced = |now: u64| {
            let mut opts = options(&dir);
            opts.now = now;
            opts.pace = crate::pace::Pace {
                minutes: 60,
                waits: true,
            };
            crate::drain::run_locked(&opts, &chain).unwrap();
        };
        let now = time::now_secs();

        paced(now);
        assert_eq!(status(&dir), None);
        transcript(&roots[0], "s2", &cwd, "2026-03-02");
        take(&dir, &config, false).all(&roots).unwrap();
        paced(now + 60);
        assert!(status(&dir).is_some(), "not before the next round is due");
        paced(now + 61 * 60);
        assert_eq!(status(&dir), None);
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
