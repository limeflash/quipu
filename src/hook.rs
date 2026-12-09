//! The capture hook: `quipu hook <agent> --space <name>`
//! (docs/DESIGN.md §2.2).
//!
//! It reads one hook payload from stdin, writes one redacted event file into
//! the space's spool and exits. No store, no index, no network, no stdout, no
//! child process. It never blocks the agent: every failure is silent and the
//! exit code is always 0.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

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
    let event = capture::from_payload(agent, &payload, &private_roots(), now)?;
    // No readable config, no capture: the deny list is in it.
    let config = space::read_config(&dir).ok()?;
    if is_denied(&event, &config.deny_remotes, &config.deny_paths, &dir) {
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
/// Paths looked at in one event's command or arguments.
const MAX_PATHS: usize = 48;

/// True when the event must not be recorded in this space because of a
/// repository it refuses (DESIGN.md §1.1). Costs nothing when the space has
/// no `deny_remotes`.
///
/// A session is refused as a whole from the first event that touches such a
/// repository: its later prompts and answers are about that work even when
/// they name no path. And touching is judged by every place the event names,
/// not only by where the session was started — a session opened in a parent
/// folder that runs `cd work-repo && …` is working in the work repository.
fn is_denied(event: &capture::Event, deny: &[String], paths: &[String], space_dir: &Path) -> bool {
    if deny.is_empty() && paths.is_empty() {
        return false;
    }
    // An id with no usable character still gets a file of its own, never
    // the folder itself (which would refuse every session after it).
    let name = match space::safe_name(&event.session) {
        n if n.is_empty() => "unnamed".to_string(),
        n => n,
    };
    let marker = space_dir.join(DENIED_DIR).join(name);
    if marker.exists() {
        return true;
    }
    // Where the session is cannot be told: refuse rather than guess.
    let denied = event.cwd.trim().is_empty()
        || places(event)
            .iter()
            .any(|dir| project::fenced(dir, deny, paths));
    if denied && let Some(dir) = marker.parent() {
        let _ = std::fs::create_dir_all(dir);
        let _ = std::fs::write(&marker, "");
    }
    denied
}

/// Every directory an event names: where the session is, the file it
/// touched, and each path in its command or arguments. Symlinks are
/// resolved, so a link into a repository is that repository.
fn places(event: &capture::Event) -> Vec<PathBuf> {
    let cwd = Path::new(&event.cwd);
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from);
    let mut out = vec![cwd.to_path_buf()];
    let mut add = |text: &str| {
        let path = match (text.strip_prefix("~/"), &home) {
            (Some(rest), Some(home)) => home.join(rest),
            _ => cwd.join(text),
        };
        out.push(path.clone());
        // The path itself may be a directory, or a file in one.
        if let Some(parent) = path.parent() {
            out.push(parent.to_path_buf());
        }
    };
    add(&event.target);
    // Read-only Bash, Grep and Glob keep their command in `target`, so its
    // words are looked at as well as the input's.
    let text = format!("{} {}", event.input, event.target);
    let words: Vec<&str> = text
        .split(|c: char| c.is_whitespace() || "\"'`=;&|()<>,".contains(c))
        .filter(|w| !w.is_empty() && w.len() < 1024)
        .collect();
    let mut after_cd = false;
    let mut taken = 0;
    for word in words {
        // A path by its looks, or the bare name a shell is told to enter.
        let is_path = word.contains(['/', '\\']) || word.starts_with('~') || word == "..";
        if (is_path || after_cd) && taken < MAX_PATHS {
            add(word);
            taken += 1;
        }
        after_cd = matches!(word, "cd" | "pushd" | "-C" | "--cwd" | "--directory");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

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
            let denied = |e: &capture::Event| is_denied(e, &[], &paths, &space);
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
            &[],
            &exact,
            &space
        ));
        // A relative pattern means nothing and refuses nothing.
        assert!(!is_denied(
            &event("h", &work, "", ""),
            &[],
            &["acme-tests".into()],
            &space
        ));
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&work, base.join("link")).unwrap();
            assert!(is_denied(
                &event("i", &base.join("link"), "", ""),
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
        let denied = |e: &capture::Event| is_denied(e, &deny, &[], &space);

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
        assert!(!is_denied(&event("h", &repo, "", ""), &[], &[], &space));
        assert!(!is_denied(&event("h", &repo, "", ""), &other, &[], &space));
        std::fs::remove_dir_all(&base).unwrap();
    }
}
