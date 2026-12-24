//! What a closed session was, for its owner to tell it from the others: the
//! agent, the folder, and its name or first prompt. The memory often holds
//! nothing of such a session, but the agent's own transcript does. It is read
//! for the page when that asks, and nothing of it is written anywhere.

use std::io::{BufRead, BufReader};
use std::sync::Mutex;

use super::*;

/// Bytes read from the start of a transcript for the first prompt: pictures
/// and long instructions come before it. In 400 sessions measured it was
/// within 1 MB in 95 of 100, and never past 3.
const PROMPT_WITHIN: u64 = if cfg!(test) { 4096 } else { 3 * 1024 * 1024 };
/// Characters of a prompt looked at, and shown.
const PROMPT_READ: usize = 2_000;
const PROMPT_SHOWN: usize = 120;

#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Origin {
    /// `claude` or `codex`.
    pub agent: &'static str,
    pub folder: Option<String>,
    /// The name its agent shows it by.
    pub name: Option<String>,
    /// The first thing a person asked in it.
    pub prompt: Option<String>,
    /// Nobody asked anything: a program started it.
    pub automatic: bool,
}

/// What was read, by the transcript and when it was changed.
static READ: Mutex<Option<HashMap<PathBuf, (u64, Origin)>>> = Mutex::new(None);

/// The origin of each of `sessions` whose transcript is found.
pub(crate) fn origins(
    home: &Path,
    space_name: &str,
    sessions: &HashSet<&str>,
) -> HashMap<String, Origin> {
    let mut out = HashMap::new();
    if sessions.is_empty() {
        return out;
    }
    let sources = sources(home, space_name);
    for (at, path, changed) in transcripts(&sources, 0, &Cell::new(false)) {
        let format = sources[at].format;
        let Some(id) = path
            .file_stem()
            .and_then(|s| s.to_str())
            .and_then(|stem| match format {
                Format::Claude => Some(stem),
                Format::Codex => stem.get(stem.len().checked_sub(36)?..),
            })
            .filter(|id| sessions.contains(id))
        else {
            continue;
        };
        let known = |read: &Option<HashMap<PathBuf, (u64, Origin)>>| {
            let (when, origin) = read.as_ref()?.get(&path)?;
            (*when == changed).then(|| origin.clone())
        };
        let mut read = READ.lock().unwrap_or_else(|e| e.into_inner());
        let origin = known(&read).unwrap_or_else(|| {
            let origin = origin(&path, format);
            read.get_or_insert_default()
                .insert(path.clone(), (changed, origin.clone()));
            origin
        });
        out.insert(id.to_string(), origin);
    }
    out
}

fn origin(path: &Path, format: Format) -> Origin {
    let mut out = Origin {
        agent: format.agent(),
        name: match format {
            Format::Claude => given_name(path),
            Format::Codex => None,
        },
        ..Origin::default()
    };
    let Ok(file) = File::open(path) else {
        return out;
    };
    let mut lines = BufReader::new(file.take(PROMPT_WITHIN));
    let mut line = Vec::new();
    let mut asked = 0;
    let mut read = 0;
    loop {
        line.clear();
        match lines.read_until(b'\n', &mut line) {
            Ok(n) if n > 0 => read += n as u64,
            _ => break,
        }
        let text = String::from_utf8_lossy(&line);
        if out.folder.is_none() {
            out.folder = string_field(&text, "cwd").filter(|c| !c.is_empty());
        }
        if !text.contains("\"user\"") {
            continue;
        }
        for text in typed(&text) {
            asked += 1;
            if let Some(prompt) = prompt(&text) {
                out.prompt = Some(prompt);
                return out;
            }
        }
    }
    // Only a transcript read to its end says that nobody asked.
    out.automatic = asked > 0 && read < PROMPT_WITHIN;
    out
}

/// The name a person or the agent gave it: the last one in the file, which
/// Claude Code writes again as it goes on.
fn given_name(path: &Path) -> Option<String> {
    let (text, _) = tail(path, TAIL_FIRST)?;
    let last = |key: &str| {
        let at = text.rfind(&format!("\"{key}\":\""))?;
        string_field(&text[at..], key)
    };
    ["customTitle", "aiTitle"]
        .into_iter()
        .filter_map(last)
        .find_map(|name| shown(&name))
}

/// The texts of a line written as the user's.
fn typed(line: &str) -> Vec<String> {
    let Ok(entry) = json::parse(line) else {
        return Vec::new();
    };
    let message = match entry.str_at("type") {
        Some("user") if entry.get("isMeta") != Some(&Value::Bool(true)) => entry.get("message"),
        Some("response_item") => entry.get("payload"),
        _ => None,
    };
    let Some(message) = message.filter(|m| m.str_at("role") == Some("user")) else {
        return Vec::new();
    };
    match message.get("content") {
        Some(Value::Str(text)) => vec![text.clone()],
        Some(Value::Arr(blocks)) => blocks
            .iter()
            .filter_map(|b| b.str_at("text").map(str::to_string))
            .collect(),
        _ => Vec::new(),
    }
}

/// What a person asked, without what programs put before it. `None`: it is
/// all a program's, or marked private.
fn prompt(text: &str) -> Option<String> {
    if text.contains("<private>") {
        return Some("…".to_string());
    }
    let mut rest = text.trim_start();
    let mut command = None;
    while let Some(tagged) = rest.strip_prefix('<') {
        let end = tagged
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
            .unwrap_or(tagged.len());
        let tag = &tagged[..end];
        if tag.is_empty() {
            break;
        }
        // What a person pasted is theirs.
        if tag == "pasted_content" {
            rest = tagged.split_once('>')?.1.trim_start();
            continue;
        }
        let (inside, after) = tagged[end..].split_once(&format!("</{tag}>"))?;
        if tag == "command-name" {
            command = inside.split_once('>').map(|c| c.1);
        }
        rest = after.trim_start();
    }
    // Monocode's own wake-up, and the instructions Codex hands over.
    if rest.starts_with("[Heartbeat]") || rest.starts_with("# AGENTS.md instructions") {
        return None;
    }
    shown(rest).or_else(|| shown(command?))
}

/// One line without secrets, cut to what a row holds.
fn shown(text: &str) -> Option<String> {
    let some: String = text.chars().take(PROMPT_READ).collect();
    let line = crate::redact::redact(&some)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if line.is_empty() {
        return None;
    }
    if line.chars().count() <= PROMPT_SHOWN {
        return Some(line);
    }
    let cut: String = line.chars().take(PROMPT_SHOWN).collect();
    Some(format!("{}…", cut.trim_end()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "01a24094-b485-7ea3-805c-46518557a960";

    fn user(text: &str) -> String {
        let text = json::to_string(&Value::Str(text.into()));
        format!(
            r#"{{"type":"user","cwd":"/code/acme","message":{{"role":"user","content":{text}}}}}"#
        )
    }

    fn read(name: &str, format: Format, lines: &[String]) -> Origin {
        let path = crate::newfile::scratch(name).join("x.jsonl");
        fs::write(&path, lines.join("\n")).unwrap();
        origin(&path, format)
    }

    #[test]
    fn a_prompt_is_told_from_what_programs_add() {
        for (text, want) in [
            ("fix  the\nbuild", Some("fix the build")),
            (
                "<monocode_context>\nx <soul> y\n</monocode_context>\n\nfix it",
                Some("fix it"),
            ),
            (
                "<a_context>x</a_context><local_time>1</local_time>\n[Heartbeat] An inactivity wake-up",
                None,
            ),
            ("<system-reminder>be good</system-reminder>", None),
            ("<unfinished tag", None),
            (
                "<command-message>x</command-message>\n<command-name>/review</command-name>",
                Some("/review"),
            ),
            ("<pasted_content id=\"1\">the log", Some("the log")),
            ("# AGENTS.md instructions\n\nx", None),
            ("< 5 is the limit", Some("< 5 is the limit")),
            ("deploy <private>the word</private>", Some("…")),
        ] {
            assert_eq!(prompt(text).as_deref(), want, "{text}");
        }
        let long = prompt(&"слово ".repeat(900)).unwrap();
        assert_eq!(long.chars().last(), Some('…'));
        assert!(long.chars().count() <= PROMPT_SHOWN + 1);
        let key = format!("use sk-ant-api03-{}", "aB3".repeat(31));
        assert!(!prompt(&key).unwrap().contains("aB3aB3"), "a secret");
    }

    #[test]
    fn a_session_is_named_by_its_agent_or_its_first_prompt() {
        let title = |t: &str| format!(r#"{{"type":"custom-title","customTitle":"{t}"}}"#);
        let meta = r#"{"type":"user","isMeta":true,"message":{"role":"user","content":"meta"}}"#;
        let lines = [
            meta.to_string(),
            user("port the parser"),
            title("first"),
            title("The parser"),
        ];
        let seen = read("origin-claude", Format::Claude, &lines);
        assert_eq!(seen.agent, "claude");
        assert_eq!(seen.folder.as_deref(), Some("/code/acme"));
        assert_eq!(seen.name.as_deref(), Some("The parser"));
        assert_eq!(seen.prompt.as_deref(), Some("port the parser"));
        assert!(!seen.automatic);

        let codex = [
            r#"{"type":"session_meta","payload":{"cwd":"C:\\code\\acme"}}"#.to_string(),
            r#"{"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"<environment_context>x</environment_context>"},{"type":"input_text","text":"count the tests"}]}}"#.to_string(),
        ];
        let seen = read("origin-codex", Format::Codex, &codex);
        assert_eq!(seen.folder.as_deref(), Some(r"C:\code\acme"));
        assert_eq!((seen.name, seen.automatic), (None, false));
        assert_eq!(seen.prompt.as_deref(), Some("count the tests"));

        let woken = user("<x_context>a</x_context>[Heartbeat] wake up");
        assert!(read("origin-auto", Format::Claude, std::slice::from_ref(&woken)).automatic);
        // Not read to its end, or with nothing said: that is not known.
        let long = [woken, user(&format!("<x>{}</x>", "a".repeat(5000)))];
        assert!(!read("origin-long", Format::Claude, &long).automatic);
        assert!(!read("origin-none", Format::Claude, &[title("t")]).automatic);
    }

    #[test]
    fn only_the_sessions_asked_for_are_looked_up() {
        let home = crate::newfile::scratch("origin-home");
        let claude = home.join(".claude/projects/code-acme");
        let codex = home.join(".codex/sessions/2026/12/04");
        fs::create_dir_all(&claude).unwrap();
        fs::create_dir_all(&codex).unwrap();
        fs::write(claude.join("one.jsonl"), user("first")).unwrap();
        fs::write(claude.join("two.jsonl"), user("second")).unwrap();
        let rollout = format!("rollout-2026-12-04T13-23-37-{ID}.jsonl");
        fs::write(codex.join(rollout), "").unwrap();
        let found = origins(&home, "personal", &HashSet::from(["one", ID, "gone"]));
        assert_eq!(found.len(), 2);
        assert_eq!(found["one"].prompt.as_deref(), Some("first"));
        assert_eq!(found[ID].agent, "codex");
    }
}
