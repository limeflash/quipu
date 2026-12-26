//! The files of the spool: reading a captured event, claiming and releasing
//! them, and which project the work of one belongs to.

use std::path::{Path, PathBuf};
use std::{fs, io};

use crate::capture::{self, Kind};
use crate::project::{self, Key};
use crate::{hook, spool, time, trust};

pub(super) const STALE_CLAIM_SECS: u64 = 1800;
pub const EVENT_RETENTION_DAYS: u64 = 14;
pub(super) const CLAIM_PREFIX: &str = ".claimed-";
/// Where drained events are kept for a while, one directory per day.
pub(crate) const EVENTS_DIR: &str = "events";

/// A captured event and the spool file it is in.
pub(super) struct Event {
    pub(super) path: PathBuf,
    pub(super) event: capture::Event,
}

impl std::ops::Deref for Event {
    type Target = capture::Event;

    fn deref(&self) -> &capture::Event {
        &self.event
    }
}

/// What a spool file turned out to be.
pub(super) enum Read {
    Event(Box<Event>),
    /// Not an event this version understands.
    Unknown,
    /// Could not be read just now; it may be one.
    Unreadable,
}

pub(super) fn read_event(path: &Path) -> Read {
    let Ok(text) = fs::read_to_string(path) else {
        return Read::Unreadable;
    };
    match capture::Event::from_json(&text) {
        Some(event) => Read::Event(Box::new(Event {
            path: path.to_path_buf(),
            event,
        })),
        // Not ours to judge: it waits for the version that wrote it.
        None if capture::Event::from_the_future(&text) => Read::Unreadable,
        None => Read::Unknown,
    }
}

pub(super) fn move_into(path: &Path, dir: &Path) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    fs::rename(path, dir.join(path.file_name().unwrap_or_default()))
}

/// Puts the files of claims older than half an hour back into the spool:
/// their owner is gone.
pub(super) fn recover_stale_claims(spool: &Path, now: u64, all: bool) {
    let Ok(entries) = fs::read_dir(spool) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        if !entry
            .file_name()
            .to_string_lossy()
            .starts_with(CLAIM_PREFIX)
            || !path.is_dir()
        {
            continue;
        }
        let age = entry
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| now.saturating_sub(d.as_secs()));
        if all || age >= STALE_CLAIM_SECS {
            release(&path, spool);
        }
    }
}

pub(super) fn release(claim: &Path, spool: &Path) {
    for file in spool::list(claim).unwrap_or_default() {
        let _ = move_into(&file, spool);
    }
    let _ = fs::remove_dir(claim);
}

/// The project an event belongs to: the repository of the file it touched,
/// else of the directory a changing shell command moved into (`cd`,
/// `Set-Location`, `pushd`, `git -C`), else of the directory it ran in.
/// Without the middle step, `cd ../other; git commit` from a session started
/// in one repository filed the work under that one (about 3% of shell
/// changes, measured 2026-12-20). Read-only commands keep the session's
/// directory: reading another repository is mostly research for this one.
pub(super) fn project_of(event: &Event, machine: u64) -> String {
    project::key_for(&repo_dir(event)).project(machine)
}

/// The directory whose repository [`project_of`] chose for the event.
// ponytail: the branch is read when the batch is drained, not captured; a
// checkout in the minutes between the two files the record under the new one.
pub(crate) fn repo_dir(event: &capture::Event) -> PathBuf {
    let target = Path::new(&event.target);
    let moved = (event.kind == Kind::Change
        && event.target.is_empty()
        && matches!(event.tool.as_str(), "Bash" | "PowerShell" | "shell"))
    .then(|| {
        // In PowerShell the last quote of `"C:\my dir\"` is not escaped.
        let escapes = event.tool != "PowerShell";
        command_dir(&event.input, Path::new(&event.cwd), escapes)
    })
    .flatten();
    [
        target.is_absolute().then(|| target.parent()).flatten(),
        moved.as_deref(),
        Some(Path::new(&event.cwd)),
    ]
    .into_iter()
    .flatten()
    .find(|dir| project::key_for(dir) != Key::None)
    .unwrap_or(Path::new(&event.cwd))
    .to_path_buf()
}

/// The first directory a shell command moves into: `cd <dir>`, `cd /d <dir>`,
/// `Set-Location [-Path|-LiteralPath] <dir>`, `pushd <dir>`, `sl <dir>` at
/// the start of a statement, or `git -C <dir>` anywhere. Relative to `cwd`;
/// the home folder in front is written out, someone else's (`~name/`) is not.
/// What is quoted or in a here-document is text here: a script being written,
/// a commit message, a command for another machine. Only the script of a
/// shell that runs here is read (`sh -c '…'`, `sh <<EOF`). `escapes` tells
/// whether a backslash in front of a quote does.
fn command_dir(command: &str, cwd: &Path, escapes: bool) -> Option<PathBuf> {
    let mut bare = hook::without_heredocs(command, true);
    if escapes {
        bare = hook::without_escaped_quotes(&bare);
    }
    let mut words: Vec<(String, bool)> = Vec::new();
    let quoted = hook::shell_words(&bare, true, |word, quoted| {
        words.push((word.to_string(), quoted));
    });
    let mut statements = words.split(|(word, quoted)| !quoted && hook::ends_command(word));
    let enters = |verb: &str| hook::ENTER.iter().any(|v| v.eq_ignore_ascii_case(verb));
    let dir = statements.find_map(|statement| match statement {
        [(verb, false), rest @ ..] if enters(verb) => rest.iter().map(|(w, _)| w).find(|w| {
            !w.starts_with('-')
                && !w.eq_ignore_ascii_case("/d")
                && (!w.starts_with('$') || hook::from_home(w).is_some())
        }),
        _ => statement
            .windows(3)
            .find(|w| w[0] == ("git".to_string(), false) && w[1].0 == "-C")
            .map(|w| &w[2].0),
    });
    let Some(dir) = dir else {
        // Also behind `sudo`, `timeout 60` or `CI=1`.
        let runs_shell = |statement: &str| {
            trust::program_of(&mut statement.split_whitespace())
                .is_some_and(|program| trust::is_shell(&program.to_ascii_lowercase()))
        };
        // `X="a b" bash`: a value with a space in it is still one word.
        let mut flat = bare.clone();
        for (text, _) in quoted.iter().filter(|(t, _)| !t.contains(['`', '$'])) {
            for quote in ['"', '\''] {
                flat = flat.replace(&format!("={quote}{text}{quote}"), "=_");
            }
        }
        if !flat.split([';', '&', '|', '\n', '(']).any(runs_shell) {
            return None;
        }
        let bodies = hook::heredocs(command).into_iter();
        let bodies = bodies.map(|(body, _)| (&command[body], true));
        let mut texts = quoted.into_iter().chain(bodies);
        return texts.find_map(|(text, script)| script.then(|| command_dir(text, cwd, escapes))?);
    };
    // `cd C:\lib\ && make`: the last `\` was read as one that escapes the space.
    let dir = dir.trim_end();
    let dir = match hook::from_home(dir) {
        // Of two homes, the one that has the folder.
        Some(homes) => homes.iter().find(|d| d.is_dir()).or(homes.first())?.clone(),
        None => PathBuf::from(project::from_bash(dir).unwrap_or_else(|| dir.to_string())),
    };
    Some(if dir.is_absolute() {
        dir
    } else {
        cwd.join(dir)
    })
}

/// The name of an event's file, which it keeps wherever it is moved. It
/// begins with the time (see [`crate::newfile::stem`]).
pub(super) fn stem(event: &Event) -> String {
    let name = event.path.file_stem().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

/// When the event of that name was captured, in nanoseconds.
pub(crate) fn captured_at(stem: &str) -> Option<u64> {
    stem.get(..20)?.parse().ok()
}

/// The project of the directory a turn ended in, when the turn read files of
/// that project and of no other.
pub(super) fn read_in_place(turn: &[Event], end: &Event, machine: u64) -> Option<String> {
    let here = project::key_for(Path::new(&end.cwd)).project(machine);
    let mut read = turn
        .iter()
        .filter(|e| e.kind == Kind::Touch)
        .map(|e| Path::new(&e.target))
        .filter(|file| file.is_absolute())
        .filter_map(Path::parent)
        .map(|dir| project::key_for(dir).project(machine))
        .filter(|project| !project.is_empty())
        .peekable();
    read.peek()?;
    read.all(|project| project == here).then_some(here)
}

pub(super) fn prune_archive(space_dir: &Path, now: u64) {
    let cutoff = time::iso_utc(now.saturating_sub(EVENT_RETENTION_DAYS * 86_400))[..10].to_string();
    let Ok(entries) = fs::read_dir(space_dir.join(EVENTS_DIR)) else {
        return;
    };
    for entry in entries.filter_map(Result::ok) {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.len() == 10 && name < cutoff {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drain::BAD_DIR;
    use crate::drain::Options;
    use crate::drain::calls::CALLS_FILE;
    use crate::drain::drain;
    use crate::drain::tests::*;
    use crate::space;

    #[test]
    fn a_shell_change_in_another_repository_goes_to_that_one() {
        let base = temp_space();
        for (name, url) in [
            ("here", "github.com/acme/here"),
            ("there", "github.com/acme/there"),
        ] {
            fs::create_dir_all(base.join(name).join(".git")).unwrap();
            fs::write(
                base.join(name).join(".git/config"),
                format!("[remote \"origin\"]\n\turl = https://{url}.git\n"),
            )
            .unwrap();
        }
        fs::create_dir_all(base.join("there/src")).unwrap();
        let here = base.join("here");
        let event = |kind: Kind, input: &str| Event {
            path: PathBuf::new(),
            event: capture::Event {
                kind,
                tool: if input.contains("-Location") {
                    "PowerShell"
                } else {
                    "Bash"
                }
                .into(),
                cwd: here.to_string_lossy().into_owned(),
                input: input.into(),
                target: if kind == Kind::Touch {
                    input.into()
                } else {
                    String::new()
                },
                ..capture::Event::default()
            },
        };
        let there = base.join("there");
        for command in [
            format!("cd {}; git commit -m x", there.display()),
            format!("Set-Location -Path \"{}\" && cargo build", there.display()),
            "cd ../there/src && make".to_string(),
            format!("git -C {} push", there.display()),
            // cmd's form; a slash so that the case holds on every OS.
            "cd /d ../there & git add .".to_string(),
            "sh -c 'set -e; cd ../there; make'".to_string(),
            "bash -s <<'EOF'\nset -e\ncd ../there\nmake\nEOF".to_string(),
            "cd ../there\\ && make".to_string(),
            // An apostrophe, or a lone quote, hides no move after it.
            "cat > n.md <<'EOF'\nit's done\nEOF\ncd ../there && git commit -m 'x'".to_string(),
            "git commit -m 'Don'\\''t flush' && cd ../there && git commit -m 'x'".to_string(),
            "sed 's/\\\"//g' b; echo don\\'t; cd ../there && git commit -m \"x\"".to_string(),
            "# don't stop\nsed -i \"s/\\\"//g\" b; cd ../there && git commit -m \"x\"".to_string(),
            // Nothing is escaped between single quotes, nor by a backslash
            // that is escaped itself.
            "tr -d '\\\"' < a > b && cd ../there && git commit -m 'x'".to_string(),
            "tr '\\\\' '/' < a > b && cd ../there && git commit -m 'x'".to_string(),
            "printf \"a\\\\\" > b; cd ../there && git commit -m \"x\"".to_string(),
            "git commit -m $'Don\\'t flush' && cd ../there && git commit -m 'x'".to_string(),
            "git commit -m @'\nit's done\n'@; Push-Location '../there'; make".to_string(),
            // The shell stands behind other words.
            "CI=1 timeout 60 bash -euxc 'date; cd ../there; make'".to_string(),
            "X=\"a b\" bash -c 'cd ../there; make'".to_string(),
            "cat <<'EOF' | sudo bash\ncd ../there\nmake\nEOF".to_string(),
            "sudo -u deploy bash -c 'set -e; cd ../there; make'".to_string(),
            "arch -x86_64 zsh -c 'set -e; cd ../there; make'".to_string(),
            "PowerShell.exe -NoProfile -Command \"$x = 1; cd ../there; make\"".to_string(),
            "cat > run.sh <<'EOF'\ncd ../there\nmake\nEOF\nbash run.sh".to_string(),
            "git commit -m \"$(cat <<'EOF'\nuse \"x\", a 5\" disk\nEOF\n)\" && cd ../there && git commit -m \"y\"".to_string(),
        ] {
            assert_eq!(
                project_of(&event(Kind::Change, &command), 7),
                "github.com/acme/there",
                "{command}"
            );
        }
        // Git Bash writes `C:\there` as `/c/there`.
        if cfg!(windows) {
            let path = there.to_string_lossy();
            let path = path.replacen(':', "", 1).replace('\\', "/");
            for command in [
                format!("cd /{path} && git commit -m x"),
                format!(
                    "Set-Location \"{}\\\"; git commit -m \"x\"",
                    there.display()
                ),
            ] {
                assert_eq!(
                    project_of(&event(Kind::Change, &command), 7),
                    "github.com/acme/there",
                    "{command}"
                );
            }
        }
        for command in [
            // Reading another repository stays with the session's project.
            format!("cd {}; git log", there.display()),
            "cargo test".to_string(),
            "cd $root; make".to_string(),
            "cd ../nowhere; make".to_string(),
            // Not for a shell of this machine, or no script at all.
            "docker exec web sh -c 'cd ../there && npm ci'".to_string(),
            "git commit -m \"docs: \\\"make; cd ../there\\\" is gone\"".to_string(),
            "ssh web1 bash <<'EOF'\ncd ../there\ngit pull\nEOF".to_string(),
            "grep -c 'cd ../there' a.txt > n.txt".to_string(),
        ] {
            let kind = if command.contains("git log") {
                Kind::Touch
            } else {
                Kind::Change
            };
            assert_eq!(
                project_of(&event(kind, &command), 7),
                "github.com/acme/here",
                "{command}"
            );
        }
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn unreadable_spool_files_are_set_aside_and_stale_claims_come_back() {
        let space = temp_space();
        let spool_dir = space.join(space::SPOOL_DIR);
        fs::write(
            spool_dir.join("00000000000000000001-1-bad.json"),
            "{not json",
        )
        .unwrap();
        let claim = spool_dir.join(format!("{CLAIM_PREFIX}999-dead-0"));
        fs::create_dir_all(&claim).unwrap();
        turn(&space, "s1", 2);
        for file in spool::list(&spool_dir)
            .unwrap()
            .into_iter()
            .filter(|f| !f.ends_with("00000000000000000001-1-bad.json"))
        {
            move_into(&file, &claim).unwrap();
        }
        // The claim is fresh: its events are someone else's for now. Claim
        // age is read from the file system, so this test uses the real clock.
        let real_now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let report = drain(
            &Options {
                now: real_now,
                ..opts(&space, false)
            },
            &chain(&space, vec![Ok(REPLY)]),
        )
        .unwrap();
        assert_eq!(report.sessions, 0);
        assert_eq!(files(&spool_dir.join(BAD_DIR)), 1);

        // Half an hour later the owner is presumed dead.
        let later = Options {
            now: real_now + STALE_CLAIM_SECS + 10,
            ..opts(&space, false)
        };
        let report = drain(&later, &chain(&space, vec![Ok(REPLY)])).unwrap();
        assert_eq!((report.sessions, report.records), (1, 3));
        assert!(!claim.exists());
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn old_archived_events_are_pruned() {
        let space = temp_space();
        let old = space.join(EVENTS_DIR).join("2020-01-01");
        let recent = space
            .join(EVENTS_DIR)
            .join(&time::iso_utc(NOW - 86_400)[..10]);
        fs::create_dir_all(&old).unwrap();
        fs::create_dir_all(&recent).unwrap();
        drain(&opts(&space, false), &chain(&space, vec![])).unwrap();
        assert!(!old.exists() && recent.exists());
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn a_command_that_moves_below_the_home_folder_is_followed_there() {
        let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"));
        let home = PathBuf::from(home.unwrap());
        let cwd = Path::new("/Users/me/common");
        for command in [
            "cd ~/no-such/app && git commit -m x",
            "cd \"$HOME/no-such/app\" && git commit -m x",
            "cd $HOME/no-such/app; git commit -m x",
            "pushd ${HOME}/no-such/app; git commit -m x",
            "git -C ~/no-such/app commit -m x",
            "cd \"$HOME\"/no-such/'app' && git commit -m x",
            "# it's over there\ncd ~/no-such/app && git commit -m x",
            "cat > run.sh <<'EOF'\ncd ~/other\nEOF\ncd ~/no-such/app && git add run.sh",
        ] {
            let dir = command_dir(command, cwd, true);
            assert_eq!(dir, Some(home.join("no-such/app")), "{command}");
        }
        assert_eq!(command_dir("cd ~; make", cwd, true), Some(home.clone()));
        // Someone else's home and another variable are not this folder.
        let other = command_dir("cd ~acme/no-such/app; make", cwd, true).unwrap();
        assert!(!other.starts_with(&home), "{other:?}");
        assert_eq!(command_dir("cd $HOMEWORK/app; make", cwd, true), None);
        // Written down or sent elsewhere: this shell stays where it is.
        for command in [
            "cat > run.sh <<'EOF'\nset -e\ncd ~/no-such/app\ngit -C ~/no-such/app pull\nEOF",
            "ssh web1 'set -e; cd ~/no-such/app; git pull'",
            "git commit -am 'Docs: how it is built\n\ncd ~/no-such/app first'",
            "echo cd ~/no-such/app",
        ] {
            assert_eq!(command_dir(command, cwd, true), None, "{command}");
        }
    }

    #[test]
    fn a_repository_without_a_remote_is_a_project_of_this_machine_only() {
        let base = crate::newfile::scratch("no-remote");
        for (name, config) in [
            ("sketch", "[core]\n"),
            (
                "app",
                "[remote \"origin\"]\n\turl = https://github.com/acme/app.git\n",
            ),
        ] {
            fs::create_dir_all(base.join(name).join(".git")).unwrap();
            fs::write(base.join(name).join(".git/config"), config).unwrap();
        }
        let project = |cwd: &str, target: PathBuf| {
            let event = capture::Event {
                kind: Kind::Change,
                tool: "Edit".into(),
                cwd: base.join(cwd).to_string_lossy().into_owned(),
                target: target.to_string_lossy().into_owned(),
                ..capture::Event::default()
            };
            let path = PathBuf::new();
            project_of(&Event { path, event }, 7)
        };
        let sketch = project("sketch", PathBuf::new());
        assert!(sketch.starts_with("local/0000000000000007/") && sketch.ends_with("/sketch"));
        assert!(!sketch.contains('\\') && sketch == sketch.to_lowercase());
        // Its file is its own even when the session is in another repository.
        assert_eq!(project("app", base.join("sketch/a.rs")), sketch);
        assert_eq!(
            project("sketch", base.join("app/a.rs")),
            "github.com/acme/app"
        );
    }

    #[test]
    fn two_commands_of_one_folder_go_to_the_repositories_they_moved_into() {
        let base = crate::newfile::scratch("two-repos");
        for name in ["one", "two"] {
            fs::create_dir_all(base.join(name).join(".git")).unwrap();
            fs::write(
                base.join(name).join(".git/config"),
                format!("[remote \"origin\"]\n\turl = https://github.com/acme/{name}.git\n"),
            )
            .unwrap();
        }
        let space = temp_space();
        for (n, name) in ["one", "two"].into_iter().enumerate() {
            let command = format!("cd {}; git commit -m x", base.join(name).display());
            spool(&space, n + 1, "s1", "event", "Bash", "", &command, "");
        }
        spool(&space, 3, "s1", "turn_end", "", "", "", "Done.");
        drain(
            &opts(&space, false),
            &chain(&space, vec![Ok(REPLY), Ok(REPLY)]),
        )
        .unwrap();
        let calls = fs::read_to_string(space.join(CALLS_FILE)).unwrap();
        assert!(calls.contains("github.com/acme/one") && calls.contains("github.com/acme/two"));
        fs::remove_dir_all(&space).unwrap();
    }
}
