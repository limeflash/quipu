//! The capture hook: `quipu hook <agent> --space <name>`
//! (docs/DESIGN.md §2.2).
//!
//! It reads one hook payload from stdin, writes one redacted event file into
//! the space's spool and exits. No store, no index, no network, no stdout. It
//! never blocks the agent: every failure is silent and the exit code is
//! always 0. What it cannot judge in its time it hands to a process of its
//! own ([`recheck`]) and does not wait for.

use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::{capture, json, project, space, spool};

/// Hard limit on the hook's lifetime.
const DEADLINE: Duration = Duration::from_secs(2);
/// Larger payloads are not read; the event is skipped.
pub(crate) const MAX_PAYLOAD: u64 = 32 * 1024 * 1024;

/// How long the process a check is handed to may take: a disk that has not
/// answered by then is not going to.
const RECHECK_TIME: Duration = Duration::from_secs(600);
/// While a check is younger than this, what else its session does is held and
/// recorded if the session opens; for longer it is not worth a process each.
const HOLD: u64 = 30;
/// How long such an event is held.
const HOLD_TIME: Duration = Duration::from_secs(60);

/// An event as it came, for the process that judges it when the hook cannot.
/// It goes there through a pipe: nothing unjudged touches the disk.
struct Unjudged {
    agent: String,
    space: String,
    dir: PathBuf,
    session: String,
    at: u64,
    payload: Vec<u8>,
}

/// The event being judged. Whoever takes it, the check that ends or the
/// deadline, settles it, and holds the lock until that is done: the other
/// one would end the process in the middle of it.
static PENDING: Mutex<Option<Unjudged>> = Mutex::new(None);

fn pending() -> MutexGuard<'static, Option<Unjudged>> {
    PENDING.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Unjudged {
    /// Leaves the event to a process of its own. `doubt`: the session is
    /// closed until that process has judged it; otherwise the event is known
    /// to be clean and only waits for another one's check.
    fn hand_over(&self, doubt: bool) {
        let mark = if doubt {
            leave_unchecked(&self.dir, &self.session, crate::time::now_secs())
        } else {
            "-".to_string()
        };
        let at = self.at.to_string();
        let args = [
            "hook",
            &self.agent,
            "--space",
            &self.space,
            "--recheck",
            &mark,
            &at,
        ];
        let child = crate::drain::process::own_command(&args)
            .and_then(|mut command| command.stdin(std::process::Stdio::piped()).spawn().ok());
        if let Some(mut pipe) = child.and_then(|child| child.stdin) {
            let _ = pipe.write_all(&self.payload);
        }
    }
}

pub fn run(args: &[String]) {
    let again = args.get(3).is_some_and(|a| a == "--recheck");
    // Printed first: it is owed whatever becomes of the capture.
    if !again && args.first().is_some_and(|a| a == "antigravity") {
        use std::io::Write;
        let event = args.get(3).map_or("", String::as_str);
        let _ = writeln!(std::io::stdout(), "{}", crate::antigravity::reply(event));
    }
    std::thread::spawn(move || {
        std::thread::sleep(if again {
            RECHECK_TIME + HOLD_TIME
        } else {
            DEADLINE
        });
        let mut pending = pending();
        if let Some(unjudged) = pending.take() {
            unjudged.hand_over(true);
        }
        std::process::exit(0);
    });
    let _ = if again {
        recheck_once(args)
    } else {
        capture_once(args)
    };
    // Not before the deadline has handed over what it took.
    let _settled = pending();
}

/// `quipu hook <agent> --space <name> --recheck <mark> <at>`: judges the
/// event on stdin again, with time to do it.
fn recheck_once(args: &[String]) -> Option<()> {
    let [agent, _, name, _, mark, at] = args else {
        return None;
    };
    let dir = space::open(name)?;
    let mut raw = Vec::new();
    std::io::stdin()
        .lock()
        .take(MAX_PAYLOAD)
        .read_to_end(&mut raw)
        .ok()?;
    let at = at.parse().ok()?;
    // Before the check: one that is ended says nothing afterwards.
    if tell_unfinished(agent, &dir, mark, at, &raw) {
        crate::telegram::start_if_connected(&dir, name);
    }
    let turn = recheck(agent, &dir, mark, at, &raw, &Limits::RECHECK);
    if crate::telegram::has_queue(&dir) {
        crate::telegram::start_if_connected(&dir, name);
    }
    if turn? {
        crate::drain::start_detached(name);
    }
    Some(())
}

/// Leaves word of a session closed until this event is judged: the listener
/// sends it only if the mark is still there when no check can be running any
/// more (DESIGN.md §10.5). Says whether it did.
fn tell_unfinished(agent: &str, dir: &Path, mark: &str, at: u64, raw: &[u8]) -> bool {
    let queued = || {
        if !is_mark(mark) || !crate::telegram::wanted(dir) {
            return None;
        }
        let payload = json::parse(json::text_of(raw)?).ok()?;
        let config = space::read_config(dir).ok()?;
        let captured = capture::read_payload(agent, &payload, &private_roots(), at)?;
        let session = session_of(&payload);
        if session.is_empty()
            || own_folder_refused(folder_of(&captured.event, &captured.raw), &config)
        {
            return None;
        }
        let reason = crate::telegram::Reason::Unfinished;
        Some(crate::telegram::queue(dir, &session, reason, Some(mark)))
    };
    queued().unwrap_or(false)
}

/// Leaves word, for the owner's phone, of a session this call has closed for
/// good: not of one whose own folder is refused, it was started there on
/// purpose. With no bot connected it costs one file read; nothing here waits
/// or fails the hook. Says whether it did.
fn tell(dir: &Path, session: &str, cwd: &str, rule: &str, config: &space::Config) -> bool {
    use crate::telegram::Reason;
    // A session with no name is closed to nobody.
    if session.is_empty() || !crate::telegram::wanted(dir) || own_folder_refused(cwd, config) {
        return false;
    }
    let reason = if rule.starts_with("deny_paths") {
        Reason::Folder
    } else if rule.starts_with("deny_remotes") {
        Reason::Repository
    } else {
        Reason::Unfinished
    };
    crate::telegram::queue(dir, session, reason, None)
}

/// Whether the folder a session works in is refused itself. Out of time is
/// refused too: in doubt nothing is told.
fn own_folder_refused(cwd: &str, config: &space::Config) -> bool {
    if cwd.trim().is_empty() {
        return false;
    }
    let cwd = Path::new(cwd);
    let mut named = Named {
        limits: Limits::HOOK,
        ..Named::default()
    };
    named.push(cwd.to_path_buf(), false);
    Fence::new(&config.deny_remotes, &config.deny_paths, &named).refuses(cwd)
}

/// The payload's own `cwd`: the event's is cut and redacted.
fn folder_of<'a>(event: &'a capture::Event, raw: &'a capture::Raw) -> &'a str {
    if raw.cwd.is_empty() {
        &event.cwd
    } else {
        &raw.cwd
    }
}

fn session_of(payload: &json::Value) -> String {
    payload
        .str_at("session_id")
        .unwrap_or("")
        .chars()
        .take(capture::NAME_LIMIT)
        .collect()
}

/// Judges an event the hook left. Refused, the session is closed for good;
/// clean, the mark is taken off and the event recorded, late but whole. If
/// this cannot tell either, the mark stays. Says whether a turn has ended.
fn recheck(
    agent: &str,
    dir: &Path,
    mark: &str,
    at: u64,
    raw: &[u8],
    limits: &Limits,
) -> Option<bool> {
    let lift = || {
        if is_mark(mark) {
            let _ = std::fs::remove_file(dir.join(UNCHECKED_DIR).join(mark));
        }
    };
    let payload = json::parse(json::text_of(raw)?).ok()?;
    let config = space::read_config(dir).ok()?;
    let Some(captured) = capture::read_payload(agent, &payload, &private_roots(), at) else {
        // Not an event at all: there was nothing to judge.
        lift();
        return None;
    };
    let mut event = captured.event;
    let (verdict, rule) = check(
        &event,
        &captured.raw,
        &config.deny_remotes,
        &config.deny_paths,
        dir,
        limits,
    );
    if verdict == Verdict::Unchecked {
        return None;
    }
    // Before the unchecked mark goes, the refusal is told.
    if let Some(rule) = rule {
        let cwd = folder_of(&event, &captured.raw);
        tell(dir, &event.session, cwd, &rule, &config);
    }
    lift();
    if verdict == Verdict::Refused || captured.private {
        return None;
    }
    let waited = Instant::now();
    loop {
        match session_state(dir, &event.session, &config) {
            State::Open => break,
            State::Refused => return None,
            State::Unchecked { .. } if waited.elapsed() > HOLD_TIME => return None,
            State::Unchecked { .. } => std::thread::sleep(Duration::from_millis(100)),
        }
    }
    record(&mut event, &captured.raw, &payload, dir, &config)
}

/// Writes a judged event to the spool. Says whether it ends a turn.
fn record(
    event: &mut capture::Event,
    raw: &capture::Raw,
    payload: &json::Value,
    dir: &Path,
    config: &space::Config,
) -> Option<bool> {
    // Asked here, so that a second look (`--recheck`) does not double it.
    if crate::antigravity::repeated(dir, payload, event) {
        return Some(false);
    }
    capture::mark_outside(event, raw);
    if !crate::helper_commands::keep(crate::helper_commands::Mode::of(config), event, raw) {
        return Some(false);
    }
    spool::write(&dir.join(space::SPOOL_DIR), &event.to_json()).ok()?;
    crate::antigravity::remember(dir, payload, event);
    Some(event.kind == capture::Kind::TurnEnd)
}

fn capture_once(args: &[String]) -> Option<()> {
    if std::env::var_os(space::INTERNAL_ENV).is_some_and(|v| v == "1") {
        return None;
    }
    let agent = args.first().filter(|a| {
        matches!(
            a.as_str(),
            "claude" | "codex" | "opencode" | "vibe" | "antigravity"
        )
    })?;
    let name = match args.get(1).map(String::as_str) {
        Some("--space") => args.get(2)?,
        _ => return None,
    };
    // No default space: an unknown one records nothing.
    let dir = space::open(name)?;

    let mut raw = Vec::new();
    std::io::stdin()
        .lock()
        .take(MAX_PAYLOAD + 1)
        .read_to_end(&mut raw)
        .ok()?;
    if raw.len() as u64 > MAX_PAYLOAD {
        return None;
    }
    let mut payload = json::parse(json::text_of(&raw)?).ok()?;
    // Put into the shared envelope here, so that the session is known for the
    // marks and a second look reads the same.
    if agent == "antigravity" {
        payload = crate::antigravity::envelope(&payload)?;
        raw = json::to_string(&payload).into_bytes();
    }

    let now = crate::time::now_secs();
    // A replayed session carries its own clock (see `freeze`).
    let now = match payload.get(capture::AT_FIELD) {
        Some(json::Value::Num(at)) if *at >= 0.0 => *at as u64,
        _ => now,
    };
    // No readable config, no capture: the deny list is in it.
    let config = space::read_config(&dir).ok()?;
    let session = session_of(&payload);
    // Closed for good: nothing in this event can change that.
    if session_state(&dir, &session, &config) == State::Refused {
        return None;
    }
    if payload.str_at("hook_event_name") == Some("SessionEnd") {
        crate::pace::start_now(&dir, name);
    }
    if !session.is_empty() && !(config.deny_remotes.is_empty() && config.deny_paths.is_empty()) {
        *pending() = Some(Unjudged {
            agent: agent.clone(),
            space: name.clone(),
            dir: dir.clone(),
            session: session.clone(),
            at: now,
            payload: raw,
        });
    }
    let captured = capture::read_payload(agent, &payload, &private_roots(), now)?;
    let mut event = captured.event;
    // Asked of a private call too: it may name a refused repository besides.
    let (verdict, rule) = check(
        &event,
        &captured.raw,
        &config.deny_remotes,
        &config.deny_paths,
        &dir,
        &Limits::HOOK,
    );
    let mut judged = pending();
    let unjudged = judged.take();
    match verdict {
        Verdict::Refused => {
            // The mark is in place; the message and its process come after.
            let cwd = folder_of(&event, &captured.raw);
            if let Some(rule) = rule
                && tell(&dir, &event.session, cwd, &rule, &config)
            {
                crate::telegram::start_if_connected(&dir, name);
            }
            return None;
        }
        Verdict::Unchecked => {
            unjudged?.hand_over(true);
            return None;
        }
        Verdict::Clean if captured.private => return None,
        // Clean, but another event of the session is still being judged.
        Verdict::Clean => {
            if let State::Unchecked { at } = session_state(&dir, &session, &config) {
                if crate::time::now_secs().saturating_sub(at) < HOLD {
                    unjudged?.hand_over(false);
                }
                return None;
            }
        }
    }
    drop(judged);
    let turn_ended = record(&mut event, &captured.raw, &payload, &dir, &config)?;
    crate::arrival::after(agent, &dir, &config, &event, &payload);
    if turn_ended {
        // The hook's job ends here (DESIGN.md §3.1): the drain is a process
        // of its own and is not waited for.
        crate::drain::start_detached(name);
    }
    Some(())
}

/// The fence for an event read from an old transcript, which no hook waits
/// for. A refusal closes the session as it does live, if `mark` says so.
pub(crate) fn admits(
    event: &capture::Event,
    raw: &capture::Raw,
    config: &space::Config,
    space_dir: &Path,
    mark: bool,
) -> bool {
    let (deny, paths) = (&config.deny_remotes, &config.deny_paths);
    if deny.is_empty() && paths.is_empty() {
        return true;
    }
    let cwd = folder_of(event, raw);
    // A folder that is gone cannot be asked for its remote.
    let unknown = cwd.trim().is_empty() || (!deny.is_empty() && !Path::new(cwd).is_dir());
    if unknown || marker(space_dir, &event.session).exists() {
        return false;
    }
    match reaches(Path::new(cwd), event, raw, deny, paths, &Limits::RECHECK) {
        Ok(verdict) => matches!(verdict, Verdict::Clean),
        Err(rule) => {
            if mark {
                refuse(space_dir, &event.session, &rule);
            }
            false
        }
    }
}

/// Directories that are never captured: every space's data and the eval
/// corpus beside it.
pub(crate) fn private_roots() -> Vec<PathBuf> {
    space::eval_home()
        .into_iter()
        .chain(space::home())
        .collect()
}

/// Sessions that touched something refused, a file each that says what rule
/// and when. An empty one is of a version before 0.2.5, which left the same
/// mark on a session it had no time to judge.
pub(crate) const DENIED_DIR: &str = "state/denied";
/// Events not judged yet, a file each: `<session>.<seconds>-<random>`. A
/// session with one is closed until it is gone.
const UNCHECKED_DIR: &str = "state/unchecked";
/// Distinct paths one event may name: a bound on memory, far past any
/// command or pasted log. Past it the event is refused.
const MAX_PATHS: usize = 100_000;
/// How far the `cd`s of one command may lead from where it starts. No disk
/// takes a longer path, and each step costs as much as the way so far. A
/// script that does `cd x` in every line gets here without going anywhere.
const MAX_HERE: usize = 1024;
/// Open parentheses and `pushd`s followed: no person or agent writes more.
const DEPTH: usize = 64;
/// Time for one check, well inside the hook's deadline: a slow disk refuses
/// the event. Tests run unoptimized and beside each other.
const CHECK_TIME: Duration = Duration::from_millis(if cfg!(test) { 8000 } else { 1200 });

/// What one check may cost.
#[derive(Clone, Copy)]
pub(crate) struct Limits {
    time: Duration,
    paths: usize,
}

impl Limits {
    const HOOK: Limits = Limits {
        time: CHECK_TIME,
        paths: MAX_PATHS,
    };
    const RECHECK: Limits = Limits {
        time: RECHECK_TIME,
        paths: 20 * MAX_PATHS,
    };
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Verdict {
    Clean,
    /// It names a folder or repository the space refuses.
    Refused,
    /// It could not be looked at within the limits.
    Unchecked,
}

/// Whether a session may use the space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum State {
    Open,
    Refused,
    /// Closed until an event is judged; `at` is when the newest one came.
    Unchecked {
        at: u64,
    },
}

/// Why a session is closed, for a person to read.
#[derive(Debug, PartialEq)]
pub(crate) enum Why {
    /// The rule it broke, as in the config.
    Refused(String),
    /// Closed by a version that did not say why.
    Unknown,
    Checking,
    /// The check has ended without an answer, or was ended.
    Unfinished,
}

pub(crate) struct Closed {
    pub session: String,
    pub at: u64,
    pub why: Why,
}

/// Whether the check of an event that came at `at` can still be running.
pub(crate) fn still_checking(at: u64) -> bool {
    crate::time::now_secs().saturating_sub(at) <= RECHECK_TIME.as_secs()
}

/// Whether `mark` is a name [`leave_unchecked`] gives and no way elsewhere.
fn is_mark(mark: &str) -> bool {
    mark.contains('.')
        && !mark.contains("..")
        && mark
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.'))
}

/// Closes the session until the event is judged. Returns the mark's name.
pub(crate) fn leave_unchecked(space_dir: &Path, session: &str, at: u64) -> String {
    let dir = space_dir.join(UNCHECKED_DIR);
    let name = format!(
        "{}.{at}-{:x}",
        mark_name(session),
        crate::time::random_u64()
    );
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join(&name), "");
    name
}

/// The marks of events not judged yet: file, session, time.
fn unchecked(space_dir: &Path) -> impl Iterator<Item = (PathBuf, String, u64)> {
    std::fs::read_dir(space_dir.join(UNCHECKED_DIR))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let (session, rest) = name.split_once('.')?;
            // One whose name cannot be read still closes its session.
            let at = rest.split('-').next().and_then(|at| at.parse().ok());
            Some((entry.path(), session.to_string(), at.unwrap_or(0)))
        })
}

/// Closes the session for good, with the rule it broke. The first reason
/// stays: what comes after it is not judged any more. Says whether this call
/// is what closed it.
pub(crate) fn refuse(space_dir: &Path, session: &str, rule: &str) -> bool {
    let marker = marker(space_dir, session);
    let at = crate::time::iso_utc(crate::time::now_secs());
    let _ = std::fs::create_dir_all(space_dir.join(DENIED_DIR));
    let Ok(mut file) = std::fs::File::create_new(marker) else {
        return false;
    };
    // The number tells this closing from the next one of the same session.
    let id = crate::time::random_u64();
    let _ = file.write_all(format!("at = {at}\nrule = {rule}\nid = {id:x}\n").as_bytes());
    true
}

/// One mark that closes a session: what a message of the owner's bot is about
/// (DESIGN.md §10.5). The same session closed again has another.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Mark {
    /// Closed for good, or until an event is judged.
    pub denied: bool,
    /// The mark's file.
    pub name: String,
    /// The second it closed the session.
    pub at: u64,
    /// The mark's own number and when its file was written.
    pub id: String,
}

/// The marks on a session, as they are now. Reads only.
pub(crate) fn marks(space_dir: &Path, session: &str) -> Vec<Mark> {
    let name = mark_name(session);
    let written = |path: &Path| {
        let time = std::fs::metadata(path).ok()?.modified().ok()?;
        Some(time.duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos())
    };
    let mut found = Vec::new();
    let refused = marker(space_dir, session);
    if let Some(written) = written(&refused) {
        let text = std::fs::read_to_string(&refused).unwrap_or_default();
        let field = |name: &str| text.lines().find_map(|line| line.strip_prefix(name));
        let at = field("at = ")
            .and_then(crate::time::parse_iso_utc)
            .unwrap_or((written / 1_000_000_000) as u64);
        found.push(Mark {
            denied: true,
            name: name.clone(),
            at,
            id: format!("{}-{written}", field("id = ").unwrap_or("")),
        });
    }
    for (path, _, at) in unchecked(space_dir).filter(|(_, session, _)| *session == name) {
        if let (Some(file), Some(written)) = (path.file_name(), written(&path)) {
            found.push(Mark {
                denied: false,
                // Its name has a number of its own.
                name: file.to_string_lossy().into_owned(),
                at,
                id: written.to_string(),
            });
        }
    }
    found
}

/// Every closed session of the space, newest first.
pub(crate) fn closed(space_dir: &Path) -> Vec<Closed> {
    if space::read_config(space_dir)
        .is_ok_and(|c| c.deny_remotes.is_empty() && c.deny_paths.is_empty())
    {
        return Vec::new();
    }
    let refused = std::fs::read_dir(space_dir.join(DENIED_DIR))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| {
            let text = std::fs::read_to_string(entry.path()).unwrap_or_default();
            let field = |name: &str| {
                text.lines()
                    .filter_map(|line| line.split_once(" = "))
                    .find(|(key, _)| *key == name)
                    .map(|(_, value)| value.to_string())
            };
            let written = || {
                let time = entry.metadata().ok()?.modified().ok()?;
                let since = time.duration_since(std::time::UNIX_EPOCH).ok()?;
                Some(since.as_secs())
            };
            Closed {
                session: entry.file_name().to_string_lossy().into_owned(),
                at: field("at")
                    .and_then(|at| crate::time::parse_iso_utc(&at))
                    .or_else(written)
                    .unwrap_or(0),
                why: field("rule").map_or(Why::Unknown, Why::Refused),
            }
        });
    let mut all: Vec<Closed> = refused.collect();
    for (_, session, at) in unchecked(space_dir) {
        if all.iter().any(|c| c.session == session) {
            continue;
        }
        all.push(Closed {
            session,
            at,
            why: if still_checking(at) {
                Why::Checking
            } else {
                Why::Unfinished
            },
        });
    }
    all.sort_by_key(|c| std::cmp::Reverse(c.at));
    all
}

/// Takes every mark off a session: the owner's word, never the program's.
pub(crate) fn reopen(space_dir: &Path, session: &str) -> std::io::Result<()> {
    let refused = marker(space_dir, session);
    if refused.exists() {
        std::fs::remove_file(refused)?;
    }
    lift_unchecked(space_dir, session)
}

/// Opens a session closed only until an event is judged. One closed for good
/// in the meantime stays closed.
pub(crate) fn lift_unchecked(space_dir: &Path, session: &str) -> std::io::Result<()> {
    let name = mark_name(session);
    for (path, _, _) in unchecked(space_dir).filter(|(_, session, _)| *session == name) {
        std::fs::remove_file(path)?;
    }
    Ok(())
}

pub(crate) fn mark_name(session: &str) -> String {
    // An id with no usable character still gets a file of its own, never
    // the folder itself (which would refuse every session after it).
    match space::safe_name(session) {
        n if n.is_empty() => "unnamed".to_string(),
        n => n,
    }
}

fn marker(space_dir: &Path, session: &str) -> PathBuf {
    space_dir.join(DENIED_DIR).join(mark_name(session))
}

/// Whether the hook has closed this session, so that it gets nothing from
/// the space either. A space that refuses nothing keeps no such session.
pub(crate) fn session_state(space_dir: &Path, session: &str, config: &space::Config) -> State {
    if session.is_empty() || (config.deny_remotes.is_empty() && config.deny_paths.is_empty()) {
        return State::Open;
    }
    let name = mark_name(session);
    let newest = unchecked(space_dir)
        .filter(|(_, session, _)| *session == name)
        .map(|(_, _, at)| at)
        .max();
    // Asked last: a check that finds something leaves this mark before it
    // takes its own off.
    if marker(space_dir, session).exists() {
        return State::Refused;
    }
    newest.map_or(State::Open, |at| State::Unchecked { at })
}

/// Whether the session has a mark, whatever the space refuses now.
pub(crate) fn is_marked(space_dir: &Path, session: &str) -> bool {
    let name = mark_name(session);
    marker(space_dir, session).exists()
        || unchecked(space_dir).any(|(_, session, _)| session == name)
}

/// Whether this session gets nothing from the space, for good or for now.
pub(crate) fn session_closed(space_dir: &Path, session: &str, config: &space::Config) -> bool {
    session_state(space_dir, session, config) != State::Open
}

/// Judges an event by what the space refuses (DESIGN.md §1.1), and closes
/// its session if it names any of that. Costs nothing when the space refuses
/// nothing.
///
/// A session is refused as a whole from the first event that touches such a
/// repository: its later prompts and answers are about that work even when
/// they name no path. And touching is judged by every place the event names,
/// not only by where the session was started — a session opened in a parent
/// folder that runs `cd work-repo && …` is working in the work repository.
///
/// With the verdict comes the rule, when this call is what closed the session.
fn check(
    event: &capture::Event,
    raw: &capture::Raw,
    deny: &[String],
    paths: &[String],
    space_dir: &Path,
    limits: &Limits,
) -> (Verdict, Option<String>) {
    if deny.is_empty() && paths.is_empty() {
        return (Verdict::Clean, None);
    }
    if marker(space_dir, &event.session).exists() {
        return (Verdict::Refused, None);
    }
    let cwd = folder_of(event, raw);
    // Where the session is cannot be told: refuse rather than guess.
    let rule = if cwd.trim().is_empty() {
        Err("the event named no working folder".to_string())
    } else {
        reaches(Path::new(cwd), event, raw, deny, paths, limits)
    };
    match rule {
        Ok(verdict) => (verdict, None),
        Err(rule) => {
            let closed = refuse(space_dir, &event.session, &rule);
            (Verdict::Refused, closed.then_some(rule))
        }
    }
}

/// The rule that refuses one of these waiting events now: it may be younger
/// than they are. Judged by what was kept of them. The error is that it could
/// not be told within the time.
pub(crate) fn refused_since<'a>(
    events: impl IntoIterator<Item = &'a capture::Event>,
    config: &space::Config,
) -> Result<Option<String>, ()> {
    let (deny, paths) = (&config.deny_remotes, &config.deny_paths);
    if deny.is_empty() && paths.is_empty() {
        return Ok(None);
    }
    for event in events {
        let shell = matches!(event.tool.as_str(), "Bash" | "PowerShell" | "shell");
        let when = |is: bool| {
            if is {
                event.input.clone()
            } else {
                String::new()
            }
        };
        let raw = capture::Raw {
            cwd: event.cwd.clone(),
            command: when(shell),
            prompt: when(event.kind == capture::Kind::Prompt),
            ..capture::Raw::default()
        };
        match reaches(
            Path::new(&event.cwd),
            event,
            &raw,
            deny,
            paths,
            // Nobody waits for it, and what is given up here is asked again
            // in every round.
            &Limits::RECHECK,
        ) {
            Ok(Verdict::Unchecked) => return Err(()),
            Ok(_) => {}
            Err(rule) => return Ok(Some(rule)),
        }
    }
    Ok(None)
}

/// Judges a note the agent wrote as [`check`] judges an edit: by the files it
/// names and by its text. One that names something refused closes the session.
pub(crate) fn judge_note(
    space_dir: &Path,
    session: &str,
    cwd: &Path,
    files: &[String],
    text: &str,
    config: &space::Config,
) -> State {
    let event = capture::Event {
        session: session.to_string(),
        cwd: cwd.to_string_lossy().into_owned(),
        input: text.to_string(),
        ..capture::Event::default()
    };
    let raw = capture::Raw {
        cwd: event.cwd.clone(),
        paths: files.to_vec(),
        ..capture::Raw::default()
    };
    let (deny, paths) = (&config.deny_remotes, &config.deny_paths);
    let (verdict, rule) = check(&event, &raw, deny, paths, space_dir, &Limits::HOOK);
    match verdict {
        // Clean, but another event of the session may still be being judged.
        Verdict::Clean => session_state(space_dir, session, config),
        Verdict::Refused => {
            if let Some(rule) = rule {
                tell(space_dir, session, &event.cwd, &rule, config);
            }
            State::Refused
        }
        Verdict::Unchecked => State::Unchecked {
            at: crate::time::now_secs(),
        },
    }
}

/// Looks at every place the event names: where the session is, the file it
/// touched, and each path in its command or arguments. The error is the rule
/// that refuses one of them.
fn reaches(
    cwd: &Path,
    event: &capture::Event,
    raw: &capture::Raw,
    deny: &[String],
    paths: &[String],
    limits: &Limits,
) -> Result<Verdict, String> {
    let mut named = Named {
        limits: *limits,
        ..Named::default()
    };
    named.push(cwd.to_path_buf(), false);
    named.path(cwd, &event.target);
    named.call(cwd, raw);
    named.text(cwd, &raw.prompt, false);
    named.handed(cwd, &raw.prompt);
    // What is recorded is looked at too: the text of an edit.
    named.text(cwd, &event.input, false);
    named.text(cwd, &event.target, false);
    if named.overflow {
        return Ok(Verdict::Unchecked);
    }
    let mut fence = Fence::new(deny, paths, &named);
    let stopped =
        named.paths.iter().any(|(path, glob)| {
            fence.refuses(path) || (*glob && fence.refuses_pattern(path, false))
        }) || named
            .listed
            .iter()
            .any(|path| fence.refuses(path) || fence.refuses_pattern(path, true));
    match fence.rule {
        Some(rule) => Err(rule),
        // Stopped by the clock, not by a rule.
        None if stopped => Ok(Verdict::Unchecked),
        None => Ok(Verdict::Clean),
    }
}

/// One entry of a folder a pattern reaches into.
struct Entry {
    /// Lower case, as patterns are matched.
    name: String,
    path: PathBuf,
    /// A plain file holds nothing and leads nowhere.
    file: bool,
}

/// What the space refuses, with what has been looked up on disk so far: a
/// folder is judged once, however many paths are in it.
struct Fence<'a> {
    deny: &'a [String],
    paths: &'a [String],
    /// The last part of each refused folder, as written and as it resolves,
    /// lower case: only a path ending so can be one of them.
    names: Vec<String>,
    /// Paths judged by `paths`.
    folders: HashMap<PathBuf, bool>,
    /// Folders looked at for a repository, as named and as resolved. None was
    /// in a refused one, or the check would have ended.
    named: HashSet<PathBuf>,
    walked: HashSet<PathBuf>,
    listed: HashMap<PathBuf, Vec<Entry>>,
    /// Whether no refused folder is on another machine; asked when a path of
    /// one is met.
    local: Option<bool>,
    /// The rule that refused, once one has.
    rule: Option<String>,
    started: Instant,
    time: Duration,
}

/// The questions below answer `true` to stop: something is refused, and
/// `rule` says by what, or there is no time left.
impl<'a> Fence<'a> {
    fn new(deny: &'a [String], paths: &'a [String], named: &Named) -> Self {
        let mut names = Vec::new();
        for written in paths.iter().flat_map(|p| project::written(p)) {
            let resolved = std::fs::canonicalize(&written).ok();
            for path in [Some(written), resolved].into_iter().flatten() {
                // A drive or the root: every path is looked at whole.
                names.push(path.file_name().map_or_else(
                    || "*".to_string(),
                    |name| name.to_string_lossy().to_lowercase(),
                ));
            }
        }
        Fence {
            deny,
            paths,
            names,
            folders: HashMap::new(),
            named: HashSet::new(),
            walked: HashSet::new(),
            listed: HashMap::new(),
            local: None,
            rule: None,
            started: named.started,
            time: named.limits.time,
        }
    }

    fn late(&self) -> bool {
        self.started.elapsed() > self.time
    }

    /// Whether `path` is in a refused folder or repository.
    fn refuses(&mut self, path: &Path) -> bool {
        let near = !self.paths.is_empty() && !self.elsewhere(path);
        self.late()
            || (near && self.in_folder(path))
            || ((near || !self.deny.is_empty()) && self.in_repository(path))
    }

    /// Whether `path` is on another machine while every refused folder is on
    /// this one. Then the disk is not asked: `//x/y` in a command is a comment
    /// or a piece of `sed` more often than a machine called `x`, and Windows
    /// looks for one for 2.7 s before it says there is none.
    fn elsewhere(&mut self, path: &Path) -> bool {
        let paths = self.paths;
        project::on_network(path)
            && *self
                .local
                .get_or_insert_with(|| project::rules_are_local(paths))
    }

    fn folder_refused(&mut self, path: &Path) -> bool {
        let rule = project::path_rule(path, self.paths);
        self.rule = rule.map(|rule| format!("deny_paths = {rule}"));
        rule.is_some()
    }

    fn may_end_a_folder(&self, name: &str) -> bool {
        // Past ASCII the disk decides what is the same name, and a `~` may be
        // Windows' short form of one.
        !name.is_ascii()
            || name.contains('~')
            || self.names.iter().any(|n| project::matches(n, name))
    }

    /// Whether a refused folder holds `path`: it holds the parent, or `path`
    /// is one itself, or a link, `..` and the like lead elsewhere than the
    /// words say and only resolving the whole of it tells.
    fn in_folder(&mut self, path: &Path) -> bool {
        if let Some(&known) = self.folders.get(path) {
            return known;
        }
        let verdict = match (path.parent(), path.file_name()) {
            _ if self.late() => return true,
            (Some(parent), Some(name)) => {
                let link = std::fs::symlink_metadata(path).is_ok_and(|m| m.is_symlink());
                self.in_folder(parent)
                    || ((link || self.may_end_a_folder(&name.to_string_lossy().to_lowercase()))
                        && self.folder_refused(path))
            }
            _ => self.folder_refused(path),
        };
        self.folders.insert(path.to_path_buf(), verdict);
        verdict
    }

    /// Whether `path` is in a repository `deny` names, or in a worktree of
    /// one in a refused folder. Each folder is looked at once, and each
    /// repository asked once.
    fn in_repository(&mut self, path: &Path) -> bool {
        let kind = std::fs::symlink_metadata(path).map(|m| m.file_type()).ok();
        // A file cannot hold a repository: its folder is what counts.
        let mut level = match kind {
            Some(kind) if kind.is_file() => path.parent(),
            _ => Some(path),
        };
        // Links are resolved from the deepest part that exists.
        let real = loop {
            let Some(here) = level else {
                return false;
            };
            if self.late() {
                return true;
            }
            if !self.named.insert(here.to_path_buf()) {
                return false;
            }
            if let Ok(real) = std::fs::canonicalize(here) {
                break real;
            }
            level = here.parent();
        };
        for level in real.ancestors() {
            // A folder seen before has had its parents seen with it.
            if !self.walked.insert(level.to_path_buf()) {
                break;
            }
            if self.late() {
                return true;
            }
            // A repository, or a folder holding its namesake (§1.2).
            let namesake = level.file_name().map(|name| level.join(name));
            let holds = [Some(level.to_path_buf()), namesake]
                .into_iter()
                .flatten()
                .filter(|dir| dir.join(".git").exists())
                .collect::<Vec<_>>();
            if let Some(rule) = holds
                .iter()
                .find_map(|dir| project::remote_rule(dir, self.deny))
            {
                self.rule = Some(format!("deny_remotes = {rule}"));
                return true;
            }
            // Only a worktree has a file there; its repository may lie in a
            // refused folder.
            let worktree = |dir: &&PathBuf| dir.join(".git").is_file();
            if holds
                .iter()
                .filter(worktree)
                .any(|dir| self.folder_refused(dir))
            {
                return true;
            }
            if !holds.is_empty() {
                break;
            }
        }
        false
    }

    /// Whether something a pattern stands for on this disk is refused, as a
    /// shell would expand it. Only what could be is looked at: the folder the
    /// pattern starts from, the folders and links it goes through, and a file
    /// with the name of a refused folder. A folder of any number of plain
    /// files costs its listing and no more. With `names`, what the pattern
    /// ends at is only named, not opened (see [`listings`]).
    fn refuses_pattern(&mut self, pattern: &Path, names: bool) -> bool {
        if self.deny.is_empty() && self.elsewhere(pattern) {
            return false;
        }
        let mut found = vec![PathBuf::new()];
        let mut wild = false;
        let mut parts = pattern.components().peekable();
        while let Some(part) = parts.next() {
            let text = part.as_os_str().to_string_lossy();
            // The prefix of a verbatim Windows path holds a `?`.
            let is_pattern = matches!(part, Component::Normal(_)) && has_wildcard(&text);
            if !is_pattern {
                found.iter_mut().for_each(|p| p.push(part));
                continue;
            }
            if !wild && found.iter().any(|folder| self.refuses(folder)) {
                return true;
            }
            wild = true;
            let want = text.to_lowercase();
            let mut next = Vec::new();
            for folder in found {
                if !self.list(&folder) {
                    return true;
                }
                let mut reached = false;
                let matched: Vec<(PathBuf, bool)> = self.listed[&folder]
                    .iter()
                    .filter(|e| glob_matches(&want, &e.name))
                    .inspect(|_| reached = true)
                    .filter(|e| !e.file || self.may_end_a_folder(&e.name))
                    .map(|e| (e.path.clone(), e.file))
                    .collect();
                // Files of a refused folder, however many, are its own.
                if reached && self.refuses(&folder) {
                    return true;
                }
                // At the end of the pattern the matches are what it names;
                // before it, the folders to go on from.
                let last = parts.peek().is_none();
                for (path, file) in matched {
                    if last && !names && self.refuses(&path) {
                        return true;
                    }
                    if !last && !file {
                        next.push(path);
                    }
                }
            }
            found = next;
        }
        // What the fixed parts after a wildcard name, where it is there.
        wild && found.iter().any(|p| p.exists() && self.refuses(p))
    }

    /// Reads a folder, once. `false` when there was no time to read it all.
    fn list(&mut self, folder: &Path) -> bool {
        if self.listed.contains_key(folder) {
            return true;
        }
        let mut entries = Vec::new();
        for (i, entry) in std::fs::read_dir(folder)
            .into_iter()
            .flatten()
            .flatten()
            .enumerate()
        {
            if i % 256 == 0 && self.late() {
                return false;
            }
            entries.push(Entry {
                name: entry.file_name().to_string_lossy().to_lowercase(),
                path: entry.path(),
                file: entry.file_type().is_ok_and(|kind| kind.is_file()),
            });
        }
        self.listed.insert(folder.to_path_buf(), entries);
        true
    }
}

/// The paths an event names, each with whether a shell would expand it as a
/// pattern.
pub(crate) struct Named {
    pub paths: Vec<(PathBuf, bool)>,
    /// Patterns whose matches the command only prints the names of.
    listed: Vec<PathBuf>,
    /// The words that stand for those.
    listings: HashSet<String>,
    seen: HashSet<PathBuf>,
    /// There is more than can be looked at within the limits.
    pub overflow: bool,
    started: Instant,
    limits: Limits,
}

impl Default for Named {
    fn default() -> Named {
        Named {
            paths: Vec::new(),
            listed: Vec::new(),
            listings: HashSet::new(),
            seen: HashSet::new(),
            overflow: false,
            started: Instant::now(),
            limits: Limits::HOOK,
        }
    }
}

/// How the home folder is written in a command, matched without regard to case.
const HOME_SPELLINGS: &[&str] = &[
    "~",
    "$home",
    "${home}",
    "$env:home",
    "%userprofile%",
    "$env:userprofile",
    "${env:userprofile}",
    "%homedrive%%homepath%",
];

/// The words after which a bare name is a folder, matched without regard to
/// case (`cmd` and PowerShell have none).
pub(crate) const ENTER: &[&str] = &[
    "cd",
    "chdir",
    "sl",
    "set-location",
    "pushd",
    "push-location",
    "-workingdirectory",
];
/// The same for flags, where case tells them apart (`-c` is not `-C`).
const ENTER_FLAGS: &[&str] = &["-C", "--cwd", "--directory", "--git-dir", "--work-tree"];

/// What follows `prefix`, a folder, in `word`.
fn rest_of(word: &str, prefix: &str) -> Option<String> {
    let rest = word.get(prefix.len()..)?;
    (word.get(..prefix.len())?.eq_ignore_ascii_case(prefix)
        && (rest.is_empty() || rest.starts_with(['/', '\\'])))
    .then(|| rest.trim_start_matches(['/', '\\']).replace('\\', "/"))
}

/// A word with the home folder in front, written out: every folder a shell
/// may mean by it, since Git Bash sets a `HOME` of its own beside the Windows
/// profile. `None` for any other word, `~name/` included.
pub(crate) fn from_home(word: &str) -> Option<Vec<PathBuf>> {
    let rest = HOME_SPELLINGS.iter().find_map(|p| rest_of(word, p))?;
    Some(
        crate::space::homes()
            .into_iter()
            .map(|home| {
                if rest.is_empty() {
                    home
                } else {
                    home.join(&rest)
                }
            })
            .collect(),
    )
}

/// A word with a home folder or `$PWD` in front, or a drive as Git Bash
/// writes it, written out; several when there is more than one reading.
fn spelled_out(word: &str) -> Vec<PathBuf> {
    if let Some(paths) = from_home(word) {
        return paths;
    }
    if let Some(rest) = ["$pwd", "${pwd}", "$env:pwd"]
        .iter()
        .find_map(|p| rest_of(word, p))
    {
        return vec![PathBuf::from(if rest.is_empty() { "." } else { &rest })];
    }
    // Git Bash's reading comes first: a `cd` follows the first one.
    let mut out: Vec<PathBuf> = project::from_bash(word)
        .into_iter()
        .map(PathBuf::from)
        .collect();
    out.push(PathBuf::from(word));
    // PowerShell's separator, on a system where it is not one.
    if !cfg!(windows) && word.contains('\\') {
        out.push(PathBuf::from(word.replace('\\', "/")));
    }
    out
}

/// The words of a text, split at every quote and separator: finds a path
/// however it is wrapped.
fn split_words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| c.is_whitespace() || "\"'`=;&|()<>,".contains(c))
        .filter(|w| !w.is_empty() && w.len() < 1024)
}

/// Whether a `#` after `before` starts a comment.
fn starts_comment(before: Option<char>) -> bool {
    before.is_none_or(|c| c.is_whitespace() || ";&|(){}".contains(c))
}

/// Places where a name handed over in a prompt may end that are tried.
const MAX_NAME_ENDS: usize = 8;

/// The names that an `@` may hand over, of the line behind it. Where one ends
/// is not told (`@plan.md, please`, `@plan.mdを`), so every place is tried.
/// None ends inside its quotes, in a pattern (`@acme/*`, `@acme/{ui,api}`) or
/// in a setting (`@acme:registry=`).
fn handed_names(line: &str) -> Vec<String> {
    if let Some(quoted) = line.strip_prefix('"') {
        return quoted.split('"').take(1).map(str::to_string).collect();
    }
    let ends = |&(at, c): &(usize, char)| {
        let before = line[..at].chars().next_back();
        match c {
            '/' | '\\' | '.' | '_' | '-' => false,
            '*' | '{' | '[' | '(' | '<' | '$' => before != Some('/'),
            ':' => !line[at + 1..].starts_with(char::is_alphabetic),
            _ if c.is_whitespace() => before != Some('\\'),
            _ if c.is_alphanumeric() => {
                !c.is_ascii() && before.is_some_and(|b| b.is_ascii_alphanumeric())
            }
            _ => true,
        }
    };
    line.char_indices()
        .filter(ends)
        .map(|(at, _)| at)
        .take(MAX_NAME_ENDS)
        .chain([line.len()])
        .map(|end| line[..end].trim_end_matches(['.', '/', '\\']))
        .filter(|name| name.starts_with(|c: char| !c.is_whitespace()))
        .map(|name| name.replace("\\ ", " "))
        .collect()
}

/// Whether a quoted text after this word is a script of its own: `-c`, also
/// as `-lc` or `-euxc`, `-Command`, `/c`.
fn takes_script(word: &str) -> bool {
    let word = word.to_ascii_lowercase();
    let flags = word.strip_prefix('-').and_then(|w| w.strip_suffix('c'));
    flags.is_some_and(|flags| flags.chars().all(|c| "eilux".contains(c)))
        || ["-command", "/c", "/k"].contains(&word.as_str())
}

/// What a list of names may go through and stay one.
const FILTERS: &[&str] = &["grep", "head", "tail", "sort", "uniq", "wc", "cut", "tr"];

/// Whether a quoted word is a regular expression that begins with an escaped
/// `*`, `?` or `[`: read as a pattern from the root, `'\?\?\?'` is every
/// folder of the disk. PowerShell does expand a quoted pattern, so one with a
/// name in it, `'\*\acme\*'`, stays one.
fn is_escaped_text(word: &str) -> bool {
    let named = |part: &str| {
        let mut chars = part.chars();
        (0..2).all(|_| chars.next().is_some_and(char::is_alphanumeric))
    };
    word.strip_prefix('\\')
        .is_some_and(|rest| rest.starts_with(['*', '?', '[']))
        && !word.split(['/', '\\']).any(named)
}

/// Patterns looked for in the rest of their command; more is no plain list.
const MAX_LISTINGS: usize = 16;

/// Whether a command after a pipe only passes on lines of what it is given.
/// `grep -r` reads the folder it is in, and `sort --files0-from=-` the files
/// it is given the names of: of the flags only harmless ones will do.
fn is_filter(program: &str, args: &[&str]) -> bool {
    FILTERS.contains(&program)
        && args
            .iter()
            .filter_map(|a| a.trim_start_matches(['"', '\'', '\\']).strip_prefix('-'))
            .all(|flag| {
                !flag.contains(['"', '\'', '\\', '$'])
                    && match flag.strip_prefix('-') {
                        Some(long) => long.is_empty() || long.starts_with("color"),
                        None => program != "grep" || !flag.contains(['r', 'R', 'd', 'D', 'f']),
                    }
            })
}

/// The words `/a/b/*` of a command that only have the names in a folder
/// printed: `ls -d /a/b/* | grep x`. That tells no more than `ls /a/b`, which
/// names no refused folder either. Anything less plain is left out, and so is
/// a word used elsewhere in the command, and any whose names could become the
/// arguments of a program: in `$(…)`, before a pipe to more than a filter, or
/// where `$_` or `!$` may stand for the last of them.
fn listings(text: &str) -> HashSet<String> {
    let mut found = HashSet::new();
    let last_word = ["$_", "${_", "${!", "!$", "!!", "!*", "!:"];
    if !text.contains("ls -")
        || !text.contains("/*")
        || last_word.iter().any(|name| text.contains(name))
    {
        return found;
    }
    // The commands, each with whether a pipe leads into it and how many
    // parentheses and backquotes it is in.
    let mut commands: Vec<(&str, bool, bool)> = Vec::new();
    let (mut start, mut piped, mut quote) = (0, false, None);
    let (mut open, mut ticks) = (0i32, 0);
    let mut inside = false;
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        match (quote, c) {
            (Some(q), c) if q == c => quote = None,
            (Some('\''), _) => {}
            (_, '\\') => {
                chars.next();
            }
            // Also in double quotes: `"$(ls -d /a/*)"`.
            (_, '(') => open += 1,
            (_, ')') => open -= 1,
            (_, '`') => ticks += 1,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, ';' | '|' | '&' | '\n') => {
                commands.push((&text[start..at], piped, inside));
                piped = c == '|' && chars.next_if(|&(_, next)| next == '|').is_none();
                start = chars.peek().map_or(text.len(), |&(next, _)| next);
                inside = open != 0 || ticks % 2 != 0;
            }
            _ => {}
        }
    }
    commands.push((&text[start..], piped, inside));
    // From the end: every pipe from the listing on must lead to a filter, as
    // the loop it is in may be what is piped.
    let mut uses: HashMap<&str, usize> = HashMap::new();
    for (command, piped, inside) in commands.into_iter().rev() {
        let command = command.trim();
        let command = command.strip_suffix("2>/dev/null").unwrap_or(command);
        let mut words = command.split_whitespace();
        let program = words.next().unwrap_or("");
        let plain = !command.contains(['"', '\'', '`', '$', '(', ')', '{', '}', '<', '>', '\\']);
        let args: Vec<&str> = words.collect();
        let flags = || args.iter().filter(|a| a.starts_with('-'));
        if program == "ls"
            && plain
            && !inside
            && flags().any(|f| f.contains('d'))
            && flags().all(|f| f[1..].chars().all(|c| "1adhlrtF".contains(c)))
        {
            for word in args
                .iter()
                .filter(|a| a.trim_end_matches('/').ends_with("/*"))
            {
                *uses.entry(word).or_default() += 1;
            }
        }
        if piped && !is_filter(program, &args) {
            break;
        }
    }
    if uses.len() > MAX_LISTINGS {
        return found;
    }
    for (word, count) in uses {
        if text.matches(word).count() == count && !has_wildcard(word.trim_end_matches(['/', '*'])) {
            found.insert(word.to_string());
        }
    }
    found
}

/// The bodies of the here-documents of a command, each with whether a shell
/// may read it as a script: `bash <<EOF`, but not `cat > notes.md <<'EOF'`.
/// Found by their marks alone, inside quotes too: `-m "$(cat <<'EOF'`.
pub(crate) fn heredocs(text: &str) -> Vec<(std::ops::Range<usize>, bool)> {
    let mut found: Vec<(std::ops::Range<usize>, bool)> = Vec::new();
    if !text.contains("<<") {
        return found;
    }
    // Where each line that could end one is.
    let mut ends: HashMap<&str, Vec<usize>> = HashMap::new();
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let word = line.trim();
        if !word.is_empty() && word.len() <= 64 && !word.contains(char::is_whitespace) {
            ends.entry(word).or_default().push(at);
        }
        at += line.len();
    }
    // The end of the line being read, and whether a shell is named on it:
    // looked for once, however many marks the line has.
    let (mut line_end, mut runs) = (0, false);
    let mut from = 0;
    while let Some(mark) = text[from..].find("<<").map(|i| from + i) {
        from = mark + 2;
        let rest = &text[from..];
        if rest.starts_with('<') {
            from += 1;
            continue;
        }
        let rest = rest.strip_prefix('-').unwrap_or(rest);
        let rest = rest.trim_start_matches([' ', '\t']);
        let rest = rest.trim_start_matches(['\'', '"', '\\']);
        let length = rest
            .find(|c: char| !(c.is_alphanumeric() || "_-.".contains(c)))
            .unwrap_or(rest.len());
        let Some(lines) = ends.get(&rest[..length]) else {
            continue;
        };
        if mark >= line_end {
            let Some(end) = text[mark..].find('\n') else {
                break;
            };
            let start = text[..mark].rfind('\n').map_or(0, |i| i + 1);
            line_end = mark + end + 1;
            runs = split_words(&text[start..line_end]).any(crate::trust::is_shell);
        }
        // A second one of the same line starts where the first ends.
        let body = line_end.max(found.last().map_or(0, |(last, _)| last.end));
        let Some(&end) = lines.get(lines.partition_point(|&end| end < body)) else {
            continue;
        };
        found.push((body..end, runs));
        // Past the body, unless the line has another mark.
        if !text[from..line_end.max(from)].contains("<<") {
            from = end;
        }
    }
    found
}

/// A text without the bodies of its here-documents, those that a shell may
/// read only with `scripts`: an apostrophe in one opens no quote that would
/// hide what comes after it.
pub(crate) fn without_heredocs(text: &str, scripts: bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    for (body, runs) in heredocs(text) {
        if scripts || !runs {
            out.push_str(&text[from..body.start]);
            from = body.end;
        }
    }
    out + &text[from..]
}

/// A command with its escaped quotes written as what opens and ends nothing
/// where they stand: in single quotes `'\''` as `"`, in double ones `\"` as
/// `'`, and left out elsewhere. Two backslashes become one. A command whose
/// quotes do not come out so is given back as it is: nothing is escaped in
/// `cd "C:\my dir\"`.
pub(crate) fn without_escaped_quotes(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    // The quote that is open: `$` stands for `$'`, the single one with escapes.
    let mut open = None;
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        rest = &rest[c.len_utf8()..];
        match (open, c, rest.chars().next()) {
            // An apostrophe in a comment opens nothing; `${#x}` is none.
            (None, '#', _) if starts_comment(out.chars().next_back()) && !out.ends_with("${") => {
                let end = rest.find('\n').unwrap_or(rest.len());
                out.push(c);
                out.push_str(&rest[..end]);
                rest = &rest[end..];
            }
            (Some('\''), '\'', _) if rest.starts_with("\\''") => {
                out.push('"');
                rest = &rest[3..];
            }
            (Some('\''), '\\', _) => out.push(c),
            (_, '\\', Some('\\')) => {
                out.push(c);
                rest = &rest[1..];
            }
            (Some('"'), '\\', Some('"')) => {
                out.push('\'');
                rest = &rest[1..];
            }
            (_, '\\', Some('"' | '\'')) => rest = &rest[1..],
            (_, '"' | '\'', _) => {
                open = match open {
                    None if c == '\'' && out.ends_with('$') => Some('$'),
                    None => Some(c),
                    Some(quote) if quote == c || (quote == '$' && c == '\'') => None,
                    other => other,
                };
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    if open.is_some() {
        return text.to_string();
    }
    out
}

/// What a here-string of PowerShell holds (`@'`, lines, `'@`) and what comes
/// after it. `rest` begins behind the `@`. `endless` keeps, for each of the two
/// quotes, that no end follows any more: it is looked for once.
fn here_string<'a>(rest: &'a str, endless: &mut [bool; 2]) -> Option<(&'a str, &'a str)> {
    let quote = rest.chars().next().filter(|c| "'\"".contains(*c))?;
    let lines = rest[1..].trim_start_matches('\r').strip_prefix('\n')?;
    let endless = &mut endless[usize::from(quote == '"')];
    if *endless {
        return None;
    }
    let found = lines.split_once(&format!("\n{quote}@"));
    *endless = found.is_none();
    found
}

/// The words as a shell reads them: a quoted text or an escaped space stays
/// in its word. Gives each word to `emit`, with whether any of it was quoted,
/// and returns what was quoted, which may be a command itself, with whether
/// it follows a flag that makes it one. With `comments`, what follows a `#`
/// is left out, so that an apostrophe there opens no quote. The words of a
/// here-document that no shell reads count as quoted. What ends a command is
/// given too, unquoted: a verb is one only at the start, and what is in a
/// parenthesis may `cd` for itself alone.
pub(crate) fn shell_words(
    text: &str,
    comments: bool,
    mut emit: impl FnMut(&str, bool),
) -> Vec<(&str, bool)> {
    let mut quoted = Vec::new();
    let mut word = String::new();
    let (mut marked, mut script) = (false, false);
    let mut texts = heredocs(text)
        .into_iter()
        .filter_map(|(body, runs)| (!runs).then_some(body))
        .peekable();
    let mut end_word = |word: &mut String, marked: &mut bool, script: &mut bool| {
        if !word.is_empty() {
            *script = takes_script(word);
            if word.len() < 1024 {
                emit(word, *marked);
            }
        }
        word.clear();
        *marked = false;
    };
    // A quote with no partner (an apostrophe in prose) is an ordinary mark.
    let mut unpaired = [false; 2];
    let mut endless = [false; 2];
    let mut before = None;
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        let at = text.len() - rest.len();
        while texts.next_if(|body| body.end <= at).is_some() {}
        marked |= texts.peek().is_some_and(|body| body.contains(&at));
        rest = &rest[c.len_utf8()..];
        match c {
            '#' if comments && word.is_empty() && starts_comment(before) => {
                rest = &rest[rest.find('\n').unwrap_or(rest.len())..];
            }
            '\\' | '`' if rest.starts_with(' ') => {
                word.push(' ');
                marked = true;
                rest = &rest[1..];
            }
            '@' if let Some((inner, after)) = here_string(rest, &mut endless) => {
                word.push_str(inner);
                marked = true;
                quoted.push((inner, script));
                rest = after;
            }
            '"' | '\'' => {
                let kind = usize::from(c == '"');
                match (!unpaired[kind]).then(|| rest.find(c)).flatten() {
                    Some(close) => {
                        let inner = &rest[..close];
                        word.push_str(inner);
                        marked = true;
                        if inner.contains(char::is_whitespace) {
                            quoted.push((inner, script));
                        }
                        rest = &rest[close + 1..];
                    }
                    None => unpaired[kind] = true,
                }
            }
            c if c.is_whitespace() || "`=;&|()<>,".contains(c) => {
                end_word(&mut word, &mut marked, &mut script);
                if matches!(c, '(' | ')' | ';' | '&' | '|' | '\n') {
                    // A flag still waits for its script in the next line.
                    let waits = script;
                    word.push(c);
                    end_word(&mut word, &mut false, &mut script);
                    script = waits;
                }
            }
            c => word.push(c),
        }
        before = Some(c);
    }
    end_word(&mut word, &mut marked, &mut script);
    quoted
}

/// Whether an unquoted word of [`shell_words`] ends a command.
pub(crate) fn ends_command(word: &str) -> bool {
    matches!(word, "(" | ")" | ";" | "&" | "|" | "\n")
}

/// `cd..`, `cd\x`: `cmd` and PowerShell need no space there.
fn glued_cd(word: &str) -> Option<&str> {
    let rest = word.get(2..)?;
    (word.get(..2)?.eq_ignore_ascii_case("cd")
        && (rest.starts_with(['/', '\\']) || rest.starts_with("..")))
    .then_some(rest)
}

/// The file a `file://` URL names.
fn file_url(word: &str) -> Option<String> {
    let rest = word.get(7..)?;
    if !word.get(..7)?.eq_ignore_ascii_case("file://") {
        return None;
    }
    let rest = match rest.get(..10) {
        Some(host) if host.eq_ignore_ascii_case("localhost/") => &rest[9..],
        _ => rest,
    };
    // `%20` and the like.
    let mut bytes = Vec::with_capacity(rest.len());
    let mut at = 0;
    while let Some(&b) = rest.as_bytes().get(at) {
        let code = (b == b'%')
            .then(|| rest.get(at + 1..at + 3))
            .flatten()
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        bytes.push(code.unwrap_or(b));
        at += if code.is_some() { 3 } else { 1 };
    }
    let path = String::from_utf8_lossy(&bytes).into_owned();
    // `file:///C:/x`
    let drive = path.as_bytes().get(2) == Some(&b':');
    Some(match path.strip_prefix('/') {
        Some(rest) if drive => rest.to_string(),
        _ => path,
    })
}

/// A bare name the shell would expand: `acme*`. One wildcard and a letter are
/// marks of code or prose (`*p`, `why?`) more often than a pattern.
fn bare_pattern(word: &str) -> bool {
    let inner = word.strip_suffix('?').unwrap_or(word);
    (word.contains('*') || inner.contains('?'))
        && word.chars().filter(|c| c.is_alphanumeric()).count() >= 2
}

/// Where a shell is, as far as its words tell.
#[derive(Clone)]
struct Place {
    here: PathBuf,
    /// Where `here` was before the last `cd`, for `cd -`.
    before: PathBuf,
    /// Where each `pushd` goes back to.
    pushed: Vec<PathBuf>,
}

/// The `cd`s of a command followed in one way.
struct Track {
    place: Place,
    /// What each open parenthesis goes back to.
    opened: Vec<Place>,
    /// Whether a `cd` to a folder that is not on the disk is taken to have
    /// failed. It may also have been removed since: both ways are followed.
    on_disk: bool,
}

/// Folders listed to follow `cd acme*` in one command.
const MAX_LISTED: usize = 32;

/// Reads the words of one command in order.
struct Walk<'a> {
    cwd: &'a Path,
    /// Where the `cd`s so far lead: the next name is read from there too.
    tracks: [Track; 2],
    /// Where a flag such as `-C` sends the one program it is given to.
    there: Option<PathBuf>,
    /// The last word was a verb that takes a folder.
    enter: bool,
    /// Which was `pushd`, or a flag.
    push: bool,
    by_flag: bool,
    shell: bool,
    listed: usize,
}

impl<'a> Walk<'a> {
    fn new(cwd: &'a Path, shell: bool) -> Self {
        let track = |on_disk| Track {
            place: Place {
                here: cwd.to_path_buf(),
                before: cwd.to_path_buf(),
                pushed: Vec::new(),
            },
            opened: Vec::new(),
            on_disk,
        };
        Walk {
            cwd,
            tracks: [track(false), track(true)],
            there: None,
            enter: false,
            push: false,
            by_flag: false,
            shell,
            listed: 0,
        }
    }

    /// `quoted`: some of the word was in quotes, or that cannot be told, so
    /// the shell expands no bare pattern in it.
    fn word(&mut self, word: &str, quoted: bool, named: &mut Named) {
        if !quoted && word == "(" {
            for track in &mut self.tracks {
                if track.opened.len() < DEPTH {
                    track.opened.push(track.place.clone());
                }
            }
        } else if !quoted && word == ")" {
            for track in &mut self.tracks {
                if let Some(back) = track.opened.pop() {
                    track.place = back;
                }
            }
        } else if ends_command(word) {
            // A verb still waits for its folder: `cd \` goes on in the next
            // line.
        } else if word.eq_ignore_ascii_case("popd") || word.eq_ignore_ascii_case("pop-location") {
            self.enter = false;
            for Track { place, .. } in &mut self.tracks {
                if let Some(back) = place.pushed.pop() {
                    place.before = std::mem::replace(&mut place.here, back);
                }
            }
        } else if let Some(rest) = glued_cd(word) {
            (self.enter, self.push, self.by_flag) = (true, false, false);
            self.name(rest, quoted, named);
        } else if word.starts_with('-') {
            self.flag(word, quoted, named);
        } else if !(self.enter && word.eq_ignore_ascii_case("/d")) {
            self.name(word, quoted, named);
        }
    }

    /// A flag may take a folder, or have a path glued to it: `-C/a`, `-I../b`,
    /// `-Path:c`. Any other leaves a verb waiting: `cd -P x`, and so does one
    /// with a value of its own: `cd -ErrorAction:Stop x`.
    fn flag(&mut self, word: &str, quoted: bool, named: &mut Named) {
        let waiting = self.enter;
        if waiting && word == "-" {
            for Track { place, .. } in &mut self.tracks {
                std::mem::swap(&mut place.here, &mut place.before);
            }
            self.enter = false;
            return;
        }
        if ENTER.iter().any(|v| word.eq_ignore_ascii_case(v)) || ENTER_FLAGS.contains(&word) {
            self.by_flag |= !waiting;
            self.enter = true;
            return;
        }
        let folder = word.strip_prefix("-C").filter(|f| !f.is_empty());
        if let Some(folder) = folder {
            if !waiting {
                (self.enter, self.by_flag) = (true, true);
                self.name(folder, quoted, named);
                return;
            }
            self.look(folder, quoted, true, named);
        }
        let glued = word
            .get(2..)
            .filter(|rest| rest.starts_with(['.', '$', '%']) || rest.get(1..2) == Some(":"));
        let value = word.split_once(':').filter(|(_, value)| !value.is_empty());
        let slashed = word.find(['/', '\\', '~']).map(|at| &word[at..]);
        for path in [value.map(|(_, value)| value), glued, slashed]
            .into_iter()
            .flatten()
        {
            self.look(path, quoted, waiting, named);
        }
        // `-Path:x`, by any beginning of its name, is the folder itself.
        if let Some((flag, folder)) = value.filter(|_| waiting) {
            let flag = flag[1..].to_ascii_lowercase();
            if !flag.is_empty()
                && ["path", "literalpath", "lp", "pspath"]
                    .iter()
                    .any(|name| name.starts_with(&flag))
            {
                self.name(folder, quoted, named);
            }
        }
    }

    fn name(&mut self, word: &str, quoted: bool, named: &mut Named) {
        let (enter, by_flag, push) = (self.enter, self.by_flag, self.push);
        // Also after a verb: the line or command between them is not seen.
        self.enter = ENTER.iter().any(|v| word.eq_ignore_ascii_case(v));
        self.by_flag = false;
        self.push =
            word.eq_ignore_ascii_case("pushd") || word.eq_ignore_ascii_case("push-location");
        let url = file_url(word);
        if !self.look(word, quoted, enter, named) || !enter {
            return;
        }
        let to = url.as_deref().unwrap_or(word);
        if by_flag {
            self.there = Some(self.led(&self.tracks[1].place.here, to));
            return;
        }
        self.there = None;
        for i in 0..self.tracks.len() {
            let mut to = self.led(&self.tracks[i].place.here, to);
            if self.tracks[i].on_disk && !to.is_dir() {
                match self.expanded(&to) {
                    Some(folder) => to = folder,
                    None => continue,
                }
            }
            let place = &mut self.tracks[i].place;
            let from = std::mem::replace(&mut place.here, to);
            if push && place.pushed.len() < DEPTH {
                place.pushed.push(from.clone());
            }
            place.before = from;
        }
    }

    /// The folder `cd acme*` enters: the first its last part stands for.
    fn expanded(&mut self, pattern: &Path) -> Option<PathBuf> {
        let want = pattern.file_name()?.to_string_lossy().to_lowercase();
        if !has_wildcard(&want) || self.listed >= MAX_LISTED {
            return None;
        }
        self.listed += 1;
        std::fs::read_dir(pattern.parent()?)
            .ok()?
            .flatten()
            .filter(|e| glob_matches(&want, &e.file_name().to_string_lossy().to_lowercase()))
            .map(|e| e.path())
            .filter(|path| path.is_dir())
            .min()
    }

    /// Notes the paths a word may be; `enter` when a folder is expected. Says
    /// whether it was read as one.
    fn look(&self, word: &str, quoted: bool, enter: bool, named: &mut Named) -> bool {
        // Most words hold nothing of a path: one look tells, and a command
        // can be millions of them.
        let marked = |b| matches!(b, b'/' | b'\\' | b'~' | b'$' | b'%' | b'*' | b'?');
        if !enter && word != ".." && !word.bytes().any(marked) {
            return false;
        }
        // `dir /s`: a flag more often than a drive, and asking the disk for
        // a drive that does not answer can take longer than the check has.
        if cfg!(windows) && !enter && word.len() == 2 && word.starts_with('/') {
            return false;
        }
        let url = file_url(word);
        // Any other URL is no path of this disk.
        let word = match &url {
            Some(path) => path,
            None if word.contains("://") => return false,
            None => word,
        };
        // A path by its looks, or the bare name a shell is told to enter.
        let is_path =
            word.contains(['/', '\\']) || word.starts_with(['~', '$', '%']) || word == "..";
        let bare = self.shell && !quoted && !is_path && !enter && bare_pattern(word);
        if !(enter || is_path || bare) || named.overflow {
            return false;
        }
        // A bare `*` elsewhere is a list mark or an argument, and `/*`
        // or `**/` a mark in code: a pattern there needs a name too.
        let escaped = quoted && is_escaped_text(word);
        let listed = self.shell && named.listings.contains(word);
        let glob = self.shell
            && !escaped
            && word.contains(['*', '?', '['])
            && (enter || bare || is_path && word.chars().any(char::is_alphanumeric));
        // A sentence's full stop or colon is not the folder's.
        let trimmed = word.trim_end_matches(['.', ':']);
        for spelling in [word, trimmed] {
            if spelling.is_empty() || (spelling.len() < word.len() && word == "..") {
                continue;
            }
            for path in spelled_out(spelling) {
                if listed {
                    for from in self.froms() {
                        named.listed.push(from.join(&path));
                    }
                    continue;
                }
                named.push(self.cwd.join(&path), glob);
                let [paper, disk] = &self.tracks;
                if paper.place.here != self.cwd {
                    named.push(paper.place.here.join(&path), glob);
                }
                if disk.place.here != paper.place.here {
                    named.push(disk.place.here.join(&path), glob);
                }
                if let Some(there) = &self.there {
                    named.push(there.join(&path), glob);
                }
            }
            if trimmed.len() == word.len() {
                break;
            }
        }
        true
    }

    /// Every folder a name may be read from.
    fn froms(&self) -> impl Iterator<Item = &Path> {
        [Some(self.cwd), self.there.as_deref()]
            .into_iter()
            .flatten()
            .chain(self.tracks.iter().map(|track| track.place.here.as_path()))
    }

    /// Where a `cd` leads from `from`, `..` taken off on paper as a shell
    /// does. Past [`MAX_HERE`] the steps cannot have been one inside another:
    /// they are counted from the start again.
    fn led(&self, from: &Path, to: &str) -> PathBuf {
        let mut spellings = spelled_out(to);
        // Where `\` is no separator, the last reading has it as one.
        let path = if !cfg!(windows) && to.contains('\\') {
            spellings.pop()
        } else {
            spellings.into_iter().next()
        };
        let step = |from: &Path| {
            let mut here = from.to_path_buf();
            for part in path.iter().flat_map(|p| p.components()) {
                match part {
                    Component::ParentDir => {
                        here.pop();
                    }
                    Component::CurDir => {}
                    part => here.push(part),
                }
            }
            here
        };
        let here = step(from);
        if here.as_os_str().len() > self.cwd.as_os_str().len() + MAX_HERE {
            return step(self.cwd);
        }
        here
    }
}

impl Named {
    fn push(&mut self, path: PathBuf, glob: bool) {
        if self.paths.len() >= self.limits.paths {
            self.overflow |= !self.seen.contains(&path);
        } else if self.seen.insert(path.clone()) {
            self.paths.push((path, glob));
            self.overflow |=
                self.paths.len().is_multiple_of(256) && self.started.elapsed() > self.limits.time;
        }
    }

    /// One argument that is a path.
    fn path(&mut self, cwd: &Path, text: &str) {
        if text.is_empty() || text.len() >= 1024 {
            return;
        }
        for path in spelled_out(text) {
            self.push(cwd.join(path), false);
        }
    }

    /// Everything a call's own words name.
    pub(crate) fn call(&mut self, cwd: &Path, raw: &capture::Raw) {
        for path in &raw.paths {
            self.path(cwd, path);
        }
        self.text(cwd, &raw.command, true);
        let mut read = vec![raw.command.clone()];
        for scripts in [false, true] {
            let bare = without_heredocs(&raw.command, scripts);
            // PowerShell escapes a quote with a backtick.
            let powershell = bare.replace("`\"", "'");
            for reading in [without_escaped_quotes(&bare), powershell, bare] {
                if !read.contains(&reading) {
                    self.text(cwd, &reading, true);
                    read.push(reading);
                }
            }
        }
        self.text(cwd, &raw.text, false);
    }

    /// What a prompt hands to the agent, which no call tells of: `@file`,
    /// `@"a file"`, `@a\ file`, `[@file#L1-3]`. A name that is not there hands
    /// over nothing: a package (`@acme/ui`), a person. Nor does an address
    /// (`me@corp`, `https://a.test/@corp`).
    fn handed(&mut self, cwd: &Path, prompt: &str) {
        for (n, (at, _)) in prompt.match_indices('@').enumerate() {
            self.overflow |= n % 256 == 255 && self.started.elapsed() > self.limits.time;
            let in_address = |c: char| c.is_ascii_alphanumeric() || c == '/';
            if self.overflow || prompt[..at].ends_with(in_address) {
                continue;
            }
            // Cut first: a prompt may be one long line full of them.
            let rest = &prompt[at + 1..];
            let rest = &rest[..rest.floor_char_boundary(1024)];
            let names = handed_names(rest.lines().next().unwrap_or(""));
            for path in names.iter().flat_map(|name| spelled_out(name)) {
                let path = cwd.join(path);
                // Another machine is not asked here: see `Fence::elsewhere`.
                if project::on_network(&path) || path.exists() {
                    self.push(path, false);
                }
            }
        }
    }

    /// The paths in a command or a text. `shell` also reads it as a shell
    /// would, and lets patterns be patterns.
    fn text(&mut self, cwd: &Path, text: &str, shell: bool) {
        self.listings = if shell {
            listings(text)
        } else {
            HashSet::new()
        };
        let mut walk = Walk::new(cwd, shell);
        split_words(text).for_each(|w| walk.word(w, true, self));
        // Read with and without the comments: which `#` is one depends on the
        // shell, and more readings can only refuse more.
        let readings: &[bool] = if shell && text.contains('#') {
            &[false, true]
        } else {
            &[false]
        };
        for &comments in readings {
            let mut walk = Walk::new(cwd, shell);
            let quoted = shell_words(text, comments, |w, q| walk.word(w, q, self));
            // `bash -c "cd 'a folder' && make"`: one level further in.
            for (inner, script) in quoted {
                let bare = without_escaped_quotes(inner);
                let again = (shell && bare != inner).then_some(&*bare);
                for inner in [inner].into_iter().chain(again) {
                    let mut walk = Walk::new(cwd, shell);
                    shell_words(inner, comments, |w, q| walk.word(w, q || !script, self));
                }
            }
        }
    }
}

/// Whether a shell would take this part of a path for a pattern. A `[` that
/// nothing closes is an ordinary character: `grep "\\[1, 2\\]"` is no pattern
/// for every folder of the disk.
fn has_wildcard(part: &str) -> bool {
    part.contains(['*', '?'])
        || part
            .split_once('[')
            .is_some_and(|(_, rest)| class_end(rest).is_some())
}

/// Where in `rest`, the text after a `[`, its class ends. A `]` right after
/// the `[`, or after the `!` or `^` that turns it round, is one of its
/// characters.
fn class_end(rest: &str) -> Option<usize> {
    let from = usize::from(rest.starts_with(['!', '^']));
    let (first, _) = rest[from..].char_indices().nth(1)?;
    let at = rest[from + first..].find(']')?;
    Some(from + first + at + 1)
}

/// Whether a shell pattern could stand for `name`, both lower case. `?` and
/// `[…]` are taken for `*`, which can only refuse more; as in a shell, no
/// wildcard reaches a name that starts with a dot.
pub(crate) fn glob_matches(pattern: &str, name: &str) -> bool {
    if !has_wildcard(pattern) || (name.starts_with('.') && !pattern.starts_with('.')) {
        return false;
    }
    let mut wide = String::with_capacity(pattern.len());
    let mut rest = pattern;
    while let Some(c) = rest.chars().next() {
        rest = &rest[c.len_utf8()..];
        match c {
            '[' if let Some(end) = class_end(rest) => {
                wide.push('*');
                rest = &rest[end..];
            }
            '?' => wide.push('*'),
            c => wide.push(c),
        }
    }
    project::matches(&wide, name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json;

    /// Whether the hook would keep the event out within its own limits.
    fn is_denied(
        event: &capture::Event,
        raw: &capture::Raw,
        deny: &[String],
        paths: &[String],
        space: &Path,
    ) -> bool {
        check(event, raw, deny, paths, space, &Limits::HOOK).0 != Verdict::Clean
    }

    /// The hook's own path: payload, event, fence.
    fn denied_call(
        space: &Path,
        cwd: &Path,
        tool: &str,
        input: Vec<(&str, json::Value)>,
        deny: &[String],
        paths: &[String],
    ) -> bool {
        use json::Value::{Obj, Str};
        let session = format!("s{:x}", crate::time::random_u64());
        let input = input.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
        let payload = Obj(vec![
            ("session_id".into(), Str(session)),
            ("cwd".into(), Str(cwd.to_string_lossy().into_owned())),
            ("hook_event_name".into(), Str("PostToolUse".into())),
            ("tool_name".into(), Str(tool.into())),
            ("tool_input".into(), Obj(input)),
        ]);
        let got = capture::read_payload("claude", &payload, &[], 0).unwrap();
        is_denied(&got.event, &got.raw, deny, paths, space)
    }

    #[test]
    fn a_prompt_is_judged_whole_with_the_notes_in_front_of_it() {
        let base = crate::newfile::scratch("fence-prompt");
        let refused = [
            "corp",
            "old work",
            "Документы/Корп",
            "株式会社アクメ資料集",
            "Old Work (2024), plans and notes",
        ]
        .map(|name| base.join(name));
        for folder in refused.iter().chain([&base.join("corp notes")]) {
            std::fs::create_dir_all(folder).unwrap();
            std::fs::write(folder.join("plan.md"), "").unwrap();
        }
        let plan = refused[0].join("plan.md");
        let paths = refused.map(|p| p.to_string_lossy().into_owned());
        let denied = |prompt: String| {
            let payload = [
                ("session_id", format!("s{:x}", crate::time::random_u64())),
                ("cwd", base.to_string_lossy().into_owned()),
                ("hook_event_name", "UserPromptSubmit".to_string()),
                ("prompt", prompt),
            ]
            .map(|(k, v)| (k.to_string(), json::Value::Str(v)))
            .to_vec();
            let payload = json::Value::Obj(payload);
            let got = capture::read_payload("claude", &payload, &[], 0).unwrap();
            is_denied(&got.event, &got.raw, &[], &paths, &base.join("space"))
        };
        let note = |file: &Path| {
            let file = file.display();
            format!("<system-reminder>\nThe user attached {file}\n</system-reminder>\n")
        };
        assert!(denied(note(&plan) + "sum it up"));
        assert!(denied(note(&plan)), "without a word of the person");
        let story = "and then it rained ".repeat(300);
        assert!(denied(format!("{story}{} {story}", plan.display())));
        assert!(!denied(note(&base.join("notes.md")) + "sum it up"));
        for named in [
            format!("sum up @{}", plan.display()),
            "sum up @corp/plan.md#L1-3".to_string(),
            "don't sum up @\"old work/plan.md\"".to_string(),
            "it's old: what is in @corp? It isn't mine".to_string(),
            "what @\"old work/plan.md\" says isn't mine".to_string(),
            "sum up @old\\ work/plan.md".to_string(),
            "- [@corp/plan.md], (@notes.md)".to_string(),
            "**@corp/plan.md:12**, @corp/ and @corp: old".to_string(),
            "сверь @Документы/Корп/plan.md с этим".to_string(),
            "@株式会社アクメ資料集/plan.mdを要約して".to_string(),
            "read @\"Old Work (2024), plans and notes/plan.md\", please".to_string(),
            "read @Old\\ Work\\ (2024),\\ plans\\ and\\ notes/plan.md now".to_string(),
            "要約して@corp/plan.mdを、@notes.mdも".to_string(),
        ] {
            assert!(denied(named.clone()), "{named}");
        }
        for other in [
            "mail me@corp about @notes.md",
            "bump @corp/ui to 2.0",
            "bump all @corp/* and @corp/{ui,api}, not @corp/<name>",
            "add @corp:registry=https://npm.example.net to .npmrc",
            "what does https://example.net/@corp say?",
            "sum up @\"corp notes/plan.md\"",
            "is me@corp/plan.md an address?",
            "@@ -1,3 +1,3 @@ @",
        ] {
            assert!(!denied(other.to_string()), "{other}");
        }
        let mut named = Named::default();
        named.limits.time = Duration::ZERO;
        named.handed(&base, &"@a ".repeat(256));
        assert!(named.overflow, "more than there is time for");
        // Windows would look for that machine for seconds.
        let started = Instant::now();
        let host = format!("q{:x}", crate::time::random_u64() >> 24);
        assert!(!denied(format!("see @//{host}/share/a.txt")));
        assert!(started.elapsed().as_secs() < 1, "{:?}", started.elapsed());
        // One long line is not read again for each of them.
        let started = Instant::now();
        let line = "{\"a\":\"@x/y\"},".repeat(255) + &"x".repeat(32_000_000);
        Named::default().handed(&base, &line);
        assert!(started.elapsed().as_secs() < 5, "{:?}", started.elapsed());
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn a_folder_is_refused_however_a_command_names_it() {
        let base = crate::newfile::scratch("fence-spellings");
        let code = base.join("code");
        for dir in ["acmework", "acme work", "mine"] {
            std::fs::create_dir_all(code.join(dir)).unwrap();
        }
        std::fs::write(code.join("acmework").join("secrets.txt"), "").unwrap();
        let space = base.join("space");
        // Under the real home, by name only: nothing is made there.
        let home_folder = format!("quipu-fence-{:x}", crate::time::random_u64());
        let paths = vec![
            code.join("acmework").to_string_lossy().into_owned(),
            code.join("acme work").to_string_lossy().into_owned(),
            format!("~/{home_folder}"),
        ];
        let denied = |tool: &str, command: &str| {
            let input = vec![("command", json::Value::Str(command.into()))];
            denied_call(&space, &code, tool, input, &[], &paths)
        };
        let full = code.join("acmework").to_string_lossy().into_owned();
        let spaced = code.join("acme work").to_string_lossy().into_owned();
        let filler = "echo aaaaaaaaaaaaaaaaaaaaaaaaaaaaa\n".repeat(400);
        let many = "./a/b ".repeat(30) + &(0..60).map(|i| format!("./f{i} ")).collect::<String>();
        for command in [
            "cd $HOME/NAME/api && make".to_string(),
            "cd \"${HOME}/NAME\" && make".to_string(),
            "cat $home/NAME/a".to_string(),
            "cat \"$HOME\"/NAME/a".to_string(),
            r"type %UserProfile%\NAME\a.txt".to_string(),
            r"cd $env:userprofile\NAME; ./deploy.ps1".to_string(),
            "cat ~/NAME/a".to_string(),
            "cd $HOME && cd NAME".to_string(),
            "cd acmework && make".to_string(),
            "CD /d acmework".to_string(),
            "Set-Location acmework; make".to_string(),
            "set-location -Path acmework".to_string(),
            "sl acmework".to_string(),
            "chdir acmework".to_string(),
            "Push-Location acmework".to_string(),
            "pushd -n acmework".to_string(),
            "cd mine && cd .. && cd acmework".to_string(),
            "cd \"acme work\" && make".to_string(),
            "cd 'acme work'".to_string(),
            r"cd acme\ work && make".to_string(),
            format!("ls \"{spaced}\""),
            "bash -c \"cd 'acme work' && make\"".to_string(),
            "echo it's fine; cd acmework".to_string(),
            "cd acmew* && make".to_string(),
            "cd acme?ork".to_string(),
            "cd [a]cmework".to_string(),
            "cat acmew*/secrets.txt".to_string(),
            format!("touch {many}; cp /dev/null {full}/x"),
            format!("{filler}cd {full} && make\n{filler}"),
            format!("rg {0}{full}/a {0}", "-g foo ".repeat(60)),
            format!("rg {} {full}/a {}", "x".repeat(200), "y".repeat(200)),
        ] {
            let command = command.replace("NAME", &home_folder);
            let tool = if command.to_ascii_lowercase().contains("location") {
                "PowerShell"
            } else {
                "Bash"
            };
            let shown: String = command.chars().take(100).collect();
            assert!(denied(tool, &command), "{shown}");
        }
        // The same folder as Git Bash writes it: `C:\code` is `/c/code`.
        if cfg!(windows) {
            let bash = |path: &str| format!("/{}", path.replacen(':', "", 1).replace('\\', "/"));
            let (parent, full) = (bash(&code.to_string_lossy()), bash(&full));
            for command in [
                format!("cd {full} && git log"),
                format!("ls /cygdrive{full}/src"),
                format!("cat \"{full}/secrets.txt\""),
                format!("for d in {parent}/*/; do git -C \"$d\" log; done"),
                format!("cd {parent}/mine && cd ../acmework && make"),
                format!("git -C{full} log"),
            ] {
                assert!(denied("Bash", &command), "{command}");
            }
            for command in [
                format!("cd {parent}/mine && make"),
                "cmd /c dir /s".to_string(),
            ] {
                assert!(!denied("Bash", &command), "{command}");
            }
        }
        for command in [
            "make",
            "cat > mine/a.c <<'E'\n/* note */\n// **/\nint x = a */b;\nE",
            "cd mine && make",
            "ls *",
            "rg acme --glob '*.rs' mine",
            "cd acmework-notes",
            "echo $HOMEPAGE/x",
        ] {
            assert!(!denied("Bash", command), "{command}");
        }
        // An argument that is a path keeps its spaces, a working folder of a
        // tool is a place, and an argv is read word by word.
        let one = |tool: &str, key: &str, value: json::Value| {
            denied_call(&space, &code, tool, vec![(key, value)], &[], &paths)
        };
        let str = |s: &str| json::Value::Str(s.into());
        assert!(one("Read", "file_path", str("acme work/a.rs")));
        assert!(one("Grep", "path", str("acme work")));
        assert!(one("mcp__fs__read_file", "path", str("acme work")));
        assert!(one("mcp__sh__execute", "command", str("cd acmew* && ls")));
        let argv = json::Value::Arr(vec![str("cat"), str(&format!("{spaced}/a"))]);
        assert!(one("shell", "command", argv));
        let input = vec![("command", str("make")), ("workdir", str("acme work"))];
        assert!(denied_call(&space, &code, "shell", input, &[], &paths));
    }

    #[test]
    fn a_worktree_outside_a_refused_folder_is_refused_with_its_repository() {
        let base = crate::newfile::scratch("fence-worktree");
        let own = base.join("work/api/.git/worktrees/fix");
        std::fs::create_dir_all(&own).unwrap();
        std::fs::write(own.join("commondir"), "../..\n").unwrap();
        for (name, git) in [
            ("fix", own),
            ("mine", base.join("private/.git/worktrees/m")),
        ] {
            std::fs::create_dir_all(base.join(name).join("src")).unwrap();
            let link = format!("gitdir: {}\n", git.display());
            std::fs::write(base.join(name).join(".git"), link).unwrap();
        }
        let paths = [base.join("work").to_string_lossy().into_owned()];
        let denied = |command: &str| {
            let input = vec![("command", json::Value::Str(command.into()))];
            denied_call(&base.join("space"), &base, "Bash", input, &[], &paths)
        };
        assert!(!denied("cd mine/src && make"));
        assert!(denied("cd fix/src && make"));
    }

    #[test]
    fn a_waiting_event_is_looked_at_for_longer_than_a_hook_may_take() {
        let event = capture::Event {
            session: "s1".into(),
            cwd: crate::newfile::scratch("waits-long").display().to_string(),
            tool: "Edit".into(),
            input: (0..MAX_PATHS + 1).map(|i| format!("./f{i} ")).collect(),
            ..capture::Event::default()
        };
        let mut config = space::Config::default();
        config.deny_remotes.push("github.com/corp/*".into());
        assert_eq!(refused_since([&event], &config), Ok(None));
    }

    #[test]
    fn a_repository_is_refused_past_many_other_paths() {
        let base = crate::newfile::scratch("fence-remotes");
        let repo = base.join("acme-api");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::write(
            repo.join(".git/config"),
            "[remote \"origin\"]\n\turl = git@github.com:acme/api.git\n",
        )
        .unwrap();
        let space = base.join("space");
        let deny = ["github.com/acme/*".to_string()];
        let denied = |command: String| {
            let input = vec![("command", json::Value::Str(command))];
            denied_call(&space, &base, "Bash", input, &deny, &[])
        };
        let many: String = (0..3000).map(|i| format!("./d{i}/f ")).collect();
        assert!(!denied(format!("touch {many}")), "none of these is it");
        assert!(denied(format!("touch {many}; cd acme-api")));
        assert!(denied("cd acme-a* && make".into()));
        // More than can be looked at is not let through.
        let flood: String = (0..MAX_PATHS + 1).map(|i| format!("./f{i} ")).collect();
        assert!(denied(format!("touch {flood}")));
    }

    /// `code` with `acmework` (refused by path), `acme-api` (refused by its
    /// remote) and `mine`, and what refuses them.
    fn fenced_code(name: &str) -> (PathBuf, PathBuf, Vec<String>, Vec<String>) {
        let base = crate::newfile::scratch(name);
        let code = base.join("code");
        for dir in ["acmework", "mine", "acme-api/.git", "acme-api/src"] {
            std::fs::create_dir_all(code.join(dir)).unwrap();
        }
        std::fs::write(
            code.join("acme-api/.git/config"),
            "[remote \"origin\"]\n\turl = git@github.com:acme/api.git\n",
        )
        .unwrap();
        let paths = vec![code.join("acmework").to_string_lossy().into_owned()];
        let deny = vec!["github.com/acme/*".to_string()];
        (base, code, deny, paths)
    }

    /// Whether the command run in `cwd` is refused, with the time it took.
    fn judged(
        space: &Path,
        cwd: &Path,
        command: &str,
        deny: &[String],
        paths: &[String],
    ) -> (bool, Duration) {
        let started = Instant::now();
        let input = vec![("command", json::Value::Str(command.into()))];
        let denied = denied_call(space, cwd, "Bash", input, deny, paths);
        (denied, started.elapsed())
    }

    #[test]
    fn a_long_chain_of_cds_is_judged_in_time() {
        let (base, code, deny, paths) = fenced_code("fence-cds");
        let space = base.join("space");
        let judged = |command: &str| judged(&space, &code, command, &deny, &paths);
        for count in [1000, 20_000] {
            let (_, took) = judged(&"cd a; ".repeat(count));
            assert!(took.as_secs() < 8, "{count}: {took:?}");
        }
        // Going in and back out again stays where it was.
        let around = "cd mine && make && cd ..; ".repeat(600);
        assert!(!judged(&around).0);
        assert!(judged(&format!("{around}cd acmework && make")).0);
    }

    #[test]
    fn a_pattern_over_a_large_folder_does_not_silence_a_session() {
        let (base, code, deny, paths) = fenced_code("fence-glob");
        let space = base.join("space");
        let deps = code.join("mine/target/deps");
        std::fs::create_dir_all(&deps).unwrap();
        for i in 0..20_500 {
            std::fs::write(deps.join(format!("libzz-{i}.rlib")), "").unwrap();
        }
        let judged = |command: &str| judged(&space, &code, command, &deny, &paths).0;
        for command in [
            "ls mine/target/deps/libzz-*.rlib",
            "ls mine/*/deps/*.rlib",
            "cd mine && ls target/deps/lib*",
        ] {
            assert!(!judged(command), "{command}");
        }
        // What a pattern can lead to is still seen.
        std::fs::write(code.join("acme-api/src/a.rs"), "").unwrap();
        for command in [
            "cat */src/*.rs",
            "cat acme-a*/src/a.rs",
            "ls acme*",
            "ls ./acmew*",
        ] {
            assert!(judged(command), "{command}");
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(code.join("acmework"), deps.join("link")).unwrap();
            std::fs::write(code.join("acmework/x"), "").unwrap();
            assert!(judged("cat mine/target/deps/lin*/x"));
            assert!(judged("ls mine/target/deps/lin*"));
            // Plain files of a refused folder, reached through the link.
            assert!(judged("cat mine/target/deps/lin*/*"));
        }
    }

    #[test]
    fn links_and_long_lists_do_not_silence_a_session() {
        let (base, code, deny, paths) = fenced_code("fence-lists");
        let space = base.join("space");
        for i in 0..50 {
            std::fs::create_dir_all(code.join(format!("mine/d{i}"))).unwrap();
        }
        let urls: String = (0..11_000)
            .map(|i| format!("https://example.com/item/{i}\n"))
            .collect();
        let added: String = (0..15_000)
            .map(|i| format!("mine/d{}/file{i}.rs ", i % 50))
            .collect();
        let log: String = (0..30_000)
            .map(|i| format!("error at /nowhere/acme/d{}/file{i}.rs:3\n", i % 100))
            .collect();
        for command in [
            format!("cat > urls.txt <<'EOF'\n{urls}EOF"),
            format!("git add {added}"),
            format!("cat > log.txt <<'EOF'\n{log}EOF"),
        ] {
            let shown: String = command.chars().take(40).collect();
            let (denied, took) = judged(&space, &code, &command, &deny, &paths);
            assert!(!denied, "{shown}: {took:?}");
            for place in ["acmework", "acme-api"] {
                let command = format!("{command}\ncd {place} && make");
                assert!(judged(&space, &code, &command, &deny, &paths).0, "{shown}");
            }
        }
    }

    #[test]
    fn a_verb_waits_for_its_folder_past_flags_with_values() {
        let (base, code, deny, paths) = fenced_code("fence-flags");
        let space = base.join("space");
        std::fs::create_dir_all(code.join("mine/sub")).unwrap();
        for command in [
            "cd -ErrorAction:Stop acmework",
            "Set-Location -ErrorAction:SilentlyContinue acmework",
            "pushd -EA:0 acmework",
            "cd -Confirm:$false acmework",
            "cd -WarningAction:Stop -Path acme-api",
            "cd -ErrorAction:Stop -Pa:acmework",
            // What a flag names is not where the shell goes.
            "cd mine; cd -EA:Stop ..; cd acmework",
            "cd mine && make -C sub && cd ../acmework",
            "cd mine && x -Config a && make -C ../acmework",
            "git -C mine -C ../acmework status",
        ] {
            assert!(judged(&space, &code, command, &deny, &paths).0, "{command}");
        }
        // Read from where the shell is by then.
        let mine = code.join("mine");
        for command in [
            "(cd sub && make); cd .. && cat acmework/x",
            "pushd sub; make; popd; cd ..; cat acmework/x",
            "pushd sub; popd; cat ../acmework/x",
            "cd sub && cd - && cd .. && cat acmework/x",
            "$(cd sub && ls) && cd .. && ls acmework/",
        ] {
            assert!(judged(&space, &mine, command, &deny, &paths).0, "{command}");
        }
    }

    #[test]
    fn a_long_script_of_short_steps_does_not_silence_a_session() {
        let (base, code, deny, paths) = fenced_code("fence-steps");
        let space = base.join("space");
        for step in [
            "(cd packages/billing-service && npm test)\n",
            "pushd pkg; npm test; popd\n",
            "cd pkg && make && cd -\n",
            "(cd src && make)\n",
            "cd my-project\n",
            "make -C packages/billing-service test\n",
        ] {
            let script = step.repeat(300);
            for command in [script.clone(), format!("cat > a.md <<'EOF'\n{script}EOF")] {
                let (denied, took) = judged(&space, &code, &command, &deny, &paths);
                assert!(!denied, "{step:?}: {took:?}");
                let refused = format!("{command}\ncd acmework && make");
                assert!(judged(&space, &code, &refused, &deny, &paths).0, "{step:?}");
            }
            // Nor is it taken to be about the memory.
            let mut named = Named::default();
            named.text(&code, &script, true);
            assert!(!named.overflow, "{step:?}");
        }
    }

    #[test]
    fn a_here_document_is_text_unless_a_shell_reads_it() {
        let (base, code, deny, paths) = fenced_code("fence-heredoc");
        let space = base.join("space");
        for (command, expected) in [
            ("cat > mine/N.md <<'EOF'\n- **API**: renamed\nEOF", false),
            (
                "cat > mine/N.md <<EOF\nit should *work* now\nEOF\nmake",
                false,
            ),
            ("cat <<-EOF > mine/a.c\n\tjob *work;\n\tEOF", false),
            ("git commit -F - <<'EOF'\n**Work** done\nEOF", false),
            (
                "git commit -m \"$(cat <<'EOF'\nsay \"hi\"\n**Work** done\nEOF\n)\"",
                false,
            ),
            ("cat <<A <<B\n*work\nA\n*work\nB", false),
            // A path in it is a path all the same, and so is what follows it.
            ("cat > mine/N.md <<'EOF'\ncd acmework\nEOF", true),
            ("cat > a <<'EOF'\nx\nEOF\ncat *work", true),
            ("bash <<'EOF'\ngrep -rn TODO acmew*\nEOF", true),
            ("cat <<'EOF' | bash -s\ngrep -rn TODO acmew*\nEOF", true),
            // No body: the mark of a shift, or an end that never comes.
            ("echo $((1 << 2)); cat *work", true),
            ("cat <<EOF; cat *work", true),
        ] {
            let (denied, _) = judged(&space, &code, command, &deny, &paths);
            assert_eq!(denied, expected, "{command}");
        }
        // Many marks cost no more than their number.
        let started = Instant::now();
        heredocs(&"cout << a << b\nb\n".repeat(100_000));
        heredocs(&"cout << a << b ".repeat(100_000));
        heredocs(&format!("{}\nb\nb\n", "x <<b ".repeat(100_000)));
        heredocs(&format!(
            "{}\n{}",
            "x <<b ".repeat(50_000),
            "b\n".repeat(50_000)
        ));
        shell_words(&"@'\n".repeat(70_000), false, |_, _| {});
        assert!(started.elapsed().as_secs() < 5, "{:?}", started.elapsed());
    }

    #[test]
    fn a_folder_is_refused_through_comments_glued_flags_and_urls() {
        let (base, code, _, mut paths) = fenced_code("fence-bypass");
        let space = base.join("space");
        std::fs::create_dir_all(code.join("acme work")).unwrap();
        paths.push(code.join("acme work").to_string_lossy().into_owned());
        let full = code.join("acmework").to_string_lossy().replace('\\', "/");
        let root = full.trim_start_matches('/');
        let mine = code.join("mine");
        let denied = |cwd: &Path, command: &str| judged(&space, cwd, command, &[], &paths).0;
        for command in [
            "# don't stop\ncd 'acme work' && make".to_string(),
            "make # it's fine\ncd \"acme work\" && make".to_string(),
            format!("make -C{full}"),
            format!("gcc -I{full}/include x.c"),
            format!("cc -isystem{full}/include x.c"),
            "make -Cacmework".to_string(),
            format!("git clone file:///{root} x"),
            format!("git clone file://localhost/{root} x"),
            format!("curl FILE:///{root}/a"),
            "grep -rn TODO acmew*".to_string(),
            "cat *work".to_string(),
            "Set-Location -Path:acmework".to_string(),
            "cd -LiteralPath:'acme work'".to_string(),
            "cd..\\code\\acmework".to_string(),
            "cat > n.md <<'EOF'\nit's done\nEOF\ncat 'acme work/a.md'".to_string(),
            "sh -c x; cat > n.md <<'EOF'\nit's done\nEOF\ncat 'acme work/a.md'".to_string(),
            "cat > n.md <<A\nit's done\nA\nbash <<B\ncat 'acme work/a.md'\nB".to_string(),
            "git commit -m 'Don'\\''t flush' && cat 'acme work/a.md'".to_string(),
            "echo don\\'t && cat 'acme work/a.md'".to_string(),
            "sed 's/\\\"//g' b && cat \"acme work/a.md\"".to_string(),
            "bash -c \"cat \\\"acme work/a.md\\\"\"".to_string(),
            "bash -c \"cat acme\\\\ work/a.md\"".to_string(),
            "# don't stop\nmake; sed 's/\\\"//g' b; cat \"acme work/a.md\"".to_string(),
            "bash -c 'sed -i \"s/\\\"//g\" \"acme work/a.md\"'".to_string(),
            "bash <<'EOF'\n# it's\ncat 'acme work/a.md'\nEOF".to_string(),
            "cat > n.md <<'EOF'\nit's done\nEOF\ntr '\\\\' '/' < a && cat 'acme work/a.md'"
                .to_string(),
            "git commit -m @'\nit's done\n'@; cat 'acme work/a.md'".to_string(),
            "pwsh -Command `\n  \"cat acmew*\"".to_string(),
            "git commit -m @\"\na 5\" disk\n\"@\n$x = \"a`\"b\"\ncd \"acme work\"".to_string(),
        ] {
            assert!(denied(&code, &command), "{command}");
        }
        assert!(denied(&mine, "cd..\\acmework"));
        assert!(denied(&mine, "CD..; cd acmework"));
        for command in [
            "# don't stop\ncd mine && make",
            "find mine -name '*.rs' | grep -v \"a*b\"",
            "git log --format=%s -- 'mine/*'",
            "curl https://example.com/acmework",
            "echo 'int *p = a[0] * b;' > mine/a.c",
            "make -Cmine -j8",
        ] {
            assert!(!denied(&code, command), "{command}");
        }
    }

    /// A prompt that was kept is not kept again by a second look at another
    /// of its turn's model calls.
    #[test]
    fn a_second_look_does_not_double_a_prompt_of_antigravity() {
        let space = crate::newfile::scratch("antigravity-recheck");
        std::fs::create_dir_all(space.join(space::SPOOL_DIR)).unwrap();
        std::fs::write(space.join(space::CONFIG_FILE), "").unwrap();
        let call = json::parse(
            r#"{"conversationId":"c1","cwd":"/Users/me/acme","hookEventName":"PreInvocation",
                "lastUserInput":"fix the parser","invocationNum":1}"#,
        )
        .unwrap();
        let shared = json::to_string(&crate::antigravity::envelope(&call).unwrap());
        let now = crate::time::now_secs();
        for _ in 0..2 {
            let limits = &Limits::HOOK;
            recheck("antigravity", &space, "-", now, shared.as_bytes(), limits);
        }
        let kept = std::fs::read_dir(space.join(space::SPOOL_DIR)).unwrap();
        assert_eq!(kept.count(), 1);
    }

    /// The owner's bot is told of a closing, but not of a session that was
    /// started in a refused folder (DESIGN.md §10.5).
    #[test]
    fn a_closing_is_left_for_the_bot_unless_the_session_began_there() {
        let (base, code, deny, paths) = fenced_code("fence-tell");
        let space = base.join("space");
        std::fs::create_dir_all(space.join(space::SPOOL_DIR)).unwrap();
        let config = format!("deny_paths = {}\ndeny_remotes = {}\n", paths[0], deny[0]);
        std::fs::write(space.join(space::CONFIG_FILE), config).unwrap();
        let now = crate::time::now_secs();
        let payload = |session: &str, cwd: &Path, command: &str| {
            let str = |s: &str| json::Value::Str(s.into());
            let input = json::Value::Obj(vec![("command".into(), str(command))]);
            let payload = json::Value::Obj(vec![
                ("session_id".into(), str(session)),
                ("cwd".into(), str(&cwd.to_string_lossy())),
                ("hook_event_name".into(), str("PostToolUse")),
                ("tool_name".into(), str("Bash")),
                ("tool_input".into(), input),
            ]);
            json::to_string(&payload).into_bytes()
        };
        let judge = |session: &str, cwd: &Path, command: &str| {
            let payload = payload(session, cwd, command);
            recheck("claude", &space, "-", now, &payload, &Limits::HOOK)
        };
        let waiting = || {
            let dir = space.join("state/telegram/queue");
            let mut all: Vec<String> = std::fs::read_dir(dir)
                .into_iter()
                .flatten()
                .flatten()
                .map(|entry| std::fs::read_to_string(entry.path()).unwrap())
                .map(|text| {
                    let entry = json::parse(&text).unwrap();
                    let field = |name| entry.str_at(name).unwrap().to_string();
                    format!("{} {}", field("session"), field("reason"))
                })
                .collect();
            all.sort();
            all
        };

        // With no bot, nothing is written for one.
        judge("alone", &code, "cat acmework/x");
        assert!(!space.join("state/telegram").exists());

        crate::telegram::tests::connect_owner(&space, "en");
        judge("folder", &code, "cat acmework/x");
        judge("repository", &code, "cat acme-api/src/a.rs");
        // Started inside: that was on purpose.
        judge("inside", &code.join("acmework"), "ls");
        judge("in-repository", &code.join("acme-api/src"), "ls");
        // Closed already: told once.
        judge("folder", &code, "cat acmework/y");
        judge("", &code, "cat acmework/x");
        assert_eq!(waiting(), ["folder folder", "repository repository"]);

        // A call left to a process of its own, before it is judged.
        let unfinished = |session: &str, cwd: &Path| {
            let mark = leave_unchecked(&space, session, now);
            let payload = payload(session, cwd, "ls");
            tell_unfinished("claude", &space, &mark, now, &payload)
        };
        assert!(unfinished("slow", &code));
        assert!(!unfinished("slow-inside", &code.join("acmework")));
        let payload = payload("held", &code, "ls");
        assert!(!tell_unfinished("claude", &space, "-", now, &payload));
        assert_eq!(
            waiting(),
            ["folder folder", "repository repository", "slow unfinished"]
        );
        // The same closing has the same mark, the next one another.
        let first = marks(&space, "folder");
        assert_eq!((first.len(), first == marks(&space, "folder")), (1, true));
        reopen(&space, "folder").unwrap();
        assert!(marks(&space, "folder").is_empty());
        refuse(&space, "folder", "deny_paths = x");
        assert_ne!(first, marks(&space, "folder"));
    }

    #[test]
    fn a_slow_check_closes_a_session_only_until_it_is_done() {
        let (base, code, _, paths) = fenced_code("fence-slow");
        let space = base.join("space");
        std::fs::create_dir_all(space.join(space::SPOOL_DIR)).unwrap();
        let config = format!("deny_paths = {}\n", paths[0]);
        std::fs::write(space.join(space::CONFIG_FILE), config).unwrap();
        let config = space::read_config(&space).unwrap();
        let state = |session: &str| session_state(&space, session, &config);
        let spooled = || spool::list(&space.join(space::SPOOL_DIR)).unwrap().len();
        // A disk so slow that the time is over before the first answer.
        let slow = Limits {
            time: Duration::ZERO,
            ..Limits::HOOK
        };
        let payload = |session: &str, command: &str| {
            let str = |s: &str| json::Value::Str(s.into());
            let input = json::Value::Obj(vec![("command".into(), str(command))]);
            let payload = json::Value::Obj(vec![
                ("session_id".into(), str(session)),
                ("cwd".into(), str(&code.to_string_lossy())),
                ("hook_event_name".into(), str("PostToolUse")),
                ("tool_name".into(), str("Bash")),
                ("tool_input".into(), input),
            ]);
            json::to_string(&payload).into_bytes()
        };
        let now = crate::time::now_secs();
        let again = |session: &str, mark: &str, command: &str, limits: &Limits| {
            let payload = payload(session, command);
            recheck("claude", &space, mark, now, &payload, limits)
        };

        // Nothing is recorded or opened while the check gives no answer.
        let mark = leave_unchecked(&space, "slow", now);
        assert_eq!(state("slow"), State::Unchecked { at: now });
        assert_eq!(state("slow-2"), State::Open);
        assert_eq!(again("slow", &mark, "cd mine && make", &slow), None);
        assert_eq!(state("slow"), State::Unchecked { at: now });
        assert_eq!(spooled(), 0);
        assert_eq!(closed(&space)[0].why, Why::Checking);

        // Once it does, the event is recorded late and the session is open.
        assert_eq!(
            again("slow", &mark, "cd mine && make", &Limits::HOOK),
            Some(false)
        );
        assert_eq!((state("slow"), spooled()), (State::Open, 1));
        assert!(closed(&space).is_empty());

        // Found refused by the later check, it is closed for good, with why.
        let mark = leave_unchecked(&space, "work", now);
        assert_eq!(
            again("work", &mark, "cd acmework && make", &Limits::HOOK),
            None
        );
        assert_eq!((state("work"), spooled()), (State::Refused, 1));
        let rule = format!("deny_paths = {}", paths[0]);
        let list = closed(&space);
        assert_eq!((list.len(), &list[0].why), (1, &Why::Refused(rule)));
        assert!(list[0].at >= now && list[0].at < now + 60);

        // One event's answer does not open a session another one closes: the
        // clean one is held, and dropped when that one is refused.
        let first = leave_unchecked(&space, "two", now);
        let second = leave_unchecked(&space, "two", now);
        std::thread::scope(|threads| {
            let held = threads.spawn(|| again("two", &first, "cd mine && make", &Limits::HOOK));
            std::thread::sleep(Duration::from_millis(300));
            assert_ne!(state("two"), State::Open);
            assert_eq!(again("two", &second, "cat acmework/x", &Limits::HOOK), None);
            assert_eq!(held.join().unwrap(), None);
        });
        assert_eq!((state("two"), spooled()), (State::Refused, 1));

        // A check that was ended leaves the session closed, and says so.
        leave_unchecked(&space, "lost", now - 10_000);
        assert_ne!(state("lost"), State::Open);
        let why = |session: &str| {
            let mut all = closed(&space).into_iter();
            all.find(|c| c.session == session).map(|c| c.why)
        };
        assert_eq!(why("lost"), Some(Why::Unfinished));
        // A mark of an earlier version is kept, and nothing is made up.
        std::fs::write(marker(&space, "old"), "").unwrap();
        assert_eq!(state("old"), State::Refused);
        assert_eq!(why("old"), Some(Why::Unknown));
        // Only the session named is opened.
        reopen(&space, "lost").unwrap();
        reopen(&space, "work").unwrap();
        assert_eq!((state("lost"), state("work")), (State::Open, State::Open));
        assert_eq!(
            (state("two"), state("old")),
            (State::Refused, State::Refused)
        );
        // A mark's name leads nowhere else.
        assert!(is_mark(&second) && !is_mark("-") && !is_mark("../denied/two.x"));
    }

    /// The brackets of a regular expression are not a shell's: on Windows
    /// `\\[1` read as "any folder of the disk's root".
    #[test]
    fn names_in_a_parent_folder_and_escaped_marks_do_not_close_a_session() {
        let base = crate::newfile::scratch("fence-names");
        let code = base.join("code");
        for dir in ["acmework/src", "mine/src"] {
            std::fs::create_dir_all(code.join(dir)).unwrap();
        }
        std::fs::write(code.join("acmework/README.md"), "").unwrap();
        let space = base.join("space");
        let paths = vec![code.join("acmework").to_string_lossy().into_owned()];
        let at = code.to_string_lossy().replace('\\', "/");
        let denied = |cwd: &Path, command: &str| {
            let command = command.replace("CODE", &at);
            let input = vec![("command", json::Value::Str(command))];
            denied_call(&space, cwd, "Bash", input, &[], &paths)
        };
        let mine = code.join("mine");
        for command in [
            "ls -d CODE/*",
            "ls -d CODE/*/ 2>/dev/null",
            "ls -1d CODE/* /none/*/ | grep -iE 'mine|yours' | head; cd src; cat a | head -9",
            "cd CODE/mine && ls -d ../*; git log | head -3",
            "echo \"$(date)\"; ls -d CODE/*/ | sort",
            "ls -d CODE/* | grep --color=never -v x | sort -r | head -n 3; grep -rn x src",
        ] {
            assert!(!denied(&mine, command), "{command}");
        }
        for command in [
            // Goes in, or names the folder itself.
            "ls CODE/*",
            "ls -dR CODE/*",
            "ls -d CODE/*/*",
            "ls -d CODE/*/src",
            "ls -d CODE/acme*",
            "ls -d CODE/acmework",
            "ls -d CODE/acmework/*",
            "cat CODE/*/README.md",
            "for d in CODE/*/; do git -C \"$d\" log; done",
            // The names become arguments.
            "ls -d CODE/* | xargs cat",
            "ls -d CODE/* | sort | while read d; do cat $d/a; done",
            "for i in 1; do\nls -d CODE/*\ndone | xargs ls",
            "cat $(ls -d CODE/*)",
            "cat $(true\nls -d CODE/*\n)",
            "cat \"$(true;ls -d CODE/*;)\"",
            "cat `true;ls -d CODE/*;`",
            "ls -d CODE/* > list; xargs cat < list",
            "ls -d CODE/*; cd \"$_\"",
            "ls -d CODE/*; cat ${_}/README.md",
            "x=_; ls -d CODE/*; cd \"${!x}\"",
            "ls -d CODE/*\ncat !$/README.md",
            // The filter reads more than it is given.
            "cd CODE; ls -d CODE/* | grep -r x",
            "cd CODE; ls -d CODE/* | grep -in \"-r\" x",
            "cd CODE; ls -d CODE/* | grep --recursive x",
            "ls -d CODE/* | tr '\\n' '\\0' | sort --files0-from=-",
            // Used once more.
            "ls -d CODE/*; grep -r x CODE/*",
            "ls -d CODE/*; grep -r x CODE/*/",
        ] {
            assert!(denied(&mine, command), "{command}");
        }
        // The same marks from the root of a disk, where every folder is one
        // step nearer: the pattern as such, not what is on this disk.
        for (word, quoted, glob) in [
            (r"\?\?\?|key", true, false),
            (r"\*\*[a-z_]*", true, false),
            (r"\[a-z]*", true, false),
            (r"\*\*[a-z_]*", false, true),
            (r"..\*\acme*", true, true),
            (r"\*\acme\*", true, true),
            (r"\*\*\ac*", true, true),
            (r"C:\code\*", true, true),
        ] {
            let mut named = Named::default();
            Walk::new(&mine, true).look(word, quoted, false, &mut named);
            if cfg!(windows) {
                assert!(named.paths.iter().all(|(_, g)| *g == glob), "{word}");
            }
        }
    }

    #[test]
    fn a_bracket_nothing_closes_is_no_pattern() {
        for (pattern, name, matches) in [
            ("acme[a-z]ork", "acmework", true),
            ("[a]cme*", "acmework", true),
            ("[]a]cme", "acme", true),
            ("[!]b]cme", "acme", true),
            ("[a]cm[e]", "acme", true),
            ("[é]cme", "écme", true),
            ("[11,", "acmework", false),
            ("[", "acmework", false),
            ("[]", "acmework", false),
            ("[ab*", "acmework", false),
            ("[ab*", "[abc", true),
        ] {
            assert_eq!(glob_matches(pattern, name), matches, "{pattern} {name}");
        }
        let (base, code, _, paths) = fenced_code("fence-bracket");
        let space = base.join("space");
        let judged = |command: &str| judged(&space, &code, command, &[], &paths).0;
        // From the folder that holds the refused one.
        assert!(!judged(r#"grep -n "./[11, 37" mine"#));
        assert!(!judged(r#"grep -n "const K = \[\[11, 37\]" mine/a.js"#));
        assert!(judged("ls ./[a]cmework"));
    }

    /// Windows looks for a machine that is not there for seconds; a random
    /// name is not in its cache.
    #[test]
    #[cfg(windows)]
    fn two_slashes_in_a_command_are_not_looked_for_on_the_network() {
        let (base, code, _, paths) = fenced_code("fence-network");
        let space = base.join("space");
        let host = format!("q{:x}", crate::time::random_u64() >> 24);
        for command in [
            format!("ls //{host}/share"),
            format!("sed 's/<x>.*<\\/{host}>//g; s/a/b/'"),
            format!("cat //{host}/share/*.txt"),
        ] {
            let (denied, took) = judged(&space, &code, &command, &[], &paths);
            assert!(!denied, "{command}");
            assert!(took < Duration::from_millis(1000), "{command}: {took:?}");
        }
        // A refused folder of another machine is still refused.
        let network = [format!("//{host}/share/acme")];
        let work = format!("cat //{host}/share/acme/a.txt");
        assert!(judged(&space, &code, &work, &[], &network).0);
    }

    /// Random text of the marks a command is made of, then a `cd` into a
    /// folder by name: the name is found, and nothing panics. Deterministic.
    #[test]
    fn a_folder_entered_after_any_text_is_named() {
        const PIECES: &[&str] = &[
            "a", " ", "\n", "/", "\\", ".", "..", "-", "-C", "-I", ":", "=", ";", "&", "|", "(",
            ")", "*", "?", "[", "]", "$", "%", "~", "cd", "cd..", "file://", "://", "%2", "中",
            "é", "😀", "\u{a0}", "#", "<", ">", "{", "}", ",",
        ];
        const PAIRED: &[&str] = &["'a b'", "\"c;d\"", "\n# don't\n", "\n# \"\n", "`e`", "\\ "];
        let mut state = 0x9e37_79b9_7f4a_7c15u64;
        let mut below = |n: usize| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state % n as u64) as usize
        };
        let cwd = std::env::temp_dir().join("acme-code");
        let enter = [
            "cd 'acme work'",
            "cd \"acme work\"",
            "cd acme\\ work",
            "Set-Location -Path:'acme work'",
            "make -C 'acme work'",
        ];
        for round in 0..4_000 {
            let mut command = String::new();
            for _ in 0..below(30) {
                command.push_str(match below(5) {
                    0 => PAIRED[below(PAIRED.len())],
                    _ => PIECES[below(PIECES.len())],
                });
            }
            let _ = crate::trust::fetches(&command);
            let mut named = Named::default();
            named.text(&cwd, &command, true);
            named.text(&cwd, &command, false);
            command.push('\n');
            command.push_str(enter[round % enter.len()]);
            let mut named = Named::default();
            named.text(&cwd, &command, true);
            assert!(
                named.overflow || named.paths.iter().any(|(p, _)| p.ends_with("acme work")),
                "{round} {command:?}"
            );
        }
    }

    #[test]
    fn events_in_a_denied_folder_are_dropped() {
        let base = std::env::temp_dir().join(format!(
            "quipu-deny-path-{}-{:x}",
            std::process::id(),
            crate::time::random_u64()
        ));
        let work = base.join("Work").join("acme-tests");
        std::fs::create_dir_all(work.join("src")).unwrap();
        std::fs::create_dir_all(base.join("mine")).unwrap();
        let space = base.join("space");
        let event = |session: &str, cwd: &Path, target: &str, input: &str| capture::Event {
            session: session.into(),
            cwd: cwd.to_string_lossy().into_owned(),
            target: target.into(),
            input: input.into(),
            ..capture::Event::default()
        };
        let work_text = work.to_string_lossy().into_owned();
        let glob = format!("{}*", base.join("work").join("acme").display());
        for paths in [vec![work_text.clone()], vec![glob]] {
            let denied =
                |e: &capture::Event| is_denied(e, &capture::Raw::default(), &[], &paths, &space);
            let id = |n: &str| format!("{n}-{}", paths[0].len());
            // Started inside, deeper inside, a file not made yet, a path in a
            // command, and in another letter case.
            assert!(denied(&event(&id("a"), &work, "", "")));
            assert!(denied(&event(&id("b"), &work.join("src"), "", "")));
            assert!(denied(&event(
                &id("c"),
                &base,
                &format!("{work_text}/src/new/x.rs"),
                ""
            )));
            assert!(denied(&event(
                &id("d"),
                &base,
                "",
                &format!("cat {work_text}/a.txt")
            )));
            assert!(denied(&event(
                &id("e"),
                &base,
                "",
                &format!("ls {}", work_text.to_uppercase())
            )));
            // A sibling with a name that only starts the same, and elsewhere.
            assert!(!denied(&event(&id("f"), &base.join("mine"), "", "ls")));
        }
        // A folder that is only a prefix of the name is not that folder.
        let exact = [work_text.clone()];
        std::fs::create_dir_all(base.join("Work").join("acme-tests-2")).unwrap();
        assert!(!is_denied(
            &event("g", &base.join("Work").join("acme-tests-2"), "", ""),
            &capture::Raw::default(),
            &[],
            &exact,
            &space
        ));
        // A relative pattern means nothing and refuses nothing.
        assert!(!is_denied(
            &event("h", &work, "", ""),
            &capture::Raw::default(),
            &[],
            &["acme-tests".into()],
            &space
        ));
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&work, base.join("link")).unwrap();
            assert!(is_denied(
                &event("i", &base.join("link"), "", ""),
                &capture::Raw::default(),
                &[],
                &exact,
                &space
            ));
        }
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn events_from_a_denied_repository_are_dropped() {
        let base = std::env::temp_dir().join(format!(
            "quipu-deny-test-{}-{:x}",
            std::process::id(),
            crate::time::random_u64()
        ));
        let repo = base.join("api");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::create_dir_all(repo.join("src")).unwrap();
        std::fs::write(
            repo.join(".git/config"),
            "[remote \"origin\"]\n\turl = git@github.com:acme/api.git\n",
        )
        .unwrap();
        let deny = ["github.com/acme/*".to_string()];

        let space = base.join("space");
        let event = |session: &str, cwd: &Path, target: &str, input: &str| capture::Event {
            session: session.into(),
            cwd: cwd.to_string_lossy().into_owned(),
            target: target.into(),
            input: input.into(),
            ..capture::Event::default()
        };
        let repo_text = repo.to_string_lossy().into_owned();
        let denied =
            |e: &capture::Event| is_denied(e, &capture::Raw::default(), &deny, &[], &space);

        // By the file touched, by where the session is, by a path in the
        // command, by a relative `cd`, and through a symlink.
        assert!(denied(&event(
            "a",
            &base,
            &format!("{repo_text}/src/a.rs"),
            ""
        )));
        assert!(denied(&event("b", &repo.join("src"), "", "")));
        assert!(denied(&event(
            "c",
            &base,
            "",
            &format!("make -C {repo_text} deploy")
        )));
        assert!(denied(&event("d", &base, "", "cd api && make deploy")));
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(repo.join("src"), base.join("link")).unwrap();
            assert!(denied(&event("e", &base.join("link"), "", "")));
        }
        // Nowhere is refused too, when the space refuses anything.
        assert!(denied(&event("f", Path::new(""), "", "")));

        // Work elsewhere is recorded, until the session touches the
        // repository; from then on all of it is refused.
        let elsewhere = event("g", &base, "", "ls");
        assert!(!denied(&elsewhere));
        assert!(denied(&event(
            "g",
            &base,
            "",
            &format!("cat {repo_text}/README.md")
        )));
        assert!(denied(&elsewhere));

        // A read-only command or a search keeps its words in the target.
        assert!(denied(&event(
            "i",
            &base,
            &format!("cat {repo_text}/src/a.rs"),
            ""
        )));
        assert!(denied(&event(
            "j",
            &base,
            &format!("TODO in {repo_text}/src"),
            ""
        )));
        // A remote not called `origin` is still the work repository's.
        let second = base.join("tool");
        std::fs::create_dir_all(second.join(".git")).unwrap();
        std::fs::write(
            second.join(".git/config"),
            "[remote \"upstream\"]\n\turl = https://github.com/acme/tool\n",
        )
        .unwrap();
        assert!(denied(&event("k", &second, "", "")));
        // An id with no usable character never refuses the next session.
        assert!(denied(&event("%%", &repo, "", "")));
        assert!(!denied(&event("l", &base, "", "ls")));

        let other = ["github.com/other/*".to_string()];
        let none = capture::Raw::default();
        assert!(!is_denied(
            &event("h", &repo, "", ""),
            &none,
            &[],
            &[],
            &space
        ));
        assert!(!is_denied(
            &event("h", &repo, "", ""),
            &none,
            &other,
            &[],
            &space
        ));
        std::fs::remove_dir_all(&base).unwrap();
    }
}
