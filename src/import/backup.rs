//! `quipu export` and `quipu import quipu`: a space's current records as a
//! file, one JSON record per line, and back.
//!
//! The file is plain text with verbatim conversations in it, so only its
//! owner can read it. It can also be edited, and can come from another space:
//! what is read from it is `imported` whatever it says of itself, and a
//! repository the space refuses, or cannot name, stays out. With `--own` the
//! person says that the file is their own export and unchanged: each record
//! keeps its origin and so its standing, in the language it is in. What it
//! wrote by hand that lets an agent act without asking stands only when the
//! person says so at a terminal. All the rest of the door holds as before.

use std::fs;
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::Path;

use super::intake::{IMPORTED, Intake};
use crate::cli::{Args, fail, open_space, parse};
use crate::index::Index;
use crate::record::Version;
use crate::{json, newfile, project, space, view};

/// Longer than any field Quipu writes itself: an exchange is the longest.
const MAX_TEXT: usize = 100_000;

pub fn export(args: &[String]) -> i32 {
    let Some(args) = parse(args) else {
        return fail("a flag is missing its value");
    };
    let Some(out) = args.get("out") else {
        return fail("usage: quipu export --space <name> --out <file>");
    };
    let dir = match open_space(&args) {
        Ok(dir) => dir,
        Err(code) => return code,
    };
    match write(&dir, Path::new(out)) {
        Ok(lines) => {
            for line in lines {
                println!("{line}");
            }
            0
        }
        Err(why) => fail(&why),
    }
}

fn write(dir: &Path, out: &Path) -> Result<Vec<String>, String> {
    let config =
        space::read_config(dir).map_err(|e| format!("the space's config cannot be read: {e}"))?;
    if out.exists() {
        return Err(format!("{} exists; name a new file", out.display()));
    }
    let mut index = Index::open(dir).map_err(|e| format!("cannot read the log: {e}"))?;
    let mut records: Vec<Version> = index
        .ask(|index| {
            index
                .current()?
                .iter()
                .filter(|entry| !entry.meta.deleted)
                .map(|entry| index.read(entry))
                .collect()
        })
        .map_err(|e| format!("cannot read the records: {e}"))?;
    let all = records.len();
    records.retain(|r| !project::key_refused(&r.project, &config.deny_remotes));
    records.sort_by_key(|r| (r.hlc, r.id));

    // Under another name until it is whole: half an export must not pass for one.
    let name = out.file_name().ok_or("--out names no file")?;
    let part = out.with_file_name(format!(".{}.part", name.to_string_lossy()));
    let fill = || {
        newfile::write_private(&part, "")?;
        let mut file = BufWriter::new(fs::OpenOptions::new().append(true).open(&part)?);
        for record in &records {
            writeln!(file, "{}", json::to_string(&record.to_json()))?;
        }
        file.into_inner().map_err(|e| e.into_error())?.sync_all()?;
        fs::rename(&part, out)
    };
    if let Err(e) = fill() {
        let _ = fs::remove_file(&part);
        return Err(format!("the export cannot be written: {e}"));
    }

    let mut said = vec![
        format!("exported {} record(s) to {}", records.len(), out.display()),
        "The file is plain text and holds conversations word for word. Forgotten records and \
         earlier versions are not in it; a copy of the space's folder has everything."
            .to_string(),
    ];
    if all > records.len() {
        said.push(format!(
            "{} record(s) left out: the space refuses their repository, or it has no remote to check",
            all - records.len()
        ));
    }
    if index.damaged > 0 {
        said.push(format!(
            "{} damaged log segment(s) could not be read; what they held is not in the file",
            index.damaged
        ));
    }
    said.push(
        "To take it back in as your own: quipu import quipu <file> --space <name> --own. Without \
         --own every record comes in as imported, and what you wrote by hand no longer counts as such."
            .to_string(),
    );
    Ok(said)
}

pub fn import(dir: &Path, file: &Path, args: &Args) -> Result<(), String> {
    for line in read(dir, file, args.has("own"), args.has("dry-run"), &confirm)? {
        println!("{line}");
    }
    Ok(())
}

/// Asks at a terminal whether the permissions in the person's own export
/// stand. Without one nobody is asked, and they wait like any other.
fn confirm(permissions: &[&Version]) -> bool {
    use std::io::{IsTerminal, stdin, stdout};
    if !(stdin().is_terminal() && stdout().is_terminal()) {
        return false;
    }
    println!("By this file you allow every agent, without asking:");
    for v in permissions {
        println!("- {}: {}", view::inert(&v.title), view::inert(&v.what));
    }
    println!(
        "Type `yes` if all of this is yours and still holds; else each waits for your answer:"
    );
    let mut answer = String::new();
    stdin().read_line(&mut answer).is_ok() && answer.trim() == "yes"
}

fn read(
    dir: &Path,
    file: &Path,
    own: bool,
    dry: bool,
    confirm: &dyn Fn(&[&Version]) -> bool,
) -> Result<Vec<String>, String> {
    let mut intake = Intake::open(dir, MAX_TEXT, dry)?;
    intake.own = own;
    intake.any_language = own;
    let source = fs::File::open(file).map_err(|e| format!("the export cannot be read: {e}"))?;
    let mut versions = Vec::new();
    let mut unnamed = 0;
    for (n, line) in BufReader::new(source).lines().enumerate() {
        let line = line.map_err(|e| format!("line {}: {e}", n + 1))?;
        if line.trim().is_empty() {
            continue;
        }
        // Whole or not at all: nothing is written before the last line is read.
        let mut version = json::parse(&line)
            .ok()
            .and_then(|value| Version::from_json(&value))
            .ok_or_else(|| format!("line {} is not a record of a quipu export", n + 1))?;
        if project::key_refused(&version.project, &intake.config.deny_remotes) {
            unnamed += 1;
            continue;
        }
        if !own && version.origin != IMPORTED {
            version.sources.push(format!("quipu:{}", version.origin));
        }
        // The version it replaced did not come along.
        version.based_on = None;
        versions.push(version);
    }
    let permissions = intake.to_confirm(&versions);
    intake.confirmed = !dry && !permissions.is_empty() && confirm(&permissions);
    intake.take(versions)?;
    let mut said = intake.report();
    if unnamed > 0 {
        said.push(format!(
            "{unnamed} left out: the space refuses their repository, or it has no remote to check"
        ));
    }
    Ok(said)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn records(dir: &Path) -> Vec<Version> {
        let index = Index::open(dir).unwrap();
        let mut all: Vec<Version> = index
            .current()
            .unwrap()
            .iter()
            .map(|e| index.read(e).unwrap())
            .collect();
        all.sort_by_key(|v| v.id);
        all
    }

    fn a_space(home: &Path) -> (PathBuf, u64) {
        let dir = space::init_in(home, "personal").unwrap();
        let machine = space::read_config(&dir).unwrap().machine_id;
        (dir, machine)
    }

    fn record(id: u128, machine: u64) -> Version {
        Version {
            id,
            hlc: 1_700_000_000_000 + id as u64,
            machine,
            kind: "decision".into(),
            origin: "captured".into(),
            project: "github.com/acme/api".into(),
            session: "s1".into(),
            title: "Staging listens on 8443".into(),
            what: "Line one.\nLine \"two\".".into(),
            why: "The proxy holds 443.".into(),
            place: "deploy/staging.toml".into(),
            keywords: vec!["port".into(), "порт".into()],
            sources: vec!["e1".into()],
            seen: 2,
            trust: "external".into(),
            ..Version::default()
        }
    }

    #[test]
    fn an_exported_memory_comes_back_with_its_fields() {
        let base = newfile::scratch("backup-round");
        let (from, machine) = a_space(&base.join("from"));
        let gone = Version {
            deleted: true,
            ..record(3, machine)
        };
        let old = [record(1, machine), record(2, machine), gone];
        crate::log::append(&from, machine, &old).unwrap();
        let file = base.join("memory.jsonl");
        write(&from, &file).unwrap();
        assert!(write(&from, &file).is_err(), "an old export stays");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&file).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }

        let (to, own) = a_space(&base.join("to"));
        read(&to, &file, false, true, &|_| false).unwrap();
        assert!(records(&to).is_empty(), "a dry run writes nothing");
        read(&to, &file, false, false, &|_| false).unwrap();
        let expected: Vec<Version> = old[..2]
            .iter()
            .map(|v| Version {
                machine: own,
                origin: IMPORTED.into(),
                sources: vec!["e1".into(), "quipu:captured".into()],
                ..v.clone()
            })
            .collect();
        assert_eq!(records(&to), expected);

        // Again: nothing is doubled, and what was forgotten stays forgotten.
        crate::heads::forget(&to, 1).unwrap();
        read(&to, &file, false, false, &|_| false).unwrap();
        let now = records(&to);
        assert_eq!(now.len(), 2);
        assert!(now[0].deleted && !now[1].deleted);
    }

    #[test]
    fn ones_own_export_comes_home_with_its_standing() {
        use crate::record::{BY_HAND, USER_SCOPE};
        const PROJECT: &str = "github.com/acme/api";
        let base = newfile::scratch("backup-own");
        let (from, machine) = a_space(&base.join("from"));
        let now = crate::time::now_secs();
        let mut old: Vec<Version> = (1..=12)
            .map(|n| Version {
                hlc: (now - 9000 + n as u64) * 1000,
                title: format!("Staging listens on {}", 8440 + n),
                trust: String::new(),
                ..record(n << 96, machine)
            })
            .collect();
        old[0].origin = BY_HAND.into();
        old[1].weak = true;
        old[2].trust = "external".into();
        old[3].supersedes = vec![old[4].id];
        for (n, rule) in [
            (5, "Отвечай по-русски и коротко, без повторов"),
            (6, "Ask first"),
        ] {
            old[n].kind = "preference".into();
            old[n].project = USER_SCOPE.into();
            old[n].origin = if n == 5 { BY_HAND } else { "captured" }.into();
            old[n].title = rule.into();
        }
        crate::log::append(&from, machine, &old).unwrap();
        let file = base.join("memory.jsonl");
        write(&from, &file).unwrap();

        // The start block, and what a search finds in which order.
        let seen = |dir: &Path| {
            let index = Index::open(dir).unwrap();
            let config = space::read_config(dir).unwrap();
            let found = crate::context::gather(&index, PROJECT, &config).unwrap();
            let gone = |id| found.superseded.contains_key(&id);
            let block = crate::context::render(
                PROJECT,
                "s2",
                "startup",
                &found.records,
                &found.about_user,
                &gone,
                None,
                &found.lately,
                now,
            );
            let hits: Vec<Vec<u128>> = ["staging port", "8441", "proxy holds 443", "отвечай"]
                .iter()
                .map(|text| {
                    let query = crate::search::Query {
                        without: None,
                        text,
                        project: None,
                        kind: None,
                        strict: false,
                        limit: 20,
                        now_ms: now * 1000,
                    };
                    let hits = index.search(&query).unwrap();
                    hits.iter().map(|h| h.record.id).collect()
                })
                .collect();
            (block.unwrap(), hits)
        };
        let (home, own) = a_space(&base.join("home"));
        read(&home, &file, true, false, &|_| false).unwrap();
        for v in &mut old {
            v.machine = own;
        }
        assert_eq!(records(&home), old);
        assert_eq!(seen(&home), seen(&from));

        // Without the word of the person the same file has no standing.
        let (other, _) = a_space(&base.join("other"));
        read(&other, &file, false, false, &|_| false).unwrap();
        assert!(records(&other).iter().all(|v| v.origin == IMPORTED));
        assert_ne!(seen(&other).0, seen(&from).0);
    }

    #[test]
    fn an_imported_permission_waits_for_a_yes_and_comes_in_once() {
        use crate::permission::{self, State};
        use crate::record::{BY_HAND, USER_SCOPE};
        let base = newfile::scratch("backup-permission");
        let (dir, _) = a_space(&base);
        let of = |id, origin: &str, title: &str| Version {
            kind: "preference".into(),
            project: USER_SCOPE.into(),
            origin: origin.into(),
            title: title.into(),
            what: format!("{title}."),
            ..record(id, 7)
        };
        let agreed = Version {
            agreed: true,
            ..of(3, "captured", "Green builds go live at once")
        };
        let decision = Version {
            title: "The agent may publish the docs".into(),
            ..record(4, 7)
        };
        let found = |id, title: &str| Version {
            kind: "discovery".into(),
            title: title.into(),
            ..record(id, 7)
        };
        let lines: Vec<String> = [
            of(1, "captured", "The agent may push to main"),
            of(2, BY_HAND, "The agent may delete merged branches"),
            agreed,
            decision,
            of(5, BY_HAND, "Never push to main"),
            found(6, "The agent may merge to main"),
            found(7, "A local change may be overwritten"),
        ]
        .iter()
        .map(|v| json::to_string(&v.to_json()))
        .collect();
        let file = base.join("x.jsonl");
        fs::write(&file, lines.join("\n")).unwrap();
        let ids = |dir: &Path| records(dir).iter().map(|v| v.id).collect::<Vec<_>>();
        let waiting = |dir: &Path| {
            let listed = permission::list(dir, &Index::open(dir).unwrap()).unwrap();
            assert_eq!(listed.count(State::InForce), 0);
            listed.permissions
        };

        let dry = read(&dir, &file, false, true, &|_| false).unwrap();
        assert!(
            dry.iter().any(|l| l.starts_with("5 not in force")),
            "{dry:?}"
        );
        assert!(waiting(&dir).is_empty());
        read(&dir, &file, false, false, &|_| true).unwrap();
        assert_eq!(ids(&dir), [5, 7]);
        assert_eq!(waiting(&dir).len(), 5);
        for p in waiting(&dir) {
            permission::answer(&dir, p.id, p.record.id != 2, 9).unwrap();
        }
        read(&dir, &file, false, false, &|_| false).unwrap();
        assert_eq!(ids(&dir), [1, 3, 4, 5, 6, 7]);
        assert_eq!(waiting(&dir).len(), 1, "the no is remembered");

        // One's own: what was given by hand stands on the word of the person.
        for (says, here, held) in [
            (true, vec![2, 3, 4, 5, 6, 7], 1),
            (false, vec![4, 5, 6, 7], 3),
        ] {
            let (home, _) = a_space(&base.join(format!("own-{says}")));
            let asked = std::cell::Cell::new(0);
            let confirm = |of: &[&Version]| {
                asked.set(of.len());
                says
            };
            read(&home, &file, true, false, &confirm).unwrap();
            assert_eq!((asked.get(), ids(&home)), (2, here));
            assert_eq!(waiting(&home).len(), held);
        }
    }

    #[test]
    fn a_file_brings_in_no_secret_no_refused_repository_and_no_future() {
        let base = newfile::scratch("backup-door");
        let (dir, _) = a_space(&base);
        let config = dir.join("config");
        let text = fs::read_to_string(&config).unwrap();
        fs::write(&config, text + "deny_remotes = github.com/acme/*\n").unwrap();
        let of = |id, project: &str| Version {
            project: project.into(),
            origin: "agent".into(),
            what: "token ghp_0123456789abcdefghijklmnopqrstuvwxyzAB".into(),
            ..record(id, 7)
        };
        let late = Version {
            hlc: crate::time::now_ms() + 3 * 86_400_000,
            ..of(4, "github.com/me/tool")
        };
        let lines: Vec<String> = [
            of(1, "github.com/acme/api"),
            of(2, "local/unknown"),
            of(3, "github.com/me/tool"),
            late,
        ]
        .iter()
        .map(|v| json::to_string(&v.to_json()))
        .collect();
        let file = base.join("x.jsonl");
        fs::write(&file, lines.join("\n")).unwrap();
        read(&dir, &file, false, false, &|_| false).unwrap();
        let all = records(&dir);
        assert_eq!(all.iter().map(|v| v.id).collect::<Vec<_>>(), [3]);
        assert_eq!(all[0].origin, IMPORTED, "a file cannot claim a hand");
        assert!(all[0].what.contains("[SECRET:"));

        fs::write(&file, format!("{}\nnot a record\n", lines[2])).unwrap();
        assert!(read(&dir, &file, false, false, &|_| false).is_err());
    }
}
