//! Search over the parts of an index (docs/DESIGN.md §4.2).
//!
//! An index is several parts: immutable runs on disk and the not yet indexed
//! tail of the log in memory. A part answers a few questions — which
//! records contain this word, what is known about record N — and this module
//! does the rest: one set of statistics over all parts, the ladder, ranking,
//! and dropping versions that a newer version in another part has replaced.
//!
//! The ladder: exact id or topic key → all words → any word → trigrams. A
//! step is taken only when the steps before it found too little, and every
//! hit says which step found it. `strict` stops after "all words", for
//! callers that need to prove something is absent.

use std::collections::{HashMap, HashSet};
use std::io;

use crate::record::{Version, fnv64};

/// The version of everything a run file bakes in: how text becomes terms
/// ([`tokenize`], `stem`), the field weights behind a record's length, the
/// hashes of project and kind, and the special term prefixes. Change any of
/// them and raise this; a run written under another version is then not
/// opened, and the index is rebuilt from the log.
pub const INDEXING: u32 = 3;

/// Field weights: title, keywords, topic key, body. Starting values from
/// docs/engram.md §5.3; to be tuned on the recall set.
pub const WEIGHTS: [f32; 4] = [5.0, 4.0, 3.0, 1.0];
const BM25_K1: f32 = 1.2;
const BM25_B: f32 = 0.75;
/// A later step of the ladder runs while fewer hits than this were found.
const ENOUGH: usize = 3;
/// Hits scoring below this share of the step's best hit are dropped.
const FLOOR: f32 = 0.2;
/// A word matches by trigrams when this share of its trigrams is present.
const TRIGRAM_MIN_SHARE: f32 = 0.5;
/// Superseded records stay findable but are pushed down.
const SUPERSEDED_FACTOR: f32 = 0.3;
const AGENT_FACTOR: f32 = 1.15;
/// A record a second opinion doubted is pushed down, less than a replaced
/// one: the doubt is a guess, a replacement is a fact.
const WEAK_FACTOR: f32 = 0.6;
/// For a record that has every query word in its title or keywords.
const ABOUT_FACTOR: f32 = 1.5;

/// One posting: a record number inside a part and the word's count per field.
pub type Posting = (u32, [u16; 4]);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Exact,
    AllWords,
    AnyWord,
    Trigrams,
}

impl Stage {
    pub fn label(self) -> &'static str {
        match self {
            Stage::Exact => "exact",
            Stage::AllWords => "all words",
            Stage::AnyWord => "any word",
            Stage::Trigrams => "fragments",
        }
    }
}

#[derive(Debug, Default)]
pub struct Query<'a> {
    pub text: &'a str,
    /// Only this project key; `None` searches every project.
    pub project: Option<&'a str>,
    pub kind: Option<&'a str>,
    /// Records that are not looked for: they take no place and raise no bar.
    pub without: Option<&'a HashSet<u128>>,
    pub strict: bool,
    pub limit: usize,
    /// For the recency boost; 0 disables it.
    pub now_ms: u64,
}

/// What ranking and filtering need to know about a record without reading
/// its text.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Meta {
    pub id: u128,
    pub hlc: u64,
    pub machine: u64,
    /// Weighted length, for BM25.
    pub len: f32,
    pub project: u64,
    pub kind: u32,
    pub deleted: bool,
    pub agent: bool,
    pub weak: bool,
    pub seen: u8,
}

impl Meta {
    pub fn of(v: &Version, len: f32) -> Meta {
        Meta {
            id: v.id,
            hlc: v.hlc,
            machine: v.machine,
            len,
            project: project_hash(&v.project),
            kind: kind_hash(&v.kind),
            deleted: v.deleted,
            agent: v.origin == crate::record::BY_HAND,
            weak: v.weak,
            seen: v.seen.min(255) as u8,
        }
    }
}

pub fn project_hash(project: &str) -> u64 {
    fnv64(1, project.as_bytes())
}

pub fn kind_hash(kind: &str) -> u32 {
    fnv64(2, kind.as_bytes()) as u32
}

/// The index term under which a record's topic key is stored whole. The
/// tokenizer never produces it, so it cannot collide with a word.
pub fn topic_term(key: &str) -> String {
    format!("\u{1}t:{}", key.to_lowercase())
}

/// The index term under which a record's session id is stored, so that
/// everything a session recorded can be listed.
pub fn session_term(session: &str) -> String {
    format!("\u{1}s:{session}")
}

/// The index term under which a record's project is stored (also for "no
/// project"), so that a project's records can be listed.
pub fn project_term(project: &str) -> String {
    format!("{PROJECT_PREFIX}{project}")
}

pub const PROJECT_PREFIX: &str = "\u{1}p:";

pub trait Part {
    /// Live records in this part.
    fn docs(&self) -> u64;
    /// Sum of their weighted lengths.
    fn sum_len(&self) -> f64;
    fn metas(&self) -> io::Result<&[Meta]>;
    fn postings(&self, term: &str) -> io::Result<Vec<Posting>>;
    fn gram_docs(&self, gram: u64) -> io::Result<Vec<u32>>;
    /// The record number of `id` in this part.
    fn find(&self, id: u128) -> io::Result<Option<u32>>;
    /// `(old, new)`: `new` supersedes `old`.
    fn supers(&self) -> io::Result<Vec<(u128, u128)>>;
    fn terms_with_prefix(&self, prefix: &str) -> io::Result<Vec<String>>;
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Found {
    pub part: usize,
    pub doc: u32,
    pub stage: Stage,
    /// The record that stands in its place, if it was replaced.
    pub superseded_by: Option<u128>,
}

/// Terms with their counts per field, trigrams, weighted length.
pub type Fields = (Vec<(String, [u16; 4])>, Vec<u64>, f32);

/// What a record contributes to an index: its terms with counts per field,
/// its trigrams, and its weighted length. A deleted record contributes
/// nothing.
pub fn index_fields(v: &Version) -> Fields {
    if v.deleted {
        return (Vec::new(), Vec::new(), 0.0);
    }
    let fields = [
        v.title.clone(),
        v.keywords.join(" "),
        v.topic_key.clone(),
        v.body(),
    ];
    let mut terms: HashMap<String, [u16; 4]> = HashMap::new();
    let mut grams = Vec::new();
    let mut len = 0.0;
    for (field, text) in fields.iter().enumerate() {
        for word in cut_terms(text, Cut::Index) {
            len += WEIGHTS[field];
            grams.extend(trigrams(&word));
            let tf = terms.entry(word).or_default();
            tf[field] = tf[field].saturating_add(1);
        }
    }
    if !v.topic_key.is_empty() {
        terms.insert(topic_term(&v.topic_key), [0, 0, 1, 0]);
    }
    if !v.session.is_empty() {
        terms.insert(session_term(&v.session), [0, 0, 0, 0]);
    }
    terms.insert(project_term(&v.project), [0, 0, 0, 0]);
    grams.sort_unstable();
    grams.dedup();
    let mut terms: Vec<_> = terms.into_iter().collect();
    terms.sort();
    (terms, grams, len)
}

/// Words of a query, as the index has them: [`words`], each reduced to its
/// singular by [`stem`], so `hook` and `hooks` are one term.
pub fn tokenize(text: &str) -> Vec<String> {
    cut_terms(text, Cut::Query)
}

/// Words to compare two texts by, with Chinese and Japanese left whole. Pairs
/// say nothing about order: `主库用MySQL，缓存用Redis` and the same with the
/// two names swapped have the same ones, and are not the same fact.
pub fn whole_words(text: &str) -> Vec<String> {
    cut_terms(text, Cut::Whole)
}

fn cut_terms(text: &str, cut: Cut) -> Vec<String> {
    words(text, cut).into_iter().map(|w| stem(&w)).collect()
}

/// English plurals only: `hooks` → `hook`, `classes` → `class`,
/// `entries` → `entry`. Deliberately small — verb forms, other languages and
/// typos are left to the trigram step — and applied to index and query
/// alike, so it can only merge forms, never lose a match.
fn stem(word: &str) -> String {
    let w = word.as_bytes();
    if w.len() < 4 || !w.iter().all(u8::is_ascii_lowercase) {
        return word.to_string();
    }
    let ends = |suffix: &str| word.ends_with(suffix);
    if ends("ies") && w.len() > 4 {
        format!("{}y", &word[..word.len() - 3])
    } else if ends("sses") || ends("xes") || ends("zes") || ends("ches") || ends("shes") {
        word[..word.len() - 2].to_string()
    } else if ends("s") && !ends("ss") && !ends("us") && !ends("is") {
        word[..word.len() - 1].to_string()
    } else if ends("che") || ends("she") || ends("ze") || ends("xe") {
        // `cache` and `caches` must meet: the plural lost `es`, so the
        // singular loses its `e`.
        word[..word.len() - 1].to_string()
    } else {
        word.to_string()
    }
}

/// Words that say nothing about what is being looked for. Dropped from
/// queries only; the index keeps every word. Plain words: [`is_stopword`]
/// stems them as the tokenizer stemmed the query.
const STOPWORDS: &[&str] = &[
    "a",
    "an",
    "the",
    "is",
    "are",
    "was",
    "were",
    "be",
    "been",
    "to",
    "of",
    "in",
    "on",
    "at",
    "for",
    "and",
    "or",
    "not",
    "no",
    "with",
    "by",
    "from",
    "as",
    "it",
    "this",
    "that",
    "these",
    "those",
    "what",
    "why",
    "how",
    "where",
    "when",
    "which",
    "who",
    "did",
    "do",
    "does",
    "we",
    "you",
    "my",
    "our",
    "can",
    "should",
    "there",
    "into",
    "about",
    "after",
    "before",
    "then",
    "than",
    "has",
    "have",
    "had",
    "и",
    "в",
    "во",
    "на",
    "с",
    "со",
    "по",
    "для",
    "что",
    "как",
    "почему",
    "зачем",
    "где",
    "когда",
    "какой",
    "какая",
    "какие",
    "какое",
    "каким",
    "какую",
    "это",
    "этот",
    "эта",
    "не",
    "или",
    "из",
    "к",
    "у",
    "о",
    "об",
    "же",
    "ли",
    "бы",
    "был",
    "была",
    "было",
    "были",
    "мы",
    "я",
    "он",
    "она",
    "они",
    "его",
    "её",
    "их",
    "при",
    "от",
    "до",
    "за",
    "чем",
    "чего",
    "кто",
    "то",
    "так",
    "уже",
    "ещё",
    "еще",
];

/// What [`words`] does with a run of Chinese or Japanese characters.
#[derive(Clone, Copy, PartialEq)]
enum Cut {
    /// Nothing: it is one word, with the Latin letters and digits in it.
    Whole,
    /// Pairs, and every border with another script.
    Index,
    /// Pairs, and a border only where a single character stands at it.
    Query,
}

/// Lowercase runs of letters and digits, at least two characters. A
/// `camelCase` word also gives its parts, so `parseConfig` is found by
/// `config`.
///
/// Chinese and Japanese put no spaces between words: a run of their
/// characters gives every two neighbours (`账单金额` → `账单`, `单金`,
/// `金额`) and is kept apart from a Latin word or a number that it touches.
/// The word with the one character next to it is a term too (`清理C盘` →
/// `理c`, `c盘`). The index has all of these; a query asks for one only where
/// a side is a single character, which gives no term of its own: `C盘` finds
/// `清理C盘缓存`, and `Stripe付款` still finds `Stripe 付款`.
fn words(text: &str, cut: Cut) -> Vec<String> {
    let mut out = Vec::new();
    for run in text.split(|c: char| !c.is_alphanumeric()) {
        if cut == Cut::Whole || !run.chars().any(han_or_kana) {
            spaced(run, &mut out);
            continue;
        }
        // One script each, so the first character tells which.
        let mut pieces: Vec<Vec<char>> = Vec::new();
        for c in run.chars() {
            match pieces.last_mut() {
                Some(piece) if han_or_kana(piece[0]) == han_or_kana(c) => piece.push(c),
                _ => pieces.push(vec![c]),
            }
        }
        for (i, piece) in pieces.iter().enumerate() {
            if han_or_kana(piece[0]) {
                out.extend(piece.windows(2).map(String::from_iter));
            } else {
                spaced(&String::from_iter(piece), &mut out);
            }
            let Some(next) = pieces.get(i + 1) else {
                continue;
            };
            if cut == Cut::Index || piece.len() == 1 || next.len() == 1 {
                let border = if han_or_kana(piece[0]) {
                    piece[piece.len() - 1..].iter().chain(next)
                } else {
                    piece.iter().chain(&next[..1])
                };
                out.push(border.collect::<String>().to_lowercase());
            }
        }
    }
    out
}

/// The terms of one word of a script that puts spaces between words.
fn spaced(word: &str, out: &mut Vec<String>) {
    if word.chars().count() < 2 {
        return;
    }
    let mut parts = Vec::new();
    let mut part = String::new();
    let mut prev_lower = false;
    for c in word.chars() {
        if c.is_uppercase() && prev_lower && !part.is_empty() {
            parts.push(std::mem::take(&mut part));
        }
        prev_lower = c.is_lowercase();
        part.extend(c.to_lowercase());
    }
    parts.push(part);
    if parts.len() > 1 {
        out.extend(parts.into_iter().filter(|p| p.chars().count() >= 2));
    }
    out.push(word.to_lowercase());
}

/// Whether `c` is Chinese or Japanese, written without spaces between words.
/// Korean is not: it puts spaces between them. The first range is `々`, `〆`
/// and `〇`, which stand inside words (`人々`); the last but one is halfwidth
/// kana.
pub(crate) fn han_or_kana(c: char) -> bool {
    matches!(c as u32, 0x3005..=0x3007 | 0x3040..=0x30FF | 0x31F0..=0x31FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0xFF66..=0xFF9F | 0x20000..=0x323AF)
}

/// Whether a word of a query tells one sentence from another: a short one of
/// a script with spaces mostly does not.
pub(crate) fn telling(word: &str) -> bool {
    word.chars().count() >= 3 || word.chars().any(han_or_kana)
}

/// Every three consecutive characters of a word, packed into one number.
pub fn trigrams(word: &str) -> Vec<u64> {
    let chars: Vec<char> = word.chars().collect();
    (0..chars.len().saturating_sub(2))
        .map(|i| {
            (u64::from(chars[i]) << 42) | (u64::from(chars[i + 1]) << 21) | u64::from(chars[i + 2])
        })
        .collect()
}

/// How many results a search returns when the query does not say.
pub const DEFAULT_LIMIT: usize = 5;

pub(crate) fn is_stopword(term: &str) -> bool {
    STOPWORDS.iter().any(|word| stem(word) == term)
}

/// The range of ids that start with a hex prefix of at least six digits.
pub fn id_range(prefix: &str) -> Option<(u128, u128)> {
    let prefix = prefix.trim().trim_start_matches('#');
    if !(crate::record::MIN_ID_PREFIX..=32).contains(&prefix.len())
        || !prefix.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return None;
    }
    // At most 104 bits, since the prefix has at least six digits.
    let bits = 4 * (32 - prefix.len()) as u32;
    let low = u128::from_str_radix(prefix, 16).ok()? << bits;
    let mask = if bits == 0 {
        0
    } else {
        u128::MAX >> (128 - bits)
    };
    Some((low, low | mask))
}

struct Searcher<'a> {
    parts: &'a [&'a dyn Part],
    metas: Vec<&'a [Meta]>,
    supers: HashMap<u128, u128>,
    query: &'a Query<'a>,
    project: Option<u64>,
    /// The hash of the user scope.
    user: u64,
    kind: Option<u32>,
    total: f32,
    avg_len: f32,
}

type Candidate = (usize, u32, f32);

impl Searcher<'_> {
    fn meta(&self, part: usize, doc: u32) -> &Meta {
        &self.metas[part][doc as usize]
    }

    fn passes(&self, part: usize, doc: u32) -> bool {
        let m = self.meta(part, doc);
        // Records about the user belong to every project.
        !m.deleted
            && self
                .project
                .is_none_or(|p| m.project == p || m.project == self.user)
            && self.kind.is_none_or(|k| m.kind == k)
            && self.query.without.is_none_or(|ids| !ids.contains(&m.id))
    }

    /// Where the current version of record `id` is, if it is live and
    /// passes the query's filters.
    fn current(&self, id: u128) -> io::Result<Option<(usize, u32)>> {
        Ok(newest(self.parts, id)?.filter(|&(part, doc)| self.passes(part, doc)))
    }

    /// The record that stands in the place of `id`, if it was replaced: what
    /// replaced it may have been replaced since.
    fn standing(&self, id: u128) -> Option<u128> {
        let mut last = *self.supers.get(&id)?;
        while let Some(&next) = self.supers.get(&last) {
            last = next;
        }
        Some(last)
    }

    /// False when another part holds a newer version of the same record.
    fn fresh(&self, part: usize, doc: u32) -> io::Result<bool> {
        let mine = self.meta(part, doc);
        for (other, p) in self.parts.iter().enumerate() {
            if other == part {
                continue;
            }
            if let Some(d) = p.find(mine.id)? {
                let theirs = self.meta(other, d);
                if (theirs.hlc, theirs.machine) > (mine.hlc, mine.machine) {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }

    fn boosted(&self, part: usize, doc: u32, score: f32) -> f32 {
        let m = self.meta(part, doc);
        let mut factor = 1.0;
        if m.agent {
            factor *= AGENT_FACTOR;
        }
        if self.supers.contains_key(&m.id) {
            factor *= SUPERSEDED_FACTOR;
        }
        if m.weak {
            factor *= WEAK_FACTOR;
        }
        factor *= 1.0 + 0.05 * (f32::from(m.seen.min(10)) / 10.0);
        if self.query.now_ms > 0 {
            let age_days = self.query.now_ms.saturating_sub(m.hlc) as f32 / 86_400_000.0;
            factor *= 1.0 + 0.1 / (1.0 + age_days / 30.0);
        }
        score * factor
    }

    /// `postings[term][part]`.
    fn bm25(&self, postings: &[Vec<Vec<Posting>>], need_all: bool) -> Vec<Candidate> {
        let mut out = Vec::new();
        let dfs: Vec<f32> = postings
            .iter()
            .map(|per_part| per_part.iter().map(Vec::len).sum::<usize>() as f32)
            .collect();
        for part in 0..self.parts.len() {
            // Per record: score, query words matched, query words in its title.
            let mut scores: HashMap<u32, (f32, usize, usize)> = HashMap::new();
            for (term, per_part) in postings.iter().enumerate() {
                let idf = (1.0 + (self.total - dfs[term] + 0.5) / (dfs[term] + 0.5))
                    .max(1.0)
                    .ln();
                for &(doc, tfs) in &per_part[part] {
                    let tf: f32 = tfs
                        .iter()
                        .zip(WEIGHTS)
                        .map(|(&n, w)| f32::from(n) * w)
                        .sum();
                    let norm = 1.0 - BM25_B + BM25_B * self.meta(part, doc).len / self.avg_len;
                    let entry = scores.entry(doc).or_insert((0.0, 0, 0));
                    entry.0 += idf * tf * (BM25_K1 + 1.0) / (tf + BM25_K1 * norm);
                    entry.1 += 1;
                    entry.2 += usize::from(tfs[0] > 0 || tfs[1] > 0);
                }
            }
            out.extend(
                scores
                    .into_iter()
                    .filter(|&(doc, (_, matched, _))| {
                        (!need_all || matched == postings.len()) && self.passes(part, doc)
                    })
                    .map(|(doc, (score, _, named))| {
                        // A record whose title or keywords carry every query
                        // word is about the subject, not merely mentioning it.
                        let about = if named == postings.len() {
                            ABOUT_FACTOR
                        } else {
                            1.0
                        };
                        (part, doc, self.boosted(part, doc, score * about))
                    }),
            );
        }
        out
    }

    /// Matches each query word on its own by shared trigrams, so one word
    /// that is close to something stored is enough ("releas" finds
    /// "release") even when the other words match nothing.
    fn by_trigrams(&self, terms: &[String]) -> io::Result<Vec<Candidate>> {
        let mut out = Vec::new();
        for (part, p) in self.parts.iter().enumerate() {
            let mut scores: HashMap<u32, f32> = HashMap::new();
            for term in terms {
                let mut grams = trigrams(term);
                grams.sort_unstable();
                grams.dedup();
                if grams.is_empty() {
                    continue;
                }
                let mut counts: HashMap<u32, u32> = HashMap::new();
                for &gram in &grams {
                    for doc in p.gram_docs(gram)? {
                        *counts.entry(doc).or_default() += 1;
                    }
                }
                for (doc, n) in counts {
                    let share = n as f32 / grams.len() as f32;
                    if share >= TRIGRAM_MIN_SHARE {
                        *scores.entry(doc).or_default() += share;
                    }
                }
            }
            out.extend(
                scores
                    .into_iter()
                    .filter(|&(doc, _)| self.passes(part, doc))
                    .map(|(doc, score)| (part, doc, self.boosted(part, doc, score))),
            );
        }
        Ok(out)
    }

    fn exact(&self) -> io::Result<Vec<Candidate>> {
        let text = self.query.text.trim();
        let mut out = Vec::new();
        if let Some((low, high)) = id_range(text) {
            let mut ids = HashSet::new();
            let mut found = Vec::new();
            for (part, metas) in self.metas.iter().enumerate() {
                for (doc, m) in metas.iter().enumerate() {
                    if (low..=high).contains(&m.id) {
                        ids.insert(m.id);
                        found.push((part, doc as u32, 1.0));
                    }
                }
            }
            // A prefix that fits several records names none of them.
            if ids.len() == 1 {
                out.append(&mut found);
            }
        }
        if text.contains('/') {
            let term = topic_term(text);
            for (part, p) in self.parts.iter().enumerate() {
                out.extend(
                    p.postings(&term)?
                        .into_iter()
                        .map(|(doc, _)| (part, doc, 1.0)),
                );
            }
        }
        out.retain(|&(part, doc, _)| self.passes(part, doc));
        Ok(out)
    }
}

/// The part that holds the current version of record `id`, and the number the
/// record has there.
fn newest(parts: &[&dyn Part], id: u128) -> io::Result<Option<(usize, u32)>> {
    let mut best = None;
    for (at, part) in parts.iter().enumerate() {
        if let Some(doc) = part.find(id)? {
            let m = &part.metas()?[doc as usize];
            let written = (m.hlc, m.machine);
            if best.is_none_or(|(last, _)| written > last) {
                best = Some((written, (at, doc)));
            }
        }
    }
    Ok(best.map(|(_, place)| place))
}

/// When a version was written, by which machine, and of which record.
type Written = (u64, u64, u128);

/// What each record is replaced by, as the current version of each live
/// record says it.
fn links(parts: &[&dyn Part]) -> io::Result<HashMap<u128, Vec<Written>>> {
    let mut links: HashMap<u128, Vec<Written>> = HashMap::new();
    for (at, part) in parts.iter().enumerate() {
        for (old, new) in part.supers()? {
            if let Some((holder, doc)) = newest(parts, new)?
                && holder == at
            {
                let m = &part.metas()?[doc as usize];
                let by = (m.hlc, m.machine, new);
                links.entry(old).or_default().push(by);
            }
        }
    }
    Ok(links)
}

/// Every record that stands in the place of `id`: what replaced it, what
/// replaced that, and so on.
pub fn successors(parts: &[&dyn Part], id: u128) -> io::Result<Vec<u128>> {
    let links = links(parts)?;
    let (mut found, mut next) = (Vec::new(), vec![id]);
    while let Some(old) = next.pop() {
        for (.., new) in links.get(&old).into_iter().flatten() {
            if *new != id && !found.contains(new) {
                found.push(*new);
                next.push(*new);
            }
        }
    }
    Ok(found)
}

/// Records that a live record has replaced: old id → the id that replaced it,
/// the one written last when there are several. Only the current version of a
/// record says what it replaced. Links that form a circle, as versions up to
/// 0.3.1 wrote them when a project went back to an earlier choice, leave the
/// record standing that was written last.
pub fn superseded(parts: &[&dyn Part]) -> io::Result<HashMap<u128, u128>> {
    let links = links(parts)?;
    let mut replaced = HashMap::new();
    for (&id, by) in &links {
        let mut by = by.clone();
        // Only what was itself replaced can lead back.
        if by.iter().any(|by| links.contains_key(&by.2))
            && let Some((at, doc)) = newest(parts, id)?
        {
            let m = &parts[at].metas()?[doc as usize];
            let written = (m.hlc, m.machine, id);
            by.retain(|by| !leads_back(&links, *by, written));
        }
        if let Some(last) = by.into_iter().max() {
            replaced.insert(id, last.2);
        }
    }
    Ok(replaced)
}

/// Whether the links lead from `from` to `to` through records written before
/// `to`.
fn leads_back(links: &HashMap<u128, Vec<Written>>, from: Written, to: Written) -> bool {
    let (mut seen, mut next) = (HashSet::from([from]), vec![from]);
    while let Some(at) = next.pop() {
        if at == to {
            return true;
        }
        if at < to {
            let on = links.get(&at.2).into_iter().flatten();
            next.extend(on.filter(|by| seen.insert(**by)));
        }
    }
    false
}

pub fn search(parts: &[&dyn Part], query: &Query) -> io::Result<Vec<Found>> {
    let limit = if query.limit == 0 {
        DEFAULT_LIMIT
    } else {
        query.limit
    };
    let mut metas = Vec::with_capacity(parts.len());
    let (mut docs, mut sum_len) = (0u64, 0f64);
    for part in parts {
        metas.push(part.metas()?);
        docs += part.docs();
        sum_len += part.sum_len();
    }
    let searcher = Searcher {
        parts,
        metas,
        supers: superseded(parts)?,
        query,
        project: query.project.map(project_hash),
        user: project_hash(crate::record::USER_SCOPE),
        kind: query.kind.map(kind_hash),
        total: docs.max(1) as f32,
        avg_len: ((sum_len / docs.max(1) as f64) as f32).max(1.0),
    };

    let mut terms = tokenize(query.text);
    terms.sort();
    terms.dedup();
    // A question's small words match everything and say nothing; without
    // them the words that name the subject decide. A query made only of
    // such words is left as it is.
    if terms.iter().any(|t| !is_stopword(t)) {
        terms.retain(|t| !is_stopword(t));
    }

    let mut hits: Vec<Found> = Vec::new();
    let mut seen: HashSet<u128> = HashSet::new();
    let mut add =
        |stage: Stage, mut found: Vec<Candidate>, hits: &mut Vec<Found>| -> io::Result<()> {
            // Best first; ties broken by record id so the order is stable.
            found.sort_by(|a, b| {
                b.2.total_cmp(&a.2)
                    .then_with(|| searcher.meta(a.0, a.1).id.cmp(&searcher.meta(b.0, b.1).id))
            });
            let best = found.first().map_or(0.0, |f| f.2);
            for (part, doc, score) in found {
                if hits.len() >= limit || score < best * FLOOR {
                    break;
                }
                let id = searcher.meta(part, doc).id;
                // Checked last: it may read other parts.
                if seen.contains(&id) || !searcher.fresh(part, doc)? {
                    continue;
                }
                seen.insert(id);
                hits.push(Found {
                    part,
                    doc,
                    stage,
                    superseded_by: searcher.standing(id),
                });
            }
            Ok(())
        };

    add(Stage::Exact, searcher.exact()?, &mut hits)?;
    if !terms.is_empty() {
        let mut postings = Vec::with_capacity(terms.len());
        for term in &terms {
            let mut per_part = Vec::with_capacity(parts.len());
            for part in parts {
                per_part.push(part.postings(term)?);
            }
            postings.push(per_part);
        }
        if hits.len() < ENOUGH {
            add(Stage::AllWords, searcher.bm25(&postings, true), &mut hits)?;
        }
        if !query.strict {
            if hits.len() < ENOUGH && terms.len() > 1 {
                add(Stage::AnyWord, searcher.bm25(&postings, false), &mut hits)?;
            }
            if hits.len() < ENOUGH {
                add(Stage::Trigrams, searcher.by_trigrams(&terms)?, &mut hits)?;
            }
        }
    }

    // A record that was replaced never comes before the record that
    // replaced it: the current state of a thing is what a reader needs
    // first, whichever of the two matched the words better.
    let mut at = 0;
    while at < hits.len() {
        if let Some(id) = hits[at].superseded_by {
            let listed = hits
                .iter()
                .position(|h| searcher.meta(h.part, h.doc).id == id);
            let newer = match listed {
                Some(pos) if pos < at => None,
                Some(pos) => Some(hits.remove(pos)),
                None => searcher.current(id)?.map(|(part, doc)| Found {
                    part,
                    doc,
                    stage: hits[at].stage,
                    superseded_by: None,
                }),
            };
            if let Some(newer) = newer {
                hits.insert(at, newer);
                at += 1;
            }
        }
        at += 1;
    }
    hits.truncate(limit);
    Ok(hits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plural_meets_its_singular() {
        for (a, b) in [
            ("cache", "caches"),
            ("size", "sizes"),
            ("box", "boxes"),
            ("hook", "hooks"),
            ("entry", "entries"),
            ("branch", "branches"),
        ] {
            assert_eq!(stem(a), stem(b), "{a} / {b}");
        }
    }

    #[test]
    fn tokenizer() {
        assert_eq!(
            tokenize("parseConfig(src/main.rs) a HTTP2"),
            [
                "parse",
                "config",
                "parseconfig",
                "src",
                "main",
                "rs",
                "http2"
            ]
        );
        assert_eq!(tokenize("Пароль-ключ"), ["пароль", "ключ"]);
        assert!(tokenize("a . - _").is_empty());
    }

    #[test]
    fn chinese_is_cut_into_pairs() {
        assert_eq!(tokenize("账单金额"), ["账单", "单金", "金额"]);
        assert_eq!(
            tokenize("用Stripe付款，v2版本"),
            ["用stripe", "stripe", "付款", "v2", "版本"]
        );
        assert_eq!(tokenize("データ保存"), ["デー", "ータ", "タ保", "保存"]);
        assert_eq!(tokenize("결제 오류"), ["결제", "오류"]);
        assert_eq!(tokenize("人々"), ["人々"]);
        assert_eq!(tokenize("ｶﾀｶﾅ"), ["ｶﾀ", "ﾀｶ", "ｶﾅ"]);
    }

    #[test]
    fn a_part_of_a_chinese_run_is_found_across_the_border_with_another_script() {
        for (query, text) in [
            ("C盘", "清理C盘缓存"),
            ("第3章", "见第3章节"),
            ("5月", "在5月份上线"),
            ("用Stripe", "使用Stripe付款"),
            ("Stripe付款", "Stripe 的付款"),
            ("A股", "看A股行情"),
        ] {
            let index = cut_terms(text, Cut::Index);
            for term in tokenize(query) {
                assert!(index.contains(&term), "{term} of {query} in {text}");
            }
        }
        assert!(!cut_terms("清理D盘", Cut::Index).contains(&"c盘".to_string()));
        assert!(!cut_terms("在12月上线", Cut::Index).contains(&"2月".to_string()));
        assert!(tokenize("库 5 C，章").is_empty());
    }

    #[test]
    fn texts_are_compared_by_whole_runs() {
        assert_eq!(
            whole_words("超时5秒，用parseConfig"),
            ["超时5秒", "用parse", "config", "用parseconfig"]
        );
        assert_ne!(
            whole_words("回复用英文，注释用中文"),
            whole_words("回复用中文，注释用英文")
        );
    }

    #[test]
    fn plurals_are_one_term_and_nothing_else_is_touched() {
        for (word, stemmed) in [
            ("hooks", "hook"),
            ("classes", "class"),
            ("entries", "entry"),
            ("boxes", "box"),
            ("patches", "patch"),
            ("fsync", "fsync"),
            ("class", "class"),
            ("status", "status"),
            ("analysis", "analysis"),
            ("bus", "bus"),
            ("http2", "http2"),
            ("ключи", "ключи"),
        ] {
            assert_eq!(stem(word), stemmed, "{word}");
        }
        assert_eq!(
            tokenize("Hooks and the hook's classes"),
            ["hook", "and", "the", "hook", "class"]
        );
    }

    #[test]
    fn id_ranges() {
        assert_eq!(id_range("#000000"), Some((0, u128::MAX >> 24)));
        assert_eq!(id_range(&"f".repeat(32)), Some((u128::MAX, u128::MAX)));
        assert_eq!(
            id_range("abcdef"),
            Some((
                0xabcdef00_00000000_00000000_00000000,
                0xabcdefff_ffffffff_ffffffff_ffffffff
            ))
        );
        for bad in ["", "abc", "nothex", &"0".repeat(33)] {
            assert_eq!(id_range(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_deleted_record_contributes_nothing_to_an_index() {
        let live = Version {
            title: "Hook latency".into(),
            topic_key: "decision/hook".into(),
            ..Version::default()
        };
        let (terms, grams, len) = index_fields(&live);
        assert!(
            terms.iter().any(|(t, _)| t == "hook")
                && terms.iter().any(|(t, _)| *t == topic_term("decision/hook"))
        );
        assert!(!grams.is_empty() && len > 0.0);
        let (terms, grams, len) = index_fields(&Version {
            deleted: true,
            ..live
        });
        assert!(terms.is_empty() && grams.is_empty() && len == 0.0);
    }
}
