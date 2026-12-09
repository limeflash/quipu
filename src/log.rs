//! The record log: the source of truth (docs/DESIGN.md §4.1).
//!
//! `log/<machine>/<hlc>-<pid>-<rand>.seg`. A writer puts all of its versions
//! into one new file, flushes it, and renames it into place. A segment never
//! changes after that. Nothing is shared between writers, so there is no
//! lock, and a reader sees a segment whole or not at all.
//!
//! Inside a segment every version is framed as `<length> <checksum>\n<json>\n`.
//! A frame that does not check out ends the reading of that segment and is
//! reported, never guessed at.

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::json;
use crate::newfile;
use crate::record::{Version, fnv64};

const LOG_DIR: &str = "log";
const MAGIC: &str = "quipu-log 1\n";
const EXT: &str = "seg";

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
    let first = versions
        .first()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "empty segment"))?;
    let dir = space_dir.join(LOG_DIR).join(format!("{machine:016x}"));
    fs::create_dir_all(&dir)?;

    let body = encode(versions);

    let path = newfile::create(&dir, &newfile::stem(u128::from(first.hlc)), EXT, |tmp| {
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

/// The segments this machine wrote itself, oldest name first.
pub fn own_segments(space_dir: &Path, machine: u64) -> io::Result<Vec<PathBuf>> {
    let dir = space_dir.join(LOG_DIR).join(format!("{machine:016x}"));
    let mut out: Vec<PathBuf> = match fs::read_dir(&dir) {
        Ok(entries) => entries
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == EXT))
            .collect(),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e),
    };
    out.sort();
    Ok(out)
}

/// Puts versions that another machine wrote into the log under that
/// machine and the given name. Writing the same name again changes
/// nothing, so a pack received twice is one segment. Says whether the
/// segment is new.
pub fn adopt(space_dir: &Path, machine: u64, name: &str, versions: &[Version]) -> io::Result<bool> {
    let dir = space_dir.join(LOG_DIR).join(format!("{machine:016x}"));
    if dir.join(format!("{name}.{EXT}")).exists() {
        return Ok(false);
    }
    fs::create_dir_all(&dir)?;
    let body = encode(versions);
    newfile::create(&dir, name, EXT, |tmp| {
        let mut file = File::create_new(tmp)?;
        file.write_all(body.as_bytes())?;
        file.sync_all()
    })?;
    sync_dir(&dir)?;
    Ok(true)
}

/// Every version of one record that the log holds, newest first.
/// It reads the whole log; only segments that name the record are parsed.
pub fn history(space_dir: &Path, id: u128) -> io::Result<Vec<Version>> {
    let needle = crate::record::id_hex(id);
    let mut out: Vec<Version> = Vec::new();
    for path in segments(space_dir)? {
        let bytes = fs::read(&path)?;
        if !bytes
            .windows(needle.len())
            .any(|window| window == needle.as_bytes())
        {
            continue;
        }
        for version in parse_segment(&bytes).0 {
            // A version sent again by a sync cycle that was cut short is
            // in two segments and is one version.
            if version.id == id && !out.iter().any(|v| v.identity() == version.identity()) {
                out.push(version);
            }
        }
    }
    out.sort_by_key(|v| std::cmp::Reverse(v.identity()));
    Ok(out)
}

/// Makes the rename itself durable. Not needed, and not possible this way,
/// on Windows.
#[cfg(unix)]
fn sync_dir(dir: &Path) -> io::Result<()> {
    File::open(dir)?.sync_all()
}

#[cfg(not(unix))]
fn sync_dir(_dir: &Path) -> io::Result<()> {
    Ok(())
}

/// Every segment of every machine, oldest name first within a machine.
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

    #[test]
    fn a_space_without_a_log_is_empty() {
        let space = temp_space();
        assert!(segments(&space).unwrap().is_empty());
        assert!(append(&space, 1, &[]).is_err());
        fs::remove_dir_all(&space).unwrap();
    }
}
