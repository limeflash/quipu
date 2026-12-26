//! Google Antigravity's hooks, as its documentation gives them
//! (docs/antigravity.md): its payload put into the shared envelope, what each
//! hook must print, and the one thing it needs remembered, since it has no
//! event for a prompt.

use std::path::{Path, PathBuf};

use crate::capture::Event;
use crate::json::{self, Value};

fn s(text: &str) -> Value {
    Value::Str(text.to_string())
}

/// Where and in which session. A helper counts into its top conversation, so
/// a refused repository closes both. `None` when no directory is named: the
/// fence cannot be asked about such a call.
fn place(payload: &Value) -> Option<Vec<(String, Value)>> {
    let session = payload
        .str_at("rootConversationId")
        .filter(|id| !id.is_empty())
        .or_else(|| payload.str_at("conversationId"))?;
    let cwd = payload
        .str_at("cwd")
        .filter(|dir| !dir.is_empty())
        .or_else(|| {
            let workspaces = payload.get("workspacePaths")?.as_array()?;
            workspaces.first()?.as_str()
        })?;
    Some(vec![
        ("session_id".into(), s(session)),
        ("cwd".into(), s(cwd)),
    ])
}

fn is_helper(payload: &Value) -> bool {
    let root = payload.str_at("rootConversationId").unwrap_or("");
    !root.is_empty() && payload.str_at("conversationId") != Some(root)
}

/// What the session-start block is asked with.
pub fn context_payload(payload: &Value) -> Option<Value> {
    place(payload).map(Value::Obj)
}

/// The capture payload as the other agents write it, or `None` for what is
/// not kept. `transcriptPath` is left out on purpose: its lines are not
/// documented, so no answer is read from it.
pub fn envelope(payload: &Value) -> Option<Value> {
    let mut out = place(payload)?;
    let mut put = |key: &str, value: Value| out.push((key.to_string(), value));
    match payload.str_at("hookEventName")? {
        "PreInvocation" => {
            put("hook_event_name", s("UserPromptSubmit"));
            put("prompt", s(payload.str_at("lastUserInput")?));
            put("by_program", Value::Bool(is_helper(payload)));
            let first = matches!(payload.get("invocationNum"), Some(Value::Num(n)) if *n == 0.0);
            put(FIRST_CALL, Value::Bool(first));
            // Its own, not the root's: a helper's prompt in between must not
            // make the top conversation's look new.
            let conversation = payload.str_at("conversationId");
            put(CONVERSATION, s(conversation.unwrap_or("")));
        }
        "Stop" if !is_helper(payload) => put("hook_event_name", s("Stop")),
        "PostToolUse" => {
            let call = payload.get("toolCall")?;
            let name = call.str_at("name")?;
            let empty = Value::Null;
            let args = call.get("args").unwrap_or(&empty);
            let arg = |key: &str| s(args.str_at(key).unwrap_or(""));
            let object = |fields: Vec<(&str, Value)>| {
                Value::Obj(fields.into_iter().map(|(k, v)| (k.into(), v)).collect())
            };
            let (tool, input) = match name {
                "run_command" => ("Bash".into(), object(vec![("command", arg("CommandLine"))])),
                "write_file" => (
                    "Write".into(),
                    object(vec![
                        ("file_path", arg("Path")),
                        ("content", arg("Content")),
                    ]),
                ),
                "edit_file" => (
                    "Edit".into(),
                    object(vec![
                        ("file_path", arg("Path")),
                        ("old_string", arg("Target")),
                        ("new_string", arg("Replacement")),
                    ]),
                ),
                // Their arguments are not documented: handed over whole, so
                // that every path in them meets the fence.
                "read_file" | "search_web" | "call_mcp_tool" | "list_resources"
                | "read_resource" => (format!("mcp__antigravity__{name}"), args.clone()),
                _ => {
                    let (server, tool) = name.strip_prefix("mcp_")?.split_once('_')?;
                    (format!("mcp__{server}__{tool}"), args.clone())
                }
            };
            let error = payload.str_at("error").unwrap_or("");
            let result = payload.str_at("result").unwrap_or("");
            if error.is_empty() {
                put("hook_event_name", s("PostToolUse"));
                put("tool_response", s(result));
            } else {
                put("hook_event_name", s("PostToolUseFailure"));
                put("error", s(format!("{error}\n{result}").trim_end()));
            }
            put("tool_name", Value::Str(tool));
            put("tool_input", input);
        }
        _ => return None,
    }
    Some(Value::Obj(out))
}

/// Set on a prompt's envelope: the conversation it was typed in.
const CONVERSATION: &str = "antigravity_conversation";

/// Set on a prompt's envelope when the model has not yet been called for it.
pub const FIRST_CALL: &str = "antigravity_first_call";

const STATE_DIR: &str = "state/antigravity";

fn last_prompt(space_dir: &Path, session: &str) -> PathBuf {
    space_dir
        .join(STATE_DIR)
        .join(crate::hook::mark_name(session))
}

/// Forgets the conversations that kept no prompt for as long as raw events
/// are kept.
pub fn prune(space_dir: &Path, now: u64) {
    let cutoff = now.saturating_sub(crate::drain::EVENT_RETENTION_DAYS * 86_400);
    let Ok(entries) = std::fs::read_dir(space_dir.join(STATE_DIR)) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let idle = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok())
            .is_some_and(|at| at.as_secs() < cutoff);
        if idle {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

fn fingerprint(prompt: &str) -> String {
    format!("{:016x}", crate::record::fnv64(0, prompt.as_bytes()))
}

/// Whether this prompt was kept already. Every model call of a turn repeats
/// it, so the same words are new only at a turn's first call, made after the
/// ones kept: a second look at an earlier call is not. Should `invocationNum`
/// count over the whole conversation and not start again with each prompt,
/// words sent twice in a row are kept once (docs/antigravity.md).
pub fn repeated(space_dir: &Path, payload: &Value, event: &Event) -> bool {
    let Some(conversation) = payload.str_at(CONVERSATION) else {
        return false;
    };
    let Ok(kept) = std::fs::read_to_string(last_prompt(space_dir, conversation)) else {
        return false;
    };
    let Some((print, at)) = kept.split_once(' ') else {
        return false;
    };
    let new_turn = payload.get(FIRST_CALL) == Some(&Value::Bool(true))
        && at.parse().is_ok_and(|at: u64| event.at > at);
    print == fingerprint(&event.input) && !new_turn
}

/// Notes a prompt as kept, by the fingerprint of its redacted text. A note
/// that cannot be written costs a second copy of the prompt, never the
/// prompt.
pub fn remember(space_dir: &Path, payload: &Value, event: &Event) {
    let Some(conversation) = payload.str_at(CONVERSATION) else {
        return;
    };
    let path = last_prompt(space_dir, conversation);
    if let Some(dir) = path.parent()
        && std::fs::create_dir_all(dir).is_ok()
    {
        let note = format!("{} {}", fingerprint(&event.input), event.at);
        let _ = std::fs::write(path, note);
    }
}

/// What a capture hook prints: `Stop` wants a decision, and anything but
/// `continue` lets the agent stop.
pub fn reply(event: &str) -> &'static str {
    if event == "Stop" {
        r#"{"decision":"stop"}"#
    } else {
        "{}"
    }
}

/// The answer of the `SessionStart` hook.
pub fn context_answer(block: Option<String>) -> String {
    let Some(text) = block else {
        return "{}".into();
    };
    let message = Value::Obj(vec![("systemMessage".into(), Value::Str(text))]);
    let step = Value::Obj(vec![("systemMessage".into(), message)]);
    json::to_string(&Value::Obj(vec![(
        "injectSteps".into(),
        Value::Arr(vec![step]),
    )]))
}

/// What `quipu status` says of a connected Antigravity: what is not done.
pub fn status_line(space_dir: &Path) -> Option<String> {
    let roots = crate::agents::Roots {
        home: crate::agents::user_home(),
        use_cli: false,
        claude_dir: None,
    };
    status_of(space_dir, &roots)
}

/// Antigravity cuts an instruction file that is longer.
const INSTRUCTIONS_LIMIT: u64 = 24_000;

fn status_of(space_dir: &Path, roots: &crate::agents::Roots) -> Option<String> {
    if !crate::agents::standing("antigravity", roots).any() {
        return None;
    }
    let config = crate::space::read_config(space_dir).ok()?;
    let tools = if config.deny_remotes.is_empty() && config.deny_paths.is_empty() {
        ""
    } else {
        "; its memory tools serve nothing, because this space refuses repositories"
    };
    let file = roots.antigravity("GEMINI.md");
    let cut = match std::fs::metadata(&file) {
        Ok(m) if m.len() > INSTRUCTIONS_LIMIT => format!(
            "\n  {} is over {INSTRUCTIONS_LIMIT} bytes and Antigravity cuts it, so the memory's \
             paragraph may not reach the agent: shorten the file",
            file.display()
        ),
        _ => String::new(),
    };
    Some(format!(
        "antigravity: prompts and tool calls are captured, the agent's answers are not{tools}{cut}"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capture::{self, Kind};

    fn hook(members: &str) -> Value {
        json::parse(&format!(
            r#"{{"conversationId":"c1","rootConversationId":"c1","cwd":"",
                "workspacePaths":["/Users/me/acme"],"transcriptPath":"/t.jsonl",{members}}}"#
        ))
        .unwrap()
    }

    fn event(members: &str) -> Option<capture::Event> {
        let shared = envelope(&hook(members))?;
        Some(capture::read_payload("antigravity", &shared, &[], 1)?.event)
    }

    #[test]
    fn its_calls_become_the_shared_events() {
        let command = event(
            r#""hookEventName":"PostToolUse","result":"ok","error":"",
               "toolCall":{"name":"run_command","args":{"CommandLine":"npm test"}}"#,
        )
        .unwrap();
        assert_eq!(
            (
                command.kind,
                command.input.as_str(),
                command.output.as_str()
            ),
            (Kind::Change, "npm test", "ok")
        );
        assert_eq!(command.cwd, "/Users/me/acme");
        let edit = event(
            r#""hookEventName":"PostToolUse","error":"no match",
               "toolCall":{"name":"edit_file","args":{"Path":"/Users/me/acme/a.rs",
               "Target":"one","Replacement":"two"}}"#,
        )
        .unwrap();
        assert!(edit.failed && edit.input.contains("two") && edit.output == "no match");
        let helper = r#""hookEventName":"PostToolUse",
               "toolCall":{"name":"invoke_subagent","args":{}}"#;
        assert!(event(helper).is_none());
        let end = event(r#""hookEventName":"Stop""#).unwrap();
        assert_eq!((end.kind, end.output.as_str()), (Kind::TurnEnd, ""));
    }

    #[test]
    fn a_helper_counts_into_its_top_conversation() {
        let helper = json::parse(
            r#"{"conversationId":"c2","rootConversationId":"c1","cwd":"/Users/me/acme",
                "hookEventName":"PreInvocation","lastUserInput":"look at the parser"}"#,
        )
        .unwrap();
        let shared = envelope(&helper).unwrap();
        let got = capture::read_payload("antigravity", &shared, &[], 1).unwrap();
        assert!(got.event.program && got.event.session == "c1");
    }

    #[test]
    fn an_idle_conversation_is_forgotten_with_the_raw_events() {
        let dir = crate::newfile::scratch("antigravity-prune");
        let (payload, event) = model_call("c1", "go on", 0, 1);
        remember(&dir, &payload, &event);
        let now = crate::time::now_secs();
        let days = |n: u64| now + n * 86_400;
        prune(&dir, days(crate::drain::EVENT_RETENTION_DAYS - 1));
        assert!(last_prompt(&dir, "c1").exists());
        prune(&dir, days(crate::drain::EVENT_RETENTION_DAYS + 1));
        assert!(!last_prompt(&dir, "c1").exists());
    }

    #[test]
    fn status_warns_of_an_instructions_file_that_gets_cut() {
        let dir = crate::newfile::scratch("antigravity-status");
        crate::space::init_in(&dir, "s").unwrap();
        let space = dir.join("s");
        let roots = crate::agents::Roots {
            home: dir.clone(),
            use_cli: false,
            claude_dir: None,
        };
        let backups = dir.join("backups");
        let binary = Path::new("/Users/me/bin/quipu");
        crate::agents::install("antigravity", &roots, binary, "personal", &backups).unwrap();
        assert!(!status_of(&space, &roots).unwrap().contains("cuts it"));
        let file = roots.antigravity("GEMINI.md");
        let mine = "x\n".repeat(INSTRUCTIONS_LIMIT as usize / 2);
        let ours = std::fs::read_to_string(&file).unwrap();
        std::fs::write(&file, mine + &ours).unwrap();
        assert!(status_of(&space, &roots).unwrap().contains("cuts it"));
    }

    /// The envelope and event of one model call.
    fn model_call(conversation: &str, words: &str, n: u8, at: u64) -> (Value, capture::Event) {
        let call = json::parse(&format!(
            r#"{{"conversationId":"{conversation}","rootConversationId":"c1",
                "cwd":"/Users/me/acme","hookEventName":"PreInvocation",
                "lastUserInput":"{words}","invocationNum":{n}}}"#
        ))
        .unwrap();
        let shared = envelope(&call).unwrap();
        let got = capture::read_payload("antigravity", &shared, &[], at).unwrap();
        (shared, got.event)
    }

    #[test]
    fn a_prompt_is_kept_once_a_turn() {
        let dir = crate::newfile::scratch("antigravity-prompt");
        let keeps = |conversation: &str, words: &str, n: u8, at: u64| {
            let (payload, event) = model_call(conversation, words, n, at);
            let new = !repeated(&dir, &payload, &event);
            if new {
                remember(&dir, &payload, &event);
            }
            new
        };
        assert!(keeps("c1", "go on", 0, 10));
        assert!(!keeps("c1", "go on", 1, 11));
        // A second look at the first call, late.
        assert!(!keeps("c1", "go on", 0, 10));
        // A helper's prompt in between changes nothing for the top one.
        assert!(keeps("c2", "look at the parser", 0, 12));
        assert!(!keeps("c1", "go on", 2, 13));
        // The same words again, in a turn of their own.
        assert!(keeps("c1", "go on", 0, 20));
        // With a count that runs over the conversation, they are not told apart.
        assert!(!keeps("c1", "go on", 3, 30));
        assert!(keeps("c1", "stop", 4, 31));
    }
}
