//! Two edits of one record made without knowing of each other
//! (docs/DESIGN.md §15).
//!
//! Each machine appends to its own log, so nothing is ever overwritten, and
//! the newest version of a record wins by its clock. That is right for a
//! correction and silently wrong for two edits made at once: the later one
//! was not written by someone who had seen the earlier. A version says what
//! it was based on; when a version arrives — written here, or taken from
//! another machine — and the record's current version is neither its base
//! nor built on it, the pair is noted. Nothing is lost either way: both
//! versions are in the log, and `quipu restore` makes either current.
//!
//! The check lives here, around the writes, and never in a prompt.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{self, Write};
use std::path::Path;

use crate::index::Index;
use crate::json::{self, Value};
use crate::record::{Version, id_hex, parse_id};
use crate::time;

const NOTES_FILE: &str = "state/two-heads.jsonl";

/// Whether `new` was written without knowledge of `head`, the record's
/// current version, and `head` without knowledge of `new`.
pub fn concurrent(head: &Version, new: &Version) -> bool {
    if head.id != new.id || head.identity() == new.identity() {
        return false;
    }
    // Erasing is no edit: there is nothing to choose between.
    if head.is_mark() || new.is_mark() {
        return false;
    }
    // One of them replaced the other knowingly.
    if new.based_on == Some(head.identity()) || head.based_on == Some(new.identity()) {
        return false;
    }
    // The same text twice is the same fact recorded twice, not two edits.
    if (&head.title, &head.what, head.deleted) == (&new.title, &new.what, new.deleted) {
        return false;
    }
    // One machine's own versions follow one another: an earlier one that
    // arrives late (packs come in any order) is history, not a second head.
    if head.machine == new.machine && new.hlc < head.hlc {
        return false;
    }
    // Nor is one from before the version of its machine the head was built on.
    if head
        .based_on
        .is_some_and(|(hlc, machine)| machine == new.machine && new.hlc < hlc)
    {
        return false;
    }
    match new.based_on {
        // Built on something at least as new as the head: the head is
        // behind it, not beside it.
        Some((base_hlc, _)) if base_hlc >= head.hlc => false,
        // Built on something older than the head: it did not see the head.
        Some(_) => true,
        // No base named. From the same writer that is the old way of
        // writing one after the other; from another machine it is a record
        // both made on their own.
        None => head.machine != new.machine,
    }
}

/// One noted pair: the record and its two versions.
#[derive(Debug, Clone, PartialEq)]
pub struct Pair {
    pub id: u128,
    pub versions: [(u64, u64); 2],
    /// Unix seconds.
    pub noted_at: u64,
}

/// A version of a record: its clock and machine.
type Identity = (u64, u64);

fn identity(value: &Value) -> Option<(u64, u64)> {
    let (hlc, machine) = value.as_str()?.split_once('-')?;
    Some((hlc.parse().ok()?, u64::from_str_radix(machine, 16).ok()?))
}

/// What the notes say of one record.
#[derive(Default)]
struct Notes {
    /// Pairs in the order they were noted, and when.
    pairs: Vec<[Identity; 2]>,
    at: Vec<u64>,
    /// `(earlier, later)`: the later was written with the earlier known,
    /// which [`settle`] found in the log.
    known: HashSet<(Identity, Identity)>,
}

/// The notes by record, and the records in the order they were first noted.
fn read(space_dir: &Path) -> (Vec<u128>, HashMap<u128, Notes>) {
    let (mut order, mut notes) = (Vec::new(), HashMap::<u128, Notes>::new());
    let text = fs::read_to_string(space_dir.join(NOTES_FILE)).unwrap_or_default();
    for line in text.lines() {
        let read = || {
            let v = json::parse(line).ok()?;
            let id = parse_id(v.str_at("id")?)?;
            let versions = [identity(v.get("a")?)?, identity(v.get("b")?)?];
            let at = time::parse_iso_utc(v.str_at("at")?)?;
            Some((id, versions, at, v.get("known").is_some()))
        };
        let Some((id, versions, at, known)) = read() else {
            continue;
        };
        let of_record = notes.entry(id).or_insert_with(|| {
            order.push(id);
            Notes::default()
        });
        if known {
            of_record.known.insert(versions.into());
        } else {
            of_record.pairs.push(versions);
            of_record.at.push(at);
        }
    }
    (order, notes)
}

/// Adds lines to the notes: `(record, versions, known)`.
fn append(space_dir: &Path, lines: &[(u128, [Identity; 2], bool)], now: u64) -> io::Result<()> {
    if lines.is_empty() {
        return Ok(());
    }
    let name = |(hlc, machine): Identity| Value::Str(format!("{hlc}-{machine:016x}"));
    let mut text = String::new();
    for &(id, [a, b], known) in lines {
        let mut members = vec![
            ("at".to_string(), Value::Str(time::iso_utc(now))),
            ("id".to_string(), Value::Str(id_hex(id))),
            ("a".to_string(), name(a)),
            ("b".to_string(), name(b)),
        ];
        if known {
            members.push(("known".to_string(), Value::Bool(true)));
        }
        text.push_str(&json::to_string(&Value::Obj(members)));
        text.push('\n');
    }
    let path = space_dir.join(NOTES_FILE);
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    // One short append; lines from two processes do not mix.
    fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?
        .write_all(text.as_bytes())
}

/// Whether both versions are the work of one machine that is not `own`:
/// whatever they are, they are no edits on two machines. 0.2.0 noted such a
/// pair whenever a version arrived after a later one of the same writer, and
/// its notes stay. Two drains of one machine that raced are that machine's
/// to report: a drain asks before it appends.
fn one_other(versions: &[(u64, u64); 2], own: u64) -> bool {
    versions[0].1 == versions[1].1 && versions[0].1 != own
}

/// Whether the writer of a version based on `base` had `other` before it:
/// following the bases back, one is `other`, or a later one by its writer.
/// `base_of` gives the base of a version in the log, `None` for a version
/// that is not there; what cannot be followed was not seen.
fn saw(
    base: Option<Identity>,
    other: Identity,
    base_of: &dyn Fn(Identity) -> Option<Option<Identity>>,
) -> bool {
    let mut next = base;
    while let Some(base) = next {
        if base.1 == other.1 && base.0 >= other.0 {
            return true;
        }
        next = match base_of(base) {
            // A version is later than its base; anything else is no chain.
            Some(Some(earlier)) if earlier.0 < base.0 => Some(earlier),
            _ => None,
        };
    }
    false
}

/// The versions of other machines that `from`, an earlier version by the
/// writer of `new`, was noted beside, and that are not `known` to the writer
/// of `new` either. Without them a second version from over there would
/// settle the pair.
fn still_beside(
    pairs: &[[Identity; 2]],
    from: Identity,
    new: &Version,
    known: &dyn Fn(Identity) -> bool,
) -> Vec<Identity> {
    let mut looked = vec![from];
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(&from) = looked.get(at) {
        at += 1;
        for pair in pairs {
            let other = match *pair {
                [a, b] if a == from => b,
                [a, b] if b == from => a,
                _ => continue,
            };
            if other.1 == new.machine {
                // Another of that writer's own: what was it beside?
                if other.0 < from.0 && !looked.contains(&other) {
                    looked.push(other);
                }
            } else if !out.contains(&other) && !known(other) {
                out.push(other);
            }
        }
    }
    out
}

/// What `new` is to be noted beside when it meets `head`. `pairs` are those
/// noted for the record so far; `own` is this machine, if known.
fn beside(
    head: &Version,
    new: &Version,
    own: Option<u64>,
    pairs: &dyn Fn() -> Vec<[Identity; 2]>,
) -> Vec<Identity> {
    if !concurrent(head, new) {
        return Vec::new();
    }
    let met = head.identity();
    // Without the config a pair is noted rather than lost.
    if own.is_some_and(|own| one_other(&[met, new.identity()], own)) {
        // Only the base itself is asked here: what is between may be in a
        // pack that has not come yet.
        return still_beside(&pairs(), met, new, &|other| {
            saw(new.based_on, other, &|_| None)
        });
    }
    vec![met]
}

/// The pair to show for a record whose current version is `head`, if one of
/// `pairs`, those noted for it, still stands: the other version is not
/// `known` to the writer of the current one.
fn standing(
    pairs: &[[Identity; 2]],
    head: &Version,
    own: u64,
    known: &dyn Fn(Identity) -> bool,
) -> Option<[Identity; 2]> {
    let current = head.identity();
    for pair in pairs.iter().filter(|p| p.contains(&current)) {
        let other = if pair[0] == current { pair[1] } else { pair[0] };
        if one_other(pair, own) {
            // Noted by a version of this program that did not know better.
            if let Some(&found) = still_beside(pairs, other, head, known).first() {
                return Some([found, current]);
            }
        } else if !known(other) {
            return Some(*pair);
        }
    }
    None
}

/// [`standing`], as far as the notes alone tell.
fn standing_by_notes(notes: &Notes, head: &Version, own: u64) -> Option<[Identity; 2]> {
    standing(&notes.pairs, head, own, &|other| {
        notes.known.contains(&(other, head.identity())) || saw(head.based_on, other, &|_| None)
    })
}

/// The versions noted beside `head` that its writer did know, as the log
/// tells and the notes do not yet.
fn found_known(
    notes: &Notes,
    head: &Version,
    own: u64,
    base_of: &dyn Fn(Identity) -> Option<Option<Identity>>,
) -> HashSet<Identity> {
    let found = std::cell::RefCell::new(HashSet::new());
    standing(&notes.pairs, head, own, &|other| {
        let known = saw(head.based_on, other, base_of);
        if known && !notes.known.contains(&(other, head.identity())) {
            found.borrow_mut().insert(other);
        }
        known
    });
    found.into_inner()
}

/// Looks at versions about to enter the log and notes every one that meets
/// a current version it may not have known of. Says of which records;
/// [`settle`] and [`open`] say which of them stand. Call it before the
/// versions are written.
pub fn note(
    space_dir: &Path,
    index: &Index,
    incoming: &[Version],
    now: u64,
) -> io::Result<Vec<u128>> {
    // Both read only when needed.
    let own = std::cell::LazyCell::new(|| {
        crate::space::read_config(space_dir)
            .ok()
            .map(|c| c.machine_id)
    });
    let notes = std::cell::LazyCell::new(|| read(space_dir).1);
    let mut lines = Vec::new();
    for new in incoming {
        let Some(head) = index.by_prefix(&id_hex(new.id))? else {
            continue;
        };
        if !concurrent(&head, new) {
            continue;
        }
        let pairs = || notes.get(&new.id).map_or(Vec::new(), |n| n.pairs.clone());
        for other in beside(&head, new, *own, &pairs) {
            lines.push((new.id, [other, new.identity()], false));
        }
    }
    append(space_dir, &lines, now)?;
    Ok(lines.iter().map(|line| line.0).collect())
}

/// Follows the bases of the pairs that stand through the log, and writes
/// down which of them were no blind edits, so that [`open`] need not read
/// the log. For the end of a sync cycle: what came last can be the step that
/// was missing.
pub fn settle(space_dir: &Path, index: &Index, now: u64) -> io::Result<()> {
    let open = open(space_dir, index)?;
    if open.is_empty() {
        return Ok(());
    }
    let own = crate::space::read_config(space_dir)?.machine_id;
    let notes = read(space_dir).1;
    let bases = crate::log::bases(space_dir, &open.iter().map(|p| p.id).collect())?;
    let mut lines = Vec::new();
    for pair in &open {
        let Some(head) = index.by_prefix(&id_hex(pair.id))? else {
            continue;
        };
        let base_of = |v| bases.get(&(head.id, v)).copied();
        for other in found_known(&notes[&pair.id], &head, own, &base_of) {
            lines.push((pair.id, [other, head.identity()], true));
        }
    }
    append(space_dir, &lines, now)
}

/// The pairs that are still unsettled: the record's current version is one
/// of the two, and is not known to go back to the other. A later version
/// written by someone who saw the outcome — a drain, `quipu restore`, an
/// edit — settles a pair by being there.
pub fn open(space_dir: &Path, index: &Index) -> io::Result<Vec<Pair>> {
    let (order, notes) = read(space_dir);
    if order.is_empty() {
        return Ok(Vec::new());
    }
    let own = crate::space::read_config(space_dir)?.machine_id;
    let mut out = Vec::new();
    for id in order {
        let Some(head) = index.by_prefix(&id_hex(id))? else {
            continue;
        };
        let (current, notes) = (head.identity(), &notes[&id]);
        let Some(versions) = standing_by_notes(notes, &head, own) else {
            continue;
        };
        let first = notes.pairs.iter().position(|p| p.contains(&current));
        out.push(Pair {
            id,
            versions,
            noted_at: first.map_or(0, |i| notes.at[i]),
        });
    }
    Ok(out)
}

/// Makes an earlier version of a record current again: a new version with
/// that content, written by this machine, that names the present version as
/// its base. Nothing is removed; the versions it passes over stay in the
/// history. `hlc` names the version to bring back; `None` is the one before
/// the present one, or that one itself when it is the only one and another
/// record has taken its place. A record that was replaced replaces what
/// stands in its place, or it would stay hidden.
pub fn restore(space_dir: &Path, id: u128, hlc: Option<u64>) -> Result<Version, String> {
    let io_text = |e: io::Error| e.to_string();
    let machine = crate::space::read_config(space_dir)
        .map_err(io_text)?
        .machine_id;
    if machine == 0 {
        return Err("the space's config has no machine_id".into());
    }
    let index = Index::open(space_dir).map_err(io_text)?;
    let head = index
        .by_prefix(&id_hex(id))
        .map_err(io_text)?
        .ok_or("no such record")?;
    let replaced = index.superseded().map_err(io_text)?.contains_key(&id);
    let history = crate::log::history(space_dir, id).map_err(io_text)?;
    let wanted = match hlc {
        Some(hlc) => {
            let mut found = history.iter().filter(|v| v.hlc == hlc);
            match (found.next(), found.next()) {
                (Some(version), None) => version,
                (None, _) => return Err(format!("the record has no version {hlc}")),
                _ => return Err(format!("two machines wrote a version {hlc}; name another")),
            }
        }
        None => history
            .iter()
            .find(|v| v.identity() != head.identity())
            .or(history.first().filter(|_| replaced))
            .ok_or("the record has only one version")?,
    };
    if replaced && wanted.temporary() {
        return Err("this record was temporary and something replaced it: restored, it would hide what holds now. Forget the record that replaced it, and this one stands again".into());
    }
    if wanted.identity() == head.identity() && !replaced {
        return Err("that version is the current one".into());
    }
    let mut supersedes = wanted.supersedes.clone();
    if replaced {
        supersedes.extend(index.successors(id).map_err(io_text)?);
        supersedes.sort_unstable();
        supersedes.dedup();
    }
    let restored = Version {
        supersedes,
        hlc: index.next_hlc(time::now_ms(), Some(head.identity())),
        machine,
        based_on: Some(head.identity()),
        ..wanted.clone()
    };
    crate::log::append(space_dir, machine, std::slice::from_ref(&restored)).map_err(io_text)?;
    Ok(restored)
}

/// Takes a record out of every answer: a new version that is a tombstone,
/// written by this machine on top of the present one, so the other machines
/// drop it too after their next sync. The versions before it stay in the
/// history, and `restore` brings the record back.
pub fn forget(space_dir: &Path, id: u128) -> Result<Version, String> {
    let io_text = |e: io::Error| e.to_string();
    let machine = crate::space::read_config(space_dir)
        .map_err(io_text)?
        .machine_id;
    if machine == 0 {
        return Err("the space's config has no machine_id".into());
    }
    let index = Index::open(space_dir).map_err(io_text)?;
    let head = index
        .by_prefix(&id_hex(id))
        .map_err(io_text)?
        .ok_or("no such record")?;
    if head.deleted {
        return Err("that record is already forgotten".into());
    }
    let tomb = Version {
        hlc: index.next_hlc(time::now_ms(), Some(head.identity())),
        machine,
        based_on: Some(head.identity()),
        deleted: true,
        ..head
    };
    crate::log::append(space_dir, machine, std::slice::from_ref(&tomb)).map_err(io_text)?;
    Ok(tomb)
}

/// Puts a session's records that have no project, or one that exists on
/// this machine only, into `project`: a new
/// version of each, written by this machine, which the other machines take
/// at their next sync. For records written before the folder had a remote.
/// Records already in a project, and forgotten ones, are left as they are.
pub fn move_session(
    space_dir: &Path,
    session: &str,
    project: &str,
) -> Result<Vec<Version>, String> {
    let io_text = |e: io::Error| e.to_string();
    let machine = crate::space::read_config(space_dir)
        .map_err(io_text)?
        .machine_id;
    if machine == 0 {
        return Err("the space's config has no machine_id".into());
    }
    let index = Index::open(space_dir).map_err(io_text)?;
    let heads: Vec<Version> = index
        .by_session(session)
        .map_err(io_text)?
        .into_iter()
        .filter(|head| {
            (head.project.is_empty() || head.project.starts_with(crate::project::LOCAL))
                && !head.deleted
        })
        .collect();
    // Moving them makes them leave this machine: not a second repository's
    // along with the one that was meant.
    let mut locals: Vec<&str> = heads
        .iter()
        .map(|head| head.project.as_str())
        .filter(|project| !project.is_empty())
        .collect();
    locals.sort_unstable();
    locals.dedup();
    if locals.len() > 1 {
        return Err(format!(
            "that session worked in several repositories without a remote ({}); name the records to move, as #id",
            locals.join(", ")
        ));
    }
    let mut hlc = index.next_hlc(time::now_ms(), None);
    let moved: Vec<Version> = heads
        .into_iter()
        .map(|head| {
            hlc = (hlc + 1).max(head.hlc + 1);
            Version {
                hlc,
                machine,
                based_on: Some(head.identity()),
                project: project.to_string(),
                ..head
            }
        })
        .collect();
    if !moved.is_empty() {
        crate::log::append(space_dir, machine, &moved).map_err(io_text)?;
    }
    Ok(moved)
}

/// Puts one record into `project`, whatever project it was in: for a record
/// filed under the repository a session started in while the work was in
/// another one. A new version, as for [`move_session`].
pub fn move_record(space_dir: &Path, id: &str, project: &str) -> Result<Version, String> {
    let io_text = |e: io::Error| e.to_string();
    let machine = crate::space::read_config(space_dir)
        .map_err(io_text)?
        .machine_id;
    if machine == 0 {
        return Err("the space's config has no machine_id".into());
    }
    let index = Index::open(space_dir).map_err(io_text)?;
    let head = index
        .by_prefix(id.trim_start_matches('#'))
        .map_err(io_text)?
        .ok_or_else(|| format!("no single record matches \"{id}\""))?;
    if head.deleted {
        return Err("that record is forgotten".into());
    }
    if head.project == project {
        return Err(format!(
            "#{} is already in {project}",
            crate::record::short_id(head.id)
        ));
    }
    let moved = Version {
        hlc: index.next_hlc(time::now_ms(), Some(head.identity())),
        machine,
        based_on: Some(head.identity()),
        project: project.to_string(),
        ..head
    };
    crate::log::append(space_dir, machine, std::slice::from_ref(&moved)).map_err(io_text)?;
    Ok(moved)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(hlc: u64, machine: u64, title: &str, based_on: Option<(u64, u64)>) -> Version {
        Version {
            id: 1,
            hlc,
            machine,
            title: title.into(),
            what: title.into(),
            based_on,
            ..Version::default()
        }
    }

    #[test]
    fn a_replaced_record_that_is_restored_stands_again() {
        let base = crate::newfile::scratch("heads-restore");
        let space = crate::space::init_in(&base, "personal").unwrap();
        let record = |id: u128, title: &str, supersedes: Vec<u128>| Version {
            id,
            supersedes,
            ..version(id as u64, 1, title, None)
        };
        let records = [
            record(1, "storage is postgres", vec![]),
            record(2, "storage is sqlite", vec![1]),
            record(3, "storage is files", vec![2]),
        ];
        crate::log::append(&space, 1, &records).unwrap();
        restore(&space, 1, None).unwrap();
        let replaced = Index::open(&space).unwrap().superseded().unwrap();
        assert!(!replaced.contains_key(&1), "{replaced:?}");
        assert_eq!((replaced[&2], replaced[&3]), (1, 1));
        assert!(restore(&space, 1, None).is_ok(), "the version before");
    }

    #[test]
    fn a_temporary_record_that_is_over_is_not_restored() {
        let base = crate::newfile::scratch("heads-temporary");
        let space = crate::space::init_in(&base, "personal").unwrap();
        let stand_in = Version {
            ends_when: "the registry answers".into(),
            ..version(1, 1, "packages come from the mirror", None)
        };
        let closer = Version {
            id: 2,
            supersedes: vec![1],
            ..version(2, 1, "packages come from the registry", None)
        };
        crate::log::append(&space, 1, &[Version { id: 1, ..stand_in }, closer]).unwrap();
        assert!(restore(&space, 1, None).is_err());
        forget(&space, 2).unwrap();
        let index = Index::open(&space).unwrap();
        assert!(!index.superseded().unwrap().contains_key(&1));
        // Taken away by hand, with nothing in its place, it can come back.
        forget(&space, 1).unwrap();
        assert!(restore(&space, 1, None).unwrap().temporary());
    }

    #[test]
    fn a_correction_is_not_two_edits_and_two_blind_edits_are() {
        let first = version(100, 1, "port 5432", None);
        // The other machine saw it and corrected it.
        let correction = version(200, 2, "port 6432", Some((100, 1)));
        assert!(!concurrent(&first, &correction));
        // Arriving late, the first version meets the correction built on it.
        assert!(!concurrent(&correction, &first));

        // Two machines each corrected the first version on their own.
        let here = version(200, 1, "port 6432", Some((100, 1)));
        let there = version(210, 2, "port 7432", Some((100, 1)));
        assert!(concurrent(&here, &there));
        assert!(concurrent(&there, &here));

        // Built on something newer than what is here: this machine is
        // behind, not in disagreement.
        let ahead = version(400, 2, "port 9000", Some((300, 2)));
        assert!(!concurrent(&here, &ahead));

        // The same record made on two machines that never met.
        let other_first = version(120, 2, "port 5433", None);
        assert!(concurrent(&first, &other_first));
        // One writer, one after the other, before bases were recorded.
        assert!(!concurrent(&first, &version(130, 1, "port 5434", None)));
        // The same fact twice is not a disagreement.
        assert!(!concurrent(&first, &version(125, 2, "port 5432", None)));
        // Another record altogether.
        let mut other = version(500, 2, "x", None);
        other.id = 2;
        assert!(!concurrent(&first, &other));
    }

    #[test]
    fn a_pair_is_carried_over_unless_the_new_version_saw_the_other_one() {
        let new = |based_on| version(130, 1, "x", based_on);
        let pairs = [[(110, 2), (120, 1)]];
        let beside = |based_on| {
            let known = |other| saw(based_on, other, &|_| None);
            still_beside(&pairs, (120, 1), &new(based_on), &known)
        };
        assert_eq!(beside(None), [(110, 2)]);
        assert_eq!(beside(Some((100, 1))), [(110, 2)]);
        // A base later than the other version, but the writer's own.
        assert_eq!(beside(Some((115, 1))), [(110, 2)]);
        assert_eq!(beside(Some((110, 2))), []);
        assert_eq!(beside(Some((112, 2))), []);
        // That base goes back to the other version, and the log knows it.
        let log = |v| (v == (115, 1)).then_some(Some((112, 2)));
        assert!(saw(Some((115, 1)), (110, 2), &log));
        // Bases that lead nowhere or in a circle end.
        assert!(!saw(Some((9, 1)), (1, 2), &|v| Some(Some(v))));
        assert!(!saw(Some((9, 1)), (1, 2), &|v| Some(Some((17 - v.0, 1)))));
        // Every version it was beside is carried over, not the first alone.
        let two = [[(110, 2), (120, 1)], [(111, 3), (120, 1)]];
        let none = |_| false;
        assert_eq!(
            still_beside(&two, (120, 1), &new(None), &none),
            [(110, 2), (111, 3)]
        );
        // Many notes about one writer's versions end quickly.
        let mut many: Vec<[Identity; 2]> = Vec::new();
        for a in 0..60 {
            many.extend((0..a).map(|b| [(b, 1), (a, 1)]));
        }
        assert_eq!(still_beside(&many, (59, 1), &new(None), &none), []);
        many.push([(5, 2), (0, 1)]);
        assert_eq!(still_beside(&many, (59, 1), &new(None), &none), [(5, 2)]);
    }

    #[test]
    fn what_one_version_knew_settles_nothing_for_the_next() {
        let notes = Notes {
            pairs: vec![[(100, 1), (120, 2)], [(100, 1), (130, 3)]],
            at: vec![0, 0],
            known: HashSet::from([((100, 1), (120, 2))]),
        };
        let shown = |head: &Version| standing_by_notes(&notes, head, 9);
        assert_eq!(shown(&version(120, 2, "x", Some((110, 2)))), None);
        // Another machine's version that did not know the first one.
        let blind = version(130, 3, "y", Some((90, 3)));
        assert_eq!(shown(&blind), Some([(100, 1), (130, 3)]));
        // One written on it knew it, before any cycle settles the pair.
        assert_eq!(shown(&version(130, 3, "y", Some((100, 1)))), None);
    }

    /// One record on a few machines: every way they can write it, each on
    /// what it has, and take each other's versions, in any order and any
    /// grouping into packs. It runs [`beside`] and [`standing`], the
    /// functions [`note`], [`settle`] and [`open`] are made of.
    mod every_history {
        use super::*;

        #[derive(Clone, PartialEq, Eq, Hash, Default)]
        struct Machine {
            /// The versions in its log, a bit for each.
            log: u16,
            pairs: Vec<[Identity; 2]>,
            known: Vec<(Identity, Identity)>,
        }

        #[derive(Clone, PartialEq, Eq, Hash)]
        struct State {
            /// Every version written: identity, base, and the ones its
            /// writer had or that those were made from.
            versions: Vec<(Identity, Option<Identity>, u16)>,
            machines: Vec<Machine>,
        }

        impl State {
            fn version(&self, i: usize) -> Version {
                let ((hlc, machine), based_on, _) = self.versions[i];
                super::version(hlc, machine, &format!("{hlc}-{machine}"), based_on)
            }

            fn head(&self, log: u16) -> Option<usize> {
                (0..self.versions.len())
                    .filter(|i| log >> i & 1 == 1)
                    .max_by_key(|&i| self.versions[i].0)
            }

            /// Written by two machines, neither knowing of the other's.
            fn blind(&self, a: usize, b: usize) -> bool {
                let (x, y) = (&self.versions[a], &self.versions[b]);
                x.0.1 != y.0.1 && x.2 >> b & 1 == 0 && y.2 >> a & 1 == 0
            }

            fn arrive(&mut self, machine: usize, incoming: &[usize]) {
                let own = machine as u64;
                if let Some(head) = self.head(self.machines[machine].log) {
                    let head = self.version(head);
                    // All of a pack is asked before any of it is noted.
                    let before = self.machines[machine].pairs.clone();
                    for &i in incoming {
                        let new = self.version(i);
                        for other in beside(&head, &new, Some(own), &|| before.clone()) {
                            self.machines[machine].pairs.push([other, new.identity()]);
                        }
                    }
                }
                for i in incoming {
                    self.machines[machine].log |= 1 << i;
                }
            }

            fn notes(&self, machine: usize) -> Notes {
                let m = &self.machines[machine];
                Notes {
                    pairs: m.pairs.clone(),
                    at: Vec::new(),
                    known: m.known.iter().copied().collect(),
                }
            }

            /// The end of a sync cycle.
            fn settle(&mut self, machine: usize) {
                let log = self.machines[machine].log;
                let Some(head) = self.head(log).map(|i| self.version(i)) else {
                    return;
                };
                let base_of = |v| {
                    let held = |i: &usize| log >> i & 1 == 1;
                    let mut found = (0..self.versions.len()).filter(held);
                    let at = found.find(|&i| self.versions[i].0 == v)?;
                    Some(self.versions[at].1)
                };
                let found = found_known(&self.notes(machine), &head, machine as u64, &base_of);
                let known = &mut self.machines[machine].known;
                known.extend(found.into_iter().map(|other| (other, head.identity())));
                // In one order, so that equal states are met as equal.
                known.sort_unstable();
            }

            fn shown(&self, machine: usize) -> Option<[Identity; 2]> {
                let head = self.version(self.head(self.machines[machine].log)?);
                standing_by_notes(&self.notes(machine), &head, machine as u64)
            }
        }

        struct Search {
            most: usize,
            seen: HashSet<State>,
            settled: usize,
            told: Vec<String>,
        }

        impl Search {
            /// All machines hold every version: what do they say?
            fn check(&mut self, state: &State) {
                let all = (1u16 << state.versions.len()) - 1;
                let Some(head) = state.head(all) else { return };
                if state.machines.iter().any(|m| m.log != all) {
                    return;
                }
                self.settled += 1;
                let shown: Vec<_> = (0..state.machines.len())
                    .filter_map(|m| state.shown(m))
                    .collect();
                let versions = 0..state.versions.len();
                let conflict = versions.clone().any(|a| (0..a).any(|b| state.blind(a, b)));
                assert!(
                    conflict || shown.is_empty(),
                    "no two edits were blind, and {shown:?} is shown: {}",
                    self.told.join("; ")
                );
                assert!(
                    !shown.is_empty() || !versions.clone().any(|v| state.blind(v, head)),
                    "no machine tells of two edits: {}",
                    self.told.join("; ")
                );
            }

            fn step(&mut self, next: State, told: String) {
                if !self.seen.contains(&next) {
                    self.seen.insert(next.clone());
                    self.told.push(told);
                    self.walk(&next);
                    self.told.pop();
                }
            }

            fn walk(&mut self, state: &State) {
                self.check(state);
                for machine in 0..state.machines.len() {
                    let log = state.machines[machine].log;
                    if state.versions.len() < self.most {
                        self.write(state, machine, log);
                    }
                    for from in (0..state.machines.len()).filter(|&m| m != machine) {
                        let missing: Vec<usize> = (0..state.versions.len())
                            .filter(|&i| state.versions[i].0.1 == from as u64 && log >> i & 1 == 0)
                            .collect();
                        for pack in 1u32..1 << missing.len() {
                            let taken: Vec<usize> = (0..missing.len())
                                .filter(|k| pack >> k & 1 == 1)
                                .map(|k| missing[k])
                                .collect();
                            let mut next = state.clone();
                            next.arrive(machine, &taken);
                            next.settle(machine);
                            let names: Vec<Identity> =
                                taken.iter().map(|&i| state.versions[i].0).collect();
                            self.step(next, format!("{machine} takes {names:?}"));
                        }
                    }
                }
            }

            fn write(&mut self, state: &State, machine: usize, log: u16) {
                let held = |i: &usize| log >> i & 1 == 1;
                let all = 0..state.versions.len();
                let base = state.head(log).map(|i| state.versions[i].0);
                let known = all
                    .clone()
                    .filter(held)
                    .fold(log, |known, i| known | state.versions[i].2);
                // Its clock is behind the others', or ahead of them all.
                let mine = all
                    .clone()
                    .filter(held)
                    .map(|i| state.versions[i].0.0)
                    .max();
                let last = all.map(|i| state.versions[i].0.0).max();
                let mut clocks = vec![mine.unwrap_or(0) + 1, last.unwrap_or(0) + 1];
                clocks.dedup();
                for hlc in clocks {
                    let mut next = state.clone();
                    next.versions.push(((hlc, machine as u64), base, known));
                    next.arrive(machine, &[state.versions.len()]);
                    self.step(next, format!("{machine} writes {hlc} on {base:?}"));
                }
            }
        }

        /// How many histories ended with every machine holding everything.
        fn histories(machines: usize, versions: usize) -> usize {
            let mut search = Search {
                most: versions,
                seen: HashSet::new(),
                settled: 0,
                told: Vec::new(),
            };
            search.walk(&State {
                versions: Vec::new(),
                machines: vec![Machine::default(); machines],
            });
            search.settled
        }

        #[test]
        fn every_small_history_tells_of_two_edits_and_only_then() {
            assert!(histories(2, 4) > 500);
            assert!(histories(3, 3) > 1_000);
        }

        /// About a million states: by hand and in CI, with `--release`.
        #[test]
        #[ignore = "slow without --release"]
        fn every_larger_history_tells_of_two_edits_and_only_then() {
            std::thread::scope(|s| {
                s.spawn(|| assert!(histories(2, 6) > 50_000));
                s.spawn(|| assert!(histories(3, 4) > 40_000));
            });
        }
    }
}
