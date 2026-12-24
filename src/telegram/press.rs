//! What the owner's buttons and commands do (docs/DESIGN.md §10.5). The
//! sender has been checked before anything here is reached.

use std::io;
use std::path::Path;

use super::queue::{DEAD_SECS, Line, Outcome, message, questions, render, save_questions, short};
use super::{
    Api, change, flag, folder, integer, keep, load, lock, num, number, object, read_json, request,
    send_text, signed, string, texts,
};
use crate::hook;
use crate::json::Value;
use crate::time;

const PAUSE_SECS: u64 = 8 * 3600;
/// Other text than a command is answered no oftener than this.
const HELP_SECS: u64 = 60;
const DECISIONS_KEPT: usize = 50;
const DECISIONS_SHOWN: usize = 5;

/// One press of the owner's: found, checked, done, saved, shown, answered.
pub(super) fn press(
    dir: &Path,
    now: u64,
    machine: &str,
    query: &Value,
    api: &mut dyn Api,
) -> io::Result<()> {
    let Some(sent) = query.get("message") else {
        return Ok(());
    };
    let chat = sent.get("chat").and_then(|c| signed(c, "id"));
    let (Some(chat), Some(shown), Some(id)) =
        (chat, signed(sent, "message_id"), query.str_at("id"))
    else {
        return Ok(());
    };
    let (nonce, action) = query
        .str_at("data")
        .and_then(|data| data.split_once(':'))
        .unwrap_or_default();
    if let Some((text, rows)) = act(dir, now, machine, chat, shown, nonce, action)? {
        let mut members = vec![("chat_id", integer(chat)), ("message_id", integer(shown))];
        members.extend(message(&text, rows));
        // The decision stands however the message looks.
        let _ = request(api, "editMessageText", object(members));
    }
    let _ = request(
        api,
        "answerCallbackQuery",
        object(vec![("callback_query_id", string(id))]),
    );
    Ok(())
}

/// Does what the button asks and saves it, under the lock. Returns how the
/// message is to look.
fn act(
    dir: &Path,
    now: u64,
    machine: &str,
    chat: i64,
    shown: i64,
    nonce: &str,
    action: &str,
) -> io::Result<Option<(String, Vec<Value>)>> {
    let _lock = lock(dir)?;
    let Some(owner) = load(dir).and_then(|s| s.owner).filter(|o| o.id == chat) else {
        return Ok(None);
    };
    let words = texts::of(&owner.language);
    let mut asked = questions(dir);
    let found = asked
        .iter_mut()
        .find(|q| q.message == shown && q.lines.iter().any(|l| l.nonce == nonce));
    let Some(question) = found else {
        // Forgotten, or of a connection before this one.
        return Ok(Some((words.stale.to_string(), Vec::new())));
    };
    let mut decided = None;
    if now.saturating_sub(question.made) >= DEAD_SECS {
        for line in question.lines.iter_mut().filter(|l| l.state.waits()) {
            line.state = Outcome::Stale;
        }
    } else {
        // One question at a time is on a message.
        if action == "o" {
            for line in question.lines.iter_mut() {
                if line.state == Outcome::Asked {
                    line.state = Outcome::Open;
                }
            }
        }
        if let Some(line) = question.lines.iter_mut().find(|l| l.nonce == nonce) {
            match (action, line.state) {
                ("o", Outcome::Open) => line.state = Outcome::Asked,
                ("n", Outcome::Asked) => line.state = Outcome::Open,
                ("k", Outcome::Open | Outcome::Asked) => {
                    line.state = Outcome::Kept;
                    line.done = now;
                    decided = Some((short(&line.session), false));
                }
                ("y", Outcome::Asked) => {
                    line.state = open(dir, line);
                    line.done = now;
                    if line.state == Outcome::Opened {
                        decided = Some((short(&line.session), true));
                    }
                }
                _ => {}
            }
        }
    }
    let look = render(question, words, machine);
    save_questions(dir, &asked)?;
    if let Some((session, opened)) = decided {
        remember(dir, now, &session, opened)?;
    }
    Ok(Some(look))
}

/// "Yes": opens the session only if it is closed by the very mark the message
/// was about.
fn open(dir: &Path, line: &Line) -> Outcome {
    let present = hook::marks(dir, &line.session);
    // What the message was about is lifted, and nothing that came since.
    let lift = if line.mark.denied {
        hook::reopen
    } else {
        hook::lift_unchecked
    };
    if present.is_empty() {
        Outcome::Already
    } else if !present.contains(&line.mark)
        || (!line.mark.denied && present.iter().any(|m| m.denied))
    {
        Outcome::Stale
    } else if lift(dir, &line.session).is_ok() {
        Outcome::Opened
    } else {
        Outcome::Failed
    }
}

fn decisions(dir: &Path) -> Vec<Value> {
    read_json(&folder(dir).join("decisions"))
        .and_then(|v| v.as_array().map(<[Value]>::to_vec))
        .unwrap_or_default()
}

/// Under the lock of `telegram.json`.
fn remember(dir: &Path, now: u64, session: &str, opened: bool) -> io::Result<()> {
    let mut all = decisions(dir);
    all.push(object(vec![
        ("session", string(session)),
        ("opened", Value::Bool(opened)),
        ("at", number(now)),
    ]));
    let from = all.len().saturating_sub(DECISIONS_KEPT);
    keep(dir, "decisions", &Value::Arr(all.split_off(from)))
}

/// The newest decisions, for the page.
pub(super) fn decisions_view(dir: &Path) -> Value {
    Value::Arr(
        decisions(dir)
            .iter()
            .rev()
            .filter_map(|d| {
                Some(object(vec![
                    ("session", string(d.str_at("session")?)),
                    ("opened", Value::Bool(flag(d, "opened")?)),
                    ("at", string(&time::iso_utc(num(d, "at")?))),
                ]))
            })
            .take(DECISIONS_SHOWN)
            .collect(),
    )
}

/// `/status`, `/pause`, `/help`; anything else is answered with the help.
pub(super) fn command(
    dir: &Path,
    now: u64,
    machine: &str,
    text: &str,
    api: &mut dyn Api,
) -> io::Result<()> {
    let Some(owner) = load(dir).and_then(|s| s.owner) else {
        return Ok(());
    };
    let words = texts::of(&owner.language);
    let first = text.split_whitespace().next().unwrap_or("");
    let reply = match first.split('@').next().unwrap_or("") {
        "/status" => texts::fill(
            words.status,
            &[
                ("pc", &texts::escape(machine)),
                ("n", &hook::closed(dir).len().to_string()),
            ],
        ),
        "/pause" => {
            change(dir, |state| {
                Ok((
                    state.map(|mut s| {
                        s.paused_until = now + PAUSE_SECS;
                        s
                    }),
                    (),
                ))
            })?;
            words.paused.to_string()
        }
        "/help" => words.help.to_string(),
        _ => {
            let due = change(dir, |state| match state {
                Some(mut state) if now.saturating_sub(state.helped_at) >= HELP_SECS => {
                    state.helped_at = now;
                    Ok((Some(state), true))
                }
                _ => Ok((None, false)),
            })?;
            if !due {
                return Ok(());
            }
            words.help.to_string()
        }
    };
    // Not sent, it is asked again.
    let _ = send_text(api, owner.id, &reply);
    Ok(())
}
