//! Closings waiting to be told, and the message that tells them
//! (docs/DESIGN.md §10.5). A closing is told once: the hook, or the process
//! it left a check to, puts a file in `state/telegram/queue`; the listener
//! sends it and keeps the question it asked in `state/telegram/questions`.

use std::fs;
use std::path::{Path, PathBuf};

use super::{
    Api, Trouble, change, flag, folder, hex, integer, keep, load, lock, num, number, object,
    random_bytes, read_json, request, signed, string, texts,
};
use crate::hook::{self, Mark, Why};
use crate::json::{self, Value};
use crate::time;

/// A closing older than this is not told, and a button dies.
pub(super) const DEAD_SECS: u64 = 12 * 3600;
/// Questions are forgotten this long after they were asked.
const FORGET_SECS: u64 = 24 * 3600;
/// Closings this close to each other go in one message, which waits no
/// longer than the second for more.
const GATHER_SECS: u64 = 20;
const GATHER_MOST_SECS: u64 = 60;
const MAX_IN_MESSAGE: usize = 10;
/// How soon to look again at a check that is still running.
const LOOK_AGAIN_SECS: u64 = 10;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Reason {
    Folder,
    Repository,
    Unfinished,
}

impl Reason {
    fn word(self) -> &'static str {
        match self {
            Reason::Folder => "folder",
            Reason::Repository => "repository",
            Reason::Unfinished => "unfinished",
        }
    }

    fn parse(word: &str) -> Option<Reason> {
        [Reason::Folder, Reason::Repository, Reason::Unfinished]
            .into_iter()
            .find(|r| r.word() == word)
    }
}

/// Where one closing of a question stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Outcome {
    Open,
    /// "Open" was pressed once; "Yes" is waited for.
    Asked,
    Opened,
    Kept,
    Already,
    Stale,
    Failed,
}

const OUTCOMES: [(Outcome, &str); 7] = [
    (Outcome::Open, "open"),
    (Outcome::Asked, "asked"),
    (Outcome::Opened, "opened"),
    (Outcome::Kept, "kept"),
    (Outcome::Already, "already"),
    (Outcome::Stale, "stale"),
    (Outcome::Failed, "failed"),
];

impl Outcome {
    pub(super) fn waits(self) -> bool {
        matches!(self, Outcome::Open | Outcome::Asked)
    }

    fn word(self) -> &'static str {
        OUTCOMES
            .iter()
            .find(|(o, _)| *o == self)
            .map_or("stale", |o| o.1)
    }
}

pub(super) struct Line {
    /// The random number of its buttons.
    pub nonce: String,
    pub session: String,
    pub mark: Mark,
    pub reason: Reason,
    pub state: Outcome,
    /// When it was decided.
    pub done: u64,
}

pub(super) struct Question {
    pub message: i64,
    pub made: u64,
    pub lines: Vec<Line>,
}

fn mark_value(mark: &Mark) -> Value {
    object(vec![
        ("denied", Value::Bool(mark.denied)),
        ("name", string(&mark.name)),
        ("at", number(mark.at)),
        ("id", string(&mark.id)),
    ])
}

fn read_mark(value: &Value) -> Option<Mark> {
    Some(Mark {
        denied: flag(value, "denied")?,
        name: value.str_at("name")?.into(),
        at: num(value, "at")?,
        id: value.str_at("id")?.into(),
    })
}

impl Line {
    fn value(&self) -> Value {
        object(vec![
            ("nonce", string(&self.nonce)),
            ("session", string(&self.session)),
            ("mark", mark_value(&self.mark)),
            ("reason", string(self.reason.word())),
            ("state", string(self.state.word())),
            ("done", number(self.done)),
        ])
    }

    fn parse(value: &Value) -> Option<Line> {
        let state = value.str_at("state")?;
        Some(Line {
            nonce: value.str_at("nonce")?.into(),
            session: value.str_at("session")?.into(),
            mark: read_mark(value.get("mark")?)?,
            reason: Reason::parse(value.str_at("reason")?)?,
            state: OUTCOMES.iter().find(|(_, word)| *word == state)?.0,
            done: num(value, "done")?,
        })
    }
}

pub(super) fn questions(dir: &Path) -> Vec<Question> {
    let value = read_json(&folder(dir).join("questions")).unwrap_or(Value::Null);
    value
        .as_array()
        .unwrap_or_default()
        .iter()
        .filter_map(|q| {
            Some(Question {
                message: signed(q, "message")?,
                made: num(q, "made")?,
                lines: q
                    .get("lines")?
                    .as_array()?
                    .iter()
                    .map(Line::parse)
                    .collect::<Option<_>>()?,
            })
        })
        .collect()
}

/// Under the lock of `telegram.json`.
pub(super) fn save_questions(dir: &Path, questions: &[Question]) -> std::io::Result<()> {
    let value = questions
        .iter()
        .map(|q| {
            object(vec![
                ("message", integer(q.message)),
                ("made", number(q.made)),
                (
                    "lines",
                    Value::Arr(q.lines.iter().map(Line::value).collect()),
                ),
            ])
        })
        .collect();
    keep(dir, "questions", &Value::Arr(value))
}

/// Whether there is a bot to tell of closings: one file read.
pub(crate) fn wanted(dir: &Path) -> bool {
    load(dir).is_some_and(|s| s.owner.is_some() && s.notify)
}

fn waiting(dir: &Path) -> PathBuf {
    folder(dir).join("queue")
}

/// Leaves word of a closing for the listener: of the mark that closes the
/// session for good, or of the unchecked one named. No network and no lock,
/// for the hook calls it. Says whether it did.
pub(crate) fn queue(dir: &Path, session: &str, reason: Reason, unchecked: Option<&str>) -> bool {
    if !wanted(dir) {
        return false;
    }
    let found = hook::marks(dir, session)
        .into_iter()
        .find(|m| match unchecked {
            None => m.denied,
            Some(name) => !m.denied && m.name == name,
        });
    let Some(mark) = found else {
        return false;
    };
    let text = json::to_string(&object(vec![
        ("session", string(session)),
        ("reason", string(reason.word())),
        ("mark", mark_value(&mark)),
    ]));
    let waiting = waiting(dir);
    if fs::create_dir_all(&waiting).is_err() {
        return false;
    }
    let stem = crate::newfile::stem(time::now_nanos());
    crate::newfile::create(&waiting, &stem, "json", |path| {
        crate::newfile::write_private(path, &text)
    })
    .is_ok()
}

struct Entry {
    path: PathBuf,
    session: String,
    reason: Reason,
    mark: Mark,
}

fn entries(dir: &Path) -> Vec<Entry> {
    let mut found: Vec<Entry> = fs::read_dir(waiting(dir))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e == "json"))
        .filter_map(|path| {
            let text = fs::read_to_string(&path).ok()?;
            let parsed = json::parse_keeping_numbers(&text).ok().and_then(|value| {
                Some(Entry {
                    path: path.clone(),
                    session: value.str_at("session")?.into(),
                    reason: Reason::parse(value.str_at("reason")?)?,
                    mark: read_mark(value.get("mark")?)?,
                })
            });
            if parsed.is_none() {
                let _ = fs::remove_file(&path);
            }
            parsed
        })
        .collect();
    found.sort_by_key(|e| (e.mark.at, e.path.clone()));
    found
}

pub(crate) fn has_queue(dir: &Path) -> bool {
    fs::read_dir(waiting(dir)).is_ok_and(|mut entries| entries.next().is_some())
}

pub(super) fn clear(dir: &Path) {
    let _ = fs::remove_dir_all(waiting(dir));
}

/// The first eight characters of a session's id: all of it that is sent.
pub(super) fn short(session: &str) -> String {
    session.chars().take(8).collect()
}

/// `14:05`, as the person's clock shows it.
pub(super) fn clock(at: u64) -> String {
    time::iso_local(at)[11..16].to_string()
}

fn button(label: &str, nonce: &str, action: char) -> Value {
    object(vec![
        ("text", string(label)),
        ("callback_data", string(&format!("{nonce}:{action}"))),
    ])
}

/// A question as it stands: the text, in HTML, and the rows of buttons.
pub(super) fn render(
    question: &Question,
    words: &texts::Words,
    machine: &str,
) -> (String, Vec<Value>) {
    let pc = texts::escape(machine);
    let id = |line: &Line| texts::escape(&short(&line.session));
    let row = |buttons: Vec<Value>| Value::Arr(buttons);
    if let Some(line) = question.lines.iter().find(|l| l.state == Outcome::Asked) {
        let text = format!(
            "{}\n\n{}",
            texts::fill(words.ask, &[("id", &id(line))]),
            words.ask_body
        );
        let buttons = vec![
            button(words.cancel, &line.nonce, 'n'),
            button(words.yes, &line.nonce, 'y'),
        ];
        return (text, vec![row(buttons)]);
    }
    if let [line] = question.lines.as_slice() {
        let session = texts::fill(words.session, &[("id", &id(line))]);
        let computer = texts::fill(words.computer, &[("pc", &pc)]);
        let result = match line.state {
            Outcome::Open | Outcome::Asked => {
                let why = match line.reason {
                    Reason::Folder => words.folder,
                    Reason::Repository => words.repository,
                    Reason::Unfinished => words.unfinished,
                };
                let time = texts::fill(words.time, &[("time", &clock(line.mark.at))]);
                let why = texts::fill(words.reason, &[("why", why)]);
                let text = format!(
                    "<b>{}</b>\n{computer}\n{time}\n{session}\n{why}",
                    words.title
                );
                let buttons = vec![
                    button(words.open, &line.nonce, 'o'),
                    button(words.keep, &line.nonce, 'k'),
                ];
                return (text, vec![row(buttons)]);
            }
            Outcome::Opened => texts::fill(words.opened, &[("time", &clock(line.done))]),
            Outcome::Kept => words.kept.to_string(),
            Outcome::Already => words.already.to_string(),
            Outcome::Stale => words.stale.to_string(),
            Outcome::Failed => words.failed.to_string(),
        };
        return (format!("{session}\n{computer}\n\n{result}"), Vec::new());
    }
    let n = question.lines.len();
    let heading = texts::fill(words.group(n), &[("n", &n.to_string()), ("pc", &pc)]);
    let mut text = format!("<b>{heading}</b>\n");
    let mut rows = Vec::new();
    for line in &question.lines {
        let state = match line.state {
            Outcome::Open | Outcome::Asked => clock(line.mark.at),
            Outcome::Opened => texts::fill(words.line_opened, &[("time", &clock(line.done))]),
            Outcome::Kept => words.line_kept.to_string(),
            Outcome::Already => words.line_already.to_string(),
            Outcome::Stale => words.line_stale.to_string(),
            Outcome::Failed => words.line_failed.to_string(),
        };
        text += &format!("\n{}, {state}", id(line));
        if line.state.waits() {
            let label = texts::fill(words.open_one, &[("id", &short(&line.session))]);
            rows.push(row(vec![button(&label, &line.nonce, 'o')]));
        }
    }
    (text, rows)
}

/// The members of a message that shows a question.
pub(super) fn message(text: &str, rows: Vec<Value>) -> Vec<(&'static str, Value)> {
    let mut members = vec![("text", string(text)), ("parse_mode", string("HTML"))];
    if !rows.is_empty() {
        members.push((
            "reply_markup",
            object(vec![("inline_keyboard", Value::Arr(rows))]),
        ));
    }
    members
}

/// Whether the owner was asked about this closing already.
fn told(asked: &[Question], name: &str, mark: &Mark, present: &[Mark]) -> bool {
    asked.iter().flat_map(|q| &q.lines).any(|line| {
        hook::mark_name(&line.session) == name
            && (line.mark == *mark
                // Another event of the same closing that could not be checked.
                || (!mark.denied && !line.mark.denied && present.contains(&line.mark)))
    })
}

/// Sends what is due, one message at most. Says when to be called again. An
/// entry leaves the queue only once its question is saved.
pub(super) fn send_due(
    dir: &Path,
    now: u64,
    machine: &str,
    api: &mut dyn Api,
) -> Result<Option<u64>, Trouble> {
    let Some(state) = load(dir) else {
        return Ok(None);
    };
    let Some(owner) = &state.owner else {
        return Ok(None);
    };
    let dead = |q: &Question| now.saturating_sub(q.made) >= FORGET_SECS;
    let mut asked = questions(dir);
    if asked.iter().any(dead) {
        let _lock = lock(dir).map_err(|_| Trouble::Other)?;
        asked = questions(dir);
        asked.retain(|q| !dead(q));
        save_questions(dir, &asked).map_err(|_| Trouble::Other)?;
    }
    if !state.notify {
        clear(dir);
        return Ok(None);
    }
    if state.paused_until > now {
        return Ok(Some(state.paused_until));
    }
    let queued = entries(dir);
    if queued.is_empty() {
        return Ok(None);
    }
    let closed = hook::closed(dir);
    let mut due: Vec<(String, Entry)> = Vec::new();
    let mut checking = false;
    for entry in queued {
        let remove = |path: &Path| {
            let _ = fs::remove_file(path);
        };
        let at = entry.mark.at;
        if now.saturating_sub(at) >= DEAD_SECS || at < state.connected_at {
            remove(&entry.path);
            continue;
        }
        // Gone or changed: opened on the computer, lifted, or closed anew
        // with a word of its own.
        let present = hook::marks(dir, &entry.session);
        let name = hook::mark_name(&entry.session);
        let shown = closed.iter().find(|c| c.session == name);
        if !present.contains(&entry.mark)
            || (!entry.mark.denied && present.iter().any(|m| m.denied))
            || shown.is_none()
            || told(&asked, &name, &entry.mark, &present)
        {
            remove(&entry.path);
            continue;
        }
        if !entry.mark.denied
            && (hook::still_checking(at) || shown.is_some_and(|c| c.why != Why::Unfinished))
        {
            checking = true;
            continue;
        }
        // One line a session.
        if let Some(same) = due.iter().position(|(other, _)| *other == name) {
            remove(&due.remove(same).1.path);
        }
        due.push((name, entry));
    }
    let (Some(oldest), Some(youngest)) = (
        due.iter().map(|d| d.1.mark.at).min(),
        due.iter().map(|d| d.1.mark.at).max(),
    ) else {
        return Ok(checking.then_some(now + LOOK_AGAIN_SECS));
    };
    if now.saturating_sub(youngest) < GATHER_SECS && now.saturating_sub(oldest) < GATHER_MOST_SECS {
        return Ok(Some(
            (youngest + GATHER_SECS).min(oldest + GATHER_MOST_SECS),
        ));
    }
    let more = due.len() > MAX_IN_MESSAGE;
    due.truncate(MAX_IN_MESSAGE);
    let mut lines = Vec::new();
    for (_, entry) in &due {
        lines.push(Line {
            nonce: hex(&random_bytes::<8>().map_err(|_| Trouble::Other)?),
            session: entry.session.clone(),
            mark: entry.mark.clone(),
            reason: entry.reason,
            state: Outcome::Open,
            done: 0,
        });
    }
    let mut question = Question {
        message: 0,
        made: now,
        lines,
    };
    let (text, rows) = render(&question, texts::of(&owner.language), machine);
    let mut members = vec![("chat_id", integer(owner.id))];
    members.extend(message(&text, rows));
    let sent = request(api, "sendMessage", object(members))?;
    question.message = signed(&sent, "message_id").ok_or(Trouble::Other)?;

    let saved = change(dir, |current| {
        // Disconnected while it was being sent: nothing to keep.
        let same = current.is_some_and(|s| {
            s.connected_at == state.connected_at
                && s.owner.as_ref().is_some_and(|o| o.id == owner.id)
        });
        if same {
            let mut asked = questions(dir);
            asked.push(question);
            save_questions(dir, &asked)?;
        }
        Ok((None, same))
    })
    .map_err(|_| Trouble::Other)?;
    if saved {
        for (_, entry) in &due {
            let _ = fs::remove_file(&entry.path);
        }
    }
    Ok(more.then_some(now))
}
