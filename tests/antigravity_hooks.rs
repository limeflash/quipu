//! The two commands Antigravity's hooks run, from stdin to stdout and the
//! spool, with a home of their own.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Runs the program under `home` and gives what it printed.
fn quipu(home: &Path, args: &[&str], input: &str) -> String {
    let mut child = Command::new(env!("CARGO_BIN_EXE_quipu"))
        .args(args)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("QUIPU_HOME", home.join("spaces"))
        .env("QUIPU_NO_AUTODRAIN", "1")
        .env_remove("QUIPU_INTERNAL")
        .env_remove("ENGRAM_INTERNAL")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    // The program may end before it has read everything.
    let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
    let out = child.wait_with_output().unwrap();
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("quipu-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("acme")).unwrap();
    dir
}

fn spooled(home: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(home.join("spaces/personal/spool")) else {
        return Vec::new();
    };
    entries
        .map(|e| fs::read_to_string(e.unwrap().path()).unwrap())
        .collect()
}

fn payload(home: &Path, event: &str, members: &str) -> String {
    // Forward slashes, which JSON takes as they are and Windows reads.
    let cwd = home.join("acme").to_string_lossy().replace('\\', "/");
    format!(
        r#"{{"conversationId":"c1","rootConversationId":"c1","cwd":"{cwd}",
            "hookEventName":"{event}"{members}}}"#
    )
}

#[test]
fn hook_and_context_of_antigravity_from_stdin_to_stdout() {
    let home = scratch("antigravity-stdin");
    quipu(&home, &["init", "--space", "personal"], "");
    let hook = |event: &str, members: &str| {
        let args = ["hook", "antigravity", "--space", "personal", event];
        quipu(&home, &args, &payload(&home, event, members))
    };
    let context = || {
        let args = ["context", "--space", "personal", "antigravity"];
        quipu(&home, &args, &payload(&home, "SessionStart", ""))
    };

    let prompt = r#","lastUserInput":"fix the parser","invocationNum":0"#;
    assert_eq!(hook("PreInvocation", prompt), "{}");
    let later = r#","lastUserInput":"fix the parser","invocationNum":1"#;
    assert_eq!(hook("PreInvocation", later), "{}");
    assert_eq!(spooled(&home).len(), 1);
    let call = r#","toolCall":{"name":"run_command","args":{"CommandLine":"npm test"}},
        "result":"ok","error":"""#;
    assert_eq!(hook("PostToolUse", call), "{}");
    assert_eq!(hook("Stop", ""), r#"{"decision":"stop"}"#);
    let events = spooled(&home);
    assert_eq!(events.len(), 3, "{events:?}");
    assert!(events.iter().any(|e| e.contains("npm test")));

    let start = context();
    assert!(
        start.starts_with(r#"{"injectSteps":[{"systemMessage":{"systemMessage":""#),
        "{start}"
    );
    // What it cannot read is answered all the same.
    let args = ["hook", "antigravity", "--space", "personal", "Stop"];
    assert_eq!(quipu(&home, &args, "not json"), r#"{"decision":"stop"}"#);

    // A refused folder: nothing is kept and nothing is shown.
    let config = home.join("spaces/personal/config");
    let mut text = fs::read_to_string(&config).unwrap();
    let refused = home.join("acme").to_string_lossy().into_owned();
    text.push_str(&format!("\ndeny_paths = {refused}\n"));
    fs::write(&config, text).unwrap();
    assert_eq!(hook("PostToolUse", call), "{}");
    assert_eq!(context(), "{}");
    assert_eq!(spooled(&home).len(), 3);
    fs::remove_dir_all(&home).unwrap();
}
