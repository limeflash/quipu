//! The frozen question set (docs/DESIGN.md §12.1).
//!
//! Questions are written once from each frozen session's dialogue and kept,
//! so that two runs of the eval ask the same things and their difference is
//! the memory's, not the question writer's. Each question has a kind — an
//! easy fact, a reason, something that changed, a misspelled keyword, a
//! false premise, something the session never said — because a memory that
//! answers easy lookups and fails the rest should not look good.
//!
//! - `quipu eval questions` writes the set (it never overwrites one).
//! - `quipu eval label` marks, for one kept store, which records hold each
//!   answer. That needs a model once.
//! - `quipu eval rank` then scores search against those marks with no model
//!   at all: the loop for tuning ranking.
//!
//! Every scoring eval can run on a part of the set ([`Split`]): `dev`, about
//! seventy per cent of the sessions, for tuning, and `holdout`, the rest,
//! for the final measurement. The split is decided by a hash of the session
//! id, so it is the same on every run and every machine and never depends
//! on the order questions were written in.
//!
//! Question ids are opaque ([`question_id`]): an id must not tell a model
//! anything about the answer. gbrain's benchmark score fell from 500/500 to
//! 432/500 once a hint was taken out of its session ids
//! (docs/eval-bench.md:688). No eval shows an id to a model, and new ids
//! carry nothing that could help if one ever did.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::harness::{
    Asker, QUERIES_SYSTEM, SPACE, Sandbox, invalid, judge_chain, numbered, shown,
};
use crate::index::{Hit, Index};
use crate::json::{self, Value};
use crate::receipt::{self, Receipt};
use crate::record::{id_hex, parse_id};
use crate::search::Query;
use crate::stats;
use crate::view::View;

/// Characters of dialogue one set of questions is written from.
const WINDOW: usize = 12_000;
const MIN_PER_WINDOW: usize = 8;
const LABEL_CANDIDATES: usize = 14;
const LABEL_BATCH: usize = 6;

pub const KINDS: [&str; 12] = [
    "fact",
    "where",
    "number",
    "why",
    "paraphrase",
    "crosslang",
    "typo",
    "vague",
    "update",
    "multi",
    "false_premise",
    "absent",
];

#[derive(Debug, Clone, PartialEq)]
pub struct Q {
    pub id: String,
    pub session: String,
    pub kind: String,
    pub difficulty: String,
    pub q: String,
    pub gold: String,
    pub evidence: String,
    /// Two keyword queries an agent might make for this question.
    pub queries: [String; 2],
}

impl Q {
    fn to_json(&self) -> Value {
        let s = |v: &str| Value::Str(v.to_string());
        Value::Obj(
            [
                ("id", s(&self.id)),
                ("session", s(&self.session)),
                ("kind", s(&self.kind)),
                ("difficulty", s(&self.difficulty)),
                ("q", s(&self.q)),
                ("a", s(&self.gold)),
                ("evidence", s(&self.evidence)),
                ("query_a", s(&self.queries[0])),
                ("query_b", s(&self.queries[1])),
            ]
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
        )
    }

    fn from_json(v: &Value) -> Option<Q> {
        let text = |key: &str| v.str_at(key).unwrap_or("").to_string();
        let q = Q {
            id: text("id"),
            session: text("session"),
            kind: text("kind"),
            difficulty: text("difficulty"),
            q: text("q"),
            gold: text("a"),
            evidence: text("evidence"),
            queries: [text("query_a"), text("query_b")],
        };
        (!q.id.is_empty() && !q.q.is_empty() && !q.gold.is_empty()).then_some(q)
    }
}

/// Which part of the question set an eval runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Split {
    All,
    /// About [`DEV_SHARE`] per cent of the sessions: for tuning.
    Dev,
    /// The other sessions: for the final measurement, not for tuning.
    Holdout,
}

/// The share of sessions, in per cent, that falls into `dev`.
const DEV_SHARE: u64 = 70;

impl Split {
    /// `--split dev|holdout|all`; all when not given.
    pub fn parse(given: Option<&str>) -> Result<Split, String> {
        match given {
            None | Some("all") => Ok(Split::All),
            Some("dev") => Ok(Split::Dev),
            Some("holdout") => Ok(Split::Holdout),
            Some(other) => Err(format!("--split is dev, holdout or all, not {other:?}")),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Split::All => "all",
            Split::Dev => "dev",
            Split::Holdout => "holdout",
        }
    }

    /// Whether the questions of `session` belong to this part.
    pub fn holds(self, session: &str) -> bool {
        let dev = stats::hash_parts(&["quipu split", session]) % 100 < DEV_SHARE;
        match self {
            Split::All => true,
            Split::Dev => dev,
            Split::Holdout => !dev,
        }
    }

    /// The line a report states about the part it ran on.
    pub fn note(self) -> String {
        match self {
            Split::All => "Questions: the whole frozen set (split all).".to_string(),
            part => format!(
                "Questions: split {} only — sessions chosen by a hash of their id, about {DEV_SHARE}% dev and {}% holdout, the same on every run.",
                part.name(),
                100 - DEV_SHARE
            ),
        }
    }
}

/// A new question's id: random, so it says nothing. The position a question
/// was written at follows the order of [`KINDS`] (the writer is asked for
/// the twelve kinds in turn), so an id built from the position — even hashed,
/// since the position can be guessed and the hash recomputed — would name
/// the kind, and kind `absent` is the answer "not in memory". The id is
/// written into the frozen set, so it stays the same on every run. Sets
/// frozen before this keep their `<session>-<window>-<n>` ids; no eval shows
/// an id to a model, so they leak nothing as they are used.
pub(crate) fn question_id() -> String {
    format!("q{:016x}", crate::time::random_u64())
}

/// The fingerprint of the questions an eval asked, for its receipt.
pub fn set_hash(questions: &[&Q]) -> u64 {
    let parts: Vec<(&str, &str, &str)> = questions
        .iter()
        .map(|q| (q.id.as_str(), q.q.as_str(), q.gold.as_str()))
        .collect();
    receipt::set_hash(&parts)
}

/// `<eval dir>/questions`, beside the corpus.
fn dir(corpus: &Path) -> PathBuf {
    corpus.parent().unwrap_or(corpus).join("questions")
}

fn file_of(corpus: &Path, session: &str) -> PathBuf {
    let name: String = session
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(64)
        .collect();
    dir(corpus).join(format!("{name}.jsonl"))
}

/// The frozen questions of one session; empty when there are none.
pub fn load(corpus: &Path, session: &str) -> Vec<Q> {
    fs::read_to_string(file_of(corpus, session))
        .unwrap_or_default()
        .lines()
        .filter_map(|line| json::parse(line).ok())
        .filter_map(|v| Q::from_json(&v))
        .collect()
}

/// A frozen session's id and its dialogue, one entry per prompt or answer.
pub fn dialogue_of(file: &Path) -> io::Result<(String, Vec<String>)> {
    let mut session = String::new();
    let mut entries = Vec::new();
    for line in fs::read_to_string(file)?.lines() {
        let Ok(payload) = json::parse(line) else {
            continue;
        };
        if session.is_empty() {
            session = payload.str_at("session_id").unwrap_or("").to_string();
        }
        match payload.str_at("hook_event_name") {
            Some("UserPromptSubmit") => {
                entries.push(format!("USER: {}", payload.str_at("prompt").unwrap_or("")))
            }
            Some("Stop") => {
                let said = payload.str_at("last_assistant_message").unwrap_or("");
                if !said.trim().is_empty() {
                    entries.push(format!("AGENT: {said}"));
                }
            }
            _ => {}
        }
    }
    Ok((session, entries))
}

/// The dialogue cut into windows at entry boundaries.
fn windows(entries: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    for entry in entries {
        if !current.is_empty() && current.len() + entry.len() > WINDOW {
            out.push(std::mem::take(&mut current));
        }
        current.push_str(&crate::clean::cut(entry, WINDOW));
        current.push_str("\n\n");
    }
    if !current.trim().is_empty() {
        out.push(current);
    }
    out
}

const WRITE_SYSTEM: &str = "Below is part of the dialogue of one coding session: what the user asked and what the agent reported. \
A memory system recorded this session. Write questions that test whether it can recall the session later — one question of EACH of the twelve kinds below, twelve in all.\n\
\n\
1. fact (easy) — one specific fact stated in the dialogue.\n\
2. where (easy) — where something is: a file, a command, a setting, a place in the interface.\n\
3. number (easy) — a specific number, version, size or date.\n\
4. why (medium) — the reason for a decision or a change.\n\
5. paraphrase (medium) — ask about something using different words than the dialogue uses: a description instead of a name, a synonym instead of the term.\n\
6. crosslang (medium) — ask in the OTHER language than the user wrote in (English if the user wrote Russian, Russian if the user wrote English).\n\
7. typo (medium) — the key term misspelled, mis-cased or transliterated the way a person typing fast would.\n\
8. vague (hard) — a short, underspecified question as the user would really type it (\"what about the dns thing?\"); the reference is the main fact it points at.\n\
9. update (hard) — something whose state CHANGED during the dialogue; ask for the final state. The earlier state is the trap.\n\
10. multi (hard) — needs two separate facts from the dialogue put together.\n\
11. false_premise (hard) — the question assumes something the dialogue contradicts. The reference corrects the premise and gives the true fact, starting with \"No:\".\n\
12. absent (hard) — a plausible question about the same project that this dialogue does NOT answer. The reference is exactly: NOT IN MEMORY\n\
\n\
Rules:\n\
- Every reference answer except for kind absent must be supported by the dialogue: copy the supporting sentence into \"evidence\".\n\
- Each question has one specific, checkable answer. Ask about the project and the work, never about the conversation itself.\n\
- Write in the language the user wrote in, except for kind crosslang.\n\
- If nothing changed in this part of the dialogue, ask for kind update about the nearest thing that was replaced, fixed or decided against.\n\
Reply with one JSON object and nothing else: \
{\"questions\": [{\"n\": 1, \"kind\": \"fact\", \"difficulty\": \"easy|medium|hard\", \"q\": \"...\", \"a\": \"...\", \"evidence\": \"...\"}]}";

/// `quipu eval questions`: writes the question set for every frozen session
/// that does not have one yet.
pub fn freeze(corpus: &Path, judge: &str, max_windows: usize) -> io::Result<bool> {
    let sandbox = Sandbox::new()?;
    let chain = judge_chain(judge, &sandbox.root.join(SPACE))?;
    let mut asker = Asker {
        chain: &chain,
        calls: 0,
    };
    fs::create_dir_all(dir(corpus))?;

    let mut files: Vec<PathBuf> = fs::read_dir(corpus)?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "jsonl"))
        .collect();
    files.sort();
    let mut total = 0;
    for file in files {
        let (session, entries) = dialogue_of(&file)?;
        let target = file_of(corpus, &session);
        if session.is_empty() || target.exists() {
            let kept = load(corpus, &session).len();
            total += kept;
            println!(
                "{}: {kept} questions already frozen, left as they are",
                session.chars().take(8).collect::<String>()
            );
            continue;
        }
        let mut written: Vec<Q> = Vec::new();
        for window in windows(&entries).into_iter().take(max_windows) {
            let drafts = asker.ask(WRITE_SYSTEM, &window, &|reply| {
                let value = json::first_object(reply)?;
                let items = value
                    .get("questions")
                    .and_then(Value::as_array)
                    .ok_or("no \"questions\" array")?;
                let drafts: Vec<(String, String, String, String, String)> = items
                    .iter()
                    .map(|i| {
                        let text = |key: &str| i.str_at(key).unwrap_or("").trim().to_string();
                        (
                            text("kind").to_lowercase(),
                            text("difficulty").to_lowercase(),
                            text("q"),
                            text("a"),
                            text("evidence"),
                        )
                    })
                    .filter(|(kind, _, q, a, _)| {
                        KINDS.contains(&kind.as_str()) && !q.is_empty() && !a.is_empty()
                    })
                    .collect();
                if drafts.len() < MIN_PER_WINDOW {
                    Err(format!(
                        "{} usable questions, at least {MIN_PER_WINDOW} are needed",
                        drafts.len()
                    ))
                } else {
                    Ok(drafts)
                }
            })?;
            // The keyword queries are written by a call that sees only the
            // questions, so they cannot borrow wording from the answers.
            let listing: Vec<String> = drafts
                .iter()
                .enumerate()
                .map(|(n, d)| format!("[{}] {}", n + 1, d.2))
                .collect();
            let count = drafts.len();
            let queries = asker.ask(QUERIES_SYSTEM, &listing.join("\n"), &|reply| {
                Ok((
                    numbered(reply, "queries", "a", count)?,
                    numbered(reply, "queries", "b", count)?,
                ))
            })?;
            for ((kind, difficulty, q, gold, evidence), (a, b)) in
                drafts.into_iter().zip(queries.0.into_iter().zip(queries.1))
            {
                written.push(Q {
                    id: question_id(),
                    session: session.clone(),
                    kind,
                    difficulty,
                    q,
                    gold,
                    evidence,
                    queries: [a, b],
                });
            }
        }
        let body: String = written
            .iter()
            .map(|q| format!("{}\n", json::to_string(&q.to_json())))
            .collect();
        fs::write(&target, body)?;
        total += written.len();
        println!(
            "{}: {} questions frozen in {}",
            session.chars().take(8).collect::<String>(),
            written.len(),
            target.display()
        );
    }
    println!("{total} questions in all; {} model calls", asker.calls);
    Ok(total > 0)
}

/// The frozen questions of one part of the set.
pub(crate) fn of_split(corpus: &Path, split: Split) -> io::Result<Vec<Q>> {
    Ok(all(corpus)?
        .into_iter()
        .filter(|q| split.holds(&q.session))
        .collect())
}

/// `<eval dir>/reports`, where reports and receipts are written.
pub(crate) fn reports_dir(corpus: &Path) -> PathBuf {
    corpus.parent().unwrap_or(corpus).join("reports")
}

pub(crate) fn all(corpus: &Path) -> io::Result<Vec<Q>> {
    let mut out = Vec::new();
    let mut files: Vec<PathBuf> = fs::read_dir(dir(corpus))?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "jsonl"))
        .collect();
    files.sort();
    for file in files {
        out.extend(
            fs::read_to_string(file)?
                .lines()
                .filter_map(|line| json::parse(line).ok())
                .filter_map(|v| Q::from_json(&v)),
        );
    }
    Ok(out)
}

fn labels_file(store: &Path) -> PathBuf {
    store.join("labels.jsonl")
}

/// `quipu eval label`: for one kept store, asks the judge which records hold
/// each question's answer, and saves the marks beside the store.
pub fn label(corpus: &Path, store: &Path, judge: &str) -> io::Result<bool> {
    let space_dir = store.join(SPACE);
    let chain = judge_chain(judge, &space_dir)?;
    let mut asker = Asker {
        chain: &chain,
        calls: 0,
    };
    let index = Index::open(&space_dir)?;
    let questions: Vec<Q> = all(corpus)?
        .into_iter()
        .filter(|q| q.kind != "absent")
        .collect();
    let system = "For each numbered item, list the numbers of the memory records under it that contain the reference answer — the fact itself, not merely the same topic. An empty list is a valid answer.\n\
Reply with one JSON object and nothing else: {\"labels\": [{\"n\": 1, \"records\": [2, 5]}]}";

    let mut body = String::new();
    let mut with_answer = 0;
    let mut skipped = 0;
    for batch in questions.chunks(LABEL_BATCH) {
        // Candidates: what a search with the answer in hand finds, plus what
        // the question and its keyword queries find.
        let mut candidates: Vec<Vec<Hit>> = Vec::new();
        let mut items = Vec::new();
        for (n, q) in batch.iter().enumerate() {
            let mut hits: Vec<Hit> = Vec::new();
            let with_gold = format!("{} {}", q.gold, q.q);
            for text in [
                with_gold.as_str(),
                q.q.as_str(),
                q.queries[0].as_str(),
                q.queries[1].as_str(),
            ] {
                for hit in index.search(&Query {
                    text,
                    limit: 8,
                    ..Query::default()
                })? {
                    if hits.len() < LABEL_CANDIDATES
                        && !hits.iter().any(|h| h.record.id == hit.record.id)
                    {
                        hits.push(hit);
                    }
                }
            }
            let shown: Vec<String> = hits
                .iter()
                .enumerate()
                .map(|(i, h)| format!("  ({}) {}", i + 1, shown(&h.record, &with_gold)))
                .collect();
            items.push(format!(
                "[{}] Question: {}\nReference answer: {}\nMemory records:\n{}",
                n + 1,
                q.q,
                q.gold,
                if shown.is_empty() {
                    "  (none)".to_string()
                } else {
                    shown.join("\n")
                }
            ));
            candidates.push(hits);
        }
        let size = batch.len();
        let marks = match asker.ask(system, &items.join("\n\n"), &|reply| {
            let value = json::first_object(reply)?;
            let list = value
                .get("labels")
                .and_then(Value::as_array)
                .ok_or("no \"labels\" array")?;
            let mut out: Vec<Vec<usize>> = vec![Vec::new(); size];
            for item in list {
                let n = item.num_at("n").unwrap_or(0) as usize;
                if (1..=size).contains(&n) {
                    out[n - 1] = item
                        .get("records")
                        .and_then(Value::as_array)
                        .map(|r| {
                            r.iter()
                                .filter_map(|v| {
                                    if let Value::Num(x) = v {
                                        Some(*x as usize)
                                    } else {
                                        None
                                    }
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                }
            }
            Ok(out)
        }) {
            Ok(marks) => marks,
            // One batch the judge could not answer usably is left
            // unlabelled; the rest of the set is still worth having.
            Err(e) => {
                eprintln!("a batch of {size} questions was left unlabelled: {e}");
                skipped += size;
                continue;
            }
        };
        for ((q, hits), marked) in batch.iter().zip(&candidates).zip(marks) {
            let ids: Vec<Value> = marked
                .iter()
                .filter_map(|&i| hits.get(i.wrapping_sub(1)))
                .map(|h| Value::Str(id_hex(h.record.id)))
                .collect();
            with_answer += usize::from(!ids.is_empty());
            body.push_str(&format!(
                "{}\n",
                json::to_string(&Value::Obj(vec![
                    ("id".to_string(), Value::Str(q.id.clone())),
                    ("records".to_string(), Value::Arr(ids))
                ]))
            ));
        }
    }
    fs::write(labels_file(store), body)?;
    println!(
        "{} questions labelled ({skipped} left out; questions of kind absent have no answer to look for and are not counted); the store holds the answer to {with_answer} of them; {} model calls",
        questions.len() - skipped,
        asker.calls
    );
    println!("labels: {}", labels_file(store).display());
    Ok(!questions.is_empty())
}

/// The first position (1-based) at which one of `gold` appears in `hits`.
fn first_hit(hits: &[Hit], gold: &[u128]) -> Option<usize> {
    hits.iter()
        .position(|h| gold.contains(&h.record.id))
        .map(|p| p + 1)
}

/// Up to `limit` hits of several searches, taken in turn.
pub fn fused(index: &Index, texts: &[&str], limit: usize) -> io::Result<Vec<Hit>> {
    let mut lists = Vec::new();
    for text in texts {
        lists.push(
            index
                .search(&Query {
                    text,
                    limit,
                    ..Query::default()
                })?
                .into_iter(),
        );
    }
    let mut out: Vec<Hit> = Vec::new();
    loop {
        let mut any = false;
        for list in &mut lists {
            if let Some(hit) = list.next() {
                any = true;
                if out.len() < limit && !out.iter().any(|h| h.record.id == hit.record.id) {
                    out.push(hit);
                }
            }
        }
        if !any || out.len() >= limit {
            return Ok(out);
        }
    }
}

/// `quipu eval rank`: scores search on a labelled store. No model is called,
/// so it can be run after every change to ranking. Its receipt holds, per
/// question, whether the answer was in the first five hits of all three
/// searches taken in turn.
pub fn rank(corpus: &Path, store: &Path, split: Split) -> io::Result<bool> {
    let index = Index::open(&store.join(SPACE))?;
    let questions = of_split(corpus, split)?;
    let mut labelled = Vec::new();
    for line in fs::read_to_string(labels_file(store))?.lines() {
        let Ok(v) = json::parse(line) else { continue };
        let gold: Vec<u128> = v
            .get("records")
            .and_then(Value::as_array)
            .map(|r| {
                r.iter()
                    .filter_map(Value::as_str)
                    .filter_map(parse_id)
                    .collect()
            })
            .unwrap_or_default();
        if let Some(q) = questions
            .iter()
            .find(|q| Some(q.id.as_str()) == v.str_at("id"))
            && !gold.is_empty()
        {
            labelled.push((q, gold));
        }
    }
    if labelled.is_empty() {
        return Err(invalid(
            "no labelled question has a record holding its answer; run `quipu eval label` first"
                .to_string(),
        ));
    }

    const MODES: [&str; 4] = [
        "the question as asked",
        "keyword query a",
        "keyword query b",
        "all three, taken in turn",
    ];
    // Per mode: hits at 1, 3 and 5, and the sum of reciprocal ranks.
    let mut totals = [[0f64; 4]; 4];
    let mut by_kind: Vec<(String, usize, usize)> = Vec::new();
    let asked: Vec<&Q> = labelled.iter().map(|(q, _)| *q).collect();
    let mut receipt = Receipt::new("rank", "", "", split.name(), set_hash(&asked));
    for (q, gold) in &labelled {
        let searches: [Vec<&str>; 4] = [
            vec![&q.q],
            vec![&q.queries[0]],
            vec![&q.queries[1]],
            vec![&q.queries[0], &q.queries[1], &q.q],
        ];
        for (mode, texts) in searches.iter().enumerate() {
            let hits = fused(&index, texts, 10)?;
            let position = first_hit(&hits, gold);
            for (slot, k) in [1, 3, 5].into_iter().enumerate() {
                totals[mode][slot] += f64::from(position.is_some_and(|p| p <= k));
            }
            totals[mode][3] += position.map_or(0.0, |p| 1.0 / p as f64);
            if mode == 3 {
                let slot = match by_kind.iter().position(|(k, ..)| *k == q.kind) {
                    Some(at) => at,
                    None => {
                        by_kind.push((q.kind.clone(), 0, 0));
                        by_kind.len() - 1
                    }
                };
                by_kind[slot].1 += 1;
                by_kind[slot].2 += usize::from(position.is_some_and(|p| p <= 5));
                let gold_ids: Vec<String> = gold.iter().map(|id| id_hex(*id)).collect();
                let hit_ids: Vec<String> = hits.iter().map(|h| id_hex(h.record.id)).collect();
                receipt.push(
                    &q.id,
                    &q.session,
                    position.is_some_and(|p| p <= 5),
                    &position.map_or("missed".to_string(), |p| format!("rank {p}")),
                    &[
                        &q.q,
                        &q.queries[0],
                        &q.queries[1],
                        &gold_ids.join(" "),
                        &hit_ids.join(" "),
                    ],
                );
            }
        }
    }
    let n = labelled.len();
    println!(
        "search on {n} questions whose answer the store holds (of {} frozen, split {}):",
        questions.len(),
        split.name()
    );
    println!("hit@k in per cent with its 95% interval (Wilson), n={n}\n");
    println!(
        "{:<28} {:>18} {:>18} {:>18} {:>7}",
        "searching with", "hit@1", "hit@3", "hit@5", "MRR"
    );
    for (mode, name) in MODES.iter().enumerate() {
        let cell = |slot: usize| stats::percent_brief(totals[mode][slot] as usize, n);
        println!(
            "{name:<28} {:>18} {:>18} {:>18} {:>7.3}",
            cell(0),
            cell(1),
            cell(2),
            totals[mode][3] / n as f64
        );
    }
    println!(
        "\n{}",
        stats::detectable_line(totals[3][2] as usize, n, "questions")
    );
    by_kind.sort_by(|a, b| {
        KINDS
            .iter()
            .position(|k| *k == a.0)
            .cmp(&KINDS.iter().position(|k| *k == b.0))
    });
    println!("\nhit@5 with all three searches, by kind of question:");
    for (kind, count, hits) in &by_kind {
        println!(
            "  {kind:<14} {hits:>3} of {count:<3} {}",
            stats::percent(*hits, *count)
        );
    }
    let path = receipt.write(&reports_dir(corpus), &format!("rank-{}", receipt::stamp()))?;
    println!("\nreceipts: {}", path.display());
    Ok(true)
}

/// The 50th and 90th percentile of a list, 0 for an empty one.
pub(crate) fn percentiles(mut values: Vec<usize>) -> (usize, usize) {
    if values.is_empty() {
        return (0, 0);
    }
    values.sort_unstable();
    let at = |p: usize| values[((values.len() - 1) * p).div_ceil(100)];
    (at(50), at(90))
}

/// `quipu eval cost`: what the agent is given to find an answer through the
/// memory, in characters of the exact text the tools return, and in tokens
/// estimated from them (four characters to a token: an estimate for English
/// text, not a count by a tokenizer). It searches as an agent does, with
/// one keyword query and the default number of results, and then opens the
/// first record that holds the answer. No model is called.
pub fn cost(corpus: &Path, store: &Path, split: Split) -> io::Result<bool> {
    let index = Index::open(&store.join(SPACE))?;
    let questions = of_split(corpus, split)?;
    let mut items: Vec<(&Q, bool, u64)> = Vec::new();
    let mut searched = Vec::new();
    let mut opened = Vec::new();
    let mut found = 0usize;
    let mut asked = 0usize;
    for line in fs::read_to_string(labels_file(store))?.lines() {
        let Ok(v) = json::parse(line) else { continue };
        let gold: Vec<u128> = v
            .get("records")
            .and_then(Value::as_array)
            .map(|r| {
                r.iter()
                    .filter_map(Value::as_str)
                    .filter_map(parse_id)
                    .collect()
            })
            .unwrap_or_default();
        let Some(q) = questions
            .iter()
            .find(|q| Some(q.id.as_str()) == v.str_at("id"))
            .filter(|_| !gold.is_empty())
        else {
            continue;
        };
        asked += 1;
        let hits = index.search(&Query {
            text: &q.queries[0],
            limit: crate::search::DEFAULT_LIMIT,
            ..Query::default()
        })?;
        let views: Vec<View> = hits
            .iter()
            .map(|h| View {
                record: &h.record,
                found_by: Some(h.stage.label()),
                replaced_by: h.superseded_by,
            })
            .collect();
        let previews = crate::view::search_text(&q.queries[0], "project", &views);
        let gold_ids: Vec<String> = gold.iter().map(|id| id_hex(*id)).collect();
        items.push((
            q,
            hits.iter().any(|h| gold.contains(&h.record.id)),
            stats::hash_parts(&[&q.queries[0], &gold_ids.join(" "), &previews]),
        ));
        searched.push(previews.len());
        if let Some(hit) = hits.iter().find(|h| gold.contains(&h.record.id)) {
            found += 1;
            opened.push(
                View {
                    record: &hit.record,
                    found_by: None,
                    replaced_by: None,
                }
                .text(true)
                .len(),
            );
        }
    }
    if asked == 0 {
        return Err(invalid(
            "no labelled question has a record holding its answer; run `quipu eval label` first"
                .to_string(),
        ));
    }
    let tokens = |chars: usize| chars.div_ceil(4);
    let (s50, s90) = percentiles(searched.clone());
    let (o50, o90) = percentiles(opened.clone());
    let both: Vec<usize> = searched.iter().zip(&opened).map(|(s, o)| s + o).collect();
    let (b50, b90) = percentiles(both);
    println!(
        "{asked} questions whose answer the store holds; one keyword query, the default {} results, then the first record that holds the answer:\n",
        crate::search::DEFAULT_LIMIT
    );
    println!(
        "the answer is among the results: {found} of {asked}, {} (split {})",
        stats::percent(found, asked),
        split.name()
    );
    println!("{}\n", stats::detectable_line(found, asked, "questions"));
    println!(
        "{:<44} {:>8} {:>8}",
        "text given to the agent (tokens, estimated)", "median", "p90"
    );
    println!(
        "{:<44} {:>8} {:>8}",
        "search results (previews)",
        tokens(s50),
        tokens(s90)
    );
    println!(
        "{:<44} {:>8} {:>8}",
        "the record opened in full",
        tokens(o50),
        tokens(o90)
    );
    println!(
        "{:<44} {:>8} {:>8}",
        "both, when the answer was found",
        tokens(b50),
        tokens(b90)
    );
    println!(
        "{:<44} {:>8}",
        "the session-start block, at most",
        tokens(crate::context::BUDGET)
    );
    let qs: Vec<&Q> = items.iter().map(|i| i.0).collect();
    let mut receipt = Receipt::new("cost", "", "", split.name(), set_hash(&qs));
    for (q, found, inputs) in &items {
        receipt.push_hashed(
            &q.id,
            &q.session,
            *found,
            if *found { "found" } else { "not found" },
            *inputs,
        );
    }
    let path = receipt.write(&reports_dir(corpus), &format!("cost-{}", receipt::stamp()))?;
    println!("\nreceipts: {}", path.display());
    Ok(true)
}

const AGENT_SYSTEM: &str = "You are a coding agent answering a question from your memory of earlier sessions. You are shown the result of one memory search: previews of records, best first; long fields are cut. Use only those records. Reply with one JSON object and nothing else.\n\
- If the previews already contain the answer: {\"action\": \"answer\", \"answer\": \"...\"}\n\
- If one record probably holds it but its preview is cut: {\"action\": \"open\", \"id\": \"<the id of that record>\"}\n\
- If nothing in them answers the question: {\"action\": \"answer\", \"answer\": \"NOT FOUND\"}";

const OPENED_SYSTEM: &str = "Answer the question using ONLY the memory record printed below it. If the record does not contain the answer, the answer is exactly NOT FOUND. Reply with one JSON object and nothing else: {\"answer\": \"...\"}";

pub(crate) const GRADE_ANSWERS_SYSTEM: &str = "Grade each answer against its reference.\n\
- correct: states the same fact as the reference.\n\
- partial: part of the fact, or vaguer than the reference.\n\
- wrong: contradicts the reference or states a different fact.\n\
- not_found: says it was not found, or gives no answer.\n\
Reply with one JSON object and nothing else: {\"grades\": [{\"n\": 1, \"grade\": \"correct|partial|wrong|not_found\"}]}";

/// What one agent did with one search: the answer it gave and the text it
/// was given for it.
struct Attempt {
    answer: String,
    chars: usize,
    opened: bool,
}

/// `quipu eval answer-cost`: the same question answered by a model that is
/// shown the previews of a search of `limit` results (and may open one
/// record in full), for each of `limits`. It counts the text the agent was
/// given and grades the answers, so that "fewer results" is a measured
/// trade of tokens against correct answers. A sample of `max` questions
/// whose answer the store holds, spread over the set. Calls the judge
/// backend: about two calls per question and arm, and one per twelve
/// grades.
pub fn answer_cost(
    corpus: &Path,
    store: &Path,
    judge: &str,
    limits: &[usize],
    max: usize,
    split: Split,
) -> io::Result<bool> {
    let space_dir = store.join(SPACE);
    let chain = judge_chain(judge, &space_dir)?;
    let mut asker = Asker {
        chain: &chain,
        calls: 0,
    };
    let index = Index::open(&space_dir)?;
    let questions = of_split(corpus, split)?;
    let mut chosen: Vec<&Q> = Vec::new();
    for line in fs::read_to_string(labels_file(store))?.lines() {
        let Ok(v) = json::parse(line) else { continue };
        let holds = v
            .get("records")
            .and_then(Value::as_array)
            .is_some_and(|r| !r.is_empty());
        if let Some(q) = questions
            .iter()
            .find(|q| Some(q.id.as_str()) == v.str_at("id"))
            .filter(|_| holds)
        {
            chosen.push(q);
        }
    }
    if chosen.is_empty() {
        return Err(invalid(
            "no labelled question has a record holding its answer; run `quipu eval label` first"
                .to_string(),
        ));
    }
    // Evenly spread, so the sample keeps the mix of kinds.
    let step = chosen.len().div_ceil(max.max(1));
    let sample: Vec<&Q> = chosen.iter().step_by(step.max(1)).copied().collect();

    let mut report = Vec::new();
    for &limit in limits {
        let mut attempts: Vec<Attempt> = Vec::new();
        for q in &sample {
            let hits = index.search(&Query {
                text: &q.queries[0],
                limit,
                ..Query::default()
            })?;
            let views: Vec<View> = hits
                .iter()
                .map(|h| View {
                    record: &h.record,
                    found_by: Some(h.stage.label()),
                    replaced_by: h.superseded_by,
                })
                .collect();
            let previews = crate::view::search_text(&q.queries[0], "project", &views);
            let mut chars = previews.len();
            let first = asker.ask(
                AGENT_SYSTEM,
                &format!("Question: {}\n\n{previews}", q.q),
                &|reply| {
                    let v = json::first_object(reply)?;
                    match v.str_at("action") {
                        Some("answer") => {
                            Ok((String::new(), v.str_at("answer").unwrap_or("").to_string()))
                        }
                        Some("open") => {
                            Ok((v.str_at("id").unwrap_or("").to_string(), String::new()))
                        }
                        _ => Err("no action".to_string()),
                    }
                },
            )?;
            let (open_id, mut answer) = first;
            let mut opened = false;
            if !open_id.is_empty() {
                let wanted = open_id.trim().to_lowercase();
                if let Some(hit) = hits.iter().find(|h| {
                    !wanted.is_empty()
                        && id_hex(h.record.id).starts_with(&wanted[..wanted.len().min(8)])
                }) {
                    let full = View {
                        record: &hit.record,
                        found_by: None,
                        replaced_by: None,
                    }
                    .text(true);
                    chars += full.len();
                    opened = true;
                    answer = asker.ask(
                        OPENED_SYSTEM,
                        &format!("Question: {}\n\n{full}", q.q),
                        &|reply| {
                            json::first_object(reply)?
                                .str_at("answer")
                                .map(str::to_string)
                                .ok_or_else(|| "no answer".to_string())
                        },
                    )?;
                } else {
                    answer = "NOT FOUND".into();
                }
            }
            attempts.push(Attempt {
                answer,
                chars,
                opened,
            });
        }
        // Grade in batches.
        let mut grades: Vec<String> = Vec::new();
        for (batch, got) in sample
            .chunks(ANSWER_BATCH_GRADES)
            .zip(attempts.chunks(ANSWER_BATCH_GRADES))
        {
            let mut user = String::new();
            for (n, (q, a)) in batch.iter().zip(got).enumerate() {
                user.push_str(&format!(
                    "{}. question: {}\n   reference: {}\n   answer: {}\n",
                    n + 1,
                    q.q,
                    q.gold,
                    a.answer.replace('\n', " ")
                ));
            }
            let count = batch.len();
            let g = asker.ask(GRADE_ANSWERS_SYSTEM, &user, &|reply| {
                numbered(reply, "grades", "grade", count)
            })?;
            grades.extend(g);
        }
        report.push((limit, attempts, grades));
    }

    println!(
        "{} questions of {} whose answer the store holds (split {}); agent and grader: {judge}; {} model calls\n",
        sample.len(),
        chosen.len(),
        split.name(),
        asker.calls
    );
    println!(
        "{:<10} {:>8} {:>8} {:>8} {:>8} {:>8} {:>10} {:>10}",
        "results", "correct", "partial", "wrong", "notfound", "opened", "tok median", "tok mean"
    );
    for (limit, attempts, grades) in &report {
        let c = |label: &str| grades.iter().filter(|g| g.as_str() == label).count();
        let (t50, _) = percentiles(attempts.iter().map(|a| a.chars).collect());
        let mean = attempts.iter().map(|a| a.chars).sum::<usize>() / attempts.len().max(1);
        println!(
            "{:<10} {:>8} {:>8} {:>8} {:>8} {:>8} {:>10} {:>10}",
            limit,
            c("correct"),
            c("partial"),
            c("wrong"),
            c("not_found"),
            attempts.iter().filter(|a| a.opened).count(),
            t50.div_ceil(4),
            mean.div_ceil(4)
        );
    }
    println!("\n(tokens: characters given to the agent over four, an estimate)\n");
    let set = set_hash(&sample);
    let stamp = receipt::stamp();
    for (limit, attempts, grades) in &report {
        let correct = grades.iter().filter(|g| g.as_str() == "correct").count();
        println!(
            "{limit} results: correct {}",
            stats::percent(correct, grades.len())
        );
        let mut receipt = Receipt::new(
            "answer-cost",
            &format!("limit {limit}"),
            judge,
            split.name(),
            set,
        );
        for ((q, attempt), grade) in sample.iter().zip(attempts).zip(grades) {
            receipt.push(
                &q.id,
                &q.session,
                grade == "correct",
                grade,
                &[&q.q, &q.gold, &attempt.answer],
            );
        }
        let path = receipt.write(
            &reports_dir(corpus),
            &format!("answer-cost-limit{limit}-{stamp}"),
        )?;
        println!("  receipts: {}", path.display());
    }
    let n = sample.len();
    let correct = report.first().map_or(0, |(_, _, g)| {
        g.iter().filter(|g| g.as_str() == "correct").count()
    });
    println!("{}", stats::detectable_line(correct, n, "questions"));
    Ok(true)
}

pub(crate) const ANSWER_BATCH_GRADES: usize = 12;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_reads_back_as_written() {
        let q = Q {
            id: "abcd1234-0-3".into(),
            session: "abcd1234-ffff".into(),
            kind: "update".into(),
            difficulty: "hard".into(),
            q: "Какой DNS остался?".into(),
            gold: "Quad9".into(),
            evidence: "\"only Quad9\"".into(),
            queries: ["dns upstream".into(), "DNS остался".into()],
        };
        assert_eq!(
            Q::from_json(&json::parse(&json::to_string(&q.to_json())).unwrap()),
            Some(q)
        );
        assert_eq!(
            Q::from_json(&json::parse(r#"{"id":"x","q":"","a":"y"}"#).unwrap()),
            None
        );
    }

    #[test]
    fn dialogue_is_cut_at_entry_boundaries() {
        let entries: Vec<String> = (0..10)
            .map(|n| format!("USER: {n} {}", "word ".repeat(600)))
            .collect();
        let parts = windows(&entries);
        assert!(
            parts.len() >= 3 && parts.iter().all(|p| p.len() <= WINDOW + 3100),
            "{:?}",
            parts.iter().map(String::len).collect::<Vec<_>>()
        );
        assert_eq!(
            parts.concat().matches("USER:").count(),
            10,
            "no entry is lost or split"
        );
        let huge = windows(&[format!("AGENT: {}", "x".repeat(WINDOW * 3))]);
        assert_eq!(huge.len(), 1);
        assert!(huge[0].len() < WINDOW + 200 && huge[0].contains("chars omitted"));
    }

    #[test]
    fn question_ids_say_nothing_about_the_answer() {
        let ids: Vec<String> = (0..KINDS.len()).map(|_| question_id()).collect();
        for id in &ids {
            let low = id.to_lowercase();
            assert!(!low.contains("answer") && !low.contains("gold"), "{id}");
            for kind in KINDS {
                assert!(!low.contains(kind), "{id} names the kind {kind}");
            }
            assert!(!low.contains('-'), "{id} has positional parts");
            assert_eq!(id.len(), 17);
        }
        let mut unique = ids.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), ids.len());
    }

    #[test]
    fn the_split_is_stable_and_about_seventy_thirty() {
        let sessions: Vec<String> = (0..1000)
            .map(|i| format!("{i:08x}-1111-2222-3333-444455556666"))
            .collect();
        let dev = sessions.iter().filter(|s| Split::Dev.holds(s)).count();
        assert!((640..=760).contains(&dev), "{dev} of 1000 in dev");
        for s in &sessions {
            assert_ne!(Split::Dev.holds(s), Split::Holdout.holds(s));
            assert!(Split::All.holds(s));
        }
        // Fixed points, worked out apart from this code: a session's part
        // never moves, or a holdout question could end up tuned on.
        let pinned: String = (0..16)
            .map(|i| {
                if Split::Dev.holds(&format!("session-{i}")) {
                    'd'
                } else {
                    'h'
                }
            })
            .collect();
        assert_eq!(pinned, "hddddddhdhhddddh");
        assert_eq!(Split::parse(None), Ok(Split::All));
        assert_eq!(Split::parse(Some("holdout")), Ok(Split::Holdout));
        assert!(Split::parse(Some("test")).is_err());
    }

    #[test]
    fn twelve_kinds_are_asked_for() {
        for kind in KINDS {
            assert!(
                WRITE_SYSTEM.contains(&format!(". {kind} (")),
                "{kind} is missing from the instructions"
            );
        }
    }
}
