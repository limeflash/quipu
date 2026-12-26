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

use crate::capture::{text_of, without_notes};
use crate::json::{self, Value};
use crate::{redact, time};

/// Payload field carrying the original time of the event, in Unix seconds.
/// Real agents never send it; the hook honours it so replayed sessions keep
/// their timeline.
use crate::answer;
use crate::capture::AT_FIELD;

#[derive(Debug, Default, PartialEq)]
pub struct Stats {
    pub prompts: usize,
    pub tools: usize,
    pub stops: usize,
    /// Prompt-shaped lines written by the harness that no hook reports.
    pub injected: usize,
    pub unparsed: usize,
}

/// How the line of a command the person ran begins.
const COMMANDS: &[&str] = &["<command-name>", "<command-message>"];

/// How such lines begin: commands and notices.
const NOTICES: &[&str] = &[
    "<command-name>",
    "<command-message>",
    "<local-command-",
    "<user-prompt-submit-hook>",
    "[Request interrupted",
    "Caveat: The messages below",
];

/// How the result of a call begins that was refused before it ran or stopped
/// by the person: Claude Code runs no hook for it.
const NOT_RUN: &[&str] = &[
    "<tool_use_error>",
    "Permission for this ",
    "Permission to use ",
    "The user doesn't want to proceed with this tool use",
    "[Request interrupted by user",
];

/// Whether a user's line is a prompt, and no note or notice of the harness.
pub(crate) fn is_prompt(text: &str) -> bool {
    let words = without_notes(text.trim());
    !words.is_empty() && !NOTICES.iter().any(|n| words.starts_with(n))
}

/// Whether a turn may begin at a user's line: a prompt, or a command, which
/// the hook reports and a transcript has only as a notice.
pub(crate) fn begins_turn(text: &str) -> bool {
    let words = without_notes(text.trim());
    is_prompt(text) || COMMANDS.iter().any(|c| words.starts_with(c))
}

pub(crate) struct Session {
    out: Vec<Value>,
    stats: Stats,
    tool_uses: HashMap<String, (String, Value)>,
    /// The agent's texts since the last prompt or working call.
    texts: Vec<String>,
    /// The turn's last text, for one that ends on a working call.
    last_text: String,
    active: bool,
    id: String,
    cwd: String,
    at: u64,
    /// When the turn last did something.
    ended: u64,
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
            let last = std::mem::take(&mut self.last_text);
            let texts = std::mem::take(&mut self.texts);
            let message = if texts.is_empty() {
                last
            } else {
                answer::join(&texts)
            };
            // The next prompt's time is read by now: the turn ended before.
            let next = std::mem::replace(&mut self.at, self.ended);
            let stop = self.payload(
                "Stop",
                vec![("last_assistant_message".to_string(), Value::Str(message))],
            );
            self.at = next;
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
        if !is_prompt(text) {
            self.stats.injected += 1;
            if begins_turn(text) {
                self.end_turn();
            }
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
        self.ended = self.at;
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
        let prompted =
            kind == "user" && !flag("isSidechain") && !flag("isMeta") && !flag("isCompactSummary");
        let blocks = match content {
            Value::Str(text) => {
                if prompted {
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
                        self.texts.push(text.to_string());
                        self.last_text = text.to_string();
                        self.active = true;
                        self.ended = self.at;
                    }
                }
                ("assistant", Some("tool_use")) => {
                    if let (Some(id), Some(name)) = (block.str_at("id"), block.str_at("name")) {
                        let input = block.get("input").cloned().unwrap_or(Value::Null);
                        if !flag("isSidechain") {
                            if !answer::quiet(name, Some(&input)) {
                                self.texts.clear();
                            } else if let Some(plan) = answer::plan(name, Some(&input)) {
                                self.texts.push(plan.to_string());
                            }
                        }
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
                    let mut rest = vec![
                        ("tool_name".to_string(), Value::Str(name)),
                        ("tool_input".to_string(), input),
                    ];
                    let hook = if block.get("is_error") == Some(&Value::Bool(true)) {
                        let error = block.get("content").map(text_of).unwrap_or_default();
                        if NOT_RUN.iter().any(|n| error.starts_with(n)) {
                            continue;
                        }
                        rest.push(("error".to_string(), Value::Str(error)));
                        "PostToolUseFailure"
                    } else {
                        let response = entry
                            .get("toolUseResult")
                            .or_else(|| block.get("content"))
                            .cloned()
                            .unwrap_or(Value::Null);
                        rest.push(("tool_response".to_string(), response));
                        "PostToolUse"
                    };
                    // A helper's calls are marked as its hooks mark them.
                    if flag("isSidechain")
                        && let Some(id) = entry.str_at("agentId")
                    {
                        rest.push(("agent_id".to_string(), Value::Str(id.to_string())));
                    }
                    let call = self.payload(hook, rest);
                    self.out.push(call);
                    self.stats.tools += 1;
                    self.active = true;
                    self.ended = self.at;
                }
                ("user", Some("text")) => typed.extend(block.str_at("text")),
                _ => {}
            }
        }
        if prompted && !typed.is_empty() {
            self.prompt(&typed.join("\n"));
        }
    }
}

/// A transcript taken line by line, so a large one is never held whole.
impl Session {
    pub(crate) fn new() -> Session {
        Session {
            out: Vec::new(),
            stats: Stats::default(),
            tool_uses: HashMap::new(),
            texts: Vec::new(),
            last_text: String::new(),
            active: false,
            id: String::new(),
            cwd: String::new(),
            at: 0,
            ended: 0,
        }
    }

    /// The payloads the line completed, in order.
    /// A line whose `uuid` `skip` knows is passed over: a resumed or forked
    /// session copies the history it goes on from.
    pub(crate) fn push_line(
        &mut self,
        line: &str,
        mut skip: impl FnMut(&str) -> bool,
    ) -> Vec<Value> {
        if !line.trim().is_empty() {
            match json::parse(line) {
                Ok(entry) => {
                    if !entry.str_at("uuid").is_some_and(&mut skip) {
                        self.line(&entry);
                    }
                }
                Err(_) => self.stats.unparsed += 1,
            }
        }
        std::mem::take(&mut self.out)
    }

    /// The end of the transcript: what closes the last turn.
    pub(crate) fn finish(mut self) -> (Vec<Value>, Stats) {
        self.end_turn();
        (self.out, self.stats)
    }
}

/// [`freeze`] with the calls from the helpers' own transcripts, each put in
/// by its time.
pub fn freeze_with_helpers(transcript: &str, helpers: &[String]) -> (Vec<Value>, Stats) {
    let (mut payloads, mut stats) = freeze(transcript);
    let at = |p: &Value| match p.get(AT_FIELD) {
        Some(Value::Num(at)) => *at,
        _ => 0.0,
    };
    for helper in helpers {
        let (calls, more) = freeze(helper);
        stats.unparsed += more.unparsed;
        // A helper has no prompts or turns of the person's: only its calls.
        for call in calls.into_iter().filter(|p| p.get("agent_id").is_some()) {
            let after = payloads.iter().position(|p| at(p) > at(&call));
            payloads.insert(after.unwrap_or(payloads.len()), call);
            stats.tools += 1;
        }
    }
    (payloads, stats)
}

/// Converts a whole transcript (JSON lines) into payloads, in order.
pub fn freeze(transcript: &str) -> (Vec<Value>, Stats) {
    let mut session = Session::new();
    let mut out = Vec::new();
    for line in transcript.lines() {
        out.extend(session.push_line(line, |_| false));
    }
    let (rest, stats) = session.finish();
    out.extend(rest);
    (out, stats)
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
    fn a_prompt_is_replayed_as_the_hook_gets_it() {
        let line = |more: &str, text: &str| {
            format!(
                r#"{{"type":"user","sessionId":"s1","cwd":"/r"{more},"message":{{"content":"{text}"}}}}
"#
            )
        };
        let handed = [
            "<system-reminder>a file changed</system-reminder> add a retry",
            "<task-notification>done</task-notification>",
        ];
        let transcript = line("", handed[0])
            + &line("", "<command-name>/clear</command-name>")
            + &line(
                "",
                "<system-reminder>x</system-reminder> <command-name>/clear</command-name>",
            )
            + &line(r#","isCompactSummary":true"#, "the session so far")
            + &line("", handed[1]);
        let (payloads, stats) = freeze(&transcript);
        assert_eq!((stats.prompts, stats.stops, stats.injected), (2, 2, 2));
        let prompts: Vec<_> = payloads.iter().filter_map(|p| p.str_at("prompt")).collect();
        assert_eq!(prompts, handed);
    }

    #[test]
    fn the_calls_of_a_helper_are_put_in_by_time_and_marked() {
        let call = |minute: u8, command: &str, helper: &str| {
            format!(
                r#"{{"type":"assistant","sessionId":"s1","cwd":"/r","timestamp":"2026-01-01T00:0{minute}:00Z",{helper}"message":{{"content":[{{"type":"tool_use","id":"{command}","name":"Bash","input":{{"command":"{command}"}}}}]}}}}
{{"type":"user","sessionId":"s1","cwd":"/r","timestamp":"2026-01-01T00:0{minute}:00Z",{helper}"message":{{"content":[{{"type":"tool_result","tool_use_id":"{command}","content":"ok"}}]}}}}
"#
            )
        };
        let main = format!("{}{}", call(1, "one", ""), call(3, "three", ""));
        let helper = call(2, "two", r#""isSidechain":true,"agentId":"a1","#);
        let (payloads, stats) = freeze_with_helpers(&main, &[helper]);
        let calls: Vec<_> = payloads
            .iter()
            .filter_map(|p| {
                Some((
                    p.get("tool_input")?.str_at("command")?,
                    p.str_at("agent_id"),
                ))
            })
            .collect();
        assert_eq!(calls, [("one", None), ("two", Some("a1")), ("three", None)]);
        assert_eq!(stats.tools, 3);
    }

    #[test]
    fn a_failed_call_is_replayed_as_a_failure_and_one_that_never_ran_not_at_all() {
        let call = |result: &str| {
            format!(
                r#"{{"type":"assistant","sessionId":"s1","cwd":"/r","message":{{"content":[{{"type":"tool_use","id":"t","name":"Bash","input":{{"command":"npm test"}}}}]}}}}
{{"type":"user","sessionId":"s1","cwd":"/r","toolUseResult":"Error: x","message":{{"content":[{{"type":"tool_result","tool_use_id":"t","is_error":true,"content":{result}}}]}}}}
"#
            )
        };
        let (payloads, stats) = freeze(&call(r#""Exit code 1""#));
        assert_eq!((stats.tools, payloads.len()), (1, 2));
        let failed = &payloads[0];
        assert_eq!(failed.str_at("hook_event_name"), Some("PostToolUseFailure"));
        assert_eq!(failed.str_at("error"), Some("Exit code 1"));
        assert!(failed.get("tool_response").is_none());
        for never_ran in [
            r#""<tool_use_error>File has not been read yet.</tool_use_error>""#,
            r#""Permission for this action was denied""#,
            r#""Permission to use Bash was denied""#,
            r#""The user doesn't want to proceed with this tool use. Stop.""#,
            r#"[{"type":"text","text":"[Request interrupted by user for tool use]"}]"#,
        ] {
            assert_eq!(freeze(&call(never_ran)).1.tools, 0, "{never_ran}");
        }
    }

    #[test]
    fn secrets_are_redacted_at_freeze_time() {
        let (payloads, _) = freeze(TRANSCRIPT);
        let text = json::to_string(&Value::Arr(payloads));
        assert!(!text.contains("mN8vBq2LxZ7w") && text.contains("[SECRET:assigned-secret]"));
    }
}
