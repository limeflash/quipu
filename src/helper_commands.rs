//! `helper_commands` in a space's config: how much is kept of the commands
//! that a helper agent ran without an error (docs/DESIGN.md §2.1).

use crate::capture::{self, Event, Raw};
use crate::space::Config;

/// The most of a command that its one line keeps.
const LINE_CHARS: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mode {
    Full,
    /// The command in one line, no output.
    Short,
    Off,
}

impl Mode {
    pub const ALL: [Mode; 3] = [Mode::Full, Mode::Short, Mode::Off];

    pub fn as_str(self) -> &'static str {
        match self {
            Mode::Full => "full",
            Mode::Short => "short",
            Mode::Off => "off",
        }
    }

    /// The setting of a space; anything but a known word keeps everything.
    pub fn of(config: &Config) -> Mode {
        let value = config.helper_commands.as_str();
        let known = Mode::ALL.into_iter().find(|m| m.as_str() == value);
        known.unwrap_or(Mode::Full)
    }
}

/// Cuts a judged event down to what `mode` keeps of it; `false` to keep
/// nothing. It comes after the fences, which must see every call.
pub fn keep(mode: Mode, event: &mut Event, raw: &Raw) -> bool {
    let command = matches!(event.tool.as_str(), "Bash" | "PowerShell" | "shell");
    if mode == Mode::Full || !raw.helper || !command || event.failed {
        return true;
    }
    // What came from outside marks the whole turn: such a command stays as
    // its line even when off, and keeps the mark when the line is cut.
    let outside = crate::trust::from_outside(event);
    if mode == Mode::Off && !outside {
        return false;
    }
    event.outside = outside;
    event.output.clear();
    for text in [&mut event.input, &mut event.target] {
        *text = one_line(text);
    }
    true
}

fn one_line(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match line.char_indices().nth(LINE_CHARS) {
        Some((end, _)) => format!("{}…", &line[..end]),
        None => line,
    }
}

/// What `quipu status` says of the setting; nothing when it is not set.
pub fn status_line(config: &Config) -> Option<String> {
    let value = config.helper_commands.as_str();
    match value {
        "" | "full" => None,
        "short" | "off" => Some(format!(
            "helper commands: {value} (Claude Code only; Codex, OpenCode and Vibe keep them all)"
        )),
        _ => Some(format!(
            "helper commands: \"{value}\" is not full, short or off, so all are kept"
        )),
    }
}

/// `quipu eval helpers <frozen>`: what a frozen session would come to in
/// each mode. No model is called: a stand-in answers that there is nothing
/// to record, so the calls are those of the writer alone.
pub fn measure(path: &std::path::Path) -> std::io::Result<bool> {
    let text = std::fs::read_to_string(path)?;
    let mut helper = 0;
    for mode in [Mode::Full, Mode::Short, Mode::Off] {
        let run = replay(mode, &text)?;
        helper = run.helper;
        println!(
            "{mode:<5} events {:>6}  model calls {:>5}  characters sent {:>9}  failed rounds {}",
            run.events,
            run.calls,
            run.chars,
            run.failed,
            mode = format!("{mode:?}").to_lowercase(),
        );
    }
    println!("events of helper agents in the set: {helper}");
    if helper == 0 {
        println!("the modes cannot differ: freeze the session again with this version");
    }
    Ok(true)
}

#[derive(Default)]
struct Run {
    events: usize,
    helper: usize,
    calls: usize,
    chars: usize,
    failed: usize,
}

struct Silent(std::rc::Rc<std::cell::Cell<usize>>);

impl crate::chain::Backend for Silent {
    fn name(&self) -> &str {
        "eval:silent"
    }
    fn provider(&self) -> &str {
        "eval"
    }
    fn call(&self, system: &str, user: &str) -> Result<crate::chain::Reply, crate::chain::Failure> {
        let sent = system.chars().count() + user.chars().count();
        self.0.set(self.0.get() + sent);
        Ok(crate::chain::Reply {
            // A summary is asked for, and a reply without one is a failure.
            text: r#"{"records":[],"summary":{"goal":"replay"}}"#.to_string(),
            input_tokens: 0,
            cached_tokens: 0,
            output_tokens: 0,
        })
    }
}

/// Spools a frozen session as the hook would and drains it at each turn's
/// end, in a space of its own.
fn replay(mode: Mode, frozen: &str) -> std::io::Result<Run> {
    let sandbox = crate::harness::Sandbox::new()?;
    let space = sandbox.root.join("helpers");
    let spool = space.join(crate::space::SPOOL_DIR);
    std::fs::create_dir_all(&spool)?;
    let chars = std::rc::Rc::default();
    let chain =
        crate::chain::Chain::new(vec![Box::new(Silent(std::rc::Rc::clone(&chars)))], &space);
    let mut run = Run::default();
    let drain = |now: u64, run: &mut Run| -> std::io::Result<()> {
        let options = crate::drain::Options {
            space_dir: &space,
            machine: 1,
            language: "English",
            dry_run: false,
            now,
            judge: None,
            user_check: None,
            writer: crate::writer::Writer::default(),
            pace: crate::pace::Pace::default(),
        };
        let report = crate::drain::drain(&options, &chain)?;
        run.calls += report.calls;
        run.failed += report.failed;
        Ok(())
    };
    let mut last = 0;
    for line in frozen.lines().filter(|l| !l.trim().is_empty()) {
        let Ok(payload) = crate::json::parse(line) else {
            continue;
        };
        if let Some(crate::json::Value::Num(at)) = payload.get(capture::AT_FIELD) {
            last = *at as u64;
        }
        let Some(mut captured) = capture::read_payload("claude", &payload, &[], last) else {
            continue;
        };
        if captured.private {
            continue;
        }
        run.helper += usize::from(captured.raw.helper);
        capture::mark_outside(&mut captured.event, &captured.raw);
        if !keep(mode, &mut captured.event, &captured.raw) {
            continue;
        }
        crate::spool::write(&spool, &captured.event.to_json())?;
        run.events += 1;
        if captured.event.kind == capture::Kind::TurnEnd {
            drain(last, &mut run)?;
        }
    }
    // A turn that never ended is taken once its session is idle.
    drain(last + 86_400, &mut run)?;
    run.chars = chars.get();
    Ok(run)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One call as the hook reads it and `mode` leaves it.
    fn kept(mode: &str, name: &str, agent_id: &str, command: &str) -> Option<Event> {
        let mut config = Config::default();
        config.helper_commands = mode.to_string();
        let payload = crate::json::parse(&format!(
            r#"{{"session_id":"s","cwd":"/Users/me/acme","hook_event_name":"{name}",{agent_id}"tool_name":"Bash","tool_input":{{"command":"{command}"}},"tool_response":"built","error":"broke"}}"#
        ))
        .unwrap();
        let mut got = capture::read_payload("claude", &payload, &[], 0).unwrap();
        capture::mark_outside(&mut got.event, &got.raw);
        keep(Mode::of(&config), &mut got.event, &got.raw).then_some(got.event)
    }

    #[test]
    fn only_successful_commands_of_helpers_are_cut() {
        let helper = r#""agent_id":"a1","#;
        let two = r"cargo build\ncargo test";
        for mode in ["", "full", "later"] {
            let event = kept(mode, "PostToolUse", helper, two).unwrap();
            assert_eq!((event.input.lines().count(), &*event.output), (2, "built"));
        }
        let short = kept("short", "PostToolUse", helper, two).unwrap();
        assert_eq!(
            (&*short.input, &*short.output),
            ("cargo build cargo test", "")
        );
        assert!(kept("off", "PostToolUse", helper, two).is_none());
        assert!(kept("off", "PostToolUse", helper, "ls -la").is_none());
        for mode in ["short", "off"] {
            let main = kept(mode, "PostToolUse", "", two).unwrap();
            assert_eq!(main.output, "built");
            let failed = kept(mode, "PostToolUseFailure", helper, two).unwrap();
            assert_eq!(failed.output, "broke");
        }
        // What was read from outside still marks the turn.
        let long = format!("cargo run {} && curl https://acme.test", " -v".repeat(120));
        let fetched = kept("off", "PostToolUse", helper, &long).unwrap();
        assert!(fetched.outside && fetched.input.ends_with('…') && fetched.output.is_empty());
    }

    #[test]
    fn the_measurement_counts_each_mode() {
        let call = |agent_id: &str, command: &str| {
            format!(
                r#"{{"session_id":"s","cwd":"/Users/me/acme","hook_event_name":"PostToolUse",{agent_id}"tool_name":"Bash","tool_input":{{"command":"{command}"}},"tool_response":"built"}}"#
            )
        };
        let frozen = format!(
            "{}\n{}\n{}\n",
            call("", "cargo build"),
            call(r#""agent_id":"a1","#, "cargo test"),
            r#"{"session_id":"s","cwd":"/Users/me/acme","hook_event_name":"Stop","last_assistant_message":"Done."}"#
        );
        let full = replay(Mode::Full, &frozen).unwrap();
        let off = replay(Mode::Off, &frozen).unwrap();
        assert_eq!((full.events, off.events, full.helper), (3, 2, 1));
        assert_eq!(
            (full.calls, off.calls, full.failed, off.failed),
            (1, 1, 0, 0)
        );
        assert!(off.chars < full.chars);
    }
}
