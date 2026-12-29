//! The record log: the source of truth (docs/DESIGN.md §4.1).
//!
//! `log/<machine>/<hlc>-<pid>-<rand>.seg`. A writer puts all of its versions
//! into one new file, flushes it, and renames it into place. A segment never
//! changes after that, unless a record is erased from it ([`Alone`]).
//! Nothing is shared between writers, so they do not wait for each other,
//! and a reader sees a segment whole or not at all.
//!
//! Inside a segment every version is framed as `<length> <checksum>\n<json>\n`.
//! A frame that does not check out ends the reading of that segment and is
//! reported, never guessed at.

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::json;
use crate::newfile;
use crate::record::{ERASED, Version, fnv64, parse_id};

const LOG_DIR: &str = "log";
const MAGIC: &str = "quipu-log 1\n";
const EXT: &str = "seg";
/// Beside a compacted segment: the names of the original segments it
/// holds, one per line (docs/DESIGN.md §4.1, "Compaction").
const COVERS: &str = "covers";

/// A segment as a folder listing finds it.
#[derive(Debug, Clone)]
pub struct Segment {
    pub path: PathBuf,
    /// The machine folder's name.
    pub machine: String,
    /// The original segments it holds: its own name, or for a compacted
    /// segment the names its covers file lists.
    pub originals: Vec<String>,
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The segments of one machine folder, oldest name first, with what each
/// holds. A covers file whose segment is missing is ignored.
fn list_dir(dir: &Path) -> io::Result<Vec<Segment>> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let machine = file_name(dir);
    let mut segs = Vec::new();
    let mut covers = std::collections::HashSet::new();
    for entry in entries {
        let path = entry?.path();
        match path.extension().and_then(|e| e.to_str()) {
            Some(EXT) => segs.push(path),
            Some(COVERS) => {
                covers.insert(path);
            }
            _ => {}
        }
    }
    segs.sort();
    let mut out = Vec::with_capacity(segs.len());
    for path in segs {
        // Most folders have no compacted segment: no lookup, no allocation.
        let list = if covers.is_empty() {
            None
        } else {
            Some(path.with_extension(COVERS))
        };
        let originals = if let Some(list) = list.filter(|l| covers.contains(l)) {
            match fs::read_to_string(&list) {
                Ok(text) => text
                    .lines()
                    .filter(|l| !l.is_empty())
                    .map(str::to_string)
                    .collect(),
                // Removed by a compactor that merged this segment again:
                // the segment itself is gone too, or soon will be.
                Err(e) if e.kind() == io::ErrorKind::NotFound => vec![file_name(&path)],
                Err(e) => return Err(e),
            }
        } else {
            vec![file_name(&path)]
        };
        out.push(Segment {
            path,
            machine: machine.clone(),
            originals,
        });
    }
    Ok(out)
}

/// Every segment of every machine, with what each holds.
pub fn listing(space_dir: &Path) -> io::Result<Vec<Segment>> {
    let root = space_dir.join(LOG_DIR);
    let machines = match fs::read_dir(&root) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut dirs: Vec<PathBuf> = Vec::new();
    for machine in machines {
        let path = machine?.path();
        if path.is_dir() {
            dirs.push(path);
        }
    }
    dirs.sort();
    let mut out = Vec::new();
    for dir in dirs {
        out.extend(list_dir(&dir)?);
    }
    Ok(out)
}

/// The segments this machine wrote itself, with what each holds.
pub fn own_listing(space_dir: &Path, machine: u64) -> io::Result<Vec<Segment>> {
    list_dir(&space_dir.join(LOG_DIR).join(format!("{machine:016x}")))
}

/// What [`visit`] hands each segment it reads to: the segment and its
/// bytes, or why they could not be read.
pub type Visitor<'a> = dyn FnMut(&Segment, io::Result<Vec<u8>>) -> io::Result<()> + 'a;

/// Reads every segment that `skip` does not pass over and hands its bytes
/// to `visit` ([`decode`] makes versions of them). A segment that vanished
/// between the listing and the read was compacted into one the listing did
/// not see, so the folder is listed again and what is new is read too.
pub fn visit(
    space_dir: &Path,
    skip: &dyn Fn(&Segment) -> bool,
    visit: &mut Visitor<'_>,
) -> io::Result<()> {
    const PASSES: usize = 8;
    // Paths already handled, built only in the rare case of a second pass.
    let mut done: Option<std::collections::HashSet<PathBuf>> = None;
    for pass in 1..=PASSES {
        // A folder listing is not a snapshot: a compactor that adds its
        // output and removes its inputs while the listing runs can hide
        // both. It moves the generation in between, so a reader that sees
        // the generation move lists again.
        let before = generation(space_dir);
        let mut gone = false;
        let mut closed: Vec<PathBuf> = Vec::new();
        let listed = listing(space_dir)?;
        for segment in &listed {
            if done.as_ref().is_some_and(|d| d.contains(&segment.path)) || skip(segment) {
                continue;
            }
            match fs::read(&segment.path) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => gone = true,
                Err(e) if refused_for_now(&e) && pass < PASSES => closed.push(segment.path.clone()),
                read => visit(segment, read)?,
            }
        }
        if !gone && closed.is_empty() && generation(space_dir) == before {
            return Ok(());
        }
        if !closed.is_empty() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        // Segments that vanished are not listed again; what replaced them
        // is new and is read next pass. One that would not open is tried
        // again, and in the last pass handed over as the error it is.
        done.get_or_insert_with(Default::default).extend(
            listed
                .into_iter()
                .map(|s| s.path)
                .filter(|path| !closed.contains(path)),
        );
    }
    Err(io::Error::other("the log kept changing while it was read"))
}

/// On Windows a file refuses to open both when another process has removed
/// it but someone still holds it, and when a virus scanner is reading it.
/// The first is gone at the next listing; the second opens a moment later.
fn refused_for_now(e: &io::Error) -> bool {
    cfg!(windows) && e.kind() == io::ErrorKind::PermissionDenied
}

/// Changes each time a compactor is about to remove segments, and when
/// records have been erased.
const GENERATION: &str = "generation";

pub fn generation(space_dir: &Path) -> String {
    fs::read_to_string(space_dir.join(LOG_DIR).join(GENERATION)).unwrap_or_default()
}

fn next_generation(root: &Path) -> io::Result<()> {
    let stem = newfile::stem(crate::time::now_nanos());
    let made = newfile::create(root, &stem, "gen", |tmp| {
        fs::write(tmp, format!("{:016x}\n", crate::time::random_u64()))
    })?;
    fs::rename(made, root.join(GENERATION))
}

/// How compaction chooses (docs/DESIGN.md §4.1).
#[derive(Debug, Clone, Copy)]
pub struct Policy {
    /// Segments smaller than this are inputs.
    pub small: u64,
    /// An output holds at most about this much.
    pub target: u64,
    /// A group is written only with at least this many inputs.
    pub min_inputs: usize,
    /// Segments younger than this are left alone.
    pub min_age_secs: u64,
}

impl Default for Policy {
    fn default() -> Self {
        Policy {
            small: 1 << 20,
            target: 4 << 20,
            min_inputs: 32,
            min_age_secs: 3600,
        }
    }
}

/// What one compaction pass did.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Compacted {
    pub outputs: usize,
    pub inputs: usize,
    /// Segments removed because a compacted one already holds them all.
    pub redundant: usize,
}

/// Merges small old segments of every machine folder into larger ones.
/// Safe beside readers, writers and other compactors at any moment; a
/// failure leaves the log correct and is tried again next time.
pub fn compact(space_dir: &Path, policy: &Policy) -> io::Result<Compacted> {
    let mut done = Compacted::default();
    let root = space_dir.join(LOG_DIR);
    let Ok(machines) = fs::read_dir(&root) else {
        return Ok(done);
    };
    let mut dirs: Vec<PathBuf> = machines.filter_map(Result::ok).map(|e| e.path()).collect();
    dirs.retain(|d| d.is_dir());
    dirs.sort();
    for dir in dirs {
        compact_dir(&dir, policy, &mut done)?;
    }
    Ok(done)
}

fn age_secs(meta: &fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|t| t.elapsed().ok())
        .map_or(0, |d| d.as_secs())
}

fn remove_segment(path: &Path) {
    // The segment goes first: a covers file left without it is ignored.
    let _ = fs::remove_file(path);
    let _ = fs::remove_file(path.with_extension(COVERS));
}

/// A name that no segment has, nor one of `originals` had. An output made again
/// from an earlier one starts with the same record, so its name differs in
/// the random part alone: with the name of an input it would replace that
/// input, and then be removed as one, with every record it holds.
fn free_stem(dir: &Path, originals: &[String], mut next: impl FnMut() -> String) -> String {
    loop {
        let stem = next();
        let name = format!("{stem}.{EXT}");
        let taken = dir.join(&name).exists() || dir.join(format!("{stem}.{COVERS}")).exists();
        if !taken && !originals.contains(&name) {
            return stem;
        }
    }
}

fn compact_dir(dir: &Path, policy: &Policy, done: &mut Compacted) -> io::Result<()> {
    let Some(root) = dir.parent() else {
        return Ok(());
    };
    let read_generation = || fs::read_to_string(root.join(GENERATION)).unwrap_or_default();
    let before = read_generation();
    let listed = list_dir(dir)?;
    if read_generation() != before {
        // Another compactor is at work here: its listing would not be ours.
        return Ok(());
    }

    // What a finished output holds needs no other copy: inputs left by a
    // compactor that was killed, or an output that another one, working
    // at the same time, made a subset of. A copy is removed only after
    // every segment holding its originals has been read back whole, so a
    // damaged output never costs the inputs it was made from. That read
    // happens only when there is something to remove.
    let mut kept: Vec<&Segment> = Vec::new();
    let mut by_size: Vec<&Segment> = listed.iter().collect();
    by_size.sort_by(|a, b| {
        b.originals
            .len()
            .cmp(&a.originals.len())
            .then(a.path.cmp(&b.path))
    });
    let mut holder: HashMap<&str, usize> = HashMap::new();
    let mut whole: HashMap<usize, bool> = HashMap::new();
    for segment in by_size {
        let holders: Option<Vec<usize>> = segment
            .originals
            .iter()
            .map(|o| holder.get(o.as_str()).copied())
            .collect();
        let sound = holders.is_some_and(|holders| {
            holders.iter().all(|&k| {
                *whole
                    .entry(k)
                    .or_insert_with(|| read_segment(&kept[k].path).is_ok_and(|(_, w)| w))
            })
        });
        if sound {
            remove_segment(&segment.path);
            done.redundant += 1;
        } else {
            for o in &segment.originals {
                holder.entry(o.as_str()).or_insert(kept.len());
            }
            kept.push(segment);
        }
    }
    // A holder found damaged above, whose every original another whole
    // segment also holds, is itself the copy to remove.
    let damaged: Vec<usize> = (0..kept.len())
        .filter(|k| whole.get(k) == Some(&false))
        .collect();
    let mut gone: Vec<usize> = Vec::new();
    for k in damaged {
        let elsewhere = kept[k].originals.iter().all(|o| {
            (0..kept.len()).any(|j| {
                j != k
                    && !gone.contains(&j)
                    && kept[j].originals.contains(o)
                    && *whole
                        .entry(j)
                        .or_insert_with(|| read_segment(&kept[j].path).is_ok_and(|(_, w)| w))
            })
        });
        if elsewhere {
            remove_segment(&kept[k].path);
            done.redundant += 1;
            gone.push(k);
        }
    }
    let mut kept: Vec<&Segment> = kept
        .into_iter()
        .enumerate()
        .filter(|(k, _)| !gone.contains(k))
        .map(|(_, s)| s)
        .collect();
    kept.sort_by(|a, b| a.path.cmp(&b.path));

    // A covers file whose segment never arrived: its writer was killed.
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            if path.extension().is_some_and(|e| e == COVERS)
                && !path.with_extension(EXT).exists()
                && entry
                    .metadata()
                    .is_ok_and(|m| age_secs(&m) >= policy.min_age_secs)
            {
                let _ = fs::remove_file(path);
            }
        }
    }

    // Groups of consecutive small, old segments.
    let mut groups: Vec<Vec<&Segment>> = Vec::new();
    let mut group: Vec<&Segment> = Vec::new();
    let mut size = 0;
    for segment in kept {
        let Ok(meta) = fs::metadata(&segment.path) else {
            continue;
        };
        if meta.len() >= policy.small || age_secs(&meta) < policy.min_age_secs {
            continue;
        }
        if size + meta.len() > policy.target && !group.is_empty() {
            groups.push(std::mem::take(&mut group));
            size = 0;
        }
        size += meta.len();
        group.push(segment);
    }
    groups.push(group);

    for group in groups.into_iter().filter(|g| g.len() >= policy.min_inputs) {
        let mut versions: Vec<Version> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let mut originals: Vec<String> = Vec::new();
        let mut taken: Vec<&Segment> = Vec::new();
        let mut named = std::collections::HashSet::new();
        for segment in &group {
            // Only a whole segment is taken. One taken by another compactor
            // at the same moment is held by its output; a damaged one stays
            // as it is, reported by every reader, and never declared covered.
            if let Ok((part, true)) = read_segment(&segment.path) {
                for v in part {
                    if seen.insert((v.id, v.identity())) {
                        versions.push(v);
                    }
                }
                for o in &segment.originals {
                    if named.insert(o.clone()) {
                        originals.push(o.clone());
                    }
                }
                taken.push(segment);
            }
        }
        if taken.len() < policy.min_inputs.max(2) || versions.is_empty() {
            continue;
        }
        let order = u128::from(versions[0].hlc);
        let stem = free_stem(dir, &originals, || newfile::stem(order));
        let list = originals.join("\n") + "\n";
        newfile::create(dir, &stem, COVERS, |tmp| {
            let mut file = File::create_new(tmp)?;
            file.write_all(list.as_bytes())?;
            file.sync_all()
        })?;
        let body = encode(&versions);
        let written = newfile::create(dir, &stem, EXT, |tmp| {
            let mut file = File::create_new(tmp)?;
            file.write_all(body.as_bytes())?;
            file.sync_all()
        });
        if let Err(e) = written {
            let _ = fs::remove_file(dir.join(format!("{stem}.{COVERS}")));
            return Err(e);
        }
        sync_dir(dir)?;
        next_generation(root)?;
        for segment in &taken {
            remove_segment(&segment.path);
        }
        done.outputs += 1;
        done.inputs += taken.len();
    }
    Ok(())
}

/// The ids of the erased records, one per line.
const ERASED_LIST: &str = "erased";
/// Held shared by everyone who writes to the log or the index, and alone by
/// who erases (docs/DESIGN.md §4.1, "Erasing").
const LOCK_FILE: &str = "state/log.lock";

fn lock_file(space_dir: &Path) -> io::Result<File> {
    let path = space_dir.join(LOCK_FILE);
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
}

/// A share in the log's lock: nothing is erased while it is held.
pub struct Shared(File);

impl Shared {
    fn wait(space_dir: &Path) -> io::Result<Shared> {
        let file = lock_file(space_dir)?;
        file.lock_shared()?;
        Ok(Shared(file))
    }

    /// `None` while records are being erased.
    pub fn take(space_dir: &Path) -> io::Result<Option<Shared>> {
        let file = lock_file(space_dir)?;
        match file.try_lock_shared() {
            Ok(()) => Ok(Some(Shared(file))),
            Err(fs::TryLockError::WouldBlock) => Ok(None),
            Err(fs::TryLockError::Error(e)) => Err(e),
        }
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

/// The ids of the records that were erased. No version of them is ever
/// written again.
pub fn erased(space_dir: &Path) -> io::Result<HashSet<u128>> {
    match fs::read_to_string(space_dir.join(LOG_DIR).join(ERASED_LIST)) {
        Ok(text) => text
            .lines()
            .map(|line| {
                parse_id(line).ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::InvalidData,
                        "the list of erased records is damaged",
                    )
                })
            })
            .collect(),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(HashSet::new()),
        Err(e) => Err(e),
    }
}

/// Whether `bytes` name one of `ids`, as a run of 32 hex digits.
pub fn names_any(bytes: &[u8], ids: &HashSet<u128>) -> bool {
    bytes.split(|b| !b.is_ascii_hexdigit()).any(|word| {
        word.len() == 32
            && std::str::from_utf8(word)
                .ok()
                .and_then(parse_id)
                .is_some_and(|id| ids.contains(&id))
    })
}

/// Whether a segment is worth decoding for the marks of erased records.
pub fn may_hold_marks(bytes: &[u8]) -> bool {
    String::from_utf8_lossy(bytes).contains(&format!("\"{ERASED}\""))
}

/// The log with nobody else writing to it or to the index: the only way to
/// take something out of a segment.
pub struct Alone<'a> {
    space_dir: &'a Path,
    lock: File,
}

impl Drop for Alone<'_> {
    fn drop(&mut self) {
        let _ = self.lock.unlock();
    }
}

impl<'a> Alone<'a> {
    /// Waits for those who write at this moment: each takes a moment only.
    pub fn wait(space_dir: &'a Path) -> io::Result<Alone<'a>> {
        let lock = lock_file(space_dir)?;
        lock.lock()?;
        Ok(Alone { space_dir, lock })
    }

    /// Appends the marks of erased records.
    pub fn mark(&self, machine: u64, marks: &[Version]) -> io::Result<()> {
        write_segment(self.space_dir, machine, marks, true).map(|_| ())
    }

    /// Closes `ids` for every later version.
    pub fn close(&self, ids: &HashSet<u128>) -> io::Result<()> {
        let mut all = erased(self.space_dir)?;
        all.extend(ids);
        let mut lines: Vec<String> = all.into_iter().map(crate::record::id_hex).collect();
        lines.sort();
        let root = self.space_dir.join(LOG_DIR);
        fs::create_dir_all(&root)?;
        newfile::replace_private(&root.join(ERASED_LIST), &(lines.join("\n") + "\n"))?;
        sync_dir(&root)
    }

    /// The segments that hold a version of `ids` other than a mark. Those
    /// that name one only in a part that cannot be read are left out.
    pub fn holding(&self, ids: &HashSet<u128>) -> io::Result<Vec<PathBuf>> {
        let mut out = Vec::new();
        for segment in listing(self.space_dir)? {
            if without(&fs::read(&segment.path)?, ids).0.is_some() {
                out.push(segment.path);
            }
        }
        Ok(out)
    }

    /// Replaces a segment by one without the versions of `ids`, under the
    /// same name. Everything else in it stays byte for byte.
    pub fn erase(&self, segment: &Path, ids: &HashSet<u128>) -> io::Result<()> {
        if let Some(rest) = without(&fs::read(segment)?, ids).0 {
            newfile::replace_private(segment, &rest)?;
            sync_dir(segment.parent().unwrap_or(self.space_dir))?;
        }
        Ok(())
    }

    /// The folders in which only the log's and the index's writers make files.
    pub fn folders(&self) -> io::Result<Vec<PathBuf>> {
        let root = self.space_dir.join(LOG_DIR);
        let mut out = vec![self.space_dir.join(crate::index::RUNS_DIR)];
        for entry in fs::read_dir(&root)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                out.push(entry.path());
            }
        }
        out.push(root);
        Ok(out)
    }

    /// Tells every open index that what it holds is out of date.
    pub fn changed(&self) -> io::Result<()> {
        let root = self.space_dir.join(LOG_DIR);
        fs::create_dir_all(&root)?;
        next_generation(&root)
    }
}

/// Segments that name one of `ids` in a part that cannot be read.
pub fn unreadable_with(space_dir: &Path, ids: &HashSet<u128>) -> io::Result<usize> {
    let mut count = 0;
    visit(space_dir, &|_| false, &mut |_, read| {
        count += usize::from(without(&read?, ids).1);
        Ok(())
    })?;
    Ok(count)
}

/// The bytes of a segment without the versions of `ids`, marks excepted, if
/// it holds any; and whether its unreadable rest names one of them.
fn without(bytes: &[u8], ids: &HashSet<u128>) -> (Option<Vec<u8>>, bool) {
    if !names_any(bytes, ids) {
        return (None, false);
    }
    let Some(mut rest) = bytes.strip_prefix(MAGIC.as_bytes()) else {
        return (None, true);
    };
    let mut out = MAGIC.as_bytes().to_vec();
    let mut found = false;
    while !rest.is_empty() {
        let before = rest;
        let Some(version) = frame(&mut rest) else {
            break;
        };
        if ids.contains(&version.id) && !version.is_mark() {
            found = true;
        } else {
            out.extend_from_slice(&before[..before.len() - rest.len()]);
        }
    }
    // Empty for a whole segment.
    out.extend_from_slice(rest);
    (found.then_some(out), names_any(rest, ids))
}

pub fn append(space_dir: &Path, machine: u64, versions: &[Version]) -> io::Result<PathBuf> {
    append_with(space_dir, machine, versions, true)
}

/// Like [`append`]; `durable: false` skips the flush. Only for throwaway
/// data such as the synthetic stores of the eval harness.
pub fn append_with(
    space_dir: &Path,
    machine: u64,
    versions: &[Version],
    durable: bool,
) -> io::Result<PathBuf> {
    let _shared = Shared::wait(space_dir)?;
    let erased = erased(space_dir)?;
    if let Some(v) = versions
        .iter()
        .find(|v| erased.contains(&v.id) && !v.is_mark())
    {
        return Err(io::Error::other(format!(
            "record #{} was erased and cannot be written again",
            crate::record::short_id(v.id)
        )));
    }
    write_segment(space_dir, machine, versions, durable)
}

fn write_segment(
    space_dir: &Path,
    machine: u64,
    versions: &[Version],
    durable: bool,
) -> io::Result<PathBuf> {
    let first = versions
        .first()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "empty segment"))?;
    let dir = space_dir.join(LOG_DIR).join(format!("{machine:016x}"));
    fs::create_dir_all(&dir)?;

    let body = encode(versions);

    // Segments written one after another may share a clock value.
    let stem = free_stem(&dir, &[], || newfile::stem(u128::from(first.hlc)));
    let path = newfile::create(&dir, &stem, EXT, |tmp| {
        let mut file = File::create_new(tmp)?;
        file.write_all(body.as_bytes())?;
        // Unlike the hook, the log is flushed: a record is not lost to a
        // power cut once `append` has returned.
        if durable { file.sync_all() } else { Ok(()) }
    })?;
    if durable {
        sync_dir(&dir)?;
    }
    Ok(path)
}

/// The bytes of a segment holding `versions`.
pub fn encode(versions: &[Version]) -> String {
    let mut body = String::from(MAGIC);
    for version in versions {
        let json = json::to_string(&version.to_json());
        body.push_str(&format!(
            "{} {:016x}\n",
            json.len(),
            fnv64(0, json.as_bytes())
        ));
        body.push_str(&json);
        body.push('\n');
    }
    body
}

/// The versions in the bytes of a segment, and whether it was whole.
pub fn decode(bytes: &[u8]) -> (Vec<Version>, bool) {
    parse_segment(bytes)
}

/// Which versions of one machine the log holds, each by its record and its
/// identity. What a pack brings is measured against this, not against the
/// pack's number: a store can give the same number to another pack.
pub fn identities(
    space_dir: &Path,
    machine: u64,
) -> io::Result<std::collections::HashSet<(u128, (u64, u64))>> {
    let folder = format!("{machine:016x}");
    let mut out = std::collections::HashSet::new();
    visit(
        space_dir,
        &|segment| segment.machine != folder,
        &mut |_, read| {
            out.extend(parse_segment(&read?).0.iter().map(|v| (v.id, v.identity())));
            Ok(())
        },
    )?;
    Ok(out)
}

/// Every version of one record that the log holds, newest first.
/// It reads the whole log; only segments that name the record are parsed.
pub fn history(space_dir: &Path, id: u128) -> io::Result<Vec<Version>> {
    let needle = crate::record::id_hex(id);
    let mut out: Vec<Version> = Vec::new();
    visit(space_dir, &|_| false, &mut |_, read| {
        let bytes = read?;
        // Only segments that name the record are parsed.
        if !bytes
            .windows(needle.len())
            .any(|window| window == needle.as_bytes())
        {
            return Ok(());
        }
        for version in parse_segment(&bytes).0 {
            // A version sent again by a sync cycle that was cut short, or
            // held by a compacted segment beside its input, is one version.
            if version.id == id && !out.iter().any(|v| v.identity() == version.identity()) {
                out.push(version);
            }
        }
        Ok(())
    })?;
    out.sort_by_key(|v| std::cmp::Reverse(v.identity()));
    Ok(out)
}

/// Bases by record and version.
pub type Bases = HashMap<(u128, (u64, u64)), Option<(u64, u64)>>;

/// What each version of the records `ids` was based on, by record, clock and
/// machine. It reads the log once.
pub fn bases(space_dir: &Path, ids: &HashSet<u128>) -> io::Result<Bases> {
    let mut out = Bases::new();
    visit(space_dir, &|_| false, &mut |_, read| {
        for version in parse_segment(&read?).0 {
            if ids.contains(&version.id) {
                out.insert((version.id, version.identity()), version.based_on);
            }
        }
        Ok(())
    })?;
    Ok(out)
}

/// Makes the rename itself durable. Not needed, and not possible this way,
/// on Windows.
#[cfg(unix)]
pub fn sync_dir(dir: &Path) -> io::Result<()> {
    File::open(dir)?.sync_all()
}

#[cfg(not(unix))]
pub fn sync_dir(_dir: &Path) -> io::Result<()> {
    Ok(())
}

/// Every segment of every machine, oldest name first within a machine.
#[cfg(test)]
pub fn segments(space_dir: &Path) -> io::Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    let root = space_dir.join(LOG_DIR);
    let machines = match fs::read_dir(&root) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(out),
        Err(e) => return Err(e),
    };
    for machine in machines {
        let machine = machine?.path();
        if !machine.is_dir() {
            continue;
        }
        for entry in fs::read_dir(&machine)? {
            let path = entry?.path();
            if path.extension().is_some_and(|e| e == EXT) {
                out.push(path);
            }
        }
    }
    out.sort();
    Ok(out)
}

/// The versions of one segment. The flag is false when the segment was cut
/// short or damaged; the versions before the damage are still returned.
pub fn read_segment(path: &Path) -> io::Result<(Vec<Version>, bool)> {
    Ok(parse_segment(&fs::read(path)?))
}

fn parse_segment(bytes: &[u8]) -> (Vec<Version>, bool) {
    let mut out = Vec::new();
    let Some(mut rest) = bytes.strip_prefix(MAGIC.as_bytes()) else {
        return (out, false);
    };
    while !rest.is_empty() {
        let Some(version) = frame(&mut rest) else {
            return (out, false);
        };
        out.push(version);
    }
    (out, true)
}

fn frame(rest: &mut &[u8]) -> Option<Version> {
    let line_end = rest.iter().position(|&b| b == b'\n')?;
    let header = std::str::from_utf8(&rest[..line_end]).ok()?;
    let (len, sum) = header.split_once(' ')?;
    let len: usize = len.parse().ok()?;
    let sum = u64::from_str_radix(sum, 16).ok()?;
    let start = line_end + 1;
    let end = start.checked_add(len)?;
    let body = rest.get(start..end)?;
    if rest.get(end) != Some(&b'\n') || fnv64(0, body) != sum {
        return None;
    }
    let version = Version::from_json(&json::parse(std::str::from_utf8(body).ok()?).ok()?)?;
    *rest = &rest[end + 1..];
    Some(version)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_space() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "quipu-log-test-{}-{:x}",
            std::process::id(),
            crate::time::random_u64()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn version(id: u128, hlc: u64, title: &str) -> Version {
        Version {
            id,
            hlc,
            machine: 1,
            kind: "decision".into(),
            origin: "captured".into(),
            title: title.into(),
            what: "строка\nвторая \"строка\"".into(),
            ..Version::default()
        }
    }

    #[test]
    fn append_then_read_back() {
        let space = temp_space();
        let a = append(&space, 1, &[version(1, 10, "a"), version(2, 11, "b")]).unwrap();
        let b = append(&space, 2, &[version(3, 12, "c")]).unwrap();
        assert_eq!(segments(&space).unwrap(), vec![a.clone(), b]);
        let (versions, whole) = read_segment(&a).unwrap();
        assert!(whole);
        assert_eq!(versions, vec![version(1, 10, "a"), version(2, 11, "b")]);
        let leftovers: Vec<_> = fs::read_dir(a.parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(leftovers.len(), 1, "{leftovers:?}");
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn damage_is_detected_and_the_good_part_kept() {
        let space = temp_space();
        let path = append(
            &space,
            1,
            &[version(1, 10, "first"), version(2, 11, "second")],
        )
        .unwrap();
        let bytes = fs::read(&path).unwrap();

        let (versions, whole) = parse_segment(&bytes[..bytes.len() - 10]);
        assert_eq!((versions.len(), whole), (1, false));

        let mut flipped = bytes.clone();
        let at = flipped.len() - 20;
        flipped[at] ^= 0x01;
        let (versions, whole) = parse_segment(&flipped);
        assert_eq!((versions.len(), whole), (1, false));

        assert_eq!(parse_segment(b"not a log"), (Vec::new(), false));
        assert_eq!(parse_segment(MAGIC.as_bytes()), (Vec::new(), true));
        fs::remove_dir_all(&space).unwrap();
    }

    fn now() -> Policy {
        Policy {
            min_inputs: 2,
            min_age_secs: 0,
            ..Policy::default()
        }
    }

    fn everything(space: &Path) -> Vec<(u128, u64)> {
        let mut out = Vec::new();
        visit(space, &|_| false, &mut |_, read| {
            out.extend(parse_segment(&read?).0.iter().map(|v| (v.id, v.hlc)));
            Ok(())
        })
        .unwrap();
        out.sort_unstable();
        out.dedup();
        out
    }

    #[test]
    fn an_output_never_takes_the_name_of_a_segment() {
        let dir = newfile::scratch("log-free-stem");
        fs::write(dir.join(format!("a.{EXT}")), "").unwrap();
        fs::write(dir.join(format!("b.{COVERS}")), "").unwrap();
        let mut names = ["a", "b", "c", "d"].iter().map(|n| n.to_string());
        let originals = [format!("c.{EXT}")];
        let stem = free_stem(&dir, &originals, || names.next().unwrap());
        assert_eq!(stem, "d");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn compaction_keeps_every_version_and_says_what_it_holds() {
        let space = temp_space();
        for n in 0..10u64 {
            // Every third segment is a new version of record 1.
            let id = if n % 3 == 0 { 1 } else { u128::from(n) + 10 };
            append(&space, 1, &[version(id, 100 + n, "t")]).unwrap();
        }
        let before = everything(&space);
        let names: Vec<String> = segments(&space)
            .unwrap()
            .iter()
            .map(|p| file_name(p))
            .collect();
        assert_eq!(
            compact(&space, &now()).unwrap(),
            Compacted {
                outputs: 1,
                inputs: 10,
                redundant: 0
            }
        );
        assert_eq!(everything(&space), before);
        let listed = listing(&space).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].originals, names);
        assert_eq!(history(&space, 1).unwrap().len(), 4);
        // Compacting the output with new segments lists the first originals.
        for n in 0..3u64 {
            append(&space, 1, &[version(u128::from(n) + 50, 200 + n, "t")]).unwrap();
        }
        assert_eq!(compact(&space, &now()).unwrap().outputs, 1);
        assert_eq!(listing(&space).unwrap()[0].originals.len(), 13);
        // Nothing is left but the output and its covers file.
        let files = fs::read_dir(space.join(LOG_DIR).join(format!("{:016x}", 1)))
            .unwrap()
            .count();
        assert_eq!(files, 2);
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn young_large_and_damaged_segments_are_not_compacted() {
        let space = temp_space();
        for n in 0..4u64 {
            append(&space, 1, &[version(u128::from(n) + 1, 100 + n, "t")]).unwrap();
        }
        let young = Policy {
            min_age_secs: 3600,
            ..now()
        };
        assert_eq!(compact(&space, &young).unwrap().outputs, 0);
        let small = Policy { small: 10, ..now() };
        assert_eq!(compact(&space, &small).unwrap().outputs, 0);
        // A damaged input stays as it is; the others are compacted, and the
        // output does not claim the damaged one.
        let damaged = segments(&space).unwrap().remove(1);
        let bytes = fs::read(&damaged).unwrap();
        fs::write(&damaged, &bytes[..bytes.len() - 5]).unwrap();
        assert_eq!(compact(&space, &now()).unwrap().inputs, 3);
        assert!(damaged.exists());
        let held: Vec<String> = listing(&space)
            .unwrap()
            .into_iter()
            .flat_map(|s| s.originals)
            .collect();
        assert_eq!(
            held.iter().filter(|o| **o == file_name(&damaged)).count(),
            1
        );
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn a_compactor_killed_before_removing_its_inputs_is_finished_by_the_next() {
        let space = temp_space();
        for n in 0..5u64 {
            append(&space, 1, &[version(u128::from(n) + 1, 100 + n, "t")]).unwrap();
        }
        let inputs = segments(&space).unwrap();
        let kept: Vec<Vec<u8>> = inputs.iter().map(|p| fs::read(p).unwrap()).collect();
        compact(&space, &now()).unwrap();
        // As if killed after the output: the inputs are still there.
        for (path, bytes) in inputs.iter().zip(&kept) {
            fs::write(path, bytes).unwrap();
        }
        let before = everything(&space);
        assert_eq!(before.len(), 5);
        let next = compact(&space, &now()).unwrap();
        assert_eq!((next.redundant, next.outputs), (5, 0));
        assert_eq!(everything(&space), before);
        assert_eq!(segments(&space).unwrap().len(), 1);
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn inputs_are_never_removed_for_a_damaged_output() {
        let space = temp_space();
        for n in 0..5u64 {
            append(&space, 1, &[version(u128::from(n) + 1, 100 + n, "t")]).unwrap();
        }
        let inputs = segments(&space).unwrap();
        let kept: Vec<Vec<u8>> = inputs.iter().map(|p| fs::read(p).unwrap()).collect();
        compact(&space, &now()).unwrap();
        let output = segments(&space).unwrap().remove(0);
        let bytes = fs::read(&output).unwrap();
        fs::write(&output, &bytes[..bytes.len() - 7]).unwrap();
        // The inputs are still there, as if the compactor had been killed.
        for (path, bytes) in inputs.iter().zip(&kept) {
            fs::write(path, bytes).unwrap();
        }
        // Not removed as copies of the damaged output: the damaged output is
        // the copy, and the inputs are compacted again into a whole one.
        let next = compact(&space, &now()).unwrap();
        assert_eq!((next.redundant, next.inputs, next.outputs), (1, 5, 1));
        assert_eq!(everything(&space).len(), 5);
        assert_eq!(segments(&space).unwrap().len(), 1);
        assert_eq!(compact(&space, &now()).unwrap(), Compacted::default());
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn a_reader_finds_what_was_compacted_while_it_read() {
        let space = temp_space();
        for n in 0..8u64 {
            append(&space, 1, &[version(u128::from(n) + 1, 100 + n, "t")]).unwrap();
        }
        let mut seen = Vec::new();
        let compacted = std::cell::Cell::new(false);
        // The first segment the reader reaches sets off a compaction, which
        // removes every segment it listed but has not read yet.
        visit(
            &space,
            &|_| {
                if !compacted.replace(true) {
                    compact(&space, &now()).unwrap();
                }
                false
            },
            &mut |_, read| {
                seen.extend(parse_segment(&read?).0.iter().map(|v| v.id));
                Ok(())
            },
        )
        .unwrap();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen, (1..=8).collect::<Vec<u128>>());
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn a_covers_file_without_its_segment_is_ignored_and_swept() {
        let space = temp_space();
        append(&space, 1, &[version(1, 100, "t")]).unwrap();
        let dir = space.join(LOG_DIR).join(format!("{:016x}", 1));
        fs::write(
            dir.join("00000000000000000001-1-0000.covers"),
            "ghost.seg\n",
        )
        .unwrap();
        assert_eq!(listing(&space).unwrap().len(), 1);
        compact(&space, &now()).unwrap();
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn a_space_without_a_log_is_empty() {
        let space = temp_space();
        assert!(segments(&space).unwrap().is_empty());
        assert!(append(&space, 1, &[]).is_err());
        fs::remove_dir_all(&space).unwrap();
    }
}
