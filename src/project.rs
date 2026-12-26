//! Project identity (docs/DESIGN.md §1.2).
//!
//! A project is one repository, identified across machines by its normalized
//! `origin` URL: `host/owner/repo`. The last path segment alone is never the
//! identity, so `work/api` and `personal/api` stay apart.
//!
//! Everything here is file reads; no `git` process is started, so the hook
//! can afford it.

use std::fs;
use std::path::{Component, Path, PathBuf};

#[derive(Debug, PartialEq, Eq)]
pub enum Key {
    /// `host/owner/repo`, lowercase.
    Remote(String),
    /// A repository without a usable remote: its root on this machine, the
    /// same one for every worktree of it.
    Local(PathBuf),
    /// Not inside a repository.
    None,
}

/// What names a repository without a usable remote; never synced.
pub const LOCAL: &str = "local/";

impl Key {
    /// The project a record is filed under: empty outside a repository, and
    /// `local/<machine>/<root path>` for one without a remote (§1.2).
    pub fn project(self, machine: u64) -> String {
        match self {
            Key::Remote(key) => key,
            // Lowercase like every other key, so a search by it finds it.
            Key::Local(root) => format!(
                "{LOCAL}{machine:016x}/{}",
                root.to_string_lossy()
                    .replace('\\', "/")
                    .trim_start_matches('/')
                    .to_lowercase()
            ),
            Key::None => String::new(),
        }
    }
}

/// How far up to look for a repository.
const MAX_DEPTH: usize = 40;

pub fn key_for(dir: &Path) -> Key {
    let Some((root, git, common)) = repository(dir) else {
        return Key::None;
    };
    let url = fs::read_to_string(common.join("config"))
        .ok()
        .and_then(|c| origin_url(&c));
    match url.as_deref().and_then(normalize_remote) {
        Some(key) => Key::Remote(key),
        None if git == common => Key::Local(normalised(&root)),
        None => Key::Local(main_root(&common)),
    }
}

/// The root of the repository whose common git directory a worktree names:
/// the folder that has this directory as its `.git`, else the one a
/// submodule's config names, else, for a bare repository, the directory
/// itself. Never the parent unasked: the git directories of two submodules
/// lie side by side.
fn main_root(common: &Path) -> PathBuf {
    let common = normalised(common);
    let holds = |root: &&Path| git_dir(root).is_some_and(|git| normalised(&git) == common);
    if let Some(root) = common.parent().filter(holds) {
        return root.to_path_buf();
    }
    let config = fs::read_to_string(common.join("config")).unwrap_or_default();
    match config_value(&config, "[core]", "worktree") {
        Some(root) => normalised(&common.join(root)),
        None => common,
    }
}

/// `path` without `.` and `..`, by its text alone: links stay as written.
fn normalised(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            part => out.push(part),
        }
    }
    out
}

/// The repository `dir` is in: its root, its git directory (a worktree's
/// own) and the common one.
fn repository(dir: &Path) -> Option<(PathBuf, PathBuf, PathBuf)> {
    for level in dir.ancestors().take(MAX_DEPTH) {
        // A folder that only holds its namesake repository, as
        // `foundry/foundry` with notes and plans beside it, is that
        // repository's: a session opened one level up still works on it.
        let namesake = level.file_name().map(|name| level.join(name));
        let root = if git_dir(level).is_some() {
            level.to_path_buf()
        } else {
            match namesake.filter(|n| git_dir(n).is_some()) {
                Some(n) => n,
                None => continue,
            }
        };
        let git = git_dir(&root)?;
        let common = match fs::read_to_string(git.join("commondir")) {
            Ok(common) => git.join(common.trim()),
            Err(_) => git.clone(),
        };
        return Some((root, git, common));
    }
    None
}

/// The branch checked out where `dir` is, when it is not the repository's
/// default branch (`origin/HEAD`, else `main` or `master`). Empty on the
/// default branch, on a detached head and outside a repository: a record
/// learnt there holds for the project as a whole.
pub fn branch_for(dir: &Path) -> String {
    let Some((_, git, common)) = repository(dir) else {
        return String::new();
    };
    let head = |path: PathBuf, prefix: &str| -> Option<String> {
        let text = fs::read_to_string(path).ok()?;
        Some(
            text.trim()
                .strip_prefix("ref:")?
                .trim()
                .strip_prefix(prefix)?
                .to_string(),
        )
    };
    let Some(branch) = head(git.join("HEAD"), "refs/heads/") else {
        return String::new();
    };
    let default = head(
        common.join("refs/remotes/origin/HEAD"),
        "refs/remotes/origin/",
    );
    let is_default = match default {
        Some(name) => name == branch,
        None => branch == "main" || branch == "master",
    };
    if is_default { String::new() } else { branch }
}

/// Whether `dir` is in a repository that `deny` refuses.
pub fn refused(dir: &Path, deny: &[String]) -> bool {
    remote_rule(dir, deny).is_some()
}

/// The pattern of `deny` that refuses the repository `dir` is in. Symlinks
/// are resolved first, so a link into a repository is that repository.
pub fn remote_rule<'a>(dir: &Path, deny: &'a [String]) -> Option<&'a str> {
    if deny.is_empty() {
        return None;
    }
    let dir = fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    let hit = |key: &str| {
        deny.iter()
            .find(|pattern| matches(pattern, key))
            .map(String::as_str)
    };
    let key = key_for(&dir);
    if let Key::Remote(key) = &key
        && let Some(rule) = hit(key)
    {
        return Some(rule);
    }
    match key {
        // Every remote counts, not only `origin`: a work repository whose
        // remote is called `upstream` is still a work repository.
        Key::Remote(_) | Key::Local(_) => dir
            .ancestors()
            .take(MAX_DEPTH)
            .find_map(git_common_dir)
            .and_then(|common| fs::read_to_string(common.join("config")).ok())
            .and_then(|config| {
                remote_urls(&config)
                    .iter()
                    .filter_map(|url| normalize_remote(url))
                    .find_map(|key| hit(&key))
            }),
        Key::None => None,
    }
}

/// Every `url` of every `[remote "…"]` section.
fn remote_urls(config: &str) -> Vec<String> {
    let mut in_remote = false;
    let mut out = Vec::new();
    for line in config.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            let section: String = line.chars().filter(|c| !c.is_whitespace()).collect();
            in_remote = section.to_ascii_lowercase().starts_with("[remote\"");
        } else if in_remote
            && let Some((name, value)) = line.split_once('=')
            && name.trim().eq_ignore_ascii_case("url")
        {
            out.push(value.trim().trim_matches('"').to_string());
        }
    }
    out
}

/// A record's `where` with every absolute path inside `project`'s repository,
/// a worktree of it included, written relative to that checkout's root with
/// `/`: `G:\work\app-wt\fix\src\a.rs:12` → `src/a.rs:12`. Such a path names
/// the same file on every machine and outlives the worktree. Paths of other
/// repositories and outside any repository stay as they are: there the
/// absolute path is what says where.
pub fn relative_place(place: &str, project: &str) -> String {
    if project.is_empty() {
        return place.to_string();
    }
    let mut out = String::with_capacity(place.len());
    let mut rest = place;
    while !rest.is_empty() {
        let start = rest.find(|c: char| !is_place_gap(c)).unwrap_or(rest.len());
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let end = rest.find(is_place_gap).unwrap_or(rest.len());
        let word = &rest[..end];
        rest = &rest[end..];
        // A trailing `.` or `:` is the sentence's, not the path's.
        let core = word.trim_end_matches(['.', ':']);
        let tail = &word[core.len()..];
        // `file.rs:12` or `file.rs:12-30`: the line is kept, the path checked.
        let (path, line) = match core.rsplit_once(':') {
            Some((p, l)) if !l.is_empty() && l.chars().all(|c| c.is_ascii_digit() || c == '-') => {
                (p, &core[p.len()..])
            }
            _ => (core, ""),
        };
        match relative_in(Path::new(path), project) {
            Some(relative) => {
                out.push_str(&relative);
                out.push_str(line);
                out.push_str(tail);
            }
            None => out.push_str(word),
        }
    }
    out
}

fn is_place_gap(c: char) -> bool {
    c.is_whitespace() || matches!(c, ',' | ';' | '(' | ')' | '`' | '\'' | '"')
}

/// `path` relative to the root of the checkout it is in, when that checkout
/// is `project`'s repository.
fn relative_in(path: &Path, project: &str) -> Option<String> {
    if !path.is_absolute() {
        return None;
    }
    let root = path
        .ancestors()
        .take(MAX_DEPTH)
        .find(|level| git_common_dir(level).is_some())?;
    if key_for(root) != Key::Remote(project.to_string()) {
        return None;
    }
    let relative = path.strip_prefix(root).ok()?;
    let parts: Vec<String> = relative
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// The directory holding the repository's shared `config`, following a
/// worktree's `.git` file and `commondir`.
/// The git directory of the repository rooted at `root`: `.git`, or where a
/// worktree's `.git` file points.
fn git_dir(root: &Path) -> Option<PathBuf> {
    let dot_git = root.join(".git");
    if fs::metadata(&dot_git).ok()?.is_dir() {
        return Some(dot_git);
    }
    let text = fs::read_to_string(&dot_git).ok()?;
    Some(root.join(text.lines().next()?.strip_prefix("gitdir:")?.trim()))
}

fn git_common_dir(root: &Path) -> Option<PathBuf> {
    let git_dir = git_dir(root)?;
    match fs::read_to_string(git_dir.join("commondir")) {
        Ok(common) => Some(git_dir.join(common.trim())),
        Err(_) => Some(git_dir),
    }
}

/// The `url` of `[remote "origin"]` in a git config file.
fn origin_url(config: &str) -> Option<String> {
    config_value(config, "[remote\"origin\"]", "url")
}

/// The first `name` of `section` in a git config file. The section is
/// written without spaces.
fn config_value(config: &str, section: &str, name: &str) -> Option<String> {
    let mut inside = false;
    for line in config.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            let header: String = line.chars().filter(|c| !c.is_whitespace()).collect();
            inside = header.eq_ignore_ascii_case(section);
        } else if inside
            && let Some((key, value)) = line.split_once('=')
            && key.trim().eq_ignore_ascii_case(name)
        {
            return Some(value.trim().trim_matches('"').to_string());
        }
    }
    None
}

/// `git@github.com:Owner/Repo.git`, `https://user@github.com/owner/repo/`,
/// `ssh://git@host:22/owner/repo` → `host/owner/repo`. A local path is not a
/// shared identity and gives `None`.
pub fn normalize_remote(url: &str) -> Option<String> {
    let url = url.trim();
    let (authority, path) = if let Some((_, rest)) = url.split_once("://") {
        let (authority, path) = rest.split_once('/')?;
        let host = authority.rsplit('@').next()?.split(':').next()?;
        (host, path)
    } else {
        // scp-like: `user@host:path`. A plain path has no `host:` part.
        let (authority, path) = url.split_once(':')?;
        if authority.contains(['/', '\\']) || authority.len() < 2 {
            return None;
        }
        (authority.rsplit('@').next()?, path)
    };
    let path = path.trim_matches('/');
    let path = path
        .strip_suffix(".git")
        .unwrap_or(path)
        .trim_end_matches('/');
    if authority.is_empty() || path.is_empty() {
        return None;
    }
    Some(format!("{authority}/{path}").to_lowercase())
}

/// A path as Git Bash, Cygwin or WSL writes it on Windows (`/c/x`,
/// `/cygdrive/c/x`, `/mnt/c/x`), the way Windows does: `c:/x`. `None` for any
/// other, and on a system where `/c/x` is what it says.
pub fn from_bash(path: &str) -> Option<String> {
    cfg!(windows).then(|| drive_path(path)).flatten()
}

fn drive_path(path: &str) -> Option<String> {
    let rest = ["/cygdrive/", "/mnt/", "/"]
        .iter()
        .find_map(|root| path.strip_prefix(root))?;
    let drive = rest.chars().next().filter(char::is_ascii_alphabetic)?;
    let rest = &rest[1..];
    (rest.is_empty() || rest.starts_with(['/', '\\']))
        .then(|| format!("{drive}:/{}", rest.trim_start_matches(['/', '\\'])))
}

/// Whether `dir` is refused by the space, by its repository's remotes or by
/// the folder it is in.
pub fn fenced(dir: &Path, remotes: &[String], paths: &[String]) -> bool {
    path_refused(dir, paths) || refused(dir, remotes)
}

/// Whether the space refuses the remote in this key, for a record kept before
/// the rule was. A key without a remote counts as refused: its repository may
/// have got one since. Of several remotes the key holds only `origin`.
pub fn key_refused(key: &str, remotes: &[String]) -> bool {
    !remotes.is_empty() && key.starts_with(LOCAL) || remote_refused(key, remotes)
}

/// Whether the space refuses the remote this key names.
pub fn remote_refused(key: &str, remotes: &[String]) -> bool {
    remotes.iter().any(|pattern| matches(pattern, key))
}

/// A path as the fence compares it: symlinks resolved as far as the path
/// exists, `\\?\` dropped, `/` between parts, lower case (over-refusing on a
/// case-sensitive disk is the safe side), and split into its parts.
fn path_parts(path: &Path) -> Vec<String> {
    // The longest part that exists is resolved; the rest is kept as written
    // (a file the agent is about to create does not exist yet).
    let mut base = path.to_path_buf();
    let mut tail: Vec<std::ffi::OsString> = Vec::new();
    let resolved = loop {
        if let Ok(real) = fs::canonicalize(&base) {
            break real;
        }
        match (base.file_name().map(|n| n.to_os_string()), base.parent()) {
            (Some(name), Some(parent)) => {
                tail.push(name);
                base = parent.to_path_buf();
            }
            _ => break path.to_path_buf(),
        }
    };
    let mut full = resolved;
    for name in tail.into_iter().rev() {
        full.push(name);
    }
    let text = full.to_string_lossy().replace('\\', "/").to_lowercase();
    let text = text
        .strip_prefix("//?/unc/")
        .map(|rest| format!("//{rest}"))
        .or_else(|| text.strip_prefix("//?/").map(str::to_string))
        .unwrap_or(text);
    text.split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .map(str::to_string)
        .collect()
}

/// The folders a pattern of `deny_paths` names: `~/` is written out for every
/// home the person may mean by it.
pub fn written(pattern: &str) -> Vec<PathBuf> {
    let pattern = pattern.trim();
    match pattern.strip_prefix("~/").or(pattern.strip_prefix("~\\")) {
        Some(rest) => crate::space::homes()
            .iter()
            .map(|home| home.join(rest))
            .collect(),
        None => vec![PathBuf::from(pattern)],
    }
}

/// The same without a relative one: it would be read against wherever the
/// hook runs.
fn rule_paths(pattern: &str) -> impl Iterator<Item = PathBuf> {
    written(pattern)
        .into_iter()
        .filter(|path| path.is_absolute())
}

/// Whether `path` is on another machine (`\\\\host\\share`). Only Windows
/// writes one so; elsewhere `//a/b` is a folder of this disk.
pub fn on_network(path: &Path) -> bool {
    use std::path::{Component, Prefix};
    matches!(path.components().next(), Some(Component::Prefix(p))
        if matches!(p.kind(), Prefix::UNC(..) | Prefix::VerbatimUNC(..)))
}

/// Whether every folder `deny` names is known to be on this machine's own
/// disks. A drive letter may stand for a network folder, so each is resolved;
/// one that cannot be (its drive is away) is not known.
pub fn rules_are_local(deny: &[String]) -> bool {
    deny.iter().flat_map(|p| rule_paths(p)).all(|rule| {
        let mut fixed = PathBuf::new();
        for part in rule.components() {
            if part.as_os_str().to_string_lossy().contains('*') {
                break;
            }
            fixed.push(part);
        }
        !on_network(&fixed)
            && fixed
                .ancestors()
                .find_map(|dir| fs::canonicalize(dir).ok())
                .is_some_and(|real| !on_network(&real))
    })
}

/// Whether `dir` is inside a folder `deny` names.
pub fn path_refused(dir: &Path, deny: &[String]) -> bool {
    path_rule(dir, deny).is_some()
}

/// The pattern of `deny` that names a folder `dir` is inside, or the
/// repository that `dir` is a worktree of. A pattern is a
/// folder (`~/` for the home folder), and any of its parts may hold `*`:
/// `C:\Users\me\code\acme*` refuses every folder starting so there.
pub fn path_rule<'a>(dir: &Path, deny: &'a [String]) -> Option<&'a str> {
    if deny.is_empty() {
        return None;
    }
    // A worktree is its repository, wherever it lies.
    let elsewhere = repository(dir)
        .filter(|(_, git, common)| git != common)
        .map(|(_, _, common)| path_parts(&normalised(&common)));
    let places: Vec<Vec<String>> = std::iter::once(path_parts(dir)).chain(elsewhere).collect();
    let hit = deny.iter().find(|pattern| {
        rule_paths(pattern).any(|written| {
            let want = if pattern.contains('*') {
                path_parts_plain(&written)
            } else {
                path_parts(&written)
            };
            !want.is_empty()
                && places.iter().any(|here| {
                    want.len() <= here.len() && want.iter().zip(here).all(|(w, h)| matches(w, h))
                })
        })
    });
    hit.map(|pattern| pattern.trim())
}

/// The parts of a pattern with `*`, which cannot be resolved on disk: only
/// the folders before its first `*` are.
fn path_parts_plain(pattern: &Path) -> Vec<String> {
    let mut fixed = PathBuf::new();
    let mut rest: Vec<String> = Vec::new();
    for part in pattern.components() {
        let text = part.as_os_str().to_string_lossy().into_owned();
        if rest.is_empty() && !text.contains('*') {
            fixed.push(part);
        } else {
            rest.push(text.to_lowercase());
        }
    }
    let mut parts = path_parts(&fixed);
    parts.extend(rest);
    parts
}

/// Glob match with `*` only, case-insensitive. Used for `deny_remotes`.
pub fn matches(pattern: &str, key: &str) -> bool {
    let pattern = pattern.to_lowercase();
    let mut parts = pattern.split('*');
    let Some(first) = parts.next() else {
        return false;
    };
    let Some(mut rest) = key.strip_prefix(first) else {
        return false;
    };
    let mut last = first;
    let mut wildcard = false;
    for part in parts {
        wildcard = true;
        last = part;
        match rest.find(part) {
            Some(at) => rest = &rest[at + part.len()..],
            None => return false,
        }
    }
    if wildcard {
        last.is_empty() || key.ends_with(last)
    } else {
        rest.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// No disk is asked about another machine while no rule is on one: Windows
    /// looks for a machine that is not there for seconds.
    #[test]
    #[cfg(windows)]
    fn a_folder_of_another_machine_is_told_by_its_name() {
        for path in [r"\\host\share\x", "//host/share", r"\\?\UNC\host\share"] {
            assert!(on_network(Path::new(path)), "{path}");
        }
        for path in [r"C:\code", r"\\?\C:\code", "/code", "code"] {
            assert!(!on_network(Path::new(path)), "{path}");
        }
        let here = std::env::temp_dir().to_string_lossy().into_owned();
        let local = |rule: &str| rules_are_local(&[here.clone(), rule.to_string()]);
        assert!(local(r"C:\code\acme*") && local("~/acme") && local("relative"));
        assert!(!local(r"\\host\share\acme"));
        let away = ('D'..='Z').find(|d| !Path::new(&format!("{d}:\\")).exists());
        assert!(away.is_none_or(|d| !local(&format!("{d}:\\acme"))));
    }

    #[test]
    fn a_drive_is_read_in_every_shells_spelling() {
        for (word, path) in [
            ("/c/code/acme", "c:/code/acme"),
            ("/G/code/*/", "G:/code/*/"),
            ("/cygdrive/c/code", "c:/code"),
            ("/mnt/c/code", "c:/code"),
            ("/c", "c:/"),
            ("/c/", "c:/"),
        ] {
            assert_eq!(drive_path(word).as_deref(), Some(path), "{word}");
        }
        for word in [
            "",
            "/",
            "/usr/bin",
            "/mnt/data",
            "//c/share",
            "c/code",
            "C:/code",
            "/o:n",
            "/é/x",
        ] {
            assert_eq!(drive_path(word), None, "{word}");
        }
    }

    #[test]
    fn remotes_normalize_to_one_key() {
        for url in [
            "git@github.com:LimeFlash/Quipu.git",
            "https://github.com/limeflash/quipu",
            "https://user:pw@github.com/limeflash/quipu.git/",
            "ssh://git@github.com:22/limeflash/quipu.git",
            "  git://github.com/limeflash/quipu.git  ",
        ] {
            assert_eq!(
                normalize_remote(url).as_deref(),
                Some("github.com/limeflash/quipu"),
                "{url}"
            );
        }
        assert_eq!(
            normalize_remote("git@gitlab.work.example:team/sub/api.git").as_deref(),
            Some("gitlab.work.example/team/sub/api")
        );
        for local in [
            "/srv/git/repo.git",
            "../other",
            "C:\\repos\\x",
            "",
            "https://host/",
        ] {
            assert_eq!(normalize_remote(local), None, "{local}");
        }
    }

    #[test]
    fn globs() {
        assert!(matches("github.com/acme/*", "github.com/acme/api"));
        assert!(matches("GitHub.com/Acme/*", "github.com/acme/api"));
        assert!(matches("*.work.example/*", "gitlab.work.example/team/api"));
        assert!(matches("github.com/acme/api", "github.com/acme/api"));
        assert!(matches("*", "anything/at/all"));
        assert!(!matches("github.com/acme/*", "github.com/acme-labs/api"));
        assert!(!matches("github.com/acme/api", "github.com/acme/api2"));
        assert!(!matches("github.com/acme", "github.com/acme/api"));
        assert!(!matches("*/secret", "github.com/a/secret-notes"));
    }

    #[test]
    fn finds_the_repository_from_a_subdirectory_and_a_worktree() {
        let base = std::env::temp_dir().join(format!(
            "quipu-project-test-{}-{:x}",
            std::process::id(),
            crate::time::random_u64()
        ));
        let repo = base.join("repo");
        fs::create_dir_all(repo.join(".git/worktrees/wt")).unwrap();
        fs::create_dir_all(repo.join("src/deep")).unwrap();
        fs::write(repo.join(".git/config"), "[core]\n\tbare = false\n[remote \"origin\"]\n\turl = git@github.com:Owner/Repo.git\n\tfetch = +refs/heads/*\n").unwrap();
        assert_eq!(
            key_for(&repo.join("src/deep")),
            Key::Remote("github.com/owner/repo".into())
        );

        let worktree = base.join("wt");
        fs::create_dir_all(&worktree).unwrap();
        fs::write(
            worktree.join(".git"),
            format!("gitdir: {}\n", repo.join(".git/worktrees/wt").display()),
        )
        .unwrap();
        fs::write(repo.join(".git/worktrees/wt/commondir"), "../..\n").unwrap();
        assert_eq!(
            key_for(&worktree),
            Key::Remote("github.com/owner/repo".into())
        );
        let folder = [repo.to_string_lossy().into_owned()];
        assert!(path_refused(&worktree.join("src"), &folder));
        assert!(!path_refused(&base.join("other"), &folder));

        // The branch: none on the default one, the worktree's own otherwise.
        fs::write(repo.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        fs::write(
            repo.join(".git/worktrees/wt/HEAD"),
            "ref: refs/heads/fix/seek\n",
        )
        .unwrap();
        assert_eq!(branch_for(&repo.join("src")), "");
        assert_eq!(branch_for(&worktree), "fix/seek");
        fs::create_dir_all(repo.join(".git/refs/remotes/origin")).unwrap();
        fs::write(
            repo.join(".git/refs/remotes/origin/HEAD"),
            "ref: refs/remotes/origin/trunk\n",
        )
        .unwrap();
        assert_eq!(branch_for(&repo), "main", "trunk is the default here");
        fs::write(repo.join(".git/HEAD"), "0123abcd\n").unwrap();
        assert_eq!(branch_for(&repo), "", "a detached head");

        // Absolute paths of this repository, its worktree included, become
        // relative; the line stays; other places stay as they were.
        let key = "github.com/owner/repo";
        let place = format!(
            "{} (fn a), {}:12-30. Also {} and ~/notes.md",
            repo.join("src").join("deep").join("a.rs").display(),
            worktree.join("b.rs").display(),
            base.join("elsewhere").join("c.rs").display(),
        );
        assert_eq!(
            relative_place(&place, key),
            format!(
                "src/deep/a.rs (fn a), b.rs:12-30. Also {} and ~/notes.md",
                base.join("elsewhere").join("c.rs").display()
            )
        );
        assert_eq!(relative_place(&place, "github.com/other/repo"), place);
        assert_eq!(relative_place("src/a.rs, docs", key), "src/a.rs, docs");

        let bare = base.join("no-remote");
        fs::create_dir_all(bare.join(".git")).unwrap();
        fs::write(bare.join(".git/config"), "[core]\n").unwrap();
        assert_eq!(key_for(&bare), Key::Local(bare.clone()));

        // A folder without git whose namesake inside is a repository is that
        // repository, and so is a folder beside it; another name is not.
        let parent = base.join("mist");
        fs::create_dir_all(parent.join("mist/.git")).unwrap();
        fs::create_dir_all(parent.join("notes")).unwrap();
        fs::create_dir_all(base.join("other/mist/.git")).unwrap();
        fs::write(
            parent.join("mist/.git/config"),
            "[remote \"origin\"]\n\turl = https://github.com/Org/Mist.git\n",
        )
        .unwrap();
        let mist = Key::Remote("github.com/org/mist".into());
        assert_eq!(key_for(&parent), mist);
        assert_eq!(key_for(&parent.join("notes")), mist);
        assert_eq!(key_for(&base.join("other")), Key::None);
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn every_worktree_of_a_repository_without_a_remote_has_one_key() {
        let base = crate::newfile::scratch("one-key");
        let write = |path: PathBuf, text: &str| {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        // As git lays them out. It writes `/` in these files on Windows too.
        let linked = |folder: &str, common: &Path| {
            let git = common.join("worktrees").join(folder.replace('/', "-"));
            write(git.join("commondir"), "../..\n");
            let git = git.to_string_lossy().replace('\\', "/");
            write(base.join(folder).join(".git"), &format!("gitdir: {git}\n"));
            base.join(folder)
        };
        let local = |root: &Path| Key::Local(root.to_path_buf());

        let app = base.join("app");
        write(app.join(".git/config"), "[core]\n\tbare = false\n");
        assert_eq!(key_for(&app), local(&app));
        assert_eq!(key_for(&base.join("app/../app/./src")), local(&app));
        let app_wt = linked("app-wt", &app.join(".git"));
        assert_eq!(key_for(&app_wt.join("src")), local(&app));
        assert_eq!(
            key_for(&app_wt).project(7),
            key_for(&app).project(7),
            "the same text, whatever separator the path had"
        );
        assert!(!key_for(&app_wt).project(7).contains(".."));

        // A bare repository is its own folder, not the one it lies in.
        let bare = base.join("store.git");
        write(bare.join("config"), "[core]\n\tbare = true\n");
        assert_eq!(key_for(&linked("store-a", &bare)), local(&bare));
        assert_eq!(key_for(&linked("store-b", &bare)), local(&bare));
        // Kept beside its worktrees, it is the folder that points to it.
        let hub = base.join("hub");
        write(hub.join(".bare/config"), "[core]\n\tbare = true\n");
        write(hub.join(".git"), "gitdir: ./.bare\n");
        assert_eq!(key_for(&hub), local(&hub));
        assert_eq!(
            key_for(&linked("hub/main", &hub.join(".bare"))),
            local(&hub)
        );

        // Two submodules, and a worktree of each, are two projects.
        for name in ["one", "two"] {
            let sub = app.join(name);
            let git = app.join(".git/modules").join(name);
            write(
                sub.join(".git"),
                &format!("gitdir: ../.git/modules/{name}\n"),
            );
            write(
                git.join("config"),
                &format!("[core]\n\tworktree = ../../../{name}\n"),
            );
            assert_eq!(key_for(&sub), local(&sub));
            assert_eq!(key_for(&linked(&format!("{name}-wt"), &git)), local(&sub));
        }
        fs::remove_dir_all(&base).unwrap();
    }
}
