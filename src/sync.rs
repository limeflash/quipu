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

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use crate::bucket::{self, Bucket, BucketKeys};
use crate::record::{Version, fnv64};
use crate::seal::{self, KEY_LEN, NONCE_LEN};
use crate::{drain, log, newfile, space, time};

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
/// State files: the cursor into another machine's packs, and when the last
/// cycle ran.
const PULLED_PREFIX: &str = "pulled-";
const LAST_CYCLE: &str = "last";
const PACK_MAGIC: &str = "quipu-pack 1";
/// The largest object a store hands back: a pack is a few megabytes.
pub const MAX_OBJECT: u64 = 64 << 20;
/// A pack's plain text is cut here; a first sync of a long history is
/// several packs, none of them too big to hold in memory twice.
const PACK_BYTES: usize = 4 * 1024 * 1024;
/// A version dated further ahead than this is not applied (§6.3).
const FUTURE_SECS: u64 = 24 * 3600;
const PAIR_PREFIX: &str = "quipu-pair-1-";
/// A pairing string that also carries the bucket and its keys.
const PAIR_STORE_PREFIX: &str = "quipu-pair-2-";
/// A project that exists on one machine only is never synced (§6.2).
const LOCAL_PROJECT: &str = "local/";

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
                if entry.path().is_dir() {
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
        let tmp = space_dir.join(format!(".{file}.{:x}.tmp", time::random_u64()));
        newfile::write_private(&tmp, &body)?;
        fs::rename(&tmp, space_dir.join(file))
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

/// How long a pull waits on one pack of a machine before going past it: a
/// pack missing between two that are there (a synced drive still bringing
/// it), or one that does not open (written half by a writer that died).
const GAP_WAIT_SECS: u64 = 3600;
const BROKEN_WAIT_SECS: u64 = 3600;

/// True once the pull has been stopped at `seq` of a machine for `wait`
/// seconds. The first stop at a pack is noted with its time.
fn waited_long(file: &Path, seq: u64, now: u64, wait: u64) -> bool {
    let since = read_lines(file).ok().and_then(|lines| {
        let (at, secs) = lines.first()?.split_once(' ')?;
        (at.parse::<u64>().ok()? == seq).then(|| secs.parse::<u64>().ok())?
    });
    match since {
        Some(since) => now.saturating_sub(since) >= wait,
        None => {
            let _ = write_state(file, &format!("{seq} {now}\n"));
            false
        }
    }
}

fn io_text(e: io::Error) -> String {
    e.to_string()
}

/// Publishes the segments this machine wrote and has not published.
fn push(
    space_dir: &Path,
    store: &dyn Remote,
    keys: &Keys,
    machine: u64,
    report: &mut Report,
) -> Result<(), String> {
    let pushed_file = state_file(space_dir, "pushed");
    let pushed = read_lines(&pushed_file).map_err(io_text)?;
    // Looked up once per segment of this machine: a set, not the list.
    let already: std::collections::HashSet<&String> = pushed.iter().collect();
    // A compacted segment is new when any original it holds is: pushed
    // whole, its versions already sent change nothing over there.
    let new: Vec<log::Segment> = log::own_listing(space_dir, machine)
        .map_err(io_text)?
        .into_iter()
        .filter(|segment| segment.originals.iter().any(|o| !already.contains(o)))
        .collect();
    if new.is_empty() {
        return Ok(());
    }

    // The next number is one past the highest this machine has in the
    // store, so a machine whose state was lost does not reuse a number.
    let prefix = format!("{}/{machine:016x}/", hex(&keys.space_id));
    let mut seq = store
        .list(&prefix)
        .map_err(io_text)?
        .iter()
        .filter_map(|name| pack_seq(name))
        .max()
        .map_or(1, |highest| highest + 1);

    let mut batch: Vec<Version> = Vec::new();
    let mut batch_bytes = 0;
    let mut batch_segments: Vec<String> = Vec::new();
    let mut done: Vec<String> = Vec::new();
    let mut send = |batch: &mut Vec<Version>,
                    segments: &mut Vec<String>,
                    report: &mut Report|
     -> Result<(), String> {
        if !batch.is_empty() {
            loop {
                let bytes = pack(keys, machine, seq, batch)?;
                let stored = store
                    .put_new(&pack_name(&keys.space_id, machine, seq), &bytes)
                    .map_err(io_text)?;
                seq += 1;
                if stored {
                    break;
                }
            }
            report.packs_sent += 1;
            report.versions_sent += batch.len();
            batch.clear();
        }
        // Recorded only after the pack is in the store: a cycle that dies
        // in between sends these versions again, which changes nothing.
        done.append(segments);
        write_state(&pushed_file, &{
            let mut all = pushed.clone();
            all.extend(done.iter().cloned());
            all.join("\n") + "\n"
        })
        .map_err(io_text)
    };
    for segment in new {
        let versions = match log::read_segment(&segment.path) {
            Ok((versions, _)) => versions,
            // Compacted away since the listing: the next cycle sends the
            // segment that holds it now.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(io_text(e)),
        };
        for version in versions {
            if version.project.starts_with(LOCAL_PROJECT) {
                continue;
            }
            batch_bytes += version.what.len() + version.title.len() + 512;
            batch.push(version);
        }
        batch_segments.extend(segment.originals);
        if batch_bytes >= PACK_BYTES {
            send(&mut batch, &mut batch_segments, report)?;
            batch_bytes = 0;
        }
    }
    send(&mut batch, &mut batch_segments, report)
}

/// The number in `<space>/<machine>/<seq>.pack`.
fn pack_seq(name: &str) -> Option<u64> {
    let file = name.rsplit('/').next()?;
    // A name near the top of the range is never ours: taking it would make
    // the next number overflow.
    u64::from_str_radix(file.strip_suffix(&format!(".{PACK_EXT}"))?, 16)
        .ok()
        .filter(|seq| *seq < 1 << 62)
}

static PROGRESS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Makes the next cycles say, on the error stream, how far a pull has got.
/// Only `quipu sync` turns it on: a sync started by a hook has nobody to read it.
pub fn show_progress(on: bool) {
    PROGRESS.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Takes the packs of the other machines, each machine's in order.
fn pull(
    space_dir: &Path,
    store: &dyn Remote,
    keys: &Keys,
    machine: u64,
    now: u64,
    report: &mut Report,
) -> Result<(), String> {
    let space = hex(&keys.space_id);
    let names = store.list(&format!("{space}/")).map_err(io_text)?;
    note_platforms(space_dir, &names, machine);
    let mut machines: Vec<u64> = names
        .iter()
        .filter_map(|name| u64::from_str_radix(name.split('/').nth(1)?, 16).ok())
        .filter(|&m| m != machine)
        .collect();
    machines.sort_unstable();
    machines.dedup();

    let talk = PROGRESS.load(std::sync::atomic::Ordering::Relaxed);
    let mut total = 0usize;
    let mut first_time = true;
    if talk {
        for &other in &machines {
            let cursor: u64 = read_lines(&state_file(
                space_dir,
                &format!("{PULLED_PREFIX}{other:016x}"),
            ))
            .ok()
            .and_then(|lines| lines.first().and_then(|l| l.trim().parse().ok()))
            .unwrap_or(0);
            first_time &= cursor == 0;
            let prefix = format!("{space}/{other:016x}/");
            total += names
                .iter()
                .filter(|n| n.starts_with(&prefix))
                .filter_map(|n| pack_seq(n))
                .filter(|&seq| seq > cursor)
                .count();
        }
        if total > 0 {
            eprintln!(
                "quipu: {total} pack(s) to take from the store{}",
                if first_time {
                    "; the first time this can take a few minutes"
                } else {
                    ""
                }
            );
        }
    }
    let mut taken = 0usize;
    for other in machines {
        let cursor_file = state_file(space_dir, &format!("{PULLED_PREFIX}{other:016x}"));
        let mut cursor: u64 = read_lines(&cursor_file)
            .map_err(io_text)?
            .first()
            .and_then(|line| line.trim().parse().ok())
            .unwrap_or(0);
        let prefix = format!("{space}/{other:016x}/");
        let mut seqs: Vec<u64> = names
            .iter()
            .filter(|name| name.starts_with(&prefix))
            .filter_map(|name| pack_seq(name))
            .filter(|&seq| seq > cursor)
            .collect();
        seqs.sort_unstable();
        let stuck_file = state_file(space_dir, &format!("stuck-{other:016x}"));
        // While packs already taken are still listed, no rotation removed
        // any: a gap right after the cursor is then a late pack too.
        let kept_old = names
            .iter()
            .filter(|name| name.starts_with(&prefix))
            .filter_map(|name| pack_seq(name))
            .any(|seq| seq <= cursor);
        let mut previous: Option<u64> = (cursor > 0 && kept_old).then_some(cursor);
        for seq in seqs {
            // A gap before the first pack listed is packs a rotation
            // removed. A gap between two listed ones is a pack that is not
            // there yet: going past it would skip it for good, so the pull
            // waits for it, for a while.
            if let Some(before) = previous
                && seq > before + 1
                && !waited_long(&stuck_file, before + 1, now, GAP_WAIT_SECS)
            {
                report.refused.push(format!(
                    "{}: not in the store yet; waiting for it",
                    pack_name(&keys.space_id, other, before + 1)
                ));
                break;
            }
            previous = Some(seq);
            let name = pack_name(&keys.space_id, other, seq);
            let bytes = store.get(&name).map_err(io_text)?;
            let versions = match unpack(keys, other, seq, &bytes) {
                Ok(versions) => versions,
                Err(why) => {
                    // Nothing after a pack that cannot be taken is taken
                    // either: its machine's later packs may build on it.
                    // But one that stays broken for an hour was left half
                    // written, or planted, and will never be whole: it is
                    // gone past.
                    // Sealed under a newer key (a rotation elsewhere) is not
                    // broken: it waits, however long, for pairing again.
                    let newer_key = bytes
                        .iter()
                        .position(|&b| b == b'\n')
                        .and_then(|end| std::str::from_utf8(&bytes[..=end]).ok())
                        .and_then(Header::parse)
                        .is_some_and(|header| header.epoch > keys.epoch);
                    if !newer_key && waited_long(&stuck_file, seq, now, BROKEN_WAIT_SECS) {
                        report
                            .refused
                            .push(format!("{name}: {why}; gone past after an hour"));
                        cursor = seq;
                        write_state(&cursor_file, &format!("{cursor}\n")).map_err(io_text)?;
                        continue;
                    }
                    report.refused.push(format!("{name}: {why}"));
                    break;
                }
            };
            let limit = (now + FUTURE_SECS) * 1000;
            let (kept, ahead): (Vec<Version>, Vec<Version>) =
                versions.into_iter().partition(|v| v.hlc <= limit);
            report.set_aside += ahead.len();
            // Before they enter the log: an edit made over there without
            // knowledge of one made here is noted, not silently ranked.
            if let Ok(index) = crate::index::Index::open(space_dir) {
                report.two_heads +=
                    crate::heads::note(space_dir, &index, &kept, now).map_err(io_text)?;
            }
            if !kept.is_empty()
                && log::adopt(space_dir, other, &format!("sync-{seq:016x}"), &kept)
                    .map_err(io_text)?
            {
                report.versions_received += kept.len();
            }
            report.packs_received += 1;
            taken += 1;
            if talk {
                eprintln!(
                    "quipu: pack {taken} of {total} taken ({} versions so far)",
                    report.versions_received
                );
            }
            cursor = seq;
            write_state(&cursor_file, &format!("{cursor}\n")).map_err(io_text)?;
        }
    }
    Ok(())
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
    let Some(_lock) = drain::Lock::take(&space_dir.join(LOCK_FILE)).map_err(io_text)? else {
        return Ok(None);
    };
    let mut report = Report::default();
    let started = time::now_secs();
    push(space_dir, &*store, &keys, config.machine_id, &mut report)?;
    announce_platform(space_dir, &*store, &keys, config.machine_id);
    pull(
        space_dir,
        &*store,
        &keys,
        config.machine_id,
        time::now_secs(),
        &mut report,
    )?;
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
        pushed: read_lines(&state_file(space_dir, "pushed")).map_or(0, |lines| lines.len()),
    })
}

/// What a rotation did.
pub struct Rotation {
    pub epoch: u32,
    pub packs_written: usize,
    pub versions: usize,
    pub old_deleted: usize,
}

/// `quipu rotate`: a new key for the space (§7.3). Everything this machine
/// holds is written to the store again under the new key, one pack set for
/// each author so that a pack still holds only its own machine's versions;
/// then the packs sealed with an older key are deleted; then the new key is
/// put in place. The other machines are refused until they take the new
/// pairing string with `quipu pair join`. The new key is kept in a file of
/// its own until the end, so a rotation that stopped can be run again.
pub fn rotate(space_dir: &Path) -> Result<Rotation, String> {
    // What the others published goes in first: after this their packs are
    // deleted, and what only they hold would be gone.
    cycle(space_dir)?;
    let config = space::read_config(space_dir)
        .map_err(|e| format!("the space's config cannot be read: {e}"))?;
    let store = remote(space_dir, &config.sync)?.ok_or("this space has no store")?;
    let old = Keys::load(space_dir)
        .map_err(io_text)?
        .ok_or("this space has no key yet")?;
    let Some(_lock) = exclusive(space_dir).map_err(io_text)? else {
        return Err("a sync of this space is running; try again in a moment".into());
    };
    let next = match Keys::load_file(space_dir, NEXT_KEY_FILE).map_err(io_text)? {
        Some(next) if next.space_id == old.space_id && next.epoch == old.epoch + 1 => next,
        _ => {
            let next = old.rotated().map_err(|e| e.to_string())?;
            next.store_as(space_dir, NEXT_KEY_FILE).map_err(io_text)?;
            next
        }
    };

    let space = hex(&old.space_id);
    let before = store.list(&format!("{space}/")).map_err(io_text)?;
    let top = |machine: u64| -> u64 {
        let prefix = format!("{space}/{machine:016x}/");
        before
            .iter()
            .filter(|name| name.starts_with(&prefix))
            .filter_map(|name| pack_seq(name))
            .max()
            .unwrap_or(0)
    };

    // Every version this machine holds, by the machine that wrote it.
    let mut by_author: std::collections::BTreeMap<u64, Vec<Version>> = Default::default();
    let mut seen = std::collections::HashSet::new();
    let mut all: Vec<Version> = Vec::new();
    log::visit(space_dir, &|_| false, &mut |_, read| {
        all.extend(log::decode(&read?).0);
        Ok(())
    })
    .map_err(io_text)?;
    {
        let versions = all;
        for version in versions {
            if version.project.starts_with(LOCAL_PROJECT)
                || !seen.insert((version.id, version.hlc, version.machine))
            {
                continue;
            }
            by_author.entry(version.machine).or_default().push(version);
        }
    }

    let mut rotation = Rotation {
        epoch: next.epoch,
        packs_written: 0,
        versions: 0,
        old_deleted: 0,
    };
    for (author, versions) in &by_author {
        let mut seq = top(*author) + 1;
        let mut chunk: Vec<Version> = Vec::new();
        let mut bytes = 0;
        let mut flush = |chunk: &mut Vec<Version>, seq: &mut u64| -> Result<(), String> {
            if chunk.is_empty() {
                return Ok(());
            }
            loop {
                let sealed = pack(&next, *author, *seq, chunk)?;
                let stored = store
                    .put_new(&pack_name(&next.space_id, *author, *seq), &sealed)
                    .map_err(io_text)?;
                *seq += 1;
                if stored {
                    break;
                }
            }
            rotation.packs_written += 1;
            rotation.versions += chunk.len();
            chunk.clear();
            Ok(())
        };
        for version in versions {
            bytes += version.what.len() + version.title.len() + 512;
            chunk.push(version.clone());
            if bytes >= PACK_BYTES {
                flush(&mut chunk, &mut seq)?;
                bytes = 0;
            }
        }
        flush(&mut chunk, &mut seq)?;
    }

    // Only now what was sealed with an older key goes: its header says which.
    for name in &before {
        let Ok(bytes) = store.get(name) else { continue };
        let older = bytes
            .iter()
            .position(|&b| b == b'\n')
            .and_then(|end| std::str::from_utf8(&bytes[..=end]).ok())
            .and_then(Header::parse)
            .is_some_and(|header| header.epoch < next.epoch);
        if older {
            store.delete(name).map_err(io_text)?;
            rotation.old_deleted += 1;
        }
    }
    // The new key takes its place; the file of the old one is replaced whole.
    fs::rename(space_dir.join(NEXT_KEY_FILE), space_dir.join(KEY_FILE)).map_err(io_text)?;
    Ok(rotation)
}

/// The number of the last pack taken from another machine.
pub fn pulled(space_dir: &Path, machine: u64) -> Option<u64> {
    read_lines(&state_file(
        space_dir,
        &format!("{PULLED_PREFIX}{machine:016x}"),
    ))
    .ok()?
    .first()?
    .trim()
    .parse()
    .ok()
}

/// Holds the space's sync lock, so no cycle runs while a store is changed:
/// a cycle that was already running would write its old cursors back over
/// the cleared ones. `None` when a cycle holds it now.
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
        drain::start_own_command("sync", space_name);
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
    match Keys::load(space_dir).map_err(io_text)? {
        Some(mine) if mine == keys => {}
        // The same space after `quipu rotate` elsewhere: the key is replaced,
        // and what this machine published is published again under it (the
        // old packs are gone from the store).
        Some(mine) if mine.space_id == keys.space_id && keys.epoch > mine.epoch => {
            let _ = fs::remove_file(state_file(space_dir, "pushed"));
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
    fn pair() -> (PathBuf, PathBuf, PathBuf) {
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

    fn machine(dir: &Path) -> u64 {
        space::read_config(dir).unwrap().machine_id
    }

    fn write(dir: &Path, id: u128, hlc: u64, project: &str, title: &str) {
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
        let name = pack_name(&keys.space_id, machine(&a), 1);
        let path = store.join(&name);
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
        fs::write(&path, pack(&keys, machine(&a), 1, &[version]).unwrap()).unwrap();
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

    #[test]
    fn a_late_pack_is_waited_for_and_a_broken_one_is_gone_past_after_an_hour() {
        let (a, b, store) = pair();
        for (n, title) in ["one", "two", "three"].into_iter().enumerate() {
            write(
                &a,
                n as u128 + 1,
                now_ms() + n as u64,
                "github.com/x/y",
                title,
            );
            cycle(&a).unwrap().unwrap();
        }
        let keys = Keys::load(&a).unwrap().unwrap();
        let path = |seq| store.join(pack_name(&keys.space_id, machine(&a), seq));
        let aside = store.join("aside");

        // The second is not there yet: the third waits for it.
        fs::rename(path(2), &aside).unwrap();
        let report = cycle(&b).unwrap().unwrap();
        assert_eq!(report.versions_received, 1, "{:?}", report.refused);
        assert!(report.refused[0].contains("not in the store yet"));
        fs::rename(&aside, path(2)).unwrap();
        assert_eq!(cycle(&b).unwrap().unwrap().versions_received, 2);

        // A pack that does not open stops the pull, until it has for an hour.
        write(&a, 4, now_ms() + 10, "github.com/x/y", "four");
        cycle(&a).unwrap().unwrap();
        write(&a, 5, now_ms() + 11, "github.com/x/y", "five");
        cycle(&a).unwrap().unwrap();
        fs::write(path(4), b"half a pack").unwrap();
        assert_eq!(cycle(&b).unwrap().unwrap().versions_received, 0);
        assert_eq!(cycle(&b).unwrap().unwrap().versions_received, 0);
        let stuck = state_file(&b, &format!("stuck-{:016x}", machine(&a)));
        write_state(&stuck, "4 0\n").unwrap();
        let report = cycle(&b).unwrap().unwrap();
        assert_eq!(report.versions_received, 1);
        assert!(report.refused[0].contains("gone past"));
        assert!(titles(&b, "five").contains(&"five".to_string()));
    }

    #[test]
    fn a_version_from_the_future_is_set_aside_and_the_rest_of_its_pack_is_kept() {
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
        // However long it waits, a pack of a newer key is never gone past.
        for entry in fs::read_dir(b.join(STATE_DIR)).unwrap().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if let Some(machine) = name.strip_prefix("stuck-") {
                let seq: u64 = fs::read_to_string(entry.path())
                    .unwrap()
                    .split(' ')
                    .next()
                    .unwrap()
                    .parse()
                    .unwrap();
                write_state(&entry.path(), &format!("{seq} 0\n")).unwrap();
                assert!(!machine.is_empty());
            }
        }
        let again = cycle(&b).unwrap().unwrap();
        assert!(
            again.refused.iter().all(|r| !r.contains("gone past")),
            "{:?}",
            again.refused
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
