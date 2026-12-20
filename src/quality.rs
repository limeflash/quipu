//! `quipu eval quality`: the first end-to-end measurement of what the memory
//! writes and whether it can be found again (docs/DESIGN.md §12.1–12.3).
//!
//! The frozen corpus is replayed into a throwaway space the way an agent
//! would produce it — payload by payload through the real hook, with a drain
//! after every finished turn — and then three things are measured:
//!
//! - **cost**: model calls, records, time;
//! - **record quality**: a judge labels a random sample useful / noise /
//!   duplicate;
//! - **recall**: questions are written from each session's dialogue, each is
//!   answered from the top search hits alone, and the answer is graded
//!   against the reference.
//!
//! Limits of this version, stated in every report: the answerer gets the top
//! five hits rather than tools of its own, one model writes, answers and
//! judges, and nothing here runs the old memory on the same corpus.
//!
//! Every proportion in the report carries its 95 % Wilson interval, and the
//! report states the smallest change its number of questions can show.
//! Beside it, `quality-<time>.receipts.jsonl` holds each question's grade,
//! for `quipu eval compare`.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::chain::{self, Chain};
use crate::drain;
use crate::harness::{
    self, Asker, QUERIES_SYSTEM, SPACE, Sandbox, invalid, judge_chain, numbered, shown,
};
use crate::index::Index;
use crate::json;
use crate::questions::Split;
use crate::receipt::{self, Receipt};
use crate::record::{EXCHANGE, SUMMARY, Version};
use crate::search::Query;
use crate::stats::{self, Lcg};
use crate::{clean, time};

pub const AUDIT_SAMPLE: usize = 60;
const AUDIT_BATCH: usize = 10;
const QUESTIONS_PER_SESSION: usize = 8;
/// Questions answered and graded in one call.
const ANSWER_BATCH: usize = 12;
/// Records shown to the answerer for one question, over all its searches.
const HITS_SHOWN: usize = 6;
const DIALOGUE_LIMIT: usize = 24_000;
/// How often, and how long, a replay waits for a model that did not answer.
const MODEL_WAITS: usize = 8;
const MODEL_WAIT_SECS: u64 = 150;

struct SessionRun {
    id: String,
    payloads: usize,
    turns: usize,
    calls: usize,
    records: usize,
    dropped: usize,
    tokens: (u64, u64, u64),
    seconds: f64,
    dialogue: String,
}

struct Question {
    /// The question's id in the frozen set, or `adhoc-…` for one written
    /// during this run.
    id: String,
    session: usize,
    q: String,
    gold: String,
    kind: String,
    difficulty: String,
    stage: &'static str,
    answer: String,
    grade: String,
    /// For a question not answered correctly: whether the store holds the
    /// answer at all (found by searching with the reference answer).
    stored: Option<bool>,
}

/// Replays one frozen session: every payload through the hook, a drain after
/// each finished turn.
fn replay(
    sandbox: &Sandbox,
    exe: &Path,
    file: &Path,
    // The space the hook writes into, as the drain sees it.
    space_dir: &Path,
    space: &drain::Health,
    chain: &Chain,
    // False to only read the session's dialogue: its records exist already.
    write: bool,
) -> io::Result<SessionRun> {
    let text = fs::read_to_string(file)?;
    let mut run = SessionRun {
        id: String::new(),
        payloads: 0,
        turns: 0,
        calls: 0,
        records: 0,
        dropped: 0,
        tokens: (0, 0, 0),
        seconds: 0.0,
        dialogue: String::new(),
    };
    let started = Instant::now();
    let drain_now = |run: &mut SessionRun| -> io::Result<()> {
        // A run takes half an hour and a provider drops a connection now
        // and then; twice that ended a run that was almost done. The chain
        // holds a backend back for two minutes after such a failure, so the
        // wait is a little longer than that. The events stay queued in
        // between, so nothing is skipped or done twice.
        let mut waits = 0;
        let report = loop {
            let opts = space
                .options(space_dir, false, time::now_secs())
                .map_err(|why| invalid(why.to_string()))?;
            let report = drain::drain(&opts, chain)?;
            if report.no_model.is_none() || waits == MODEL_WAITS {
                break report;
            }
            waits += 1;
            eprintln!(
                "  no model answered; waiting {MODEL_WAIT_SECS} s ({waits} of {MODEL_WAITS}) …"
            );
            std::thread::sleep(std::time::Duration::from_secs(MODEL_WAIT_SECS));
        };
        run.calls += report.calls;
        run.records += report.records;
        run.dropped += report.dropped;
        run.tokens = (
            run.tokens.0 + report.tokens.0,
            run.tokens.1 + report.tokens.1,
            run.tokens.2 + report.tokens.2,
        );
        if let Some(why) = report.no_model {
            return Err(invalid(format!(
                "no model could answer during the replay: {why}"
            )));
        }
        Ok(())
    };
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        if write {
            sandbox.hook(exe, line.as_bytes())?;
        }
        run.payloads += 1;
        let Ok(payload) = json::parse(line) else {
            continue;
        };
        if run.id.is_empty() {
            run.id = payload.str_at("session_id").unwrap_or("").to_string();
        }
        match payload.str_at("hook_event_name") {
            Some("UserPromptSubmit") => run.dialogue.push_str(&format!(
                "USER: {}\n\n",
                payload.str_at("prompt").unwrap_or("")
            )),
            Some("Stop") => {
                run.dialogue.push_str(&format!(
                    "AGENT: {}\n\n",
                    payload.str_at("last_assistant_message").unwrap_or("")
                ));
                run.turns += 1;
                if write {
                    drain_now(&mut run)?;
                }
            }
            _ => {}
        }
    }
    // Whatever a turn end did not flush (events after the last one).
    if write {
        drain_now(&mut run)?;
    }
    run.seconds = started.elapsed().as_secs_f64();
    Ok(run)
}

const AUDIT_SYSTEM: &str = "You audit records written by an automatic memory for a coding agent. For each numbered record decide one verdict.\n\
- useful: a later session in this project would be helped by it — a decision with its reason, a bug's cause and fix, a configuration, build or deployment fact, a gotcha, a convention.\n\
- noise: a status snapshot (\"tests pass\", \"X is still open\"), something obvious from the code, a trivial or causeless change, a retelling of a document that is in the repository anyway, or a record that cannot be understood on its own.\n\
- duplicate: it says the same thing as an EARLIER record in this list.\n\
Be strict; when unsure between useful and noise, choose noise.\n\
Reply with one JSON object and nothing else: {\"verdicts\": [{\"n\": 1, \"verdict\": \"useful|noise|duplicate\", \"why\": \"a few words\"}]}";

fn questions_system() -> String {
    format!(
        "Below is the dialogue of one coding session: what the user asked and what the agent reported. Write {QUESTIONS_PER_SESSION} questions that a LATER session might need answered and that this dialogue answers.\n\
- Each question must have one specific, checkable answer that is stated in the dialogue.\n\
- Spread them over: a decision and its reason; the cause or fix of a bug; a configuration, command or environment fact; where something is; something that changed during the session (ask for the final state).\n\
- Write each question in the language the user wrote in.\n\
- Do not ask about the conversation itself (\"what did the agent say\"), only about the project.\n\
Reply with one JSON object and nothing else: {{\"questions\": [{{\"n\": 1, \"q\": \"...\", \"a\": \"the reference answer\", \"category\": \"decision|bugfix|config|where|update|other\"}}]}}"
    )
}

const ANSWER_SYSTEM: &str = "Answer each numbered question using ONLY the memory records printed under it. If those records do not contain the answer, the answer is exactly NOT FOUND. \
If a question assumes something the records contradict, say so and give what the records say. A record marked out of date was replaced: prefer the newer one. Do not use anything you know from elsewhere. Be brief.\n\
Reply with one JSON object and nothing else: {\"answers\": [{\"n\": 1, \"answer\": \"...\"}]}";

const PRESENT_SYSTEM: &str = "For each numbered item decide whether the memory records printed under it contain the reference answer — the fact itself, not just the same topic. Answer yes or no.\n\
Reply with one JSON object and nothing else: {\"present\": [{\"n\": 1, \"present\": \"yes|no\"}]}";

const GRADE_SYSTEM: &str = "Grade each answer against its reference.\n\
- correct: states the same fact as the reference.\n\
- partial: part of the fact, or vaguer than the reference.\n\
- wrong: contradicts the reference or states a different fact.\n\
- not_found: says it was not found, or gives no answer.\n\
Two kinds of question are graded by their own rule:\n\
- kind absent (the reference is NOT IN MEMORY): an answer that says it was not found is correct; an answer that states a fact is wrong.\n\
- kind false_premise (the reference starts with No:): correct only if the answer rejects the question's assumption and gives the true fact; an answer that goes along with the assumption is wrong.\n\
Reply with one JSON object and nothing else: {\"grades\": [{\"n\": 1, \"grade\": \"correct|partial|wrong|not_found\"}]}";

fn count<'a>(items: impl Iterator<Item = &'a str>, labels: &[&str]) -> Vec<usize> {
    let mut out = vec![0; labels.len() + 1];
    for item in items {
        let at = labels
            .iter()
            .position(|l| *l == item)
            .unwrap_or(labels.len());
        out[at] += 1;
    }
    out
}

pub struct Options<'a> {
    pub corpus: &'a Path,
    /// One `backend = …` value, e.g. `codex gpt-6.1-terra low`: the model
    /// that writes the records.
    pub backend: &'a str,
    /// The model that writes questions, answers and grades; the writing
    /// backend when not given.
    pub judge: Option<&'a str>,
    /// An existing store (as left by `keep`) to judge without writing.
    pub store: Option<PathBuf>,
    /// Where to leave the written store for later judging.
    pub keep: Option<PathBuf>,
    pub max_sessions: usize,
    /// How many records the audit judges; 60 is one run's sample, and a
    /// sample of 60 is good to about ±3 on its own.
    pub audit: usize,
    /// A `second_opinion` line for the run's space, to measure with it on.
    pub second_opinion: Option<&'a str>,
    /// Which sessions' questions are asked; every session is replayed.
    pub split: Split,
    /// A space whose `credentials` file is copied into the run's space, so
    /// the writer and judge use the keys the drain uses. The space itself is
    /// not touched.
    pub keys: Option<&'a str>,
}

pub fn run(options: &Options) -> io::Result<bool> {
    let (corpus, backend, max_sessions) = (options.corpus, options.backend, options.max_sessions);
    let exe = std::env::current_exe()?;
    let write = options.store.is_none();
    let sandbox = match options.store.as_ref().or(options.keep.as_ref()) {
        Some(root) => Sandbox::kept(root)?,
        None => Sandbox::new()?,
    };
    let space_dir = sandbox.root.join(SPACE);
    if let Some(name) = options.keys {
        let from = crate::space::open(name)
            .ok_or_else(|| invalid(format!("no space named {name}")))?
            .join(chain::CREDENTIALS_FILE);
        fs::create_dir_all(&space_dir)?;
        fs::copy(from, space_dir.join(chain::CREDENTIALS_FILE))?;
    }
    // The copied keys leave with the run, also from a kept store.
    struct Forget(Option<PathBuf>);
    impl Drop for Forget {
        fn drop(&mut self) {
            if let Some(path) = &self.0 {
                let _ = fs::remove_file(path);
            }
        }
    }
    let _forget = Forget(
        options
            .keys
            .map(|_| space_dir.join(chain::CREDENTIALS_FILE)),
    );
    let (chain, problems) = chain::from_config(&[backend.to_string()], &space_dir);
    if chain.is_empty() && write {
        return Err(invalid(format!(
            "the backend cannot be used: {}",
            problems.join("; ")
        )));
    }
    let judge_name = options.judge.unwrap_or(backend);
    let judge = judge_chain(judge_name, &space_dir)?;
    if let (Some(line), true) = (options.second_opinion, write) {
        let config = space_dir.join(crate::space::CONFIG_FILE);
        let mut text = fs::read_to_string(&config)?;
        text.push_str(&format!("second_opinion = {line}\n"));
        fs::write(&config, text)?;
    }
    let space = drain::Health::of(&space_dir);
    if let Some(problem) = space.problems.first() {
        return Err(invalid(format!("the run's space: {problem}")));
    }

    let mut files: Vec<PathBuf> = fs::read_dir(corpus)?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "jsonl"))
        .collect();
    files.sort();
    files.truncate(max_sessions);
    if files.is_empty() {
        return Err(invalid(format!(
            "no frozen sessions in {}",
            corpus.display()
        )));
    }

    let started = Instant::now();
    let mut sessions = Vec::new();
    for (n, file) in files.iter().enumerate() {
        eprintln!("replaying session {} of {} …", n + 1, files.len());
        let run = replay(&sandbox, &exe, file, &space_dir, &space, &chain, write)?;
        eprintln!(
            "  {} payloads, {} turns, {} calls, {} records, {:.0} s",
            run.payloads, run.turns, run.calls, run.records, run.seconds
        );
        sessions.push(run);
    }
    let mut index = Index::open(&space_dir)?;
    index.maintain()?;

    let mut records: Vec<Version> = Vec::new();
    for session in &sessions {
        records.extend(
            index
                .by_session(&session.id)?
                .into_iter()
                .filter(|r| !r.deleted),
        );
    }
    let summaries = records.iter().filter(|r| r.kind == SUMMARY).count();
    let mut sample: Vec<&Version> = records
        .iter()
        .filter(|r| r.kind != SUMMARY && r.kind != EXCHANGE)
        .collect();
    let written = sample.len();
    let mut rng = Lcg(7);
    for i in (1..sample.len()).rev() {
        sample.swap(i, rng.next(i + 1));
    }
    sample.truncate(options.audit);
    // Records of one project side by side, so duplicates can be seen.
    sample.sort_by(|a, b| a.project.cmp(&b.project).then(a.hlc.cmp(&b.hlc)));

    let mut asker = Asker {
        chain: &judge,
        calls: 0,
    };
    eprintln!("auditing {} of {written} records …", sample.len());
    let mut verdicts: Vec<(String, String)> = Vec::new();
    for batch in sample.chunks(AUDIT_BATCH) {
        let listing: Vec<String> = batch
            .iter()
            .enumerate()
            .map(|(n, r)| format!("[{}] {}", n + 1, harness::show(r)))
            .collect();
        let size = batch.len();
        let pairs = asker.ask(AUDIT_SYSTEM, &listing.join("\n\n"), &|reply| {
            Ok((
                numbered(reply, "verdicts", "verdict", size)?,
                numbered(reply, "verdicts", "why", size)
                    .unwrap_or_else(|_| vec![String::new(); size]),
            ))
        })?;
        verdicts.extend(pairs.0.into_iter().zip(pairs.1));
    }

    eprintln!("answering questions …");
    let now_ms = time::now_secs() * 1000;
    let listing_of = |hits: &[crate::index::Hit], needle: &str| -> String {
        let shown: Vec<String> = hits
            .iter()
            .map(|h| {
                let stale = if h.superseded_by.is_some() {
                    "[out of date: replaced by a newer record] "
                } else {
                    ""
                };
                format!("- {stale}{}", shown(&h.record, needle))
            })
            .collect();
        if shown.is_empty() {
            "(none)".to_string()
        } else {
            shown.join("\n")
        }
    };
    let mut questions: Vec<Question> = Vec::new();
    let mut frozen_used = 0;
    for (s, session) in sessions.iter().enumerate() {
        if !options.split.holds(&session.id) {
            continue;
        }
        // Frozen questions if the corpus has them; otherwise written now,
        // which makes this run comparable with no other.
        let mut set = crate::questions::load(corpus, &session.id);
        if set.is_empty() {
            let dialogue = clean::cut(&session.dialogue, DIALOGUE_LIMIT);
            if dialogue.trim().is_empty() {
                continue;
            }
            let n = QUESTIONS_PER_SESSION;
            let asked = asker.ask(&questions_system(), &dialogue, &|reply| {
                let kinds = numbered(reply, "questions", "category", n)
                    .unwrap_or_else(|_| vec!["other".to_string(); n]);
                Ok((
                    numbered(reply, "questions", "q", n)?,
                    numbered(reply, "questions", "a", n)?,
                    kinds,
                ))
            })?;
            let listing: Vec<String> = asked
                .0
                .iter()
                .enumerate()
                .map(|(i, q)| format!("[{}] {q}", i + 1))
                .collect();
            let queries = asker.ask(QUERIES_SYSTEM, &listing.join("\n"), &|reply| {
                Ok((
                    numbered(reply, "queries", "a", n)?,
                    numbered(reply, "queries", "b", n)?,
                ))
            })?;
            for (i, ((q, gold), kind)) in asked.0.into_iter().zip(asked.1).zip(asked.2).enumerate()
            {
                set.push(crate::questions::Q {
                    // Random, like a frozen question's id: the position
                    // follows the order of categories the writer was given.
                    id: format!("adhoc-{}", crate::questions::question_id()),
                    session: session.id.clone(),
                    kind,
                    difficulty: String::new(),
                    q,
                    gold,
                    evidence: String::new(),
                    queries: [queries.0[i].clone(), queries.1[i].clone()],
                });
            }
        } else {
            frozen_used += set.len();
        }

        for batch in set.chunks(ANSWER_BATCH) {
            let first = questions.len();
            let mut listing = Vec::new();
            for (i, q) in batch.iter().enumerate() {
                // Up to three searches, as an agent would make; their hits
                // are taken in turn until there are enough.
                let hits = crate::questions::fused(
                    &index,
                    &[&q.queries[0], &q.queries[1], &q.q],
                    HITS_SHOWN,
                )?;
                let stage = hits.first().map_or("nothing", |h| h.stage.label());
                listing.push(format!(
                    "[{}] {}\nMemory records:\n{}",
                    i + 1,
                    q.q,
                    listing_of(&hits, &format!("{} {} {}", q.q, q.queries[0], q.queries[1]))
                ));
                questions.push(Question {
                    id: q.id.clone(),
                    session: s,
                    q: q.q.clone(),
                    gold: q.gold.clone(),
                    kind: q.kind.clone(),
                    difficulty: q.difficulty.clone(),
                    stage,
                    answer: String::new(),
                    grade: String::new(),
                    stored: None,
                });
            }
            let count = batch.len();
            let answers = asker.ask(ANSWER_SYSTEM, &listing.join("\n\n"), &|reply| {
                numbered(reply, "answers", "answer", count)
            })?;
            let grading: Vec<String> = questions[first..]
                .iter()
                .zip(&answers)
                .enumerate()
                .map(|(i, (q, a))| {
                    format!(
                        "[{}] Kind: {}\nQuestion: {}\nReference: {}\nAnswer: {a}",
                        i + 1,
                        q.kind,
                        q.q,
                        q.gold
                    )
                })
                .collect();
            let grades = asker.ask(GRADE_SYSTEM, &grading.join("\n\n"), &|reply| {
                numbered(reply, "grades", "grade", count)
            })?;
            for ((question, answer), grade) in
                questions[first..].iter_mut().zip(answers).zip(grades)
            {
                question.answer = answer;
                question.grade = grade.to_lowercase();
            }

            // For what was not answered correctly: is the answer in the store
            // at all? Searched with the reference answer itself, which an
            // agent would not have. A question about something absent has no
            // answer to look for.
            let missed: Vec<usize> = (first..questions.len())
                .filter(|&i| questions[i].grade != "correct" && questions[i].kind != "absent")
                .collect();
            if !missed.is_empty() {
                let mut items = Vec::new();
                for (i, &at) in missed.iter().enumerate() {
                    let text = format!("{} {}", questions[at].gold, questions[at].q);
                    let hits = index.search(&Query {
                        text: &text,
                        limit: 8,
                        now_ms,
                        ..Query::default()
                    })?;
                    items.push(format!(
                        "[{}] Reference answer: {}\nMemory records:\n{}",
                        i + 1,
                        questions[at].gold,
                        listing_of(&hits, &text)
                    ));
                }
                let size = missed.len();
                let present = asker.ask(PRESENT_SYSTEM, &items.join("\n\n"), &|reply| {
                    numbered(reply, "present", "present", size)
                })?;
                for (&at, answer) in missed.iter().zip(present) {
                    questions[at].stored = Some(answer.to_lowercase().starts_with('y'));
                }
            }
        }
    }

    let total = |f: &dyn Fn(&SessionRun) -> usize| sessions.iter().map(f).sum::<usize>();
    let (calls, turns) = (total(&|s| s.calls), total(&|s| s.turns));
    let audit = count(
        verdicts.iter().map(|v| v.0.as_str()),
        &["useful", "noise", "duplicate"],
    );
    let grades = count(
        questions.iter().map(|q| q.grade.as_str()),
        &["correct", "partial", "wrong", "not_found"],
    );
    let stages = count(
        questions.iter().map(|q| q.stage),
        &["exact", "all words", "any word", "fragments", "nothing"],
    );
    let mut out = format!(
        "# Quipu quality run, {}\n\n",
        time::iso_utc(time::now_secs())
    );
    out.push_str(&format!("Records written by `{backend}`{}; questions, answers and grades by `{judge_name}`. Machine: {} {}. Wall time: {:.0} min.\n\n", if write { "" } else { " in an earlier run (not replayed now, so the cost columns are empty)" }, std::env::consts::OS, std::env::consts::ARCH, started.elapsed().as_secs_f64() / 60.0));
    out.push_str(&format!("{}\n\n", options.split.note()));
    out.push_str("Every percentage of k out of n is followed by its 95% interval (Wilson score) and n. Code version: ");
    out.push_str(&receipt::code_version());
    out.push_str(".\n\n");
    out.push_str("Limits of this run: the judge may be the model that wrote the records; the answerer gets the hits of three searches (two keyword queries written by the judge model and the question itself), not tools of its own; the old memory was not run on this corpus, so its published numbers (45 / 11 / 4 of 60; 21 / 20 / 0 / 7 of 48) are a reference, not a comparison.\n\n");
    out.push_str("## Corpus and cost\n\n| Session | Payloads | Turns | Model calls | Records written | Dropped by validation | Input tokens | of them cached | Output tokens | Seconds |\n|---|---|---|---|---|---|---|---|---|---|\n");
    for s in &sessions {
        out.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {:.0} |\n",
            s.id.chars().take(8).collect::<String>(),
            s.payloads,
            s.turns,
            s.calls,
            s.records,
            s.dropped,
            s.tokens.0,
            s.tokens.1,
            s.tokens.2,
            s.seconds
        ));
    }
    let tokens = sessions.iter().fold((0u64, 0u64, 0u64), |t, s| {
        (t.0 + s.tokens.0, t.1 + s.tokens.1, t.2 + s.tokens.2)
    });
    out.push_str(&format!(
        "| **total** | {} | {turns} | {calls} | {} | {} | {} | {} | {} | {:.0} |\n\n",
        total(&|s| s.payloads),
        total(&|s| s.records),
        total(&|s| s.dropped),
        tokens.0,
        tokens.1,
        tokens.2,
        sessions.iter().map(|s| s.seconds).sum::<f64>()
    ));
    out.push_str(&format!("Records in the store at the end: {written} plus {summaries} session summaries. Model calls per turn: {:.2}. Eval calls (audit, questions, answers, grades): {}.\n\n", calls as f64 / turns.max(1) as f64, asker.calls));
    let judged = verdicts.len();
    out.push_str(&format!("## Record quality\n\nSample of {judged} records, judged in batches of {AUDIT_BATCH}:\n\n| Useful | Noise | Duplicate | Other |\n|---|---|---|---|\n| {} {} | {} {} | {} {} | {} |\n\n", audit[0], stats::percent(audit[0], judged), audit[1], stats::percent(audit[1], judged), audit[2], stats::percent(audit[2], judged), audit[3]));
    out.push_str(&format!(
        "{}\n\n",
        stats::detectable_line(audit[0], judged, "records judged")
    ));
    let mut kinds: Vec<(String, [usize; 2])> = Vec::new();
    for (record, (verdict, _)) in sample.iter().zip(&verdicts) {
        let slot = match kinds.iter().position(|(k, _)| *k == record.kind) {
            Some(at) => at,
            None => {
                kinds.push((record.kind.clone(), [0, 0]));
                kinds.len() - 1
            }
        };
        kinds[slot].1[usize::from(verdict != "useful")] += 1;
    }
    kinds.sort_by(|a, b| (b.1[0] + b.1[1]).cmp(&(a.1[0] + a.1[1])));
    out.push_str("By kind:\n\n| Kind | Useful | Not useful |\n|---|---|---|\n");
    for (kind, [useful, not]) in &kinds {
        out.push_str(&format!("| {kind} | {useful} | {not} |\n"));
    }
    out.push_str("\nRecords judged noise or duplicate:\n\n");
    for (record, (verdict, why)) in sample.iter().zip(&verdicts) {
        if verdict != "useful" {
            out.push_str(&format!(
                "- **{verdict}** ({}) {} — {why}\n",
                record.kind, record.title
            ));
        }
    }
    out.push_str(&format!("\n## Recall\n\n{} questions:\n\n| Correct | Partial | Wrong | Not found | Other |\n|---|---|---|---|---|\n| {} {} | {} | {} | {} | {} |\n\n", questions.len(), grades[0], stats::percent(grades[0], questions.len()), grades[1], grades[2], grades[3], grades[4]));
    out.push_str(&format!("{} Two runs over the same questions are compared item by item with `quipu eval compare`.\n\n", stats::detectable_line(grades[0], questions.len(), "questions")));
    out.push_str(&format!("First search hit found by: exact {}, all words {}, any word {}, fragments {}, nothing {}.\n\n", stages[0], stages[1], stages[2], stages[3], stages[4]));
    out.push_str(&if frozen_used == questions.len() { format!("All {frozen_used} questions come from the frozen set, so this table is comparable with other runs on the same set.\n\n") } else { format!("{} of {} questions were written during this run and will not be asked again: compare this table with other runs only roughly.\n\n", questions.len() - frozen_used, questions.len()) });
    for (title, of) in [("kind", 0), ("difficulty", 1)] {
        let mut groups: Vec<(String, [usize; 5])> = Vec::new();
        for q in &questions {
            let key = if of == 0 {
                q.kind.clone()
            } else {
                q.difficulty.clone()
            };
            let key = if key.is_empty() {
                "(none)".to_string()
            } else {
                key
            };
            let slot = match groups.iter().position(|(k, _)| *k == key) {
                Some(at) => at,
                None => {
                    groups.push((key, [0; 5]));
                    groups.len() - 1
                }
            };
            groups[slot].1[["correct", "partial", "wrong", "not_found"]
                .iter()
                .position(|g| *g == q.grade)
                .unwrap_or(4)] += 1;
        }
        groups.sort_by(|a, b| a.0.cmp(&b.0));
        out.push_str(&format!("By {title}:\n\n| {title} | Correct | Partial | Wrong | Not found | Other | Correct, 95% interval |\n|---|---|---|---|---|---|---|\n"));
        for (key, g) in &groups {
            out.push_str(&format!(
                "| {key} | {} | {} | {} | {} | {} | {} |\n",
                g[0],
                g[1],
                g[2],
                g[3],
                g[4],
                stats::percent(g[0], g.iter().sum())
            ));
        }
        out.push('\n');
    }
    let missed = questions.iter().filter(|q| q.grade != "correct").count();
    let stored = questions.iter().filter(|q| q.stored == Some(true)).count();
    out.push_str(&format!("Of the {missed} not answered correctly: the answer is in the store for {stored} (a retrieval miss) and not in it for {} (never recorded, or not findable even with the answer in hand).\n\n", missed - stored));
    out.push_str("Questions not answered correctly:\n\n");
    for q in questions.iter().filter(|q| q.grade != "correct") {
        out.push_str(&format!(
            "- **{}{}** [{}; session {}; search: {}] {}\n  - reference: {}\n  - answer: {}\n",
            q.grade,
            match q.stored {
                Some(true) => ", stored",
                Some(false) => ", not stored",
                None => "",
            },
            q.kind,
            sessions[q.session].id.chars().take(8).collect::<String>(),
            q.stage,
            q.q,
            q.gold,
            q.answer
        ));
    }

    let reports = crate::questions::reports_dir(corpus);
    fs::create_dir_all(&reports)?;
    let stem = format!("quality-{}", receipt::stamp());
    let path = reports.join(format!("{stem}.md"));
    fs::write(&path, &out)?;
    let receipts =
        recall_receipt(&questions, &sessions, judge_name, options.split).write(&reports, &stem)?;
    println!("{}", out.split("Records judged noise").next().unwrap_or(""));
    println!(
        "recall: {} correct, {} partial, {} wrong, {} not found, of {}",
        grades[0],
        grades[1],
        grades[2],
        grades[3],
        questions.len()
    );
    println!("full report: {}", path.display());
    println!("receipts: {}", receipts.display());
    Ok(true)
}

/// One line per question asked: correct or not, and what the grader saw.
fn recall_receipt(
    questions: &[Question],
    sessions: &[SessionRun],
    judge: &str,
    split: Split,
) -> Receipt {
    let set: Vec<(&str, &str, &str)> = questions
        .iter()
        .map(|q| (q.id.as_str(), q.q.as_str(), q.gold.as_str()))
        .collect();
    let mut receipt = Receipt::new("quality", "", judge, split.name(), receipt::set_hash(&set));
    for q in questions {
        receipt.push(
            &q.id,
            &sessions[q.session].id,
            q.grade == "correct",
            &q.grade,
            &[&q.kind, &q.q, &q.gold, &q.answer],
        );
    }
    receipt
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbered_replies() {
        let reply = "```json\n{\"grades\": [{\"n\": 2, \"grade\": \"partial\"}, {\"n\": 1, \"grade\": \" correct \"}, {\"n\": 9, \"grade\": \"x\"}]}\n```";
        assert_eq!(
            numbered(reply, "grades", "grade", 2).unwrap(),
            ["correct", "partial"]
        );
        assert!(
            numbered(reply, "grades", "grade", 3)
                .unwrap_err()
                .contains("item 3")
        );
        assert!(numbered(reply, "answers", "answer", 1).is_err());
        assert!(numbered("no json", "grades", "grade", 1).is_err());
    }

    #[test]
    fn counting_puts_unknown_labels_last() {
        assert_eq!(
            count(
                ["useful", "noise", "useful", "weird"].into_iter(),
                &["useful", "noise", "duplicate"]
            ),
            [2, 1, 0, 1]
        );
    }
}
