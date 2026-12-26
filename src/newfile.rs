//! New files that are never seen half-written: filled under a temporary
//! name, then renamed into place. The spool, the log and the index all make
//! their files this way, so that readers need no lock.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::time;

/// A file stem that sorts by `order` (a time or a clock value) and does not
/// collide between processes or within one.
pub fn stem(order: u128) -> String {
    format!(
        "{order:020}-{}-{:04x}",
        std::process::id(),
        time::random_u64() & 0xffff
    )
}

/// Creates `<dir>/<stem>.<ext>` by letting `fill` write a temporary file
/// beside it. On any failure nothing is left behind.
pub fn create(
    dir: &Path,
    stem: &str,
    ext: &str,
    fill: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<PathBuf> {
    let tmp = dir.join(format!(".{stem}.tmp"));
    let path = dir.join(format!("{stem}.{ext}"));
    let result = fill(&tmp)
        .and_then(|()| owner_only(&tmp))
        .and_then(|()| fs::rename(&tmp, &path));
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result.map(|()| path)
}

/// Readable and writable by the owner alone. On Windows the profile
/// directory's ACL already says so.
pub fn owner_only(path: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    }
    let _ = path;
    Ok(())
}

/// Writes a file that only the owner can read, from its first byte: a
/// request to a model, with a session's text in it.
pub fn write_private(path: &Path, body: &str) -> io::Result<()> {
    use std::io::Write;
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)?.write_all(body.as_bytes())
}

/// Replaces `path` whole, so that no reader sees half of it: a temporary file
/// beside it, its owner's alone from its first byte and on the disk before the
/// rename. On any failure the old file stays and nothing is left behind.
pub fn replace_private(path: &Path, body: &(impl AsRef<[u8]> + ?Sized)) -> io::Result<()> {
    use std::io::Write;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let tmp = path.with_file_name(format!(".{name}.{:x}.tmp", time::random_u64()));
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&tmp)?;
    let written = file.write_all(body.as_ref()).and_then(|()| file.sync_all());
    drop(file);
    let result = written.and_then(|()| fs::rename(&tmp, path));
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

/// How long a change of a settings file waits for the one before it. Each
/// flushes the disk, which can take a second on a busy machine. No hook
/// waits here.
const LOCK_WAIT: Duration = Duration::from_secs(10);

/// One change of a settings file at a time, between processes as well as
/// threads. The system releases the lock of a process that ended, however it
/// ended; one that holds it and does not finish is an error, not a hang.
pub struct ChangeLock {
    file: fs::File,
}

impl ChangeLock {
    /// `busy` is what the error says when the wait was in vain.
    pub fn take(path: &Path, busy: &str) -> io::Result<ChangeLock> {
        let mut options = fs::OpenOptions::new();
        options.write(true).create(true).truncate(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let file = options.open(path)?;
        let deadline = Instant::now() + LOCK_WAIT;
        loop {
            match file.try_lock() {
                Ok(()) => return Ok(ChangeLock { file }),
                Err(fs::TryLockError::WouldBlock) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(fs::TryLockError::WouldBlock) => {
                    return Err(io::Error::new(io::ErrorKind::TimedOut, busy));
                }
                Err(fs::TryLockError::Error(e)) => return Err(e),
            }
        }
    }
}

impl Drop for ChangeLock {
    fn drop(&mut self) {
        // Said, not left to the closing: a child process that another thread
        // starts at this moment has a copy of the file, and with it the lock,
        // until it runs its own program.
        let _ = self.file.unlock();
    }
}

/// Removes the files in `dir` last changed more than `secs` ago: what a
/// process that was killed could not remove itself.
pub fn sweep(dir: &Path, secs: u64, keep: impl Fn(&Path) -> bool) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        let old = entry
            .metadata()
            .ok()
            .filter(|m| m.is_file())
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age.as_secs() >= secs);
        if old && !keep(&path) {
            let _ = fs::remove_file(path);
        }
    }
}

/// A folder for one test, removed when the test's thread ends: a test that
/// makes its folders here leaves nothing behind in the system's temporary
/// directory, whether it passes or not.
#[cfg(test)]
pub fn scratch(name: &str) -> PathBuf {
    struct Made(std::cell::RefCell<Vec<PathBuf>>);
    impl Drop for Made {
        fn drop(&mut self) {
            for dir in self.0.borrow().iter() {
                let _ = fs::remove_dir_all(dir);
            }
        }
    }
    thread_local! {
        static MADE: Made = const { Made(std::cell::RefCell::new(Vec::new())) };
    }
    let dir = std::env::temp_dir().join(format!(
        "quipu-test-{name}-{}-{:x}",
        std::process::id(),
        time::random_u64()
    ));
    fs::create_dir_all(&dir).expect("a folder in the temporary directory");
    MADE.with(|made| made.0.borrow_mut().push(dir.clone()));
    dir
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_lock_is_free_when_it_is_dropped_though_a_child_has_a_copy() {
        let path = scratch("change-lock").join("x.lock");
        let held = ChangeLock::take(&path, "busy").unwrap();
        // What a child process has between its start and its own program.
        let _copy = held.file.try_clone().unwrap();
        drop(held);
        let other = fs::OpenOptions::new().write(true).open(&path).unwrap();
        assert!(other.try_lock().is_ok());
    }
}
