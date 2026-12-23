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

fn identity(value: &Value) -> Option<(u64, u64)> {
    let (hlc, machine) = value.as_str()?.split_once('-')?;
    Some((hlc.parse().ok()?, u64::from_str_radix(machine, 16).ok()?))
}

fn read(space_dir: &Path) -> Vec<Pair> {
    fs::read_to_string(space_dir.join(NOTES_FILE))
        .unwrap_or_default()
        .lines()
        .filter_map(|line| {
            let v = json::parse(line).ok()?;
            Some(Pair {
                id: parse_id(v.str_at("id")?)?,
                versions: [identity(v.get("a")?)?, identity(v.get("b")?)?],
                noted_at: time::parse_iso_utc(v.str_at("at")?)?,
            })
        })
        .collect()
}

/// Whether both versions are the work of one machine that is not `own`:
/// whatever they are, they are no edits on two machines. 0.2.0 noted such a
/// pair whenever a version arrived after a later one of the same writer, and
/// its notes stay. Two drains of one machine that raced are that machine's
/// to report: a drain asks before it appends.
fn one_other(versions: &[(u64, u64); 2], own: u64) -> bool {
    versions[0].1 == versions[1].1 && versions[0].1 != own
}

/// The version of another machine that `from`, an earlier version by the
/// writer of `new`, was noted beside, and that `new` did not see either.
/// Without it a second version from over there would settle the pair.
fn still_beside(pairs: &[Pair], from: (u64, u64), new: &Version) -> Option<(u64, u64)> {
    let mut looked = vec![from];
    let mut at = 0;
    while let Some(&from) = looked.get(at) {
        at += 1;
        for pair in pairs.iter().filter(|p| p.id == new.id) {
            let other = match pair.versions {
                [a, b] if a == from => b,
                [a, b] if b == from => a,
                _ => continue,
            };
            if other.1 == new.machine {
                // Another of that writer's own: what was it beside?
                if other.0 < from.0 && !looked.contains(&other) {
                    looked.push(other);
                }
            } else if !new
                .based_on
                .is_some_and(|(hlc, machine)| machine == other.1 && hlc >= other.0)
            {
                // Only a base by `other`'s writer shows that it was seen; a
                // late one of its own does not.
                return Some(other);
            }
        }
    }
    None
}

/// Looks at versions about to enter the log and notes every one that meets
/// a current version it did not know of. Says how many were noted. Call it
/// before the versions are written.
pub fn note(space_dir: &Path, index: &Index, incoming: &[Version], now: u64) -> io::Result<usize> {
    let mut lines = String::new();
    let mut noted = 0;
    // Read when needed; without it a pair is noted rather than lost.
    let own = std::cell::LazyCell::new(|| {
        crate::space::read_config(space_dir)
            .ok()
            .map(|c| c.machine_id)
    });
    let mut pairs: Option<Vec<Pair>> = None;
    for new in incoming {
        let Some(head) = index.by_prefix(&id_hex(new.id))? else {
            continue;
        };
        if !concurrent(&head, new) {
            continue;
        }
        let mut beside = head.identity();
        if own.is_some_and(|own| one_other(&[beside, new.identity()], own)) {
            match still_beside(pairs.get_or_insert_with(|| read(space_dir)), beside, new) {
                Some(other) => beside = other,
                None => continue,
            }
        }
        let name = |(hlc, machine): (u64, u64)| Value::Str(format!("{hlc}-{machine:016x}"));
        lines.push_str(&json::to_string(&Value::Obj(vec![
            ("at".to_string(), Value::Str(time::iso_utc(now))),
            ("id".to_string(), Value::Str(id_hex(new.id))),
            ("a".to_string(), name(beside)),
            ("b".to_string(), name(new.identity())),
        ])));
        lines.push('\n');
        noted += 1;
    }
    if noted > 0 {
        let path = space_dir.join(NOTES_FILE);
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        // One short append; lines from two processes do not mix.
        fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)?
            .write_all(lines.as_bytes())?;
    }
    Ok(noted)
}

/// The pairs that are still unsettled: the record's current version is one
/// of the two. A later version written by someone who saw the outcome — a
/// drain, `quipu restore`, an edit — settles a pair by being there.
pub fn open(space_dir: &Path, index: &Index) -> io::Result<Vec<Pair>> {
    let mut out: Vec<Pair> = Vec::new();
    let pairs = read(space_dir);
    if pairs.is_empty() {
        return Ok(out);
    }
    let own = crate::space::read_config(space_dir)?.machine_id;
    for pair in &pairs {
        let Some(head) = index.by_prefix(&id_hex(pair.id))? else {
            continue;
        };
        let current = head.identity();
        if !pair.versions.contains(&current) || out.iter().any(|p| p.id == pair.id) {
            continue;
        }
        let mut pair = pair.clone();
        // Noted by a version of this program that did not know better.
        if one_other(&pair.versions, own) {
            let [a, b] = pair.versions;
            let before = if a == current { b } else { a };
            match still_beside(&pairs, before, &head) {
                Some(other) => pair.versions = [other, current],
                None => continue,
            }
        }
        out.push(pair);
    }
    Ok(out)
}

/// Makes an earlier version of a record current again: a new version with
/// that content, written by this machine, that names the present version as
/// its base. Nothing is removed; the versions it passes over stay in the
/// history. `hlc` names the version to bring back; `None` is the one before
/// the present one.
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
            .ok_or("the record has only one version")?,
    };
    if wanted.identity() == head.identity() {
        return Err("that version is the current one".into());
    }
    let restored = Version {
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
        let pair = |a: (u64, u64), b: (u64, u64)| Pair {
            id: 1,
            versions: [a, b],
            noted_at: 0,
        };
        let new = |based_on| version(130, 1, "x", based_on);
        let pairs = [pair((110, 2), (120, 1))];
        let beside = |based_on| still_beside(&pairs, (120, 1), &new(based_on));
        assert_eq!(beside(None), Some((110, 2)));
        assert_eq!(beside(Some((100, 1))), Some((110, 2)));
        // A base later than the other version, but the writer's own.
        assert_eq!(beside(Some((115, 1))), Some((110, 2)));
        assert_eq!(beside(Some((110, 2))), None);
        assert_eq!(beside(Some((112, 2))), None);
        // Many notes about one writer's versions end quickly.
        let mut many: Vec<Pair> = Vec::new();
        for a in 0..60 {
            many.extend((0..a).map(|b| pair((b, 1), (a, 1))));
        }
        assert_eq!(still_beside(&many, (59, 1), &new(None)), None);
        many.push(pair((5, 2), (0, 1)));
        assert_eq!(still_beside(&many, (59, 1), &new(None)), Some((5, 2)));
    }
}
