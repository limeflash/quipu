//! An S3-compatible bucket as a store (§6.1), and the check of any store.
//!
//! Every request is the system `curl`, which also signs it (`aws-sigv4`):
//! no signing and no hashing is written here. Everything curl is told —
//! the address, the keys, the file to send — goes to it on its standard
//! input, so nothing of it shows in the list of processes.
//!
//! Checked here against a stand-in for a bucket that the tests run on this
//! machine. Not checked against a real provider yet: that needs a bucket.

use std::cell::Cell;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use crate::sync::Remote;
use crate::{chain, newfile, time};

/// The file beside a space's key that holds the bucket's keys.
pub const KEY_FILE: &str = "store.key";
/// Seconds curl is given to connect; a request may take as long as it keeps
/// moving (at least 2 KB a second, over any 30 seconds) up to an hour.
const CONNECT_SECS: u32 = 10;
const REQUEST_SECS: u32 = 3600;

/// Why a request to the bucket did not do what it was asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trouble {
    /// No `curl` on this machine, or one too old to sign a request.
    NoCurl,
    /// The address did not answer.
    Unreachable,
    /// The bucket did not take the keys.
    Keys,
    /// The keys are taken, and this request is not allowed with them.
    Denied,
    /// There is no bucket by this name at the address.
    NoBucket,
    Other,
}

impl Trouble {
    /// The word the interface is told.
    pub fn word(self) -> &'static str {
        match self {
            Trouble::Keys | Trouble::Denied => "keys",
            Trouble::NoBucket => "gone",
            Trouble::Unreachable => "network",
            Trouble::NoCurl | Trouble::Other => "other",
        }
    }
}

#[derive(Debug)]
struct Failed {
    trouble: Trouble,
    text: String,
}

impl std::fmt::Display for Failed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text)
    }
}

impl std::error::Error for Failed {}

thread_local! {
    /// The trouble of the last failed request on this thread: a cycle turns
    /// errors into text on its way up, and whoever reports it still wants
    /// to know which kind it was.
    static LAST: Cell<Option<Trouble>> = const { Cell::new(None) };
}

/// Forgets the last trouble; called before a run whose trouble is wanted.
pub fn forget_trouble() {
    LAST.with(|last| last.set(None));
}

pub fn last_trouble() -> Option<Trouble> {
    LAST.with(Cell::get)
}

fn failed(trouble: Trouble, text: impl Into<String>) -> io::Error {
    LAST.with(|last| last.set(Some(trouble)));
    io::Error::other(Failed {
        trouble,
        text: text.into(),
    })
}

/// The kind of trouble an error from a store is, if it came from a bucket.
pub fn trouble_of(error: &io::Error) -> Option<Trouble> {
    error
        .get_ref()
        .and_then(|inner| inner.downcast_ref::<Failed>())
        .map(|f| f.trouble)
}

/// The two keys of a bucket. Never printed: there is no `Debug`.
#[derive(Clone, PartialEq, Eq)]
pub struct BucketKeys {
    pub access_key: String,
    pub secret: String,
}

/// A key is one line of visible characters with nothing curl's config
/// reads as its own.
fn plain_key(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 512
        && text
            .bytes()
            .all(|b| b.is_ascii_graphic() && b != b'"' && b != b'\\')
}

impl BucketKeys {
    /// The keys as typed, or what is wrong with them.
    pub fn new(access_key: &str, secret: &str) -> Result<BucketKeys, String> {
        let (access_key, secret) = (access_key.trim(), secret.trim());
        if !plain_key(access_key) || access_key.contains(':') {
            return Err("the access key ID is empty or has characters a key cannot have".into());
        }
        if !plain_key(secret) {
            return Err(
                "the secret access key is empty or has characters a key cannot have".into(),
            );
        }
        Ok(BucketKeys {
            access_key: access_key.to_string(),
            secret: secret.to_string(),
        })
    }

    /// The keys of a space's bucket, or `None` when none were stored.
    pub fn load(space_dir: &Path) -> io::Result<Option<BucketKeys>> {
        let text = match fs::read_to_string(space_dir.join(KEY_FILE)) {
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
        match (field("access_key"), field("secret")) {
            (Some(access_key), Some(secret)) => BucketKeys::new(access_key, secret)
                .map(Some)
                .map_err(|_| unreadable()),
            _ => Err(unreadable()),
        }
    }

    /// Writes the keys where only the owner can read them.
    pub fn store(&self, space_dir: &Path) -> io::Result<()> {
        let body = format!(
            "access_key = {}\nsecret = {}\n",
            self.access_key, self.secret
        );
        let tmp = space_dir.join(format!(".{KEY_FILE}.{:x}.tmp", time::random_u64()));
        newfile::write_private(&tmp, &body)?;
        fs::rename(&tmp, space_dir.join(KEY_FILE))
    }

    pub fn remove(space_dir: &Path) -> io::Result<()> {
        match fs::remove_file(space_dir.join(KEY_FILE)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }

    /// The end of the access key ID, to tell one key from another on a page.
    pub fn tail(&self) -> String {
        let chars: Vec<char> = self.access_key.chars().collect();
        chars[chars.len().saturating_sub(4)..].iter().collect()
    }
}

fn unreadable() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("{KEY_FILE} cannot be read as a bucket's keys"),
    )
}

/// A bucket at an S3-compatible provider.
pub struct Bucket {
    /// `https://host[:port]`, no slash at its end.
    endpoint: String,
    bucket: String,
    region: String,
    /// Empty, or a path inside the bucket that ends with a slash.
    prefix: String,
    keys: BucketKeys,
    /// Where what is sent and received lies for the length of one request.
    scratch: PathBuf,
}

/// An address on this machine: the only kind that may be plain `http`,
/// which is what the tests' stand-in speaks.
fn loopback(endpoint: &str) -> bool {
    endpoint.strip_prefix("http://").is_some_and(|rest| {
        let host = rest.rsplit_once(':').map_or(rest, |(host, _)| host);
        host == "127.0.0.1" || host == "localhost"
    })
}

/// The address as it is used, or what is wrong with it.
pub fn checked_endpoint(endpoint: &str) -> Result<String, String> {
    let endpoint = endpoint.trim().trim_end_matches('/');
    let rest = endpoint
        .strip_prefix("https://")
        .or_else(|| {
            endpoint
                .strip_prefix("http://")
                .filter(|_| loopback(endpoint))
        })
        .ok_or("the endpoint must start with https://")?;
    let plain = !rest.is_empty()
        && rest
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b':'));
    if plain {
        Ok(endpoint.to_string())
    } else {
        Err("the endpoint is a host name and nothing after it, like https://s3.example.com".into())
    }
}

pub fn checked_bucket(bucket: &str) -> Result<String, String> {
    let bucket = bucket.trim();
    let plain = (3..=63).contains(&bucket.len())
        && bucket
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'.');
    if plain {
        Ok(bucket.to_string())
    } else {
        Err("a bucket name is 3 to 63 lower-case letters, digits, dots and dashes".into())
    }
}

pub fn checked_region(region: &str) -> Result<String, String> {
    let region = region.trim();
    if region.is_empty() {
        return Ok("auto".into());
    }
    let plain = region.len() <= 64
        && region
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-');
    if plain {
        Ok(region.to_string())
    } else {
        Err("a region is letters, digits and dashes, like eu-central-1".into())
    }
}

/// A prefix is folders inside the bucket; it is kept with one slash at its
/// end, or empty.
pub fn checked_prefix(prefix: &str) -> Result<String, String> {
    let prefix = prefix.trim().trim_matches('/');
    if prefix.is_empty() {
        return Ok(String::new());
    }
    let plain = prefix.len() <= 200
        && prefix.split('/').all(|part| {
            !part.is_empty()
                && !part.starts_with('.')
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        });
    if plain {
        Ok(format!("{prefix}/"))
    } else {
        Err("a prefix is folder names of letters, digits, dashes and dots".into())
    }
}

/// A value inside the double quotes of a line of curl's config.
fn quoted(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Every byte outside the unreserved set, as `%XX`.
fn percent(value: &str) -> String {
    let mut out = String::new();
    for b in value.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The text between `<tag>` and `</tag>`, every time it occurs, with the
/// five entities of XML read back.
fn xml_values(xml: &str, tag: &str) -> Vec<String> {
    let (open, close) = (format!("<{tag}>"), format!("</{tag}>"));
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(start) = rest.find(&open) {
        let after = &rest[start + open.len()..];
        let Some(end) = after.find(&close) else { break };
        out.push(
            after[..end]
                .replace("&lt;", "<")
                .replace("&gt;", ">")
                .replace("&quot;", "\"")
                .replace("&apos;", "'")
                .replace("&amp;", "&"),
        );
        rest = &after[end + close.len()..];
    }
    out
}

/// What one request came to.
struct Answer {
    status: u16,
    body: Vec<u8>,
}

/// What curl's own failure means. `None`: curl did its part.
fn curl_trouble(exit: Option<i32>, stderr: &str) -> Option<(Trouble, String)> {
    let said = stderr.trim().lines().last().unwrap_or("").trim();
    match exit {
        Some(0) => None,
        // 2: curl does not know the option. 4: it does, but its library was
        // built without it, as in the small curl of some Linux systems.
        Some(2 | 4) => Some((
            Trouble::NoCurl,
            "the curl on this machine cannot sign a request to a bucket (it needs a full curl, 7.75 or newer)"
                .into(),
        )),
        Some(5 | 6 | 7 | 28 | 35 | 52 | 56 | 60) => Some((
            Trouble::Unreachable,
            format!("the address did not answer ({said})"),
        )),
        None => Some((
            Trouble::Unreachable,
            "the address did not answer in time".into(),
        )),
        Some(code) => Some((Trouble::Other, format!("curl stopped with {code}: {said}"))),
    }
}

/// What a status the request did not hope for means.
fn status_trouble(status: u16, body: &[u8], writing: bool) -> (Trouble, String) {
    let text = String::from_utf8_lossy(body);
    let code = xml_values(&text, "Code")
        .into_iter()
        .next()
        .unwrap_or_default();
    let shown = if code.is_empty() {
        format!("{status}")
    } else {
        format!("{status} {code}")
    };
    // The bucket lives somewhere else than this address and region.
    if matches!(status, 301 | 307 | 308)
        || matches!(
            code.as_str(),
            "PermanentRedirect"
                | "AuthorizationHeaderMalformed"
                | "IllegalLocationConstraintException"
        )
    {
        return (
            Trouble::Other,
            format!(
                "the bucket is not at this endpoint or region ({shown}): check both against the provider's page"
            ),
        );
    }
    let trouble = match (status, code.as_str()) {
        (404, "NoSuchBucket") => Trouble::NoBucket,
        (401, _) => Trouble::Keys,
        (
            403,
            "InvalidAccessKeyId"
            | "SignatureDoesNotMatch"
            | "InvalidToken"
            | "ExpiredToken"
            | "TokenRefreshRequired"
            | "Unauthorized",
        ) => Trouble::Keys,
        (403, _) if writing => Trouble::Denied,
        (403, _) => Trouble::Keys,
        _ => Trouble::Other,
    };
    let text = match trouble {
        Trouble::NoBucket => format!("there is no bucket by this name at the address ({shown})"),
        Trouble::Keys => format!("the bucket did not take the keys ({shown})"),
        Trouble::Denied => format!("the bucket refused the request with these keys ({shown})"),
        _ => format!("the bucket answered {shown}"),
    };
    (trouble, text)
}

enum Send<'a> {
    Get,
    Put(&'a [u8]),
    Delete,
}

impl Bucket {
    pub fn new(
        endpoint: &str,
        bucket: &str,
        region: &str,
        prefix: &str,
        keys: BucketKeys,
        scratch: &Path,
    ) -> Result<Bucket, String> {
        Ok(Bucket {
            endpoint: checked_endpoint(endpoint)?,
            bucket: checked_bucket(bucket)?,
            region: checked_region(region)?,
            prefix: checked_prefix(prefix)?,
            keys,
            scratch: scratch.to_path_buf(),
        })
    }

    fn object(&self, name: &str) -> io::Result<String> {
        Ok(format!(
            "{}/{}/{}{}",
            self.endpoint,
            self.bucket,
            self.prefix,
            crate::sync::checked(name)?
        ))
    }

    /// One request. The answer's body comes back through a file of its own,
    /// so a pack is taken byte for byte.
    fn request(&self, url: &str, send: Send) -> io::Result<Answer> {
        fs::create_dir_all(&self.scratch)?;
        // What a killed request left: nothing here is older than a request
        // can last.
        newfile::sweep(&self.scratch, u64::from(REQUEST_SECS) * 4, |_| false);
        let stem = format!("{}-{:x}", std::process::id(), time::random_u64());
        // Curl runs inside the scratch folder and is told plain file names:
        // a folder with non-ASCII characters in its path (a user name, on
        // Windows) never has to pass through curl.
        let (answer_name, body_name) = (format!("answer-{stem}"), format!("body-{stem}"));
        let answer = self.scratch.join(&answer_name);
        let body = self.scratch.join(&body_name);
        let mut config = format!(
            "url = \"{}\"\nuser = \"{}:{}\"\naws-sigv4 = \"aws:amz:{}:s3\"\noutput = \"{}\"\n",
            quoted(url),
            quoted(&self.keys.access_key),
            quoted(&self.keys.secret),
            quoted(&self.region),
            quoted(&answer_name),
        );
        config.push_str(&format!(
            "silent\nshow-error\ngloboff\nconnect-timeout = {CONNECT_SECS}\nmax-time = {REQUEST_SECS}\nspeed-limit = 2048\nspeed-time = 30\nmax-redirs = 0\nmax-filesize = {}\nproto = \"{}\"\nwrite-out = \"%{{http_code}}\"\n",
            crate::sync::MAX_OBJECT,
            if loopback(&self.endpoint) { "=http,https" } else { "=https" }
        ));
        match send {
            Send::Get => {}
            Send::Delete => config.push_str("request = \"DELETE\"\n"),
            Send::Put(bytes) => {
                // Sent as data, not as an upload: curl then has the whole
                // body in hand and signs what it sends. A pack is a few
                // megabytes at most.
                let mut options = fs::OpenOptions::new();
                options.write(true).create_new(true);
                #[cfg(unix)]
                {
                    use std::os::unix::fs::OpenOptionsExt;
                    options.mode(0o600);
                }
                io::Write::write_all(&mut options.open(&body)?, bytes)?;
                config.push_str(&format!(
                    "request = \"PUT\"\ndata-binary = \"@{}\"\nheader = \"Content-Type: application/octet-stream\"\nheader = \"If-None-Match: *\"\nheader = \"Expect:\"\n",
                    quoted(&body_name)
                ));
            }
        }
        let mut curl = Command::new("curl");
        // `-q` first: a curlrc of the person's must not change the request.
        curl.args(["-q", "--config", "-"])
            .current_dir(&self.scratch);
        let ran = chain::run(
            curl,
            config.as_bytes(),
            Duration::from_secs(u64::from(REQUEST_SECS) + 10),
        );
        let received = fs::read(&answer).unwrap_or_default();
        let _ = fs::remove_file(&answer);
        let _ = fs::remove_file(&body);
        let (exit, out, err) = match ran {
            Ok(ran) => ran,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Err(failed(
                    Trouble::NoCurl,
                    "there is no curl on this machine; a bucket is reached through it",
                ));
            }
            Err(e) => return Err(e),
        };
        // Larger than the limit above: something wrong with this one object,
        // not with the bucket.
        const TOO_LARGE: i32 = 63;
        if exit == Some(TOO_LARGE) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "the object is too large to be a pack",
            ));
        }
        if let Some((trouble, text)) = curl_trouble(exit, &err) {
            return Err(failed(trouble, text));
        }
        let status = out.trim().parse().unwrap_or(0);
        Ok(Answer {
            status,
            body: received,
        })
    }

    fn refused(&self, answer: &Answer, writing: bool) -> io::Error {
        let (trouble, text) = status_trouble(answer.status, &answer.body, writing);
        failed(trouble, text)
    }
}

impl Remote for Bucket {
    fn put_new(&self, name: &str, bytes: &[u8]) -> io::Result<bool> {
        let answer = self.request(&self.object(name)?, Send::Put(bytes))?;
        match answer.status {
            200 | 201 | 204 => Ok(true),
            // "Only if nothing is there", and something is.
            409 | 412 => Ok(false),
            _ => Err(self.refused(&answer, true)),
        }
    }

    fn get(&self, name: &str) -> io::Result<Vec<u8>> {
        let answer = self.request(&self.object(name)?, Send::Get)?;
        match answer.status {
            200 => Ok(answer.body),
            404 if !String::from_utf8_lossy(&answer.body).contains("NoSuchBucket") => {
                Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    format!("{name} is not in the bucket"),
                ))
            }
            _ => Err(self.refused(&answer, false)),
        }
    }

    fn list(&self, prefix: &str) -> io::Result<Vec<String>> {
        let mut out = Vec::new();
        let mut token: Option<String> = None;
        let mut seen = std::collections::HashSet::new();
        // A thousand keys a page: this many pages is a store no space has.
        // A listing cut short is an error, never a smaller store: a push
        // would number its pack from what it saw.
        for _ in 0..10_000 {
            // The parts of the query in the order of their names: the order
            // a signature is made over.
            let mut url = format!("{}/{}?", self.endpoint, self.bucket);
            if let Some(token) = &token {
                url.push_str(&format!("continuation-token={}&", percent(token)));
            }
            url.push_str(&format!(
                "list-type=2&prefix={}",
                percent(&format!("{}{prefix}", self.prefix))
            ));
            let answer = self.request(&url, Send::Get)?;
            if answer.status != 200 {
                return Err(self.refused(&answer, false));
            }
            let xml = String::from_utf8_lossy(&answer.body);
            out.extend(
                xml_values(&xml, "Key")
                    .into_iter()
                    .filter_map(|key| key.strip_prefix(&self.prefix).map(str::to_string))
                    // Asked for, and checked: names decide what is deleted.
                    .filter(|name| name.starts_with(prefix)),
            );
            let more = xml_values(&xml, "IsTruncated").first().map(String::as_str) == Some("true");
            token = xml_values(&xml, "NextContinuationToken").into_iter().next();
            // A provider that answers with the same token again would be
            // asked for ever.
            if !more {
                out.sort();
                return Ok(out);
            }
            if token.as_ref().is_none_or(|t| !seen.insert(t.clone())) {
                break;
            }
        }
        Err(io::Error::other(
            "the store's listing did not come to an end; nothing was taken from it",
        ))
    }

    fn delete(&self, name: &str) -> io::Result<()> {
        let answer = self.request(&self.object(name)?, Send::Delete)?;
        match answer.status {
            200 | 202 | 204 => Ok(()),
            404 if !String::from_utf8_lossy(&answer.body).contains("NoSuchBucket") => Ok(()),
            _ => Err(self.refused(&answer, true)),
        }
    }
}

/// The steps of a check, in the order they are made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckStep {
    Reach,
    Keys,
    Write,
    Read,
    List,
    Delete,
    Contents,
}

impl CheckStep {
    pub fn word(self) -> &'static str {
        match self {
            CheckStep::Reach => "reach",
            CheckStep::Keys => "keys",
            CheckStep::Write => "write",
            CheckStep::Read => "read",
            CheckStep::List => "list",
            CheckStep::Delete => "delete",
            CheckStep::Contents => "contents",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckLine {
    pub step: CheckStep,
    pub ok: bool,
    /// One plain sentence. Never a key.
    pub detail: String,
}

/// What a store holds besides the check's own object.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Found {
    Empty,
    ThisSpace {
        machines: usize,
        packs: usize,
    },
    /// Packs of a space that is not this one, and none of this one.
    OtherSpace,
    /// Something that is no pack of any space.
    Foreign,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    /// Up to and including the first step that failed.
    pub lines: Vec<CheckLine>,
    pub found: Option<Found>,
    /// The kind of trouble of the failed step, when a bucket named one.
    pub trouble: Option<Trouble>,
}

impl Check {
    pub fn passed(&self) -> bool {
        self.lines.iter().all(|line| line.ok) && self.found.is_some()
    }
}

fn hex_name(text: &str, len: usize) -> bool {
    text.len() == len
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The space a name belongs to, if the name is shaped like a pack's.
fn pack_space(name: &str) -> Option<(&str, &str)> {
    let mut parts = name.split('/');
    let (space, machine, file) = (parts.next()?, parts.next()?, parts.next()?);
    let stem = file.strip_suffix(".pack")?;
    (parts.next().is_none() && hex_name(space, 32) && hex_name(machine, 16) && hex_name(stem, 16))
        .then_some((space, machine))
}

/// `<space>/<machine>/about-<os>`, which says no more than its name.
fn about_space(name: &str) -> bool {
    let mut parts = name.split('/');
    matches!(
        (parts.next(), parts.next(), parts.next(), parts.next()),
        (Some(space), Some(machine), Some(file), None)
            if hex_name(space, 32) && hex_name(machine, 16) && file.starts_with("about-")
    )
}

fn classify(names: &[String], space_id: &str) -> Found {
    let mut machines = std::collections::BTreeSet::new();
    let (mut packs, mut others) = (0, 0);
    for name in names {
        // The objects a check makes (and a failed one may leave) are ours.
        if name
            .split('/')
            .nth(1)
            .is_some_and(|f| f.starts_with("check-"))
            && name.matches('/').count() == 1
        {
            continue;
        }
        // So is the empty object that names a machine's platform.
        if about_space(name) {
            continue;
        }
        match pack_space(name) {
            Some((space, machine)) if space == space_id => {
                machines.insert(machine);
                packs += 1;
            }
            Some(_) => others += 1,
            None => return Found::Foreign,
        }
    }
    if packs > 0 {
        Found::ThisSpace {
            machines: machines.len(),
            packs,
        }
    } else if others > 0 {
        Found::OtherSpace
    } else {
        Found::Empty
    }
}

/// Tries a store the way a cycle will use it: lists it, writes one small
/// object, reads it back, finds it in a listing, deletes it, and says what
/// else is there. `space_id` is the space's id as 32 hex digits.
pub fn check(remote: &dyn Remote, space_id: &str) -> Check {
    let mut check = Check {
        lines: Vec::new(),
        found: None,
        trouble: None,
    };
    let pass = |check: &mut Check, step, detail: &str| {
        check.lines.push(CheckLine {
            step,
            ok: true,
            detail: detail.into(),
        });
    };
    let fail = |check: &mut Check, step, error: &io::Error, cause: &str| {
        check.trouble = trouble_of(error);
        // The system's own words, in its language: cut by characters.
        let said = error.to_string();
        let mut chars = said.chars();
        let mut detail: String = chars
            .next()
            .map(|first| first.to_uppercase().chain(chars).collect())
            .unwrap_or_default();
        if !cause.is_empty() {
            detail.push_str(". ");
            detail.push_str(cause);
        }
        check.lines.push(CheckLine {
            step,
            ok: false,
            detail,
        });
    };

    let before = match remote.list("") {
        Ok(names) => names,
        Err(e) => {
            match trouble_of(&e) {
                Some(Trouble::Keys | Trouble::Denied) => {
                    pass(&mut check, CheckStep::Reach, "The address answers");
                    fail(
                        &mut check,
                        CheckStep::Keys,
                        &e,
                        "Check that both keys are pasted whole and that the key is for this bucket",
                    );
                }
                Some(Trouble::NoBucket) => fail(
                    &mut check,
                    CheckStep::Reach,
                    &e,
                    "Check the bucket's name, and that the endpoint is the one of its account and region",
                ),
                Some(Trouble::Unreachable) => fail(
                    &mut check,
                    CheckStep::Reach,
                    &e,
                    "Check the endpoint and that this machine is online",
                ),
                _ => fail(&mut check, CheckStep::Reach, &e, ""),
            }
            return check;
        }
    };
    pass(&mut check, CheckStep::Reach, "The address answers");
    pass(&mut check, CheckStep::Keys, "The keys are accepted");

    let name = format!("{space_id}/check-{:016x}", time::random_u64());
    let body = format!("quipu store check {:016x}\n", time::random_u64());
    match remote.put_new(&name, body.as_bytes()) {
        Ok(true) => {
            // The same name again must be refused: a store that quietly
            // replaces would let two machines overwrite each other's packs.
            // It still passes (some providers cannot do this), with a word. The
            // same bytes again, so a store that replaces still reads back right.
            let detail = match remote.put_new(&name, body.as_bytes()) {
                Ok(false) => "Wrote an object, and a second write to the same name was refused",
                Ok(true) => {
                    "Wrote an object, but this store replaces an existing one instead of refusing: \
                     packs written by two machines at once could overwrite each other"
                }
                Err(_) => "Wrote an object",
            };
            pass(&mut check, CheckStep::Write, detail);
        }
        Ok(false) => {
            let e = io::Error::other("an object the check made up was already there");
            fail(&mut check, CheckStep::Write, &e, "");
            return check;
        }
        Err(e) => {
            fail(
                &mut check,
                CheckStep::Write,
                &e,
                "The key is probably read-only: make one with read and write for this bucket",
            );
            return check;
        }
    }
    // From here on the object is removed whatever happens.
    let read = remote.get(&name);
    let listed = remote.list(&format!("{space_id}/check-"));
    let deleted = remote.delete(&name);
    match read {
        Ok(bytes) if bytes == body.as_bytes() => pass(&mut check, CheckStep::Read, "Read it back"),
        Ok(_) => {
            let e = io::Error::other("what was read back is not what was written");
            fail(&mut check, CheckStep::Read, &e, "");
            return check;
        }
        Err(e) => {
            fail(
                &mut check,
                CheckStep::Read,
                &e,
                "The key can write and cannot read",
            );
            return check;
        }
    }
    match listed {
        Ok(names) if names.contains(&name) => {
            pass(&mut check, CheckStep::List, "Found it in a listing")
        }
        Ok(_) => {
            let e = io::Error::other("the object was written and a listing does not show it");
            fail(&mut check, CheckStep::List, &e, "");
            return check;
        }
        Err(e) => {
            fail(&mut check, CheckStep::List, &e, "");
            return check;
        }
    }
    match deleted {
        Ok(()) => pass(&mut check, CheckStep::Delete, "Deleted it"),
        Err(e) => {
            fail(
                &mut check,
                CheckStep::Delete,
                &e,
                "The key cannot delete; old packs could never be tidied away",
            );
            return check;
        }
    }

    let found = classify(&before, space_id);
    let (ok, detail) = match found {
        Found::Empty => (true, "The store is empty".to_string()),
        Found::ThisSpace { machines, packs } => (
            true,
            format!("The store holds this space already: {machines} machine(s), {packs} pack(s)"),
        ),
        Found::OtherSpace => (
            false,
            "The store holds another space. Use another bucket, or a prefix of its own".to_string(),
        ),
        Found::Foreign => (
            true,
            "The store holds files that are not Quipu's. Quipu keeps to its own names and leaves them alone"
                .to_string(),
        ),
    };
    check.lines.push(CheckLine {
        step: CheckStep::Contents,
        ok,
        detail,
    });
    check.found = Some(found);
    check
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::sync::Folder;
    use std::collections::BTreeMap;
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::{Arc, Mutex};

    const SECRET: &str = "s3cr3t/Key+ThatMustNotTravel";

    /// How the stand-in misbehaves.
    #[derive(Clone, Copy, PartialEq)]
    pub(crate) enum Mood {
        Fine,
        BadSignature,
        ReadOnly,
        NoBucket,
        /// Takes any upload, whatever `If-None-Match` says.
        NoConditional,
        /// A listing that says "more" with the same token for ever.
        EndlessList,
    }

    /// A stand-in for a bucket: objects in a map, listings two keys to a
    /// page. It does not check a signature, only that one was sent.
    pub(crate) struct Stub {
        pub endpoint: String,
        pub objects: Arc<Mutex<BTreeMap<String, Vec<u8>>>>,
        /// Every request head it received.
        pub heads: Arc<Mutex<Vec<String>>>,
    }

    fn unpercent(text: &str) -> String {
        let bytes = text.as_bytes();
        let mut out = Vec::new();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'%'
                && let Some(b) = text
                    .get(i + 1..i + 3)
                    .and_then(|h| u8::from_str_radix(h, 16).ok())
            {
                out.push(b);
                i += 3;
                continue;
            }
            out.push(bytes[i]);
            i += 1;
        }
        String::from_utf8_lossy(&out).into_owned()
    }

    fn respond(stream: &mut TcpStream, status: &str, body: &[u8]) {
        let head = format!(
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        let _ = stream.write_all(head.as_bytes());
        let _ = stream.write_all(body);
    }

    fn error_xml(code: &str) -> Vec<u8> {
        format!("<?xml version=\"1.0\"?><Error><Code>{code}</Code><Message>no</Message></Error>")
            .into_bytes()
    }

    fn serve(
        mut stream: TcpStream,
        mood: Mood,
        objects: &Mutex<BTreeMap<String, Vec<u8>>>,
        heads: &Mutex<Vec<String>>,
    ) {
        let mut buf = Vec::new();
        let mut chunk = [0u8; 8192];
        let head_end = loop {
            if let Some(at) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                break at + 4;
            }
            match stream.read(&mut chunk) {
                Ok(0) | Err(_) => return,
                Ok(n) => buf.extend_from_slice(&chunk[..n]),
            }
        };
        let head = String::from_utf8_lossy(&buf[..head_end]).into_owned();
        let lower = head.to_ascii_lowercase();
        let length: usize = lower
            .lines()
            .find_map(|l| l.strip_prefix("content-length:"))
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(0);
        while buf.len() < head_end + length {
            match stream.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(n) => buf.extend_from_slice(&chunk[..n]),
            }
        }
        let body = buf[head_end..].to_vec();
        heads.lock().unwrap().push(head.clone());
        let mut first = head.lines().next().unwrap_or("").split(' ');
        let (method, target) = (first.next().unwrap_or(""), first.next().unwrap_or(""));
        let signed =
            lower.contains("authorization: aws4-hmac-sha256") && lower.contains("x-amz-date:");
        if !signed {
            return respond(&mut stream, "400 Bad Request", &error_xml("NotSigned"));
        }
        match mood {
            Mood::BadSignature => {
                return respond(
                    &mut stream,
                    "403 Forbidden",
                    &error_xml("SignatureDoesNotMatch"),
                );
            }
            Mood::NoBucket => {
                return respond(&mut stream, "404 Not Found", &error_xml("NoSuchBucket"));
            }
            Mood::ReadOnly if method == "PUT" || method == "DELETE" => {
                return respond(&mut stream, "403 Forbidden", &error_xml("AccessDenied"));
            }
            _ => {}
        }
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        // "/bucket/key": the key is what follows the bucket.
        let key = path
            .trim_start_matches('/')
            .split_once('/')
            .map(|(_, key)| unpercent(key))
            .unwrap_or_default();
        let mut objects = objects.lock().unwrap();
        match method {
            "PUT" => {
                if mood != Mood::NoConditional
                    && lower.contains("if-none-match: *")
                    && objects.contains_key(&key)
                {
                    respond(
                        &mut stream,
                        "412 Precondition Failed",
                        &error_xml("PreconditionFailed"),
                    );
                } else {
                    objects.insert(key, body);
                    respond(&mut stream, "200 OK", b"");
                }
            }
            "DELETE" => {
                objects.remove(&key);
                respond(&mut stream, "204 No Content", b"");
            }
            "GET" if query.contains("list-type=2") => {
                let param = |name: &str| {
                    query
                        .split('&')
                        .find_map(|p| p.strip_prefix(&format!("{name}=")))
                        .map(unpercent)
                };
                let prefix = param("prefix").unwrap_or_default();
                let after = param("continuation-token").unwrap_or_default();
                let keys: Vec<&String> = objects
                    .keys()
                    .filter(|k| k.starts_with(&prefix) && k.as_str() > after.as_str())
                    .collect();
                if mood == Mood::EndlessList {
                    return respond(
                        &mut stream,
                        "200 OK",
                        b"<ListBucketResult><Contents><Key>a/b</Key></Contents><IsTruncated>true</IsTruncated><NextContinuationToken>same</NextContinuationToken></ListBucketResult>",
                    );
                }
                let mut xml = String::from("<?xml version=\"1.0\"?><ListBucketResult>");
                for key in keys.iter().take(2) {
                    xml.push_str(&format!(
                        "<Contents><Key>{}</Key><Size>1</Size></Contents>",
                        key.replace('&', "&amp;")
                    ));
                }
                if keys.len() > 2 {
                    xml.push_str(&format!(
                        "<IsTruncated>true</IsTruncated><NextContinuationToken>{}</NextContinuationToken>",
                        keys[1]
                    ));
                } else {
                    xml.push_str("<IsTruncated>false</IsTruncated>");
                }
                xml.push_str("</ListBucketResult>");
                respond(&mut stream, "200 OK", xml.as_bytes());
            }
            "GET" => match objects.get(&key) {
                Some(bytes) => respond(&mut stream, "200 OK", bytes),
                None => respond(&mut stream, "404 Not Found", &error_xml("NoSuchKey")),
            },
            _ => respond(&mut stream, "405 Method Not Allowed", b""),
        }
    }

    impl Stub {
        pub(crate) fn start(mood: Mood) -> Stub {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let endpoint = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
            let objects = Arc::new(Mutex::new(BTreeMap::new()));
            let heads = Arc::new(Mutex::new(Vec::new()));
            let (o, h) = (objects.clone(), heads.clone());
            std::thread::spawn(move || {
                for stream in listener.incoming().flatten() {
                    serve(stream, mood, &o, &h);
                }
            });
            Stub {
                endpoint,
                objects,
                heads,
            }
        }

        pub(crate) fn bucket(&self, prefix: &str) -> Bucket {
            Bucket::new(
                &self.endpoint,
                "quipu-test",
                "",
                prefix,
                BucketKeys::new("AKIDEXAMPLE", SECRET).unwrap(),
                &newfile::scratch("bucket-scratch"),
            )
            .unwrap()
        }
    }

    const SPACE: &str = "00112233445566778899aabbccddeeff";

    #[test]
    fn a_bucket_stores_once_reads_lists_by_pages_and_deletes_and_the_secret_never_travels() {
        let stub = Stub::start(Mood::Fine);
        let bucket = stub.bucket("");
        let name = |n: u64| format!("{SPACE}/00000000000000aa/{n:016x}.pack");
        let bytes: Vec<u8> = (0..=255u8).cycle().take(70_000).collect();
        assert!(bucket.put_new(&name(1), &bytes).unwrap());
        assert!(!bucket.put_new(&name(1), b"other").unwrap(), "stored once");
        assert_eq!(bucket.get(&name(1)).unwrap(), bytes, "byte for byte");
        for n in 2..=5 {
            assert!(bucket.put_new(&name(n), b"x").unwrap());
        }
        let listed = bucket.list(&format!("{SPACE}/")).unwrap();
        assert_eq!(
            listed,
            (1..=5).map(name).collect::<Vec<_>>(),
            "five keys over three pages"
        );
        assert!(bucket.list("ffff").unwrap().is_empty());
        assert_eq!(
            bucket.get(&name(9)).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
        bucket.delete(&name(1)).unwrap();
        bucket.delete(&name(1)).unwrap();
        assert_eq!(bucket.list("").unwrap().len(), 4);
        assert!(
            bucket.put_new("../up", b"x").is_err(),
            "no path out of the store"
        );
        let heads = stub.heads.lock().unwrap();
        assert!(heads.len() >= 12);
        for head in heads.iter() {
            assert!(!head.contains(SECRET), "the secret is in a request");
            assert!(!head.contains("ThatMustNotTravel"));
        }
    }

    #[test]
    fn a_prefix_keeps_a_space_to_its_own_part_of_the_bucket() {
        let stub = Stub::start(Mood::Fine);
        let inside = stub.bucket("memory/mine");
        let whole = stub.bucket("");
        let name = format!("{SPACE}/00000000000000aa/0000000000000001.pack");
        assert!(inside.put_new(&name, b"sealed").unwrap());
        assert_eq!(inside.list("").unwrap(), vec![name.clone()]);
        assert_eq!(inside.get(&name).unwrap(), b"sealed");
        assert!(
            stub.objects
                .lock()
                .unwrap()
                .contains_key(&format!("memory/mine/{name}"))
        );
        assert!(whole.get(&name).is_err(), "not at the top of the bucket");
    }

    #[test]
    fn each_way_a_bucket_says_no_is_its_own_trouble_and_its_own_line_of_the_check() {
        let line = |mood| {
            let stub = Stub::start(mood);
            let result = check(&stub.bucket(""), SPACE);
            assert!(!result.passed());
            let last = result.lines.last().unwrap().clone();
            assert!(!last.ok);
            assert!(!last.detail.contains(SECRET));
            (last.step, result.trouble)
        };
        assert_eq!(
            line(Mood::BadSignature),
            (CheckStep::Keys, Some(Trouble::Keys))
        );
        assert_eq!(
            line(Mood::ReadOnly),
            (CheckStep::Write, Some(Trouble::Denied))
        );
        assert_eq!(
            line(Mood::NoBucket),
            (CheckStep::Reach, Some(Trouble::NoBucket))
        );

        // A port nothing listens on.
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let nobody = Bucket::new(
            &format!("http://127.0.0.1:{port}"),
            "quipu-test",
            "",
            "",
            BucketKeys::new("AKIDEXAMPLE", SECRET).unwrap(),
            &newfile::scratch("bucket-nobody"),
        )
        .unwrap();
        let result = check(&nobody, SPACE);
        assert_eq!(result.lines.len(), 1);
        assert_eq!(result.lines[0].step, CheckStep::Reach);
        assert_eq!(result.trouble, Some(Trouble::Unreachable));
        assert_eq!(last_trouble(), Some(Trouble::Unreachable));
    }

    #[test]
    fn a_check_passes_on_a_bucket_and_leaves_nothing_in_it() {
        let stub = Stub::start(Mood::Fine);
        let result = check(&stub.bucket(""), SPACE);
        assert!(result.passed(), "{:?}", result.lines);
        assert_eq!(result.lines.len(), 7);
        assert_eq!(result.found, Some(Found::Empty));
        assert!(stub.objects.lock().unwrap().is_empty());
    }

    #[test]
    fn a_check_notices_a_store_that_replaces_instead_of_refusing_a_second_write() {
        let detail = |mood| {
            let stub = Stub::start(mood);
            let result = check(&stub.bucket(""), SPACE);
            assert!(result.passed(), "{:?}", result.lines);
            result
                .lines
                .iter()
                .find(|l| l.step == CheckStep::Write)
                .unwrap()
                .detail
                .clone()
        };
        assert!(detail(Mood::Fine).contains("was refused"));
        assert!(detail(Mood::NoConditional).contains("replaces an existing one"));
    }

    #[test]
    fn a_check_says_what_a_store_already_holds() {
        let found = |names: &[&str]| {
            let root = newfile::scratch("check-folder");
            let folder = Folder::at(&root);
            for name in names {
                assert!(folder.put_new(name, b"x").unwrap());
            }
            let result = check(&folder, SPACE);
            assert_eq!(
                folder.list("").unwrap().len(),
                names.len(),
                "the check's object is gone"
            );
            (result.passed(), result.found.unwrap())
        };
        let other = "ffeeddccbbaa99887766554433221100";
        assert_eq!(found(&[]), (true, Found::Empty));
        assert_eq!(
            found(&[
                &format!("{SPACE}/00000000000000aa/0000000000000001.pack"),
                &format!("{SPACE}/00000000000000aa/0000000000000002.pack"),
                &format!("{SPACE}/00000000000000bb/0000000000000001.pack"),
            ]),
            (
                true,
                Found::ThisSpace {
                    machines: 2,
                    packs: 3
                }
            )
        );
        assert_eq!(
            found(&[&format!("{other}/00000000000000aa/0000000000000001.pack")]),
            (false, Found::OtherSpace)
        );
        assert_eq!(found(&["photos/cat.jpg"]), (true, Found::Foreign));
    }

    #[test]
    fn what_curl_and_a_bucket_say_is_told_apart_without_a_request() {
        assert_eq!(curl_trouble(Some(0), ""), None);
        assert_eq!(
            curl_trouble(Some(7), "curl: (7) Failed to connect")
                .unwrap()
                .0,
            Trouble::Unreachable
        );
        assert_eq!(
            curl_trouble(Some(2), "option aws-sigv4: is unknown")
                .unwrap()
                .0,
            Trouble::NoCurl
        );
        assert_eq!(
            curl_trouble(Some(4), "curl: (4) A requested feature was not found")
                .unwrap()
                .0,
            Trouble::NoCurl
        );
        assert_eq!(curl_trouble(None, "").unwrap().0, Trouble::Unreachable);
        let said =
            |status, code: &str, writing| status_trouble(status, &error_xml(code), writing).0;
        assert_eq!(said(403, "InvalidAccessKeyId", false), Trouble::Keys);
        assert_eq!(said(403, "AccessDenied", true), Trouble::Denied);
        assert_eq!(said(403, "AccessDenied", false), Trouble::Keys);
        assert_eq!(said(404, "NoSuchBucket", false), Trouble::NoBucket);
        assert_eq!(said(500, "InternalError", true), Trouble::Other);
        assert_eq!(
            xml_values("<a><Key>a&amp;b</Key><Key>c&lt;d</Key></a>", "Key"),
            vec!["a&b", "c<d"]
        );
        assert_eq!(percent("a b/c+d~e"), "a%20b%2Fc%2Bd~e");
    }

    #[test]
    fn what_is_typed_for_a_bucket_is_checked_before_it_is_used() {
        assert_eq!(
            checked_endpoint(" https://s3.example.com/ ").unwrap(),
            "https://s3.example.com"
        );
        assert!(
            checked_endpoint("http://s3.example.com").is_err(),
            "plain http away from this machine"
        );
        assert!(checked_endpoint("https://s3.example.com/path").is_err());
        assert!(checked_endpoint("https://a\"\nuser = x").is_err());
        assert!(
            checked_endpoint("https://s3[1-3].example.com").is_err(),
            "curl would try three hosts"
        );
        assert!(checked_bucket("My Bucket").is_err());
        assert_eq!(checked_region("").unwrap(), "auto");
        assert_eq!(checked_prefix("/memory/mine/").unwrap(), "memory/mine/");
        assert!(checked_prefix("../up").is_err());
        assert!(BucketKeys::new("AK:ID", "x").is_err());
        assert!(BucketKeys::new("AKID", "a\"b").is_err());
        assert!(BucketKeys::new("AKID", "a\nb").is_err());
    }

    #[test]
    fn a_buckets_keys_are_kept_for_the_owner_alone_and_read_back() {
        let dir = newfile::scratch("bucket-keys");
        assert!(BucketKeys::load(&dir).unwrap().is_none());
        let keys = BucketKeys::new("AKIDEXAMPLE", SECRET).unwrap();
        keys.store(&dir).unwrap();
        assert!(BucketKeys::load(&dir).unwrap().unwrap() == keys);
        assert_eq!(keys.tail(), "MPLE");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(dir.join(KEY_FILE))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        BucketKeys::remove(&dir).unwrap();
        BucketKeys::remove(&dir).unwrap();
        assert!(BucketKeys::load(&dir).unwrap().is_none());
    }

    struct Failing(&'static str);

    impl Remote for Failing {
        fn put_new(&self, _: &str, _: &[u8]) -> io::Result<bool> {
            Err(io::Error::other(self.0))
        }
        fn get(&self, _: &str) -> io::Result<Vec<u8>> {
            Err(io::Error::other(self.0))
        }
        fn list(&self, _: &str) -> io::Result<Vec<String>> {
            Ok(Vec::new())
        }
        fn delete(&self, _: &str) -> io::Result<()> {
            Err(io::Error::other(self.0))
        }
    }

    #[test]
    fn the_systems_own_words_in_any_language_do_not_break_the_check() {
        // On Windows the text of an error is in the person's language.
        for said in ["Не удается найти указанный путь.", "é", ""] {
            let result = check(&Failing(said), SPACE);
            let line = result.lines.last().unwrap();
            assert!(!line.ok && line.step == CheckStep::Write);
        }
        let result = check(&Failing("Не удается найти путь"), SPACE);
        assert!(result.lines.last().unwrap().detail.starts_with("Не"));
    }

    #[test]
    fn a_listing_that_never_ends_ends_as_an_error() {
        let stub = Stub::start(Mood::EndlessList);
        assert!(stub.bucket("").list("").is_err());
    }

    #[test]
    fn a_folder_with_non_ascii_letters_in_its_path_is_no_trouble_for_curl() {
        let stub = Stub::start(Mood::Fine);
        let bucket = Bucket::new(
            &stub.endpoint,
            "quipu-test",
            "",
            "",
            BucketKeys::new("AKIDEXAMPLE", SECRET).unwrap(),
            &newfile::scratch("папка-проекта").join("tmp"),
        )
        .unwrap();
        let name = format!("{SPACE}/00000000000000aa/0000000000000001.pack");
        assert!(bucket.put_new(&name, b"sealed").unwrap());
        assert_eq!(bucket.get(&name).unwrap(), b"sealed");
    }

    #[test]
    fn a_place_that_is_not_the_buckets_is_told_so_and_a_checks_own_objects_are_not_foreign() {
        let (trouble, text) =
            status_trouble(301, b"<Error><Code>PermanentRedirect</Code></Error>", false);
        assert_eq!(trouble, Trouble::Other);
        assert!(text.contains("endpoint or region"), "{text}");
        let (_, text) = status_trouble(
            400,
            b"<Error><Code>AuthorizationHeaderMalformed</Code></Error>",
            false,
        );
        assert!(text.contains("endpoint or region"));
        let left = format!("{SPACE}/check-00ff");
        assert_eq!(classify(&[left], SPACE), Found::Empty);
        assert_eq!(
            classify(&["a/b/check-00ff".to_string()], SPACE),
            Found::Foreign
        );
    }
}
