//! Spaces: the hard partition between work and personal memory
//! (docs/DESIGN.md §1.1). A space is a directory; a process opens one.
//!
//! There is no default space and no detection. A missing or unknown space is
//! an error for the caller to act on, never a fallback to another space.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const CONFIG_FILE: &str = "config";
pub const SPOOL_DIR: &str = "spool";
/// Held while the config is read, changed and written. A file of its own:
/// the config itself is replaced by each write.
const CONFIG_LOCK: &str = "config.lock";
/// How long a writer waits for another one.
const LOCK_WAIT: Duration = Duration::from_secs(10);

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
    Some(user_home()?.join(".quipu"))
}

/// The person's home directory.
pub fn user_home() -> Option<PathBuf> {
    homes().into_iter().next()
}

/// Every folder that may be the person's home, the surest first. On Windows
/// that is the profile: a shell such as Git Bash sets its own HOME, and the
/// hook and the server must agree on the place.
pub fn homes() -> Vec<PathBuf> {
    let names: [&str; 2] = if cfg!(windows) {
        ["USERPROFILE", "HOME"]
    } else {
        ["HOME", "USERPROFILE"]
    };
    let mut homes: Vec<PathBuf> = names
        .iter()
        .filter_map(std::env::var_os)
        .filter(|home| !home.is_empty())
        .map(PathBuf::from)
        .collect();
    homes.dedup();
    homes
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
    /// Who writes the records, as `writer::Writer::from_config` reads it;
    /// empty for the default, a model of the chain.
    pub writer: String,
    /// `pace = <minutes>`: how often the program starts a round by itself, as
    /// `pace::minutes` reads it; empty for off, which is the default.
    pub pace: String,
    /// `arrival = on`: a session that moves into another project is given
    /// its memory (see `arrival`). Off by default.
    pub arrival: bool,
    /// `start_chars`, as the config has it; read it through
    /// [`Config::start_chars`].
    start_chars: String,
    /// `helper_commands`, as the config has it (see `helper_commands`).
    pub helper_commands: String,
    /// The language records are written in, as the config has it; read it
    /// through [`Config::language`], which supplies the default.
    language: String,
}

/// The language records are written in when the config names none.
const DEFAULT_LANGUAGE: &str = "English";

impl Config {
    /// Characters of the session-start block.
    pub fn start_chars(&self) -> usize {
        crate::start_block::chars(&self.start_chars)
    }

    /// See [`crate::start_block::note`].
    pub fn start_chars_note(&self) -> Option<String> {
        crate::start_block::note(&self.start_chars)
    }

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
        if key.trim() == "writer" {
            config.writer = value.trim().to_string();
        }
        if key.trim() == "pace" {
            config.pace = value.trim().to_string();
        }
        if key.trim() == "arrival" {
            config.arrival = value.trim() == "on";
        }
        if key.trim() == "start_chars" {
            config.start_chars = value.trim().to_string();
        }
        if key.trim() == "helper_commands" {
            config.helper_commands = value.trim().to_string();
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
    let _lock = lock_config(dir)?;
    let path = dir.join(CONFIG_FILE);
    let mut text: String = fs::read_to_string(&path)?
        .lines()
        .filter(|l| l.split_once('=').is_none_or(|(k, _)| k.trim() != key))
        .map(|l| format!("{l}\n"))
        .collect();
    if let Some(value) = value {
        text.push_str(&format!("{key} = {}\n", value.trim()));
    }
    crate::newfile::replace_private(&path, &text)
}

/// One change of a space's config at a time, between processes as well as
/// threads. The system releases the lock of a process that ended, however it
/// ended; one that holds it and does not finish is an error, not a hang.
fn lock_config(dir: &Path) -> io::Result<fs::File> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let file = options.open(dir.join(CONFIG_LOCK))?;
    let deadline = Instant::now() + LOCK_WAIT;
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(fs::TryLockError::WouldBlock) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(fs::TryLockError::WouldBlock) => {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "another program is changing this space's settings",
                ));
            }
            Err(fs::TryLockError::Error(e)) => return Err(e),
        }
    }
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
    let _lock = lock_config(dir)?;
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
    crate::newfile::replace_private(&path, &text)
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
    // Two first runs at once must agree on one machine id.
    let _lock = lock_config(&dir)?;
    if !config.exists() {
        let body = format!(
            "version = 1\nmachine_id = {:016x}\n",
            crate::time::random_u64()
        );
        crate::newfile::replace_private(&config, &body)?;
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
    use super::{CONFIG_FILE, init_in, parse_config, set_backends, set_line, valid_name};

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
    fn writers_at_once_lose_no_line_and_the_file_stays_private() {
        let root = crate::newfile::scratch("space-writers");
        let dir = init_in(&root, "personal").unwrap();
        std::thread::scope(|scope| {
            for writer in 0..8 {
                let dir = &dir;
                scope.spawn(move || {
                    for turn in 0..5 {
                        set_line(dir, &format!("key{writer}-{turn}"), Some("v")).unwrap();
                        set_backends(dir, &[format!("command m{writer}")]).unwrap();
                    }
                });
            }
        });
        let text = std::fs::read_to_string(dir.join(CONFIG_FILE)).unwrap();
        assert_eq!(text.matches("key").count(), 40, "{text}");
        assert_eq!(text.matches("machine_id").count(), 1);
        assert_eq!(text.matches("backend = ").count(), 1);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(dir.join(CONFIG_FILE))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        // No temporary file is left behind.
        let left = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .count();
        assert_eq!(left, 0);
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
