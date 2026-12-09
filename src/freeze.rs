//! Turns a Claude Code transcript into the hook payloads the agent would
//! have sent (docs/DESIGN.md §12.0), so a recorded session can be
//! replayed through any memory under test with identical input.
//!
//! One transcript line of type `assistant` carries `tool_use` blocks; the
//! following `user` line carries the matching `tool_result` and, beside it,
//! `toolUseResult` with the structured response. A `user` line with plain
//! text is a prompt. A turn ends where the next prompt begins.
//!
//! Every string is redacted here, at freeze time, so a frozen corpus never
//! holds a secret the capture path would have removed.

use std::collections::HashMap;

use crate::json::{self, Value};
use crate::{redact, time};

/// Payload field carrying the original time of the event, in Unix seconds.
/// Real agents never send it; the hook honours it so replayed sessions keep
/// their timeline.
use crate::capture::AT_FIELD;

#[derive(Debug, Default, PartialEq)]
pub struct Stats {
    pub prompts: usize,
    pub tools: usize,
    pub stops: usize,
    /// Prompt-shaped lines written by the harness, not by the person.
    pub injected: usize,
    pub unparsed: usize,
}

/// Text the harness puts into the user role.
const INJECTED_PREFIXES: &[&str] = &[
    "<command-name>",
    "<command-message>",
    "<local-command-",
    "<system-reminder>",
    "<task-notification>",
    "<user-prompt-submit-hook>",
    "[Request interrupted",
    "Caveat: The messages below",
];

struct Session {
    out: Vec<Value>,
    stats: Stats,
    tool_uses: HashMap<String, (String, Value)>,
    /// The agent's last text since the last prompt.
    last_text: String,
    active: bool,
    id: String,
    cwd: String,
    at: u64,
}

impl Session {
    fn payload(&self, event: &str, mut rest: Vec<(String, Value)>) -> Value {
        let mut members = vec![
            ("session_id".to_string(), Value::Str(self.id.clone())),
            ("cwd".to_string(), Value::Str(self.cwd.clone())),
            ("hook_event_name".to_string(), Value::Str(event.to_string())),
        ];
        members.append(&mut rest);
        members.push((AT_FIELD.to_string(), Value::Num(self.at as f64)));
        redact_strings(Value::Obj(members))
    }

    fn end_turn(&mut self) {
        if self.active {
            let message = std::mem::take(&mut self.last_text);
            let stop = self.payload(
                "Stop",
                vec![("last_assistant_message".to_string(), Value::Str(message))],
            );
            self.out.push(stop);
            self.stats.stops += 1;
        }
        self.active = false;
    }

    fn prompt(&mut self, text: &str) {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        if INJECTED_PREFIXES.iter().any(|p| text.starts_with(p)) {
            self.stats.injected += 1;
            return;
        }
        self.end_turn();
        let prompt = self.payload(
            "UserPromptSubmit",
            vec![("prompt".to_string(), Value::Str(text.to_string()))],
        );
        self.out.push(prompt);
        self.stats.prompts += 1;
        self.active = true;
    }

    fn line(&mut self, entry: &Value) {
        let kind = entry.str_at("type").unwrap_or("");
        if kind != "assistant" && kind != "user" {
            return;
        }
        let Some(content) = entry.get("message").and_then(|m| m.get("content")) else {
            return;
        };
        if let Some(id) = entry.str_at("sessionId") {
            self.id = id.to_string();
        }
        if let Some(cwd) = entry.str_at("cwd") {
            self.cwd = cwd.to_string();
        }
        if let Some(at) = entry.str_at("timestamp").and_then(time::parse_iso_utc) {
            self.at = at;
        }
        let flag = |key: &str| entry.get(key) == Some(&Value::Bool(true));
        let from_person = kind == "user" && !flag("isSidechain") && !flag("isMeta");
        let blocks = match content {
            Value::Str(text) => {
                if from_person {
                    self.prompt(text);
                }
                return;
            }
            Value::Arr(blocks) => blocks,
            _ => return,
        };
        let mut typed = Vec::new();
        for block in blocks {
            match (kind, block.str_at("type")) {
                ("assistant", Some("text")) => {
                    if let Some(text) = block.str_at("text").filter(|t| !t.trim().is_empty())
                        && !flag("isSidechain")
                    {
                        self.last_text = text.to_string();
                        self.active = true;
                    }
                }
                ("assistant", Some("tool_use")) => {
                    if let (Some(id), Some(name)) = (block.str_at("id"), block.str_at("name")) {
                        let input = block.get("input").cloned().unwrap_or(Value::Null);
                        self.tool_uses
                            .insert(id.to_string(), (name.to_string(), input));
                    }
                }
                ("user", Some("tool_result")) => {
                    let Some((name, input)) = block
                        .str_at("tool_use_id")
                        .and_then(|id| self.tool_uses.remove(id))
                    else {
                        continue;
                    };
                    let response = entry
                        .get("toolUseResult")
                        .or_else(|| block.get("content"))
                        .cloned()
                        .unwrap_or(Value::Null);
                    let call = self.payload(
                        "PostToolUse",
                        vec![
                            ("tool_name".to_string(), Value::Str(name)),
                            ("tool_input".to_string(), input),
                            ("tool_response".to_string(), response),
                        ],
                    );
                    self.out.push(call);
                    self.stats.tools += 1;
                    self.active = true;
                }
                ("user", Some("text")) => typed.extend(block.str_at("text")),
                _ => {}
            }
        }
        if from_person && !typed.is_empty() {
            self.prompt(&typed.join("\n"));
        }
    }
}

/// Converts a whole transcript (JSON lines) into payloads, in order.
pub fn freeze(transcript: &str) -> (Vec<Value>, Stats) {
    let mut session = Session {
        out: Vec::new(),
        stats: Stats::default(),
        tool_uses: HashMap::new(),
        last_text: String::new(),
        active: false,
        id: String::new(),
        cwd: String::new(),
        at: 0,
    };
    for line in transcript.lines().filter(|l| !l.trim().is_empty()) {
        match json::parse(line) {
            Ok(entry) => session.line(&entry),
            Err(_) => session.stats.unparsed += 1,
        }
    }
    session.end_turn();
    (session.out, session.stats)
}

fn redact_strings(value: Value) -> Value {
    match value {
        Value::Str(text) => Value::Str(redact::redact(&text)),
        Value::Arr(items) => Value::Arr(items.into_iter().map(redact_strings).collect()),
        Value::Obj(members) => Value::Obj(
            members
                .into_iter()
                .map(|(k, v)| (k, redact_strings(v)))
                .collect(),
        ),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TRANSCRIPT: &str = r#"{"type":"custom-title","title":"x"}
{"type":"user","sessionId":"s1","cwd":"/r","timestamp":"2026-11-23T09:58:07.120Z","message":{"role":"user","content":"почини тест, DB_PASSWORD=mN8vBq2LxZ7w"}}
{"type":"assistant","sessionId":"s1","cwd":"/r","timestamp":"2026-11-23T09:58:09.000Z","message":{"content":[{"type":"text","text":"Смотрю."},{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"cargo test"}}]}}
{"type":"user","sessionId":"s1","cwd":"/r","timestamp":"2026-11-23T09:58:20.000Z","toolUseResult":{"stdout":"ok","stderr":""},"message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":"ok"}]}}
{"type":"user","sessionId":"s1","cwd":"/r","isMeta":true,"message":{"content":"meta text"}}
{"type":"user","sessionId":"s1","cwd":"/r","message":{"content":"<system-reminder>hi</system-reminder>"}}
{"type":"assistant","sessionId":"s1","cwd":"/r","timestamp":"2026-11-23T09:58:30.000Z","message":{"content":[{"type":"text","text":"Готово."}]}}
not json
{"type":"user","sessionId":"s1","cwd":"/r","timestamp":"2026-11-23T10:00:00.000Z","message":{"content":[{"type":"text","text":"спасибо"}]}}
"#;

    #[test]
    fn rebuilds_the_hook_payloads_in_order() {
        let (payloads, stats) = freeze(TRANSCRIPT);
        assert_eq!(
            stats,
            Stats {
                prompts: 2,
                tools: 1,
                stops: 2,
                injected: 1,
                unparsed: 1
            }
        );
        let events: Vec<_> = payloads
            .iter()
            .map(|p| p.str_at("hook_event_name").unwrap())
            .collect();
        assert_eq!(
            events,
            [
                "UserPromptSubmit",
                "PostToolUse",
                "Stop",
                "UserPromptSubmit",
                "Stop"
            ]
        );

        let tool = &payloads[1];
        assert_eq!(tool.str_at("tool_name"), Some("Bash"));
        assert_eq!(
            tool.get("tool_input").unwrap().str_at("command"),
            Some("cargo test")
        );
        assert_eq!(
            tool.get("tool_response").unwrap().str_at("stdout"),
            Some("ok")
        );
        assert_eq!(tool.get(AT_FIELD), Some(&Value::Num(1_795_427_900.0)));
        assert_eq!(
            payloads[2].str_at("last_assistant_message"),
            Some("Готово.")
        );
        // The last turn has a prompt and no answer: it still ends.
        assert_eq!(payloads[4].str_at("last_assistant_message"), Some(""));
    }

    #[test]
    fn secrets_are_redacted_at_freeze_time() {
        let (payloads, _) = freeze(TRANSCRIPT);
        let text = json::to_string(&Value::Arr(payloads));
        assert!(!text.contains("mN8vBq2LxZ7w") && text.contains("[SECRET:assigned-secret]"));
    }
}
