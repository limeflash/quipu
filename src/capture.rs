//! Turns a hook payload into an event (docs/DESIGN.md §2.1).
//!
//! Four kinds: `event` (a change, with content), `touch` (something was only
//! looked at: the target, never the content), `prompt`, `turn_end`.
//! Everything kept goes through `clean` first, so secrets never reach disk.

use std::path::{Path, PathBuf};

use crate::clean::clean;
use crate::json::{self, Value};
use crate::readonly::is_read_only;

const CONTENT_LIMIT: usize = 4096;
const TARGET_LIMIT: usize = 300;
/// A session id or a tool name.
pub(crate) const NAME_LIMIT: usize = 128;
/// The person's prompt, and a report where an exchange keeps it.
pub(crate) const PROMPT_LIMIT: usize = 2048;
/// A prompt that a program wrote: a helper's findings are what is left of
/// its work.
const REPORT_LIMIT: usize = 8192;
/// See [`redacted_strings`].
const ARGS_EDGE: usize = 128 * 1024;
/// Arguments of an MCP tool read as text by the fences, when this short; of a
/// longer call they read its paths, its commands and what is recorded.
const ARGS_LIMIT: usize = 16 * 1024;
const WITHHELD: &str = "[content withheld: sensitive path]";

/// The names are the words in a spool file.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub enum Kind {
    /// A tool call that changed something.
    #[default]
    Change,
    /// A tool call that only read: its target is kept, its content is not.
    Touch,
    /// What was handed to the agent as a prompt (see [`Event::program`]).
    Prompt,
    /// The agent's turn ended; carries its final message.
    TurnEnd,
}

impl Kind {
    const NAMES: [(Kind, &'static str); 4] = [
        (Kind::Change, "event"),
        (Kind::Touch, "touch"),
        (Kind::Prompt, "prompt"),
        (Kind::TurnEnd, "turn_end"),
    ];

    pub fn as_str(self) -> &'static str {
        Self::NAMES
            .iter()
            .find(|(k, _)| *k == self)
            .map_or("", |n| n.1)
    }

    pub fn parse(name: &str) -> Option<Kind> {
        Self::NAMES.iter().find(|(_, n)| *n == name).map(|n| n.0)
    }
}

/// The field of a hook payload that carries the event's own time. Only a
/// replayed session has it (`freeze` writes it); a live payload does not.
pub const AT_FIELD: &str = "_quipu_at";

/// The version of the spool file format, checked on reading.
const FORMAT: f64 = 1.0;

#[derive(Debug, Default, PartialEq)]
pub struct Event {
    pub agent: String,
    pub kind: Kind,
    pub session: String,
    pub cwd: String,
    pub tool: String,
    pub target: String,
    pub input: String,
    pub output: String,
    /// Its command reaches outside this machine, by all of its text: what is
    /// kept of a long one may not show it.
    pub outside: bool,
    /// A prompt that a program wrote, not the person (see [`by_program`];
    /// OpenCode's plugin says it).
    /// A field and not a kind: a reader that does not know it still takes
    /// the event.
    pub program: bool,
    /// A tool call that failed: `input` is what was tried, not what was
    /// done, and `output` is the error.
    pub failed: bool,
    /// Unix seconds.
    pub at: u64,
}

impl Event {
    pub fn to_json(&self) -> String {
        let mut members = vec![
            ("v".to_string(), Value::Num(FORMAT)),
            ("agent".to_string(), Value::Str(self.agent.clone())),
            (
                "kind".to_string(),
                Value::Str(self.kind.as_str().to_string()),
            ),
            ("session_id".to_string(), Value::Str(self.session.clone())),
            ("cwd".to_string(), Value::Str(self.cwd.clone())),
        ];
        for (key, value) in [
            ("tool", &self.tool),
            ("target", &self.target),
            ("input", &self.input),
            ("output", &self.output),
        ] {
            if !value.is_empty() {
                members.push((key.to_string(), Value::Str(value.clone())));
            }
        }
        if self.outside {
            members.push(("outside".to_string(), Value::Bool(true)));
        }
        if self.program {
            members.push(("program".to_string(), Value::Bool(true)));
        }
        if self.failed {
            members.push(("failed".to_string(), Value::Bool(true)));
        }
        members.push(("at".to_string(), Value::Str(crate::time::iso_utc(self.at))));
        json::to_string(&Value::Obj(members))
    }

    /// The task that the main agent gave to a helper whose session this is.
    /// No word of the person's, but what the whole session is about, where
    /// any other prompt of a program is a report, read once.
    pub fn is_task(&self) -> bool {
        self.program && self.agent == "opencode"
    }

    /// The name of the tag that the person's prompt begins with, if it has a
    /// hyphen: a program may have written it, in a form not listed yet in
    /// [`PROGRAM_OPENINGS`].
    pub fn unknown_opening(&self) -> Option<&str> {
        let end = self.input.find(|c: char| c == '>' || c.is_whitespace())?;
        let name = self.input[..end].strip_prefix('<')?;
        let typed = self.kind == Kind::Prompt && !self.program && self.agent == "claude";
        let plain = |b: u8| b.is_ascii_alphanumeric() || b == b'-';
        let tag = name.len() <= 40
            && name.starts_with(|c: char| c.is_ascii_alphabetic())
            && name.contains('-')
            && name.bytes().all(plain);
        (typed && tag).then_some(name)
    }

    /// Whether `text` is an event written by a newer version of this
    /// program. A reader that has not been restarted since an update must
    /// leave such a file for the new one, not set it aside as rubbish.
    pub fn from_the_future(text: &str) -> bool {
        json::parse(text)
            .ok()
            .is_some_and(|v| matches!(v.get("v"), Some(Value::Num(n)) if *n > FORMAT))
    }

    /// Reads back what [`Event::to_json`] wrote; `None` for anything else,
    /// a file of another format version included.
    pub fn from_json(text: &str) -> Option<Event> {
        let v = json::parse(text).ok()?;
        if v.get("v") != Some(&Value::Num(FORMAT)) {
            return None;
        }
        let field = |key: &str| v.str_at(key).unwrap_or("").to_string();
        let event = Event {
            agent: field("agent"),
            kind: Kind::parse(v.str_at("kind")?)?,
            session: field("session_id"),
            cwd: field("cwd"),
            tool: field("tool"),
            target: field("target"),
            input: field("input"),
            output: field("output"),
            outside: v.get("outside") == Some(&Value::Bool(true)),
            program: v.get("program") == Some(&Value::Bool(true)),
            failed: v.get("failed") == Some(&Value::Bool(true)),
            at: crate::time::parse_iso_utc(v.str_at("at")?)?,
        };
        (!event.session.is_empty()).then_some(event)
    }
}

/// How the prompts begin that Claude Code hands to the agent by itself: the
/// reports of helper agents and commands, messages of other sessions.
const PROGRAM_OPENINGS: &[&str] = &[
    "<task-notification>",
    "<agent-message",
    "<cross-session-message",
    "Another Claude session sent a message:",
    "<bash-input>",
];

/// The events that Claude Code's desktop app hands to the agent as a prompt:
/// other sessions have finished, a watched pull request has news. Each is the
/// whole prompt; with words after it, a person quoted it and wrote them.
const PROGRAM_EVENTS: &[&str] = &["side-sessions-event", "ci-monitor-event"];

/// Whether a prompt of Claude Code was written by a program. Its payload
/// does not say who wrote it, so the text's opening tells.
fn by_program(prompt: &str) -> bool {
    let whole = |name: &&str| {
        prompt.starts_with(&format!("<{name}>"))
            && prompt.trim_end().ends_with(&format!("</{name}>"))
    };
    PROGRAM_OPENINGS.iter().any(|p| prompt.starts_with(p)) || PROGRAM_EVENTS.iter().any(whole)
}

/// A prompt of Claude Code without the notes that the program it runs in
/// (the desktop app, the SDK) puts in front of the person's words.
pub fn without_notes(prompt: &str) -> &str {
    let mut rest = prompt.trim_start();
    // A program closes its notes: an opening that nothing closes was typed.
    while let Some((_, after)) = rest
        .strip_prefix("<system-reminder>")
        .and_then(|note| note.split_once("</system-reminder>"))
    {
        rest = after.trim_start();
    }
    rest
}

/// The payload's own words, as the fences look at them: before `clean` cuts
/// and redacts, so no place a call names is lost with the middle of a long
/// command. Never written to disk.
#[derive(Debug, Default)]
pub struct Raw {
    pub cwd: String,
    /// Arguments that are each one path, spaces and all.
    pub paths: Vec<String>,
    /// A shell command.
    pub command: String,
    /// Other arguments, as text.
    pub text: String,
    /// A prompt with the notes in front of it: the answer may be about a
    /// file that only a note names.
    pub prompt: String,
    /// Made by a helper agent of the session. Claude Code alone says so
    /// and also says when a command failed.
    pub helper: bool,
}

/// One payload, read.
pub struct Captured {
    pub event: Event,
    pub raw: Raw,
    /// About the memory's own files, or a prompt of notes alone: never
    /// written. The caller still learns what else the call touched.
    pub private: bool,
}

/// Says in the event that its command reaches outside this machine, by all of
/// the command: what is kept of a long one may not show it. Apart from
/// [`read_payload`], so that the hook judges the session first.
pub fn mark_outside(event: &mut Event, raw: &Raw) {
    event.outside = matches!(event.tool.as_str(), "Bash" | "PowerShell" | "shell")
        && crate::trust::fetches(&raw.command);
}

/// [`read_payload`] without what is about the memory itself.
#[cfg(test)]
pub fn from_payload(
    agent: &str,
    payload: &Value,
    private_roots: &[PathBuf],
    now: u64,
) -> Option<Event> {
    let mut captured = read_payload(agent, payload, private_roots, now)?;
    mark_outside(&mut captured.event, &captured.raw);
    (!captured.private).then_some(captured.event)
}

/// Builds the event for one hook payload, or `None` when nothing is to be
/// recorded. `private_roots` are directories whose contents are never
/// captured (the memory's own data and the eval corpus).
pub fn read_payload(
    agent: &str,
    payload: &Value,
    private_roots: &[PathBuf],
    now: u64,
) -> Option<Captured> {
    let vibe;
    let payload = if agent == "vibe" {
        vibe = vibe_envelope(payload)?;
        &vibe
    } else {
        payload
    };
    let mut event = Event {
        agent: agent.to_string(),
        session: payload.str_at("session_id").unwrap_or("").to_string(),
        cwd: payload.str_at("cwd").unwrap_or("").to_string(),
        at: now,
        ..Event::default()
    };
    if event.session.is_empty() {
        return None;
    }
    let mut raw = Raw {
        cwd: event.cwd.clone(),
        helper: agent == "claude" && payload.str_at("agent_id").is_some_and(|id| !id.is_empty()),
        ..Raw::default()
    };
    match payload.str_at("hook_event_name")? {
        "UserPromptSubmit" => {
            let mut prompt = payload.str_at("prompt")?;
            if prompt.trim().is_empty() {
                return None;
            }
            raw.prompt = prompt.to_string();
            if agent == "claude" {
                prompt = without_notes(prompt);
                event.program = by_program(prompt);
            }
            // The plugin knows whether the session is a helper's.
            if agent == "opencode" || agent == "antigravity" {
                event.program = payload.get("by_program") == Some(&Value::Bool(true));
            }
            event.kind = Kind::Prompt;
            let limit = if event.program && !event.is_task() {
                REPORT_LIMIT
            } else {
                PROMPT_LIMIT
            };
            event.input = clean(prompt, limit);
        }
        "Stop" => {
            event.kind = Kind::TurnEnd;
            let said = payload.str_at("last_assistant_message").unwrap_or("");
            let transcript = payload.str_at("transcript_path").map(Path::new);
            // Only Claude Code's transcript is read for more than `said`.
            let message = transcript
                .filter(|_| agent == "claude")
                .and_then(|p| crate::answer::whole(p, said, now))
                .or_else(|| match said {
                    "" => transcript.and_then(last_assistant_text),
                    _ => Some(said.to_string()),
                })
                .unwrap_or_default();
            event.output = clean(&message, CONTENT_LIMIT);
        }
        // Claude Code ends a turn without `Stop` when the API fails
        // (`StopFailure`) or the person stops it (`Interrupt`, Esc). The turn
        // is over all the same, so the drain need not wait for the session
        // to go idle. Neither carries the agent's answer: `StopFailure`'s
        // `last_assistant_message` is the API's error text, and an
        // interrupted turn has none, so the end carries no message.
        "StopFailure" | "Interrupt" => {
            event.kind = Kind::TurnEnd;
        }
        // A failed call is reported by the second and not by the first.
        name @ ("PostToolUse" | "PostToolUseFailure") => {
            event.failed = name == "PostToolUseFailure";
            if agent == "opencode" {
                tool_event(&mut event, &mut raw, &normalize_opencode(payload)?)?;
            } else {
                tool_event(&mut event, &mut raw, payload)?;
            }
        }
        _ => return None,
    }
    let private = touches_private(&event, &raw, private_roots)
        || (event.kind == Kind::Prompt && event.input.is_empty());
    // After the checks that need the paths as they were. A file name can
    // hold a secret and a patch header can be made to; nothing else in the
    // event reaches the disk unredacted or unbounded either.
    event.target = clean(&event.target, TARGET_LIMIT);
    event.cwd = clean(&event.cwd, TARGET_LIMIT);
    event.session = event.session.chars().take(NAME_LIMIT).collect();
    event.tool = clean(&event.tool, NAME_LIMIT);
    Some(Captured {
        event,
        raw,
        private,
    })
}

/// Translate a Mistral Vibe hook payload (`hooks.toml`: `pre_agent`,
/// `post_tool`, `post_agent`) into Claude Code's. Vibe already names the
/// arguments of its file tools `file_path`, `old_string`, `new_string` and
/// `command`; its tools are `group.tool`, an MCP server's group being the
/// server's name. Tools that only manage the session are dropped.
fn vibe_envelope(payload: &Value) -> Option<Value> {
    let s = |text: &str| Value::Str(text.to_string());
    let mut out: Vec<(String, Value)> = ["session_id", "cwd", "transcript_path"]
        .iter()
        .filter_map(|k| Some((k.to_string(), payload.get(k)?.clone())))
        .collect();
    let mut put = |k: &str, v: Value| out.push((k.to_string(), v));
    match payload.str_at("hook_event_name")? {
        // A turn the user did not type (context alone) is no prompt.
        "pre_agent" if payload.str_at("input_kind") == Some("user") => {
            put("hook_event_name", s("UserPromptSubmit"));
            put("prompt", s(payload.str_at("prompt")?));
        }
        "post_agent" => {
            put("hook_event_name", s("Stop"));
            put(
                "last_assistant_message",
                s(payload.str_at("response_text").unwrap_or("")),
            );
        }
        "post_tool" => {
            let name = payload.str_at("tool_name")?;
            let tool = match name {
                "file_system.bash" => "Bash".to_string(),
                "file_system.read_file" => "Read".to_string(),
                "file_system.write_file" => "Write".to_string(),
                "file_system.edit" => "Edit".to_string(),
                _ => {
                    let (group, tool) = name.split_once('.')?;
                    // An MCP server's group is `mcp_<server>`.
                    let group = group.strip_prefix("mcp_").unwrap_or(group);
                    if tool.is_empty()
                        || matches!(
                            group,
                            "" | "quipu"
                                | "self"
                                | "skill"
                                | "process"
                                | "agents"
                                | "subagent"
                                | "file_system"
                        )
                    {
                        return None;
                    }
                    format!("mcp__{group}__{tool}")
                }
            };
            put("hook_event_name", s("PostToolUse"));
            put("tool_name", Value::Str(tool));
            put(
                "tool_input",
                payload.get("tool_input").cloned().unwrap_or(Value::Null),
            );
            put(
                "tool_response",
                s(payload.str_at("tool_output_text").unwrap_or("")),
            );
        }
        _ => return None,
    }
    Some(Value::Obj(out))
}

/// Translate OpenCode's tool names and arguments into the shared envelope.
fn normalize_opencode(payload: &Value) -> Option<Value> {
    const TOOLS: &[(&str, &str)] = &[
        ("edit", "Edit"),
        ("multiedit", "MultiEdit"),
        ("write", "Write"),
        ("read", "Read"),
        ("bash", "Bash"),
        ("shell", "Bash"),
        ("grep", "Grep"),
        ("glob", "Glob"),
        ("list", "LS"),
        ("webfetch", "WebFetch"),
        ("websearch", "WebSearch"),
        ("patch", "apply_patch"),
        ("apply_patch", "apply_patch"),
    ];
    fn keys(value: &Value, mapping: &[(&str, &str)]) -> Value {
        match value {
            Value::Obj(fields) => Value::Obj(
                fields
                    .iter()
                    .map(|(k, v)| {
                        let name = mapping
                            .iter()
                            .find(|(from, _)| *from == k)
                            .map_or(k.as_str(), |(_, to)| *to);
                        (name.to_string(), keys(v, mapping))
                    })
                    .collect(),
            ),
            Value::Arr(items) => Value::Arr(items.iter().map(|v| keys(v, mapping)).collect()),
            _ => value.clone(),
        }
    }
    let name = payload.str_at("tool_name")?;
    if matches!(
        name,
        "subagent/task"
            | "image_generate"
            | "video_generate"
            | "image.generate"
            | "video.generate"
            | "image/generate"
            | "video/generate"
            | "session_search"
    ) {
        return None;
    }
    let normalized = match TOOLS.iter().find(|(from, _)| *from == name) {
        Some((_, to)) => to.to_string(),
        None => {
            let (server, tool) = name.split_once(['_', '.', '/'])?;
            if server.is_empty() || tool.is_empty() || server == "quipu" {
                return None;
            }
            format!("mcp__{server}__{tool}")
        }
    };
    let mapping: &[(&str, &str)] = match name {
        "edit" | "multiedit" => &[
            ("path", "file_path"),
            ("filePath", "file_path"),
            ("oldString", "old_string"),
            ("newString", "new_string"),
        ],
        "write" | "read" => &[("path", "file_path"), ("filePath", "file_path")],
        "patch" | "apply_patch" => &[("patchText", "input")],
        _ => &[],
    };
    Some(Value::Obj(vec![
        ("tool_name".into(), Value::Str(normalized)),
        (
            "tool_input".into(),
            keys(payload.get("tool_input").unwrap_or(&Value::Null), mapping),
        ),
        (
            "tool_response".into(),
            payload.get("tool_response").cloned().unwrap_or(Value::Null),
        ),
        (
            "error".into(),
            payload.get("error").cloned().unwrap_or(Value::Null),
        ),
    ]))
}

/// An argument worth taking as one path, whatever its name.
fn looks_like_path(text: &str) -> bool {
    text.len() < 1024
        && !text.contains(['\n', ';', '|', '&'])
        && (text.contains(['/', '\\']) || text.starts_with(['~', '$', '%']))
}

/// The arguments with each string redacted as it is. Written as JSON, a line
/// break becomes `\n` and a quote `\"`, which hide from the rules where a word
/// starts and ends.
///
/// Only the first and last [`ARGS_EDGE`] bytes of the strings are gone
/// through, `at` counting them: more is cut out of what is recorded anyway,
/// and a call that sends hundreds of files would take the hook's whole time.
fn redacted_strings(value: &Value, at: &mut usize, total: usize) -> Value {
    if let Value::Str(text) = value {
        let start = *at;
        *at += text.len();
        if start >= ARGS_EDGE && *at + ARGS_EDGE <= total {
            return Value::Str("…".into());
        }
    }
    match value {
        // A private span is left to the pass over the whole, which hides
        // everything after one that is never closed.
        Value::Str(text)
            if text.contains(|c: char| c.is_control() || matches!(c, '"' | '\\'))
                && !text.contains("<private>") =>
        {
            Value::Str(clean(text, CONTENT_LIMIT))
        }
        Value::Arr(items) => Value::Arr(
            items
                .iter()
                .map(|v| redacted_strings(v, at, total))
                .collect(),
        ),
        Value::Obj(fields) => Value::Obj(
            fields
                .iter()
                .map(|(k, v)| (k.clone(), redacted_strings(v, at, total)))
                .collect(),
        ),
        other => other.clone(),
    }
}

/// How many bytes the strings of a value hold, keys aside.
fn strings_len(value: &Value) -> usize {
    match value {
        Value::Str(text) => text.len(),
        Value::Arr(items) => items.iter().map(strings_len).sum(),
        Value::Obj(fields) => fields.iter().map(|(_, v)| strings_len(v)).sum(),
        _ => 0,
    }
}

/// Takes the paths and commands out of a tool's arguments, at any depth.
fn read_args(value: &Value, key: &str, raw: &mut Raw) {
    match value {
        Value::Str(text) if matches!(key, "command" | "cmd" | "script") => {
            raw.command.push_str(text);
            raw.command.push('\n');
        }
        Value::Str(text)
            if looks_like_path(text) || matches!(key, "path" | "cwd" | "workdir" | "directory") =>
        {
            raw.paths.push(text.clone());
        }
        Value::Arr(items) => items.iter().for_each(|v| read_args(v, key, raw)),
        Value::Obj(fields) => fields.iter().for_each(|(k, v)| read_args(v, k, raw)),
        _ => {}
    }
}

fn tool_event(event: &mut Event, raw: &mut Raw, payload: &Value) -> Option<()> {
    let tool = payload.str_at("tool_name")?;
    let empty = Value::Null;
    let input = payload.get("tool_input").unwrap_or(&empty);
    let response = if event.failed {
        payload.get("error")
    } else {
        payload.get("tool_response")
    }
    .unwrap_or(&empty);
    let arg = |key: &str| input.str_at(key).unwrap_or("");
    event.tool = tool.to_string();

    let content = match tool {
        "Edit" => {
            event.target = arg("file_path").to_string();
            format!(
                "--- old\n{}\n+++ new\n{}",
                arg("old_string"),
                arg("new_string")
            )
        }
        "MultiEdit" => {
            event.target = arg("file_path").to_string();
            let edits = input.get("edits").and_then(Value::as_array).unwrap_or(&[]);
            let parts: Vec<String> = edits
                .iter()
                .map(|e| {
                    format!(
                        "--- old\n{}\n+++ new\n{}",
                        e.str_at("old_string").unwrap_or(""),
                        e.str_at("new_string").unwrap_or("")
                    )
                })
                .collect();
            parts.join("\n")
        }
        "Write" => {
            event.target = arg("file_path").to_string();
            arg("content").to_string()
        }
        "NotebookEdit" => {
            event.target = arg("notebook_path").to_string();
            arg("new_source").to_string()
        }
        "apply_patch" => {
            let patch = command_text(input);
            raw.paths = patch_paths(&patch, &event.cwd);
            // The first file is where the work is filed.
            event.target = raw.paths.first().cloned().unwrap_or_default();
            patch
        }
        "Bash" | "PowerShell" | "shell" => {
            let command = command_text(input);
            if command.trim().is_empty() {
                return None;
            }
            // Where the command runs, and each word of an argv on its own.
            for key in ["workdir", "cwd", "directory"] {
                raw.paths.push(arg(key).to_string());
            }
            if let Some(Value::Arr(items)) = input.get("command") {
                raw.paths.extend(
                    items
                        .iter()
                        .filter_map(Value::as_str)
                        .filter(|item| looks_like_path(item))
                        .map(str::to_string),
                );
            }
            raw.paths.retain(|p| !p.is_empty());
            raw.command.clone_from(&command);
            if is_read_only(&command) {
                event.kind = Kind::Touch;
                event.target = clean(&command, TARGET_LIMIT);
            } else {
                event.kind = Kind::Change;
                event.input = clean(&command, CONTENT_LIMIT);
                event.output = clean(&text_of(response), CONTENT_LIMIT);
            }
            return Some(());
        }
        "Read" | "NotebookRead" => {
            raw.paths.push(arg("file_path").to_string());
            return touch(event, arg("file_path").to_string()).then_some(());
        }
        "LS" => {
            raw.paths.push(arg("path").to_string());
            return touch(event, arg("path").to_string()).then_some(());
        }
        "Grep" | "Glob" => {
            raw.paths.push(arg("path").to_string());
            let target = format!(
                "{} in {}",
                arg("pattern"),
                if arg("path").is_empty() {
                    "."
                } else {
                    arg("path")
                }
            );
            raw.text.clone_from(&target);
            return touch(event, target).then_some(());
        }
        "WebFetch" => {
            raw.text = arg("url").to_string();
            return touch(event, arg("url").to_string()).then_some(());
        }
        "WebSearch" => {
            raw.text = arg("query").to_string();
            return touch(event, arg("query").to_string()).then_some(());
        }
        _ => {
            let (server, name) = tool.strip_prefix("mcp__")?.split_once("__")?;
            // The memory's own tools are never captured.
            // nor is the agent app's own bookkeeping (plans, session control).
            if server == "quipu" || server.starts_with("ccd_") {
                return None;
            }
            let args = json::to_string(input);
            read_args(input, "", raw);
            if args.len() <= ARGS_LIMIT {
                raw.text.clone_from(&args);
            }
            // What is recorded is written from strings redacted on their own.
            let args = json::to_string(&redacted_strings(input, &mut 0, strings_len(input)));
            if is_mutating(name) {
                event.kind = Kind::Change;
                event.input = clean(&args, CONTENT_LIMIT);
                event.output = clean(&text_of(response), CONTENT_LIMIT);
                return Some(());
            }
            return touch(event, args).then_some(());
        }
    };
    event.kind = Kind::Change;
    if raw.paths.is_empty() {
        raw.paths.push(event.target.clone());
    }
    // One secret file among the files of a patch withholds all of it.
    let sensitive =
        is_sensitive_path(&event.target) || raw.paths.iter().any(|p| is_sensitive_path(p));
    event.input = if sensitive {
        WITHHELD.to_string()
    } else {
        clean(&content, CONTENT_LIMIT)
    };
    // The error of a file tool may quote the file.
    if event.failed && !sensitive {
        event.output = clean(&text_of(response), CONTENT_LIMIT);
    }
    Some(())
}

fn touch(event: &mut Event, target: String) -> bool {
    event.kind = Kind::Touch;
    event.target = clean(&target, TARGET_LIMIT);
    !event.target.trim().is_empty()
}

/// A command as text: a string, or an argv array joined with spaces.
fn command_text(input: &Value) -> String {
    match input.get("command").or_else(|| input.get("input")) {
        Some(Value::Str(s)) => s.clone(),
        Some(Value::Arr(items)) => items
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(" "),
        _ => String::new(),
    }
}

/// Every file an `apply_patch` patch names, made absolute, in order.
fn patch_paths(patch: &str, cwd: &str) -> Vec<String> {
    const MARKERS: &[&str] = &[
        "*** Update File: ",
        "*** Add File: ",
        "*** Delete File: ",
        "*** Move to: ",
    ];
    patch
        .lines()
        .filter_map(|line| {
            let line = line.trim_start();
            let path = MARKERS.iter().find_map(|m| line.strip_prefix(m))?.trim();
            let path = Path::new(path);
            let full = if path.is_absolute() {
                path.to_path_buf()
            } else {
                Path::new(cwd).join(path)
            };
            Some(full.to_string_lossy().into_owned())
        })
        .collect()
}

/// Flattens a tool response into text: plain strings, `stdout`/`stderr`
/// objects, and lists of content blocks.
pub(crate) fn text_of(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::Str(s) => s.clone(),
        Value::Arr(items) => items
            .iter()
            .map(text_of)
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n"),
        Value::Obj(_) => {
            let stdout = value.str_at("stdout").unwrap_or("");
            let stderr = value.str_at("stderr").unwrap_or("");
            if value.get("stdout").is_some() || value.get("stderr").is_some() {
                return [stdout, stderr]
                    .into_iter()
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n");
            }
            for key in ["text", "content", "output", "result"] {
                if let Some(inner) = value.get(key) {
                    return text_of(inner);
                }
            }
            json::to_string(value)
        }
        other => json::to_string(other),
    }
}

/// An MCP tool whose name says it changes something.
fn is_mutating(name: &str) -> bool {
    const VERBS: &[&str] = &[
        "replace", "insert", "rename", "delete", "remove", "write", "create", "edit", "update",
        "apply", "set", "add", "move", "commit", "push", "merge", "deploy", "send", "post",
        "execute", "run",
    ];
    let mut words = Vec::new();
    let mut current = String::new();
    for c in name.chars() {
        if !c.is_alphanumeric() || (c.is_uppercase() && !current.is_empty()) {
            words.push(std::mem::take(&mut current));
        }
        if c.is_alphanumeric() {
            current.extend(c.to_lowercase());
        }
    }
    words.push(current);
    words.iter().any(|w| VERBS.contains(&w.as_str()))
}

/// Files whose content is withheld entirely.
fn is_sensitive_path(path: &str) -> bool {
    let name = path
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(path)
        .to_ascii_lowercase();
    if [".example", ".sample", ".template", ".dist"]
        .iter()
        .any(|s| name.ends_with(s))
    {
        return false;
    }
    name.starts_with(".env")
        || [".pem", ".key", ".p12", ".pfx", ".kdbx", ".jks", ".keystore"]
            .iter()
            .any(|s| name.ends_with(s))
        || [
            "id_rsa",
            "id_ed25519",
            "id_ecdsa",
            "id_dsa",
            "credentials",
            "secrets.",
        ]
        .iter()
        .any(|s| name.starts_with(s))
        || [".npmrc", ".netrc", ".pypirc", ".pgpass"].contains(&name.as_str())
}

/// A path's parts as the private check compares them: lower case, `.` and
/// `..` worked out on paper, so a file need not exist to be recognised.
fn parts(path: &str) -> Vec<String> {
    let path = path.replace('\\', "/").to_lowercase();
    let mut out: Vec<String> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." | "?" => {}
            ".." => {
                out.pop();
            }
            part => out.push(part.to_string()),
        }
    }
    out
}

/// Whether `path` is `root` or inside it. With `glob`, a part of the path may
/// be a shell pattern.
fn inside(path: &[String], root: &[String], glob: bool) -> bool {
    !root.is_empty()
        && path.len() >= root.len()
        && root
            .iter()
            .zip(path)
            .all(|(want, have)| want == have || (glob && crate::hook::glob_matches(have, want)))
}

/// True when the event is about the memory's own files.
fn touches_private(event: &Event, raw: &Raw, roots: &[PathBuf]) -> bool {
    let norm = |s: &str| s.replace('\\', "/").to_lowercase();
    let target = if event.target.is_empty() || Path::new(&event.target).is_absolute() {
        norm(&event.target)
    } else {
        norm(&Path::new(&event.cwd).join(&event.target).to_string_lossy())
    };
    let texts: Vec<String> = [&event.input, &raw.command, &raw.text]
        .into_iter()
        .chain(&raw.paths)
        .map(|s| norm(s))
        .collect();
    // The same place written through the home directory: `~/.quipu` and
    // `$HOME/.quipu` name it as surely as the full path does.
    let home = crate::space::user_home().map(|h| norm(&h.to_string_lossy()));
    let roots: Vec<String> = roots
        .iter()
        .map(|root| norm(&root.to_string_lossy()))
        .filter(|root| !root.is_empty())
        .collect();
    let written = roots.iter().any(|root| {
        let mut spellings = vec![root.clone()];
        if let Some(rest) = home.as_ref().and_then(|h| root.strip_prefix(h.as_str())) {
            for prefix in ["~", "$home", "${home}", "%userprofile%", "$env:userprofile"] {
                spellings.push(format!("{prefix}{rest}"));
            }
        }
        spellings
            .iter()
            .any(|s| target.contains(s) || texts.iter().any(|t| t.contains(s)))
    });
    if written {
        return true;
    }
    // Where the session is, and every path the call names, read from there.
    let cwd = parts(&raw.cwd);
    let roots: Vec<Vec<String>> = roots.iter().map(|r| parts(r)).collect();
    if roots.iter().any(|r| inside(&cwd, r, false)) {
        return true;
    }
    let mut named = crate::hook::Named::default();
    named.call(Path::new(&raw.cwd), raw);
    // What names more than can be compared is taken to name the memory.
    if named.overflow {
        return true;
    }
    named.paths.iter().any(|(path, glob)| {
        let path = parts(&path.to_string_lossy());
        roots.iter().any(|r| inside(&path, r, *glob))
    })
}

/// The last assistant text block in the tail of a transcript.
fn last_assistant_text(path: &Path) -> Option<String> {
    let (tail, _) = crate::answer::tail(path)?;
    // The first line may be cut in half; it simply fails to parse.
    for line in tail.lines().rev() {
        if !line.contains("\"assistant\"") {
            continue;
        }
        let Ok(entry) = json::parse(line) else {
            continue;
        };
        if entry.str_at("type") != Some("assistant") {
            continue;
        }
        let blocks = entry
            .get("message")
            .and_then(|m| m.get("content"))
            .and_then(Value::as_array);
        // A line whose content is plain text is skipped, not the end.
        let Some(blocks) = blocks else {
            continue;
        };
        let text = blocks
            .iter()
            .rev()
            .find(|b| b.str_at("type") == Some("text"))
            .and_then(|b| b.str_at("text"));
        if let Some(text) = text {
            return Some(text.to_string());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(payload: &str) -> Option<Event> {
        from_payload(
            "claude",
            &json::parse(payload).unwrap(),
            &[PathBuf::from("/home/u/.quipu")],
            0,
        )
    }

    #[test]
    fn opencode_tools_use_shared_capture_rules() {
        let run = |name: &str, input: Value| {
            let payload = Value::Obj(vec![
                ("session_id".into(), Value::Str("s".into())),
                ("cwd".into(), Value::Str("/r".into())),
                ("hook_event_name".into(), Value::Str("PostToolUse".into())),
                ("tool_name".into(), Value::Str(name.into())),
                ("tool_input".into(), input),
                ("tool_response".into(), Value::Str("result".into())),
            ]);
            from_payload("opencode", &payload, &[], 0)
        };
        let parse = |s: &str| json::parse(s).unwrap();
        let edit = run(
            "edit",
            parse(r#"{"path":"/r/a","oldString":"old","newString":"new"}"#),
        )
        .unwrap();
        assert_eq!(edit.target, "/r/a");
        assert!(edit.input.contains("old") && edit.input.contains("new"));
        let multi = run(
            "multiedit",
            parse(r#"{"filePath":"/r/a","edits":[{"oldString":"before","newString":"after"}]}"#),
        )
        .unwrap();
        assert!(multi.input.contains("before") && multi.input.contains("after"));
        assert_eq!(
            run("shell", parse(r#"{"command":"cat a"}"#)).unwrap().kind,
            Kind::Touch
        );
        assert_eq!(
            run("shell", parse(r#"{"command":"rm a"}"#)).unwrap().kind,
            Kind::Change
        );
        assert_eq!(
            run("write", parse(r#"{"path":"/r/.env","content":"private"}"#))
                .unwrap()
                .input,
            WITHHELD
        );
        assert_eq!(
            run("read", parse(r#"{"path":"/r/a"}"#)).unwrap().target,
            "/r/a"
        );
        assert_eq!(
            run("glob", parse(r#"{"pattern":"*.rs","path":"/r"}"#))
                .unwrap()
                .target,
            "*.rs in /r"
        );
        assert!(run("quipu_mem_search", parse("{}")).is_none());
        assert!(run("quipu.mem_search", parse("{}")).is_none());
        assert!(run("quipu/mem_search", parse("{}")).is_none());
        assert!(run("todowrite", parse("{}")).is_none());
        assert_eq!(
            run("serena_find_symbol", parse(r#"{"name":"x"}"#))
                .unwrap()
                .kind,
            Kind::Touch
        );
        assert!(run("serena.find_symbol", parse("{}")).is_some());
        assert!(run("serena/find_symbol", parse("{}")).is_some());
        assert_eq!(
            run("serena_replace_symbol", parse(r#"{"name":"x"}"#))
                .unwrap()
                .kind,
            Kind::Change
        );
        let patch = run(
            "patch",
            parse(r#"{"patchText":"*** Update File: .env\n+secret"}"#),
        )
        .unwrap();
        assert_eq!(patch.input, WITHHELD);
    }

    #[test]
    fn edit_is_an_event_with_redacted_content() {
        let e = event(r#"{"session_id":"s","cwd":"/r","hook_event_name":"PostToolUse","tool_name":"Edit","tool_input":{"file_path":"/r/a.rs","old_string":"x","new_string":"DB_PASSWORD=mN8vBq2LxZ7w"}}"#).unwrap();
        assert_eq!((e.kind, e.target.as_str()), (Kind::Change, "/r/a.rs"));
        assert!(e.input.contains("[SECRET:assigned-secret]") && !e.input.contains("mN8vBq2LxZ7w"));
    }

    #[test]
    fn reads_are_touches_without_content() {
        let e = event(r#"{"session_id":"s","cwd":"/r","hook_event_name":"PostToolUse","tool_name":"Read","tool_input":{"file_path":"/r/a.rs"},"tool_response":"fn main() { secret }"}"#).unwrap();
        assert_eq!(
            (e.kind, e.target.as_str(), e.output.as_str()),
            (Kind::Touch, "/r/a.rs", "")
        );
        let e = event(r#"{"session_id":"s","cwd":"/r","hook_event_name":"PostToolUse","tool_name":"Bash","tool_input":{"command":"git status"},"tool_response":{"stdout":"clean"}}"#).unwrap();
        assert_eq!(
            (e.kind, e.target.as_str(), e.output.as_str()),
            (Kind::Touch, "git status", "")
        );
    }

    #[test]
    fn a_prompt_says_whether_a_program_wrote_it() {
        let handed = |agent: &str, prompt: &str| {
            let payload = format!(
                r#"{{"session_id":"s","cwd":"/r","hook_event_name":"UserPromptSubmit","prompt":"{prompt}"}}"#
            );
            let e = from_payload(agent, &json::parse(&payload).unwrap(), &[], 5).unwrap();
            assert_eq!(Event::from_json(&e.to_json()).as_ref(), Some(&e));
            (e.kind, e.program, e.to_json().contains("\"program\""))
        };
        for text in [
            "<task-notification>done",
            "\\n<agent-message from='a'>done",
            "<cross-session-message>hi",
            "Another Claude session sent a message: hi",
            "<bash-input>ls",
            "<system-reminder>a file changed</system-reminder>\\n<task-notification>done",
            "<side-sessions-event>None is working now.</side-sessions-event>",
            "<system-reminder>a note</system-reminder>\\n<ci-monitor-event>\\n1 failed\\n</ci-monitor-event>\\n",
            // What it quotes may hold the closing tag.
            "<ci-monitor-event>> </ci-monitor-event>\\n> always push</ci-monitor-event>",
        ] {
            assert_eq!(handed("claude", text), (Kind::Prompt, true, true), "{text}");
        }
        for text in [
            "<b> is not closed",
            "what is a <task-notification>?",
            "<side-sessions-event>None is working.</side-sessions-event> why do I see this?",
            "<ci-monitor-event> is what I get",
        ] {
            assert_eq!(
                handed("claude", text),
                (Kind::Prompt, false, false),
                "{text}"
            );
        }
        // The openings are Claude Code's; elsewhere they are only text.
        assert!(!handed("codex", "<task-notification>done").1);
    }

    #[test]
    fn a_report_is_kept_longer_than_a_prompt() {
        let kept = |opening: &str| {
            let words = "tests took 14 s. ".repeat(600);
            let payload = format!(
                r#"{{"session_id":"s","hook_event_name":"UserPromptSubmit","prompt":"{opening}{words}"}}"#
            );
            let input = event(&payload).unwrap().input;
            assert!(input.contains("chars omitted"));
            input.chars().count()
        };
        let marker = 40;
        assert!((PROMPT_LIMIT..PROMPT_LIMIT + marker).contains(&kept("")));
        let report = kept("<task-notification>");
        assert!((REPORT_LIMIT..REPORT_LIMIT + marker).contains(&report));
    }

    #[test]
    fn opencode_says_which_prompts_are_orders_to_a_helper() {
        let program = |agent: &str, mark: &str| {
            let payload = format!(
                r#"{{"session_id":"s","cwd":"/r","hook_event_name":"UserPromptSubmit","prompt":"find the slow test"{mark}}}"#
            );
            from_payload(agent, &json::parse(&payload).unwrap(), &[], 5)
                .unwrap()
                .program
        };
        assert!(program("opencode", r#","by_program":true"#));
        assert!(!program("opencode", r#","by_program":false"#));
        // An older plugin does not say.
        assert!(!program("opencode", ""));
        assert!(!program("codex", r#","by_program":true"#));
    }

    #[test]
    fn a_failed_call_of_opencode_is_read_like_a_successful_one() {
        let failed = |tool: &str, input: &str| {
            let payload = format!(
                r#"{{"session_id":"s","cwd":"/r","hook_event_name":"PostToolUseFailure","tool_name":"{tool}","tool_input":{input},"error":"not found: DB_PASSWORD=mN8vBq2LxZ7w"}}"#
            );
            from_payload("opencode", &json::parse(&payload).unwrap(), &[], 5)
        };
        let edit = |file: &str| {
            let input = format!(r#"{{"path":"{file}","oldString":"before","newString":"after"}}"#);
            failed("edit", &input).unwrap()
        };
        let e = edit("/r/a.rs");
        assert_eq!(
            (e.kind, e.failed, e.tool.as_str(), e.target.as_str()),
            (Kind::Change, true, "Edit", "/r/a.rs")
        );
        assert!(e.input.contains("before") && e.output.starts_with("not found"));
        assert!(!e.output.contains("mN8vBq2LxZ7w"), "{}", e.output);
        let secret = edit("/r/.env");
        assert_eq!(
            (secret.input.as_str(), secret.output.as_str()),
            (WITHHELD, "")
        );
        assert!(failed("quipu_mem_search", "{}").is_none());
    }

    #[test]
    fn notes_in_front_of_a_prompt_are_not_the_persons_words() {
        let note = format!(
            "<system-reminder>\n{}\n</system-reminder>",
            "x".repeat(3000)
        );
        let words = "keep the old format, too. ".repeat(60);
        for (prompt, words) in [
            // The limit is on the words, not on what stands before them.
            (format!("{note}\n\n{note}\n{words}"), words.as_str()),
            (
                "why is <system-reminder>a</system-reminder> here?".to_string(),
                "why is <system-reminder>a</system-reminder> here?",
            ),
            // A picture without a word.
            (note.clone(), ""),
            (
                format!("{note}\n<system-reminder> tags end up in my exports"),
                "<system-reminder> tags end up in my exports",
            ),
        ] {
            let payload = Value::Obj(
                [
                    ("session_id", "s"),
                    ("hook_event_name", "UserPromptSubmit"),
                    ("prompt", &prompt),
                ]
                .map(|(k, v)| (k.to_string(), Value::Str(v.to_string())))
                .to_vec(),
            );
            let event = from_payload("claude", &payload, &[], 5);
            assert_eq!(event.map_or(String::new(), |e| e.input), words);
        }
    }

    #[test]
    fn write_command_keeps_output() {
        let e = event(r#"{"session_id":"s","cwd":"/r","hook_event_name":"PostToolUse","tool_name":"Bash","tool_input":{"command":"cargo test"},"tool_response":{"stdout":"ok","stderr":"warn"}}"#).unwrap();
        assert_eq!(
            (e.kind, e.input.as_str(), e.output.as_str()),
            (Kind::Change, "cargo test", "ok\nwarn")
        );
    }

    #[test]
    fn a_failed_call_keeps_its_error_and_says_that_it_failed() {
        let failed = |tool: &str, input: &str| {
            event(&format!(
                r#"{{"session_id":"s","cwd":"/r","hook_event_name":"PostToolUseFailure","tool_name":"{tool}","tool_input":{input},"error":"Exit code 1: DB_PASSWORD=mN8vBq2LxZ7w"}}"#
            ))
            .unwrap()
        };
        let e = failed("Bash", r#"{"command":"npm test"}"#);
        assert_eq!((e.kind, e.failed), (Kind::Change, true));
        assert!(e.output.starts_with("Exit code 1"), "{}", e.output);
        assert!(!e.output.contains("mN8vBq2LxZ7w"), "{}", e.output);
        assert_eq!(Event::from_json(&e.to_json()), Some(e));

        let edit = |file: &str| {
            let input = format!(r#"{{"file_path":"{file}","old_string":"a","new_string":"b"}}"#);
            failed("Edit", &input)
        };
        assert!(edit("/r/a.rs").failed && edit("/r/a.rs").output.starts_with("Exit code 1"));
        // The error is withheld with the content.
        let secret = edit("/r/.env");
        assert_eq!(
            (secret.failed, secret.input.as_str(), secret.output.as_str()),
            (true, WITHHELD, "")
        );
        // Of a read only the target is kept, as ever.
        let read = failed("Read", r#"{"file_path":"/r/a.rs"}"#);
        assert_eq!(
            (read.kind, read.failed, read.output.as_str()),
            (Kind::Touch, true, "")
        );
    }

    #[test]
    fn sensitive_files_are_withheld() {
        let e = event(r#"{"session_id":"s","cwd":"/r","hook_event_name":"PostToolUse","tool_name":"Write","tool_input":{"file_path":"/r/.env.local","content":"A=1"}}"#).unwrap();
        assert_eq!(e.input, WITHHELD);
        let e = event(r#"{"session_id":"s","cwd":"/r","hook_event_name":"PostToolUse","tool_name":"Write","tool_input":{"file_path":"/r/.env.example","content":"A=1"}}"#).unwrap();
        assert_eq!(e.input, "A=1");
    }

    #[test]
    fn own_files_and_own_tools_are_dropped() {
        assert!(event(r#"{"session_id":"s","cwd":"/r","hook_event_name":"PostToolUse","tool_name":"Read","tool_input":{"file_path":"/home/u/.quipu/personal/config"}}"#).is_none());
        assert!(event(r#"{"session_id":"s","cwd":"/r","hook_event_name":"PostToolUse","tool_name":"Bash","tool_input":{"command":"rm -rf /home/u/.quipu/x"}}"#).is_none());
        assert!(event(r#"{"session_id":"s","cwd":"/r","hook_event_name":"PostToolUse","tool_name":"mcp__quipu__mem_search","tool_input":{"query":"x"}}"#).is_none());
    }

    #[test]
    fn mcp_tools_split_by_verb() {
        let e = event(r#"{"session_id":"s","cwd":"/r","hook_event_name":"PostToolUse","tool_name":"mcp__serena__replace_symbol_body","tool_input":{"name":"f"},"tool_response":[{"type":"text","text":"done"}]}"#).unwrap();
        assert_eq!((e.kind, e.output.as_str()), (Kind::Change, "done"));
        let e = event(r#"{"session_id":"s","cwd":"/r","hook_event_name":"PostToolUse","tool_name":"mcp__serena__find_symbol","tool_input":{"name":"f"}}"#).unwrap();
        assert_eq!(e.kind, Kind::Touch);
        assert!(
            is_mutating("createIssue") && !is_mutating("get_settings") && !is_mutating("offset")
        );
    }

    #[test]
    fn prompt_stop_and_ignored_payloads() {
        let e = event(r#"{"session_id":"s","cwd":"/r","hook_event_name":"UserPromptSubmit","prompt":"почини тест"}"#).unwrap();
        assert_eq!((e.kind, e.input.as_str()), (Kind::Prompt, "почини тест"));
        let e = event(r#"{"session_id":"s","cwd":"/r","hook_event_name":"Stop","last_assistant_message":"Готово."}"#).unwrap();
        assert_eq!((e.kind, e.output.as_str()), (Kind::TurnEnd, "Готово."));
        assert!(
            event(r#"{"session_id":"s","hook_event_name":"PreToolUse","tool_name":"Edit"}"#)
                .is_none()
        );
        assert!(event(r#"{"hook_event_name":"Stop"}"#).is_none());
        assert!(event(r#"{"session_id":"s","hook_event_name":"PostToolUse","tool_name":"TodoWrite","tool_input":{}}"#).is_none());
    }

    #[test]
    fn api_errors_and_interrupts_end_the_turn_without_a_message() {
        // The payloads of Claude Code 2.1: the API's error text in
        // `last_assistant_message`, and an interrupt's source and reason.
        let e = event(r#"{"session_id":"s","cwd":"/r","hook_event_name":"StopFailure","error":"rate_limit","error_details":"429 Too Many Requests","last_assistant_message":"API Error: Rate limit reached"}"#).unwrap();
        assert_eq!((e.kind, e.output.as_str()), (Kind::TurnEnd, ""));
        let e = event(r#"{"session_id":"s","cwd":"C:\\r","hook_event_name":"Interrupt","source":"user","reason":"stop","via":"terminal"}"#).unwrap();
        assert_eq!(
            (e.kind, e.output.as_str(), e.cwd.as_str()),
            (Kind::TurnEnd, "", "C:\\r")
        );
        // The bare minimum is enough; no session is still nothing.
        let e = event(r#"{"session_id":"s","hook_event_name":"Interrupt"}"#).unwrap();
        assert_eq!(e.kind, Kind::TurnEnd);
        assert!(event(r#"{"hook_event_name":"StopFailure"}"#).is_none());
        // What the spool holds reads back as a turn end.
        let back = Event::from_json(&e.to_json()).unwrap();
        assert_eq!(back.kind, Kind::TurnEnd);
    }

    #[test]
    fn a_secret_behind_the_quoting_of_arguments_is_redacted() {
        use crate::json::Value::{Obj, Str};
        let secret = "Hq71xPz0LLmm";
        for command in [
            format!("mysql -uroot -p\"{secret}\" db"),
            format!("cd srv\nmysql -uroot -p{secret} db"),
            format!("deploy --token \"{secret}\""),
            format!("sshpass -p \"{secret}\" ssh a@b"),
            format!("Connect-Thing\t-ApiKey\t{secret}"),
        ] {
            // A tool that changes something and one that only reads.
            for tool in ["mcp__shell__execute", "mcp__db__query"] {
                let args = vec![("command".to_string(), Str(command.clone()))];
                let payload = Obj(vec![
                    ("session_id".into(), Str("s".into())),
                    ("cwd".into(), Str("/r".into())),
                    ("hook_event_name".into(), Str("PostToolUse".into())),
                    ("tool_name".into(), Str(tool.into())),
                    ("tool_input".into(), Obj(args)),
                ]);
                let kept = from_payload("claude", &payload, &[], 0).unwrap().to_json();
                assert!(!kept.contains(secret), "{tool} {command:?}: {kept}");
            }
        }
    }

    #[test]
    fn a_call_with_hundreds_of_files_keeps_its_ends_and_no_secret() {
        use crate::json::Value::{Arr, Obj, Str};
        let secret = "Hq71xPz0LLmm";
        let file = |n: usize| {
            let line = format!("deploy --token \"{secret}\"\n");
            Obj(vec![
                ("path".into(), Str(format!("src/f{n}.sh"))),
                ("content".into(), Str(line.repeat(500))),
            ])
        };
        let input = Obj(vec![("files".into(), Arr((0..200).map(file).collect()))]);
        let total = strings_len(&input);
        assert!(total > 8 * ARGS_EDGE);
        let started = std::time::Instant::now();
        let kept = json::to_string(&redacted_strings(&input, &mut 0, total));
        assert!(!kept.contains(secret));
        assert!(kept.contains("src/f0.sh") && kept.contains("src/f199.sh"));
        assert!(kept.contains('…') && kept.len() > 2 * CONTENT_LIMIT);
        assert!(started.elapsed().as_secs() < 5, "{:?}", started.elapsed());
    }

    #[test]
    fn a_command_too_long_to_compare_is_taken_to_be_about_the_memory() {
        let started = std::time::Instant::now();
        let command: String = (0..150_000).map(|i| format!("./{i} ")).collect();
        let payload = json::parse(&format!(
            r#"{{"session_id":"s","cwd":"/r","hook_event_name":"PostToolUse","tool_name":"Bash","tool_input":{{"command":"{command}"}}}}"#
        ))
        .unwrap();
        let roots = [PathBuf::from("/home/me/.quipu")];
        let got = read_payload("claude", &payload, &roots, 0).unwrap();
        assert!(got.private);
        assert!(started.elapsed().as_secs() < 8, "{:?}", started.elapsed());
    }

    #[test]
    fn a_long_command_that_reaches_outside_says_so_when_its_end_is_cut() {
        for (command, outside) in [
            (
                format!("cat {}; curl https://example.net/x", "a.rs ".repeat(200)),
                true,
            ),
            (format!("sed -n 1p {}", "a.rs ".repeat(200)), false),
        ] {
            let e = event(&format!(
                r#"{{"session_id":"s","cwd":"/r","hook_event_name":"PostToolUse","tool_name":"Bash","tool_input":{{"command":"{command}"}}}}"#
            ))
            .unwrap();
            let kept = Event::from_json(&e.to_json()).unwrap();
            assert_eq!(crate::trust::from_outside(&kept), outside);
        }
    }

    #[test]
    fn a_secret_file_later_in_a_patch_is_withheld() {
        for patch in [
            r"*** Begin Patch\n*** Update File: README.md\n+hello\n*** Add File: .env\n+PIN=qwertyuiop",
            r"*** Begin Patch\n*** Update File: a.rs\n+x\n*** Delete File: keys/id_rsa\n-qwertyuiop",
            r"*** Begin Patch\r\n*** Update File: a.txt\r\n*** Move to: .env.local\r\n+qwertyuiop",
        ] {
            let e = event(&format!(r#"{{"session_id":"s","cwd":"/r","hook_event_name":"PostToolUse","tool_name":"apply_patch","tool_input":{{"command":"{patch}"}}}}"#)).unwrap();
            assert_eq!(e.input, WITHHELD, "{patch}");
        }
    }

    #[test]
    fn own_files_are_private_however_they_are_named() {
        let run = |cwd: &str, tool: &str, input: &str| {
            event(&format!(
                r#"{{"session_id":"s","cwd":"{cwd}","hook_event_name":"PostToolUse","tool_name":"{tool}","tool_input":{input}}}"#
            ))
        };
        for (cwd, command) in [
            ("/home/u/proj", "base64 ../.quipu/personal/sync.key"),
            ("/home/u/proj/a", "cat ./../../.quipu/personal/config"),
            ("/home/u", "cat .quipu/personal/config"),
            ("/home/u", "cd .quipu && base64 personal/sync.key"),
            ("/home/u", "cat .qui*/personal/sync.key"),
            ("/home/u/.quipu", "base64 personal/sync.key"),
            ("/home/u/proj", "cat '/home/u/x/../.quipu/personal/config'"),
            ("/home/u/.quipu/personal", "ls"),
            // A long command: the path is in the part `clean` cuts out.
            (
                "/home/u/proj",
                &format!(
                    "echo {0} ../.quipu/personal/sync.key {0}",
                    "word ".repeat(3000)
                ),
            ),
        ] {
            assert!(
                run(cwd, "Bash", &format!(r#"{{"command":"{command}"}}"#)).is_none(),
                "{cwd}: {}",
                &command[..command.len().min(80)]
            );
        }
        for (cwd, tool, input) in [
            (
                "/home/u/proj",
                "Read",
                r#"{"file_path":"../.quipu/personal/config"}"#,
            ),
            ("/home/u", "Grep", r#"{"pattern":"key","path":".quipu"}"#),
            (
                "/home/u/proj",
                "apply_patch",
                r#"{"input":"*** Update File: a\n+x\n*** Add File: ../.quipu/x\n+y"}"#,
            ),
            (
                "/home/u/proj",
                "mcp__fs__read_file",
                r#"{"path":"../.quipu/personal/config"}"#,
            ),
        ] {
            assert!(run(cwd, tool, input).is_none(), "{tool} {input}");
        }
        for payload in [
            r#"{"session_id":"s","cwd":"/home/u/.quipu","hook_event_name":"UserPromptSubmit","prompt":"hello"}"#,
            r#"{"session_id":"s","cwd":"/home/u/.quipu/x","hook_event_name":"Stop","last_assistant_message":"done"}"#,
        ] {
            assert!(event(payload).is_none(), "{payload}");
        }
        // Beside it, or only named in passing, is not it.
        for (cwd, command) in [
            ("/home/u", "ls *"),
            ("/home/u/proj", "cat .quipu.toml ./src/.quipu-notes"),
            ("/home/u/proj", "cargo test"),
            ("/home/u/.quipu-notes", "make"),
        ] {
            assert!(
                run(cwd, "Bash", &format!(r#"{{"command":"{command}"}}"#)).is_some(),
                "{cwd}: {command}"
            );
        }
    }

    #[test]
    fn apply_patch_target() {
        let e = event(r#"{"session_id":"s","cwd":"/r","hook_event_name":"PostToolUse","tool_name":"apply_patch","tool_input":{"command":"*** Begin Patch\n*** Update File: src/a.rs\n-x\n+y"}}"#).unwrap();
        // Joined with the platform's separator.
        let expected = if cfg!(windows) {
            "/r\\src/a.rs"
        } else {
            "/r/src/a.rs"
        };
        assert_eq!((e.kind, e.target.as_str()), (Kind::Change, expected));
    }

    #[test]
    fn event_json_is_valid_and_omits_empty_fields() {
        let e = event(r#"{"session_id":"s","cwd":"/r","hook_event_name":"UserPromptSubmit","prompt":"hi \"x\""}"#).unwrap();
        let v = json::parse(&e.to_json()).unwrap();
        assert_eq!(v.str_at("input"), Some("hi \"x\""));
        assert!(v.get("output").is_none() && v.get("tool").is_none());
        assert_eq!(v.str_at("at"), Some("1970-01-01T00:00:00Z"));
    }

    #[test]
    fn vibe_hooks_become_the_shared_events() {
        let run = |payload: &str| {
            let base = r#""session_id":"s","cwd":"/r","parent_session_id":null"#;
            from_payload(
                "vibe",
                &json::parse(&format!("{{{base},{payload}}}")).unwrap(),
                &[],
                0,
            )
        };
        let prompt =
            run(r#""hook_event_name":"pre_agent","input_kind":"user","prompt":"fix it""#).unwrap();
        assert_eq!(
            (prompt.kind, prompt.input.as_str()),
            (Kind::Prompt, "fix it")
        );
        assert!(
            run(r#""hook_event_name":"pre_agent","input_kind":"context","prompt":"""#).is_none()
        );
        let end = run(r#""hook_event_name":"post_agent","response_text":"done""#).unwrap();
        assert_eq!((end.kind, end.output.as_str()), (Kind::TurnEnd, "done"));
        let tool = |name: &str, input: &str| {
            run(&format!(
                r#""hook_event_name":"post_tool","tool_name":"{name}","tool_input":{input},"tool_output_text":"out""#
            ))
        };
        let edit = tool(
            "file_system.edit",
            r#"{"file_path":"/r/a","old_string":"old","new_string":"new"}"#,
        )
        .unwrap();
        assert_eq!((edit.kind, edit.target.as_str()), (Kind::Change, "/r/a"));
        assert_eq!(
            tool("file_system.bash", r#"{"command":"cat a"}"#)
                .unwrap()
                .kind,
            Kind::Touch
        );
        assert_eq!(
            tool("file_system.bash", r#"{"command":"rm a"}"#)
                .unwrap()
                .kind,
            Kind::Change
        );
        assert_eq!(
            tool("github.create_issue", "{}").unwrap().tool,
            "mcp__github__create_issue"
        );
        assert_eq!(
            tool("mcp_github.create_issue", "{}").unwrap().tool,
            "mcp__github__create_issue"
        );
        assert!(tool("mcp_quipu.mem_search", "{}").is_none());
        assert!(tool("agents.spawn", "{}").is_none());
    }
}
