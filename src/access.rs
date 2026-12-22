//! Whether a model can be reached at all: its command-line agent signed in,
//! its key accepted (docs/DESIGN.md §9.4).
//!
//! A backup is called only when the models above it fail, so a backup that
//! lost its sign-in can look ready for weeks. What the chain, a probe and
//! the second opinion learned about access is kept here, with when it was
//! seen, until a call or a probe of that model succeeds. A command-line
//! agent is also asked directly whether it is signed in, which costs no
//! request to a model; its answer is kept for a minute. That answer cannot
//! tell a revoked token from a good one, so a model that has not answered
//! for a day is sent one small request by the drain ([`due`]).

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::json::{self, Value};

const FILE: &str = "state/access.json";
/// How long an agent's own answer about its sign-in is kept.
const CHECK_SECS: u64 = 60;
/// How long a model may go without a call or a probe before the drain sends
/// it one small request.
pub const IDLE_SECS: u64 = 86_400;

/// Why a model cannot answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lock {
    /// Its command-line agent is not signed in on this computer.
    SignIn,
    /// Its provider rejected the key.
    Key,
}

impl Lock {
    pub fn word(self) -> &'static str {
        match self {
            Lock::SignIn => "signin",
            Lock::Key => "key",
        }
    }

    /// The kind of lock a provider has: an agent signs in, a service takes a key.
    pub fn of_provider(provider: &str) -> Lock {
        match provider {
            "claude" | "codex" => Lock::SignIn,
            _ => Lock::Key,
        }
    }
}

/// Where a lock was learned. One learned from the agent's own answer is
/// lifted by that answer too; one from a failed call only by a success.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Call,
    Check,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Locked {
    pub lock: Lock,
    /// Unix seconds of the last time it was seen.
    pub at: u64,
    /// What the provider or the agent said, cut short.
    pub said: String,
    pub source: Source,
}

/// An agent's own answer about its sign-in, as kept for [`CHECK_SECS`].
#[derive(Debug, Clone, Copy, PartialEq)]
struct Checked {
    at: u64,
    signed_in: Option<bool>,
}

#[derive(Default)]
struct State {
    locked: HashMap<String, Locked>,
    checked: HashMap<String, Checked>,
    /// When each model last answered or was last tried by a probe.
    touched: HashMap<String, u64>,
}

fn path(space_dir: &Path) -> PathBuf {
    space_dir.join(FILE)
}

fn load(space_dir: &Path) -> State {
    let mut state = State::default();
    let Some(Value::Obj(root)) = fs::read_to_string(path(space_dir))
        .ok()
        .and_then(|t| json::parse(&t).ok())
    else {
        return state;
    };
    for (section, members) in root {
        let Value::Obj(members) = members else {
            continue;
        };
        for (name, v) in members {
            let at = v.num_at("at").unwrap_or(0);
            match section.as_str() {
                "locked" => {
                    let lock = match v.str_at("kind") {
                        Some("signin") => Lock::SignIn,
                        Some("key") => Lock::Key,
                        _ => continue,
                    };
                    let source = if v.str_at("source") == Some("check") {
                        Source::Check
                    } else {
                        Source::Call
                    };
                    let said = v.str_at("said").unwrap_or("").to_string();
                    state.locked.insert(
                        name,
                        Locked {
                            lock,
                            at,
                            said,
                            source,
                        },
                    );
                }
                "touched" => {
                    state.touched.insert(name, at);
                }
                "checked" => {
                    let signed_in = match v.get("signed_in") {
                        Some(Value::Bool(b)) => Some(*b),
                        _ => None,
                    };
                    state.checked.insert(name, Checked { at, signed_in });
                }
                _ => {}
            }
        }
    }
    state
}

/// Written whole and renamed; two writers at once lose at most one note,
/// which the next call or check puts back.
fn save(space_dir: &Path, state: &State) {
    let mut locked: Vec<(String, Value)> = state
        .locked
        .iter()
        .map(|(name, l)| {
            (
                name.clone(),
                Value::Obj(vec![
                    ("kind".into(), Value::Str(l.lock.word().into())),
                    ("at".into(), Value::Num(l.at as f64)),
                    ("said".into(), Value::Str(l.said.clone())),
                    (
                        "source".into(),
                        Value::Str(
                            match l.source {
                                Source::Call => "call",
                                Source::Check => "check",
                            }
                            .into(),
                        ),
                    ),
                ]),
            )
        })
        .collect();
    locked.sort_by(|a, b| a.0.cmp(&b.0));
    let mut checked: Vec<(String, Value)> = state
        .checked
        .iter()
        .map(|(name, c)| {
            (
                name.clone(),
                Value::Obj(vec![
                    ("at".into(), Value::Num(c.at as f64)),
                    (
                        "signed_in".into(),
                        c.signed_in.map_or(Value::Null, Value::Bool),
                    ),
                ]),
            )
        })
        .collect();
    checked.sort_by(|a, b| a.0.cmp(&b.0));
    let mut touched: Vec<(String, Value)> = state
        .touched
        .iter()
        .map(|(name, at)| {
            (
                name.clone(),
                Value::Obj(vec![("at".into(), Value::Num(*at as f64))]),
            )
        })
        .collect();
    touched.sort_by(|a, b| a.0.cmp(&b.0));
    let root = Value::Obj(vec![
        ("locked".into(), Value::Obj(locked)),
        ("checked".into(), Value::Obj(checked)),
        ("touched".into(), Value::Obj(touched)),
    ]);
    let file = path(space_dir);
    let Some(dir) = file.parent() else {
        return;
    };
    let tmp = dir.join(format!(
        ".access-{}-{:x}.tmp",
        std::process::id(),
        crate::time::random_u64()
    ));
    if fs::create_dir_all(dir).is_ok()
        && crate::newfile::write_private(&tmp, &json::to_string(&root)).is_ok()
        && fs::rename(&tmp, &file).is_err()
    {
        let _ = fs::remove_file(&tmp);
    }
}

/// Notes that `name` cannot answer, as of `now`.
pub fn record(space_dir: &Path, name: &str, lock: Lock, said: &str, source: Source, now: u64) {
    let mut state = load(space_dir);
    // Cut before shortening: half a secret would pass the rules.
    let said: String = crate::redact::redact(said.trim())
        .chars()
        .take(200)
        .collect();
    state.locked.insert(
        name.to_string(),
        Locked {
            lock,
            at: now,
            said,
            source,
        },
    );
    save(space_dir, &state);
}

/// `name` answered: whatever kept it out is over.
pub fn clear(space_dir: &Path, name: &str) {
    let mut state = load(space_dir);
    if state.locked.remove(name).is_some() {
        save(space_dir, &state);
    }
}

/// Puts back what was known about `name` before a trial that must leave no
/// trace: a candidate key that was refused says nothing about the saved one.
pub fn restore(space_dir: &Path, name: &str, before: Option<Locked>) {
    match before {
        Some(l) => record(space_dir, name, l.lock, &l.said, l.source, l.at),
        None => clear(space_dir, name),
    }
}

/// `name` answered a call or was tried by a probe at `now`.
pub fn touch(space_dir: &Path, name: &str, now: u64) {
    let mut state = load(space_dir);
    state.touched.insert(name.to_string(), now);
    save(space_dir, &state);
}

/// Whether `name` has gone a day without a call or a probe. A model never
/// seen is due at once, so a chain just set up is checked on its first drain.
pub fn due(space_dir: &Path, name: &str, now: u64) -> bool {
    load(space_dir)
        .touched
        .get(name)
        .is_none_or(|&at| at + IDLE_SECS <= now)
}

/// What is known about `name`, without asking anything.
pub fn known(space_dir: &Path, name: &str) -> Option<Locked> {
    load(space_dir).locked.remove(name)
}

/// What is known about `name`, after asking its agent whether it is signed
/// in when the last answer is older than a minute. `ask` runs the agent's
/// own status command: `Some(true)` signed in, `Some(false)` not, `None`
/// when it could not tell (not installed, timed out, an answer not
/// understood), which changes nothing.
pub fn checked(
    space_dir: &Path,
    name: &str,
    now: u64,
    ask: Option<&dyn Fn() -> Option<bool>>,
) -> Option<Locked> {
    let mut state = load(space_dir);
    if let Some(ask) = ask {
        let fresh = state
            .checked
            .get(name)
            .is_some_and(|c| c.at + CHECK_SECS > now && c.at <= now);
        if !fresh {
            let signed_in = ask();
            state
                .checked
                .insert(name.to_string(), Checked { at: now, signed_in });
            match signed_in {
                Some(false) => {
                    // Kept from the first time it was seen: "seen" says since when.
                    let keep = state
                        .locked
                        .get(name)
                        .is_some_and(|l| l.lock == Lock::SignIn);
                    if !keep {
                        state.locked.insert(
                            name.to_string(),
                            Locked {
                                lock: Lock::SignIn,
                                at: now,
                                said: "the agent says it is not signed in".into(),
                                source: Source::Check,
                            },
                        );
                    }
                }
                Some(true)
                    if state
                        .locked
                        .get(name)
                        .is_some_and(|l| l.source == Source::Check) =>
                {
                    state.locked.remove(name);
                }
                Some(true) => {}
                None => {}
            }
            save(space_dir, &state);
        }
    }
    state.locked.remove(name)
}

/// Whether a failure's words say the provider refused the credentials.
pub fn refused(said: &str) -> bool {
    let t = said.to_lowercase();
    let code = |c: &str| {
        t.ends_with(&format!("({c})")) || t.split(|ch: char| !ch.is_ascii_digit()).any(|n| n == c)
    };
    code("401")
        || code("403")
        || [
            "unauthorized",
            "invalid api key",
            "no auth credentials",
            "user not found",
            "not logged in",
            "authenticat",
        ]
        .iter()
        .any(|w| t.contains(w))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn space() -> PathBuf {
        crate::newfile::scratch("access")
    }

    #[test]
    fn a_lock_is_kept_until_cleared_and_says_when() {
        let s = space();
        assert_eq!(known(&s, "claude:x"), None);
        record(
            &s,
            "claude:x",
            Lock::SignIn,
            "OAuth token revoked",
            Source::Call,
            100,
        );
        let l = known(&s, "claude:x").unwrap();
        assert_eq!((l.lock, l.at, l.source), (Lock::SignIn, 100, Source::Call));
        assert_eq!(l.said, "OAuth token revoked");
        clear(&s, "claude:x");
        assert_eq!(known(&s, "claude:x"), None);
    }

    #[test]
    fn a_secret_a_provider_echoes_is_not_written_down() {
        let s = space();
        // It straddles the 200 characters that are kept.
        let said = format!(
            "(401) {} sk-proj-abcdefghijklmnopqrstuvwxyz012345",
            "x".repeat(170)
        );
        record(&s, "claude:m", Lock::Key, &said, Source::Call, 100);
        let written = fs::read_to_string(path(&s)).unwrap();
        assert!(!written.contains("sk-proj-"), "{written}");
        assert!(written.contains("(401)"), "{written}");
    }

    #[test]
    fn the_agent_is_asked_once_a_minute() {
        let s = space();
        let asked = std::cell::Cell::new(0);
        let no = || {
            asked.set(asked.get() + 1);
            Some(false)
        };
        let l = checked(&s, "codex:m", 1000, Some(&no)).unwrap();
        assert_eq!(
            (l.lock, l.at, l.source),
            (Lock::SignIn, 1000, Source::Check)
        );
        // Within the minute: the kept answer, not a second question.
        assert!(checked(&s, "codex:m", 1030, Some(&no)).is_some());
        assert_eq!(asked.get(), 1);
        // Later, still signed out: seen since the first time.
        assert_eq!(checked(&s, "codex:m", 1100, Some(&no)).unwrap().at, 1000);
        assert_eq!(asked.get(), 2);
        // Signed in again: a lock the agent's answer set is lifted by it.
        let yes = || Some(true);
        assert_eq!(checked(&s, "codex:m", 1200, Some(&yes)), None);
    }

    #[test]
    fn a_failed_call_is_lifted_only_by_a_success_and_not_known_changes_nothing() {
        let s = space();
        record(
            &s,
            "claude:m",
            Lock::SignIn,
            "OAuth token revoked",
            Source::Call,
            50,
        );
        // The agent may call itself signed in with a token the provider revoked.
        let yes = || Some(true);
        assert!(checked(&s, "claude:m", 100, Some(&yes)).is_some());
        let unsure = || None;
        assert!(checked(&s, "claude:m", 200, Some(&unsure)).is_some());
        assert_eq!(checked(&s, "other:m", 200, Some(&unsure)), None);
        // A model with no agent to ask: only what calls taught.
        assert_eq!(checked(&s, "ollama:m", 200, None), None);
    }

    #[test]
    fn a_model_is_due_a_day_after_it_last_answered_or_was_tried() {
        let s = space();
        assert!(due(&s, "claude:m", 10));
        touch(&s, "claude:m", 10);
        assert!(!due(&s, "claude:m", 10 + IDLE_SECS - 1));
        assert!(due(&s, "claude:m", 10 + IDLE_SECS));
        // A lock and the agent's answer are kept beside it.
        record(&s, "claude:m", Lock::Key, "refused", Source::Call, 20);
        assert!(!due(&s, "claude:m", 20));
        assert!(known(&s, "claude:m").is_some());
    }

    #[test]
    fn credentials_refused_are_told_from_other_failures() {
        assert!(refused("User not found. (401)"));
        assert!(refused("HTTP 403 forbidden"));
        assert!(refused("Invalid API key"));
        assert!(!refused("No answer in 30 s (504)"));
        assert!(!refused("rate limited (429)"));
        assert!(!refused("request 14013 failed"));
    }
}
