//! The listener: `quipu telegram --space <name>`, one per space
//! (docs/DESIGN.md §10.5). It holds a request open at Telegram and, while it
//! does, sends what the hooks leave in the queue. Nothing listens here and no
//! port is opened. It ends when no bot is connected, or when its program file
//! has been replaced.

use std::path::Path;
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime};

use super::{
    Api, OFFSET_SECS, State, Trouble, curl, folder, handle_update, integer, key, load,
    machine_name, number, object, queue, seen_ok, seen_trouble, string,
};
use crate::json::Value;
use crate::{cli, drain, space, time};

/// How often the queue and the settings are looked at.
const TICK: Duration = Duration::from_secs(1);
const POLL_SECS: u64 = 50;
const PAIRING_POLL_SECS: u64 = 10;
const FIRST_WAIT_SECS: u64 = 5;
const MOST_WAIT_SECS: u64 = 300;
/// How long one that is ending is waited for before another is given up.
const LOCK_WAIT: Duration = Duration::from_secs(3);

pub(super) type Make<'a> = &'a dyn Fn(String) -> Box<dyn Api + Send>;

/// When to try again after trouble: 5 s, doubling up to 5 minutes, and no
/// sooner than Telegram asks.
#[derive(Default)]
pub(super) struct Backoff {
    delay: u64,
    until: Option<Instant>,
}

impl Backoff {
    fn ready(&self) -> bool {
        self.until.is_none_or(|until| Instant::now() >= until)
    }

    /// Returns the seconds to wait.
    pub(super) fn fail(&mut self, trouble: Trouble) -> u64 {
        self.delay = match self.delay {
            0 => FIRST_WAIT_SECS,
            delay => (delay * 2).min(MOST_WAIT_SECS),
        };
        let wait = match trouble {
            Trouble::RateLimit(asked) => asked.clamp(self.delay, 86_400),
            _ => self.delay,
        };
        self.until = Some(Instant::now() + Duration::from_secs(wait));
        wait
    }

    pub(super) fn clear(&mut self) {
        *self = Backoff::default();
    }
}

fn poll_body(state: &State, now: u64) -> (Value, u64) {
    let timeout = if state.owner.is_some() {
        POLL_SECS
    } else {
        PAIRING_POLL_SECS
    };
    let offset = if now.saturating_sub(state.offset_at) < OFFSET_SECS {
        state.offset
    } else {
        0
    };
    let body = object(vec![
        ("offset", integer(offset)),
        ("timeout", number(timeout)),
        (
            "allowed_updates",
            Value::Arr(vec![string("message"), string("callback_query")]),
        ),
    ]);
    (body, timeout)
}

/// Runs until there is nothing to listen for or `replaced` says so. The long
/// request runs on a thread of its own, so that what the hooks and the page
/// change is seen within a tick.
pub(super) fn listen(
    dir: &Path,
    machine: &str,
    make: Make<'_>,
    replaced: &dyn Fn() -> bool,
    tick: Duration,
) {
    let (send, receive) = mpsc::channel();
    let mut polling = false;
    let (mut poll, mut tell) = (Backoff::default(), Backoff::default());
    while !replaced() {
        let now = time::now_secs();
        // A read that failed once, the file being replaced, is no disconnect.
        let state = load(dir).or_else(|| {
            std::thread::sleep(Duration::from_millis(200));
            load(dir)
        });
        let Some(state) = state.filter(|s| s.live(now)) else {
            break;
        };
        if state.owner.is_some() && tell.ready() {
            let mut api = make(state.key.clone());
            match queue::send_due(dir, now, machine, api.as_mut()) {
                Ok(_) => tell.clear(),
                Err(trouble) => {
                    tell.fail(trouble);
                    seen_trouble(dir, trouble);
                }
            }
        }
        if !polling && poll.ready() {
            polling = true;
            let (body, timeout) = poll_body(&state, now);
            let mut api = make(state.key.clone());
            let (send, asked) = (send.clone(), state.key);
            std::thread::spawn(move || {
                let wait = Duration::from_secs(timeout + 10);
                let _ = send.send((asked, api.call("getUpdates", &body, wait)));
            });
        }
        let Ok((asked, result)) = receive.recv_timeout(tick) else {
            continue;
        };
        polling = false;
        // Of a bot that has been replaced meanwhile: its numbers mean nothing
        // to this one.
        if key(dir).as_ref() != Some(&asked) {
            continue;
        }
        let now = time::now_secs();
        match result {
            Ok(updates) => {
                poll.clear();
                seen_ok(dir, now);
                for update in updates.as_array().unwrap_or_default() {
                    let mut api = make(asked.clone());
                    // Its number not saved, it is not done: asked for again.
                    if handle_update(dir, now, machine, update, api.as_mut()).is_err() {
                        poll.fail(Trouble::Other);
                        break;
                    }
                }
            }
            Err(trouble) => {
                poll.fail(trouble);
                seen_trouble(dir, trouble);
            }
        }
    }
}

/// What tells one program file from the one that took its place.
fn stamp(path: &Path) -> Option<(u64, SystemTime)> {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.len(), meta.modified().ok()?))
}

/// `quipu telegram --space <name> [--quiet]`, started by the program itself.
pub(crate) fn run(args: &[String]) -> i32 {
    let Some(args) = cli::parse(args) else {
        return 2;
    };
    let dir = match cli::open_space(&args) {
        Ok(dir) => dir,
        Err(code) => return code,
    };
    let exe = crate::drain::own_program().unwrap_or_default();
    let started = stamp(&exe);
    if std::fs::create_dir_all(folder(&dir)).is_err() {
        return 1;
    }
    let lock = folder(&dir).join("lock");
    let waited = Instant::now();
    let _one = loop {
        match drain::Lock::take(&lock) {
            Ok(Some(lock)) => break lock,
            Ok(None) if waited.elapsed() < LOCK_WAIT => {
                std::thread::sleep(Duration::from_millis(100))
            }
            Ok(None) => return 0,
            Err(_) => return 1,
        }
    };
    listen(
        &dir,
        &machine_name(),
        &curl,
        &|| stamp(&exe) != started,
        TICK,
    );
    0
}

/// Starts the listener of a space if a bot is connected; a second one ends by
/// itself. Nothing waits for it, and nothing fails for want of it.
pub(crate) fn start_if_connected(dir: &Path, name: &str) {
    if !load(dir).is_some_and(|s| s.live(time::now_secs()))
        || std::env::var_os(space::NO_AUTODRAIN_ENV).is_some()
    {
        return;
    }
    let args = ["telegram", "--space", name, "--quiet"];
    let Some(mut command) = drain::process::own_command(&args) else {
        return;
    };
    // It would hold the folder of a project it was started from.
    command.current_dir(dir);
    if let Ok(mut child) = command.spawn() {
        let _ = std::thread::Builder::new()
            .name("reap".into())
            .spawn(move || child.wait());
    }
}
