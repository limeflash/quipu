//! The capture hook: `quipu hook <agent> --space <name>`
//! (docs/DESIGN.md §2.2).
//!
//! It reads one hook payload from stdin, writes one redacted event file into
//! the space's spool and exits. No store, no index, no network, no stdout, no
//! child process. It never blocks the agent: every failure is silent and the
//! exit code is always 0.

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};

use crate::{capture, json, project, space, spool};

/// Hard limit on the hook's lifetime.
const DEADLINE: Duration = Duration::from_secs(2);
/// Larger payloads are not read; the event is skipped.
const MAX_PAYLOAD: u64 = 32 * 1024 * 1024;

pub fn run(args: &[String]) {
    std::thread::spawn(|| {
        std::thread::sleep(DEADLINE);
        std::process::exit(0);
    });
    let _ = capture_once(args);
}

fn capture_once(args: &[String]) -> Option<()> {
    if std::env::var_os(space::INTERNAL_ENV).is_some_and(|v| v == "1") {
        return None;
    }
    let agent = args
        .first()
        .filter(|a| matches!(a.as_str(), "claude" | "codex" | "opencode" | "vibe"))?;
    let name = match args.get(1).map(String::as_str) {
        Some("--space") => args.get(2)?,
        _ => return None,
    };
    // No default space: an unknown one records nothing.
    let dir = space::open(name)?;

    let mut raw = Vec::new();
    std::io::stdin()
        .lock()
        .take(MAX_PAYLOAD + 1)
        .read_to_end(&mut raw)
        .ok()?;
    if raw.len() as u64 > MAX_PAYLOAD {
        return None;
    }
    let payload = json::parse(json::text_of(&raw)?).ok()?;

    let now = crate::time::now_secs();
    // A replayed session carries its own clock (see `freeze`).
    let now = match payload.get(capture::AT_FIELD) {
        Some(json::Value::Num(at)) if *at >= 0.0 => *at as u64,
        _ => now,
    };
    let captured = capture::read_payload(agent, &payload, &private_roots(), now)?;
    let event = captured.event;
    // No readable config, no capture: the deny list is in it.
    let config = space::read_config(&dir).ok()?;
    // Asked of a private call too: it may name a refused repository besides.
    if is_denied(
        &event,
        &captured.raw,
        &config.deny_remotes,
        &config.deny_paths,
        &dir,
    ) || captured.private
    {
        return None;
    }
    spool::write(&dir.join(space::SPOOL_DIR), &event.to_json()).ok()?;
    if event.kind == capture::Kind::TurnEnd {
        // The hook's job ends here (DESIGN.md §3.1): the drain is a process
        // of its own and is not waited for.
        crate::drain::start_detached(name);
    }
    Some(())
}

/// Directories that are never captured: every space's data and the eval
/// corpus beside it.
fn private_roots() -> Vec<PathBuf> {
    space::eval_home()
        .into_iter()
        .chain(space::home())
        .collect()
}

/// Sessions that touched a refused repository, one empty file each.
pub(crate) const DENIED_DIR: &str = "state/denied";
/// Distinct paths one event may name. More is not a command a person or an
/// agent writes, and the event is refused: it cannot all be looked at.
const MAX_PATHS: usize = 10_000;
/// Folder entries read to expand the patterns of one event.
const MAX_ENTRIES: usize = 20_000;
/// Disk lookups to tell which repositories one event's paths are in.
const MAX_LOOKUPS: usize = 20_000;
/// Time for the whole check, well inside the hook's deadline: a slow disk
/// refuses the event rather than let the watchdog end the process unmarked.
const CHECK_TIME: Duration = Duration::from_millis(1200);

fn marker(space_dir: &Path, session: &str) -> PathBuf {
    // An id with no usable character still gets a file of its own, never
    // the folder itself (which would refuse every session after it).
    let name = match space::safe_name(session) {
        n if n.is_empty() => "unnamed".to_string(),
        n => n,
    };
    space_dir.join(DENIED_DIR).join(name)
}

/// Whether the hook has refused this session, so that it gets nothing from
/// the space either. A space that refuses nothing keeps no such session.
pub(crate) fn session_denied(space_dir: &Path, session: &str, config: &space::Config) -> bool {
    !(session.is_empty() || (config.deny_remotes.is_empty() && config.deny_paths.is_empty()))
        && marker(space_dir, session).exists()
}

/// True when the event must not be recorded in this space because of a
/// repository it refuses (DESIGN.md §1.1). Costs nothing when the space has
/// no `deny_remotes`.
///
/// A session is refused as a whole from the first event that touches such a
/// repository: its later prompts and answers are about that work even when
/// they name no path. And touching is judged by every place the event names,
/// not only by where the session was started — a session opened in a parent
/// folder that runs `cd work-repo && …` is working in the work repository.
fn is_denied(
    event: &capture::Event,
    raw: &capture::Raw,
    deny: &[String],
    paths: &[String],
    space_dir: &Path,
) -> bool {
    if deny.is_empty() && paths.is_empty() {
        return false;
    }
    let marker = marker(space_dir, &event.session);
    if marker.exists() {
        return true;
    }
    // The payload's own `cwd`: the event's is cut and redacted.
    let cwd = if raw.cwd.is_empty() {
        &event.cwd
    } else {
        &raw.cwd
    };
    // Where the session is cannot be told: refuse rather than guess.
    let denied = cwd.trim().is_empty() || reaches(Path::new(cwd), event, raw, deny, paths);
    if denied && let Some(dir) = marker.parent() {
        let _ = std::fs::create_dir_all(dir);
        let _ = std::fs::write(&marker, "");
    }
    denied
}

/// Whether any place the event names is refused: where the session is, the
/// file it touched, and each path in its command or arguments. What cannot be
/// looked at within the limits counts as refused.
fn reaches(
    cwd: &Path,
    event: &capture::Event,
    raw: &capture::Raw,
    deny: &[String],
    paths: &[String],
) -> bool {
    let started = Instant::now();
    let mut named = Named::default();
    named.push(cwd.to_path_buf(), false);
    named.path(cwd, &event.target);
    named.call(cwd, raw);
    // What is recorded is looked at too: a prompt, the text of an edit.
    named.text(cwd, &event.input, false);
    named.text(cwd, &event.target, false);
    named.expand();
    if named.overflow {
        return true;
    }
    for (path, _) in &named.paths {
        if started.elapsed() > CHECK_TIME || project::path_refused(path, paths) {
            return true;
        }
    }
    !deny.is_empty() && in_refused_repository(&named.paths, deny, started)
}

/// Whether one of `paths` is in a repository `deny` names. Each folder is
/// looked at once, and each repository asked once.
fn in_refused_repository(paths: &[(PathBuf, bool)], deny: &[String], started: Instant) -> bool {
    let mut exists: HashMap<PathBuf, bool> = HashMap::new();
    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut lookups = 0;
    for (path, _) in paths {
        // Symlinks are resolved from the deepest part that exists.
        let Some(real) = path.ancestors().find(|level| {
            *exists.entry(level.to_path_buf()).or_insert_with(|| {
                lookups += 1;
                level.exists()
            })
        }) else {
            continue;
        };
        lookups += 1;
        let real = std::fs::canonicalize(real).unwrap_or_else(|_| real.to_path_buf());
        for level in real.ancestors() {
            // A folder seen before has had its parents seen with it.
            if !seen.insert(level.to_path_buf()) {
                break;
            }
            lookups += 2;
            if lookups > MAX_LOOKUPS || started.elapsed() > CHECK_TIME {
                return true;
            }
            // A repository, or a folder holding its namesake (§1.2).
            let namesake = level.file_name().map(|name| level.join(name));
            let holds = [Some(level.to_path_buf()), namesake]
                .into_iter()
                .flatten()
                .filter(|dir| dir.join(".git").exists())
                .collect::<Vec<_>>();
            if holds.iter().any(|dir| project::refused(dir, deny)) {
                return true;
            }
            if !holds.is_empty() {
                break;
            }
        }
    }
    false
}

/// The paths an event names, each with whether a shell would expand it as a
/// pattern.
#[derive(Default)]
pub(crate) struct Named {
    pub paths: Vec<(PathBuf, bool)>,
    seen: HashSet<PathBuf>,
    /// There is more than can be looked at on disk.
    pub overflow: bool,
    /// No limit: for a check that only compares names.
    unlimited: bool,
}

impl Named {
    pub(crate) fn unlimited() -> Named {
        Named {
            unlimited: true,
            ..Named::default()
        }
    }
}

/// How the home folder is written in a command, matched without regard to case.
const HOME_SPELLINGS: &[&str] = &[
    "~",
    "$home",
    "${home}",
    "$env:home",
    "%userprofile%",
    "$env:userprofile",
    "${env:userprofile}",
    "%homedrive%%homepath%",
];

/// The words after which a bare name is a folder, matched without regard to
/// case (`cmd` and PowerShell have none).
const ENTER: &[&str] = &[
    "cd",
    "chdir",
    "sl",
    "set-location",
    "pushd",
    "push-location",
    "-workingdirectory",
];
/// The same for flags, where case tells them apart (`-c` is not `-C`).
const ENTER_FLAGS: &[&str] = &["-C", "--cwd", "--directory", "--git-dir", "--work-tree"];

/// A word with a home folder or `$PWD` in front written out; several when
/// there is more than one reading.
fn spelled_out(word: &str) -> Vec<PathBuf> {
    let rest_of = |prefix: &str| -> Option<String> {
        let rest = word.get(prefix.len()..)?;
        (word.get(..prefix.len())?.eq_ignore_ascii_case(prefix)
            && (rest.is_empty() || rest.starts_with(['/', '\\'])))
        .then(|| rest.trim_start_matches(['/', '\\']).replace('\\', "/"))
    };
    if let Some(rest) = HOME_SPELLINGS.iter().find_map(|p| rest_of(p)) {
        // Git Bash sets a `HOME` of its own beside the Windows profile.
        return ["HOME", "USERPROFILE"]
            .iter()
            .filter_map(std::env::var_os)
            .map(|home| {
                let home = PathBuf::from(home);
                if rest.is_empty() {
                    home
                } else {
                    home.join(&rest)
                }
            })
            .collect();
    }
    if let Some(rest) = ["$pwd", "${pwd}", "$env:pwd"]
        .iter()
        .find_map(|p| rest_of(p))
    {
        return vec![PathBuf::from(if rest.is_empty() { "." } else { &rest })];
    }
    let mut out = vec![PathBuf::from(word)];
    // PowerShell's separator, on a system where it is not one.
    if !cfg!(windows) && word.contains('\\') {
        out.push(PathBuf::from(word.replace('\\', "/")));
    }
    out
}

/// The words of a text, split at every quote and separator: finds a path
/// however it is wrapped.
fn split_words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| c.is_whitespace() || "\"'`=;&|()<>,".contains(c))
        .filter(|w| !w.is_empty() && w.len() < 1024)
}

/// The words as a shell reads them: a quoted text or an escaped space stays
/// in its word. Gives each word to `emit` and returns what was quoted, which
/// may be a command itself.
fn shell_words(text: &str, mut emit: impl FnMut(&str)) -> Vec<&str> {
    let mut quoted = Vec::new();
    let mut word = String::new();
    let mut end_word = |word: &mut String| {
        if !word.is_empty() && word.len() < 1024 {
            emit(word);
        }
        word.clear();
    };
    // A quote with no partner (an apostrophe in prose) is an ordinary mark.
    let mut unpaired = [false; 2];
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        rest = &rest[c.len_utf8()..];
        match c {
            '\\' | '`' if rest.starts_with(' ') => {
                word.push(' ');
                rest = &rest[1..];
            }
            '"' | '\'' => {
                let kind = usize::from(c == '"');
                match (!unpaired[kind]).then(|| rest.find(c)).flatten() {
                    Some(close) => {
                        let inner = &rest[..close];
                        word.push_str(inner);
                        if inner.contains(char::is_whitespace) {
                            quoted.push(inner);
                        }
                        rest = &rest[close + 1..];
                    }
                    None => unpaired[kind] = true,
                }
            }
            c if c.is_whitespace() || "`=;&|()<>,".contains(c) => end_word(&mut word),
            c => word.push(c),
        }
    }
    end_word(&mut word);
    quoted
}

/// Reads the words of one command in order.
struct Walk<'a> {
    cwd: &'a Path,
    /// Where the `cd`s so far lead: the next name is read from there too.
    here: PathBuf,
    /// The last word was a verb that takes a folder.
    enter: bool,
    shell: bool,
}

impl<'a> Walk<'a> {
    fn new(cwd: &'a Path, shell: bool) -> Self {
        Walk {
            cwd,
            here: cwd.to_path_buf(),
            enter: false,
            shell,
        }
    }

    fn word(&mut self, word: &str, named: &mut Named) {
        let enter = self.enter;
        // A flag of the verb itself: `cd -P x`, `cd /d x`, `-Path x`.
        if enter && (word.starts_with('-') || word.eq_ignore_ascii_case("/d")) {
            return;
        }
        // A path by its looks, or the bare name a shell is told to enter.
        let is_path =
            word.contains(['/', '\\']) || word.starts_with(['~', '$', '%']) || word == "..";
        if (enter || is_path) && !named.overflow {
            // A bare `*` elsewhere is a list mark or an argument, and `/*`
            // or `**/` a mark in code: a pattern there needs a name too.
            let glob = self.shell
                && word.contains(['*', '?', '['])
                && (enter || word.contains(['/', '\\']) && word.chars().any(char::is_alphanumeric));
            // A sentence's full stop or colon is not the folder's.
            let trimmed = word.trim_end_matches(['.', ':']);
            for spelling in [word, trimmed] {
                if spelling.is_empty() || (spelling.len() < word.len() && word == "..") {
                    continue;
                }
                for path in spelled_out(spelling) {
                    named.push(self.cwd.join(&path), glob);
                    if self.here != self.cwd {
                        named.push(self.here.join(&path), glob);
                    }
                }
                if trimmed.len() == word.len() {
                    break;
                }
            }
            if enter && let Some(path) = spelled_out(word).first() {
                self.here.push(path);
            }
        }
        self.enter = !enter && ENTER.iter().any(|v| word.eq_ignore_ascii_case(v))
            || ENTER_FLAGS.contains(&word);
    }
}

impl Named {
    fn push(&mut self, path: PathBuf, glob: bool) {
        if !self.unlimited && self.paths.len() >= MAX_PATHS {
            self.overflow |= !self.seen.contains(&path);
        } else if self.seen.insert(path.clone()) {
            self.paths.push((path, glob));
        }
    }

    /// One argument that is a path.
    fn path(&mut self, cwd: &Path, text: &str) {
        if text.is_empty() || text.len() >= 1024 {
            return;
        }
        for path in spelled_out(text) {
            self.push(cwd.join(path), false);
        }
    }

    /// Everything a call's own words name.
    pub(crate) fn call(&mut self, cwd: &Path, raw: &capture::Raw) {
        for path in &raw.paths {
            self.path(cwd, path);
        }
        self.text(cwd, &raw.command, true);
        self.text(cwd, &raw.text, false);
    }

    /// The paths in a command or a text. `shell` also reads it as a shell
    /// would, and lets patterns be patterns.
    fn text(&mut self, cwd: &Path, text: &str, shell: bool) {
        let mut walk = Walk::new(cwd, shell);
        split_words(text).for_each(|w| walk.word(w, self));
        let mut walk = Walk::new(cwd, shell);
        let quoted = shell_words(text, |w| walk.word(w, self));
        // `bash -c "cd 'a folder' && make"`: one level further in.
        for inner in quoted {
            let mut walk = Walk::new(cwd, shell);
            shell_words(inner, |w| walk.word(w, self));
        }
    }

    /// Adds what each pattern stands for on this disk, as a shell would
    /// expand it.
    fn expand(&mut self) {
        let patterns: Vec<PathBuf> = self
            .paths
            .iter()
            .filter(|(_, glob)| *glob)
            .map(|(path, _)| path.clone())
            .collect();
        // Each folder is read once, however many patterns reach into it.
        let mut listed: HashMap<PathBuf, Vec<(String, PathBuf)>> = HashMap::new();
        let mut read = 0;
        for pattern in patterns {
            let mut found = vec![PathBuf::new()];
            let mut wild = false;
            for part in pattern.components() {
                let text = part.as_os_str().to_string_lossy();
                // The prefix of a verbatim Windows path holds a `?`.
                let is_pattern =
                    matches!(part, Component::Normal(_)) && text.contains(['*', '?', '[']);
                if !is_pattern {
                    found.iter_mut().for_each(|p| p.push(part));
                    continue;
                }
                wild = true;
                let want = text.to_lowercase();
                let mut next = Vec::new();
                for dir in found {
                    let entries = listed.entry(dir).or_insert_with_key(|dir| {
                        std::fs::read_dir(dir)
                            .into_iter()
                            .flatten()
                            .flatten()
                            .take(MAX_ENTRIES + 1)
                            .map(|entry| {
                                read += 1;
                                let name = entry.file_name().to_string_lossy().to_lowercase();
                                (name, entry.path())
                            })
                            .collect()
                    });
                    next.extend(
                        entries
                            .iter()
                            .filter(|(name, _)| glob_matches(&want, name))
                            .map(|(_, path)| path.clone()),
                    );
                    if read > MAX_ENTRIES || next.len() > MAX_PATHS {
                        self.overflow = true;
                        return;
                    }
                }
                found = next;
            }
            // Like a shell, a pattern stands only for what is there.
            if wild {
                found
                    .into_iter()
                    .filter(|p| p.exists())
                    .for_each(|p| self.push(p, false));
            }
        }
    }
}

/// Whether a shell pattern could stand for `name`, both lower case. `?` and
/// `[…]` are taken for `*`, which can only refuse more; as in a shell, no
/// wildcard reaches a name that starts with a dot.
pub(crate) fn glob_matches(pattern: &str, name: &str) -> bool {
    if !pattern.contains(['*', '?', '[']) || (name.starts_with('.') && !pattern.starts_with('.')) {
        return false;
    }
    let mut wide = String::with_capacity(pattern.len());
    let mut class = false;
    for c in pattern.chars() {
        match c {
            '[' => {
                class = true;
                wide.push('*');
            }
            ']' if class => class = false,
            _ if class => {}
            '?' => wide.push('*'),
            c => wide.push(c),
        }
    }
    project::matches(&wide, name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json;

    /// The hook's own path: payload, event, fence.
    fn denied_call(
        space: &Path,
        cwd: &Path,
        tool: &str,
        input: Vec<(&str, json::Value)>,
        deny: &[String],
        paths: &[String],
    ) -> bool {
        use json::Value::{Obj, Str};
        let session = format!("s{:x}", crate::time::random_u64());
        let input = input.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
        let payload = Obj(vec![
            ("session_id".into(), Str(session)),
            ("cwd".into(), Str(cwd.to_string_lossy().into_owned())),
            ("hook_event_name".into(), Str("PostToolUse".into())),
            ("tool_name".into(), Str(tool.into())),
            ("tool_input".into(), Obj(input)),
        ]);
        let got = capture::read_payload("claude", &payload, &[], 0).unwrap();
        is_denied(&got.event, &got.raw, deny, paths, space)
    }

    #[test]
    fn a_folder_is_refused_however_a_command_names_it() {
        let base = crate::newfile::scratch("fence-spellings");
        let code = base.join("code");
        for dir in ["acmework", "acme work", "mine"] {
            std::fs::create_dir_all(code.join(dir)).unwrap();
        }
        std::fs::write(code.join("acmework").join("secrets.txt"), "").unwrap();
        let space = base.join("space");
        // Under the real home, by name only: nothing is made there.
        let home_folder = format!("quipu-fence-{:x}", crate::time::random_u64());
        let paths = vec![
            code.join("acmework").to_string_lossy().into_owned(),
            code.join("acme work").to_string_lossy().into_owned(),
            format!("~/{home_folder}"),
        ];
        let denied = |tool: &str, command: &str| {
            let input = vec![("command", json::Value::Str(command.into()))];
            denied_call(&space, &code, tool, input, &[], &paths)
        };
        let full = code.join("acmework").to_string_lossy().into_owned();
        let spaced = code.join("acme work").to_string_lossy().into_owned();
        let filler = "echo aaaaaaaaaaaaaaaaaaaaaaaaaaaaa\n".repeat(400);
        let many = "./a/b ".repeat(30) + &(0..60).map(|i| format!("./f{i} ")).collect::<String>();
        for command in [
            "cd $HOME/NAME/api && make".to_string(),
            "cd \"${HOME}/NAME\" && make".to_string(),
            "cat $home/NAME/a".to_string(),
            "cat \"$HOME\"/NAME/a".to_string(),
            r"type %UserProfile%\NAME\a.txt".to_string(),
            r"cd $env:userprofile\NAME; ./deploy.ps1".to_string(),
            "cat ~/NAME/a".to_string(),
            "cd $HOME && cd NAME".to_string(),
            "cd acmework && make".to_string(),
            "CD /d acmework".to_string(),
            "Set-Location acmework; make".to_string(),
            "set-location -Path acmework".to_string(),
            "sl acmework".to_string(),
            "chdir acmework".to_string(),
            "Push-Location acmework".to_string(),
            "pushd -n acmework".to_string(),
            "cd mine && cd .. && cd acmework".to_string(),
            "cd \"acme work\" && make".to_string(),
            "cd 'acme work'".to_string(),
            r"cd acme\ work && make".to_string(),
            format!("ls \"{spaced}\""),
            "bash -c \"cd 'acme work' && make\"".to_string(),
            "echo it's fine; cd acmework".to_string(),
            "cd acmew* && make".to_string(),
            "cd acme?ork".to_string(),
            "cd [a]cmework".to_string(),
            "cat acmew*/secrets.txt".to_string(),
            format!("touch {many}; cp /dev/null {full}/x"),
            format!("{filler}cd {full} && make\n{filler}"),
            format!("rg {0}{full}/a {0}", "-g foo ".repeat(60)),
            format!("rg {} {full}/a {}", "x".repeat(200), "y".repeat(200)),
        ] {
            let command = command.replace("NAME", &home_folder);
            let tool = if command.to_ascii_lowercase().contains("location") {
                "PowerShell"
            } else {
                "Bash"
            };
            let shown: String = command.chars().take(100).collect();
            assert!(denied(tool, &command), "{shown}");
        }
        for command in [
            "make",
            "cat > mine/a.c <<'E'\n/* note */\n// **/\nint x = a */b;\nE",
            "cd mine && make",
            "ls *",
            "rg acme --glob '*.rs' mine",
            "cd acmework-notes",
            "echo $HOMEPAGE/x",
        ] {
            assert!(!denied("Bash", command), "{command}");
        }
        // An argument that is a path keeps its spaces, a working folder of a
        // tool is a place, and an argv is read word by word.
        let one = |tool: &str, key: &str, value: json::Value| {
            denied_call(&space, &code, tool, vec![(key, value)], &[], &paths)
        };
        let str = |s: &str| json::Value::Str(s.into());
        assert!(one("Read", "file_path", str("acme work/a.rs")));
        assert!(one("Grep", "path", str("acme work")));
        assert!(one("mcp__fs__read_file", "path", str("acme work")));
        assert!(one("mcp__sh__execute", "command", str("cd acmew* && ls")));
        let argv = json::Value::Arr(vec![str("cat"), str(&format!("{spaced}/a"))]);
        assert!(one("shell", "command", argv));
        let input = vec![("command", str("make")), ("workdir", str("acme work"))];
        assert!(denied_call(&space, &code, "shell", input, &[], &paths));
    }

    #[test]
    fn a_repository_is_refused_past_many_other_paths() {
        let base = crate::newfile::scratch("fence-remotes");
        let repo = base.join("acme-api");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::write(
            repo.join(".git/config"),
            "[remote \"origin\"]\n\turl = git@github.com:acme/api.git\n",
        )
        .unwrap();
        let space = base.join("space");
        let deny = ["github.com/acme/*".to_string()];
        let denied = |command: String| {
            let input = vec![("command", json::Value::Str(command))];
            denied_call(&space, &base, "Bash", input, &deny, &[])
        };
        let many: String = (0..3000).map(|i| format!("./d{i}/f ")).collect();
        assert!(!denied(format!("touch {many}")), "none of these is it");
        assert!(denied(format!("touch {many}; cd acme-api")));
        assert!(denied("cd acme-a* && make".into()));
        // More than can be looked at is not let through.
        let flood: String = (0..MAX_PATHS + 1).map(|i| format!("./f{i} ")).collect();
        assert!(denied(format!("touch {flood}")));
    }

    #[test]
    fn events_in_a_denied_folder_are_dropped() {
        let base = std::env::temp_dir().join(format!(
            "quipu-deny-path-{}-{:x}",
            std::process::id(),
            crate::time::random_u64()
        ));
        let work = base.join("Work").join("acme-tests");
        std::fs::create_dir_all(work.join("src")).unwrap();
        std::fs::create_dir_all(base.join("mine")).unwrap();
        let space = base.join("space");
        let event = |session: &str, cwd: &Path, target: &str, input: &str| capture::Event {
            session: session.into(),
            cwd: cwd.to_string_lossy().into_owned(),
            target: target.into(),
            input: input.into(),
            ..capture::Event::default()
        };
        let work_text = work.to_string_lossy().into_owned();
        let glob = format!("{}*", base.join("work").join("acme").display());
        for paths in [vec![work_text.clone()], vec![glob]] {
            let denied =
                |e: &capture::Event| is_denied(e, &capture::Raw::default(), &[], &paths, &space);
            let id = |n: &str| format!("{n}-{}", paths[0].len());
            // Started inside, deeper inside, a file not made yet, a path in a
            // command, and in another letter case.
            assert!(denied(&event(&id("a"), &work, "", "")));
            assert!(denied(&event(&id("b"), &work.join("src"), "", "")));
            assert!(denied(&event(
                &id("c"),
                &base,
                &format!("{work_text}/src/new/x.rs"),
                ""
            )));
            assert!(denied(&event(
                &id("d"),
                &base,
                "",
                &format!("cat {work_text}/a.txt")
            )));
            assert!(denied(&event(
                &id("e"),
                &base,
                "",
                &format!("ls {}", work_text.to_uppercase())
            )));
            // A sibling with a name that only starts the same, and elsewhere.
            assert!(!denied(&event(&id("f"), &base.join("mine"), "", "ls")));
        }
        // A folder that is only a prefix of the name is not that folder.
        let exact = [work_text.clone()];
        std::fs::create_dir_all(base.join("Work").join("acme-tests-2")).unwrap();
        assert!(!is_denied(
            &event("g", &base.join("Work").join("acme-tests-2"), "", ""),
            &capture::Raw::default(),
            &[],
            &exact,
            &space
        ));
        // A relative pattern means nothing and refuses nothing.
        assert!(!is_denied(
            &event("h", &work, "", ""),
            &capture::Raw::default(),
            &[],
            &["acme-tests".into()],
            &space
        ));
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&work, base.join("link")).unwrap();
            assert!(is_denied(
                &event("i", &base.join("link"), "", ""),
                &capture::Raw::default(),
                &[],
                &exact,
                &space
            ));
        }
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn events_from_a_denied_repository_are_dropped() {
        let base = std::env::temp_dir().join(format!(
            "quipu-deny-test-{}-{:x}",
            std::process::id(),
            crate::time::random_u64()
        ));
        let repo = base.join("api");
        std::fs::create_dir_all(repo.join(".git")).unwrap();
        std::fs::create_dir_all(repo.join("src")).unwrap();
        std::fs::write(
            repo.join(".git/config"),
            "[remote \"origin\"]\n\turl = git@github.com:acme/api.git\n",
        )
        .unwrap();
        let deny = ["github.com/acme/*".to_string()];

        let space = base.join("space");
        let event = |session: &str, cwd: &Path, target: &str, input: &str| capture::Event {
            session: session.into(),
            cwd: cwd.to_string_lossy().into_owned(),
            target: target.into(),
            input: input.into(),
            ..capture::Event::default()
        };
        let repo_text = repo.to_string_lossy().into_owned();
        let denied =
            |e: &capture::Event| is_denied(e, &capture::Raw::default(), &deny, &[], &space);

        // By the file touched, by where the session is, by a path in the
        // command, by a relative `cd`, and through a symlink.
        assert!(denied(&event(
            "a",
            &base,
            &format!("{repo_text}/src/a.rs"),
            ""
        )));
        assert!(denied(&event("b", &repo.join("src"), "", "")));
        assert!(denied(&event(
            "c",
            &base,
            "",
            &format!("make -C {repo_text} deploy")
        )));
        assert!(denied(&event("d", &base, "", "cd api && make deploy")));
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(repo.join("src"), base.join("link")).unwrap();
            assert!(denied(&event("e", &base.join("link"), "", "")));
        }
        // Nowhere is refused too, when the space refuses anything.
        assert!(denied(&event("f", Path::new(""), "", "")));

        // Work elsewhere is recorded, until the session touches the
        // repository; from then on all of it is refused.
        let elsewhere = event("g", &base, "", "ls");
        assert!(!denied(&elsewhere));
        assert!(denied(&event(
            "g",
            &base,
            "",
            &format!("cat {repo_text}/README.md")
        )));
        assert!(denied(&elsewhere));

        // A read-only command or a search keeps its words in the target.
        assert!(denied(&event(
            "i",
            &base,
            &format!("cat {repo_text}/src/a.rs"),
            ""
        )));
        assert!(denied(&event(
            "j",
            &base,
            &format!("TODO in {repo_text}/src"),
            ""
        )));
        // A remote not called `origin` is still the work repository's.
        let second = base.join("tool");
        std::fs::create_dir_all(second.join(".git")).unwrap();
        std::fs::write(
            second.join(".git/config"),
            "[remote \"upstream\"]\n\turl = https://github.com/acme/tool\n",
        )
        .unwrap();
        assert!(denied(&event("k", &second, "", "")));
        // An id with no usable character never refuses the next session.
        assert!(denied(&event("%%", &repo, "", "")));
        assert!(!denied(&event("l", &base, "", "ls")));

        let other = ["github.com/other/*".to_string()];
        let none = capture::Raw::default();
        assert!(!is_denied(
            &event("h", &repo, "", ""),
            &none,
            &[],
            &[],
            &space
        ));
        assert!(!is_denied(
            &event("h", &repo, "", ""),
            &none,
            &other,
            &[],
            &space
        ));
        std::fs::remove_dir_all(&base).unwrap();
    }
}
