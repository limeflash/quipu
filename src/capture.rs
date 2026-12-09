//! Turns a hook payload into an event (docs/DESIGN.md §2.1).
//!
//! Four kinds: `event` (a change, with content), `touch` (something was only
//! looked at: the target, never the content), `prompt`, `turn_end`.
//! Everything kept goes through `clean` first, so secrets never reach disk.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use crate::clean::clean;
use crate::json::{self, Value};
use crate::readonly::is_read_only;

const CONTENT_LIMIT: usize = 4096;
const TARGET_LIMIT: usize = 300;
/// A session id or a tool name.
const NAME_LIMIT: usize = 128;
const PROMPT_LIMIT: usize = 2048;
const TRANSCRIPT_TAIL: u64 = 512 * 1024;
const WITHHELD: &str = "[content withheld: sensitive path]";

/// The names are the words in a spool file.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub enum Kind {
    /// A tool call that changed something.
    #[default]
    Change,
    /// A tool call that only read: its target is kept, its content is not.
    Touch,
    /// What the user wrote.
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
        members.push(("at".to_string(), Value::Str(crate::time::iso_utc(self.at))));
        json::to_string(&Value::Obj(members))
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
            at: crate::time::parse_iso_utc(v.str_at("at")?)?,
        };
        (!event.session.is_empty()).then_some(event)
    }
}

/// Builds the event for one hook payload, or `None` when nothing is to be
/// recorded. `private_roots` are directories whose contents are never
/// captured (the memory's own data and the eval corpus).
pub fn from_payload(
    agent: &str,
    payload: &Value,
    private_roots: &[PathBuf],
    now: u64,
) -> Option<Event> {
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
    match payload.str_at("hook_event_name")? {
        "UserPromptSubmit" => {
            let prompt = payload.str_at("prompt")?;
            if prompt.trim().is_empty() {
                return None;
            }
            event.kind = Kind::Prompt;
            event.input = clean(prompt, PROMPT_LIMIT);
        }
        "Stop" => {
            event.kind = Kind::TurnEnd;
            let message = match payload.str_at("last_assistant_message") {
                Some(text) if !text.is_empty() => text.to_string(),
                _ => payload
                    .str_at("transcript_path")
                    .and_then(|p| last_assistant_text(Path::new(p)))
                    .unwrap_or_default(),
            };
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
        "PostToolUse" => {
            if agent == "opencode" {
                tool_event(&mut event, &normalize_opencode(payload)?)?;
            } else {
                tool_event(&mut event, payload)?;
            }
        }
        _ => return None,
    }
    if touches_private(&event, private_roots) {
        return None;
    }
    // After the checks that need the paths as they were. A file name can
    // hold a secret and a patch header can be made to; nothing else in the
    // event reaches the disk unredacted or unbounded either.
    event.target = clean(&event.target, TARGET_LIMIT);
    event.cwd = clean(&event.cwd, TARGET_LIMIT);
    event.session = event.session.chars().take(NAME_LIMIT).collect();
    event.tool = clean(&event.tool, NAME_LIMIT);
    Some(event)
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
    ]))
}

fn tool_event(event: &mut Event, payload: &Value) -> Option<()> {
    let tool = payload.str_at("tool_name")?;
    let empty = Value::Null;
    let input = payload.get("tool_input").unwrap_or(&empty);
    let response = payload.get("tool_response").unwrap_or(&empty);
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
            event.target = patch_target(&patch, &event.cwd);
            patch
        }
        "Bash" | "PowerShell" | "shell" => {
            let command = command_text(input);
            if command.trim().is_empty() {
                return None;
            }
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
        "Read" | "NotebookRead" => return touch(event, arg("file_path").to_string()).then_some(()),
        "LS" => return touch(event, arg("path").to_string()).then_some(()),
        "Grep" | "Glob" => {
            let target = format!(
                "{} in {}",
                arg("pattern"),
                if arg("path").is_empty() {
                    "."
                } else {
                    arg("path")
                }
            );
            return touch(event, target).then_some(());
        }
        "WebFetch" => return touch(event, arg("url").to_string()).then_some(()),
        "WebSearch" => return touch(event, arg("query").to_string()).then_some(()),
        _ => {
            let (server, name) = tool.strip_prefix("mcp__")?.split_once("__")?;
            // The memory's own tools are never captured.
            // nor is the agent app's own bookkeeping (plans, session control).
            if server == "quipu" || server.starts_with("ccd_") {
                return None;
            }
            let args = json::to_string(input);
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
    event.input = if is_sensitive_path(&event.target) {
        WITHHELD.to_string()
    } else {
        clean(&content, CONTENT_LIMIT)
    };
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

/// The first file named by an `apply_patch` patch, made absolute.
fn patch_target(patch: &str, cwd: &str) -> String {
    for line in patch.lines() {
        for marker in ["*** Update File: ", "*** Add File: ", "*** Delete File: "] {
            if let Some(path) = line.strip_prefix(marker) {
                let path = Path::new(path.trim());
                let full = if path.is_absolute() {
                    path.to_path_buf()
                } else {
                    Path::new(cwd).join(path)
                };
                return full.to_string_lossy().into_owned();
            }
        }
    }
    String::new()
}

/// Flattens a tool response into text: plain strings, `stdout`/`stderr`
/// objects, and lists of content blocks.
fn text_of(value: &Value) -> String {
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

/// True when the event is about the memory's own files.
fn touches_private(event: &Event, roots: &[PathBuf]) -> bool {
    let norm = |s: &str| s.replace('\\', "/").to_lowercase();
    let target = if event.target.is_empty() || Path::new(&event.target).is_absolute() {
        norm(&event.target)
    } else {
        norm(&Path::new(&event.cwd).join(&event.target).to_string_lossy())
    };
    let input = norm(&event.input);
    // The same place written through the home directory: `~/.quipu` and
    // `$HOME/.quipu` name it as surely as the full path does.
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(|h| norm(&h.to_string_lossy()));
    roots.iter().any(|root| {
        let root = norm(&root.to_string_lossy());
        if root.is_empty() {
            return false;
        }
        let mut spellings = vec![root.clone()];
        if let Some(rest) = home.as_ref().and_then(|h| root.strip_prefix(h.as_str())) {
            for prefix in ["~", "$home", "${home}", "%userprofile%", "$env:userprofile"] {
                spellings.push(format!("{prefix}{rest}"));
            }
        }
        spellings
            .iter()
            .any(|s| target.contains(s) || input.contains(s))
    })
}

/// The last assistant text block in the tail of a transcript.
fn last_assistant_text(path: &Path) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    file.seek(SeekFrom::Start(len.saturating_sub(TRANSCRIPT_TAIL)))
        .ok()?;
    let mut tail = Vec::new();
    file.take(TRANSCRIPT_TAIL).read_to_end(&mut tail).ok()?;
    let tail = String::from_utf8_lossy(&tail);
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
    fn write_command_keeps_output() {
        let e = event(r#"{"session_id":"s","cwd":"/r","hook_event_name":"PostToolUse","tool_name":"Bash","tool_input":{"command":"cargo test"},"tool_response":{"stdout":"ok","stderr":"warn"}}"#).unwrap();
        assert_eq!(
            (e.kind, e.input.as_str(), e.output.as_str()),
            (Kind::Change, "cargo test", "ok\nwarn")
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
