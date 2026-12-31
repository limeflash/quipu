//! Whether capture reaches every session: the part of `quipu status` and
//! `mem_status` that compares what the agents wrote with what was captured.
//!
//! Two failures are silent and look like a quiet week:
//! - sessions that never reach the hook: a Claude config directory of its
//!   own (a Monocode account) that nobody installed into, or a hook that
//!   cannot start;
//! - a payload whose shape changed, so that the hook still runs but keeps
//!   less than it should (no prompts, no tool calls, no turn ends).
//!
//! Both are told by setting the agents' own transcripts of recent sessions
//! beside the events this space holds for the same session ids. The second
//! idea, a transcript with content that yields nothing meaning "the format
//! broke", is gbrain's (docs/lessons.md names the place).
//!
//! It must stay cheap, since people and agents run `status` at will, and a
//! week of events is thousands of files that are slow to open (on Windows
//! above all). So nothing is read whole: a transcript is read from its end
//! (its last lines carry the last activity and the folder), and an event
//! file is read, to its first bytes, only when it was written near a moment
//! a transcript names (a prompt, a tool's result, a turn's end): the spool
//! names its files by the nanosecond they were written. Both are capped.
//! Nothing is written.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use crate::drain::{EVENTS_DIR, PARKED_DIR};
use crate::json::{self, Value};
use crate::{agents, project, space, time};

mod origin;
pub(crate) use origin::origins;

/// How far back sessions are looked at.
const WINDOW_SECS: u64 = 7 * 86_400;
/// Activity this recent may belong to a session that is still running (a
/// long tool call, a person thinking): it is not called missing yet.
const GRACE_SECS: u64 = 30 * 60;
/// Names listed from one folder at most. More than this many event files
/// waiting in one place means the drain is not running, and status says so
/// instead of reading them all.
const MAX_LISTED: usize = if cfg!(test) { 50 } else { 20_000 };
/// Names listed from the archive's days of the window, in all. They are done
/// with, so a busy day is no fault; this only bounds the memory and the time.
const MAX_ARCHIVED: usize = if cfg!(test) { 200 } else { 200_000 };
/// Transcripts read, the most recently changed first.
const MAX_TRANSCRIPTS: usize = 400;
/// Event files read, in all.
const MAX_EVENT_READS: usize = if cfg!(test) { 100 } else { 2_000 };
/// Bytes read from the end of a transcript: first, and when those hold
/// nothing but bookkeeping lines.
const TAIL_FIRST: u64 = 64 * 1024;
const TAIL_LAST: u64 = 1024 * 1024;
/// Bytes read from the start of an event file: its agent, kind and session
/// come first.
const EVENT_HEAD: u64 = 512;
/// Bytes read from the start of a Codex rollout, for its folder.
const CODEX_HEAD: u64 = 16 * 1024;
/// Moments of a transcript kept, the newest.
const MAX_MARKS: usize = 256;
/// How long before and after a moment of the transcript its hook's event
/// may have been written: the prompt hook can run before the line is
/// written, a hook runs in its own process and a busy machine is slow.
const BEFORE_SECS: u64 = 10;
/// Codex runs its stop hook before it writes `task_complete`, and the gap is
/// not small: 20 s and 76 s were measured on Codex 0.178 started by another
/// agent. A turn's end is looked for this far before the transcript's line.
const END_BEFORE_SECS: u64 = 180;
const AFTER_SECS: u64 = 60;
/// Moments tried before a session counts as missing, or as missing a kind.
const TRIES_ANY: usize = 8;
const TRIES_KIND: usize = 4;
/// Thresholds for calling a format broken, chosen so that ordinary data
/// (a single odd session, a turn cut off now and then) stays quiet.
const MIN_NO_PROMPTS: usize = 2;
const MIN_NO_TOOLS: usize = 2;
/// Hooked tool calls a transcript must show before their absence counts.
const MIN_TOOLS_SEEN: usize = 3;
const MIN_NO_ENDS: usize = 3;

/// How an agent writes its transcripts.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Format {
    /// `<config>/projects/<folder>/<session>.jsonl`.
    Claude,
    /// `~/.codex/sessions/YYYY/MM/DD/rollout-<time>-<session>.jsonl`.
    Codex,
}

impl Format {
    /// The `agent` of its events.
    fn agent(self) -> &'static str {
        match self {
            Format::Claude => "claude",
            Format::Codex => "codex",
        }
    }
}

/// One place transcripts are kept: an agent, or one Claude config
/// directory.
#[derive(Debug)]
struct Source {
    /// How the person knows it: `claude`, `claude account 356dac96`, `codex`.
    label: String,
    format: Format,
    root: PathBuf,
    /// Its capture hooks are installed, for this space.
    hooked: bool,
}

/// The fences the hook applies, which decide that a session is not this
/// space's to capture.
struct Fences {
    deny_remotes: Vec<String>,
    deny_paths: Vec<String>,
    /// The memory's own data (never captured).
    private: Vec<String>,
}

/// The lines to show, none when every recent session was captured whole.
pub fn lines(space_dir: &Path, space_name: &str) -> Vec<String> {
    let home = agents::user_home();
    let config = space::read_config(space_dir).ok();
    let fences = Fences {
        deny_remotes: config
            .as_ref()
            .map_or_else(Vec::new, |c| c.deny_remotes.clone()),
        deny_paths: config.map_or_else(Vec::new, |c| c.deny_paths),
        private: space::eval_home()
            .into_iter()
            .chain(space::home())
            .map(|p| p.to_string_lossy().into_owned())
            .collect(),
    };
    check(
        space_dir,
        &sources(&home, space_name),
        &fences,
        time::now_secs(),
    )
}

/// Where Claude Code keeps the transcripts that belong to this space.
pub(crate) fn claude_roots(home: &Path, space_name: &str) -> Vec<PathBuf> {
    sources(home, space_name)
        .into_iter()
        .filter(|s| s.format == Format::Claude)
        .map(|s| s.root)
        .collect()
}

/// The places whose sessions this space should hold: every Claude config
/// directory and Codex, unless installed into another space (then its
/// sessions are that space's). One installed nowhere is kept: that is the
/// install nobody made.
fn sources(home: &Path, space_name: &str) -> Vec<Source> {
    let ours = |spaces: &[String]| spaces.is_empty() || spaces.iter().any(|s| s == space_name);
    let default = || agents::Roots {
        home: home.to_path_buf(),
        use_cli: false,
        claude_dir: None,
    };
    let mut out = Vec::new();
    let mut claude = |label: String, roots: agents::Roots, projects: PathBuf| {
        let spaces = agents::claude_spaces(&roots);
        if ours(&spaces) {
            let st = agents::standing("claude-code", &roots);
            out.push(Source {
                label,
                format: Format::Claude,
                root: projects,
                hooked: !spaces.is_empty() && st.hooks.0 == st.hooks.1,
            });
        }
    };
    claude("claude".into(), default(), home.join(".claude/projects"));
    for account in agents::monocode_accounts(home) {
        let short: String = account
            .id
            .trim_start_matches("account-")
            .chars()
            .take(8)
            .collect();
        let projects = account.dir.join("projects");
        claude(
            format!("claude account {short}"),
            agents::Roots::claude_config(account.dir),
            projects,
        );
    }
    let roots = default();
    let spaces = agents::codex_spaces(&roots);
    if ours(&spaces) {
        let st = agents::standing("codex", &roots);
        out.push(Source {
            label: "codex".into(),
            format: Format::Codex,
            root: home.join(".codex/sessions"),
            hooked: !spaces.is_empty() && st.hooks.0 == st.hooks.1,
        });
    }
    out
}

/// A moment of a transcript, by the hook it should have fired.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Mark {
    /// A prompt typed (`prompt`).
    Prompt,
    /// The result of a tool the hook listens to (`event`, `touch`).
    Tool,
    /// A turn ended (`turn_end`).
    End,
    /// Something else the session did.
    Other,
}

impl Mark {
    /// The kinds of event it should have left; any kind for `Other`.
    fn kinds(self) -> &'static [&'static str] {
        match self {
            Mark::Prompt => &["prompt"],
            Mark::Tool => &["event", "touch"],
            Mark::End => &["turn_end"],
            Mark::Other => &["prompt", "event", "touch", "turn_end"],
        }
    }
}

/// What a transcript shows of one session.
#[derive(Debug, Default, PartialEq)]
struct Seen {
    session: String,
    /// The folder the session runs in.
    cwd: String,
    /// Unix seconds of the last prompt, tool result or answer.
    last: u64,
    /// Its moments since the window opened, oldest first, as far as the
    /// tail read shows.
    marks: Vec<(u64, Mark)>,
    /// A turn failed, and in the whole window the model neither said nor did
    /// anything: there is nothing to remember, and the hooks may not have run.
    failed: bool,
}

impl Seen {
    fn count(&self, mark: Mark) -> usize {
        self.marks.iter().filter(|m| m.1 == mark).count()
    }

    /// Too many: the oldest moment no hook fires at goes first, so that a
    /// busy turn does not push out its own start.
    fn mark(&mut self, at: u64, mark: Mark) {
        self.marks.push((at, mark));
        if self.marks.len() > MAX_MARKS {
            let other = self.marks.iter().position(|m| m.1 == Mark::Other);
            self.marks.remove(other.unwrap_or(0));
        }
    }
}

fn check(space_dir: &Path, sources: &[Source], fences: &Fences, now: u64) -> Vec<String> {
    let window = now.saturating_sub(WINDOW_SECS);
    let mut events = Events::list(space_dir, window);
    if events.waiting_over {
        return vec![format!(
            "capture: coverage not checked: over {MAX_LISTED} event files wait in one folder of the space; is the drain running?"
        )];
    }
    if events.archive_over {
        return vec![format!(
            "capture: coverage not checked: the archive holds over {MAX_ARCHIVED} event files for the last week"
        )];
    }
    let since = events
        .began
        .or_else(|| created(space_dir))
        .map_or(window, |b| b.max(window));

    let crowded = Cell::new(false);
    let mut files = transcripts(sources, since, &crowded);
    // Newest first; the same session in two places counts where it was
    // written last.
    files.sort_by(|a, b| b.2.cmp(&a.2).then(a.0.cmp(&b.0)));
    let unread = files.len().saturating_sub(MAX_TRANSCRIPTS);
    files.truncate(MAX_TRANSCRIPTS);

    // Per source: sessions in scope, and those with no event.
    let mut counts = vec![(0usize, 0usize); sources.len()];
    // Sessions the reads did not suffice for: not at all, or not in full.
    let (mut skipped, mut cut) = (0usize, 0usize);
    let mut examples: Vec<(u64, String)> = Vec::new();
    let mut taken: HashSet<String> = HashSet::new();
    let mut fenced: HashMap<String, bool> = HashMap::new();
    // (agent, problem, session) for sessions captured only in part, and how
    // many sessions each problem was looked for in.
    let mut partial: Vec<(&str, &str, String)> = Vec::new();
    let mut ends_looked: HashMap<&str, usize> = HashMap::new();
    for (at, path, _) in files {
        let source = &sources[at];
        let seen = match source.format {
            Format::Claude => claude_seen(&path, since),
            Format::Codex => codex_seen(&path, since),
        };
        let Some(seen) = seen else { continue };
        if seen.last < since
            || seen.last + GRACE_SECS > now
            || seen.cwd.trim().is_empty()
            || !taken.insert(seen.session.clone())
        {
            continue;
        }
        let refused = *fenced.entry(seen.cwd.clone()).or_insert_with(|| {
            let dir = Path::new(&seen.cwd);
            project::path_refused(dir, &fences.private)
                || project::fenced(dir, &fences.deny_remotes, &fences.deny_paths)
        });
        // A session the hook closed part-way, by a path it touched.
        if refused || crate::hook::is_marked(space_dir, &seen.session) {
            continue;
        }
        // Hooks fire at prompts, tool results and turn ends; other moments
        // are tried only when a transcript shows none of those.
        let hooked: Vec<(u64, Mark)> = seen
            .marks
            .iter()
            .copied()
            .filter(|m| m.1 != Mark::Other)
            .collect();
        let tried = if hooked.is_empty() {
            vec![(seen.last, Mark::Other)]
        } else {
            hooked
        };
        let mut captured = events.found(&seen.session, &tried, None, TRIES_ANY);
        // The hooks may be younger than the prompt that was found: whatever
        // happened last may still have left something.
        if captured == Some(false) {
            let last = [(seen.last, Mark::Other)];
            captured = events.found(&seen.session, &last, None, 1);
        }
        let Some(captured) = captured else {
            skipped += 1;
            continue;
        };
        if !captured && seen.failed {
            continue;
        }
        counts[at].0 += 1;
        let agent = source.format.agent();
        if !captured {
            counts[at].1 += 1;
            examples.push((
                seen.last,
                format!(
                    "{} {} in {}, {}",
                    source.label,
                    seen.session.chars().take(8).collect::<String>(),
                    seen.cwd,
                    time::iso_local(seen.last)[..16].replace('T', " ")
                ),
            ));
            continue;
        }
        let unanswered = Cell::new(false);
        let lacks = |events: &mut Events, mark: Mark| {
            let found = events.found(&seen.session, &seen.marks, Some(mark), TRIES_KIND);
            if found.is_none() {
                unanswered.set(true);
            }
            found == Some(false)
        };
        if seen.count(Mark::Prompt) > 0 && lacks(&mut events, Mark::Prompt) {
            partial.push((agent, "no prompts", seen.session.clone()));
        }
        if seen.count(Mark::Tool) >= MIN_TOOLS_SEEN && lacks(&mut events, Mark::Tool) {
            partial.push((agent, "no tool calls", seen.session.clone()));
        }
        if seen.count(Mark::End) > 0 {
            *ends_looked.entry(agent).or_default() += 1;
            if lacks(&mut events, Mark::End) {
                partial.push((agent, "no turn ends", seen.session.clone()));
            }
        }
        cut += usize::from(unanswered.get());
    }

    let mut caveat = String::new();
    if unread > 0 {
        caveat.push_str(&format!(
            "; the {MAX_TRANSCRIPTS} newest transcripts were read, {unread} more were not"
        ));
    }
    if crowded.get() {
        caveat.push_str(&format!(
            "; a transcript folder held over {MAX_LISTED} names, only that many were looked at"
        ));
    }
    let left_out = skipped + cut;
    if left_out > 0 {
        caveat.push_str(&format!(
            "; {MAX_EVENT_READS} event files were read, {left_out} session(s) were not checked in full"
        ));
    }

    let mut out = Vec::new();
    let total: usize = counts.iter().map(|c| c.0).sum();
    let missing: usize = counts.iter().map(|c| c.1).sum();
    if missing > 0 {
        let by_source: Vec<String> = sources
            .iter()
            .zip(&counts)
            .filter(|(_, c)| c.1 > 0)
            .map(|(s, c)| {
                format!(
                    "{}: {}{}",
                    s.label,
                    c.1,
                    if s.hooked { "" } else { " (hooks incomplete)" }
                )
            })
            .collect();
        let unhooked = sources
            .iter()
            .zip(&counts)
            .any(|(s, c)| c.1 > 0 && !s.hooked);
        // Its transcript does not say whether hooks were on, so a program
        // that switches them off looks like a hook that does not run.
        let codex = sources
            .iter()
            .zip(&counts)
            .any(|(s, c)| c.1 > 0 && s.format == Format::Codex);
        out.push(format!(
            "capture: {missing} of {total} recent session(s) have no events ({}{caveat}) — {}",
            by_source.join(", "),
            if unhooked {
                "run quipu install?"
            } else if codex {
                "the hooks are installed: does `quipu hook` run, or did a program start codex without hooks (`--ignore-user-config`, `--disable hooks`)?"
            } else {
                "the hooks are installed: does `quipu hook` run?"
            }
        ));
        examples.sort_by_key(|e| std::cmp::Reverse(e.0));
        out.push(format!(
            "capture: newest without events: {}",
            examples
                .iter()
                .take(3)
                .map(|e| e.1.as_str())
                .collect::<Vec<_>>()
                .join("; ")
        ));
    }

    let mut problems: Vec<(&str, &str, usize)> = Vec::new();
    for (agent, problem, _) in &partial {
        match problems
            .iter_mut()
            .find(|(a, p, _)| a == agent && p == problem)
        {
            Some(found) => found.2 += 1,
            None => problems.push((*agent, *problem, 1)),
        }
    }
    problems.retain(|(agent, problem, n)| match *problem {
        "no prompts" => *n >= MIN_NO_PROMPTS,
        "no tool calls" => *n >= MIN_NO_TOOLS,
        // A turn cut off by Esc or an error, in an older install, ends
        // without one: only most sessions lacking it is a broken format.
        _ => *n >= MIN_NO_ENDS && *n * 2 > ends_looked.get(agent).copied().unwrap_or(0),
    });
    problems.sort();
    if !problems.is_empty() {
        let sessions: HashSet<&String> = partial
            .iter()
            .filter(|(a, p, _)| problems.iter().any(|(pa, pp, _)| pa == a && pp == p))
            .map(|(_, _, s)| s)
            .collect();
        let mut by_agent: Vec<(&str, Vec<String>)> = Vec::new();
        for (agent, problem, n) in &problems {
            let text = if *problem == "no turn ends" {
                format!(
                    "{n} of {} {problem}",
                    ends_looked.get(agent).copied().unwrap_or(0)
                )
            } else {
                format!("{n} {problem}")
            };
            match by_agent.iter_mut().find(|(a, _)| a == agent) {
                Some((_, list)) => list.push(text),
                None => by_agent.push((*agent, vec![text])),
            }
        }
        out.push(format!(
            "format: {} session(s) captured only partially ({}{caveat}) — did an agent change its hook payload?",
            sessions.len(),
            by_agent
                .iter()
                .map(|(a, list)| format!("{a}: {}", list.join(", ")))
                .collect::<Vec<_>>()
                .join("; ")
        ));
    }
    // Silence means that every session was checked.
    if out.is_empty() && left_out > 0 {
        out.push(format!(
            "capture: {left_out} of {} recent session(s) not checked in full: {MAX_EVENT_READS} event files were read",
            total + skipped
        ));
    }
    out
}

/// When the space was made, where the system keeps that.
fn created(space_dir: &Path) -> Option<u64> {
    fs::metadata(space_dir)
        .and_then(|m| m.created())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
}

fn modified(meta: &fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs())
}

/// The entries of a folder, at most `max`; `over` is set when
/// there were more.
fn listed(dir: &Path, max: usize, over: &Cell<bool>) -> Vec<fs::DirEntry> {
    let mut entries: Vec<fs::DirEntry> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .take(max + 1)
        .flatten()
        .collect();
    if entries.len() > max {
        over.set(true);
        entries.truncate(max);
    }
    entries
}

fn subdirs(dir: &Path, over: &Cell<bool>) -> Vec<PathBuf> {
    listed(dir, MAX_LISTED, over)
        .into_iter()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.path())
        .collect()
}

fn files_with(
    dir: &Path,
    ext: &str,
    max: usize,
    over: &Cell<bool>,
) -> Vec<(PathBuf, fs::DirEntry)> {
    listed(dir, max, over)
        .into_iter()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| (e.path(), e))
        .filter(|(p, _)| p.extension().is_some_and(|x| x == ext))
        .collect()
}

/// The transcripts changed since `since`: (source, path, modified).
/// `over` is set when a folder held more names than were listed.
fn transcripts(sources: &[Source], since: u64, over: &Cell<bool>) -> Vec<(usize, PathBuf, u64)> {
    let mut out = Vec::new();
    let mut add = |at: usize, dir: &Path| {
        for (path, entry) in files_with(dir, "jsonl", MAX_LISTED, over) {
            // A sub-agent's own file (older Claude Code kept them here).
            if path
                .file_stem()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.starts_with("agent-"))
            {
                continue;
            }
            let changed = entry.metadata().map_or(0, |m| modified(&m));
            if changed >= since {
                out.push((at, path, changed));
            }
        }
    };
    for (at, source) in sources.iter().enumerate() {
        match source.format {
            Format::Claude => {
                for dir in subdirs(&source.root, over) {
                    add(at, &dir);
                }
            }
            Format::Codex => {
                // Day folders are in local time: a margin of two days.
                let from = time::iso_utc(since.saturating_sub(2 * 86_400))[..10].to_string();
                let name = |p: &Path| {
                    p.file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default()
                };
                for year in subdirs(&source.root, over) {
                    for month in subdirs(&year, over) {
                        for day in subdirs(&month, over) {
                            let key = format!("{}-{}-{}", name(&year), name(&month), name(&day));
                            if key >= from {
                                add(at, &day);
                            }
                        }
                    }
                }
            }
        }
    }
    out
}

/// The last `bytes` of a file, and whether that is all of it.
fn tail(path: &Path, bytes: u64) -> Option<(String, bool)> {
    let mut file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let from = len.saturating_sub(bytes);
    file.seek(SeekFrom::Start(from)).ok()?;
    let mut buf = Vec::new();
    file.take(bytes).read_to_end(&mut buf).ok()?;
    Some((String::from_utf8_lossy(&buf).into_owned(), from == 0))
}

/// The first `bytes` of a file.
fn head(path: &Path, bytes: u64) -> Option<String> {
    let mut buf = Vec::new();
    File::open(path)
        .ok()?
        .take(bytes)
        .read_to_end(&mut buf)
        .ok()?;
    Some(String::from_utf8_lossy(&buf).into_owned())
}

/// The complete lines of a tail: the first is cut unless the tail is the
/// whole file.
fn whole_lines(text: &str, whole: bool) -> impl Iterator<Item = &str> {
    text.lines().skip(usize::from(!whole))
}

/// The string value of the first `"key":"…"` in `text`, which may be cut
/// short after it: the compact JSON the agents and the spool write.
fn string_field(text: &str, key: &str) -> Option<String> {
    let pattern = format!("\"{key}\":\"");
    let start = text.find(&pattern)? + pattern.len() - 1;
    let rest = &text[start..];
    let mut escaped = false;
    for (i, c) in rest.char_indices().skip(1) {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '"' => return json::parse(&rest[..=i]).ok()?.as_str().map(str::to_string),
            _ => {}
        }
    }
    None
}

/// A tool name Claude Code's `PostToolUse` hook is installed for.
fn hooked_tool(name: &str) -> bool {
    agents::TOOLS
        .trim_start_matches("^(")
        .trim_end_matches(")$")
        .split('|')
        .any(|alt| match alt.strip_suffix(".+") {
            Some(prefix) => name.len() > prefix.len() && name.starts_with(prefix),
            None => alt == name,
        })
        // The memory's own tools are never captured.
        && !name.starts_with("mcp__quipu__")
}

/// What Claude Code writes as the person's words after Esc. No prompt hook
/// runs at it.
fn interrupted(text: &str) -> bool {
    text.starts_with("[Request interrupted by user")
}

/// Text that may be Claude Code's own and not a typed prompt: a local command
/// and its output, a reminder, a notice. Most of it runs no hook, so none of
/// it counts as a prompt that should have been captured.
fn markup(text: &str) -> bool {
    text.trim_start().starts_with('<')
}

/// One Claude Code session, from the end of its transcript. Bookkeeping
/// lines (costs, titles, links) are appended long after a session ends, so
/// the last activity is the last prompt, tool result or answer, not the
/// file's time.
fn claude_seen(path: &Path, since: u64) -> Option<Seen> {
    let session = path.file_stem()?.to_str()?.to_string();
    let mut found = None;
    for bytes in [TAIL_FIRST, TAIL_LAST] {
        let (text, whole) = tail(path, bytes)?;
        let mut seen = Seen {
            session: session.clone(),
            ..Seen::default()
        };
        // Whether the read goes back to the start of the window.
        let mut all = whole;
        // Calls of hooked tools, so that their results can be told apart.
        let mut calls: HashSet<String> = HashSet::new();
        for line in whole_lines(&text, whole) {
            if !line.contains("\"timestamp\"") {
                continue;
            }
            let Ok(entry) = json::parse(line) else {
                continue;
            };
            let Some(at) = entry.str_at("timestamp").and_then(time::parse_iso_utc) else {
                continue;
            };
            let flag = |key: &str| entry.get(key) == Some(&Value::Bool(true));
            let message = entry.get("message");
            let content = message.and_then(|m| m.get("content"));
            let blocks = content.and_then(Value::as_array).unwrap_or(&[]);
            let mark = match entry.str_at("type") {
                Some("user") if flag("isMeta") || flag("isCompactSummary") => continue,
                Some("user") => {
                    let typed = match content {
                        Some(Value::Str(text)) => !markup(text),
                        _ => blocks.iter().any(|b| {
                            b.str_at("type") == Some("text")
                                && b.str_at("text").is_some_and(|t| !markup(t))
                        }),
                    };
                    let results: Vec<&str> = blocks
                        .iter()
                        .filter(|b| b.str_at("type") == Some("tool_result"))
                        .filter_map(|b| b.str_at("tool_use_id"))
                        .collect();
                    let stopped = blocks
                        .iter()
                        .any(|b| b.str_at("text").is_some_and(interrupted));
                    if stopped {
                        Mark::Other
                    } else if typed {
                        Mark::Prompt
                    } else if results.iter().any(|id| calls.contains(*id)) {
                        Mark::Tool
                    } else if !results.is_empty() {
                        Mark::Other
                    } else {
                        continue;
                    }
                }
                Some("assistant") => {
                    for block in blocks {
                        if block.str_at("type") == Some("tool_use")
                            && block.str_at("name").is_some_and(hooked_tool)
                            && let Some(id) = block.str_at("id")
                        {
                            calls.insert(id.to_string());
                        }
                    }
                    // An answer that broke off while the model thought also
                    // says `end_turn`, and no `Stop` hook runs after it: only
                    // words end a turn.
                    let said = blocks.iter().any(|b| b.str_at("type") == Some("text"));
                    match message.and_then(|m| m.str_at("stop_reason")) {
                        Some("end_turn") if said => Mark::End,
                        _ => Mark::Other,
                    }
                }
                _ => continue,
            };
            if at >= seen.last {
                seen.last = at;
                if let Some(cwd) = entry.str_at("cwd").filter(|c| !c.is_empty()) {
                    seen.cwd = cwd.to_string();
                }
            } else if seen.cwd.is_empty()
                && let Some(cwd) = entry.str_at("cwd")
            {
                seen.cwd = cwd.to_string();
            }
            if at >= since {
                seen.mark(at, mark);
            } else {
                all = true;
            }
        }
        // After hours of broken connections the end may show no moment a hook
        // runs at: the longer read looks for the work before them.
        let hooked = seen.marks.iter().any(|m| m.1 != Mark::Other);
        if seen.last > 0 {
            found = Some(seen);
        }
        if hooked || all {
            break;
        }
    }
    found
}

/// Whether `id` is a UUID as Codex writes them.
fn uuid_like(id: &str) -> bool {
    id.len() == 36
        && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
        && id.matches('-').count() == 4
}

/// One Codex session: its id ends the file name, its folder is in the first
/// line, its activity in the last ones. A turn starts (`task_started`, or
/// `user_message` in older versions) where the prompt hook fires and ends
/// (`task_complete`) where the stop hook does; Codex names its tools
/// otherwise than its hook, so tool results are only activity. A turn that
/// was interrupted or failed runs no stop hook: only its start tells when
/// its event was written. So the short read is enough only if it shows a
/// start or a good end, and nothing that failed.
fn codex_seen(path: &Path, since: u64) -> Option<Seen> {
    let stem = path.file_stem()?.to_str()?;
    let first = head(path, CODEX_HEAD)?;
    let session = stem
        .get(stem.len().checked_sub(36)?..)
        .filter(|id| uuid_like(id))
        .map(str::to_string)
        .or_else(|| string_field(&first, "id"))?;
    let cwd = string_field(&first, "cwd").unwrap_or_default();
    let mut found = None;
    for bytes in [TAIL_FIRST, TAIL_LAST] {
        let (text, whole) = tail(path, bytes)?;
        let mut seen = Seen {
            session: session.clone(),
            cwd: cwd.clone(),
            ..Seen::default()
        };
        let mut answered = false;
        // Whether the read goes back to the start of the window.
        let mut all = whole;
        for line in whole_lines(&text, whole) {
            let Ok(entry) = json::parse(line) else {
                continue;
            };
            let Some(at) = entry.str_at("timestamp").and_then(time::parse_iso_utc) else {
                continue;
            };
            if entry.str_at("type") == Some("session_meta") {
                continue;
            }
            seen.last = seen.last.max(at);
            if at < since {
                all = true;
                continue;
            }
            let payload = entry.get("payload");
            let inner = payload.and_then(|p| p.str_at("type"));
            let mark = match (entry.str_at("type"), inner) {
                (Some("event_msg"), Some("task_started" | "user_message")) => Mark::Prompt,
                (Some("event_msg"), Some("task_complete")) => {
                    let error = payload.and_then(|p| p.get("error"));
                    if error.is_some_and(|e| *e != Value::Null) {
                        seen.failed = true;
                        Mark::Other
                    } else {
                        Mark::End
                    }
                }
                (Some("response_item"), Some(kind)) => {
                    answered |= kind == "reasoning"
                        || kind.ends_with("_call")
                        || payload.and_then(|p| p.str_at("role")) == Some("assistant");
                    Mark::Other
                }
                _ => Mark::Other,
            };
            seen.mark(at, mark);
        }
        let hooked = seen.count(Mark::Prompt) + seen.count(Mark::End) > 0;
        let enough = all || (hooked && !seen.failed);
        seen.failed &= all && !answered && seen.count(Mark::End) == 0;
        if seen.last > 0 {
            found = Some(seen);
        }
        if enough {
            break;
        }
    }
    found
}

/// When an event file was written, from its name (the spool names files by
/// the nanosecond).
fn written_at(path: &Path) -> Option<u64> {
    let stem = path.file_stem()?.to_str()?;
    let nanos: u128 = stem.get(..20)?.parse().ok()?;
    u64::try_from(nanos / 1_000_000_000).ok()
}

/// The event files of the window by when they were written, each read only
/// when asked about, and at most once.
struct Events {
    /// (written, path), oldest first.
    files: Vec<(u64, PathBuf)>,
    /// What was read of a file, by its place in `files`: session and kind.
    known: HashMap<usize, Option<(String, String)>>,
    reads: usize,
    /// A folder of events that wait held more than [`MAX_LISTED`] names.
    waiting_over: bool,
    /// The archive's days held more than [`MAX_ARCHIVED`] names.
    archive_over: bool,
    /// When the oldest event kept anywhere was written: sessions before it
    /// predate capture and are not counted as missed.
    began: Option<u64>,
}

impl Events {
    /// The archive's days from the day before `since`, and everything still
    /// in the spool, held by a drain, set aside or parked. Names only.
    fn list(space_dir: &Path, since: u64) -> Events {
        let events = space_dir.join(EVENTS_DIR);
        let (waiting_over, archive_over) = (Cell::new(false), Cell::new(false));
        let mut days: Vec<PathBuf> = subdirs(&events, &archive_over)
            .into_iter()
            .filter(|d| d.file_name().is_some_and(|n| n.len() == 10))
            .collect();
        days.sort();
        let spool = space_dir.join(space::SPOOL_DIR);
        let named = |dir: &Path, max: usize, over: &Cell<bool>| -> Vec<(u64, PathBuf)> {
            files_with(dir, "json", max, over)
                .into_iter()
                .filter_map(|(p, _)| Some((written_at(&p)?, p)))
                .collect()
        };
        let began = days
            .first()
            .and_then(|d| {
                // It may lie before the window: too many names there stop
                // nothing.
                let files = named(d, MAX_ARCHIVED, &Cell::new(false));
                // An imported session's events are older than the capture.
                let live = |f: &&(u64, PathBuf)| !crate::old_sessions::is_old(&f.1);
                files.iter().filter(live).map(|f| f.0).min()
            })
            .or_else(|| {
                let files = named(&spool, MAX_LISTED, &waiting_over);
                let live = |f: &&(u64, PathBuf)| !crate::old_sessions::is_old(&f.1);
                files.iter().filter(live).map(|f| f.0).min()
            });
        let from = time::iso_utc(since.saturating_sub(86_400))[..10].to_string();
        let mut dirs = subdirs(&spool, &waiting_over);
        dirs.push(spool);
        dirs.extend(subdirs(&space_dir.join(PARKED_DIR), &waiting_over));
        let mut files: Vec<(u64, PathBuf)> = dirs
            .iter()
            .flat_map(|d| named(d, MAX_LISTED, &waiting_over))
            .collect();
        let mut room = MAX_ARCHIVED;
        for day in days.iter().filter(|d| {
            d.file_name()
                .is_some_and(|n| n.to_string_lossy().as_ref() >= from.as_str())
        }) {
            let found = named(day, room, &archive_over);
            if archive_over.get() {
                break;
            }
            room -= found.len();
            files.extend(found);
        }
        files.sort();
        Events {
            files,
            known: HashMap::new(),
            reads: 0,
            waiting_over: waiting_over.get(),
            archive_over: archive_over.get(),
            began,
        }
    }

    /// The session and kind of the file at `index`; `None` once the reads
    /// are spent.
    fn read(&mut self, index: usize) -> Option<&Option<(String, String)>> {
        if !self.known.contains_key(&index) {
            if self.reads >= MAX_EVENT_READS {
                return None;
            }
            self.reads += 1;
            let what = head(&self.files[index].1, EVENT_HEAD).and_then(|text| {
                Some((
                    string_field(&text, "session_id")?,
                    string_field(&text, "kind")?,
                ))
            });
            self.known.insert(index, what);
        }
        self.known.get(&index)
    }

    /// Whether `session` left an event near one of `marks`: of any kind, or
    /// with `only`, near that kind of moment and of the kind it should have
    /// left. The newest `tries` distinct moments are tried. `None` when the
    /// reads ran out before an answer.
    fn found(
        &mut self,
        session: &str,
        marks: &[(u64, Mark)],
        only: Option<Mark>,
        tries: usize,
    ) -> Option<bool> {
        let kinds = only.unwrap_or(Mark::Other).kinds();
        // The distinct moments, newest first, then `tries` of them spread
        // from the newest to the oldest: a session whose hook stopped
        // part-way still shows its early events.
        let mut moments: Vec<(u64, Mark)> = Vec::new();
        for &(at, mark) in marks.iter().rev() {
            if !only.is_some_and(|o| o != mark) && !moments.iter().any(|m| m.0 == at) {
                moments.push((at, mark));
            }
        }
        let picked: Vec<(u64, Mark)> = if moments.len() <= tries || tries < 2 {
            moments.into_iter().take(tries.max(1)).collect()
        } else {
            (0..tries)
                .map(|i| moments[i * (moments.len() - 1) / (tries - 1)])
                .collect()
        };
        for (at, mark) in picked {
            let before = if mark == Mark::End {
                END_BEFORE_SECS
            } else {
                BEFORE_SECS
            };
            let from = at.saturating_sub(before);
            let start = self.files.partition_point(|f| f.0 < from);
            let mut index = start;
            while index < self.files.len() && self.files[index].0 <= at + AFTER_SECS {
                if let Some((s, kind)) = self.read(index)?
                    && s == session
                    && kinds.contains(&kind.as_str())
                {
                    return Some(true);
                }
                index += 1;
            }
        }
        Some(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capture::{Event, Kind};

    fn quoted(text: &str) -> String {
        json::to_string(&Value::Str(text.to_string()))
    }

    /// Where Codex keeps a session of that day. A fixed day would leave the
    /// window that is looked at, and the test would check nothing.
    fn day_folder(at: u64) -> String {
        time::iso_utc(at)[..10].replace('-', "/")
    }

    fn iso(at: u64) -> String {
        // Milliseconds, as the agents write them.
        format!("{}.123Z", &time::iso_utc(at)[..19])
    }

    fn claude_prompt(at: u64, cwd: &str, text: &str) -> String {
        format!(
            r#"{{"parentUuid":null,"isSidechain":false,"type":"user","message":{{"role":"user","content":{}}},"uuid":"u","timestamp":"{}","cwd":{},"sessionId":"s"}}"#,
            quoted(text),
            iso(at),
            quoted(cwd)
        )
    }

    /// An answer that calls `tools` (ids `t0`, `t1`, …), or ends the turn.
    fn claude_answer(at: u64, cwd: &str, tools: &[&str]) -> String {
        let blocks: Vec<String> = tools
            .iter()
            .enumerate()
            .map(|(i, t)| format!(r#"{{"type":"tool_use","id":"t{i}","name":"{t}","input":{{}}}}"#))
            .chain([r#"{"type":"text","text":"Done."}"#.to_string()])
            .collect();
        let stop = if tools.is_empty() {
            "end_turn"
        } else {
            "tool_use"
        };
        format!(
            r#"{{"type":"assistant","message":{{"role":"assistant","content":[{}],"stop_reason":"{stop}"}},"timestamp":"{}","cwd":{}}}"#,
            blocks.join(","),
            iso(at),
            quoted(cwd)
        )
    }

    fn claude_result(at: u64, cwd: &str, id: &str) -> String {
        format!(
            r#"{{"type":"user","message":{{"role":"user","content":[{{"type":"tool_result","tool_use_id":"{id}","content":"ok"}}]}},"timestamp":"{}","cwd":{}}}"#,
            iso(at),
            quoted(cwd)
        )
    }

    fn claude_transcript(dir: &Path, session: &str, lines: &[String]) -> PathBuf {
        fs::create_dir_all(dir).unwrap();
        let path = dir.join(format!("{session}.jsonl"));
        fs::write(&path, lines.join("\n") + "\n").unwrap();
        path
    }

    #[test]
    fn a_field_is_read_from_cut_json_in_both_path_styles() {
        let text = r#"{"v":1,"agent":"claude","kind":"prompt","session_id":"ab-1","cwd":"C:\\Users\\me\\work","input":"cut her"#;
        assert_eq!(
            string_field(text, "cwd").as_deref(),
            Some(r"C:\Users\me\work")
        );
        assert_eq!(string_field(text, "kind").as_deref(), Some("prompt"));
        assert_eq!(string_field(text, "session_id").as_deref(), Some("ab-1"));
        let posix = r#"{"cwd":"/Users/me/a \"b\"","x":1}"#;
        assert_eq!(
            string_field(posix, "cwd").as_deref(),
            Some("/Users/me/a \"b\"")
        );
        assert_eq!(
            string_field(text, "input"),
            None,
            "a value cut short is none"
        );
        assert_eq!(string_field(text, "output"), None);
    }

    #[test]
    fn a_claude_transcript_is_read_from_its_end() {
        let root = crate::newfile::scratch("coverage-claude");
        let now = time::now_secs();
        for cwd in [r"C:\Users\me\proj", "/Users/me/proj"] {
            let lines = vec![
                r#"{"type":"derived-from","v":1,"sessionId":"s"}"#.to_string(),
                claude_prompt(now - 9 * 86_400, cwd, "old work"),
                claude_prompt(now - 600, cwd, "fix the test"),
                claude_answer(
                    now - 590,
                    cwd,
                    &["Edit", "TodoWrite", "mcp__quipu__mem_search"],
                ),
                claude_result(now - 585, cwd, "t0"),
                claude_result(now - 584, cwd, "t1"),
                claude_answer(now - 580, cwd, &[]),
                // A local command and a meta line run no hook.
                claude_prompt(now - 60, cwd, "<command-name>/cost</command-name>"),
                format!(
                    r#"{{"type":"user","isMeta":true,"message":{{"role":"user","content":"caveat"}},"timestamp":"{}","cwd":"elsewhere"}}"#,
                    iso(now - 50)
                ),
                // Bookkeeping appended later.
                r#"{"type":"cost-state","sessionId":"s","totalCostUSD":1.5}"#.to_string(),
            ];
            let path = claude_transcript(&root, "abc-123", &lines);
            let seen = claude_seen(&path, now - WINDOW_SECS).unwrap();
            assert_eq!(
                seen,
                Seen {
                    session: "abc-123".into(),
                    cwd: cwd.into(),
                    last: now - 580,
                    marks: vec![
                        (now - 600, Mark::Prompt),
                        (now - 590, Mark::Other),
                        (now - 585, Mark::Tool),
                        (now - 584, Mark::Other),
                        (now - 580, Mark::End),
                    ],
                    failed: false,
                }
            );
        }
        // Bookkeeping longer than the first tail read: the second finds it.
        let cwd = "/Users/me/proj";
        let long = format!(
            r#"{{"type":"cost-state","pad":"{}"}}"#,
            "x".repeat(80 * 1024)
        );
        let path = claude_transcript(
            &root,
            "long",
            &[claude_prompt(now - 300, cwd, "hello"), long],
        );
        assert_eq!(claude_seen(&path, 0).unwrap().last, now - 300);
        // Nothing but bookkeeping: unknown, not "missing".
        let path = claude_transcript(
            &root,
            "empty",
            &[r#"{"type":"mode","mode":"normal"}"#.into()],
        );
        assert_eq!(claude_seen(&path, 0), None);
    }

    #[test]
    fn an_imported_session_does_not_move_the_start_of_capture_back() {
        let space = crate::newfile::scratch("coverage-began");
        let day = space.join(EVENTS_DIR).join("2026-12-20");
        fs::create_dir_all(&day).unwrap();
        fs::write(
            day.join(format!("{:020}-1-0000-old.json", 1_000_000_000u128)),
            "",
        )
        .unwrap();
        fs::write(
            day.join(format!("{:020}-1-0000.json", 9_000_000_000u128)),
            "",
        )
        .unwrap();
        assert_eq!(Events::list(&space, 0).began, Some(9));
    }

    #[test]
    fn a_codex_rollout_gives_its_id_folder_and_turns() {
        let root = crate::newfile::scratch("coverage-codex");
        let now = time::now_secs();
        let id = "01a24094-b485-7ea3-805c-46518557a960";
        for cwd in [r"G:\projects\foundry", "/Users/me/foundry"] {
            let lines = [
                format!(
                    r#"{{"timestamp":"{}","type":"session_meta","payload":{{"session_id":"{id}","id":"{id}","cwd":{},"base_instructions":{{"text":"long"}}}}}}"#,
                    iso(now - 400),
                    quoted(cwd)
                ),
                format!(
                    r#"{{"timestamp":"{}","type":"event_msg","payload":{{"type":"task_started"}}}}"#,
                    iso(now - 395)
                ),
                format!(
                    r#"{{"timestamp":"{}","type":"response_item","payload":{{"type":"function_call","name":"shell"}}}}"#,
                    iso(now - 390)
                ),
                format!(
                    r#"{{"timestamp":"{}","type":"event_msg","payload":{{"type":"task_complete"}}}}"#,
                    iso(now - 380)
                ),
            ];
            let path = root.join(format!("rollout-2026-12-04T13-23-37-{id}.jsonl"));
            fs::write(&path, lines.join("\n")).unwrap();
            let seen = codex_seen(&path, now - WINDOW_SECS).unwrap();
            assert_eq!(
                (seen.session.as_str(), seen.cwd.as_str(), seen.last),
                (id, cwd, now - 380)
            );
            assert_eq!(
                seen.marks,
                [
                    (now - 395, Mark::Prompt),
                    (now - 390, Mark::Other),
                    (now - 380, Mark::End)
                ]
            );
        }
    }

    /// A space and two Claude sources in a scratch folder.
    struct World {
        root: PathBuf,
        space: PathBuf,
        sources: Vec<Source>,
        now: u64,
        n: u64,
    }

    impl World {
        fn new(name: &str) -> World {
            let root = crate::newfile::scratch(name);
            let space = root.join("space");
            fs::create_dir_all(space.join("spool")).unwrap();
            let sources = vec![
                Source {
                    label: "claude".into(),
                    format: Format::Claude,
                    root: root.join("home/.claude/projects"),
                    hooked: true,
                },
                Source {
                    label: "claude account 356dac96".into(),
                    format: Format::Claude,
                    root: root.join("monocode/projects"),
                    hooked: false,
                },
            ];
            let mut world = World {
                root,
                space,
                sources,
                now: time::now_secs(),
                n: 0,
            };
            // Capture began long ago.
            world.event("ancient", Kind::Prompt, world.now - 30 * 86_400);
            world
        }

        fn folder(&self, name: &str) -> String {
            let dir = self.root.join(name);
            fs::create_dir_all(&dir).unwrap();
            dir.to_string_lossy().into_owned()
        }

        /// An event, archived on its day, every third one still in the spool.
        fn event(&mut self, session: &str, kind: Kind, at: u64) {
            self.n += 1;
            let dir = if self.n.is_multiple_of(3) {
                self.space.join("spool")
            } else {
                self.space.join(EVENTS_DIR).join(&time::iso_utc(at)[..10])
            };
            fs::create_dir_all(&dir).unwrap();
            let event = Event {
                agent: "claude".into(),
                kind,
                session: session.into(),
                cwd: "/somewhere".into(),
                at,
                ..Event::default()
            };
            // Written a moment after the transcript's line.
            let name = format!(
                "{:020}-1-{:04x}.json",
                u128::from(at + 1) * 1_000_000_000,
                self.n
            );
            fs::write(dir.join(name), event.to_json()).unwrap();
        }

        /// A session's transcript: a prompt at `at - 30`, calls of `tools`
        /// with results at `at - 20`, the turn's end at `at`.
        fn session(&self, source: usize, session: &str, cwd: &str, at: u64, tools: &[&str]) {
            let mut lines = vec![claude_prompt(at - 30, cwd, "do it")];
            if !tools.is_empty() {
                lines.push(claude_answer(at - 25, cwd, tools));
                for i in 0..tools.len() {
                    lines.push(claude_result(at - 20, cwd, &format!("t{i}")));
                }
            }
            lines.push(claude_answer(at, cwd, &[]));
            claude_transcript(&self.sources[source].root.join("C--proj"), session, &lines);
        }

        /// The events of a whole session as [`World::session`] writes it.
        fn captured(&mut self, session: &str, at: u64) {
            self.event(session, Kind::Prompt, at - 30);
            self.event(session, Kind::Change, at - 20);
            self.event(session, Kind::TurnEnd, at);
        }

        fn check(&self, fences: &Fences) -> Vec<String> {
            check(&self.space, &self.sources, fences, self.now)
        }
    }

    fn no_fences() -> Fences {
        Fences {
            deny_remotes: Vec::new(),
            deny_paths: Vec::new(),
            private: Vec::new(),
        }
    }

    #[test]
    fn whole_capture_says_nothing() {
        let mut w = World::new("coverage-whole");
        let proj = w.folder("proj");
        for (i, s) in ["a", "b", "c", "d"].iter().enumerate() {
            let at = w.now - 3600 * (i as u64 + 1);
            w.session(0, s, &proj, at, &["Edit", "Read", "Bash"]);
            w.captured(s, at);
        }
        // A turn cut off now and then has no end.
        let at = w.now - 7 * 3600;
        w.session(1, "cut", &proj, at, &[]);
        w.event("cut", Kind::Prompt, at - 30);
        // Other sessions' events in between change nothing.
        for i in 0..50 {
            w.event(&format!("other-{i}"), Kind::Touch, w.now - 3600 - i);
        }
        assert_eq!(w.check(&no_fences()), Vec::<String>::new());
    }

    #[test]
    fn sessions_without_events_are_counted_by_source_unless_fenced() {
        let mut w = World::new("coverage-missing");
        let proj = w.folder("proj");
        let work = w.folder("work/client");
        let private = w.folder("quipu-home/personal/state/claude-work");
        let now = w.now;
        let hour = |n: u64| now - n * 3600;
        // Captured.
        w.session(0, "kept", &proj, hour(1), &[]);
        w.event("kept", Kind::Prompt, hour(1) - 30);
        w.event("kept", Kind::TurnEnd, hour(1));
        // Missing: one in each source; the same id in both is one session.
        w.session(1, "lost-1", &proj, hour(2), &[]);
        w.session(1, "lost-2", &proj, hour(3), &[]);
        w.session(0, "lost-1", &proj, hour(2), &[]);
        // Not this space's, or not to be captured: work, the memory's own
        // runs, a session the hook refused part-way, one from before the
        // window, one that is still being written.
        w.session(0, "work", &work, hour(4), &[]);
        w.session(1, "own", &private, hour(4), &[]);
        w.session(0, "refused", &proj, hour(5), &[]);
        fs::create_dir_all(w.space.join("state/denied")).unwrap();
        fs::write(w.space.join("state/denied/refused"), "").unwrap();
        w.session(0, "old", &proj, w.now - 8 * 86_400, &[]);
        w.session(0, "now", &proj, w.now - 10, &[]);

        let fences = Fences {
            deny_remotes: Vec::new(),
            deny_paths: vec![w.root.join("work").to_string_lossy().into_owned()],
            private: vec![w.root.join("quipu-home").to_string_lossy().into_owned()],
        };
        let lines = w.check(&fences);
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert!(
            lines[0].starts_with(
                "capture: 2 of 3 recent session(s) have no events (claude: 1, claude account 356dac96: 1 (hooks incomplete)) — run quipu install?"
            ),
            "{lines:?}"
        );
        assert!(
            lines[1].contains("claude lost-1 in ")
                && lines[1].contains("claude account 356dac96 lost-2"),
            "{lines:?}"
        );

        // With every source hooked, the hint is about the hook itself.
        w.sources[1].hooked = true;
        let lines = w.check(&fences);
        assert!(lines[0].ends_with("does `quipu hook` run?"), "{lines:?}");
    }

    #[test]
    fn a_session_whose_hook_stopped_part_way_is_not_called_missing() {
        let mut w = World::new("coverage-part-way");
        let proj = w.folder("proj");
        // Twelve turns ten minutes apart; only the first prompt was captured.
        let first = w.now - 5 * 3600;
        let mut lines = Vec::new();
        for turn in 0..12 {
            let at = first + turn * 600;
            lines.push(claude_prompt(at, &proj, "go on"));
            lines.push(claude_answer(at + 5, &proj, &[]));
        }
        claude_transcript(&w.sources[0].root.join("C--proj"), "partway", &lines);
        w.event("partway", Kind::Prompt, first);
        let lines = w.check(&no_fences());
        assert!(
            lines.iter().all(|l| !l.contains("have no events")),
            "{lines:?}"
        );
    }

    #[test]
    fn a_codex_turn_whose_stop_hook_ran_long_before_task_complete_is_captured() {
        let mut w = World::new("coverage-codex-late-end");
        let proj = w.folder("proj");
        w.sources.push(Source {
            label: "codex".into(),
            format: Format::Codex,
            root: w.root.join("home/.codex/sessions"),
            hooked: true,
        });
        let id = "01a27f82-9d87-7580-80df-cf2e6ebf97a5";
        let end = w.now - 3600;
        // The start is far above the tail that is read first, so only the end is seen.
        let mut lines = vec![
            format!(
                r#"{{"timestamp":"{}","type":"session_meta","payload":{{"id":"{id}","cwd":{}}}}}"#,
                iso(end - 80),
                quoted(&proj)
            ),
            format!(
                r#"{{"timestamp":"{}","type":"event_msg","payload":{{"type":"task_started"}}}}"#,
                iso(end - 78)
            ),
        ];
        let filler = "x".repeat(1000);
        for _ in 0..(TAIL_FIRST as usize / 1000 + 10) {
            lines.push(format!(
                r#"{{"timestamp":"{}","type":"response_item","payload":{{"type":"message","text":"{filler}"}}}}"#,
                iso(end - 70)
            ));
        }
        lines.push(format!(
            r#"{{"timestamp":"{}","type":"event_msg","payload":{{"type":"task_complete"}}}}"#,
            iso(end)
        ));
        let dir = w.sources[2].root.join(day_folder(w.now));
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join(format!("rollout-2026-12-16T18-39-56-{id}.jsonl")),
            lines.join("\n"),
        )
        .unwrap();
        // The stop hook ran 76 s before Codex wrote task_complete.
        w.event(id, Kind::Prompt, end - 76);
        w.event(id, Kind::TurnEnd, end - 76);
        let lines = w.check(&no_fences());
        assert!(
            lines.iter().all(|l| !l.contains("have no events")),
            "{lines:?}"
        );
    }

    #[test]
    fn a_codex_session_failed_only_if_nothing_was_answered_in_the_window() {
        let root = crate::newfile::scratch("coverage-codex-failed");
        let now = time::now_secs();
        let since = now - WINDOW_SECS;
        let (old, new) = (since - 86_400, now - 3600);
        let start = r#"{"type":"task_started"}"#;
        let fail = r#"{"type":"task_complete","last_agent_message":null,"error":{"message":"no"}}"#;
        let good = r#"{"type":"task_complete","last_agent_message":"ok","error":null}"#;
        let abort = r#"{"type":"turn_aborted"}"#;
        let think = r#"{"type":"reasoning"}"#;
        let short = format!(
            r#"{{"type":"message","role":"user","text":"{}"}}"#,
            "x".repeat(TAIL_FIRST as usize)
        );
        let long = short.replace('x', &"x".repeat((TAIL_LAST / TAIL_FIRST) as usize));
        let id = "01a27f82-9d87-7580-80df-cf2e6ebf97a5";
        let path = root.join(format!("rollout-2026-12-16T18-39-56-{id}.jsonl"));
        for (turns, failed) in [
            (vec![(new, start), (new, fail)], true),
            (vec![(new, start), (new, think), (new, fail)], false),
            (vec![(new, start), (new, good)], false),
            (
                vec![(new, start), (new, fail), (new, start), (new, good)],
                false,
            ),
            // A good turn above the short read, and above the long one.
            (
                vec![
                    (new, start),
                    (new, good),
                    (new, &short),
                    (new, start),
                    (new, fail),
                ],
                false,
            ),
            (
                vec![
                    (new, start),
                    (new, good),
                    (new, &long),
                    (new, start),
                    (new, fail),
                ],
                false,
            ),
            // What came before the window says nothing of it.
            (
                vec![(old, start), (old, fail), (new, start), (new, abort)],
                false,
            ),
            (
                vec![
                    (old, start),
                    (old, think),
                    (old, good),
                    (new, start),
                    (new, fail),
                ],
                true,
            ),
        ] {
            let mut lines = vec![format!(
                r#"{{"timestamp":"{}","type":"session_meta","payload":{{"id":"{id}","cwd":"/r"}}}}"#,
                iso(turns[0].0)
            )];
            for (at, payload) in &turns {
                let kind = match payload.contains("reasoning") || payload.contains("role") {
                    true => "response_item",
                    false => "event_msg",
                };
                lines.push(format!(
                    r#"{{"timestamp":"{}","type":"{kind}","payload":{payload}}}"#,
                    iso(*at)
                ));
            }
            fs::write(&path, lines.join("\n")).unwrap();
            let seen = codex_seen(&path, since).unwrap();
            let shown: Vec<&str> = turns.iter().map(|t| &t.1[..t.1.len().min(60)]).collect();
            assert_eq!(seen.failed, failed, "{shown:?}");
        }
    }

    /// Codex 0.180 against a model that hangs, fails late or fails at once:
    /// the prompt hook ran in the first two, the stop hook in none.
    #[test]
    fn a_codex_turn_that_was_cut_short_or_failed_is_judged_by_its_start() {
        let mut w = World::new("coverage-codex-cut");
        let proj = w.folder("proj");
        w.sources.push(Source {
            label: "codex".into(),
            format: Format::Codex,
            root: w.root.join("home/.codex/sessions"),
            hooked: true,
        });
        let dir = w.sources[2].root.join(day_folder(w.now));
        fs::create_dir_all(&dir).unwrap();
        let start = w.now - 7200;
        let failed =
            r#"{"type":"task_complete","last_agent_message":null,"error":{"message":"timed out"}}"#;
        let aborted = r#"{"type":"turn_aborted","reason":"interrupted"}"#;
        let session = |id: &str, middle: &[String], last: &str, end: u64| {
            let line = |at: u64, kind: &str, payload: &str| {
                format!(
                    r#"{{"timestamp":"{}","type":"{kind}","payload":{payload}}}"#,
                    iso(at)
                )
            };
            let meta = format!(r#"{{"id":"{id}","cwd":{}}}"#, quoted(&proj));
            // The instructions and the memory: more than the short read.
            let filler = format!(
                r#"{{"type":"message","text":"{}"}}"#,
                "x".repeat(TAIL_FIRST as usize)
            );
            let mut lines = vec![
                line(start, "session_meta", &meta),
                line(start, "event_msg", r#"{"type":"task_started"}"#),
                line(start + 1, "response_item", &filler),
            ];
            lines.extend(middle.iter().map(|m| line(end, "response_item", m)));
            lines.push(line(end, "event_msg", last));
            let name = format!("rollout-2026-12-16T18-39-56-{id}.jsonl");
            fs::write(dir.join(name), lines.join("\n")).unwrap();
        };
        let id = |n: u32| format!("01a27f82-9d87-7580-80df-cf2e6ebf97a{n}");
        session(&id(1), &[], aborted, start + 14);
        w.event(&id(1), Kind::Prompt, start + 1);
        session(&id(2), &[], failed, start + 210);
        w.event(&id(2), Kind::Prompt, start + 1);
        // Failed at once: Codex was gone before the hook ran.
        session(&id(3), &[], failed, start + 1);
        // More moments than are kept: the start is not the one to go.
        let output = r#"{"type":"custom_tool_call_output"}"#.to_string();
        session(&id(4), &vec![output; MAX_MARKS + 1], aborted, start + 300);
        w.event(&id(4), Kind::Prompt, start + 1);
        assert_eq!(w.check(&no_fences()), Vec::<String>::new());
        // Turns that left nothing are still told of: an interrupted one, and
        // those that failed after the model had said or done something.
        session(&id(5), &[], aborted, start + 14);
        for (n, item) in [
            r#"{"type":"message","role":"assistant"}"#,
            r#"{"type":"custom_tool_call","name":"exec"}"#,
        ]
        .iter()
        .enumerate()
        {
            session(&id(6 + n as u32), &[item.to_string()], failed, start + 14);
        }
        let lines = w.check(&no_fences());
        assert!(
            lines[0].starts_with("capture: 3 of 6 recent session(s) have no events"),
            "{lines:?}"
        );
        // Codex may have been started without hooks: said beside the hook
        // itself, but not where the install is what is missing.
        let hint = "or did a program start codex without hooks (`--ignore-user-config`, `--disable hooks`)?";
        assert!(lines[0].ends_with(hint), "{lines:?}");
        w.sources[2].hooked = false;
        let lines = w.check(&no_fences());
        assert!(lines[0].ends_with("run quipu install?"), "{lines:?}");
    }

    #[test]
    fn a_claude_session_that_ends_in_broken_answers_is_judged_by_its_work() {
        let mut w = World::new("coverage-claude-broken");
        let proj = w.folder("proj");
        let start = w.now - 6 * 3600;
        let answer = |at: u64, block: &str, stop: &str| {
            format!(
                r#"{{"type":"assistant","message":{{"role":"assistant","content":[{block}],"stop_reason":"{stop}"}},"timestamp":"{}","cwd":{}}}"#,
                iso(at),
                quoted(&proj)
            )
        };
        // More than the short read between the work and the broken answers.
        let filler = format!(
            r#"{{"type":"api-request","pad":"{}"}}"#,
            "x".repeat(TAIL_FIRST as usize)
        );
        let esc = claude_prompt(start + 1800, &proj, "x").replace(
            r#""content":"x""#,
            r#""content":[{"type":"text","text":"[Request interrupted by user]"}]"#,
        );
        assert!(esc.contains("interrupted"), "{esc}");
        for session in ["kept", "late", "lost"] {
            let lines = [
                claude_prompt(start, &proj, "make the film"),
                filler.clone(),
                // Esc: written as the person's words, but no prompt.
                esc.clone(),
                // Cut off while it thought, then no connection at all.
                answer(
                    start + 3600,
                    r#"{"type":"thinking","thinking":""}"#,
                    "end_turn",
                ),
                answer(
                    start + 7200,
                    r#"{"type":"text","text":"API Error: Connection error."}"#,
                    "stop_sequence",
                ),
            ];
            claude_transcript(&w.sources[0].root.join("C--proj"), session, &lines);
        }
        w.event("kept", Kind::Prompt, start);
        // Installed after the prompt: only the failed end was captured.
        w.event("late", Kind::TurnEnd, start + 7200);
        let lines = w.check(&no_fences());
        assert!(
            lines[0].starts_with("capture: 1 of 3 recent session(s) have no events"),
            "{lines:?}"
        );
        assert!(lines[1].contains("claude lost in "), "{lines:?}");
    }

    #[test]
    fn a_crowded_spool_is_said_instead_of_read() {
        let w = World::new("coverage-crowded");
        // Not even events: any name counts towards the limit.
        for i in 0..=MAX_LISTED {
            fs::write(w.space.join("spool").join(format!("junk-{i}.tmp")), "").unwrap();
        }
        let lines = w.check(&no_fences());
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].contains("coverage not checked"), "{lines:?}");
        assert!(lines[0].contains("is the drain running?"), "{lines:?}");
    }

    #[test]
    fn sessions_the_reads_did_not_suffice_for_are_said() {
        let mut w = World::new("coverage-reads-spent");
        let cwd = w.folder("work");
        let at = w.now - 3 * 3600;
        // The newest has no events, and others wrote more at that time than
        // may be read; the older one is whole.
        w.session(0, "lost", &cwd, at, &[]);
        w.session(0, "kept", &cwd, at - 7200, &[]);
        w.captured("kept", at - 7200);
        // Written in the same second, they would be read in the folder's
        // order, which is not the same on every system.
        for (session, changed) in [("lost", at), ("kept", at - 7200)] {
            let path = w.sources[0].root.join(format!("C--proj/{session}.jsonl"));
            let changed = std::time::UNIX_EPOCH + std::time::Duration::from_secs(changed);
            let file = File::options().write(true).open(path).unwrap();
            file.set_modified(changed).unwrap();
        }
        for _ in 0..=MAX_EVENT_READS {
            w.event("other", Kind::Touch, at - 30);
        }
        let said = format!("not checked in full: {MAX_EVENT_READS} event files were read");
        let lines = w.check(&no_fences());
        assert_eq!(
            lines,
            [format!("capture: 2 of 2 recent session(s) {said}")],
            "{lines:?}"
        );
        // Captured, but its turn end is not found before the reads run out.
        w.event("lost", Kind::Prompt, at - 40);
        let lines = w.check(&no_fences());
        assert_eq!(
            lines,
            [format!("capture: 2 of 2 recent session(s) {said}")],
            "{lines:?}"
        );
    }

    #[test]
    fn a_busy_day_in_the_archive_does_not_stop_the_check() {
        let w = World::new("coverage-busy-day");
        let cwd = w.folder("work");
        let at = w.now - 3 * 86_400;
        w.session(0, "lost", &cwd, at, &[]);
        let day = w.space.join(EVENTS_DIR).join(&time::iso_utc(at)[..10]);
        fs::create_dir_all(&day).unwrap();
        for i in 0..=MAX_LISTED {
            fs::write(day.join(format!("junk-{i}.tmp")), "").unwrap();
        }
        let lines = w.check(&no_fences());
        assert!(
            lines.iter().any(|l| l.contains("1 of 1 recent session")),
            "{lines:?}"
        );
        // A crowded day from before the window stops nothing either.
        let before = w.now - 40 * 86_400;
        let old = w.space.join(EVENTS_DIR).join(&time::iso_utc(before)[..10]);
        fs::create_dir_all(&old).unwrap();
        for i in 0..=MAX_ARCHIVED {
            let name = format!("{:020}-1-{i:04x}.json", u128::from(before) * 1_000_000_000);
            fs::write(old.join(name), "").unwrap();
        }
        assert_eq!(w.check(&no_fences()), lines);
        for i in 0..=MAX_ARCHIVED {
            fs::write(day.join(format!("more-{i}.tmp")), "").unwrap();
        }
        let lines = w.check(&no_fences());
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].contains("coverage not checked"), "{lines:?}");
        assert!(!lines[0].contains("drain"), "{lines:?}");
    }

    #[test]
    fn sessions_before_capture_began_are_not_missed() {
        let root = crate::newfile::scratch("coverage-began");
        let space = root.join("space");
        let now = time::now_secs();
        let dir = space
            .join(EVENTS_DIR)
            .join(&time::iso_utc(now - 3600)[..10]);
        fs::create_dir_all(&dir).unwrap();
        let first = Event {
            agent: "claude".into(),
            kind: Kind::Prompt,
            session: "first".into(),
            cwd: "/x".into(),
            at: now - 3600,
            ..Event::default()
        };
        let name = format!("{:020}-1-0001.json", u128::from(now - 3600) * 1_000_000_000);
        fs::write(dir.join(name), first.to_json()).unwrap();
        let sources = vec![Source {
            label: "claude".into(),
            format: Format::Claude,
            root: root.join("projects"),
            hooked: true,
        }];
        let proj = root.join("proj");
        fs::create_dir_all(&proj).unwrap();
        let cwd = proj.to_string_lossy().into_owned();
        claude_transcript(
            &root.join("projects/p"),
            "earlier",
            &[claude_prompt(now - 2 * 86_400, &cwd, "before Quipu")],
        );
        assert_eq!(
            check(&space, &sources, &no_fences(), now),
            Vec::<String>::new()
        );
        claude_transcript(
            &root.join("projects/p"),
            "later",
            &[claude_prompt(now - 1800, &cwd, "after")],
        );
        let lines = check(&space, &sources, &no_fences(), now);
        assert!(lines[0].starts_with("capture: 1 of 1 "), "{lines:?}");
    }

    #[test]
    fn a_broken_format_is_told_by_what_is_missing_from_captured_sessions() {
        let mut w = World::new("coverage-format");
        let proj = w.folder("proj");
        // Two sessions whose prompts and tool calls never arrived, though
        // their turn ends did.
        for (i, s) in ["p1", "p2"].iter().enumerate() {
            let at = w.now - 3600 * (i as u64 + 1);
            w.session(0, s, &proj, at, &["Edit", "Bash", "Read"]);
            w.event(s, Kind::TurnEnd, at);
        }
        // One alone is not enough to call it.
        let lines = {
            let mut one = World::new("coverage-format-one");
            let proj = one.folder("proj");
            let at = one.now - 3600;
            one.session(0, "p", &proj, at, &["Edit", "Bash", "Read"]);
            one.event("p", Kind::TurnEnd, at);
            one.check(&no_fences())
        };
        assert_eq!(lines, Vec::<String>::new());
        // Three of five sessions whose turns end without a turn end.
        for (i, s) in ["e1", "e2", "e3"].iter().enumerate() {
            let at = w.now - 3 * 3600 - 600 * i as u64;
            w.session(0, s, &proj, at, &[]);
            w.event(s, Kind::Prompt, at - 30);
        }
        let lines = w.check(&no_fences());
        assert_eq!(
            lines,
            [
                "format: 5 session(s) captured only partially (claude: 2 no prompts, 2 no tool calls, 3 of 5 no turn ends) — did an agent change its hook payload?"
            ],
        );
    }

    #[test]
    fn sources_skip_another_spaces_install_and_mark_missing_hooks() {
        let root = crate::newfile::scratch("coverage-sources");
        let home = root.join("home");
        fs::create_dir_all(home.join(".claude")).unwrap();
        // The default directory, installed here (all six hooks).
        let hook = |event: &str| {
            let command = if event == "SessionStart" {
                "quipu context --space personal"
            } else {
                "quipu hook claude --space personal"
            };
            format!(r#""{event}":[{{"hooks":[{{"command":"{command}"}}]}}]"#)
        };
        let events = [
            "PostToolUse",
            "PostToolUseFailure",
            "UserPromptSubmit",
            "Stop",
            "SessionEnd",
            "SessionStart",
        ];
        fs::write(
            home.join(".claude/settings.json"),
            format!(
                "{{\"hooks\":{{{}}}}}",
                events.iter().map(|e| hook(e)).collect::<Vec<_>>().join(",")
            ),
        )
        .unwrap();
        let accounts = agents::monocode_root(&home);
        for (id, settings) in [
            ("account-356dac96-aaaa", None),
            (
                "account-0448d648-bbbb",
                Some(
                    r#"{"hooks":{"Stop":[{"hooks":[{"command":"quipu hook claude --space work"}]}]}}"#,
                ),
            ),
        ] {
            let dir = accounts.join(id);
            fs::create_dir_all(&dir).unwrap();
            fs::write(
                dir.join(".claude.json"),
                r#"{"oauthAccount":{"emailAddress":"me@example.com"}}"#,
            )
            .unwrap();
            if let Some(text) = settings {
                fs::write(dir.join("settings.json"), text).unwrap();
            }
        }
        let found: Vec<(String, bool)> = sources(&home, "personal")
            .into_iter()
            .map(|s| (s.label, s.hooked))
            .collect();
        assert_eq!(
            found,
            [
                ("claude".to_string(), true),
                ("claude account 356dac96".to_string(), false),
                ("codex".to_string(), false),
            ]
        );
    }
}
