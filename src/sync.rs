//! Sync between the machines of one space (docs/DESIGN.md §6).
//!
//! Each machine publishes what it wrote as sealed packs under its own name
//! and reads the packs of the others. Nothing is shared between writers, so
//! there is nothing to merge in the store; the merge happens in the index,
//! where the newest version of a record wins by `(hlc, machine)` and the
//! older ones stay as history.
//!
//! ```text
//! <space id>/<machine>/<seq>.pack
//! ```
//!
//! A pack is one clear line (format, space, machine, sequence number, key
//! epoch, nonce) and then the versions, as a log segment, sealed with the
//! space's key. The line is the associated data of the seal: a pack that is
//! renamed, moved to another space or machine, or given another number does
//! not open.
//!
//! What is taken from a pack is checked before it is kept: every version
//! must name the machine the pack is filed under, and a version dated more
//! than a day ahead is set aside, so that a wrong clock cannot win for ever.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use crate::bucket::{self, Bucket, BucketKeys};
use crate::project::LOCAL;
use crate::record::{Version, fnv64};
use crate::seal::{self, KEY_LEN, NONCE_LEN};
use crate::{drain, erase, log, newfile, space, time};

/// Takes erased records out of this machine's packs.
mod scrub;

const KEY_FILE: &str = "sync.key";
/// The key a rotation has made and not yet put in place.
const NEXT_KEY_FILE: &str = "sync.key.next";
const STATE_DIR: &str = "state/sync";
const LOCK_FILE: &str = "state/sync.lock";
/// Where a request to a bucket keeps what it sends and receives.
pub const SCRATCH_DIR: &str = "state/sync/tmp";
/// The last cycle that failed: the kind of trouble and what was said.
const LAST_ERROR: &str = "error";
const PACK_EXT: &str = "pack";
/// State files: the packs taken from another machine, those of its packs
/// that could not be taken yet, and when the last cycle ran.
const PULLED_PREFIX: &str = "pulled-";
const REFUSED_PREFIX: &str = "refused-";
const LAST_CYCLE: &str = "last";
/// The own segments in the store, each with the packs that hold it; the
/// highest pack number ever used; since when an own pack has been missing.
const PUSHED: &str = "pushed";
const NUMBER: &str = "number";
/// Own packs sealed with a key that has been replaced since.
const REPLACED: &str = "replaced";
const MISSING: &str = "missing";
const PACK_MAGIC: &str = "quipu-pack 1";
/// The largest object a store hands back: a pack is a few megabytes.
pub const MAX_OBJECT: u64 = 64 << 20;
/// A pack's plain text is cut here; a first sync of a long history is
/// several packs, none of them too big to hold in memory twice. Only a
/// single version larger than this makes a larger pack.
const PACK_BYTES: usize = 4 * 1024 * 1024;
/// A version dated further ahead than this is not applied (§6.3).
pub(crate) const FUTURE_SECS: u64 = 24 * 3600;
const PAIR_PREFIX: &str = "quipu-pair-1-";
/// A pairing string that also carries the bucket and its keys.
const PAIR_STORE_PREFIX: &str = "quipu-pair-2-";

/// The four things a store must do (§6.1). Names are
/// `<space>/<machine>/<file>`: lower-case letters, digits, dots and dashes.
pub trait Remote {
    /// Stores `bytes` under `name` unless something is there; says whether
    /// it stored.
    fn put_new(&self, name: &str, bytes: &[u8]) -> io::Result<bool>;
    fn get(&self, name: &str) -> io::Result<Vec<u8>>;
    /// Every name that starts with `prefix`, in order.
    fn list(&self, prefix: &str) -> io::Result<Vec<String>>;
    #[allow(dead_code)] // used by compaction and key rotation, not built yet
    fn delete(&self, name: &str) -> io::Result<()>;
}

/// A directory both machines can reach: a synced drive, a network share, a
/// folder used by tests.
pub struct Folder {
    root: PathBuf,
}

fn invalid(what: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what.into())
}

/// A name is a path inside the store only when it is made of the characters
/// the names here are made of.
pub(crate) fn checked(name: &str) -> io::Result<&str> {
    let plain = !name.is_empty()
        && name.split('/').all(|part| {
            !part.is_empty()
                && !part.starts_with('.')
                && part
                    .bytes()
                    .all(|b| b.is_ascii_digit() || b.is_ascii_lowercase() || b == b'.' || b == b'-')
        });
    if plain {
        Ok(name)
    } else {
        Err(invalid(format!("not a name in the store: {name:?}")))
    }
}

impl Folder {
    pub fn at(root: &Path) -> Folder {
        Folder {
            root: root.to_path_buf(),
        }
    }
}

impl Remote for Folder {
    fn put_new(&self, name: &str, bytes: &[u8]) -> io::Result<bool> {
        let path = self.root.join(checked(name)?);
        let dir = path
            .parent()
            .ok_or_else(|| invalid("a name with no folder"))?;
        fs::create_dir_all(dir)?;
        // Filled beside its place, then linked into it: the link fails when
        // the name is taken, and a reader never sees half a file.
        let tmp = dir.join(format!(".{:x}.tmp", time::random_u64()));
        let result = fs::File::create_new(&tmp)
            .and_then(|mut file| {
                file.write_all(bytes)?;
                file.sync_all()
            })
            .and_then(|()| fs::hard_link(&tmp, &path));
        let _ = fs::remove_file(&tmp);
        match result {
            Ok(()) => Ok(true),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(false),
            // A drive that has no links (exFAT, some network shares): the
            // file is written in place. A reader that catches it half
            // written finds a pack that does not open, and takes it on its
            // next cycle.
            Err(_) => match fs::File::create_new(&path) {
                Ok(mut file) => {
                    file.write_all(bytes)?;
                    file.sync_all()?;
                    Ok(true)
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(false),
                Err(e) => Err(e),
            },
        }
    }

    fn get(&self, name: &str) -> io::Result<Vec<u8>> {
        let path = self.root.join(checked(name)?);
        // A pack is a few megabytes, and a plain file: a link planted under
        // a pack's name could point anywhere this process may read.
        let meta = fs::symlink_metadata(&path)?;
        if !meta.is_file() {
            return Err(invalid(format!("{name} is not a plain file")));
        }
        if meta.len() > MAX_OBJECT {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{name} is too large to be a pack"),
            ));
        }
        fs::read(path)
    }

    fn list(&self, prefix: &str) -> io::Result<Vec<String>> {
        let mut out = Vec::new();
        let mut dirs = vec![(self.root.clone(), String::new())];
        while let Some((dir, name)) = dirs.pop() {
            let entries = match fs::read_dir(&dir) {
                Ok(entries) => entries,
                Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e),
            };
            for entry in entries.filter_map(Result::ok) {
                let file = entry.file_name().to_string_lossy().into_owned();
                if file.starts_with('.') {
                    continue;
                }
                let full = format!("{name}{file}");
                // The entry's own kind: a link to a folder is not followed,
                // or a few of them in a circle make a listing without end.
                if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                    // Only folders that can still lead to the prefix.
                    let below = format!("{full}/");
                    if below.starts_with(prefix) || prefix.starts_with(&below) {
                        dirs.push((entry.path(), below));
                    }
                } else if full.starts_with(prefix) {
                    out.push(full);
                }
            }
        }
        out.sort();
        Ok(out)
    }

    fn delete(&self, name: &str) -> io::Result<()> {
        match fs::remove_file(self.root.join(checked(name)?)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

/// The store named by the value of a space's `sync` setting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreConfig {
    Folder(PathBuf),
    S3 {
        endpoint: String,
        bucket: String,
        region: Option<String>,
        prefix: Option<String>,
    },
}

impl std::str::FromStr for StoreConfig {
    type Err = String;

    fn from_str(line: &str) -> Result<Self, String> {
        let line = line.trim();
        let (kind, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        match kind {
            "folder" if Path::new(rest.trim()).is_absolute() => {
                Ok(Self::Folder(PathBuf::from(rest.trim())))
            }
            "folder" => Err(format!(
                "sync: the folder must be a full path, not {rest:?}"
            )),
            "s3" => {
                let mut words = rest.split_whitespace();
                let endpoint = words
                    .next()
                    .ok_or("sync: s3 needs an endpoint and bucket")?;
                let bucket = words
                    .next()
                    .ok_or("sync: s3 needs an endpoint and bucket")?;
                let mut region = None;
                let mut prefix = None;
                for word in words {
                    let (name, value) = word.split_once('=').ok_or("sync: invalid s3 option")?;
                    let field = match name {
                        "region" => &mut region,
                        "prefix" => &mut prefix,
                        _ => return Err(format!("sync: unknown s3 option {name:?}")),
                    };
                    if value.is_empty() || field.replace(value.to_owned()).is_some() {
                        return Err(format!("sync: invalid or repeated s3 option {name:?}"));
                    }
                }
                Ok(Self::S3 {
                    endpoint: endpoint.into(),
                    bucket: bucket.into(),
                    region,
                    prefix,
                })
            }
            _ => Err(format!("sync: unknown store {kind:?}")),
        }
    }
}

impl std::fmt::Display for StoreConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Folder(path) => write!(f, "folder {}", path.display()),
            Self::S3 {
                endpoint,
                bucket,
                region,
                prefix,
            } => {
                write!(f, "s3 {endpoint} {bucket}")?;
                if let Some(region) = region {
                    write!(f, " region={region}")?;
                }
                if let Some(prefix) = prefix {
                    write!(f, " prefix={prefix}")?;
                }
                Ok(())
            }
        }
    }
}

/// The store a space's config line names. An empty line is no store. A
/// bucket's keys are read from the space.
pub fn remote(space_dir: &Path, line: &str) -> Result<Option<Box<dyn Remote>>, String> {
    let line = line.trim();
    if line.is_empty() {
        return Ok(None);
    }
    match line.parse::<StoreConfig>()? {
        StoreConfig::Folder(path) => Ok(Some(Box::new(Folder { root: path }))),
        StoreConfig::S3 {
            endpoint,
            bucket,
            region,
            prefix,
        } => {
            let keys = BucketKeys::load(space_dir)
                .map_err(io_text)?
                .ok_or("sync: the bucket's keys are not on this machine (connect the store again, or pair this machine again)")?;
            let made = Bucket::new(
                &endpoint,
                &bucket,
                region.as_deref().unwrap_or(""),
                prefix.as_deref().unwrap_or(""),
                keys,
                &space_dir.join(SCRATCH_DIR),
            )
            .map_err(|e| format!("sync: {e}"))?;
            Ok(Some(Box::new(made)))
        }
    }
}

/// What makes machines one space: its id in the store and the key its packs
/// are sealed with.
#[derive(Clone, PartialEq)]
pub struct Keys {
    pub space_id: [u8; 16],
    /// Rises when the key is replaced.
    pub epoch: u32,
    key: [u8; KEY_LEN],
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex<const N: usize>(text: &str) -> Option<[u8; N]> {
    if text.len() != N * 2 || !text.is_ascii() {
        return None;
    }
    let mut out = [0u8; N];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}

impl Keys {
    /// A new space id and key from the system's generator.
    pub fn new() -> Result<Keys, seal::Error> {
        let mut keys = Keys {
            space_id: [0; 16],
            epoch: 1,
            key: [0; KEY_LEN],
        };
        seal::random(&mut keys.space_id)?;
        seal::random(&mut keys.key)?;
        Ok(keys)
    }

    /// The keys of a space, or `None` for a space that was never paired.
    pub fn load(space_dir: &Path) -> io::Result<Option<Keys>> {
        Keys::load_file(space_dir, KEY_FILE)
    }

    fn load_file(space_dir: &Path, file: &str) -> io::Result<Option<Keys>> {
        let text = match fs::read_to_string(space_dir.join(file)) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let field = |name: &str| {
            text.lines()
                .filter_map(|line| line.split_once('='))
                .find(|(key, _)| key.trim() == name)
                .map(|(_, value)| value.trim())
        };
        let keys = (|| {
            Some(Keys {
                space_id: unhex(field("space_id")?)?,
                epoch: field("epoch")?.parse().ok()?,
                key: unhex(field("key")?)?,
            })
        })();
        keys.map(Some)
            .ok_or_else(|| invalid(format!("{file} cannot be read as a key")))
    }

    /// The same space under a new key and the next epoch.
    fn rotated(&self) -> Result<Keys, seal::Error> {
        let mut keys = Keys {
            space_id: self.space_id,
            epoch: self.epoch + 1,
            key: [0; KEY_LEN],
        };
        seal::random(&mut keys.key)?;
        Ok(keys)
    }

    /// Writes the keys where only the owner can read them.
    pub fn store(&self, space_dir: &Path) -> io::Result<()> {
        self.store_as(space_dir, KEY_FILE)
    }

    fn store_as(&self, space_dir: &Path, file: &str) -> io::Result<()> {
        let body = format!(
            "space_id = {}\nepoch = {}\nkey = {}\n",
            hex(&self.space_id),
            self.epoch,
            hex(&self.key)
        );
        newfile::replace_private(&space_dir.join(file), &body)
    }

    /// The one string that lets another machine join: the space id, the
    /// epoch and the key, with a check against a mistyped character. It is
    /// the secret itself.
    /// The space id of these keys as the store names it.
    pub fn space_hex(&self) -> String {
        hex(&self.space_id)
    }

    pub fn pairing(&self) -> String {
        let mut bytes = self.pairing_body();
        let check = fnv64(0, &bytes) as u32;
        bytes.extend_from_slice(&check.to_be_bytes());
        format!("{PAIR_PREFIX}{}", hex(&bytes))
    }

    fn pairing_body(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(60);
        bytes.extend_from_slice(&self.epoch.to_be_bytes());
        bytes.extend_from_slice(&self.space_id);
        bytes.extend_from_slice(&self.key);
        bytes
    }

    pub fn from_pairing(text: &str) -> Option<Keys> {
        let bytes: [u8; 56] = unhex(text.trim().strip_prefix(PAIR_PREFIX)?)?;
        let (body, check) = bytes.split_at(52);
        if (fnv64(0, body) as u32).to_be_bytes() != check {
            return None;
        }
        Keys::from_body(body)
    }

    fn from_body(body: &[u8]) -> Option<Keys> {
        Some(Keys {
            epoch: u32::from_be_bytes(body[..4].try_into().ok()?),
            space_id: body[4..20].try_into().ok()?,
            key: body[20..].try_into().ok()?,
        })
    }
}

/// Where a pack sits and what its first line says.
#[derive(Debug, Clone, PartialEq)]
struct Header {
    space_id: [u8; 16],
    machine: u64,
    seq: u64,
    epoch: u32,
    nonce: [u8; NONCE_LEN],
}

impl Header {
    fn line(&self) -> String {
        format!(
            "{PACK_MAGIC} {} {:016x} {} {} {}\n",
            hex(&self.space_id),
            self.machine,
            self.seq,
            self.epoch,
            hex(&self.nonce)
        )
    }

    fn parse(line: &str) -> Option<Header> {
        let mut words = line.strip_prefix(PACK_MAGIC)?.split_whitespace();
        let header = Header {
            space_id: unhex(words.next()?)?,
            machine: u64::from_str_radix(words.next()?, 16).ok()?,
            seq: words.next()?.parse().ok()?,
            epoch: words.next()?.parse().ok()?,
            nonce: unhex(words.next()?)?,
        };
        words.next().is_none().then_some(header)
    }
}

/// The clear first line of a pack. It proves nothing until the pack opens.
fn header_of(bytes: &[u8]) -> Option<Header> {
    let end = bytes.iter().position(|&b| b == b'\n')?;
    Header::parse(std::str::from_utf8(&bytes[..=end]).ok()?)
}

fn pack_name(space_id: &[u8; 16], machine: u64, seq: u64) -> String {
    format!("{}/{machine:016x}/{seq:016x}.{PACK_EXT}", hex(space_id))
}

/// Seals `versions` as the pack `seq` of `machine`.
fn pack(keys: &Keys, machine: u64, seq: u64, versions: &[Version]) -> Result<Vec<u8>, String> {
    let mut header = Header {
        space_id: keys.space_id,
        machine,
        seq,
        epoch: keys.epoch,
        nonce: [0; NONCE_LEN],
    };
    seal::random(&mut header.nonce).map_err(|e| e.to_string())?;
    seal_pack(keys, &header, versions)
}

fn seal_pack(keys: &Keys, header: &Header, versions: &[Version]) -> Result<Vec<u8>, String> {
    let line = header.line();
    let sealed = seal::seal(
        &keys.key,
        &header.nonce,
        line.as_bytes(),
        log::encode(versions).as_bytes(),
    )
    .map_err(|e| e.to_string())?;
    let mut out = line.into_bytes();
    out.extend_from_slice(&sealed);
    Ok(out)
}

/// The versions of a pack found under `machine` and `seq`, or why it is not
/// one of this space's packs.
fn unpack(keys: &Keys, machine: u64, seq: u64, bytes: &[u8]) -> Result<Vec<Version>, String> {
    let end = bytes
        .iter()
        .position(|&b| b == b'\n')
        .ok_or("no header line")?;
    let (line, sealed) = bytes.split_at(end + 1);
    let header = std::str::from_utf8(line)
        .ok()
        .and_then(Header::parse)
        .ok_or("a header that cannot be read")?;
    // Said before the key is tried, so that the reason is the true one.
    if header.space_id != keys.space_id {
        return Err("it belongs to another space".into());
    }
    if header.machine != machine || header.seq != seq {
        return Err("it is filed under another machine or number than it names".into());
    }
    if header.epoch > keys.epoch {
        return Err(format!(
            "the space's key was replaced (this pack is sealed with key {}, this machine holds key {}): run quipu pair join with the new pairing string",
            header.epoch, keys.epoch
        ));
    }
    if header.epoch != keys.epoch {
        return Err(format!(
            "it was sealed with key {} and this machine holds key {}",
            header.epoch, keys.epoch
        ));
    }
    let plain = seal::open(&keys.key, &header.nonce, line, sealed).map_err(|e| e.to_string())?;
    let (versions, whole) = log::decode(&plain);
    if !whole {
        return Err("its contents are damaged".into());
    }
    if versions.iter().any(|v| v.machine != machine) {
        return Err("it holds versions written by another machine".into());
    }
    Ok(versions)
}

/// What one cycle did.
#[derive(Debug, Default, PartialEq)]
pub struct Report {
    pub packs_sent: usize,
    pub versions_sent: usize,
    pub packs_received: usize,
    pub versions_received: usize,
    /// Versions dated too far ahead to apply.
    pub set_aside: usize,
    /// Records that turned out to have been edited on two machines at once.
    pub two_heads: usize,
    /// Packs that were not taken, each with the reason.
    pub refused: Vec<String>,
}

fn state_file(space_dir: &Path, name: &str) -> PathBuf {
    space_dir.join(STATE_DIR).join(name)
}

/// Names what this machine has taken from the others until now: another text
/// means that something was taken since, by whatever version of Quipu.
pub fn taken_so_far(space_dir: &Path) -> io::Result<String> {
    let entries = match fs::read_dir(space_dir.join(STATE_DIR)) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(String::new()),
        Err(e) => return Err(e),
    };
    let mut files = Vec::new();
    for entry in entries {
        let path = entry?.path();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if name.starts_with(PULLED_PREFIX) && !name.ends_with(".tmp") {
            files.push(path);
        }
    }
    files.sort();
    let mut sum = 0;
    for path in &files {
        sum = crate::record::fnv64(sum, path.as_os_str().as_encoded_bytes());
        sum = crate::record::fnv64(sum, &fs::read(path)?);
    }
    Ok(format!("{} {sum:016x}", files.len()))
}

fn read_lines(path: &Path) -> io::Result<Vec<String>> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(text.lines().map(str::to_string).collect()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e),
    }
}

/// Replaces a small state file whole.
fn write_state(path: &Path, body: &str) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    // On disk before the rename: a cursor that outlives a power cut but
    // points past what was really kept would skip packs for good.
    let mut file = fs::File::create(&tmp)?;
    file.write_all(body.as_bytes())?;
    file.sync_all()?;
    drop(file);
    fs::rename(&tmp, path)
}

/// How long a pack that cannot be taken is tried again every cycle; from
/// then on it is tried once in this time, for as long as it is listed.
const RETRY_SECS: u64 = 3600;
/// An own pack missing from the store this long is sent again.
const MISSING_WAIT_SECS: u64 = 3600;

/// The numbers of the packs taken from one machine. In the file they are
/// ranges, `1-5 7-9`.
fn read_taken(file: &Path) -> io::Result<BTreeSet<u64>> {
    let lines = read_lines(file)?;
    // A plain number is the cursor an earlier version kept. It had gone
    // past packs it never took, so it counts as nothing taken: the store is
    // read once more, and what is in the log already is not taken twice.
    Ok(lines
        .iter()
        .flat_map(|line| line.split_whitespace())
        .filter_map(|range| range.split_once('-'))
        .filter_map(|(from, to)| Some(from.parse::<u64>().ok()?..=to.parse().ok()?))
        .flatten()
        .collect())
}

fn write_taken(file: &Path, taken: &BTreeSet<u64>) -> io::Result<()> {
    let mut ranges: Vec<(u64, u64)> = Vec::new();
    for &seq in taken {
        match ranges.last_mut() {
            Some((_, to)) if *to + 1 == seq => *to = seq,
            _ => ranges.push((seq, seq)),
        }
    }
    let words: Vec<String> = ranges.iter().map(|(a, b)| format!("{a}-{b}")).collect();
    write_state(file, &(words.join(" ") + "\n"))
}

/// A pack that names a newer key opens when this machine is given that key,
/// and is then tried at once; on its own, only once in this time.
const NEWER_KEY_SECS: u64 = 24 * 3600;
/// This many packs in a row that fail in the same way: the rest of that
/// machine's are left for the next cycle.
const IN_A_ROW: usize = 3;

#[derive(Clone, Copy, PartialEq)]
struct Tried {
    first: u64,
    last: u64,
    newer_key: bool,
}

/// The packs of one machine that could not be taken, and when each was
/// tried. Lines of `<seq> <first> <last>`, with `key` after them for a pack
/// that names a newer key.
#[derive(Default, Clone, PartialEq)]
struct Refused(BTreeMap<u64, Tried>);

impl Refused {
    fn read(file: &Path) -> Refused {
        let lines = read_lines(file).unwrap_or_default();
        Refused(
            lines
                .iter()
                .filter_map(|line| {
                    let mut words = line.split(' ');
                    let mut number = || words.next()?.parse::<u64>().ok();
                    let (seq, first, last) = (number()?, number()?, number()?);
                    let newer_key = words.next() == Some("key");
                    Some((
                        seq,
                        Tried {
                            first,
                            last,
                            newer_key,
                        },
                    ))
                })
                .collect(),
        )
    }

    fn write(&self, file: &Path) -> io::Result<()> {
        if self.0.is_empty() {
            return match fs::remove_file(file) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            };
        }
        let line = |(seq, tried): (&u64, &Tried)| {
            let key = if tried.newer_key { " key" } else { "" };
            format!("{seq} {} {}{key}\n", tried.first, tried.last)
        };
        write_state(file, &self.0.iter().map(line).collect::<String>())
    }

    fn due(&self, seq: u64, now: u64) -> bool {
        self.0.get(&seq).is_none_or(|tried| {
            // A last try in the future is a clock that was put right.
            now < tried.last
                || if tried.newer_key {
                    now - tried.last >= NEWER_KEY_SECS
                } else {
                    now - tried.first.min(now) < RETRY_SECS || now - tried.last >= RETRY_SECS
                }
        })
    }

    fn tried(&mut self, seq: u64, now: u64, newer_key: bool) {
        let first = self.0.get(&seq).map_or(now, |tried| tried.first);
        self.0.insert(
            seq,
            Tried {
                first,
                last: now,
                newer_key,
            },
        );
    }
}

/// The own segments in the store and the packs that hold each: lines of
/// `<segment>\t<seq>,<seq>`. An earlier version wrote the name alone; where
/// that segment is, is not known, so it is never found missing.
fn read_pushed(space_dir: &Path) -> io::Result<BTreeMap<String, Vec<u64>>> {
    Ok(read_lines(&state_file(space_dir, PUSHED))?
        .iter()
        .filter(|line| !line.is_empty())
        .map(|line| {
            let (name, packs) = line.split_once('\t').unwrap_or((line, ""));
            let packs = packs.split(',').filter_map(|p| p.parse().ok()).collect();
            (name.to_string(), packs)
        })
        .collect())
}

fn write_pushed(space_dir: &Path, pushed: &BTreeMap<String, Vec<u64>>) -> io::Result<()> {
    let mut text = String::new();
    for (name, packs) in pushed {
        let packs: Vec<String> = packs.iter().map(u64::to_string).collect();
        text.push_str(&format!("{name}\t{}\n", packs.join(",")));
    }
    write_state(&state_file(space_dir, PUSHED), &text)
}

fn io_text(e: io::Error) -> String {
    e.to_string()
}

/// The numbers of one machine's packs in a listing of the store.
fn listed_packs(names: &[String], keys: &Keys, machine: u64) -> BTreeSet<u64> {
    let prefix = format!("{}/{machine:016x}/", hex(&keys.space_id));
    names
        .iter()
        .filter(|name| name.starts_with(&prefix))
        .filter_map(|name| pack_seq(name))
        .collect()
}

/// The machines that have a folder in a listing of the store.
fn listed_machines(names: &[String]) -> BTreeSet<u64> {
    names
        .iter()
        .filter_map(|name| u64::from_str_radix(name.split('/').nth(1)?, 16).ok())
        .collect()
}

/// An object of the store. The outer error is trouble with the store, the
/// inner one what is wrong with this object alone.
fn fetch(store: &dyn Remote, name: &str) -> io::Result<Result<Vec<u8>, String>> {
    match store.get(name) {
        Ok(bytes) => Ok(Ok(bytes)),
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::NotFound
                    | io::ErrorKind::InvalidData
                    | io::ErrorKind::PermissionDenied
            ) =>
        {
            Ok(Err(e.to_string()))
        }
        Err(e) => Err(e),
    }
}

/// A pack in the store that names a newer key, looking at the last pack of
/// each machine: the space was rotated, and what is gone from the store was
/// deleted by that, not lost. A pack that `known` opens does not count.
fn pack_of_newer_key(
    store: &dyn Remote,
    names: &[String],
    keys: &Keys,
    known: Option<&Keys>,
) -> Option<String> {
    listed_machines(names).into_iter().find_map(|machine| {
        let seq = *listed_packs(names, keys, machine).last()?;
        let name = pack_name(&keys.space_id, machine, seq);
        let bytes = store.get(&name).ok()?;
        let newer = header_of(&bytes)?.epoch > keys.epoch
            && !known.is_some_and(|known| unpack(known, machine, seq, &bytes).is_ok());
        newer.then_some(name)
    })
}

/// Deletes this machine's packs of a key that was replaced, once everything
/// in them is in the store under the new one: nobody can open them any more,
/// and every other machine would go on trying. Only packs this machine wrote
/// from its own log are named in the file ([`pair_join`]).
fn delete_replaced(space_dir: &Path, store: &dyn Remote, names: &[String], keys: &Keys, me: u64) {
    let file = state_file(space_dir, REPLACED);
    let Ok(replaced) = read_taken(&file) else {
        return;
    };
    let mut done = true;
    for seq in listed_packs(names, keys, me).intersection(&replaced) {
        let name = pack_name(&keys.space_id, me, *seq);
        done &= match store.get(&name) {
            Ok(bytes) if header_of(&bytes).is_some_and(|h| h.epoch < keys.epoch) => {
                store.delete(&name).is_ok()
            }
            Ok(_) => true,
            Err(e) => e.kind() == io::ErrorKind::NotFound,
        };
    }
    if done {
        let _ = fs::remove_file(&file);
    }
}

const RANDOM_BITS: u32 = 20;
/// A listed number from here up is not what a next one is counted from. No
/// machine gets here by counting, so somebody put it there, and what came
/// after it could end up past the numbers that are read ([`pack_seq`]).
const COUNTED_BELOW: u64 = 1 << 60;

/// The number the next pack comes after, from those listed.
fn last_counted(listed: &BTreeSet<u64>) -> u64 {
    listed.range(..COUNTED_BELOW).last().copied().unwrap_or(0)
}

/// A pack number after `last` that nobody else can come to: a count, and
/// below it 20 random bits. A machine that took a pack knows it by its number
/// only, and the plain next one could be given twice: a rotation writes packs
/// under every machine's name, and the store may lose them before that
/// machine has seen them.
fn next_number(last: u64) -> u64 {
    let random = time::random_u64() & ((1 << RANDOM_BITS) - 1);
    ((last >> RANDOM_BITS) + 1) << RANDOM_BITS | random
}

/// Seals versions into packs of a bounded size and stores them under one
/// machine's name, numbered after every pack that name has had.
struct Packer<'a> {
    store: &'a dyn Remote,
    keys: &'a Keys,
    machine: u64,
    last: u64,
    /// Where the highest number used is kept, for this machine's own packs.
    number_file: Option<PathBuf>,
    batch: Vec<Version>,
    bytes: usize,
    packs: usize,
    versions: usize,
}

impl Packer<'_> {
    /// Adds a version; says the number of the pack that had to be sent
    /// first to make room for it.
    fn add(&mut self, version: Version) -> Result<Option<u64>, String> {
        let size = log::encode(std::slice::from_ref(&version)).len();
        let sent = if self.bytes + size > PACK_BYTES {
            self.send()?
        } else {
            None
        };
        self.bytes += size;
        self.batch.push(version);
        Ok(sent)
    }

    /// Stores what has been added and says under which number.
    fn send(&mut self) -> Result<Option<u64>, String> {
        if self.batch.is_empty() {
            return Ok(None);
        }
        loop {
            self.last = next_number(self.last);
            // Kept before it is used: a store that loses its newest pack
            // must not see the number again, on another pack.
            if let Some(file) = &self.number_file {
                write_state(file, &format!("{}\n", self.last)).map_err(io_text)?;
            }
            let bytes = pack(self.keys, self.machine, self.last, &self.batch)?;
            let name = pack_name(&self.keys.space_id, self.machine, self.last);
            if self.store.put_new(&name, &bytes).map_err(io_text)? {
                break;
            }
        }
        self.packs += 1;
        self.versions += self.batch.len();
        self.batch.clear();
        self.bytes = 0;
        Ok(Some(self.last))
    }
}

/// A packer for this machine's own packs, of which `listed` are in the store.
fn own_packer<'a>(
    space_dir: &Path,
    store: &'a dyn Remote,
    keys: &'a Keys,
    machine: u64,
    listed: &BTreeSet<u64>,
) -> Result<Packer<'a>, String> {
    let number_file = state_file(space_dir, NUMBER);
    let used: u64 = read_lines(&number_file)
        .map_err(io_text)?
        .first()
        .and_then(|line| line.trim().parse().ok())
        .unwrap_or(0);
    Ok(Packer {
        store,
        keys,
        machine,
        last: used.max(last_counted(listed)),
        number_file: Some(number_file),
        batch: Vec::new(),
        bytes: 0,
        packs: 0,
        versions: 0,
    })
}

/// Publishes the segments this machine wrote that are not in the store.
/// `names` is a listing of the store.
fn push(
    space_dir: &Path,
    store: &dyn Remote,
    names: &[String],
    keys: &Keys,
    machine: u64,
    now: u64,
    report: &mut Report,
) -> Result<(), String> {
    let mut pushed = read_pushed(space_dir).map_err(io_text)?;
    let listed = listed_packs(names, keys, machine);

    // Packs that are gone from the store are sent again from the log. Not
    // at once: a synced drive may be late with its listing.
    let missing_file = state_file(space_dir, MISSING);
    let gone = |packs: &Vec<u64>| packs.iter().any(|seq| !listed.contains(seq));
    if pushed.values().any(gone) {
        let since = read_lines(&missing_file)
            .map_err(io_text)?
            .first()
            .and_then(|line| line.trim().parse::<u64>().ok());
        match since {
            Some(since) if now.saturating_sub(since) >= MISSING_WAIT_SECS => {
                if pack_of_newer_key(store, names, keys, None).is_none() {
                    pushed.retain(|_, packs| !gone(packs));
                }
                let _ = fs::remove_file(&missing_file);
            }
            Some(since) if since <= now => {}
            _ => write_state(&missing_file, &format!("{now}\n")).map_err(io_text)?,
        }
    } else {
        let _ = fs::remove_file(&missing_file);
    }

    // A compacted segment is new when any original it holds is: pushed
    // whole, its versions already sent change nothing over there.
    let new: Vec<log::Segment> = log::own_listing(space_dir, machine)
        .map_err(io_text)?
        .into_iter()
        .filter(|segment| segment.originals.iter().any(|o| !pushed.contains_key(o)))
        .collect();
    if new.is_empty() {
        return Ok(());
    }

    let mut packer = own_packer(space_dir, store, keys, machine, &listed)?;
    // Segments with versions not stored yet, each with the packs that hold
    // the rest of it.
    let mut open: Vec<(Vec<String>, Vec<u64>)> = Vec::new();
    // Recorded only after the pack is in the store: a cycle that dies in
    // between sends these versions again, which changes nothing.
    let mut stored = |open: &mut Vec<(Vec<String>, Vec<u64>)>,
                      unfinished: usize,
                      seq: Option<u64>|
     -> Result<(), String> {
        for (_, packs) in open.iter_mut() {
            packs.extend(seq);
        }
        for (originals, packs) in open.drain(..open.len() - unfinished) {
            pushed.extend(originals.into_iter().map(|name| (name, packs.clone())));
        }
        write_pushed(space_dir, &pushed).map_err(io_text)
    };
    for segment in new {
        let versions = match log::read_segment(&segment.path) {
            Ok((versions, _)) => versions,
            // Compacted away since the listing: the next cycle sends the
            // segment that holds it now.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(io_text(e)),
        };
        let mut begun = false;
        for version in versions {
            if version.project.starts_with(LOCAL) {
                continue;
            }
            if let Some(seq) = packer.add(version)? {
                // The pack may hold the first part of this segment.
                stored(&mut open, usize::from(begun), Some(seq))?;
            }
            if !begun {
                open.push((segment.originals.clone(), Vec::new()));
                begun = true;
            }
        }
        if !begun {
            // Nothing in it that may leave this machine.
            open.push((segment.originals, Vec::new()));
        }
    }
    let last = packer.send()?;
    stored(&mut open, 0, last)?;
    report.packs_sent += packer.packs;
    report.versions_sent += packer.versions;
    Ok(())
}

/// The number in `<space>/<machine>/<seq>.pack`.
fn pack_seq(name: &str) -> Option<u64> {
    let file = name.rsplit('/').next()?;
    let digits = file.strip_suffix(&format!(".{PACK_EXT}"))?;
    if digits.len() != 16 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    // A name near the top of the range is never ours: taking it would make
    // the next number overflow.
    u64::from_str_radix(digits, 16)
        .ok()
        .filter(|seq| *seq < 1 << 62)
}

static PROGRESS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Makes the next cycles say, on the error stream, how far a pull has got.
/// Only `quipu sync` turns it on: a sync started by a hook has nobody to read it.
pub fn show_progress(on: bool) {
    PROGRESS.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Takes the packs of the other machines that are listed in `names` and not
/// taken yet. The order does not matter (§6.3), so a pack that cannot be
/// taken holds up nothing: it is noted and tried again.
fn pull(
    space_dir: &Path,
    store: &dyn Remote,
    names: &[String],
    keys: &Keys,
    machine: u64,
    now: u64,
    report: &mut Report,
) -> Result<(), String> {
    note_platforms(space_dir, names, machine);
    // Someone is watching: everything is tried now.
    let talk = PROGRESS.load(std::sync::atomic::Ordering::Relaxed);

    struct Todo {
        machine: u64,
        taken_file: PathBuf,
        taken: BTreeSet<u64>,
        refused_file: PathBuf,
        refused: Refused,
        seqs: Vec<u64>,
    }
    let mut todo: Vec<Todo> = Vec::new();
    let mut first_time = true;
    for other in listed_machines(names) {
        if other == machine {
            continue;
        }
        let listed = listed_packs(names, keys, other);
        let taken_file = state_file(space_dir, &format!("{PULLED_PREFIX}{other:016x}"));
        let refused_file = state_file(space_dir, &format!("{REFUSED_PREFIX}{other:016x}"));
        let mut taken = read_taken(&taken_file).map_err(io_text)?;
        first_time &= taken.is_empty();
        // A number that is gone from the store may come back on another
        // pack, which has not been taken.
        let before = taken.len();
        taken.retain(|seq| listed.contains(seq));
        if taken.len() != before {
            write_taken(&taken_file, &taken).map_err(io_text)?;
        }
        let old = Refused::read(&refused_file);
        let mut refused = old.clone();
        refused
            .0
            .retain(|seq, _| listed.contains(seq) && !taken.contains(seq));
        if refused != old {
            refused.write(&refused_file).map_err(io_text)?;
        }
        let seqs = listed
            .into_iter()
            .filter(|seq| !taken.contains(seq) && (talk || refused.due(*seq, now)))
            .collect();
        todo.push(Todo {
            machine: other,
            taken_file,
            taken,
            refused_file,
            refused,
            seqs,
        });
    }
    let total: usize = todo.iter().map(|t| t.seqs.len()).sum();
    if talk && total > 0 {
        eprintln!(
            "quipu: {total} pack(s) to take from the store{}",
            if first_time {
                "; the first time this can take a few minutes"
            } else {
                ""
            }
        );
    }

    let erased = log::erased(space_dir).map_err(io_text)?;
    let mut done = 0usize;
    let mut trouble = None;
    let mut noted: HashSet<u128> = HashSet::new();
    for mut from in todo {
        if from.seqs.is_empty() {
            continue;
        }
        let mut known = log::identities(space_dir, from.machine).map_err(io_text)?;
        let (mut failed, mut newer) = (0, 0);
        // What was taken is written down now and then and at the end, not
        // after each pack: a cycle that dies in between reads some packs
        // again, and takes nothing twice.
        let mut written = std::time::Instant::now();
        for &seq in &from.seqs {
            let name = pack_name(&keys.space_id, from.machine, seq);
            let got = match fetch(store, &name) {
                Ok(got) => got,
                Err(e) => {
                    failed += 1;
                    let gone = matches!(
                        bucket::trouble_of(&e),
                        Some(bucket::Trouble::Unreachable | bucket::Trouble::NoCurl)
                    );
                    if gone || failed == IN_A_ROW {
                        trouble.get_or_insert(io_text(e));
                        break;
                    }
                    // Trouble with this object alone, as far as can be told.
                    Err(e.to_string())
                }
            };
            if got.is_ok() {
                failed = 0;
            }
            let newer_key = got
                .as_ref()
                .ok()
                .and_then(|bytes| header_of(bytes))
                .is_some_and(|header| header.epoch > keys.epoch);
            newer = if newer_key { newer + 1 } else { 0 };
            let versions = match got.and_then(|bytes| unpack(keys, from.machine, seq, &bytes)) {
                Ok(versions) => versions,
                Err(why) => {
                    report.refused.push(format!("{name}: {why}"));
                    from.refused.tried(seq, now, newer_key);
                    if newer == IN_A_ROW {
                        break;
                    }
                    continue;
                }
            };
            let limit = (now + FUTURE_SECS) * 1000;
            let (kept, ahead): (Vec<Version>, Vec<Version>) = versions
                .into_iter()
                .filter(|v| !known.contains(&(v.id, v.identity())))
                .filter(|v| v.is_mark() || !erased.contains(&v.id))
                .partition(|v| v.hlc <= limit);
            if !kept.is_empty() {
                // Before they enter the log: an edit made over there without
                // knowledge of one made here is noted, not silently ranked.
                if let Ok(index) = crate::index::Index::open(space_dir) {
                    noted.extend(
                        crate::heads::note(space_dir, &index, &kept, now).map_err(io_text)?,
                    );
                }
                let marks: Vec<Version> = kept.iter().filter(|v| v.is_mark()).cloned().collect();
                erase::received(space_dir, &marks).map_err(io_text)?;
                log::append(space_dir, from.machine, &kept).map_err(io_text)?;
                known.extend(kept.iter().map(|v| (v.id, v.identity())));
                report.versions_received += kept.len();
            }
            if ahead.is_empty() {
                report.packs_received += 1;
                from.taken.insert(seq);
                from.refused.0.remove(&seq);
                if written.elapsed().as_secs() >= 1 {
                    write_taken(&from.taken_file, &from.taken).map_err(io_text)?;
                    written = std::time::Instant::now();
                }
            } else {
                // The rest of the pack is taken when its time has come.
                report.set_aside += ahead.len();
                from.refused.tried(seq, now, false);
            }
            done += 1;
            if talk {
                eprintln!(
                    "quipu: pack {done} of {total} taken ({} versions so far)",
                    report.versions_received
                );
            }
        }
        write_taken(&from.taken_file, &from.taken).map_err(io_text)?;
        from.refused.write(&from.refused_file).map_err(io_text)?;
    }
    // In every cycle, also one that took nothing: the one before may have
    // been cut short between a pack and this. It reads the log only while a
    // pair stands. Best effort: what it cannot settle stays shown, and only
    // what stands after it is counted.
    if let Ok(index) = crate::index::Index::open(space_dir) {
        let _ = crate::heads::settle(space_dir, &index, now);
        let open = crate::heads::open(space_dir, &index).unwrap_or_default();
        report.two_heads = open.iter().filter(|p| noted.contains(&p.id)).count();
    }
    trouble.map_or(Ok(()), Err)
}

/// One cycle: publish, then take. `Ok(None)` when another cycle of this
/// space is running.
pub fn cycle(space_dir: &Path) -> Result<Option<Report>, String> {
    bucket::forget_trouble();
    let result = cycle_once(space_dir);
    // What went wrong last, for whoever shows how sync is doing; gone with
    // the next cycle that reaches the store.
    let note = state_file(space_dir, LAST_ERROR);
    match &result {
        Ok(Some(_)) => {
            let _ = fs::remove_file(&note);
        }
        Ok(None) => {}
        Err(text) => {
            let word = bucket::last_trouble().map_or("other", bucket::Trouble::word);
            let _ = write_state(
                &note,
                &format!("{word}\t{}\n", text.replace(['\n', '\t'], " ")),
            );
        }
    }
    result
}

fn cycle_once(space_dir: &Path) -> Result<Option<Report>, String> {
    // First of all: a store or a key read before it could be replaced by a
    // join that runs in between, and everything would go out under the old.
    let Some(_lock) = drain::Lock::take(&space_dir.join(LOCK_FILE)).map_err(io_text)? else {
        return Ok(None);
    };
    // Nothing leaves this machine that an erasure has still to remove.
    if !erase::caught_up(space_dir, drain::exclusive).map_err(io_text)? {
        return Ok(None);
    }
    let config = space::read_config(space_dir)
        .map_err(|e| format!("the space's config cannot be read: {e}"))?;
    let store = remote(space_dir, &config.sync)?
        .ok_or("this space has no store to sync with (add a line like: sync = folder <path>)")?;
    let keys = Keys::load(space_dir)
        .map_err(io_text)?
        .ok_or("this space has no key yet: run quipu pair show, or quipu pair join")?;
    if config.machine_id == 0 {
        return Err("the space's config has no machine_id".into());
    }
    let mut report = Report::default();
    let started = time::now_secs();
    let names = store
        .list(&format!("{}/", hex(&keys.space_id)))
        .map_err(io_text)?;
    push(
        space_dir,
        &*store,
        &names,
        &keys,
        config.machine_id,
        started,
        &mut report,
    )?;
    delete_replaced(space_dir, &*store, &names, &keys, config.machine_id);
    announce_platform(space_dir, &*store, &keys, config.machine_id);
    let pulled = pull(
        space_dir,
        &*store,
        &names,
        &keys,
        config.machine_id,
        time::now_secs(),
        &mut report,
    );
    // What the marks just taken ask for; the next drain does it if one is
    // running now.
    if erase::caught_up(space_dir, drain::exclusive).map_err(io_text)? {
        scrub::own_packs(space_dir, &*store, &keys, config.machine_id, &mut report)?;
    }
    pulled?;
    // When the store was last reached, for whoever asks how sync is doing.
    write_state(&state_file(space_dir, LAST_CYCLE), &format!("{started}\n")).map_err(io_text)?;
    Ok(Some(report))
}

/// The state file of the other machines' platforms: `<machine hex> <os>`.
const PLATFORMS: &str = "platforms";
const ABOUT_PREFIX: &str = "about-";

/// This machine's platform as the store names it.
fn this_platform() -> &'static str {
    match std::env::consts::OS {
        "macos" => "macos",
        "windows" => "windows",
        "linux" => "linux",
        _ => "other",
    }
}

/// Puts an empty `<space>/<machine>/about-<os>` in the store once, so the
/// other machines can show where a record was written. Only the platform
/// is in it, and a failure costs nothing but the icon.
fn announce_platform(space_dir: &Path, store: &dyn Remote, keys: &Keys, machine: u64) {
    let done = state_file(space_dir, "platform-announced");
    let os = this_platform();
    if read_lines(&done)
        .ok()
        .and_then(|l| l.first().cloned())
        .as_deref()
        == Some(os)
    {
        return;
    }
    let name = format!("{}/{machine:016x}/{ABOUT_PREFIX}{os}", hex(&keys.space_id));
    if store.put_new(&name, b"").is_ok() {
        let _ = write_state(&done, &format!("{os}\n"));
    }
}

/// Notes the platform of every other machine that announced one.
fn note_platforms(space_dir: &Path, names: &[String], machine: u64) {
    let mut lines: Vec<String> = names
        .iter()
        .filter_map(|name| {
            let mut parts = name.split('/');
            let (_, who, file) = (parts.next()?, parts.next()?, parts.next()?);
            let os = file.strip_prefix(ABOUT_PREFIX)?;
            let id = u64::from_str_radix(who, 16).ok()?;
            (id != machine && os.bytes().all(|b| b.is_ascii_lowercase()))
                .then(|| format!("{id:016x} {os}"))
        })
        .collect();
    lines.sort();
    lines.dedup();
    if lines.is_empty() {
        return;
    }
    let text = lines.join("\n") + "\n";
    if read_lines(&state_file(space_dir, PLATFORMS))
        .ok()
        .map(|l| l.join("\n") + "\n")
        != Some(text.clone())
    {
        let _ = write_state(&state_file(space_dir, PLATFORMS), &text);
    }
}

/// Every machine's platform this one knows, its own included: machine id
/// (16 hex characters) and `macos`, `windows`, `linux` or `other`.
pub fn platforms(space_dir: &Path, machine: u64) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = read_lines(&state_file(space_dir, PLATFORMS))
        .unwrap_or_default()
        .iter()
        .filter_map(|line| {
            let (id, os) = line.split_once(' ')?;
            Some((id.to_string(), os.to_string()))
        })
        .collect();
    out.push((format!("{machine:016x}"), this_platform().to_string()));
    out
}

/// How sync stands for a space, without touching the store.
pub struct Standing {
    /// The kind of store the config names: `folder`.
    pub store: String,
    /// The config line cannot be used, and why.
    pub problem: Option<String>,
    /// This machine holds the space's key.
    pub paired: bool,
    /// The machines whose packs this one has taken.
    pub others: Vec<u64>,
    /// Unix seconds of the last cycle that reached the store.
    pub last_cycle: Option<u64>,
    /// The last cycle failed: the kind of trouble (`keys`, `gone`,
    /// `network`, `other`) and what was said.
    pub error: Option<(String, String)>,
    /// Own packs in the store, and own segments not packed yet.
    pub pushed: usize,
}

/// `None` for a space that names no store: one that stays on this machine.
pub fn standing(space_dir: &Path) -> Option<Standing> {
    let line = space::read_config(space_dir).ok()?.sync;
    if line.trim().is_empty() {
        return None;
    }
    let mut others: Vec<u64> = fs::read_dir(space_dir.join(STATE_DIR))
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            u64::from_str_radix(name.strip_prefix(PULLED_PREFIX)?, 16).ok()
        })
        .collect();
    others.sort_unstable();
    Some(Standing {
        store: line.split_whitespace().next().unwrap_or("").to_string(),
        problem: remote(space_dir, &line).err(),
        paired: space_dir.join(KEY_FILE).exists(),
        others,
        last_cycle: read_lines(&state_file(space_dir, LAST_CYCLE))
            .ok()
            .and_then(|lines| lines.first()?.trim().parse().ok()),
        error: read_lines(&state_file(space_dir, LAST_ERROR))
            .ok()
            .and_then(|lines| {
                let (word, text) = lines.first()?.split_once('\t')?;
                Some((word.to_string(), text.to_string()))
            }),
        pushed: read_pushed(space_dir).map_or(0, |pushed| pushed.len()),
    })
}

/// What a rotation did.
pub struct Rotation {
    pub epoch: u32,
    pub packs_written: usize,
    pub versions: usize,
    pub old_deleted: usize,
    /// Packs of an older key that do not open: left where they are.
    pub left: usize,
}

/// `quipu rotate`: a new key for the space (§7.3). Everything this machine
/// holds and everything the store holds is written to the store again under
/// the new key, one pack set for each author so that a pack still holds only
/// its own machine's versions; then the packs of the older key that were
/// read are deleted; then the new key is put in place. The other machines
/// are refused until they take the new pairing string with `quipu pair
/// join`. The new key is kept in a file of its own until the end, so a
/// rotation that stopped can be run again.
pub fn rotate(space_dir: &Path) -> Result<Rotation, String> {
    const BUSY: &str = "a sync of this space is running; try again in a moment";
    // What the others published goes in first.
    cycle(space_dir)?.ok_or(BUSY)?;
    let _lock = exclusive(space_dir).map_err(io_text)?.ok_or(BUSY)?;
    if !erase::caught_up(space_dir, drain::exclusive).map_err(io_text)? {
        return Err(BUSY.into());
    }
    let erased = log::erased(space_dir).map_err(io_text)?;
    let config = space::read_config(space_dir)
        .map_err(|e| format!("the space's config cannot be read: {e}"))?;
    let me = config.machine_id;
    let store = remote(space_dir, &config.sync)?.ok_or("this space has no store")?;
    let old = Keys::load(space_dir)
        .map_err(io_text)?
        .ok_or("this space has no key yet")?;
    let begun = Keys::load_file(space_dir, NEXT_KEY_FILE)
        .map_err(io_text)?
        .filter(|next| next.space_id == old.space_id && next.epoch == old.epoch + 1);
    // Two keys of one number, each on its own machine, could not be brought
    // together again: neither machine takes the other's pairing string.
    let names = store
        .list(&format!("{}/", hex(&old.space_id)))
        .map_err(io_text)?;
    if let Some(name) = pack_of_newer_key(&*store, &names, &old, begun.as_ref()) {
        return Err(format!(
            "the key of this space was already replaced on another machine: run quipu pair show there and quipu pair join here. If nobody did that, {name} was put in the store by someone else: delete it and run this again"
        ));
    }
    let next = match begun {
        Some(next) => next,
        None => {
            let next = old.rotated().map_err(|e| e.to_string())?;
            next.store_as(space_dir, NEXT_KEY_FILE).map_err(io_text)?;
            next
        }
    };

    // The versions of the other machines still to be written, by author.
    // This machine's own are sent by `push`, from its log.
    let mut held: BTreeMap<u64, Vec<Version>> = BTreeMap::new();
    let mut seen: HashSet<(u128, (u64, u64))> = HashSet::new();
    log::visit(space_dir, &|_| false, &mut |_, read| {
        for version in log::decode(&read?).0 {
            if seen.insert((version.id, version.identity()))
                && version.machine != me
                && !version.project.starts_with(LOCAL)
            {
                held.entry(version.machine).or_default().push(version);
            }
        }
        Ok(())
    })
    .map_err(io_text)?;
    fs::remove_file(state_file(space_dir, PUSHED))
        .or_else(|e| match e.kind() {
            io::ErrorKind::NotFound => Ok(()),
            _ => Err(e),
        })
        .map_err(io_text)?;

    let mut rotation = Rotation {
        epoch: next.epoch,
        packs_written: 0,
        versions: 0,
        old_deleted: 0,
        left: 0,
    };
    let mut read: BTreeSet<String> = BTreeSet::new();
    let mut unread: BTreeSet<String> = BTreeSet::new();
    // Twice: another machine may have published while the first round wrote.
    // Only what was read in one of them is deleted.
    for _ in 0..2 {
        let names = store
            .list(&format!("{}/", hex(&old.space_id)))
            .map_err(io_text)?;
        for author in listed_machines(&names) {
            for seq in listed_packs(&names, &old, author) {
                let name = pack_name(&old.space_id, author, seq);
                if read.contains(&name) || unread.contains(&name) {
                    continue;
                }
                let got = fetch(&*store, &name).map_err(io_text)?;
                if let Ok(bytes) = &got
                    && header_of(bytes).is_some_and(|header| header.epoch >= next.epoch)
                {
                    continue;
                }
                let Ok(versions) = got.and_then(|bytes| unpack(&old, author, seq, &bytes)) else {
                    unread.insert(name);
                    continue;
                };
                let fresh: Vec<Version> = versions
                    .into_iter()
                    .filter(|v| v.is_mark() || !erased.contains(&v.id))
                    .filter(|v| seen.insert((v.id, v.identity())))
                    .collect();
                if author != me {
                    held.entry(author).or_default().extend(fresh);
                } else if !fresh.is_empty() {
                    // Written here once and lost from the log since.
                    log::append(space_dir, me, &fresh).map_err(io_text)?;
                }
                read.insert(name);
            }
        }
        for (author, versions) in std::mem::take(&mut held) {
            let mut packer = Packer {
                store: &*store,
                keys: &next,
                machine: author,
                last: last_counted(&listed_packs(&names, &next, author)),
                number_file: None,
                batch: Vec::new(),
                bytes: 0,
                packs: 0,
                versions: 0,
            };
            for version in versions {
                packer.add(version)?;
            }
            packer.send()?;
            rotation.packs_written += packer.packs;
            rotation.versions += packer.versions;
        }
        let mut sent = Report::default();
        push(
            space_dir,
            &*store,
            &names,
            &next,
            me,
            time::now_secs(),
            &mut sent,
        )?;
        rotation.packs_written += sent.packs_sent;
        rotation.versions += sent.versions_sent;
    }
    rotation.left = unread.len();

    for name in &read {
        store.delete(name).map_err(io_text)?;
        rotation.old_deleted += 1;
    }
    // The new key takes its place; the file of the old one is replaced whole.
    fs::rename(space_dir.join(NEXT_KEY_FILE), space_dir.join(KEY_FILE)).map_err(io_text)?;
    forget_refused(space_dir);
    Ok(rotation)
}

/// The number of the last pack taken from another machine, as a person counts
/// them: without its random part.
pub fn pulled(space_dir: &Path, machine: u64) -> Option<u64> {
    let file = state_file(space_dir, &format!("{PULLED_PREFIX}{machine:016x}"));
    let last = read_taken(&file).ok()?.last().copied()?;
    Some(match last >> RANDOM_BITS {
        0 => last,
        count => count,
    })
}

/// Forgets which packs could not be taken: under another key they may open.
fn forget_refused(space_dir: &Path) {
    for entry in fs::read_dir(space_dir.join(STATE_DIR))
        .into_iter()
        .flatten()
        .flatten()
    {
        if entry
            .file_name()
            .to_string_lossy()
            .starts_with(REFUSED_PREFIX)
        {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// Holds the space's sync lock, so no cycle runs while a store is changed:
/// a cycle that was already running would write its old state back over the
/// cleared one. `None` when a cycle holds it now.
pub fn exclusive(space_dir: &Path) -> io::Result<Option<drain::Lock>> {
    drain::Lock::take(&space_dir.join(LOCK_FILE))
}

/// Forgets the note of the last failed cycle.
pub fn forget_error(space_dir: &Path) {
    let _ = fs::remove_file(state_file(space_dir, LAST_ERROR));
}

/// Forgets what was sent to and taken from the store a space had: the next
/// store starts from nothing. The log, and with it every record, stays.
pub fn forget_store(space_dir: &Path) {
    for entry in fs::read_dir(space_dir.join(STATE_DIR))
        .into_iter()
        .flatten()
        .flatten()
    {
        if entry.path().is_file() {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// Starts a cycle for a space as a process of its own, if the space syncs
/// at all. It is not waited for: a session start or a drain never waits on
/// the store. The cycle takes a lock, so several starts are one cycle.
pub fn start_detached(space_dir: &Path, space_name: &str) {
    // Under test the program that would be started is the tests themselves.
    if cfg!(test) {
        return;
    }
    let syncs = space::read_config(space_dir).is_ok_and(|c| !c.sync.is_empty())
        && space_dir.join(KEY_FILE).exists();
    if syncs {
        drain::process::start_own_command("sync", space_name);
    }
}

/// The pairing string of a space, making its keys if it has none. For a
/// space whose store is a bucket the string carries the bucket and its keys
/// too, so the other machine is told nothing else.
pub fn pair_show(space_dir: &Path) -> Result<String, String> {
    let keys = match Keys::load(space_dir).map_err(io_text)? {
        Some(keys) => keys,
        None => {
            let keys = Keys::new().map_err(|e| e.to_string())?;
            keys.store(space_dir).map_err(io_text)?;
            keys
        }
    };
    let line = space::read_config(space_dir).map_err(io_text)?.sync;
    let bucket_keys = BucketKeys::load(space_dir).map_err(io_text)?;
    match (line.parse::<StoreConfig>(), bucket_keys) {
        (Ok(store @ StoreConfig::S3 { .. }), Some(bucket_keys)) => {
            let mut bytes = keys.pairing_body();
            bytes.extend_from_slice(
                format!(
                    "{store}\n{}\n{}",
                    bucket_keys.access_key, bucket_keys.secret
                )
                .as_bytes(),
            );
            let check = fnv64(0, &bytes) as u32;
            bytes.extend_from_slice(&check.to_be_bytes());
            Ok(format!("{PAIR_STORE_PREFIX}{}", hex(&bytes)))
        }
        _ => Ok(keys.pairing()),
    }
}

/// What a pairing string holds: the space's keys and, in the longer kind,
/// the bucket and its keys.
fn read_pairing(text: &str) -> Option<(Keys, Option<(StoreConfig, BucketKeys)>)> {
    let text = text.trim();
    let Some(body) = text.strip_prefix(PAIR_STORE_PREFIX) else {
        return Keys::from_pairing(text).map(|keys| (keys, None));
    };
    if body.len() % 2 != 0 || !body.is_ascii() || body.len() < (52 + 4) * 2 {
        return None;
    }
    let bytes: Vec<u8> = (0..body.len() / 2)
        .map(|i| u8::from_str_radix(&body[i * 2..i * 2 + 2], 16).ok())
        .collect::<Option<_>>()?;
    let (body, check) = bytes.split_at(bytes.len() - 4);
    if (fnv64(0, body) as u32).to_be_bytes() != check {
        return None;
    }
    let keys = Keys::from_body(&body[..52])?;
    let store = std::str::from_utf8(&body[52..]).ok()?;
    let mut lines = store.lines();
    let config: StoreConfig = lines.next()?.parse().ok()?;
    let bucket_keys = BucketKeys::new(lines.next()?, lines.next()?).ok()?;
    matches!(config, StoreConfig::S3 { .. }).then_some((keys, Some((config, bucket_keys))))
}

/// The pairing string from `input`: it ends at the first line that holds
/// something, so a person who pastes it into a terminal and presses Enter is
/// not left waiting for an end of input that never comes. A byte order mark
/// at the start is dropped: Windows PowerShell 5.1 puts one in front of what
/// it sends down a pipe.
fn read_pairing_text(input: &mut dyn Read) -> Result<String, String> {
    const LIMIT: usize = 16 * 1024;
    let mut bytes = Vec::new();
    let mut chunk = [0u8; 512];
    while bytes.len() < LIMIT {
        let n = input.read(&mut chunk).map_err(io_text)?;
        if n == 0 {
            break;
        }
        bytes.extend_from_slice(&chunk[..n]);
        let text = String::from_utf8_lossy(&bytes);
        let body = text.trim_start_matches('\u{feff}');
        if body.trim_start().contains('\n') {
            break;
        }
    }
    let text = String::from_utf8_lossy(&bytes);
    Ok(text.trim_start_matches('\u{feff}').trim().to_string())
}

/// Makes this machine part of the space a pairing string names. A space
/// that already has other keys, or another store, is left alone: joining
/// would cut it off from what it has published.
pub fn pair_join(space_dir: &Path, input: &mut dyn Read) -> Result<(), String> {
    let text = read_pairing_text(input)?;
    let (keys, store) =
        read_pairing(&text).ok_or("this is not a pairing string, or a character of it is wrong")?;
    // A running cycle would write its old list of sent segments back over
    // the one cleared here, and nothing would go out under the new key.
    let _lock = exclusive(space_dir)
        .map_err(io_text)?
        .ok_or("a sync of this space is running; try again in a moment")?;
    match Keys::load(space_dir).map_err(io_text)? {
        Some(mine) if mine == keys => {}
        // The same space after `quipu rotate` elsewhere: the key is replaced,
        // and what this machine published is published again under it (the
        // old packs are gone from the store).
        Some(mine) if mine.space_id == keys.space_id && keys.epoch > mine.epoch => {
            let mut replaced = read_taken(&state_file(space_dir, REPLACED)).map_err(io_text)?;
            replaced.extend(
                read_pushed(space_dir)
                    .map_err(io_text)?
                    .into_values()
                    .flatten(),
            );
            write_taken(&state_file(space_dir, REPLACED), &replaced).map_err(io_text)?;
            let _ = fs::remove_file(state_file(space_dir, PUSHED));
            forget_refused(space_dir);
        }
        Some(mine) if mine.space_id == keys.space_id => {
            return Err("this is an older key of the space than the one this machine holds".into());
        }
        Some(_) => {
            return Err("this space already has a key of its own; it was not replaced".into());
        }
        None => {}
    }
    if let Some((config, bucket_keys)) = &store {
        let mine = space::read_config(space_dir).map_err(io_text)?.sync;
        if !mine.trim().is_empty() && mine.parse::<StoreConfig>().ok().as_ref() != Some(config) {
            return Err("this space already syncs with another store; it was not replaced".into());
        }
        bucket_keys.store(space_dir).map_err(io_text)?;
        space::set_sync(space_dir, Some(&config.to_string())).map_err(io_text)?;
    }
    keys.store(space_dir).map_err(io_text)
}

#[cfg(test)]
mod tests {
    /// Gives its text, then panics if asked for more: a terminal that has
    /// sent a line and waits for the next one.
    struct OneLine(Vec<u8>, bool);
    impl std::io::Read for OneLine {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            assert!(!self.1, "read past the end of the line");
            self.1 = true;
            let n = self.0.len().min(buf.len());
            buf[..n].copy_from_slice(&self.0[..n]);
            Ok(n)
        }
    }

    #[test]
    fn a_pairing_string_ends_at_its_line_and_loses_a_byte_order_mark() {
        use super::read_pairing_text;
        let mut terminal = OneLine(b"quipu-pair-2-abc\r\n".to_vec(), false);
        assert_eq!(
            read_pairing_text(&mut terminal).unwrap(),
            "quipu-pair-2-abc"
        );
        let mut pipe: &[u8] = "\u{feff}quipu-pair-2-abc\n".as_bytes();
        assert_eq!(read_pairing_text(&mut pipe).unwrap(), "quipu-pair-2-abc");
        let mut bare: &[u8] = b"quipu-pair-2-abc";
        assert_eq!(read_pairing_text(&mut bare).unwrap(), "quipu-pair-2-abc");
    }

    #[test]
    fn store_config_forms_round_trip() {
        use super::StoreConfig;
        let folder = std::env::temp_dir().join("quipu store");
        let forms = [
            StoreConfig::Folder(folder),
            StoreConfig::S3 {
                endpoint: "https://example.test".into(),
                bucket: "bucket".into(),
                region: None,
                prefix: None,
            },
            StoreConfig::S3 {
                endpoint: "https://example.test".into(),
                bucket: "bucket".into(),
                region: Some("auto".into()),
                prefix: None,
            },
            StoreConfig::S3 {
                endpoint: "https://example.test".into(),
                bucket: "bucket".into(),
                region: None,
                prefix: Some("quipu/".into()),
            },
            StoreConfig::S3 {
                endpoint: "https://example.test".into(),
                bucket: "bucket".into(),
                region: Some("eu".into()),
                prefix: Some("quipu/".into()),
            },
        ];
        for config in forms {
            assert_eq!(config.to_string().parse::<StoreConfig>().unwrap(), config);
        }
        assert!(
            "unknown x"
                .parse::<StoreConfig>()
                .unwrap_err()
                .contains("unknown")
        );
    }
    use super::*;
    use crate::index::Index;
    use crate::search::Query;

    fn temp(name: &str) -> PathBuf {
        newfile::scratch(&format!("sync-{name}"))
    }

    /// Two machines of one space and the folder between them.
    pub(super) fn pair() -> (PathBuf, PathBuf, PathBuf) {
        let store = temp("store");
        let a = space::init_in(&temp("a"), "personal").unwrap();
        let b = space::init_in(&temp("b"), "personal").unwrap();
        for dir in [&a, &b] {
            let mut config = fs::read_to_string(dir.join(space::CONFIG_FILE)).unwrap();
            config.push_str(&format!("sync = folder {}\n", store.display()));
            fs::write(dir.join(space::CONFIG_FILE), config).unwrap();
        }
        let string = pair_show(&a).unwrap();
        pair_join(&b, &mut string.as_bytes()).unwrap();
        (a, b, store)
    }

    pub(super) fn machine(dir: &Path) -> u64 {
        space::read_config(dir).unwrap().machine_id
    }

    pub(super) fn write(dir: &Path, id: u128, hlc: u64, project: &str, title: &str) {
        let version = Version {
            id,
            hlc,
            machine: machine(dir),
            kind: "config".into(),
            origin: crate::record::CAPTURED.into(),
            project: project.into(),
            title: title.into(),
            what: format!("{title}."),
            ..Version::default()
        };
        log::append(dir, version.machine, &[version]).unwrap();
    }

    fn titles(dir: &Path, text: &str) -> Vec<String> {
        let query = Query {
            text,
            limit: 10,
            ..Query::default()
        };
        Index::open(dir)
            .unwrap()
            .search(&query)
            .unwrap()
            .into_iter()
            .filter(|hit| hit.superseded_by.is_none())
            .map(|hit| hit.record.title)
            .collect()
    }

    fn now_ms() -> u64 {
        time::now_ms()
    }

    #[test]
    fn what_one_machine_writes_the_other_finds_and_the_newer_version_wins_on_both() {
        let (a, b, _store) = pair();
        write(&a, 1, now_ms(), "github.com/x/y", "staging port is 5432");
        write(&a, 2, now_ms(), "local/sketches", "kept on this machine");
        let sent = cycle(&a).unwrap().unwrap();
        assert_eq!((sent.packs_sent, sent.versions_sent), (1, 1));
        let got = cycle(&b).unwrap().unwrap();
        assert_eq!((got.packs_received, got.versions_received), (1, 1));
        assert_eq!(titles(&b, "staging port"), ["staging port is 5432"]);
        assert!(!titles(&b, "kept on this machine").contains(&"kept on this machine".to_string()));

        // The other machine corrects the same record; both end on the
        // correction, whichever order they sync in.
        write(
            &b,
            1,
            now_ms() + 5,
            "github.com/x/y",
            "staging port is 6432",
        );
        cycle(&b).unwrap().unwrap();
        cycle(&a).unwrap().unwrap();
        assert_eq!(titles(&a, "staging port"), ["staging port is 6432"]);
        assert_eq!(titles(&b, "staging port"), ["staging port is 6432"]);

        // Nothing new: nothing sent, nothing taken, and a second cycle on
        // the same packs changes nothing.
        let idle = cycle(&a).unwrap().unwrap();
        assert_eq!(idle, Report::default());
        let standing = standing(&a).unwrap();
        assert_eq!(
            (
                standing.store.as_str(),
                standing.paired,
                standing.others.clone()
            ),
            ("folder", true, vec![machine(&b)])
        );
        assert!(standing.last_cycle.is_some() && standing.problem.is_none());
        fs::remove_dir_all(a.join(STATE_DIR)).unwrap();
        let again = cycle(&a).unwrap().unwrap();
        assert_eq!(
            again.versions_received, 0,
            "a pack taken twice is one segment"
        );
        assert_eq!(titles(&a, "staging port"), ["staging port is 6432"]);
    }

    #[test]
    fn a_compacted_log_is_not_sent_or_taken_again() {
        let (a, b, _store) = pair();
        let now = crate::log::Policy {
            min_inputs: 2,
            min_age_secs: 0,
            ..crate::log::Policy::default()
        };
        // Two packs from a, each adopted as a segment on b.
        write(&a, 1, now_ms(), "github.com/x/y", "first port note");
        cycle(&a).unwrap().unwrap();
        cycle(&b).unwrap().unwrap();
        write(&a, 2, now_ms() + 1, "github.com/x/y", "second port note");
        cycle(&a).unwrap().unwrap();
        cycle(&b).unwrap().unwrap();

        // a's two pushed segments become one: nothing to send.
        assert_eq!(crate::log::compact(&a, &now).unwrap().outputs, 1);
        assert_eq!(cycle(&a).unwrap().unwrap().versions_sent, 0);
        write(&a, 3, now_ms() + 2, "github.com/x/y", "third port note");
        assert_eq!(cycle(&a).unwrap().unwrap().versions_sent, 1);

        // b's two adopted packs become one; taking them again adds nothing.
        assert_eq!(crate::log::compact(&b, &now).unwrap().outputs, 1);
        cycle(&b).unwrap().unwrap();
        fs::remove_dir_all(b.join(STATE_DIR)).unwrap();
        let again = cycle(&b).unwrap().unwrap();
        assert_eq!(
            again.versions_received, 0,
            "a pack held by a compacted segment was taken again"
        );
        let mut found = titles(&b, "port note");
        found.sort();
        assert_eq!(
            found,
            ["first port note", "second port note", "third port note"]
        );
    }

    #[test]
    fn two_machines_editing_one_record_at_once_is_noticed_on_both_and_settled_by_restoring() {
        let (a, b, _store) = pair();
        let t = now_ms();
        write(&a, 1, t, "github.com/x/y", "staging port is 5432");
        cycle(&a).unwrap().unwrap();
        cycle(&b).unwrap().unwrap();
        // Each corrects the record it has, neither having seen the other's.
        let edit = |dir: &Path, hlc: u64, title: &str| {
            let version = Version {
                id: 1,
                hlc,
                machine: machine(dir),
                kind: "config".into(),
                origin: crate::record::CAPTURED.into(),
                project: "github.com/x/y".into(),
                title: title.into(),
                what: format!("{title}."),
                based_on: Some((t, machine(&a))),
                ..Version::default()
            };
            log::append(dir, version.machine, &[version]).unwrap();
        };
        edit(&a, t + 10, "staging port is 6432");
        edit(&b, t + 20, "staging port is 7432");
        let on_a = { cycle(&a).unwrap().unwrap() };
        assert_eq!(on_a.two_heads, 0, "nothing of the other's has arrived yet");
        let on_b = cycle(&b).unwrap().unwrap();
        assert_eq!(on_b.two_heads, 1);
        let on_a = cycle(&a).unwrap().unwrap();
        assert_eq!(on_a.two_heads, 1);
        // Both end on the same version, the later one, and both know.
        for dir in [&a, &b] {
            assert_eq!(titles(dir, "staging port"), ["staging port is 7432"]);
            let open = crate::heads::open(dir, &Index::open(dir).unwrap()).unwrap();
            assert_eq!(open.len(), 1, "{}", dir.display());
        }
        // The history holds all three, newest first.
        let history: Vec<String> = log::history(&a, 1)
            .unwrap()
            .into_iter()
            .map(|v| v.title)
            .collect();
        assert_eq!(
            history,
            [
                "staging port is 7432",
                "staging port is 6432",
                "staging port is 5432"
            ]
        );
        // The owner decides that this machine's edit was the right one.
        let restored = crate::heads::restore(&a, 1, Some(t + 10)).unwrap();
        assert_eq!(restored.title, "staging port is 6432");
        assert!(
            crate::heads::open(&a, &Index::open(&a).unwrap())
                .unwrap()
                .is_empty()
        );
        cycle(&a).unwrap().unwrap();
        let settled = cycle(&b).unwrap().unwrap();
        assert_eq!(
            settled.two_heads, 0,
            "a version that saw the outcome is a correction"
        );
        assert_eq!(titles(&b, "staging port"), ["staging port is 6432"]);
        assert!(
            crate::heads::open(&b, &Index::open(&b).unwrap())
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn a_machine_that_joins_later_takes_no_chain_of_corrections_for_two_edits() {
        // Packs are taken writer by writer, so both orders are tried.
        for first_is_lower in [true, false] {
            let (a, b, store) = pair();
            let c = space::init_in(&temp("c"), "personal").unwrap();
            let mut config = fs::read_to_string(c.join(space::CONFIG_FILE)).unwrap();
            config.push_str(&format!("sync = folder {}\n", store.display()));
            fs::write(c.join(space::CONFIG_FILE), config).unwrap();
            pair_join(&c, &mut pair_show(&a).unwrap().as_bytes()).unwrap();
            let (first, second) = if (machine(&a) < machine(&b)) == first_is_lower {
                (a, b)
            } else {
                (b, a)
            };
            let t = now_ms();
            write(&first, 1, t, "github.com/x/y", "the port is 5432");
            cycle(&first).unwrap().unwrap();
            cycle(&second).unwrap().unwrap();
            // The other machine corrects it, and then its correction.
            let mut base = (t, machine(&first));
            for (hlc, title) in [(t + 1, "the port is 6432"), (t + 2, "the port is 7432")] {
                let version = Version {
                    id: 1,
                    hlc,
                    machine: machine(&second),
                    kind: "config".into(),
                    origin: crate::record::CAPTURED.into(),
                    project: "github.com/x/y".into(),
                    title: title.into(),
                    what: format!("{title}."),
                    based_on: Some(base),
                    ..Version::default()
                };
                base = version.identity();
                log::append(&second, version.machine, &[version]).unwrap();
                cycle(&second).unwrap().unwrap();
            }
            let joined = cycle(&c).unwrap().unwrap();
            assert_eq!((joined.versions_received, joined.two_heads), (3, 0));
            let index = Index::open(&c).unwrap();
            assert_eq!(crate::heads::open(&c, &index).unwrap(), []);
            // A cycle that died before it settled, or a program that could
            // not: the next one does it, though it takes nothing.
            let path = c.join("state/two-heads.jsonl");
            if let Ok(notes) = fs::read_to_string(&path) {
                let kept: Vec<&str> = notes.lines().filter(|l| !l.contains("known")).collect();
                fs::write(&path, kept.join("\n") + "\n").unwrap();
                assert_eq!(crate::heads::open(&c, &index).unwrap().len(), 1);
                assert_eq!(cycle(&c).unwrap().unwrap().versions_received, 0);
                assert_eq!(crate::heads::open(&c, &index).unwrap(), []);
            }
            // A blind edit made beside all of them is told, and what was
            // settled is written down once.
            let version = Version {
                id: 1,
                hlc: t + 1,
                machine: machine(&c),
                title: "the port is 8432".into(),
                based_on: Some((t, machine(&first))),
                ..Version::default()
            };
            crate::heads::note(&c, &index, &[version], 1).unwrap();
            for _ in 0..2 {
                crate::heads::settle(&c, &index, 1).unwrap();
                let notes = fs::read_to_string(c.join("state/two-heads.jsonl")).unwrap();
                assert_eq!(
                    notes.matches("known").count(),
                    usize::from(!first_is_lower),
                    "{notes}"
                );
                assert_eq!(crate::heads::open(&c, &index).unwrap().len(), 1);
            }
        }
    }

    #[test]
    fn versions_of_one_machine_that_arrive_apart_are_not_two_edits() {
        let (a, b, _store) = pair();
        let t = now_ms();
        write(&a, 1, t, "github.com/x/y", "the hook hangs");
        cycle(&a).unwrap().unwrap();
        cycle(&b).unwrap().unwrap();
        // Two drains of `a` raced: both built on the first version, and each
        // travels in a pack of its own.
        for (hlc, title) in [
            (t + 10, "the hook hangs once"),
            (t + 11, "the hook is slow"),
        ] {
            let version = Version {
                id: 1,
                hlc,
                machine: machine(&a),
                kind: "bugfix".into(),
                origin: crate::record::CAPTURED.into(),
                project: "github.com/x/y".into(),
                title: title.into(),
                what: format!("{title}."),
                based_on: Some((t, machine(&a))),
                ..Version::default()
            };
            log::append(&a, version.machine, &[version]).unwrap();
            cycle(&a).unwrap().unwrap();
            assert_eq!(cycle(&b).unwrap().unwrap().two_heads, 0, "{title}");
        }
        assert_eq!(titles(&b, "hook"), ["the hook is slow"]);
        // A pair that an earlier version of the program noted is not shown.
        let index = Index::open(&b).unwrap();
        let name = |hlc: u64, machine: u64| format!("{hlc}-{machine:016x}");
        let line = |other: u64| {
            format!(
                "{{\"at\":\"2026-12-23T10:00:00Z\",\"id\":\"{}\",\"a\":\"{}\",\"b\":\"{}\"}}\n",
                crate::record::id_hex(1),
                name(t + 10, other),
                name(t + 11, machine(&a)),
            )
        };
        let notes = b.join("state/two-heads.jsonl");
        fs::write(&notes, line(machine(&a))).unwrap();
        assert!(crate::heads::open(&b, &index).unwrap().is_empty());
        fs::write(&notes, line(machine(&b))).unwrap();
        assert_eq!(crate::heads::open(&b, &index).unwrap().len(), 1);
        // The machine that wrote both still shows its own.
        fs::write(a.join("state/two-heads.jsonl"), line(machine(&a))).unwrap();
        let index = Index::open(&a).unwrap();
        assert_eq!(crate::heads::open(&a, &index).unwrap().len(), 1);
    }

    #[test]
    fn a_second_version_from_over_there_does_not_settle_an_edit_made_here() {
        let (a, b, _store) = pair();
        let t = now_ms();
        write(&a, 1, t, "github.com/x/y", "the port is 5432");
        cycle(&a).unwrap().unwrap();
        cycle(&b).unwrap().unwrap();
        let edit = |dir: &Path, hlc: u64, title: &str, base: (u64, u64)| {
            let version = Version {
                id: 1,
                hlc,
                machine: machine(dir),
                kind: "config".into(),
                origin: crate::record::CAPTURED.into(),
                project: "github.com/x/y".into(),
                title: title.into(),
                what: format!("{title}."),
                based_on: Some(base),
                ..Version::default()
            };
            log::append(dir, version.machine, &[version]).unwrap();
        };
        let first = (t, machine(&a));
        let open = |dir: &Path| crate::heads::open(dir, &Index::open(dir).unwrap()).unwrap();
        edit(&b, t + 5, "the port is 7432", first);
        for (hlc, title) in [(t + 10, "the port is 6432"), (t + 11, "the port is 6433")] {
            edit(&a, hlc, title, first);
            cycle(&a).unwrap().unwrap();
            assert_eq!(cycle(&b).unwrap().unwrap().two_heads, 1, "{title}");
            let pairs = open(&b);
            assert_eq!(pairs.len(), 1, "{title}");
            assert!(pairs[0].versions.contains(&(t + 5, machine(&b))), "{title}");
            assert!(pairs[0].versions.contains(&(hlc, machine(&a))), "{title}");
        }
        // The same out of the notes an earlier version of the program left.
        let name = |v: (u64, u64)| format!("{}-{:016x}", v.0, v.1);
        let line = |x: (u64, u64), y: (u64, u64)| {
            format!(
                "{{\"at\":\"2026-12-23T10:00:00Z\",\"id\":\"{}\",\"a\":\"{}\",\"b\":\"{}\"}}\n",
                crate::record::id_hex(1),
                name(x),
                name(y),
            )
        };
        let (one, two) = ((t + 10, machine(&a)), (t + 11, machine(&a)));
        let old = line((t + 5, machine(&b)), one) + &line(one, two);
        fs::write(b.join("state/two-heads.jsonl"), old).unwrap();
        assert_eq!(open(&b)[0].versions, [(t + 5, machine(&b)), two]);
        // One that saw this machine's edit settles it.
        edit(&a, t + 12, "the port is 7432 again", (t + 5, machine(&b)));
        cycle(&a).unwrap().unwrap();
        assert_eq!(cycle(&b).unwrap().unwrap().two_heads, 0);
        assert!(open(&b).is_empty());
    }

    #[test]
    fn a_forgotten_record_is_gone_on_both_machines_and_restore_brings_it_back() {
        let (a, b, _store) = pair();
        write(&a, 1, now_ms(), "github.com/x/y", "staging port is 5432");
        cycle(&a).unwrap().unwrap();
        cycle(&b).unwrap().unwrap();
        assert_eq!(titles(&b, "staging port"), ["staging port is 5432"]);
        crate::heads::forget(&a, 1).unwrap();
        assert!(crate::heads::forget(&a, 1).is_err(), "already forgotten");
        cycle(&a).unwrap().unwrap();
        cycle(&b).unwrap().unwrap();
        for dir in [&a, &b] {
            assert!(titles(dir, "staging port").is_empty(), "{}", dir.display());
        }
        crate::heads::restore(&a, 1, None).unwrap();
        assert_eq!(titles(&a, "staging port"), ["staging port is 5432"]);
    }

    #[test]
    fn a_sessions_records_without_a_project_move_into_one_on_both_machines() {
        let (a, b, _store) = pair();
        let at = now_ms();
        let record = |id: u128, session: &str, project: &str| Version {
            id,
            hlc: at + id as u64,
            machine: machine(&a),
            kind: "config".into(),
            origin: crate::record::CAPTURED.into(),
            project: project.into(),
            session: session.into(),
            title: format!("kosh note {id}"),
            what: "kosh.".into(),
            ..Version::default()
        };
        let versions = [
            record(1, "s1", ""),
            record(2, "s1", "github.com/x/y"),
            record(3, "s2", ""),
        ];
        log::append(&a, machine(&a), &versions).unwrap();
        let moved = crate::heads::move_session(&a, "s1", "gitlab.com/me/game").unwrap();
        assert_eq!(moved.iter().map(|v| v.id).collect::<Vec<_>>(), [1]);
        assert!(
            crate::heads::move_session(&a, "s1", "gitlab.com/me/game")
                .unwrap()
                .is_empty()
        );
        // One record filed under the wrong repository moves by its id.
        let hex2 = crate::record::id_hex(2);
        crate::heads::move_record(&a, &format!("#{hex2}"), "github.com/x/z").unwrap();
        assert!(crate::heads::move_record(&a, &hex2, "github.com/x/z").is_err());
        cycle(&a).unwrap().unwrap();
        cycle(&b).unwrap().unwrap();
        let index = Index::open(&b).unwrap();
        let project = |id: u128| {
            index
                .by_prefix(&crate::record::id_hex(id))
                .unwrap()
                .unwrap()
                .project
        };
        assert_eq!(project(1), "gitlab.com/me/game");
        assert_eq!(project(2), "github.com/x/z");
        assert_eq!(project(3), "");
    }

    #[test]
    fn a_pack_that_was_changed_moved_or_sealed_for_another_space_is_refused() {
        let (a, b, store) = pair();
        write(&a, 1, now_ms(), "github.com/x/y", "first");
        cycle(&a).unwrap().unwrap();
        let keys = Keys::load(&a).unwrap().unwrap();
        let path = packs(&store, &a).remove(0);
        let good = fs::read(&path).unwrap();

        let mut changed = good.clone();
        *changed.last_mut().unwrap() ^= 1;
        fs::write(&path, &changed).unwrap();
        let report = cycle(&b).unwrap().unwrap();
        assert_eq!(report.versions_received, 0);
        assert!(
            report.refused[0].contains("changed since"),
            "{:?}",
            report.refused
        );

        // The same pack under another number, and under another machine.
        fs::write(&path, &good).unwrap();
        let moved = store.join(pack_name(&keys.space_id, machine(&a), 2));
        fs::rename(&path, &moved).unwrap();
        let report = cycle(&b).unwrap().unwrap();
        assert!(report.refused[0].contains("another machine or number"));
        fs::rename(&moved, &path).unwrap();

        // A pack of another space placed in this one's folder.
        let other = Keys::new().unwrap();
        let foreign = pack(&other, machine(&a), 1, &[]).unwrap();
        fs::write(&path, foreign).unwrap();
        let report = cycle(&b).unwrap().unwrap();
        assert!(report.refused[0].contains("another space"));

        // A pack sealed with this space's key that carries versions signed
        // with another machine's name.
        let version = Version {
            id: 9,
            hlc: now_ms(),
            machine: 42,
            title: "not mine".into(),
            ..Version::default()
        };
        let seq = pack_seq(path.file_name().unwrap().to_str().unwrap()).unwrap();
        fs::write(&path, pack(&keys, machine(&a), seq, &[version]).unwrap()).unwrap();
        let report = cycle(&b).unwrap().unwrap();
        assert!(report.refused[0].contains("written by another machine"));

        // Put back as it was, it is taken.
        fs::write(&path, &good).unwrap();
        assert_eq!(cycle(&b).unwrap().unwrap().versions_received, 1);
        assert!(titles(&b, "first").contains(&"first".to_string()));
    }

    #[test]
    fn each_machine_learns_the_others_platform_once() {
        let (a, b, store) = pair();
        write(&a, 1, now_ms(), "github.com/x/y", "first");
        cycle(&a).unwrap().unwrap();
        cycle(&b).unwrap().unwrap();
        let mine = format!("{:016x}", machine(&a));
        let os = this_platform().to_string();
        assert!(platforms(&b, machine(&b)).contains(&(mine.clone(), os.clone())));
        assert_eq!(
            platforms(&a, machine(&a))
                .iter()
                .filter(|(id, _)| *id == mine)
                .count(),
            1,
            "its own once, from itself"
        );
        // Announced once: a second cycle writes nothing more, and the
        // object is no pack to anyone.
        cycle(&a).unwrap().unwrap();
        let abouts = Folder::at(&store)
            .list("")
            .unwrap()
            .into_iter()
            .filter(|n| n.contains("/about-"))
            .count();
        assert_eq!(abouts, 2);
        assert!(cycle(&b).unwrap().unwrap().refused.is_empty());
    }

    /// Pulls into `dir` as if it were `now`.
    fn pull_at(dir: &Path, now: u64) -> Report {
        let config = space::read_config(dir).unwrap();
        let store = remote(dir, &config.sync).unwrap().unwrap();
        let keys = Keys::load(dir).unwrap().unwrap();
        let names = store.list(&format!("{}/", hex(&keys.space_id))).unwrap();
        let mut report = Report::default();
        pull(
            dir,
            &*store,
            &names,
            &keys,
            config.machine_id,
            now,
            &mut report,
        )
        .unwrap();
        report
    }

    /// The path of pack `seq` of `dir` in a folder store.
    /// The packs of `dir`'s machine in the store, in their order.
    fn packs(store: &Path, dir: &Path) -> Vec<PathBuf> {
        let keys = Keys::load(dir).unwrap().unwrap();
        let own = store.join(format!("{}/{:016x}", hex(&keys.space_id), machine(dir)));
        let mut found: Vec<PathBuf> = fs::read_dir(own)
            .into_iter()
            .flatten()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|e| e == "pack"))
            .collect();
        found.sort();
        found
    }

    fn sorted(dir: &Path, text: &str) -> Vec<String> {
        let mut found = titles(dir, text);
        found.sort();
        found
    }

    #[test]
    fn a_pack_that_cannot_be_taken_holds_up_nothing_and_is_taken_when_it_can() {
        let (a, b, store) = pair();
        for n in 1..=5u64 {
            write(
                &a,
                n.into(),
                now_ms() + n,
                "github.com/x/y",
                &format!("note {n}"),
            );
            cycle(&a).unwrap().unwrap();
        }
        let paths = packs(&store, &a);
        let whole = |n: usize| fs::read(&paths[n - 1]).unwrap();
        let (one, two, three, four) = (whole(1), whole(2), whole(3), whole(4));
        // The first is late, the second half written, the third forged to
        // name a newer key, the fourth far too large.
        fs::remove_file(&paths[0]).unwrap();
        fs::write(&paths[1], &two[..two.len() - 5]).unwrap();
        let header = header_of(&three).unwrap();
        let forged = Header {
            epoch: 999,
            ..header
        };
        fs::write(&paths[2], forged.line() + "nothing").unwrap();
        fs::File::create(&paths[3])
            .unwrap()
            .set_len(MAX_OBJECT + 1)
            .unwrap();
        let now = time::now_secs();
        let report = pull_at(&b, now);
        assert_eq!(report.versions_received, 1);
        assert_eq!(report.refused.len(), 3, "{:?}", report.refused);
        assert_eq!(sorted(&b, "note"), ["note 5"]);

        // The late one comes and is taken. The others are tried each time,
        // but the one that names a newer key once a day.
        fs::write(&paths[0], one).unwrap();
        let report = pull_at(&b, now + 60);
        assert_eq!((report.versions_received, report.refused.len()), (1, 2));
        // After the first hour, once an hour: not in between.
        assert_eq!(pull_at(&b, now + 4000).refused.len(), 2);
        assert_eq!(pull_at(&b, now + 4060).refused.len(), 0);
        // However long it took, what becomes whole is taken.
        fs::write(&paths[1], two).unwrap();
        fs::write(&paths[2], three).unwrap();
        fs::write(&paths[3], four).unwrap();
        let report = pull_at(&b, now + 90 * 24 * 3600);
        assert_eq!((report.versions_received, report.refused.len()), (3, 0));
        assert_eq!(
            sorted(&b, "note"),
            ["note 1", "note 2", "note 3", "note 4", "note 5"]
        );
        assert_eq!(pull_at(&b, now + 91 * 24 * 3600), Report::default());
    }

    #[test]
    fn a_pack_after_one_the_store_lost_is_never_taken_for_it() {
        let (a, b, store) = pair();
        write(&a, 1, now_ms(), "github.com/x/y", "note one");
        cycle(&a).unwrap();
        cycle(&b).unwrap();
        // The store goes back to before the pack; a's state is lost too, so
        // nothing on a remembers the number, and b does not see it gone.
        for (n, title) in [(2, "note two"), (3, "note three")] {
            fs::remove_file(packs(&store, &a).pop().unwrap()).unwrap();
            fs::remove_dir_all(a.join(STATE_DIR)).unwrap();
            write(&a, n, now_ms() + n as u64, "github.com/x/y", title);
            cycle(&a).unwrap();
            assert_eq!(cycle(&b).unwrap().unwrap().versions_received, 1);
        }
        assert_eq!(sorted(&b, "note"), ["note one", "note three", "note two"]);
    }

    #[test]
    fn a_pack_a_rotation_wrote_for_a_machine_and_the_store_lost_hides_none_of_its_own() {
        let (a, b, store) = pair();
        write(&b, 1, now_ms(), "github.com/x/y", "note one");
        cycle(&b).unwrap();
        rotate(&a).unwrap();
        // Under b's name, and b has not been in the store since.
        for path in packs(&store, &b) {
            fs::remove_file(path).unwrap();
        }
        write(&b, 2, now_ms() + 1, "github.com/x/y", "note two");
        pair_join(&b, &mut pair_show(&a).unwrap().as_bytes()).unwrap();
        cycle(&b).unwrap();
        cycle(&a).unwrap();
        assert_eq!(sorted(&a, "note"), ["note one", "note two"]);
    }

    #[test]
    fn a_pack_gone_from_the_store_is_sent_again_after_an_hour() {
        let (a, b, store) = pair();
        write(&a, 1, now_ms(), "github.com/x/y", "the only copy");
        write(
            &a,
            2,
            now_ms() + 1,
            "local/sketches",
            "kept on this machine",
        );
        cycle(&a).unwrap();
        fs::remove_file(packs(&store, &a).remove(0)).unwrap();
        assert_eq!(cycle(&a).unwrap().unwrap().packs_sent, 0, "not at once");
        write_state(&state_file(&a, MISSING), "5\n").unwrap();
        let report = cycle(&a).unwrap().unwrap();
        assert_eq!((report.packs_sent, report.versions_sent), (1, 1));
        cycle(&b).unwrap();
        assert_eq!(titles(&b, "only copy"), ["the only copy"]);
        assert!(!state_file(&a, MISSING).exists());
        assert_eq!(cycle(&a).unwrap().unwrap().packs_sent, 0);

        // After a rotation elsewhere the old packs are gone on purpose:
        // nothing is sent again under the old key.
        rotate(&b).unwrap();
        for _ in 0..2 {
            write_state(&state_file(&a, MISSING), "5\n").unwrap();
            assert_eq!(cycle(&a).unwrap().unwrap().packs_sent, 0);
        }
    }

    #[test]
    fn a_cycle_reads_the_store_and_the_key_only_under_the_lock() {
        // Read before, they could be the ones a join was just replacing.
        let (a, _b, _store) = pair();
        let running = exclusive(&a).unwrap().unwrap();
        fs::remove_file(a.join(KEY_FILE)).unwrap();
        assert_eq!(cycle(&a), Ok(None));
        drop(running);
        assert!(cycle(&a).is_err_and(|why| why.contains("no key")));
    }

    #[test]
    fn a_machine_that_has_not_joined_cannot_replace_the_key_a_second_time() {
        let (a, b, _store) = pair();
        write(&a, 1, now_ms(), "github.com/x/y", "note one");
        cycle(&a).unwrap();
        cycle(&b).unwrap();
        rotate(&a).unwrap();
        assert!(rotate(&b).is_err_and(|why| why.contains("already replaced")));
        // Nothing was made that would stand in the way of joining.
        pair_join(&b, &mut pair_show(&a).unwrap().as_bytes()).unwrap();
        cycle(&b).unwrap();
        rotate(&b).unwrap();
        pair_join(&a, &mut pair_show(&b).unwrap().as_bytes()).unwrap();
        assert_eq!(cycle(&a).unwrap().unwrap().refused, Vec::<String>::new());
    }

    #[test]
    fn a_name_near_the_top_of_the_numbers_does_not_push_later_packs_out() {
        let (a, b, store) = pair();
        let keys = Keys::load(&a).unwrap().unwrap();
        for seq in [(1 << 62) - 1, COUNTED_BELOW - 1] {
            let planted = store.join(pack_name(&keys.space_id, machine(&a), seq));
            fs::create_dir_all(planted.parent().unwrap()).unwrap();
            fs::write(planted, "x").unwrap();
        }
        for n in 1..=3u64 {
            write(
                &a,
                n.into(),
                now_ms() + n,
                "github.com/x/y",
                &format!("note {n}"),
            );
            assert_eq!(cycle(&a).unwrap().unwrap().packs_sent, 1);
        }
        cycle(&b).unwrap();
        assert_eq!(sorted(&b, "note"), ["note 1", "note 2", "note 3"]);
        write_state(&state_file(&a, MISSING), "5\n").unwrap();
        assert_eq!(cycle(&a).unwrap().unwrap().packs_sent, 0);
    }

    #[test]
    fn packs_sent_before_joining_are_deleted_once_they_are_sent_under_the_new_key() {
        let (a, b, store) = pair();
        write(&a, 1, now_ms(), "github.com/x/y", "note one");
        cycle(&a).unwrap();
        cycle(&b).unwrap();
        rotate(&a).unwrap();
        write(&b, 2, now_ms() + 1, "github.com/x/y", "note two");
        cycle(&b).unwrap();
        let old = packs(&store, &b);
        pair_join(&b, &mut pair_show(&a).unwrap().as_bytes()).unwrap();
        cycle(&b).unwrap();
        assert!(old.iter().all(|path| !path.exists()));
        assert!(!state_file(&b, REPLACED).exists());
        assert_eq!(cycle(&a).unwrap().unwrap().refused, Vec::<String>::new());
        assert_eq!(sorted(&a, "note"), ["note one", "note two"]);
        assert_eq!(rotate(&a).unwrap().left, 0);
    }

    /// A folder store that fails for some names and counts what is read.
    struct Failing {
        folder: Folder,
        names: Vec<String>,
        reads: std::cell::Cell<usize>,
    }

    impl Remote for Failing {
        fn put_new(&self, name: &str, bytes: &[u8]) -> io::Result<bool> {
            self.folder.put_new(name, bytes)
        }
        fn get(&self, name: &str) -> io::Result<Vec<u8>> {
            self.reads.set(self.reads.get() + 1);
            if self.names.iter().any(|bad| name.ends_with(bad)) {
                return Err(io::Error::other("not this one"));
            }
            self.folder.get(name)
        }
        fn list(&self, prefix: &str) -> io::Result<Vec<String>> {
            self.folder.list(prefix)
        }
        fn delete(&self, name: &str) -> io::Result<()> {
            self.folder.delete(name)
        }
    }

    #[test]
    fn one_object_the_store_will_not_give_holds_up_nothing_and_many_end_the_cycle() {
        let (a, b, store) = pair();
        for n in 1..=6u64 {
            write(
                &a,
                n.into(),
                now_ms() + n,
                "github.com/x/y",
                &format!("note {n}"),
            );
            cycle(&a).unwrap();
        }
        let names: Vec<String> = packs(&store, &a)
            .iter()
            .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        let keys = Keys::load(&b).unwrap().unwrap();
        let try_with = |bad: &[String]| {
            let store = Failing {
                folder: Folder::at(&store),
                names: bad.to_vec(),
                reads: Default::default(),
            };
            let listed = store.list("").unwrap();
            let mut report = Report::default();
            let now = time::now_secs();
            let result = pull(&b, &store, &listed, &keys, machine(&b), now, &mut report);
            (result, report.versions_received, store.reads.get())
        };
        // The store itself is in trouble: no use in asking for the rest.
        let (result, received, reads) = try_with(&names);
        assert!(result.is_err());
        assert_eq!((received, reads), (0, IN_A_ROW));
        let (result, received, _) = try_with(&names[..1]);
        assert_eq!((result, received), (Ok(()), 5));
        assert_eq!(try_with(&[]).1, 1);
    }

    #[test]
    fn a_machine_that_has_not_joined_does_not_read_the_whole_store_each_time() {
        let (a, b, _store) = pair();
        for n in 1..=8u64 {
            write(
                &a,
                n.into(),
                now_ms() + n,
                "github.com/x/y",
                &format!("note {n}"),
            );
        }
        rotate(&a).unwrap();
        for n in 9..=16u64 {
            write(
                &a,
                n.into(),
                now_ms() + n,
                "github.com/x/y",
                &format!("note {n}"),
            );
            cycle(&a).unwrap();
        }
        let now = time::now_secs();
        assert_eq!(pull_at(&b, now).refused.len(), IN_A_ROW);
        for _ in 0..5 {
            pull_at(&b, now + 60);
        }
        assert_eq!(pull_at(&b, now + 7200).refused.len(), 0);
        assert_eq!(pull_at(&b, now + 25 * 3600).refused.len(), IN_A_ROW);
        // Given the key, everything is taken at once.
        pair_join(&b, &mut pair_show(&a).unwrap().as_bytes()).unwrap();
        assert_eq!(cycle(&b).unwrap().unwrap().versions_received, 16);
    }

    #[test]
    fn a_version_older_than_the_one_an_edit_was_built_on_is_no_second_head() {
        let (a, b, store) = pair();
        let version = |dir: &Path, hlc: u64, base: Option<(u64, u64)>, title: &str| {
            let v = Version {
                id: 1,
                hlc,
                machine: machine(dir),
                based_on: base,
                kind: "config".into(),
                origin: crate::record::CAPTURED.into(),
                project: "github.com/x/y".into(),
                title: title.into(),
                what: format!("{title}."),
                ..Version::default()
            };
            log::append(dir, v.machine, std::slice::from_ref(&v)).unwrap();
            v.identity()
        };
        let t = now_ms();
        let first = version(&a, t, None, "port 1");
        cycle(&a).unwrap();
        cycle(&b).unwrap();
        let second = version(&a, t + 1, Some(first), "port 2");
        cycle(&a).unwrap();
        let third = version(&a, t + 2, Some(second), "port 3");
        cycle(&a).unwrap();
        // The second is late, and b has built on the third meanwhile.
        let path = packs(&store, &a).remove(1);
        let late = fs::read(&path).unwrap();
        fs::remove_file(&path).unwrap();
        cycle(&b).unwrap();
        version(&b, t + 3, Some(third), "port 4");
        fs::write(&path, late).unwrap();
        let report = cycle(&b).unwrap().unwrap();
        assert_eq!((report.versions_received, report.two_heads), (1, 0));
    }

    #[test]
    fn a_clock_that_was_far_ahead_dates_only_what_was_written_then() {
        let (a, b, _store) = pair();
        let ahead = now_ms() + 10 * 24 * 3600 * 1000;
        write(&a, 1, ahead, "github.com/x/y", "note one");
        let index = Index::open(&a).unwrap();
        let next = index.next_hlc(now_ms(), None);
        write(&a, 2, next, "github.com/x/y", "note two");
        cycle(&a).unwrap();
        cycle(&b).unwrap();
        assert_eq!(sorted(&b, "note"), ["note two"]);
        // What replaces the record from then still comes after it.
        assert!(index.next_hlc(now_ms(), Some((ahead, 1))) > ahead);
        // An hour ahead is a clock like any other: order is kept.
        write(&a, 3, now_ms() + 3_600_000, "github.com/x/y", "note three");
        let index = Index::open(&a).unwrap();
        assert!(index.max_hlc() == ahead && index.next_hlc(ahead - 1, None) > ahead);
    }

    #[test]
    fn moving_a_session_does_not_send_a_second_repository_along() {
        let (a, _b, _store) = pair();
        for (id, project) in [(1u128, "local/1/code/game"), (2, "local/1/private/taxes")] {
            let v = Version {
                id,
                hlc: now_ms(),
                machine: machine(&a),
                kind: "config".into(),
                project: project.into(),
                session: "s1".into(),
                title: format!("note of {project}"),
                ..Version::default()
            };
            log::append(&a, v.machine, &[v]).unwrap();
        }
        let refused = crate::heads::move_session(&a, "s1", "github.com/me/game").unwrap_err();
        assert!(refused.contains("local/1/private/taxes"), "{refused}");
        crate::heads::move_record(&a, &crate::record::id_hex(2), "github.com/me/game").unwrap();
        let moved = crate::heads::move_session(&a, "s1", "github.com/me/game").unwrap();
        assert_eq!(moved.len(), 1);
    }

    #[test]
    fn a_change_of_store_loses_nothing_and_takes_nothing_twice() {
        let (a, b, _store) = pair();
        write(&a, 1, now_ms(), "github.com/x/y", "note one");
        cycle(&a).unwrap();
        cycle(&b).unwrap();
        write(&a, 2, now_ms() + 1, "github.com/x/y", "note two");
        let second = temp("store2");
        for dir in [&a, &b] {
            forget_store(dir);
            space::set_sync(dir, Some(&format!("folder {}", second.display()))).unwrap();
        }
        cycle(&a).unwrap();
        assert_eq!(packs(&second, &a).len(), 1);
        let report = cycle(&b).unwrap().unwrap();
        assert_eq!((report.versions_received, report.two_heads), (1, 0));
        assert_eq!(sorted(&b, "note"), ["note one", "note two"]);
    }

    #[test]
    fn a_cursor_of_the_version_before_is_read_as_nothing_taken() {
        let (a, b, _store) = pair();
        for n in 1..=3u64 {
            write(
                &a,
                n.into(),
                now_ms() + n,
                "github.com/x/y",
                &format!("note {n}"),
            );
            cycle(&a).unwrap();
        }
        // The old cursor had gone past everything and b has none of it.
        let file = state_file(&b, &format!("{PULLED_PREFIX}{:016x}", machine(&a)));
        write_state(&file, "3\n").unwrap();
        assert_eq!(cycle(&b).unwrap().unwrap().versions_received, 3);
        let taken = read_taken(&file).unwrap();
        assert_eq!(taken.len(), 3);
        assert_eq!(pulled(&b, machine(&a)), Some(3));
        assert_eq!(cycle(&b).unwrap().unwrap(), Report::default());

        // And the old list of sent segments, names alone, still holds.
        let names: Vec<String> = read_pushed(&a).unwrap().into_keys().collect();
        write_state(&state_file(&a, PUSHED), &(names.join("\n") + "\n")).unwrap();
        assert_eq!(cycle(&a).unwrap().unwrap().packs_sent, 0);
        assert!(!state_file(&a, MISSING).exists());
    }

    #[test]
    fn a_long_history_is_several_packs_and_each_segment_knows_all_of_its_own() {
        let (a, b, store) = pair();
        // The text sits in fields the size was once not counted by.
        let versions: Vec<Version> = (1..=5u64)
            .map(|n| Version {
                id: n.into(),
                hlc: now_ms() + n,
                machine: machine(&a),
                kind: "config".into(),
                origin: crate::record::CAPTURED.into(),
                project: "github.com/x/y".into(),
                title: format!("note {n}"),
                what: "Short.".into(),
                why: "w".repeat(PACK_BYTES * 2 / 5),
                ..Version::default()
            })
            .collect();
        log::append(&a, machine(&a), &versions).unwrap();
        write(&a, 6, now_ms() + 6, "github.com/x/y", "note 6");
        let report = cycle(&a).unwrap().unwrap();
        assert_eq!((report.packs_sent, report.versions_sent), (3, 6));
        let paths = packs(&store, &a);
        assert_eq!(paths.len(), 3);
        for path in &paths {
            let size = fs::metadata(path).unwrap().len();
            assert!(size <= PACK_BYTES as u64 + 1024, "{size}");
        }
        let seqs: Vec<u64> = paths
            .iter()
            .map(|path| {
                let stem = path.file_stem().unwrap().to_str().unwrap();
                u64::from_str_radix(stem, 16).unwrap()
            })
            .collect();
        let holds: Vec<Vec<u64>> = read_pushed(&a).unwrap().into_values().collect();
        assert!(holds.contains(&seqs) && holds.contains(&seqs[2..].to_vec()));
        assert_eq!(cycle(&b).unwrap().unwrap().versions_received, 6);
    }

    #[test]
    fn joining_waits_for_no_cycle_and_changes_nothing_while_one_runs() {
        let (a, b, _store) = pair();
        write(&b, 1, now_ms(), "github.com/x/y", "note one");
        cycle(&b).unwrap();
        rotate(&a).unwrap();
        let string = pair_show(&a).unwrap();
        let running = exclusive(&b).unwrap().unwrap();
        assert!(pair_join(&b, &mut string.as_bytes()).is_err());
        assert_eq!(Keys::load(&b).unwrap().unwrap().epoch, 1);
        assert_eq!(read_pushed(&b).unwrap().len(), 1);
        drop(running);
        pair_join(&b, &mut string.as_bytes()).unwrap();
        assert_eq!(cycle(&b).unwrap().unwrap().versions_sent, 1);
    }

    #[test]
    fn a_version_from_the_future_is_set_aside_until_its_time_has_come() {
        let (a, b, _store) = pair();
        write(&a, 1, now_ms(), "github.com/x/y", "written now");
        write(
            &a,
            2,
            now_ms() + 3 * 24 * 3600 * 1000,
            "github.com/x/y",
            "written in three days",
        );
        cycle(&a).unwrap().unwrap();
        let report = cycle(&b).unwrap().unwrap();
        assert_eq!((report.versions_received, report.set_aside), (1, 1));
        assert_eq!(titles(&b, "written"), ["written now"]);
        let report = pull_at(&b, time::now_secs() + 3 * 24 * 3600);
        assert_eq!((report.versions_received, report.set_aside), (1, 0));
        assert_eq!(sorted(&b, "written").len(), 2);
    }

    #[test]
    fn a_clock_that_was_behind_for_a_while_costs_nothing() {
        let (a, b, _store) = pair();
        write(&a, 1, now_ms(), "github.com/x/y", "note one");
        cycle(&a).unwrap().unwrap();
        let report = pull_at(&b, time::now_secs() - 3 * 24 * 3600);
        assert_eq!((report.versions_received, report.set_aside), (0, 1));
        assert_eq!(cycle(&b).unwrap().unwrap().versions_received, 1);
        // The other way round: tried under a clock that was far ahead.
        write(&a, 2, now_ms() + 1, "github.com/x/y", "note two");
        cycle(&a).unwrap().unwrap();
        let mut refused = Refused::default();
        let ahead = time::now_secs() + 9 * 24 * 3600;
        refused.tried(2, ahead - 2 * RETRY_SECS, false);
        refused.tried(2, ahead, false);
        let file = state_file(&b, &format!("{REFUSED_PREFIX}{:016x}", machine(&a)));
        refused.write(&file).unwrap();
        assert_eq!(cycle(&b).unwrap().unwrap().versions_received, 1);
        assert!(!file.exists());
    }

    #[cfg(unix)]
    #[test]
    fn links_in_a_folder_store_are_not_followed() {
        let store = temp("links");
        let folder = Folder::at(&store);
        folder.put_new("aa/bb/1.pack", b"x").unwrap();
        for n in 0..6 {
            std::os::unix::fs::symlink(&store, store.join(format!("aa/loop{n}"))).unwrap();
        }
        let names = folder.list("aa/").unwrap();
        assert_eq!(names.len(), 7, "the pack, and each link as a name");
        assert!(folder.get("aa/loop0").is_err());
    }

    #[test]
    fn a_pack_is_the_same_bytes_on_every_machine() {
        // Sealed once on the Mac with fixed keys and a fixed nonce. Any
        // machine must make these bytes and read them: this is what lets
        // two different operating systems share a space.
        let keys = Keys {
            space_id: [0x11; 16],
            epoch: 1,
            key: [0x22; KEY_LEN],
        };
        let header = Header {
            space_id: keys.space_id,
            machine: 7,
            seq: 3,
            epoch: 1,
            nonce: [0x33; NONCE_LEN],
        };
        let version = Version {
            id: 0xaaaa_0000_0000_0000_0000_0000_0000_0001,
            hlc: 1_795_500_000_000,
            machine: 7,
            kind: "config".into(),
            origin: crate::record::CAPTURED.into(),
            project: "github.com/example/shop-api".into(),
            title: "порт staging — 6432".into(),
            what: "The staging database listens on 6432.".into(),
            ..Version::default()
        };
        let bytes = seal_pack(&keys, &header, std::slice::from_ref(&version)).unwrap();
        assert_eq!(hex(&bytes), FIXED_PACK);
        let read = unpack(&keys, 7, 3, &bytes).unwrap();
        assert_eq!(read, [version]);
    }

    const FIXED_PACK: &str = concat!(
        "71756970752d7061636b20312031313131313131313131313131313131313131313131313131313131313131",
        "3120303030303030303030303030303030372033203120333333333333333333333333333333333333333333",
        "3333330a07b6af9a00011a076fcdaa7a27e534b214c75ae53b885dc33ee219c3ffee614a81938d3e9519eea6",
        "26cc5493e79e8cfab0ad99b9c6ae8d318b6234e8891e2a2a2fef5de5e7fee5a31278c66939207b3a7d5eb691",
        "a91a73394992eee3a28256cfd50a5f17f2398bed86b8c47675cd52166ec5bbae19a1b2763a7844886e8360b4",
        "71790dab5ec4ccb72dd89a9ccdf2fcaa7966cbe27fb11c33ece694d282b67dc48bf4f0f65f342efdaca4e1f3",
        "a2e07ddda686d3529ba3bdd99b7549e785577488a371de570d29c792af07a964314dcbb9c4f9b1250b6dc1e9",
        "be51fcb646ea56e12b2d162fab2b2731401e731d669c4fc93950092ce5404f321d9e53be41a584442872d3df",
        "86e7feda98db18e8e2f426ec70421a18f538498557ef392c63deca1302e07a73a5aa04bcd8e747",
    );

    #[test]
    fn a_pairing_string_carries_the_keys_and_a_wrong_one_is_not_taken() {
        let keys = Keys::new().unwrap();
        let string = keys.pairing();
        assert!(Keys::from_pairing(&format!("  {string}\n")) == Some(keys.clone()));
        let mut wrong = string.clone();
        let last = wrong.pop().unwrap();
        wrong.push(if last == '0' { '1' } else { '0' });
        assert!(Keys::from_pairing(&wrong).is_none());
        assert!(Keys::from_pairing("quipu-pair-1-abc").is_none());
        assert!(Keys::from_pairing("").is_none());

        // A space that has keys keeps them.
        let dir = space::init_in(&temp("solo"), "personal").unwrap();
        let own = pair_show(&dir).unwrap();
        assert_eq!(
            pair_show(&dir).unwrap(),
            own,
            "shown twice, the same string"
        );
        assert!(pair_join(&dir, &mut string.as_bytes()).is_err());
        assert!(pair_join(&dir, &mut own.as_bytes()).is_ok());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(dir.join(KEY_FILE))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
    }

    #[test]
    fn a_space_without_a_store_or_a_key_says_what_is_missing() {
        let dir = space::init_in(&temp("bare"), "personal").unwrap();
        assert!(cycle(&dir).unwrap_err().contains("no store"));
        assert!(standing(&dir).is_none());
        let mut config = fs::read_to_string(dir.join(space::CONFIG_FILE)).unwrap();
        config.push_str("sync = folder relative/path\n");
        fs::write(dir.join(space::CONFIG_FILE), &config).unwrap();
        assert!(cycle(&dir).unwrap_err().contains("full path"));
        fs::write(
            dir.join(space::CONFIG_FILE),
            config.replace("relative/path", &temp("s").display().to_string()),
        )
        .unwrap();
        assert!(cycle(&dir).unwrap_err().contains("no key"));
    }

    #[test]
    fn a_folder_stores_once_lists_by_prefix_and_takes_no_path_out_of_itself() {
        let folder = Folder {
            root: temp("folder"),
        };
        assert!(folder.put_new("aa/01/0001.pack", b"one").unwrap());
        assert!(!folder.put_new("aa/01/0001.pack", b"two").unwrap());
        assert_eq!(folder.get("aa/01/0001.pack").unwrap(), b"one");
        folder.put_new("aa/02/0001.pack", b"x").unwrap();
        folder.put_new("ab/01/0001.pack", b"x").unwrap();
        assert_eq!(
            folder.list("aa/").unwrap(),
            ["aa/01/0001.pack", "aa/02/0001.pack"]
        );
        assert_eq!(folder.list("aa/02/").unwrap(), ["aa/02/0001.pack"]);
        for bad in [
            "../x",
            "aa/../../x",
            "/etc/passwd",
            "aa//x",
            "aa/.hidden",
            "AA/x",
            "",
        ] {
            assert!(folder.put_new(bad, b"x").is_err(), "{bad}");
            assert!(folder.get(bad).is_err(), "{bad}");
        }
        folder.delete("aa/01/0001.pack").unwrap();
        folder.delete("aa/01/0001.pack").unwrap();
        assert!(folder.get("aa/01/0001.pack").is_err());
    }

    /// The epoch of every pack in a folder store.
    fn epochs(store: &Path) -> Vec<u32> {
        let remote = Folder::at(store);
        remote
            .list("")
            .unwrap()
            .iter()
            .filter(|name| name.ends_with(".pack"))
            .map(|name| {
                let bytes = remote.get(name).unwrap();
                let end = bytes.iter().position(|&b| b == b'\n').unwrap();
                Header::parse(std::str::from_utf8(&bytes[..=end]).unwrap())
                    .unwrap()
                    .epoch
            })
            .collect()
    }

    #[test]
    fn a_rotation_puts_everything_under_a_new_key_and_the_other_machine_takes_it_by_pairing_again()
    {
        let (a, b, store) = pair();
        write(&a, 1, now_ms(), "github.com/x/y", "staging port is 5432");
        write(&a, 2, now_ms(), "local/sketches", "kept on this machine");
        write(
            &b,
            3,
            now_ms(),
            "github.com/x/y",
            "deploy goes through the proxy",
        );
        cycle(&a).unwrap();
        cycle(&b).unwrap();
        cycle(&a).unwrap();
        assert!(epochs(&store).iter().all(|&e| e == 1));
        let before = epochs(&store).len();

        let done = rotate(&a).unwrap();
        assert_eq!(done.epoch, 2);
        assert_eq!(
            done.versions, 2,
            "both machines' records, not the local one"
        );
        assert_eq!(done.old_deleted, before);
        assert!(
            epochs(&store).iter().all(|&e| e == 2),
            "nothing of the old key is left"
        );
        assert!(!a.join(NEXT_KEY_FILE).exists());
        assert_eq!(Keys::load(&a).unwrap().unwrap().epoch, 2);
        assert_eq!(titles(&a, "staging port").len(), 1, "nothing lost here");

        // The other machine is refused, and says what to do.
        let refused = cycle(&b).unwrap().unwrap();
        assert!(
            refused.refused.iter().any(|r| r.contains("pair join")),
            "{:?}",
            refused.refused
        );
        // A string of the old key is not taken again once the new one is.
        let old_string = Keys::load(&b).unwrap().unwrap().pairing();
        let string = pair_show(&a).unwrap();
        pair_join(&b, &mut string.as_bytes()).unwrap();
        assert_eq!(Keys::load(&b).unwrap().unwrap().epoch, 2);
        assert!(
            pair_join(&b, &mut old_string.as_bytes()).is_err(),
            "an older key"
        );

        // And from then on it is one space again, in both directions.
        write(
            &b,
            4,
            now_ms(),
            "github.com/x/y",
            "written after the rotation",
        );
        let mine = cycle(&b).unwrap().unwrap();
        assert!(mine.refused.is_empty(), "{:?}", mine.refused);
        cycle(&a).unwrap();
        assert_eq!(titles(&a, "after the rotation").len(), 1);
        assert_eq!(titles(&b, "staging port").len(), 1);
        assert_eq!(titles(&b, "deploy proxy").len(), 1);
        assert!(epochs(&store).iter().all(|&e| e == 2));
        assert!(
            Folder::at(&store)
                .list("")
                .unwrap()
                .iter()
                .all(|name| !name.contains("kept")),
            "a local project never reaches the store"
        );

        // A rotation can be run again; and a stopped one is picked up.
        assert_eq!(rotate(&a).unwrap().epoch, 3);
        assert!(epochs(&store).iter().all(|&e| e == 3));
    }

    #[test]
    fn a_rotation_deletes_only_what_it_has_read() {
        let (a, b, store) = pair();
        for (n, title) in ["note one", "note two", "note three"].iter().enumerate() {
            write(
                &b,
                n as u128 + 1,
                now_ms() + n as u64,
                "github.com/x/y",
                title,
            );
            cycle(&b).unwrap();
        }
        // Dated too far ahead to be applied, but not to be kept.
        write(
            &b,
            4,
            now_ms() + 3 * 24 * 3600 * 1000,
            "github.com/x/y",
            "note four",
        );
        cycle(&b).unwrap();
        let broken = packs(&store, &b).remove(1);
        let bytes = fs::read(&broken).unwrap();
        fs::write(&broken, &bytes[..bytes.len() - 5]).unwrap();

        let done = rotate(&a).unwrap();
        assert_eq!((done.versions, done.old_deleted, done.left), (3, 3, 1));
        assert!(broken.exists(), "what did not open is still there");

        // A new machine finds everything that could be read, in its time.
        let c = space::init_in(&temp("c"), "personal").unwrap();
        space::set_sync(&c, Some(&format!("folder {}", store.display()))).unwrap();
        pair_join(&c, &mut pair_show(&a).unwrap().as_bytes()).unwrap();
        let report = cycle(&c).unwrap().unwrap();
        assert_eq!((report.versions_received, report.set_aside), (2, 1));
        assert_eq!(sorted(&c, "note"), ["note one", "note three"]);
        pull_at(&c, time::now_secs() + 3 * 24 * 3600);
        assert_eq!(sorted(&c, "note"), ["note four", "note one", "note three"]);

        // It does not start beside a running sync.
        let running = exclusive(&a).unwrap().unwrap();
        assert!(rotate(&a).is_err_and(|why| why.contains("running")));
        drop(running);
    }

    #[test]
    fn a_pairing_string_of_another_space_does_not_replace_a_key_and_rotation_needs_a_store() {
        let (a, _b, _store) = pair();
        let other = space::init_in(&temp("other"), "personal").unwrap();
        let foreign = pair_show(&other).unwrap();
        assert!(pair_join(&a, &mut foreign.as_bytes()).is_err());
        let lone = space::init_in(&temp("lone"), "personal").unwrap();
        assert!(rotate(&lone).is_err());
    }

    #[test]
    fn a_rotation_that_stopped_is_picked_up_with_the_key_it_had_made() {
        let (a, _b, store) = pair();
        write(&a, 1, now_ms(), "github.com/x/y", "staging port is 5432");
        cycle(&a).unwrap();
        // What a rotation leaves when it stops after making its key.
        let made = Keys::load(&a).unwrap().unwrap().rotated().unwrap();
        made.store_as(&a, NEXT_KEY_FILE).unwrap();
        let done = rotate(&a).unwrap();
        assert_eq!(done.epoch, 2);
        assert!(
            Keys::load(&a).unwrap().unwrap() == made,
            "the key that had been made is the one used"
        );
        assert!(epochs(&store).iter().all(|&e| e == 2));
        assert!(!a.join(NEXT_KEY_FILE).exists());
    }
}
