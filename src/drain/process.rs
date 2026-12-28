//! The process a drain runs in: the lock that lets one run at a time, and
//! starting one that outlives its caller.

use std::fs;
use std::io::{self, Write};
use std::path::Path;

use crate::space;

const LOCK_FILE: &str = "state/drain.lock";

/// Holds the space's drain lock. `None` when a drain holds it now.
pub fn exclusive(space_dir: &Path) -> io::Result<Option<Lock>> {
    Lock::take(&space_dir.join(LOCK_FILE))
}

/// One process at a time: an operating system lock on a file that stays
/// where it is. It ends with its holder, however the holder ended, so there
/// is no dead lock to recognise and nothing depends on a clock or on a
/// process id. Drains and sync cycles each have one per space.
pub struct Lock {
    file: fs::File,
}

impl Lock {
    /// The lock, or `None` when someone holds it.
    pub fn take(path: &Path) -> io::Result<Option<Lock>> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(path)?;
        match file.try_lock() {
            Ok(()) => {}
            Err(fs::TryLockError::WouldBlock) => return Ok(None),
            Err(fs::TryLockError::Error(e)) => return Err(e),
        }
        // Never read here. A version before this one goes by the process id
        // in the file: with it there, going back to one leaves no lock stuck.
        let _ = file.set_len(0);
        let _ = writeln!(file, "{}", std::process::id());
        Ok(Some(Lock { file }))
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        // Said, not left to the closing: a child process started at this
        // moment by another thread holds a copy of the file until it runs
        // its own program, and with it the lock.
        let _ = self.file.unlock();
    }
}

/// Starts `quipu drain` for a space as a process of its own and does not
/// wait for it. The drain takes a lock, so several starts do not mean
/// several drains. It is cut loose from the caller on purpose: the hook must
/// return at once, and a signal sent to the agent's process group, or the
/// MCP server ending, must not kill a drain in the middle of a model call.
/// It waits for the space's pace, unlike one that a person starts.
pub fn start_detached(space: &str) {
    start_own(&["drain", "--space", space, "--quiet", "--paced"]);
}

/// Starts `quipu <command> --space <space> --quiet` as a process of its
/// own, not waited for and not tied to the caller's console or process
/// group.
pub fn start_own_command(name: &str, space: &str) {
    start_own(&[name, "--space", space, "--quiet"]);
}

fn start_own(args: &[&str]) {
    if std::env::var_os(space::NO_AUTODRAIN_ENV).is_some() {
        return;
    }
    let Some(mut command) = own_command(args) else {
        return;
    };
    // Reaped from a thread of its own: a long-running server (the MCP one
    // starts a drain every minute) would otherwise keep every finished one
    // as a zombie until it exits. A short-lived caller simply exits first.
    if let Ok(mut child) = command.spawn() {
        let _ = std::thread::Builder::new()
            .name("reap".into())
            .spawn(move || child.wait());
    }
}

/// Where this program is installed. An update removes the file and puts a new
/// one in its place; for a process that still runs the old one Linux then
/// gives the path with " (deleted)" after it. That is no file, and must not be
/// started or written into an agent's settings.
pub fn own_program() -> std::io::Result<std::path::PathBuf> {
    std::env::current_exe().map(installed_at)
}

fn installed_at(exe: std::path::PathBuf) -> std::path::PathBuf {
    let before = exe
        .to_str()
        .and_then(|path| path.strip_suffix(" (deleted)"));
    match before {
        Some(path) if cfg!(target_os = "linux") && !exe.exists() => path.into(),
        _ => exe,
    }
}

/// This program with `args`, set to run on after the caller has ended, with
/// no input, output or console of the caller's.
pub fn own_command(args: &[&str]) -> Option<std::process::Command> {
    let mut command = std::process::Command::new(own_program().ok()?);
    command
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // The child is created with handle inheritance on, so this
        // process's own pipes would go to it and whoever waits for them to
        // close would wait for the whole drain.
        keep_std_handles_here();
        // CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP: no console flashes up
        // and the drain is not tied to the agent's console.
        command.creation_flags(0x0800_0000 | 0x0000_0200);
    }
    Some(command)
}

/// Marks this process's standard handles as not inheritable.
#[cfg(windows)]
fn keep_std_handles_here() {
    use std::os::windows::io::AsRawHandle;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetHandleInformation(handle: *mut core::ffi::c_void, mask: u32, flags: u32) -> i32;
    }
    const HANDLE_FLAG_INHERIT: u32 = 1;
    for handle in [
        io::stdin().as_raw_handle(),
        io::stdout().as_raw_handle(),
        io::stderr().as_raw_handle(),
    ] {
        if !handle.is_null() {
            // A failure leaves things as they were.
            unsafe { SetHandleInformation(handle.cast(), HANDLE_FLAG_INHERIT, 0) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drain::events::CLAIM_PREFIX;
    use crate::drain::events::move_into;
    use crate::drain::run_locked;
    use crate::drain::tests::*;
    use crate::spool;

    #[test]
    fn only_one_drain_runs_at_a_time_and_a_dead_one_is_taken_over_at_once() {
        let space = temp_space();
        turn(&space, "s1", 1);
        let lock = space.join(LOCK_FILE);
        let held = Lock::take(&lock).unwrap().unwrap();
        // Neither the clock nor what the file says lets a second one in.
        fs::File::options()
            .write(true)
            .open(&lock)
            .unwrap()
            .set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(86_400))
            .unwrap();
        assert_eq!(
            run_locked(&opts(&space, false), &chain(&space, vec![Ok(REPLY)])).unwrap(),
            None
        );
        assert_eq!(
            files(&space.join(space::SPOOL_DIR)),
            4,
            "nothing was touched"
        );
        drop(held);

        // What a killed process leaves: the file, and a claim. An empty file
        // is one that died before it wrote its id.
        for left in ["", "4000000000\n"] {
            fs::write(&lock, left).unwrap();
            assert!(Lock::take(&lock).unwrap().is_some(), "{left:?}");
        }
        let spool_dir = space.join(space::SPOOL_DIR);
        let claim = spool_dir.join(format!("{CLAIM_PREFIX}4000000000-dead-0"));
        fs::create_dir_all(&claim).unwrap();
        for file in spool::list(&spool_dir).unwrap() {
            move_into(&file, &claim).unwrap();
        }
        let report = run_locked(&opts(&space, false), &chain(&space, vec![Ok(REPLY)]))
            .unwrap()
            .unwrap();
        assert_eq!(report.records, 3);
        assert!(Lock::take(&lock).unwrap().is_some(), "the lock is released");
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn a_process_older_than_an_update_names_the_new_program() {
        let space = temp_space();
        let program = space.join("quipu");
        let gone = space.join("quipu (deleted)");
        let named = if cfg!(target_os = "linux") {
            program.clone()
        } else {
            gone.clone()
        };
        assert_eq!(installed_at(gone.clone()), named);
        assert_eq!(installed_at(program.clone()), program);
        // A file that really has this name keeps it.
        fs::write(&gone, "x").unwrap();
        assert_eq!(installed_at(gone.clone()), gone);
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn many_at_once_and_only_one_has_the_lock() {
        let space = temp_space();
        let lock = space.join(LOCK_FILE);
        for _ in 0..200 {
            let gate = std::sync::Barrier::new(6);
            let held = std::sync::atomic::AtomicUsize::new(0);
            std::thread::scope(|scope| {
                for _ in 0..6 {
                    scope.spawn(|| {
                        gate.wait();
                        let mine = Lock::take(&lock).unwrap();
                        if mine.is_some() {
                            held.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        }
                        // Kept until everyone has tried.
                        gate.wait();
                    });
                }
            });
            assert_eq!(held.into_inner(), 1);
        }
        fs::remove_dir_all(&space).unwrap();
    }
}
