//! The message of a turn's end: every text the agent wrote after its last
//! working tool call. The hook's `Stop` names the last text alone, and after
//! a quiet call ("saved to memory") that is not the answer.

use crate::freeze;
use crate::json::{self, Value};
use crate::time;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// How much of the end of a transcript is read, however large it is.
const TAIL: u64 = 512 * 1024;

/// Plan and to-do lists and tool search: calls that are no work on the task.
const QUIET: &[&str] = &[
    "TodoWrite",
    "TodoRead",
    "TaskCreate",
    "TaskUpdate",
    "TaskList",
    "TaskGet",
    "EnterPlanMode",
    "ExitPlanMode",
    "ToolSearch",
];

/// Whether this call leaves the answer before it in place. Memory tools are
/// those of an MCP server named for one, and writes into Claude Code's own
/// memory folder.
pub(crate) fn quiet(tool: &str, input: Option<&Value>) -> bool {
    let file = input.and_then(|i| i.str_at("file_path"));
    let memory = matches!(tool, "Write" | "Edit" | "MultiEdit")
        && file.is_some_and(|f| {
            let f = f.replace('\\', "/");
            let inside = f.split_once("/.claude/projects/");
            inside.is_some_and(|(_, rest)| {
                let mut parts = rest.split('/').skip(1);
                parts.next() == Some("memory") && parts.next().is_some()
            })
        });
    if memory || QUIET.contains(&tool) {
        return true;
    }
    let server = tool.strip_prefix("mcp__").and_then(|t| t.split_once("__"));
    server.is_some_and(|(server, _)| {
        ["quipu", "recallium", "memory"]
            .iter()
            .any(|name| server.contains(name))
    })
}

/// The plan a call hands to the person: text of the answer, though it comes
/// as an argument.
pub(crate) fn plan<'a>(tool: &str, input: Option<&'a Value>) -> Option<&'a str> {
    input
        .filter(|_| tool == "ExitPlanMode")
        .and_then(|i| i.str_at("plan"))
        .filter(|p| !p.trim().is_empty())
}

pub(crate) fn join(texts: &[String]) -> String {
    texts.join("\n\n")
}

/// The end of a transcript, and whether its first line is cut off.
pub(crate) fn tail(path: &Path) -> Option<(String, bool)> {
    let mut file = File::open(path).ok()?;
    // Opening a pipe or a device could hold the hook.
    let meta = file.metadata().ok().filter(|m| m.is_file())?;
    let start = meta.len().saturating_sub(TAIL);
    // One byte early, to see whether a line begins where the tail does.
    file.seek(SeekFrom::Start(start.saturating_sub(1))).ok()?;
    let mut bytes = Vec::new();
    file.take(TAIL + 1).read_to_end(&mut bytes).ok()?;
    let cut = start > 0 && bytes.first() != Some(&b'\n');
    if start > 0 {
        bytes.remove(0);
    }
    Some((String::from_utf8_lossy(&bytes).into_owned(), cut))
}

/// The texts since the last working call, then `said`, the message the hook
/// was given (the transcript may not hold it yet). Lines stamped after `at`,
/// the time of the `Stop`, belong to what came later. `None`: there is no
/// such text, or the transcript cannot be trusted.
pub(crate) fn whole(path: &Path, said: &str, at: u64) -> Option<String> {
    let (tail, cut) = tail(path)?;
    let mut lines: Vec<&str> = tail.lines().collect();
    if cut && !lines.is_empty() {
        lines.remove(0);
    }
    let mut texts: Vec<String> = Vec::new();
    'back: for line in lines.iter().rev().filter(|l| !l.trim().is_empty()) {
        let entry = json::parse(line).ok()?;
        let kind = entry.str_at("type").unwrap_or("");
        let flag = |key: &str| entry.get(key) == Some(&Value::Bool(true));
        let later = entry
            .str_at("timestamp")
            .and_then(time::parse_iso_utc)
            .is_some_and(|t| t > at.saturating_add(1));
        if flag("isSidechain") || later {
            continue;
        }
        let content = entry.get("message").and_then(|m| m.get("content"));
        let blocks = content.and_then(Value::as_array).unwrap_or(&[]);
        match kind {
            "assistant" => {
                for block in blocks.iter().rev() {
                    match block.str_at("type") {
                        Some("text") => texts.extend(
                            block
                                .str_at("text")
                                .filter(|t| !t.trim().is_empty())
                                .map(str::to_string),
                        ),
                        Some("tool_use") => {
                            let name = block.str_at("name").unwrap_or("");
                            let input = block.get("input");
                            if !quiet(name, input) {
                                break 'back;
                            }
                            texts.extend(plan(name, input).map(str::to_string));
                        }
                        _ => {}
                    }
                }
            }
            // The turn began at what the person, or the harness for them, asked.
            "user" if !flag("isMeta") && !flag("isCompactSummary") => {
                let asked = match content {
                    Some(Value::Str(text)) => freeze::begins_turn(text),
                    _ => blocks
                        .iter()
                        .filter_map(|b| b.str_at("text"))
                        .any(freeze::begins_turn),
                };
                if asked {
                    break;
                }
            }
            _ => {}
        }
    }
    texts.reverse();
    let said = said.trim();
    if !said.is_empty() {
        // Its blocks are in the transcript one by one.
        while texts.last().is_some_and(|t| said.contains(t.trim())) {
            texts.pop();
        }
        if !texts.iter().any(|t| t.trim() == said) {
            texts.push(said.to_string());
        }
    }
    (!texts.is_empty()).then(|| join(&texts))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(text: &str) -> String {
        format!(
            r#"{{"type":"assistant","message":{{"content":[{{"type":"text","text":"{text}"}}]}}}}"#
        )
    }

    fn called(tool: &str) -> String {
        format!(
            r#"{{"type":"assistant","message":{{"content":[{{"type":"tool_use","id":"1","name":"{tool}"}}]}}}}"#
        )
    }

    fn stops(lines: &[String]) -> Vec<String> {
        let (payloads, _) = freeze::freeze(&lines.join("\n"));
        payloads
            .iter()
            .filter(|p| p.str_at("hook_event_name") == Some("Stop"))
            .map(|p| p.str_at("last_assistant_message").unwrap().to_string())
            .collect()
    }

    /// One `Stop` for each turn, as before, whatever the turn ends on.
    #[test]
    fn a_turn_that_ends_on_work_keeps_its_last_text() {
        let prompt = r#"{"type":"user","message":{"content":"go on"}}"#.to_string();
        let result =
            r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"1"}]}}"#
                .to_string();
        let lines = [
            prompt.clone(),
            said("Checking."),
            called("Bash"),
            result.clone(),
            prompt.clone(),
            called("Bash"),
            result.clone(),
            prompt,
            said("Done."),
        ];
        assert_eq!(stops(&lines), ["Checking.", "", "Done."]);
    }

    #[test]
    fn a_plan_and_a_memory_note_are_part_of_the_answer() {
        let call = |tool: &str, input: &str| {
            format!(
                r#"{{"type":"assistant","message":{{"content":[{{"type":"tool_use","id":"1","name":"{tool}","input":{input}}}]}}}}"#
            )
        };
        let note = r#"{"file_path":"/Users/me/.claude/projects/-acme/memory/a.md"}"#;
        let lines = [
            said("Here is the plan."),
            call("ExitPlanMode", r#"{"plan":"1. Move the port."}"#),
            call("Write", note),
        ];
        let want = "Here is the plan.\n\n1. Move the port.";
        assert_eq!(read("plan", &lines, "").as_deref(), Some(want));
        assert_eq!(stops(&lines), [want]);
        let windows = json::parse(r#"{"file_path":"C:\\a\\.claude\\projects\\p\\memory\\a.md"}"#);
        assert!(quiet("Edit", windows.ok().as_ref()));
        let other = json::parse(r#"{"file_path":"/Users/me/acme/memory/a.md"}"#);
        assert!(!quiet("Edit", other.ok().as_ref()));
    }

    #[test]
    fn a_turn_begun_by_a_command_is_a_turn_of_its_own() {
        let user = |text: &str| format!(r#"{{"type":"user","message":{{"content":"{text}"}}}}"#);
        let command =
            "<command-message>explain</command-message>\\n<command-name>/explain</command-name>";
        let lines = [
            user("which port?"),
            said("The port is 5433."),
            user(command),
            said("The module parses dates."),
        ];
        let last = "The module parses dates.";
        assert_eq!(read("command", &lines, last).as_deref(), Some(last));
        assert_eq!(stops(&lines), ["The port is 5433.", last]);
    }

    #[test]
    fn a_long_answer_keeps_its_beginning_and_its_end() {
        let answer = format!("The port is taken. {}", "lorem ipsum dolor ".repeat(600));
        let lines = [said(&answer), called("TodoWrite"), said("Saved.")];
        let whole = read("cut", &lines, "Saved.").unwrap();
        let kept = crate::clean::clean(&whole, 4096);
        assert!(kept.starts_with("The port is taken."), "{kept}");
        assert!(kept.ends_with("Saved.") && kept.contains("chars omitted"));
    }

    fn read(name: &str, lines: &[String], last: &str) -> Option<String> {
        let path = std::env::temp_dir().join(format!("quipu-answer-{name}-{}", std::process::id()));
        std::fs::write(&path, lines.join("\n") + "\n").unwrap();
        let got = whole(&path, last, 100);
        std::fs::remove_file(&path).unwrap();
        got
    }

    #[test]
    fn quiet_calls_do_not_cut_the_answer() {
        let prompt = r#"{"type":"user","message":{"content":"why does acme fail"}}"#;
        let result =
            r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"1"}]}}"#;
        let mut lines = vec![
            prompt.to_string(),
            said("Looking."),
            called("Bash"),
            result.to_string(),
            said("The port is taken."),
            called("mcp__recallium__store_memory"),
            result.to_string(),
            called("TodoWrite"),
            result.to_string(),
        ];
        // The last text is not written yet, or already is.
        let want = Some("The port is taken.\n\nSaved.".to_string());
        assert_eq!(read("lag", &lines, "Saved."), want);
        lines.push(said("Saved."));
        assert_eq!(read("flushed", &lines, "Saved."), want);
        assert_eq!(read("empty", &lines, ""), want);
        // What a later turn wrote is left out.
        lines.push(
            r#"{"type":"user","timestamp":"2030-01-01T00:00:00Z","message":{"content":"next"}}"#
                .to_string(),
        );
        assert_eq!(read("later", &lines, "Saved."), want);
        // A replayed session ends its turn with the same message.
        let (payloads, _) = freeze::freeze(&lines[..lines.len() - 1].join("\n"));
        let end = payloads
            .iter()
            .rfind(|p| p.str_at("hook_event_name") == Some("Stop"));
        assert_eq!(
            end.and_then(|p| p.str_at("last_assistant_message")),
            want.as_deref()
        );
    }

    #[test]
    fn a_turn_does_not_reach_into_the_one_before() {
        let lines = vec![
            said("Old answer."),
            r#"{"type":"user","message":{"content":"and now?"}}"#.to_string(),
            said("New answer."),
        ];
        assert_eq!(read("turn", &lines, "").as_deref(), Some("New answer."));
    }

    #[test]
    fn an_odd_transcript_gives_nothing_and_a_long_one_its_tail() {
        let odd = vec![said("Answer."), "not json".to_string()];
        assert_eq!(read("odd", &odd, "Saved."), None);
        let long = vec![said(&"x ".repeat(TAIL as usize)), said("Answer.")];
        assert_eq!(read("long", &long, "").as_deref(), Some("Answer."));
        assert_eq!(whole(Path::new("/no/such/file"), "Saved.", 0), None);
    }

    /// The OpenCode plugin decides for itself, by the same list.
    #[test]
    fn the_plugin_knows_the_quiet_tools() {
        let plugin = include_str!("data/opencode-plugin.js");
        for tool in ["todowrite", "todoread", "quipu_", "recallium_", "memory_"] {
            assert!(plugin.contains(tool), "{tool}");
        }
    }
}
