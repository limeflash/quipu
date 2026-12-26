//! Taking another memory in: `quipu import <from> …`. Each source has its own
//! reader; what they read goes through one door ([`intake`]). This file holds
//! the first of them, `quipu import engram <export.json>`.
//!
//! The file is what the old tool's own `export` writes; this program never
//! opens the old tool's database. Every observation becomes one record
//! (origin `imported`, its old id kept in `sources`), its text passed
//! through the redactor like every other door into the log. The same export
//! imported twice is refused, and an id is made from the observation's own
//! sync id, so nothing is doubled by a second try with `--force`.
//!
//! Projects: the old tool named them by a short word; here a project is a
//! repository's normalized remote. A project is tied to its repository by
//! the folders its sessions ran in (when they still exist), then by a map
//! file (`old-name = host/owner/repo`), and otherwise it is kept under
//! `local/<old-name>`: searchable from everywhere, never synced.
//!
//! The space's `deny_remotes` and `deny_paths` hold here too: what they
//! refuse is left out, not filed elsewhere.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::cli::{Args, fail, open_space, parse};
use crate::json::{self, Value};
use crate::project::{self, Key};
use crate::record::{self, SUMMARY, Version, fnv64};
use crate::{log, space, time};
use intake::{IMPORTED, Intake};

pub mod backup;
pub(crate) mod intake;
mod recallium;
pub mod translate;

const MARKER: &str = "state/imported-engram";
const SEGMENT_VERSIONS: usize = 1000;
const MAX_TEXT: usize = 12_000;

/// The id a record made from this observation has: the same every time.
fn id_of(o: &Value) -> u128 {
    let sync_id = o.str_at("sync_id").unwrap_or("");
    let identity = if sync_id.is_empty() {
        format!("engram-obs:{}", o.num_at("id").unwrap_or(0))
    } else {
        format!("engram-obs:{sync_id}")
    };
    (u128::from(fnv64(0, identity.as_bytes())) << 64) | u128::from(fnv64(1, identity.as_bytes()))
}

fn kind_of(old: &str) -> &'static str {
    match old {
        "session_summary" => SUMMARY,
        "decision" => "decision",
        "architecture" | "project_profile" => "architecture",
        "bugfix" => "bugfix",
        "feature" | "change" => "feature",
        "refactor" => "refactor",
        "config" => "config",
        "pattern" => "pattern",
        "security_note" => "learning",
        _ => "discovery",
    }
}

/// `old-name = host/owner/repo` lines; `#` starts a comment.
fn read_map(path: &Path) -> Result<HashMap<String, String>, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("the map cannot be read: {e}"))?;
    let mut map = HashMap::new();
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let (name, key) = line
            .split_once('=')
            .ok_or_else(|| format!("a map line is `old-name = host/owner/repo`: {line:?}"))?;
        map.insert(name.trim().to_string(), key.trim().to_lowercase());
    }
    Ok(map)
}

/// The project key for each old project name, and where it came from.
fn projects(
    sessions: &[Value],
    names: &[String],
    map: &HashMap<String, String>,
) -> BTreeMap<String, (String, &'static str)> {
    // Only a folder named as the project is taken for its repository: the
    // old tool also named projects after a session's working folder in a
    // scratch space or a parent, and those must not land in a real repository.
    let mut seen: HashMap<String, HashMap<String, usize>> = HashMap::new();
    for session in sessions {
        let (Some(name), Some(dir)) = (session.str_at("project"), session.str_at("directory"))
        else {
            continue;
        };
        let dir = PathBuf::from(dir);
        let named = dir
            .file_name()
            .is_some_and(|f| f.to_string_lossy().to_lowercase() == name.to_lowercase());
        if !named {
            continue;
        }
        if let Key::Remote(key) = project::key_for(&dir) {
            *seen
                .entry(name.to_string())
                .or_default()
                .entry(key)
                .or_default() += 1;
        }
    }
    names
        .iter()
        .map(|name| {
            let resolved = if let Some(key) = map.get(name) {
                (key.clone(), "map file")
            } else if let Some(keys) = seen.get(name) {
                let best = keys
                    .iter()
                    .max_by_key(|(key, n)| (**n, std::cmp::Reverse((*key).clone())));
                (
                    best.map(|(k, _)| k.clone()).unwrap_or_default(),
                    "its folders",
                )
            } else {
                (
                    format!("local/{}", name.to_lowercase()),
                    "no repository found",
                )
            };
            (name.clone(), resolved)
        })
        .collect()
}

/// What the space refuses in an export: whole old projects, when one of their
/// own folders or their repository is refused, and single sessions that ran in
/// a refused folder.
fn refusals<'a>(
    sessions: &'a [Value],
    keys: &BTreeMap<String, (String, &'static str)>,
    remotes: &[String],
    paths: &[String],
) -> (HashSet<String>, HashSet<&'a str>) {
    let mut names: HashSet<String> = keys
        .iter()
        .filter(|(_, (key, _))| remotes.iter().any(|p| project::matches(p, key)))
        .map(|(name, _)| name.clone())
        .collect();
    let mut ids = HashSet::new();
    for session in sessions {
        let Some(dir) = session.str_at("directory").map(Path::new) else {
            continue;
        };
        // A relative folder would be read from wherever this runs.
        if !dir.is_absolute() || !project::fenced(dir, remotes, paths) {
            continue;
        }
        if let Some(id) = session.str_at("id") {
            ids.insert(id);
        }
        if let (Some(name), Some(folder)) = (session.str_at("project"), dir.file_name())
            && folder.to_string_lossy().to_lowercase() == name.to_lowercase()
        {
            names.insert(name.to_string());
        }
    }
    (names, ids)
}

const USAGE: &str =
    "usage: quipu import engram <export.json> --space <name> [--map <file>] [--dry-run] [--force]
       quipu import quipu <file> --space <name> [--own] [--dry-run]
       quipu import recallium --space <name> [--map <file>] [--port <n>] [--dry-run]
       quipu import sessions claude --space <name> [--since <date>] [--project <key>] [--dry-run | --cancel]
       quipu import translate --space <name> --next <n> | --apply <file> | --keep <id>…";

pub fn run(args: &[String]) -> i32 {
    let Some(args) = parse(args) else {
        return fail("a flag is missing its value");
    };
    let source = args.rest.first().map(String::as_str);
    if source == Some("sessions") {
        return crate::old_sessions::run(&args);
    }
    // `translate --keep` takes several ids, the words after the first.
    let file = args
        .rest
        .get(1)
        .map(Path::new)
        .filter(|_| !args.has("keep"));
    if !matches!(
        (source, file),
        (Some("engram" | "quipu"), Some(_)) | (Some("recallium" | "translate"), None)
    ) {
        return fail(USAGE);
    }
    let dir = match open_space(&args) {
        Ok(dir) => dir,
        Err(code) => return code,
    };
    let done = match (source, file) {
        (Some("quipu"), Some(file)) => backup::import(&dir, file, &args),
        (_, Some(file)) => import(&dir, file, &args),
        (Some("translate"), None) => translate::run(&dir, &args),
        (_, None) => recallium::import(&dir, &args),
    };
    match done {
        Ok(()) => 0,
        Err(why) => fail(&why),
    }
}

fn import(dir: &Path, file: &Path, args: &Args) -> Result<(), String> {
    let config =
        space::read_config(dir).map_err(|e| format!("the space's config cannot be read: {e}"))?;
    let machine = config.machine_id;
    if machine == 0 {
        return Err("the space's config has no machine_id".into());
    }
    let text = fs::read_to_string(file).map_err(|e| format!("the export cannot be read: {e}"))?;
    let export = json::parse(&text).map_err(|_| "the export is not JSON".to_string())?;
    let observations = export
        .get("observations")
        .and_then(Value::as_array)
        .ok_or("the export has no observations (is it the old tool's `export --all`?)")?;
    let sessions = export
        .get("sessions")
        .and_then(Value::as_array)
        .unwrap_or(&[]);
    let map = match args.get("map") {
        Some(path) => read_map(Path::new(path))?,
        None => HashMap::new(),
    };
    let mut names: Vec<String> = observations
        .iter()
        .filter_map(|o| o.str_at("project").map(str::to_string))
        .collect();
    names.sort();
    names.dedup();
    let mut keys = projects(sessions, &names, &map);

    let (denied_names, denied_sessions) =
        refusals(sessions, &keys, &config.deny_remotes, &config.deny_paths);
    let total = observations.len();
    let observations: Vec<&Value> = observations
        .iter()
        .filter(|o| {
            !o.str_at("project")
                .is_some_and(|name| denied_names.contains(name))
                && !o
                    .str_at("session_id")
                    .is_some_and(|id| denied_sessions.contains(id))
        })
        .collect();
    names.retain(|name| {
        observations
            .iter()
            .any(|o| o.str_at("project") == Some(name))
    });
    keys.retain(|name, _| names.contains(name));
    let left_out = total - observations.len();

    let mut counts: BTreeMap<&String, usize> = BTreeMap::new();
    for o in &observations {
        if let Some(name) = o.str_at("project") {
            *counts
                .entry(keys.get(name).map(|(k, _)| k).unwrap())
                .or_default() += 1;
        }
    }
    println!(
        "{} observations from {} old projects, into space {}:",
        observations.len(),
        names.len(),
        args.get("space").unwrap_or("?")
    );
    if left_out > 0 {
        println!(
            "{left_out} observation(s) are left out: the space refuses their repository or folder"
        );
    }
    let mut table: Vec<(&String, &(String, &str), usize)> = keys
        .iter()
        .map(|(name, resolved)| {
            let n = observations
                .iter()
                .filter(|o| o.str_at("project") == Some(name))
                .count();
            (name, resolved, n)
        })
        .collect();
    table.sort_by_key(|(_, _, n)| std::cmp::Reverse(*n));
    for (name, (key, how), n) in table {
        println!("  {n:>6}  {name:<40} -> {key}   ({how})");
    }
    if args.has("dry-run") {
        println!("\ndry run: nothing was written");
        return Ok(());
    }
    if args.has("reproject") {
        return reproject(dir, machine, &observations, &keys);
    }
    if dir.join(MARKER).exists() && !args.has("force") {
        return Err("an export was already imported into this space; --force imports it again (nothing is doubled: an observation keeps its id)".into());
    }

    // Oldest first; the clock of each is its own second, with a counter
    // below it so that no two versions share one.
    let mut ordered = observations;
    ordered.sort_by_key(|o| {
        (
            o.str_at("created_at").unwrap_or("").to_string(),
            o.num_at("id"),
        )
    });
    let mut versions: Vec<Version> = Vec::with_capacity(ordered.len());
    let mut last_secs = 0u64;
    let mut within = 0u64;
    let mut skipped = 0usize;
    for o in ordered {
        let created = o.str_at("created_at").unwrap_or("").replace(' ', "T") + "Z";
        let Some(secs) = time::parse_iso_utc(&created) else {
            skipped += 1;
            continue;
        };
        within = if secs == last_secs { within + 1 } else { 0 };
        last_secs = secs;
        let old_id = o.num_at("id").unwrap_or(0);
        let id = id_of(o);
        let name = o.str_at("project").unwrap_or("");
        versions.push(Version {
            id,
            hlc: secs * 1000 + within.min(999),
            machine,
            kind: kind_of(o.str_at("type").unwrap_or("")).to_string(),
            origin: IMPORTED.to_string(),
            project: keys.get(name).map(|(k, _)| k.clone()).unwrap_or_default(),
            session: o.str_at("session_id").unwrap_or("").to_string(),
            title: o.str_at("title").unwrap_or("").to_string(),
            what: o.str_at("content").unwrap_or("").to_string(),
            sources: vec![format!("engram:{old_id}")],
            seen: o.num_at("duplicate_count").unwrap_or(0) as u32,
            ..Version::default()
        });
    }
    let total = versions.len();
    let mut intake = Intake::open(dir, MAX_TEXT, false)?;
    intake.take(versions)?;
    fs::write(
        dir.join(MARKER),
        format!(
            "{} observations, export of {}\n",
            total,
            export.str_at("exported_at").unwrap_or("?")
        ),
    )
    .map_err(|e| e.to_string())?;
    let _ = record::SUMMARY;
    println!();
    for line in intake.report() {
        println!("{line}");
    }
    if skipped > 0 {
        println!("{skipped} left out for a date that cannot be read");
    }
    println!(
        "Next: quipu reindex --space {}",
        args.get("space").unwrap_or("<name>")
    );
    Ok(())
}

/// `--reproject`: a record that was imported under another project than the
/// map now names gets a new version in the right one (the old version stays
/// in its history). Nothing else about it changes.
fn reproject(
    dir: &Path,
    machine: u64,
    observations: &[&Value],
    keys: &BTreeMap<String, (String, &'static str)>,
) -> Result<(), String> {
    let mut index = crate::index::Index::open(dir).map_err(|e| e.to_string())?;
    let _ = index.maintain();
    let mut moved: Vec<Version> = Vec::new();
    let mut counter = 0u64;
    let base = index.next_hlc(time::now_ms(), None);
    for o in observations {
        let Some(name) = o.str_at("project") else {
            continue;
        };
        let wanted = &keys[name].0;
        let id = id_of(o);
        let Ok(Some(old)) = index.by_prefix(&record::id_hex(id)) else {
            continue;
        };
        if old.deleted || old.project == *wanted {
            continue;
        }
        moved.push(Version {
            hlc: base + counter,
            machine,
            project: wanted.clone(),
            based_on: Some(old.identity()),
            ..old
        });
        counter += 1;
    }
    for chunk in moved.chunks(SEGMENT_VERSIONS) {
        log::append(dir, machine, chunk).map_err(|e| format!("cannot write the records: {e}"))?;
    }
    println!(
        "\nmoved {} record(s) to the project the map names",
        moved.len()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn export(extra: &str) -> String {
        format!(
            r#"{{"version":"0.2.0","exported_at":"2026-12-02 12:13:35","sessions":[],"observations":[
{{"id":1,"sync_id":"obs-a","session_id":"s1","project":"alpha","type":"decision","title":"Use port 8443","content":"Staging listens on 8443.","created_at":"2026-08-15 00:32:43","duplicate_count":2}},
{{"id":2,"sync_id":"obs-b","session_id":"s1","project":"alpha","type":"change","title":"Key leaked","content":"token ghp_0123456789abcdefghijklmnopqrstuvwxyzAB in the log","created_at":"2026-08-15 00:32:43"}},
{{"id":3,"sync_id":"obs-c","session_id":"s1","project":"beta","type":"session_summary","title":"Session summary: x","content":"Goal: something","created_at":"2026-08-16 10:00:00"}}{extra}
]}}"#
        )
    }

    fn scratch_space(name: &str) -> PathBuf {
        space::init_in(&crate::newfile::scratch(name), "personal").unwrap()
    }

    fn run_import(dir: &Path, file: &Path, extra: &[&str]) -> Result<(), String> {
        let mut argv: Vec<String> = ["engram", &file.to_string_lossy(), "--space", "personal"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        argv.extend(extra.iter().map(|s| s.to_string()));
        let args = parse(&argv).unwrap();
        import(dir, Path::new(&args.rest[1]), &args)
    }

    #[test]
    fn an_export_becomes_records_with_kinds_projects_and_clean_text() {
        let dir = scratch_space("import-a");
        let file = crate::newfile::scratch("import-a-file").join("export.json");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, export("")).unwrap();
        let map = file.with_file_name("map.txt");
        fs::write(&map, "# a map\nalpha = github.com/me/alpha\n").unwrap();

        // A dry run writes nothing.
        run_import(&dir, &file, &["--dry-run"]).unwrap();
        assert!(!dir.join(MARKER).exists());
        run_import(&dir, &file, &["--map", &map.to_string_lossy()]).unwrap();
        let index = crate::index::Index::open(&dir).unwrap();
        let mut all: Vec<Version> = index
            .current()
            .unwrap()
            .iter()
            .map(|e| index.read(e).unwrap())
            .collect();
        all.sort_by_key(|v| v.hlc);
        assert_eq!(all.len(), 3);
        assert_eq!(
            all.iter().map(|v| v.kind.as_str()).collect::<Vec<_>>(),
            ["decision", "feature", SUMMARY]
        );
        assert_eq!(all[0].project, "github.com/me/alpha");
        assert_eq!(all[2].project, "local/beta");
        assert!(all.iter().all(|v| v.origin == "imported"));
        assert_eq!(all[0].sources, ["engram:1"]);
        assert_eq!(all[0].seen, 2);
        assert!(all[1].what.contains("[SECRET:") && !all[1].what.contains("ghp_0123"));
        assert!(
            all[0].hlc != all[1].hlc,
            "two in one second keep two clocks"
        );

        // Once is enough; --force adds nothing new (the ids are the same).
        assert!(run_import(&dir, &file, &[]).is_err());
        run_import(&dir, &file, &["--force", "--map", &map.to_string_lossy()]).unwrap();
        let again = crate::index::Index::open(&dir).unwrap();
        assert_eq!(again.current().unwrap().len(), 3);

        // A new map moves the records to another project, as new versions.
        fs::write(
            &map,
            "alpha = github.com/me/renamed\nbeta = github.com/me/beta\n",
        )
        .unwrap();
        run_import(
            &dir,
            &file,
            &["--reproject", "--map", &map.to_string_lossy()],
        )
        .unwrap();
        let moved = crate::index::Index::open(&dir).unwrap();
        let mut now: Vec<(String, String)> = moved
            .current()
            .unwrap()
            .iter()
            .map(|e| {
                let v = moved.read(e).unwrap();
                (v.title, v.project)
            })
            .collect();
        now.sort();
        assert_eq!(
            now.iter().map(|(_, p)| p.as_str()).collect::<Vec<_>>(),
            [
                "github.com/me/renamed",
                "github.com/me/beta",
                "github.com/me/renamed"
            ]
        );
        assert_eq!(moved.current().unwrap().len(), 3, "still three records");
        // Run again: nothing more to move.
        run_import(
            &dir,
            &file,
            &["--reproject", "--map", &map.to_string_lossy()],
        )
        .unwrap();
    }

    #[test]
    fn what_the_space_refuses_is_not_imported() {
        let base = crate::newfile::scratch("import-fence");
        let dir = space::init_in(&base.join("home"), "personal").unwrap();
        // A repository of a refused host, and a refused folder that is none.
        let repo = base.join("code").join("acme-api");
        fs::create_dir_all(repo.join(".git")).unwrap();
        fs::write(
            repo.join(".git/config"),
            "[remote \"origin\"]\n\turl = git@github.com:acme/api.git\n",
        )
        .unwrap();
        let folder = base.join("work");
        fs::create_dir_all(folder.join("notes")).unwrap();
        let config = dir.join("config");
        let mut text = fs::read_to_string(&config).unwrap();
        text.push_str(&format!(
            "deny_remotes = github.com/acme/*\ndeny_paths = {}\n",
            folder.display()
        ));
        fs::write(&config, text).unwrap();

        let observation = |id: u32, session: &str, project: &str| {
            format!(
                r#"{{"id":{id},"sync_id":"f-{id}","session_id":"{session}","project":"{project}","type":"decision","title":"t{id}","content":"c{id}","created_at":"2026-08-15 00:00:0{id}"}}"#
            )
        };
        let session = |id: &str, project: &str, at: &Path| {
            let at = json::to_string(&Value::Str(at.to_string_lossy().into_owned()));
            format!(r#"{{"id":"{id}","project":"{project}","directory":{at}}}"#)
        };
        let export = format!(
            r#"{{"sessions":[{},{},{},{}],"observations":[{},{},{},{},{},{}]}}"#,
            session("by-remote", "acme-api", &repo),
            session("by-folder", "notes", &folder.join("notes")),
            session("in-folder", "mine", &folder.join("notes")),
            session("fine", "mine", &base.join("code").join("mine")),
            observation(1, "by-remote", "acme-api"),
            observation(2, "gone", "acme-api"),
            observation(3, "by-folder", "notes"),
            observation(4, "in-folder", "mine"),
            observation(5, "fine", "mine"),
            observation(6, "gone", "mapped"),
        );
        let file = base.join("export.json");
        fs::write(&file, export).unwrap();
        let map = base.join("map.txt");
        fs::write(&map, "mapped = github.com/Acme/tool\n").unwrap();
        run_import(&dir, &file, &["--map", &map.to_string_lossy()]).unwrap();
        let index = crate::index::Index::open(&dir).unwrap();
        let titles: Vec<String> = index
            .current()
            .unwrap()
            .iter()
            .map(|e| index.read(e).unwrap().title)
            .collect();
        assert_eq!(titles, ["t5"]);
    }

    #[test]
    fn what_is_not_an_export_is_refused() {
        let dir = scratch_space("import-b");
        let file = crate::newfile::scratch("import-b-file").join("x.json");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, "{\"hello\": 1}").unwrap();
        assert!(run_import(&dir, &file, &[]).is_err());
        fs::write(&file, "not json").unwrap();
        assert!(run_import(&dir, &file, &[]).is_err());
    }
}
