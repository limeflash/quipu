//! Erasing: the text of a record leaves this machine and the shared store
//! for good (docs/DESIGN.md §4.1, "Erasing"; §6.6, "Erased records").
//!
//! [`plan`] says everything that would go. [`run`] makes the same plan again
//! under the locks and, if it is still what the person was shown, writes it
//! down as a job. From then on the erasure is decided: whatever ends the
//! process, the next drain or sync cycle finishes the job ([`caught_up`])
//! before it does anything else. Every step may be repeated.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::drain::{self, Lock};
use crate::index::{self, Index};
use crate::json::{self, Value};
use crate::old_sessions;
use crate::record::{EXCHANGE, SUMMARY, Version, fnv64, id_hex, parse_id};
use crate::{log, newfile, permission, space, sync, time};

/// The command at a terminal.
mod ask;
pub use ask::command;

const JOBS_DIR: &str = "state/erase";
const JOB_EXT: &str = "job";
const JOB_MAGIC: &str = "quipu-erase 1";
/// There while own packs in the store may hold what was erased: the numbers
/// of those already looked at.
pub const STORE_FILE: &str = "state/erase/store";
/// What had been taken from the other machines when the log was last looked
/// through for marks that nobody acted on.
const LOOKED_FILE: &str = "state/erase/looked";
/// Suggested permissions, one file for each.
const PERMISSIONS_DIR: &str = "state/permissions";
/// Where Quipu keeps or leaves other files, each of which may repeat a
/// session's or a person's text and can go whole.
const OTHER_DIRS: [&str; 8] = [
    crate::kept_answer::DIR,
    PERMISSIONS_DIR,
    "state/antigravity",
    "arrival",
    "state/scratch",
    "state/claude-work",
    "state/codex-work",
    "state/agent-backups",
];
/// Records of an import that wait for a translation, one per line, and the
/// lock of whoever rewrites that file.
const WAITING_FILE: &str = "state/import-waiting.jsonl";
const IMPORT_LOCK: &str = "state/import.lock";
/// Two texts share a passage when this many letters in a row are the same.
/// A character of a script without spaces counts for three.
const PASSAGE: usize = 40;
/// A whole field shorter than that counts as a passage from this length on.
const SHORT_FIELD: usize = 16;
/// The shortest word a person can name to be erased wherever it is.
const MIN_PHRASE: usize = 4;

/// What no erasing reaches, for whoever asks the person to confirm.
pub const OUT_OF_REACH: &str = "Out of reach: Time Machine and other backups, old versions a disk or a store's provider keeps, the agents' own transcripts, what was already sent to a model, files you made yourself, and a machine that does not sync again. A password that was in it has to be changed all the same.";

/// What to erase.
#[derive(Default, Clone)]
pub struct Request {
    pub id: u128,
    /// A word or phrase that goes wherever it is.
    pub phrase: String,
    /// Records left out although they hold the same text.
    pub keep: HashSet<u128>,
}

/// A record in a [`Plan`], as its current version has it.
#[derive(Clone, Debug)]
pub struct Found {
    pub record: Version,
    pub versions: usize,
}

/// What an erasure takes away.
#[derive(Default, Debug)]
pub struct Plan {
    /// These go; the one asked for is the first.
    pub records: Vec<Found>,
    /// These hold the same text and stay.
    pub beside: Vec<Found>,
    /// Other exchanges and summaries of the same session: they may tell the
    /// same in other words, and stay.
    pub session: Vec<Found>,
    /// Names of stored event files.
    pub events: BTreeSet<String>,
    /// Other files, relative to the space.
    pub files: BTreeSet<String>,
    /// Names this plan: another one means that something changed.
    pub seen: String,
}

fn invalid(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what)
}

/// Letters and digits in small letters, with one space for all else.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_alphanumeric() {
            out.extend(c.to_lowercase());
        } else if !out.is_empty() && !out.ends_with(' ') {
            out.push(' ');
        }
    }
    out.truncate(out.trim_end().len());
    out
}

fn wide(c: char) -> bool {
    c >= '\u{2e80}'
}

fn weight(c: char) -> usize {
    if wide(c) { 3 } else { 1 }
}

/// The hash of every passage of `plain`: one from the start of each word.
fn passages(plain: &str) -> impl Iterator<Item = u64> + '_ {
    let mut before = ' ';
    plain.char_indices().filter_map(move |(at, c)| {
        let starts = before == ' ' || wide(c);
        before = c;
        if !starts {
            return None;
        }
        let mut sum = 0;
        let end = plain[at..].char_indices().find_map(|(i, c)| {
            sum += weight(c);
            (sum >= PASSAGE).then_some(at + i + c.len_utf8())
        })?;
        Some(fnv64(0, &plain.as_bytes()[at..end]))
    })
}

/// The text that goes, and whether another text holds it.
#[derive(Default)]
struct Wanted {
    passages: HashSet<u64>,
    short: Vec<String>,
    phrase: String,
}

impl Wanted {
    fn of(versions: &[Version], phrase: &str) -> Wanted {
        let mut wanted = Wanted {
            phrase: phrase.trim().to_lowercase(),
            ..Wanted::default()
        };
        // Not `place`: many records name the same files.
        for v in versions {
            for field in [&v.title, &v.what, &v.why, &v.learned, &v.ends_when] {
                let text = plain(field);
                let size: usize = text.chars().map(weight).sum();
                if size >= PASSAGE {
                    wanted.passages.extend(passages(&text));
                } else if size >= SHORT_FIELD {
                    wanted.short.push(format!(" {text} "));
                }
            }
        }
        wanted.short.sort();
        wanted.short.dedup();
        wanted
    }

    fn named_in(&self, text: &str) -> bool {
        !self.phrase.is_empty() && text.to_lowercase().contains(&self.phrase)
    }

    fn shared_with(&self, text: &str) -> bool {
        let text = plain(text);
        let spaced = format!(" {text} ");
        self.short.iter().any(|s| spaced.contains(s))
            || passages(&text).any(|p| self.passages.contains(&p))
    }

    fn held_by(&self, text: &str) -> bool {
        self.named_in(text) || self.shared_with(text)
    }
}

/// Every text in a file: the strings of a JSON document, else what it says.
fn text_of(path: &Path) -> io::Result<String> {
    fn strings(value: &Value, out: &mut String) {
        match value {
            Value::Str(s) => {
                out.push_str(s);
                out.push('\n');
            }
            Value::Arr(items) => items.iter().for_each(|v| strings(v, out)),
            Value::Obj(members) => members.iter().for_each(|(_, v)| strings(v, out)),
            _ => {}
        }
    }
    let raw = fs::read(path)?;
    let raw = String::from_utf8_lossy(&raw).into_owned();
    let Ok(value) = json::parse(&raw) else {
        return Ok(raw);
    };
    let mut out = String::new();
    strings(&value, &mut out);
    Ok(out)
}

/// The files under `dir`, at most `depth` folders down. Links are not
/// followed.
fn files_under(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) -> io::Result<()> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    for entry in entries {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_file() {
            out.push(entry.path());
        } else if kind.is_dir() && depth > 0 {
            files_under(&entry.path(), depth - 1, out)?;
        }
    }
    Ok(())
}

/// Every file with captured events, also those a drain holds or set aside.
fn event_files(space_dir: &Path) -> io::Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    for dir in [space::SPOOL_DIR, drain::EVENTS_DIR, drain::PARKED_DIR] {
        files_under(&space_dir.join(dir), 1, &mut out)?;
    }
    // Old sessions that wait to be fed to the drain, or are being read.
    for dir in [old_sessions::QUEUE_DIR, old_sessions::TMP_DIR] {
        files_under(&space_dir.join(dir), 3, &mut out)?;
    }
    Ok(out)
}

fn name_of(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

/// The event files, and the other files, that hold the text or are among
/// the events `cited`.
fn files_with(
    space_dir: &Path,
    wanted: &Wanted,
    cited: &HashSet<&str>,
) -> io::Result<(BTreeSet<String>, BTreeSet<String>)> {
    let relative = |path: &Path| {
        let path = path.strip_prefix(space_dir).unwrap_or(path);
        path.to_string_lossy().into_owned()
    };
    // One that a drain, the hook or a sweep moved or removed meanwhile is
    // no failure.
    let held = |path: &Path| match text_of(path) {
        Ok(text) => Ok(wanted.held_by(&text)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    };
    let (mut events, mut files) = (BTreeSet::new(), BTreeSet::new());
    for path in event_files(space_dir)? {
        let is_event = path.extension().is_some_and(|e| e == "json");
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        if (is_event && cited.contains(&*stem)) || held(&path)? {
            // An event keeps its name wherever it is moved.
            if is_event {
                events.insert(name_of(&path));
            } else {
                files.insert(relative(&path));
            }
        }
    }
    let mut others = Vec::new();
    for dir in OTHER_DIRS {
        files_under(&space_dir.join(dir), 4, &mut others)?;
    }
    for path in others {
        if held(&path)? {
            files.insert(relative(&path));
        }
    }
    Ok((events, files))
}

/// The lines of the file of waiting records, each with its line end.
fn waiting_lines(space_dir: &Path) -> io::Result<Vec<String>> {
    match fs::read_to_string(space_dir.join(WAITING_FILE)) {
        Ok(text) => Ok(text.split_inclusive('\n').map(str::to_string).collect()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e),
    }
}

fn waiting_record(line: &str) -> Option<Version> {
    Version::from_json(&json::parse(line.trim_end()).ok()?)
}

/// Takes the records `ids` out of those that wait for a translation. A line
/// that cannot be read stays as it is.
fn erase_waiting(space_dir: &Path, ids: &HashSet<u128>) -> io::Result<()> {
    let gone = |line: &String| waiting_record(line).is_some_and(|v| ids.contains(&v.id));
    if !waiting_lines(space_dir)?.iter().any(gone) {
        return Ok(());
    }
    // An import that runs holds all of them and would write them back.
    let _import = Lock::take(&space_dir.join(IMPORT_LOCK))?
        .ok_or_else(|| io::Error::other("an import is running"))?;
    let mut lines = waiting_lines(space_dir)?;
    lines.retain(|line| !gone(line));
    let path = space_dir.join(WAITING_FILE);
    if lines.is_empty() {
        remove(&path)
    } else {
        newfile::replace_private(&path, &lines.concat())
    }
}

/// Closes the sessions of what goes to a later import of their transcripts,
/// before the events that name some of them are removed.
fn bar_sessions<'a>(
    space_dir: &Path,
    records: impl Iterator<Item = &'a str>,
    events: &BTreeSet<String>,
) -> io::Result<()> {
    let mut named = event_files(space_dir)?;
    named.retain(|path| events.contains(&name_of(path)));
    old_sessions::bar(space_dir, records, &named)
}

fn cited(versions: &[Version]) -> HashSet<&str> {
    let sources = versions.iter().flat_map(|v| &v.sources);
    sources.map(String::as_str).collect()
}

/// Everything `request` would erase. It changes nothing.
pub fn plan(space_dir: &Path, request: &Request) -> Result<Plan, String> {
    let phrase = request.phrase.trim();
    if !phrase.is_empty() && phrase.chars().count() < MIN_PHRASE {
        return Err(format!(
            "a word to erase everywhere has at least {MIN_PHRASE} characters"
        ));
    }
    plan_io(space_dir, request).map_err(|e| e.to_string())?
}

fn plan_io(space_dir: &Path, request: &Request) -> io::Result<Result<Plan, String>> {
    let mut index = Index::open(space_dir)?;
    let mut head = |id: u128| index.ask(|index| index.by_prefix(&id_hex(id)));
    match head(request.id)? {
        None => return Ok(Err("no such record".into())),
        Some(v) if v.is_mark() => return Ok(Err("that record is already erased".into())),
        Some(_) => {}
    }
    let mine = log::history(space_dir, request.id)?;
    let wanted = Wanted::of(&mine, &request.phrase);
    let sessions: HashSet<&str> = mine.iter().map(|v| v.session.as_str()).collect();

    // How each record comes in, by any of its versions.
    #[derive(Clone, Copy, PartialEq, PartialOrd)]
    enum Why {
        Session,
        Beside,
        Goes,
    }
    let mut why: HashMap<u128, Why> = HashMap::from([(request.id, Why::Goes)]);
    let mut versions: HashSet<(u128, (u64, u64))> = HashSet::new();
    let mut look = |all: Vec<Version>| {
        for v in all {
            if v.is_mark() || !versions.insert((v.id, v.identity())) {
                continue;
            }
            let text = format!(
                "{}\n{}\n{}\n{}",
                v.title,
                v.body(),
                v.ends_when,
                v.keywords.join("\n")
            );
            let retells = [EXCHANGE, SUMMARY].contains(&v.kind.as_str());
            let found = if wanted.named_in(&text) {
                Why::Goes
            } else if wanted.shared_with(&text) {
                if retells { Why::Goes } else { Why::Beside }
            } else if retells && !v.session.is_empty() && sessions.contains(v.session.as_str()) {
                Why::Session
            } else {
                continue;
            };
            let found = if found == Why::Goes && request.keep.contains(&v.id) {
                Why::Beside
            } else {
                found
            };
            let entry = why.entry(v.id).or_insert(found);
            if found > *entry {
                *entry = found;
            }
        }
    };
    log::visit(space_dir, &|_| false, &mut |_, read| {
        look(log::decode(&read?).0);
        Ok(())
    })?;
    let waiting: Vec<Version> = waiting_lines(space_dir)?
        .iter()
        .filter_map(|line| waiting_record(line))
        .collect();
    look(waiting.clone());
    let mut count: HashMap<u128, usize> = HashMap::new();
    for (id, _) in versions.iter().filter(|(id, _)| why.contains_key(id)) {
        *count.entry(*id).or_default() += 1;
    }

    let mut plan = Plan::default();
    for (id, why) in why {
        // One that waits for a translation is not in the log yet.
        let of_waiting = || waiting.iter().find(|v| v.id == id).cloned();
        let Some(record) = head(id)?.or_else(of_waiting) else {
            continue;
        };
        let deleted = record.deleted;
        let found = Found {
            versions: count.get(&id).copied().unwrap_or(0),
            record,
        };
        match why {
            Why::Goes => plan.records.push(found),
            Why::Beside => plan.beside.push(found),
            Why::Session if !deleted => plan.session.push(found),
            Why::Session => {}
        }
    }
    for list in [&mut plan.records, &mut plan.beside, &mut plan.session] {
        list.sort_by_key(|f| (f.record.id != request.id, f.record.hlc, f.record.id));
    }
    (plan.events, plan.files) = files_with(space_dir, &wanted, &cited(&mine))?;

    // The lists beside it too: the person agreed to what stays as well.
    let lists = [&plan.records, &plan.beside, &plan.session];
    let listed: HashMap<u128, usize> = lists
        .iter()
        .enumerate()
        .flat_map(|(n, list)| list.iter().map(move |f| (f.record.id, n)))
        .collect();
    let mut names: Vec<String> = versions
        .iter()
        .filter_map(|(id, (hlc, machine))| {
            let list = listed.get(id)?;
            Some(format!("{list} {} {hlc} {machine}", id_hex(*id)))
        })
        .collect();
    names.sort();
    names.extend(plan.events.iter().chain(&plan.files).cloned());
    let names = names.join("\n");
    plan.seen = format!("{:016x}", fnv64(0, names.as_bytes()));
    Ok(Ok(plan))
}

/// Erases what `request` names, if that is still what the plan `seen` said.
pub fn run(space_dir: &Path, request: &Request, seen: &str) -> Result<Plan, String> {
    const BUSY: &str = "the memory is being written or synced at this moment; nothing was erased, try again in a moment";
    let text = |e: io::Error| format!("nothing was erased: {e}");
    let _drain = drain::exclusive(space_dir).map_err(text)?.ok_or(BUSY)?;
    let _sync = sync::exclusive(space_dir).map_err(text)?.ok_or(BUSY)?;
    // An import holds the records that wait for a translation and writes them
    // back at its end: one that runs is waited for by hand, before the job.
    drop(
        Lock::take(&space_dir.join(IMPORT_LOCK))
            .map_err(text)?
            .ok_or(BUSY)?,
    );
    // One that reads old sessions would queue what is being erased.
    let _old = old_sessions::hold(space_dir).map_err(text)?.ok_or(BUSY)?;
    finish_all(space_dir).map_err(|e| format!("an earlier erasure cannot be finished: {e}"))?;
    let machine = space::read_config(space_dir).map_err(text)?.machine_id;
    if machine == 0 {
        return Err("the space's config has no machine_id".into());
    }
    let plan = plan(space_dir, request)?;
    if plan.seen != seen {
        return Err(
            "the memory changed since this was shown; nothing was erased, look at it again".into(),
        );
    }
    let newest = plan.records.iter().map(|f| f.record.identity()).max();
    let hlc = Index::open(space_dir)
        .map_err(text)?
        .next_hlc(time::now_ms(), newest);
    let job = Job {
        ids: plan.records.iter().map(|f| f.record.id).collect(),
        mark: Some((hlc, machine)),
        events: plan.events.clone(),
        files: plan.files.clone(),
    };
    let records = plan.records.iter().map(|f| f.record.session.as_str());
    bar_sessions(space_dir, records, &job.events).map_err(text)?;
    let path = job.write(space_dir).map_err(text)?;
    finish(space_dir, &path).map_err(|e| {
        format!(
            "the erasure has begun and is not finished: {e}. The next drain or sync goes on with it"
        )
    })?;
    Ok(plan)
}

/// Writes the job for marks another machine made: in a sync cycle before they
/// enter the log. The caller holds the sync lock, or the drain lock for marks
/// that are there already; [`caught_up`] does the rest.
pub fn received(space_dir: &Path, marks: &[Version]) -> io::Result<()> {
    let known = log::erased(space_dir)?;
    let ids: HashSet<u128> = marks
        .iter()
        .map(|v| v.id)
        .filter(|id| !known.contains(id))
        .collect();
    if ids.is_empty() {
        return Ok(());
    }
    let mut held: Vec<Version> = Vec::new();
    log::visit(space_dir, &|_| false, &mut |_, read| {
        let of_them = |v: &Version| ids.contains(&v.id) && !v.is_mark();
        held.extend(log::decode(&read?).0.into_iter().filter(of_them));
        Ok(())
    })?;
    let (events, files) = if held.is_empty() {
        Default::default()
    } else {
        files_with(space_dir, &Wanted::of(&held, ""), &cited(&held))?
    };
    bar_sessions(space_dir, held.iter().map(|v| v.session.as_str()), &events)?;
    let job = Job {
        ids,
        mark: None,
        events,
        files,
    };
    job.write(space_dir).map(|_| ())
}

/// Writes the job for marks that are in the log and were never acted on: a
/// version of Quipu that knows no marks took them for plain records. Only
/// when something was taken from another machine since the last look.
fn look_for_marks(space_dir: &Path) -> io::Result<()> {
    let file = space_dir.join(LOOKED_FILE);
    let taken = sync::taken_so_far(space_dir)?;
    if fs::read_to_string(&file).is_ok_and(|looked| looked == taken) {
        return Ok(());
    }
    let mut begun: HashSet<u128> = HashSet::new();
    for path in jobs(space_dir)? {
        begun.extend(Job::read(&path)?.ids);
    }
    let (mut marks, mut all_read) = (Vec::new(), true);
    log::visit(space_dir, &|_| false, &mut |_, read| {
        match read {
            Ok(bytes) if log::may_hold_marks(&bytes) => marks.extend(
                log::decode(&bytes)
                    .0
                    .into_iter()
                    .filter(|v| v.is_mark() && !begun.contains(&v.id)),
            ),
            Ok(_) => {}
            // Held open by another program: looked at again next time.
            Err(_) => all_read = false,
        }
        Ok(())
    })?;
    received(space_dir, &marks)?;
    if all_read {
        fs::create_dir_all(space_dir.join(JOBS_DIR))?;
        newfile::replace_private(&file, &taken)?;
    }
    Ok(())
}

/// Finishes the jobs a process left, for a caller that holds one of the
/// drain lock and the sync lock; `other` takes the other one. False when
/// that one is held: the caller must not go on. Marks that an older version
/// took and did not act on become a job first.
pub fn caught_up(
    space_dir: &Path,
    other: impl FnOnce(&Path) -> io::Result<Option<Lock>>,
) -> io::Result<bool> {
    look_for_marks(space_dir)?;
    if jobs(space_dir)?.is_empty() {
        return Ok(true);
    }
    let Some(_other) = other(space_dir)? else {
        return Ok(false);
    };
    finish_all(space_dir)?;
    Ok(true)
}

/// What a person should know about erasures, for `quipu status`.
pub fn status(space_dir: &Path) -> io::Result<Vec<String>> {
    let mut out = Vec::new();
    let waiting = jobs(space_dir)?.len();
    if waiting > 0 {
        out.push(format!(
            "erasing: {waiting} erasure(s) begun and not finished; the next drain or sync goes on with it"
        ));
    }
    let ids = log::erased(space_dir)?;
    if ids.is_empty() {
        return Ok(out);
    }
    if space_dir.join(STORE_FILE).exists() && !space::read_config(space_dir)?.sync.is_empty() {
        out.push(
            "erasing: the shared store may still hold erased text until the next sync that succeeds"
                .into(),
        );
    }
    let damaged = log::unreadable_with(space_dir, &ids)?;
    if damaged > 0 {
        out.push(format!(
            "erasing: {damaged} damaged log file(s) name an erased record in a part that cannot be read; its text may still be there"
        ));
    }
    Ok(out)
}

/// An erasure that is decided. It names what goes and holds no text of it.
struct Job {
    ids: HashSet<u128>,
    /// Clock and machine of the marks to write; `None` when they came from
    /// another machine.
    mark: Option<(u64, u64)>,
    events: BTreeSet<String>,
    files: BTreeSet<String>,
}

impl Job {
    fn write(&self, space_dir: &Path) -> io::Result<PathBuf> {
        let text = |s: &String| Value::Str(s.clone());
        let mut members = vec![
            ("format".to_string(), Value::Str(JOB_MAGIC.into())),
            (
                "ids".to_string(),
                Value::Arr(self.ids.iter().map(|id| Value::Str(id_hex(*id))).collect()),
            ),
            (
                "events".to_string(),
                Value::Arr(self.events.iter().map(text).collect()),
            ),
            (
                "files".to_string(),
                Value::Arr(self.files.iter().map(text).collect()),
            ),
        ];
        if let Some((hlc, machine)) = self.mark {
            let mark = format!("{hlc}-{machine:016x}");
            members.push(("mark".to_string(), Value::Str(mark)));
        }
        step()?;
        let dir = space_dir.join(JOBS_DIR);
        fs::create_dir_all(&dir)?;
        let path = dir.join(format!("{}.{JOB_EXT}", newfile::stem(time::now_nanos())));
        newfile::replace_private(&path, &json::to_string(&Value::Obj(members)))?;
        log::sync_dir(&dir)?;
        Ok(path)
    }

    fn read(path: &Path) -> io::Result<Job> {
        let value = json::parse(&fs::read_to_string(path)?)
            .ok()
            .filter(|v| v.str_at("format") == Some(JOB_MAGIC))
            .ok_or_else(|| invalid("a job to erase cannot be read"))?;
        let list = |key: &str| -> io::Result<Vec<String>> {
            value
                .get(key)
                .and_then(Value::as_array)
                .and_then(|items| items.iter().map(|v| v.as_str().map(String::from)).collect())
                .ok_or_else(|| invalid("a job to erase is not whole"))
        };
        let mark = value.str_at("mark").map(|mark| {
            let (hlc, machine) = mark.split_once('-')?;
            Some((hlc.parse().ok()?, u64::from_str_radix(machine, 16).ok()?))
        });
        Ok(Job {
            ids: list("ids")?
                .iter()
                .map(|id| parse_id(id).ok_or_else(|| invalid("a job to erase names no record")))
                .collect::<io::Result<_>>()?,
            mark: match mark {
                Some(None) => return Err(invalid("a job to erase has no clock")),
                Some(mark) => mark,
                None => None,
            },
            events: list("events")?.into_iter().collect(),
            files: list("files")?.into_iter().collect(),
        })
    }
}

fn jobs(space_dir: &Path) -> io::Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    files_under(&space_dir.join(JOBS_DIR), 0, &mut out)?;
    out.retain(|path| path.extension().is_some_and(|e| e == JOB_EXT));
    out.sort();
    Ok(out)
}

fn finish_all(space_dir: &Path) -> io::Result<()> {
    for path in jobs(space_dir)? {
        finish(space_dir, &path)?;
    }
    Ok(())
}

fn remove(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// Steps 2 to 8 of docs/DESIGN.md §4.1, "Erasing". The caller holds the
/// drain lock and the sync lock.
fn finish(space_dir: &Path, path: &Path) -> io::Result<()> {
    let job = Job::read(path)?;
    {
        let alone = log::Alone::wait(space_dir)?;
        let known = log::erased(space_dir)?;
        if let Some((hlc, machine)) = job.mark
            && !job.ids.is_subset(&known)
        {
            step()?;
            let marks: Vec<Version> = job
                .ids
                .iter()
                .map(|id| Version::mark(*id, hlc, machine))
                .collect();
            alone.mark(machine, &marks)?;
        }
        step()?;
        alone.close(&job.ids)?;
        for segment in alone.holding(&job.ids)? {
            step()?;
            alone.erase(&segment, &job.ids)?;
        }
        step()?;
        index::drop_runs(&alone, space_dir, &job.ids)?;
        step()?;
        // Whoever was writing one of these is gone, or it would hold a
        // share in the lock.
        for dir in alone.folders()? {
            let mut files = Vec::new();
            files_under(&dir, 0, &mut files)?;
            for file in files {
                if file.extension().is_some_and(|e| e == "tmp") {
                    remove(&file)?;
                }
            }
        }
        step()?;
        alone.changed()?;
    }
    for file in event_files(space_dir)? {
        if job.events.contains(&name_of(&file)) {
            step()?;
            remove(&file)?;
        }
    }
    step()?;
    old_sessions::drop_barred(space_dir)?;
    step()?;
    erase_waiting(space_dir, &job.ids)?;
    for file in permission::files_of(space_dir, &job.ids)? {
        remove(&file)?;
    }
    for file in &job.files {
        step()?;
        remove(&space_dir.join(file))?;
    }
    step()?;
    newfile::replace_private(&space_dir.join(STORE_FILE), "")?;
    step()?;
    remove(path)?;
    log::sync_dir(&space_dir.join(JOBS_DIR))
}

#[cfg(not(test))]
fn step() -> io::Result<()> {
    Ok(())
}

/// In a test: the place where the process is killed, if it is this one.
#[cfg(test)]
fn step() -> io::Result<()> {
    tests::LEFT.with(|left| {
        let n = left.get();
        left.set(n.wrapping_sub(1));
        if n == 0 {
            return Err(io::Error::other("killed here"));
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests;
