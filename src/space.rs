//! Spaces: the hard partition between work and personal memory
//! (docs/DESIGN.md §1.1). A space is a directory; a process opens one.
//!
//! There is no default space and no detection. A missing or unknown space is
//! an error for the caller to act on, never a fallback to another space.

use std::fs;
use std::io;
use std::path::PathBuf;

pub const CONFIG_FILE: &str = "config";
pub const SPOOL_DIR: &str = "spool";

/// Overrides the root of all spaces.
pub const HOME_ENV: &str = "QUIPU_HOME";
/// Set by Quipu on processes it starts itself (model calls, eval), so they
/// are never captured as if they were the person's work.
pub const INTERNAL_ENV: &str = "QUIPU_INTERNAL";
/// The same mark for the memory this one replaces, which is still running
/// beside it and must not capture our model calls either.
pub const OLD_INTERNAL_ENV: &str = "ENGRAM_INTERNAL";
/// Set to keep a hook from starting a drain (the eval harness drains by
/// itself, at moments it chooses).
pub const NO_AUTODRAIN_ENV: &str = "QUIPU_NO_AUTODRAIN";

/// Where the eval harness keeps frozen sessions, questions and reports:
/// beside the spaces, `~/.quipu-eval`. The hook never captures under it.
pub fn eval_home() -> Option<PathBuf> {
    let home = home()?;
    let mut name = home.file_name()?.to_os_string();
    name.push("-eval");
    Some(home.with_file_name(name))
}

/// Root of all spaces: `$QUIPU_HOME`, else `~/.quipu`.
pub fn home() -> Option<PathBuf> {
    // A relative override would mean a different place for every process,
    // decided by where it was started: not accepted.
    if let Some(dir) = std::env::var_os(HOME_ENV).filter(|v| !v.is_empty()) {
        let dir = PathBuf::from(dir);
        return dir.is_absolute().then_some(dir);
    }
    // On Windows the profile comes first: a shell such as Git Bash sets its
    // own HOME, and the hook and the server must agree on the place.
    let names: [&str; 2] = if cfg!(windows) {
        ["USERPROFILE", "HOME"]
    } else {
        ["HOME", "USERPROFILE"]
    };
    let user = names
        .iter()
        .find_map(|name| std::env::var_os(name).filter(|v| !v.is_empty()))?;
    Some(PathBuf::from(user).join(".quipu"))
}

/// Lowercase letters, digits and `-`, at most 32 bytes. Keeps the name safe
/// as a directory name on both OSes and in hook command lines.
pub fn valid_name(name: &str) -> bool {
    (1..=32).contains(&name.len())
        && name
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        && !name.starts_with('-')
}

/// A session id as a file name: letters, digits and `-` only, so it cannot
/// leave the directory it is put in.
pub fn safe_name(session: &str) -> String {
    session
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(64)
        .collect()
}

/// The directory of an initialised space, or `None`.
pub fn open(name: &str) -> Option<PathBuf> {
    if !valid_name(name) {
        return None;
    }
    let dir = home()?.join(name);
    dir.join(CONFIG_FILE).is_file().then_some(dir)
}

/// Settings read from a space's `config` file (`key = value` lines).
#[derive(Debug, Default, PartialEq)]
pub struct Config {
    /// Glob patterns over project keys (`host/owner/repo`) that this space
    /// must never record: the second fence between work and personal.
    pub deny_remotes: Vec<String>,
    /// Folders whose work is never captured here (`deny_paths`): for work
    /// folders that are not repositories with a remote.
    pub deny_paths: Vec<String>,
    /// This machine's id in this space; 0 if the config has none.
    pub machine_id: u64,
    /// The model chain, one `backend = …` line each, main first.
    pub backends: Vec<String>,
    /// A second opinion on finished records, as `worth::from_config` reads
    /// it; empty for none, which is the default.
    pub second_opinion: String,
    /// A decision model that must also agree before a record about the user
    /// is let in, as `worth::user_check_from_config` reads it; empty for none.
    pub user_check: String,
    /// Where this space syncs to, as `sync::remote` reads it: `folder
    /// <path>`. Empty for a space that stays on this machine, which is the
    /// default.
    pub sync: String,
    /// `remind = on`: the prompt reminder may speak (see `remind`). Off by
    /// default; an experiment.
    pub remind: bool,
    /// The language records are written in, as the config has it; read it
    /// through [`Config::language`], which supplies the default.
    language: String,
}

/// The language records are written in when the config names none.
const DEFAULT_LANGUAGE: &str = "English";

impl Config {
    pub fn language(&self) -> &str {
        if self.language.is_empty() {
            DEFAULT_LANGUAGE
        } else {
            &self.language
        }
    }
}

/// The space's settings. An unreadable config is an error, never an empty
/// one: an empty config has no `deny_remotes`, so reading it as empty would
/// open the fence between work and personal exactly when something is wrong.
pub fn read_config(dir: &std::path::Path) -> io::Result<Config> {
    Ok(parse_config(&fs::read_to_string(dir.join(CONFIG_FILE))?))
}

fn parse_config(text: &str) -> Config {
    let mut config = Config::default();
    // A BOM from a Windows editor would make the first key match nothing.
    for line in text.trim_start_matches('\u{feff}').lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key.trim() == "backend" {
            config.backends.push(value.trim().to_string());
        }
        if key.trim() == "second_opinion" {
            config.second_opinion = value.trim().to_string();
        }
        if key.trim() == "user_check" {
            config.user_check = value.trim().to_string();
        }
        if key.trim() == "sync" {
            config.sync = value.trim().to_string();
        }
        if key.trim() == "remind" {
            config.remind = value.trim() == "on";
        }
        if key.trim() == "language" {
            config.language = value.trim().to_string();
        }
        if key.trim() == "machine_id" {
            config.machine_id = u64::from_str_radix(value.trim(), 16).unwrap_or(0);
        }
        if key.trim() == "deny_paths" {
            // A comma never ends a folder's name here: one folder a line is
            // the safe way, and commas still split as in deny_remotes.
            config.deny_paths.extend(
                value
                    .split(',')
                    .map(|p| p.trim().to_string())
                    .filter(|p| !p.is_empty()),
            );
        }
        if key.trim() == "deny_remotes" {
            // Every line adds: a second line never lifts the first fence.
            config.deny_remotes.extend(
                value
                    .split(',')
                    .map(|p| p.trim().to_string())
                    .filter(|p| !p.is_empty()),
            );
        }
    }
    config
}

/// Sets or removes one `key = value` line of a space's config, leaving every
/// other line as it is. The file is replaced whole, never half written.
pub fn set_line(dir: &std::path::Path, key: &str, value: Option<&str>) -> io::Result<()> {
    // A line break in the value would start another setting.
    if value.is_some_and(|v| v.chars().any(char::is_control)) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "a setting has no control characters",
        ));
    }
    let path = dir.join(CONFIG_FILE);
    let mut text: String = fs::read_to_string(&path)?
        .lines()
        .filter(|l| l.split_once('=').is_none_or(|(k, _)| k.trim() != key))
        .map(|l| format!("{l}\n"))
        .collect();
    if let Some(value) = value {
        text.push_str(&format!("{key} = {}\n", value.trim()));
    }
    let tmp = dir.join(format!(
        ".{CONFIG_FILE}.{:x}.tmp",
        crate::time::random_u64()
    ));
    fs::write(&tmp, text)?;
    fs::rename(&tmp, &path)
}

/// Sets or removes the `sync` line.
pub fn set_sync(dir: &std::path::Path, line: Option<&str>) -> io::Result<()> {
    set_line(dir, "sync", line)
}

/// Replaces the `backend = …` lines of a space's config with `lines`, in
/// order, where the first old one stood (or at the end). Every other line is
/// left as it is; the file is replaced whole.
pub fn set_backends(dir: &std::path::Path, lines: &[String]) -> io::Result<()> {
    if lines.iter().any(|l| l.chars().any(char::is_control)) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "a model line has no control characters",
        ));
    }
    let path = dir.join(CONFIG_FILE);
    let old = fs::read_to_string(&path)?;
    let mut text = String::new();
    let mut put = false;
    let write_all = |text: &mut String| {
        for line in lines {
            text.push_str(&format!("backend = {line}\n"));
        }
    };
    for line in old.lines() {
        let is_backend = line
            .split_once('=')
            .is_some_and(|(key, _)| key.trim() == "backend");
        if is_backend {
            if !put {
                write_all(&mut text);
                put = true;
            }
        } else {
            text.push_str(line);
            text.push('\n');
        }
    }
    if !put {
        write_all(&mut text);
    }
    let tmp = dir.join(format!(
        ".{CONFIG_FILE}.{:x}.tmp",
        crate::time::random_u64()
    ));
    fs::write(&tmp, text)?;
    fs::rename(&tmp, &path)
}

/// Creates the space if it does not exist. Idempotent.
pub fn init(name: &str) -> io::Result<PathBuf> {
    let root =
        home().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no home directory"))?;
    init_in(&root, name)
}

/// Like [`init`], under an explicit root. Used by the eval harness, which
/// works in a throwaway directory.
pub fn init_in(root: &std::path::Path, name: &str) -> io::Result<PathBuf> {
    if !valid_name(name) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "space name must be 1-32 chars of a-z, 0-9, -",
        ));
    }
    let dir = root.join(name);
    fs::create_dir_all(dir.join(SPOOL_DIR))?;
    restrict(root)?;
    restrict(&dir)?;
    let config = dir.join(CONFIG_FILE);
    if !config.exists() {
        let body = format!(
            "version = 1\nmachine_id = {:016x}\n",
            crate::time::random_u64()
        );
        let tmp = dir.join(".config.tmp");
        fs::write(&tmp, body)?;
        restrict(&tmp)?;
        fs::rename(&tmp, &config)?;
    }
    Ok(dir)
}

/// Owner-only permissions. On Windows the profile directory's ACL already
/// limits access to the user.
#[cfg(unix)]
fn restrict(path: &std::path::Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let mode = if path.is_dir() { 0o700 } else { 0o600 };
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
}

#[cfg(not(unix))]
fn restrict(_path: &std::path::Path) -> io::Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{parse_config, valid_name};

    #[test]
    fn config_lines() {
        let config = parse_config(
            "version = 1\nmachine_id = ab\ndeny_remotes = github.com/acme/*, *.work.example/* ,\n",
        );
        assert_eq!(
            config.deny_remotes,
            ["github.com/acme/*", "*.work.example/*"]
        );
        assert!(parse_config("").deny_remotes.is_empty());
        // A BOM and a second line never lift the fence.
        assert_eq!(
            parse_config("\u{feff}deny_remotes = a/*\ndeny_remotes = b/*\n").deny_remotes,
            ["a/*", "b/*"]
        );
        assert_eq!(
            parse_config("deny_paths = C:\\Users\\me\\work\ndeny_paths = D:\\nb*, ~/x\n")
                .deny_paths,
            ["C:\\Users\\me\\work", "D:\\nb*", "~/x"]
        );
    }

    #[test]
    fn names() {
        for ok in ["personal", "work", "w-2", "a"] {
            assert!(valid_name(ok));
        }
        for bad in ["", "Work", "a/b", "..", "-x", "a b", "a.b", &"x".repeat(33)] {
            assert!(!valid_name(bad), "accepted {bad:?}");
        }
    }
}
