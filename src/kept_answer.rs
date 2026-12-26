//! What a model has answered for a part of a session's work, kept while the
//! rest of the answers it needs has to wait (docs/DESIGN.md §3.7).
//!
//! A record about the user needs one or two more calls. When a limit ends in
//! between, the part waits, and asking for all of it again would use up the
//! next hour's calls the same way, for ever. So the answers that are there
//! stay in `state/answers`, one file for a session, until the part is done.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::json::{self, Value};
use crate::record::{id_hex, keyed_id};
use crate::{newfile, redact, space};

pub const DIR: &str = "state/answers";

pub struct KeptAnswer {
    file: PathBuf,
    /// Which part it belongs to.
    part: String,
    /// The last event the part was made of.
    last_event: String,
    /// The writer's reply, redacted.
    pub reply: RefCell<String>,
    /// The checks that were answered: no, or yes with whether the statement
    /// lets an agent act without asking.
    checks: BTreeMap<String, Option<bool>>,
}

fn file(space_dir: &Path, session: &str) -> PathBuf {
    space_dir.join(DIR).join(space::safe_name(session))
}

fn read(file: &Path) -> Option<Value> {
    json::parse(&fs::read_to_string(file).ok()?).ok()
}

/// The last event of the part that waits, if one does: what came after it
/// waits too, or the part would be another one.
pub fn last_event(space_dir: &Path, session: &str) -> Option<String> {
    let kept = read(&file(space_dir, session))?;
    kept.str_at("last_event").map(str::to_string)
}

/// Ends the wait of a session: its part is done, or given up.
pub fn settle(space_dir: &Path, session: &str) {
    let _ = fs::remove_file(file(space_dir, session));
}

impl KeptAnswer {
    /// What was kept for this part, which `shown` tells from any other;
    /// empty when nothing was.
    pub fn of(space_dir: &Path, session: &str, last_event: &str, shown: &[&str]) -> KeptAnswer {
        let file = file(space_dir, session);
        let part = id_hex(keyed_id(shown));
        let mut kept = KeptAnswer {
            part,
            last_event: last_event.to_string(),
            reply: RefCell::default(),
            checks: BTreeMap::new(),
            file,
        };
        let Some(old) = read(&kept.file).filter(|v| v.str_at("part") == Some(&kept.part)) else {
            return kept;
        };
        kept.reply = RefCell::new(old.str_at("reply").unwrap_or("").to_string());
        if let Some(Value::Obj(checks)) = old.get("checks") {
            for (key, answer) in checks {
                let allows = match answer {
                    Value::Bool(allows) => Some(*allows),
                    _ => None,
                };
                kept.checks.insert(key.clone(), allows);
            }
        }
        kept
    }

    /// The answer to a check, from before or from `ask`.
    pub fn check<E>(
        &mut self,
        name: &str,
        statement: &str,
        ask: impl FnOnce() -> Result<Option<bool>, E>,
    ) -> Result<Option<bool>, E> {
        let key = id_hex(keyed_id(&[name, statement]));
        if let Some(answer) = self.checks.get(&key) {
            return Ok(*answer);
        }
        let answer = ask()?;
        self.checks.insert(key, answer);
        Ok(answer)
    }

    /// Keeps it until the part is asked about again. When that fails, the
    /// writer is asked again: nothing is lost but the call.
    pub fn save(&self) {
        let text = |text: &str| Value::Str(text.to_string());
        let checks = self.checks.iter().map(|(key, answer)| {
            let answer = answer.map_or(Value::Null, Value::Bool);
            (key.clone(), answer)
        });
        let body = Value::Obj(vec![
            ("part".into(), text(&self.part)),
            ("last_event".into(), text(&self.last_event)),
            ("reply".into(), text(&redact::redact(&self.reply.borrow()))),
            ("checks".into(), Value::Obj(checks.collect())),
        ]);
        if let Some(dir) = self.file.parent()
            && fs::create_dir_all(dir).is_ok()
        {
            let _ = newfile::replace_private(&self.file, &json::to_string(&body));
        }
    }
}
