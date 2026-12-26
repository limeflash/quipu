//! An index run: one immutable file that holds a slice of the store and can
//! be searched without being loaded (docs/DESIGN.md §4.1).
//!
//! A run is self-contained: the records themselves, a table of what ranking
//! needs to know about each, a sorted dictionary of words with their
//! postings, and the same for trigrams. A lookup is a binary search over
//! fixed-size entries read straight from the file.
//!
//! A run also lists the log segments it was built from, so a reader knows
//! which part of the log is already indexed.
//!
//! Layout, little-endian:
//!
//! ```text
//! "QUIPURUN" version:u32
//! records       the JSON of each version, back to back
//! docs          64 bytes per record, sorted by id
//! covered       u64 per log segment (a hash of its name)
//! supers        (old:u128, new:u128) per supersession
//! term text     the words, back to back
//! term index    24 bytes per word, sorted by word
//! postings      12 bytes each: record number, count per field
//! gram index    20 bytes per trigram, sorted
//! gram postings u32 record numbers
//! footer        section offsets, counts, statistics, "QUIPURUN"
//! ```
//!
//! A run is derived data and can always be rebuilt from the log. It is on the
//! disk before it gets its name. The footer is written last and records the
//! file's length, so a run cut short is recognised and ignored; damage inside
//! the sections is found when they are read ([`Run::failed`]).

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::json;
use crate::record::Version;
use crate::search::{Meta, Part, Posting, index_fields};
use crate::{newfile, time};

const MAGIC: &[u8; 8] = b"QUIPURUN";
/// The layout of the file (high half) and the indexing rules its contents
/// were made with (low half).
const FORMAT: u32 = (1 << 16) | crate::search::INDEXING;
const HEADER_LEN: u64 = 12;
const DOC_LEN: usize = 64;
const TERM_LEN: usize = 24;
const POSTING_LEN: usize = 12;
const GRAM_LEN: usize = 20;
const SECTIONS: usize = 9;
const FOOTER_LEN: usize = SECTIONS * 8 + 6 * 4 + 8 + 8 + 8;
pub const EXT: &str = "run";

/// Section starts, in file order. The last one is where the footer begins.
#[derive(Clone, Copy)]
enum Section {
    Docs,
    Covered,
    Supers,
    TermText,
    TermIndex,
    Postings,
    GramIndex,
    GramPostings,
    Footer,
}

fn bad(what: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what)
}

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().expect("four bytes"))
}

fn u64_at(b: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(b[at..at + 8].try_into().expect("eight bytes"))
}

fn u128_at(b: &[u8], at: usize) -> u128 {
    u128::from_le_bytes(b[at..at + 16].try_into().expect("sixteen bytes"))
}

struct Writer {
    out: BufWriter<File>,
    pos: u64,
}

impl Writer {
    fn put(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.pos += bytes.len() as u64;
        self.out.write_all(bytes)
    }
}

/// Writes a run holding `versions` (at most one per record id) that covers
/// the log segments named by `covered`. Returns its path.
pub fn write(dir: &Path, mut versions: Vec<Version>, covered: &[u64]) -> io::Result<PathBuf> {
    fs::create_dir_all(dir)?;
    versions.sort_by_key(|v| v.id);
    if versions.windows(2).any(|w| w[0].id == w[1].id) {
        return Err(bad("two versions of one record in a run"));
    }

    newfile::create(dir, &newfile::stem(time::now_nanos()), EXT, |tmp| {
        write_to(tmp, &versions, covered)
    })
}

fn write_to(path: &Path, versions: &[Version], covered: &[u64]) -> io::Result<()> {
    let mut w = Writer {
        out: BufWriter::with_capacity(1 << 20, File::create_new(path)?),
        pos: 0,
    };
    let mut starts = [0u64; SECTIONS];
    w.put(MAGIC)?;
    w.put(&FORMAT.to_le_bytes())?;

    let mut terms: BTreeMap<String, Vec<Posting>> = BTreeMap::new();
    let mut grams: BTreeMap<u64, Vec<u32>> = BTreeMap::new();
    let mut docs = Vec::with_capacity(versions.len() * DOC_LEN);
    let mut supers: Vec<(u128, u128)> = Vec::new();
    let (mut live, mut sum_len, mut max_hlc) = (0u32, 0f64, 0u64);

    for (doc, version) in versions.iter().enumerate() {
        let doc = u32::try_from(doc).map_err(|_| bad("too many records for one run"))?;
        let text = json::to_string(&version.to_json());
        let (doc_terms, doc_grams, len) = index_fields(version);
        for (term, tf) in doc_terms {
            terms.entry(term).or_default().push((doc, tf));
        }
        for gram in doc_grams {
            grams.entry(gram).or_default().push(doc);
        }
        if !version.deleted {
            live += 1;
            sum_len += f64::from(len);
            supers.extend(version.supersedes.iter().map(|old| (*old, version.id)));
        }
        max_hlc = max_hlc.max(version.hlc);

        let meta = Meta::of(version, len);
        docs.extend_from_slice(&meta.id.to_le_bytes());
        docs.extend_from_slice(&meta.hlc.to_le_bytes());
        docs.extend_from_slice(&meta.machine.to_le_bytes());
        docs.extend_from_slice(&w.pos.to_le_bytes());
        docs.extend_from_slice(
            &u32::try_from(text.len())
                .map_err(|_| bad("record too large"))?
                .to_le_bytes(),
        );
        docs.extend_from_slice(&meta.len.to_le_bytes());
        docs.extend_from_slice(&meta.project.to_le_bytes());
        docs.extend_from_slice(&meta.kind.to_le_bytes());
        docs.push(
            u8::from(meta.deleted) | (u8::from(meta.agent) << 1) | (u8::from(meta.weak) << 2),
        );
        docs.push(meta.seen);
        docs.extend_from_slice(&[0, 0]);
        w.put(text.as_bytes())?;
    }

    starts[Section::Docs as usize] = w.pos;
    w.put(&docs)?;
    drop(docs);

    starts[Section::Covered as usize] = w.pos;
    for hash in covered {
        w.put(&hash.to_le_bytes())?;
    }

    starts[Section::Supers as usize] = w.pos;
    supers.sort_unstable();
    for (old, new) in &supers {
        w.put(&old.to_le_bytes())?;
        w.put(&new.to_le_bytes())?;
    }

    starts[Section::TermText as usize] = w.pos;
    for term in terms.keys() {
        w.put(term.as_bytes())?;
    }
    starts[Section::TermIndex as usize] = w.pos;
    let (mut text_at, mut postings_at) = (0u64, 0u64);
    for (term, postings) in &terms {
        w.put(
            &u32::try_from(text_at)
                .map_err(|_| bad("dictionary too large"))?
                .to_le_bytes(),
        )?;
        w.put(&(term.len() as u32).to_le_bytes())?;
        w.put(&postings_at.to_le_bytes())?;
        w.put(&(postings.len() as u32).to_le_bytes())?;
        w.put(&[0; 4])?;
        text_at += term.len() as u64;
        postings_at += (postings.len() * POSTING_LEN) as u64;
    }
    starts[Section::Postings as usize] = w.pos;
    for postings in terms.values() {
        for (doc, tf) in postings {
            w.put(&doc.to_le_bytes())?;
            for n in tf {
                w.put(&n.to_le_bytes())?;
            }
        }
    }

    starts[Section::GramIndex as usize] = w.pos;
    let mut gram_at = 0u64;
    for (gram, docs) in &grams {
        w.put(&gram.to_le_bytes())?;
        w.put(&gram_at.to_le_bytes())?;
        w.put(&(docs.len() as u32).to_le_bytes())?;
        gram_at += (docs.len() * 4) as u64;
    }
    starts[Section::GramPostings as usize] = w.pos;
    for docs in grams.values() {
        for doc in docs {
            w.put(&doc.to_le_bytes())?;
        }
    }

    starts[Section::Footer as usize] = w.pos;
    for start in starts {
        w.put(&start.to_le_bytes())?;
    }
    for count in [
        versions.len(),
        live as usize,
        covered.len(),
        supers.len(),
        terms.len(),
        grams.len(),
    ] {
        w.put(
            &u32::try_from(count)
                .map_err(|_| bad("count too large"))?
                .to_le_bytes(),
        )?;
    }
    w.put(&sum_len.to_le_bytes())?;
    w.put(&max_hlc.to_le_bytes())?;
    w.put(MAGIC)?;
    w.out.flush()?;
    w.out.get_ref().sync_all()
}

/// The fixed-size part of the docs table that is not in [`Meta`]: where the
/// record's JSON is.
type Location = (u64, u32);

pub struct Run {
    pub path: PathBuf,
    file: File,
    starts: [u64; SECTIONS],
    records: u32,
    live: u32,
    supers_count: u32,
    terms: u32,
    grams: u32,
    sum_len: f64,
    pub max_hlc: u64,
    /// Hashes of the names of the log segments this run was built from.
    pub covered: Vec<u64>,
    table: OnceLock<(Vec<Meta>, Vec<Location>)>,
    failed: AtomicBool,
}

#[cfg(unix)]
fn read_at(file: &File, at: u64, len: usize) -> io::Result<Vec<u8>> {
    use std::os::unix::fs::FileExt;
    let mut buf = vec![0; len];
    file.read_exact_at(&mut buf, at)?;
    Ok(buf)
}

#[cfg(windows)]
fn read_at(file: &File, at: u64, len: usize) -> io::Result<Vec<u8>> {
    use std::os::windows::fs::FileExt;
    let mut buf = vec![0; len];
    let mut done = 0;
    while done < len {
        match file.seek_read(&mut buf[done..], at + done as u64)? {
            0 => return Err(io::ErrorKind::UnexpectedEof.into()),
            n => done += n,
        }
    }
    Ok(buf)
}

/// True for a whole run written under another format: after an update it
/// is never opened again and only takes room, so it is removed with the
/// redundant ones. A damaged file is not this, and is left alone.
/// Whether `path` is a whole run written by an older version of Quipu:
/// one this version may remove. A run of a newer format is left alone, so
/// that an old process still running beside a new one does not delete the
/// new one's index, and the other way round.
pub fn older_format(path: &Path) -> bool {
    let Ok(file) = File::open(path) else {
        return false;
    };
    let Ok(len) = file.metadata().map(|m| m.len()) else {
        return false;
    };
    if len < HEADER_LEN + FOOTER_LEN as u64 {
        return false;
    }
    match (
        read_at(&file, 0, HEADER_LEN as usize),
        read_at(&file, len - FOOTER_LEN as u64, FOOTER_LEN),
    ) {
        (Ok(head), Ok(foot)) => {
            &head[..8] == MAGIC && &foot[FOOTER_LEN - 8..] == MAGIC && u32_at(&head, 8) < FORMAT
        }
        _ => false,
    }
}

impl Run {
    /// Opens a run and checks that its sections are where the footer says
    /// and fit inside the file. A file that fails any check is not a run.
    pub fn open(path: &Path) -> io::Result<Run> {
        let file = File::open(path)?;
        let len = file.metadata()?.len();
        if len < HEADER_LEN + FOOTER_LEN as u64 {
            return Err(bad("run too short"));
        }
        let head = read_at(&file, 0, HEADER_LEN as usize)?;
        let foot = read_at(&file, len - FOOTER_LEN as u64, FOOTER_LEN)?;
        if &head[..8] != MAGIC || u32_at(&head, 8) != FORMAT || &foot[FOOTER_LEN - 8..] != MAGIC {
            return Err(bad("not a run of this format"));
        }
        let mut starts = [0u64; SECTIONS];
        for (i, start) in starts.iter_mut().enumerate() {
            *start = u64_at(&foot, i * 8);
        }
        let count = |i: usize| u32_at(&foot, SECTIONS * 8 + i * 4);
        let (records, live, covered_count, supers_count, terms, grams) =
            (count(0), count(1), count(2), count(3), count(4), count(5));
        let stats = SECTIONS * 8 + 24;

        let size = |s: Section| starts[s as usize + 1].checked_sub(starts[s as usize]);
        let fits = starts[Section::Footer as usize] == len - FOOTER_LEN as u64
            && starts[0] >= HEADER_LEN
            && starts.windows(2).all(|w| w[0] <= w[1])
            && size(Section::Docs) == Some(u64::from(records) * DOC_LEN as u64)
            && size(Section::Covered) == Some(u64::from(covered_count) * 8)
            && size(Section::Supers) == Some(u64::from(supers_count) * 32)
            && size(Section::TermIndex) == Some(u64::from(terms) * TERM_LEN as u64)
            && size(Section::GramIndex) == Some(u64::from(grams) * GRAM_LEN as u64)
            && size(Section::Postings).is_some_and(|n| n % POSTING_LEN as u64 == 0)
            && size(Section::GramPostings).is_some_and(|n| n % 4 == 0)
            && live <= records;
        if !fits {
            return Err(bad("run sections do not fit the file"));
        }

        let raw = read_at(
            &file,
            starts[Section::Covered as usize],
            covered_count as usize * 8,
        )?;
        let covered = raw
            .as_chunks::<8>()
            .0
            .iter()
            .map(|c| u64_at(c, 0))
            .collect();
        Ok(Run {
            path: path.to_path_buf(),
            file,
            starts,
            records,
            live,
            supers_count,
            terms,
            grams,
            sum_len: f64::from_le_bytes(foot[stats..stats + 8].try_into().expect("eight bytes")),
            max_hlc: u64_at(&foot, stats + 8),
            covered,
            table: OnceLock::new(),
            failed: AtomicBool::new(false),
        })
    }

    /// True once something in the file could not be read or made no sense.
    pub fn failed(&self) -> bool {
        self.failed.load(Ordering::Relaxed)
    }

    fn damaged(&self, what: &'static str) -> io::Error {
        self.failed.store(true, Ordering::Relaxed);
        bad(what)
    }

    fn read(&self, at: u64, len: usize) -> io::Result<Vec<u8>> {
        read_at(&self.file, at, len).inspect_err(|_| self.failed.store(true, Ordering::Relaxed))
    }

    pub fn records(&self) -> u32 {
        self.records
    }

    fn section(&self, s: Section) -> u64 {
        self.starts[s as usize]
    }

    fn section_len(&self, s: Section) -> u64 {
        self.starts[s as usize + 1] - self.starts[s as usize]
    }

    fn table(&self) -> io::Result<&(Vec<Meta>, Vec<Location>)> {
        if let Some(table) = self.table.get() {
            return Ok(table);
        }
        let raw = self.read(self.section(Section::Docs), self.records as usize * DOC_LEN)?;
        let records_end = self.section(Section::Docs);
        let mut metas = Vec::with_capacity(self.records as usize);
        let mut locations = Vec::with_capacity(self.records as usize);
        for d in raw.as_chunks::<DOC_LEN>().0 {
            let (at, len) = (u64_at(d, 32), u32_at(d, 40));
            if at < HEADER_LEN
                || at
                    .checked_add(u64::from(len))
                    .is_none_or(|end| end > records_end)
            {
                return Err(self.damaged("record outside the records section"));
            }
            metas.push(Meta {
                id: u128_at(d, 0),
                hlc: u64_at(d, 16),
                machine: u64_at(d, 24),
                len: f32::from_le_bytes(d[44..48].try_into().expect("four bytes")),
                project: u64_at(d, 48),
                kind: u32_at(d, 56),
                deleted: d[60] & 1 != 0,
                agent: d[60] & 2 != 0,
                weak: d[60] & 4 != 0,
                seen: d[61],
            });
            locations.push((at, len));
        }
        if metas.windows(2).any(|w| w[0].id >= w[1].id) {
            return Err(self.damaged("docs table is not sorted"));
        }
        Ok(self.table.get_or_init(|| (metas, locations)))
    }

    pub fn version(&self, doc: u32) -> io::Result<Version> {
        let &(at, len) = self
            .table()?
            .1
            .get(doc as usize)
            .ok_or_else(|| bad("no such record"))?;
        let raw = self.read(at, len as usize)?;
        let text = std::str::from_utf8(&raw).map_err(|_| self.damaged("record is not UTF-8"))?;
        json::parse(text)
            .ok()
            .and_then(|v| Version::from_json(&v))
            .ok_or_else(|| self.damaged("record does not parse"))
    }

    pub fn versions(&self) -> io::Result<Vec<Version>> {
        (0..self.records).map(|doc| self.version(doc)).collect()
    }

    fn word(&self, n: u64) -> io::Result<Vec<u8>> {
        let entry = self.read(
            self.section(Section::TermIndex) + n * TERM_LEN as u64,
            TERM_LEN,
        )?;
        let (at, len) = (u64::from(u32_at(&entry, 0)), u64::from(u32_at(&entry, 4)));
        if at + len > self.section_len(Section::TermText) {
            return Err(self.damaged("word outside the dictionary"));
        }
        self.read(self.section(Section::TermText) + at, len as usize)
    }

    /// Finds `term` in the sorted dictionary: `(postings offset, count)`.
    fn lookup(&self, term: &[u8]) -> io::Result<Option<(u64, u32)>> {
        let text_len = self.section_len(Section::TermText);
        let (mut low, mut high) = (0u64, u64::from(self.terms));
        while low < high {
            let mid = low + (high - low) / 2;
            let entry = self.read(
                self.section(Section::TermIndex) + mid * TERM_LEN as u64,
                TERM_LEN,
            )?;
            let (at, len) = (u64::from(u32_at(&entry, 0)), u64::from(u32_at(&entry, 4)));
            if at + len > text_len {
                return Err(self.damaged("word outside the dictionary"));
            }
            let word = self.read(self.section(Section::TermText) + at, len as usize)?;
            match word.as_slice().cmp(term) {
                std::cmp::Ordering::Less => low = mid + 1,
                std::cmp::Ordering::Greater => high = mid,
                std::cmp::Ordering::Equal => {
                    return Ok(Some((u64_at(&entry, 8), u32_at(&entry, 16))));
                }
            }
        }
        Ok(None)
    }
}

impl Part for Run {
    fn docs(&self) -> u64 {
        u64::from(self.live)
    }

    fn sum_len(&self) -> f64 {
        self.sum_len
    }

    fn metas(&self) -> io::Result<&[Meta]> {
        Ok(&self.table()?.0)
    }

    fn postings(&self, term: &str) -> io::Result<Vec<Posting>> {
        let Some((at, count)) = self.lookup(term.as_bytes())? else {
            return Ok(Vec::new());
        };
        let bytes = u64::from(count) * POSTING_LEN as u64;
        if at
            .checked_add(bytes)
            .is_none_or(|end| end > self.section_len(Section::Postings))
        {
            return Err(self.damaged("postings outside their section"));
        }
        let raw = self.read(self.section(Section::Postings) + at, bytes as usize)?;
        let mut out = Vec::with_capacity(count as usize);
        for p in raw.as_chunks::<POSTING_LEN>().0 {
            let doc = u32_at(p, 0);
            if doc >= self.records {
                return Err(self.damaged("posting names a record that does not exist"));
            }
            out.push((
                doc,
                [u16_at(p, 4), u16_at(p, 6), u16_at(p, 8), u16_at(p, 10)],
            ));
        }
        Ok(out)
    }

    fn gram_docs(&self, gram: u64) -> io::Result<Vec<u32>> {
        let (mut low, mut high) = (0u64, u64::from(self.grams));
        while low < high {
            let mid = low + (high - low) / 2;
            let entry = self.read(
                self.section(Section::GramIndex) + mid * GRAM_LEN as u64,
                GRAM_LEN,
            )?;
            match u64_at(&entry, 0).cmp(&gram) {
                std::cmp::Ordering::Less => low = mid + 1,
                std::cmp::Ordering::Greater => high = mid,
                std::cmp::Ordering::Equal => {
                    let (at, count) = (u64_at(&entry, 8), u64::from(u32_at(&entry, 16)));
                    if at
                        .checked_add(count * 4)
                        .is_none_or(|end| end > self.section_len(Section::GramPostings))
                    {
                        return Err(self.damaged("trigram postings outside their section"));
                    }
                    let raw =
                        self.read(self.section(Section::GramPostings) + at, count as usize * 4)?;
                    let docs: Vec<u32> = raw
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .map(|c| u32_at(c, 0))
                        .collect();
                    if docs.iter().any(|&doc| doc >= self.records) {
                        return Err(
                            self.damaged("trigram posting names a record that does not exist")
                        );
                    }
                    return Ok(docs);
                }
            }
        }
        Ok(Vec::new())
    }

    fn find(&self, id: u128) -> io::Result<Option<u32>> {
        Ok(self
            .table()?
            .0
            .binary_search_by_key(&id, |m| m.id)
            .ok()
            .map(|doc| doc as u32))
    }

    fn supers(&self) -> io::Result<Vec<(u128, u128)>> {
        let raw = self.read(
            self.section(Section::Supers),
            self.supers_count as usize * 32,
        )?;
        Ok(raw
            .as_chunks::<32>()
            .0
            .iter()
            .map(|c| (u128_at(c, 0), u128_at(c, 16)))
            .collect())
    }

    fn terms_with_prefix(&self, prefix: &str) -> io::Result<Vec<String>> {
        let prefix = prefix.as_bytes();
        let (mut low, mut high) = (0u64, u64::from(self.terms));
        while low < high {
            let mid = low + (high - low) / 2;
            if self.word(mid)?.as_slice() < prefix {
                low = mid + 1;
            } else {
                high = mid;
            }
        }
        let mut out = Vec::new();
        while low < u64::from(self.terms) {
            let word = self.word(low)?;
            if !word.starts_with(prefix) {
                break;
            }
            out.push(String::from_utf8_lossy(&word).into_owned());
            low += 1;
        }
        Ok(out)
    }
}

/// Damages what a power cut could: the records and the docs table are zeroed,
/// the footer stays good.
#[cfg(test)]
pub fn damage(path: &Path) {
    let mut bytes = fs::read(path).unwrap();
    let footer = bytes.len() - FOOTER_LEN;
    let end = u64_at(&bytes, footer + Section::Covered as usize * 8) as usize;
    bytes[HEADER_LEN as usize..end].fill(0);
    fs::write(path, bytes).unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::{topic_term, trigrams};

    fn temp_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "quipu-run-test-{}-{:x}",
            std::process::id(),
            crate::time::random_u64()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn versions() -> Vec<Version> {
        let base = Version {
            machine: 1,
            kind: "decision".into(),
            origin: "captured".into(),
            project: "p".into(),
            ..Version::default()
        };
        vec![
            Version {
                id: 30,
                hlc: 3,
                title: "Hook does not fsync".into(),
                what: "The hook renames the spool file. Хук быстрый.".into(),
                ..base.clone()
            },
            Version {
                id: 10,
                hlc: 1,
                title: "Storage is a log".into(),
                topic_key: "decision/storage".into(),
                origin: "agent".into(),
                seen: 3,
                supersedes: vec![5],
                ..base.clone()
            },
            Version {
                id: 20,
                hlc: 2,
                title: "Gone".into(),
                deleted: true,
                ..base
            },
        ]
    }

    #[test]
    fn written_run_answers_like_the_data_it_was_built_from() {
        let dir = temp_dir();
        let path = write(&dir, versions(), &[7, 9]).unwrap();
        let run = Run::open(&path).unwrap();
        assert_eq!(
            (run.records(), run.docs(), run.max_hlc, run.covered.clone()),
            (3, 2, 3, vec![7, 9])
        );

        // Records are stored sorted by id, whatever order they came in.
        let metas = run.metas().unwrap();
        assert_eq!(metas.iter().map(|m| m.id).collect::<Vec<_>>(), [10, 20, 30]);
        assert!(metas[0].agent && metas[0].seen == 3 && metas[1].deleted && !metas[2].agent);
        assert_eq!(run.find(30).unwrap(), Some(2));
        assert_eq!(run.find(31).unwrap(), None);
        assert_eq!(run.version(2).unwrap().title, "Hook does not fsync");
        assert_eq!(run.versions().unwrap().len(), 3);

        assert_eq!(run.postings("hook").unwrap(), vec![(2, [1, 0, 0, 1])]);
        assert_eq!(run.postings("хук").unwrap().len(), 1);
        assert_eq!(
            run.postings(&topic_term("decision/storage")).unwrap(),
            vec![(0, [0, 0, 1, 0])]
        );
        assert!(
            run.postings("gone").unwrap().is_empty(),
            "a deleted record must not be indexed"
        );
        assert!(run.postings("absent").unwrap().is_empty());
        assert_eq!(run.gram_docs(trigrams("fsync")[0]).unwrap(), vec![2]);
        assert!(run.gram_docs(1).unwrap().is_empty());
        assert_eq!(run.supers().unwrap(), vec![(5, 10)]);
        let mut projects = run
            .terms_with_prefix(crate::search::PROJECT_PREFIX)
            .unwrap();
        projects.sort();
        assert_eq!(projects, [crate::search::project_term("p")]);
        assert!(run.terms_with_prefix("zzz").unwrap().is_empty());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn damaged_files_are_not_runs() {
        let dir = temp_dir();
        let path = write(&dir, versions(), &[1]).unwrap();
        let bytes = fs::read(&path).unwrap();
        let check = |name: &str, data: &[u8]| {
            let p = dir.join(name);
            fs::write(&p, data).unwrap();
            Run::open(&p).is_err()
        };
        assert!(
            check("short", &bytes[..bytes.len() - 1]),
            "a truncated run must be rejected"
        );
        assert!(check("empty", b""));
        assert!(check("garbage", &vec![0xAB; 4096]));
        let mut wrong_magic = bytes.clone();
        wrong_magic[0] = b'X';
        assert!(check("magic", &wrong_magic));
        let mut wrong_offset = bytes.clone();
        let at = bytes.len() - FOOTER_LEN;
        wrong_offset[at..at + 8].copy_from_slice(&u64::MAX.to_le_bytes());
        assert!(check("offset", &wrong_offset));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn two_versions_of_one_record_are_refused() {
        let dir = temp_dir();
        let v = versions().remove(0);
        assert!(write(&dir, vec![v.clone(), v], &[]).is_err());
        assert!(
            fs::read_dir(&dir).unwrap().next().is_none(),
            "no file may be left behind"
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_empty_run_is_valid() {
        let dir = temp_dir();
        let run = Run::open(&write(&dir, Vec::new(), &[3]).unwrap()).unwrap();
        assert_eq!((run.records(), run.docs()), (0, 0));
        assert!(run.postings("x").unwrap().is_empty() && run.metas().unwrap().is_empty());
        fs::remove_dir_all(&dir).unwrap();
    }
}
