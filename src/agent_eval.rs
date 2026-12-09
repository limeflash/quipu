//! The saving, measured: an agent answers the frozen questions with the
//! memory, with the project's files, and with both (docs/DESIGN.md
//! §12.11).
//!
//! The agent is a model that talks in JSON: each turn it names one tool and
//! gets the result back, up to a step limit, then answers. The tools are the
//! ones a coding agent has — list, grep, read a file of the project — and
//! the memory's own — search, open a record. Tokens are the provider's own
//! counts, summed over every turn (each turn sends the whole conversation
//! again). Answers are graded by a second model against the reference.
//!
//! Only sessions whose project is a git repository on this machine can be
//! asked without the memory: the files are read as they are now, not as they
//! were when the session ran.

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use crate::chain::Chain;
use crate::harness::{SPACE, invalid, judge_chain, numbered};
use crate::index::Index;
use crate::json::{self, Value};
use crate::questions::{
    ANSWER_BATCH_GRADES, GRADE_ANSWERS_SYSTEM, Q, Split, of_split, percentiles, reports_dir,
    set_hash,
};
use crate::receipt::{self, Receipt};
use crate::search::Query;
use crate::stats;
use crate::view::{self, View};

const MAX_STEPS: usize = 10;
/// A tool's result is cut here, so one grep cannot be the whole bill.
const MAX_RESULT: usize = 6000;
const MAX_GREP: usize = 25;
const MAX_READ_LINES: usize = 200;
const MAX_FILE: u64 = 512 * 1024;
const MAX_FILES: usize = 6000;
const MEMORY_RESULTS: usize = crate::search::DEFAULT_LIMIT;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Arm {
    Repo,
    Memory,
    Both,
}

impl Arm {
    fn name(self) -> &'static str {
        match self {
            Arm::Repo => "files only",
            Arm::Memory => "memory only",
            Arm::Both => "both",
        }
    }
    fn files(self) -> bool {
        self != Arm::Memory
    }
    fn memory(self) -> bool {
        self != Arm::Repo
    }
}

fn system_prompt(arm: Arm) -> String {
    let mut s = String::from(
        "You are a coding agent. Answer the question about a software project. Each turn reply with ONE JSON object and nothing else, naming one tool; you will get its result back. Tools:\n",
    );
    if arm.files() {
        s.push_str(
            "- {\"tool\": \"ls\", \"path\": \"dir, or . for the project's top\"}\n\
- {\"tool\": \"grep\", \"pattern\": \"a word or phrase, case-insensitive\", \"path\": \"optional folder\"} (lines that contain it, with file and line number)\n\
- {\"tool\": \"read\", \"path\": \"file\", \"from\": 1, \"to\": 120} (at most 200 lines)\n",
        );
    }
    if arm.memory() {
        s.push_str(
            "- {\"tool\": \"search\", \"query\": \"2-4 specific keywords\"} (searches the memory of earlier sessions; returns short previews of records, best first)\n\
- {\"tool\": \"get\", \"id\": \"a record's id from a search\"} (the record in full)\n",
        );
    }
    s.push_str(
        "- {\"tool\": \"answer\", \"answer\": \"your answer, short and specific\"}\n\
Use as few tool calls as you need. If you cannot find the answer, answer exactly NOT FOUND. Do not guess.",
    );
    s
}

/// A path inside the project and nothing else.
fn inside(root: &Path, given: &str) -> Option<PathBuf> {
    let path = Path::new(given.trim());
    if path.is_absolute()
        || path
            .components()
            .any(|c| matches!(c, Component::ParentDir | Component::Prefix(_)))
    {
        return None;
    }
    let full = root.join(path);
    let real = full.canonicalize().ok()?;
    real.starts_with(root.canonicalize().ok()?).then_some(real)
}

fn skip_dir(name: &str) -> bool {
    matches!(
        name,
        ".git" | "target" | "node_modules" | "dist" | ".venv" | "__pycache__" | ".serena"
    )
}

fn text_file(path: &Path) -> Option<String> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_FILE {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    if bytes.iter().take(1000).any(|b| *b == 0) {
        return None;
    }
    String::from_utf8(bytes).ok()
}

fn cut(mut text: String, limit: usize) -> String {
    if text.len() > limit {
        let mut at = limit;
        while !text.is_char_boundary(at) {
            at -= 1;
        }
        text.truncate(at);
        text.push_str("\n[result cut]");
    }
    text
}

fn tool_ls(root: &Path, path: &str) -> String {
    let Some(dir) = inside(root, if path.is_empty() { "." } else { path }) else {
        return "not a folder of the project".into();
    };
    let Ok(entries) = fs::read_dir(&dir) else {
        return "not a folder".into();
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter(|e| !skip_dir(&e.file_name().to_string_lossy()))
        .map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            if e.path().is_dir() {
                format!("{name}/")
            } else {
                name
            }
        })
        .collect();
    names.sort();
    names.join("\n")
}

fn tool_grep(root: &Path, pattern: &str, path: &str) -> String {
    let needle = pattern.trim().to_lowercase();
    if needle.is_empty() {
        return "give a word or phrase".into();
    }
    let Some(start) = inside(root, if path.is_empty() { "." } else { path }) else {
        return "not a folder of the project".into();
    };
    let base = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let mut found = Vec::new();
    let mut stack = vec![start];
    let mut seen = 0;
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            // A single file given as the path.
            continue;
        };
        let mut entries: Vec<_> = entries.filter_map(Result::ok).collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let name = entry.file_name().to_string_lossy().into_owned();
            let p = entry.path();
            if p.is_dir() {
                if !skip_dir(&name) {
                    stack.push(p);
                }
                continue;
            }
            seen += 1;
            if seen > MAX_FILES {
                break;
            }
            let Some(text) = text_file(&p) else { continue };
            for (n, line) in text.lines().enumerate() {
                if line.to_lowercase().contains(&needle) {
                    let rel = p.strip_prefix(&base).unwrap_or(&p).display().to_string();
                    let shown: String = line.trim().chars().take(180).collect();
                    found.push(format!("{rel}:{}: {shown}", n + 1));
                    if found.len() >= MAX_GREP {
                        return found.join("\n") + "\n[more lines match; narrow the search]";
                    }
                }
            }
        }
    }
    if found.is_empty() {
        "no line contains it".into()
    } else {
        found.join("\n")
    }
}

fn tool_read(root: &Path, path: &str, from: usize, to: usize) -> String {
    let Some(file) = inside(root, path) else {
        return "not a file of the project".into();
    };
    let Some(text) = text_file(&file) else {
        return "cannot be read as text".into();
    };
    let from = from.max(1);
    let to = to.max(from).min(from + MAX_READ_LINES - 1);
    text.lines()
        .enumerate()
        .skip(from - 1)
        .take(to - from + 1)
        .map(|(n, l)| format!("{:>4} {l}", n + 1))
        .collect::<Vec<_>>()
        .join("\n")
}

struct Memory<'a> {
    index: &'a Index,
    project: Option<String>,
}

impl Memory<'_> {
    fn search(&self, query: &str) -> String {
        let Ok(hits) = self.index.search(&Query {
            text: query,
            project: self.project.as_deref(),
            limit: MEMORY_RESULTS,
            ..Query::default()
        }) else {
            return "the memory cannot be read".into();
        };
        let views: Vec<View> = hits
            .iter()
            .map(|h| View {
                record: &h.record,
                found_by: Some(h.stage.label()),
                replaced_by: h.superseded_by,
            })
            .collect();
        view::search_text(query, "this project", &views)
    }

    fn get(&self, id: &str) -> String {
        match self.index.by_prefix(id.trim()) {
            Ok(Some(r)) => View {
                record: &r,
                found_by: None,
                replaced_by: None,
            }
            .text(true),
            _ => "no single record has that id".into(),
        }
    }
}

enum Step {
    Tool(String, Value),
}

/// What one agent did with one question.
struct Run {
    answer: String,
    steps: usize,
    input: u64,
    output: u64,
}

fn agent(
    chain: &Chain,
    arm: Arm,
    root: &Path,
    memory: &Memory,
    question: &str,
) -> Result<Run, String> {
    let system = system_prompt(arm);
    let mut transcript = format!("Question: {question}");
    let mut run = Run {
        answer: "NOT FOUND (step limit)".into(),
        steps: 0,
        input: 0,
        output: 0,
    };
    for _ in 0..MAX_STEPS {
        let (step, call) = chain
            .complete(&system, &transcript, crate::time::now_secs(), &|reply| {
                let v = json::first_object(reply)?;
                let tool = v.str_at("tool").ok_or("no \"tool\"")?.to_string();
                Ok(Step::Tool(tool, v))
            })
            .map_err(|e| format!("the agent model gave no usable turn: {}", e.why))?;
        run.input += call.input_tokens;
        run.output += call.output_tokens;
        run.steps += 1;
        let Step::Tool(tool, v) = step;
        let arg = |k: &str| v.str_at(k).unwrap_or("").to_string();
        let num = |k: &str, d: usize| v.num_at(k).map_or(d, |n| n as usize);
        let result = match tool.as_str() {
            "answer" => {
                run.answer = arg("answer");
                return Ok(run);
            }
            "ls" if arm.files() => tool_ls(root, &arg("path")),
            "grep" if arm.files() => tool_grep(root, &arg("pattern"), &arg("path")),
            "read" if arm.files() => tool_read(root, &arg("path"), num("from", 1), num("to", 120)),
            "search" if arm.memory() => memory.search(&arg("query")),
            "get" if arm.memory() => memory.get(&arg("id")),
            other => format!("there is no tool called {other:?} here"),
        };
        transcript.push_str(&format!(
            "\n\nYou called: {}\nResult:\n{}",
            json::to_string(&v),
            cut(result, MAX_RESULT)
        ));
    }
    Ok(run)
}

/// The project folder a session ran in, if it is a git repository here.
fn project_dir(corpus: &Path, session: &str) -> Option<PathBuf> {
    let text = fs::read_to_string(corpus.join(format!("{session}.jsonl"))).ok()?;
    let cwd = text
        .lines()
        .take(5)
        .filter_map(|l| json::parse(l).ok())
        .find_map(|v| v.str_at("cwd").map(PathBuf::from))?;
    cwd.join(".git").exists().then_some(cwd)
}

pub fn run(
    corpus: &Path,
    store: &Path,
    agent_spec: &str,
    judge_spec: &str,
    arms: &[&str],
    max: usize,
    split: Split,
) -> io::Result<bool> {
    let space_dir = store.join(SPACE);
    let agent_chain = judge_chain(agent_spec, &space_dir)?;
    let judge = judge_chain(judge_spec, &space_dir)?;
    let index = Index::open(&space_dir)?;
    let arms: Vec<Arm> = arms
        .iter()
        .filter_map(|a| match *a {
            "files" => Some(Arm::Repo),
            "memory" => Some(Arm::Memory),
            "both" => Some(Arm::Both),
            _ => None,
        })
        .collect();
    if arms.is_empty() {
        return Err(invalid("arms are files, memory, both".to_string()));
    }
    // Questions with one checkable answer, from sessions whose project is here.
    let questions = of_split(corpus, split)?;
    let mut eligible: Vec<(&Q, PathBuf)> = Vec::new();
    for q in &questions {
        if q.kind == "absent" || q.kind == "false_premise" {
            continue;
        }
        if let Some(dir) = project_dir(corpus, &q.session) {
            eligible.push((q, dir));
        }
    }
    if eligible.is_empty() {
        return Err(invalid(
            "no frozen session has a git project on this machine".to_string(),
        ));
    }
    let step = eligible.len().div_ceil(max.max(1));
    let sample: Vec<&(&Q, PathBuf)> = eligible.iter().step_by(step.max(1)).collect();
    let projects: std::collections::BTreeSet<String> = sample
        .iter()
        .map(|(_, d)| {
            d.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        })
        .collect();

    let mut table = Vec::new();
    for arm in arms {
        let mut runs: Vec<Run> = Vec::new();
        for (n, (q, dir)) in sample.iter().map(|x| (&x.0, &x.1)).enumerate() {
            let project = index
                .by_session(&q.session)
                .ok()
                .and_then(|v| v.into_iter().map(|r| r.project).find(|p| !p.is_empty()));
            let memory = Memory {
                index: &index,
                project,
            };
            let run = match agent(&agent_chain, arm, dir, &memory, &q.q) {
                Ok(run) => run,
                Err(why) => {
                    eprintln!("  {} question {}: {why}", arm.name(), n + 1);
                    Run {
                        answer: "NOT FOUND (agent failed)".into(),
                        steps: 0,
                        input: 0,
                        output: 0,
                    }
                }
            };
            eprintln!(
                "  {} {}/{}: {} steps, {} tokens",
                arm.name(),
                n + 1,
                sample.len(),
                run.steps,
                run.input + run.output
            );
            runs.push(run);
        }
        let mut grades: Vec<String> = Vec::new();
        let qs: Vec<&Q> = sample.iter().map(|x| x.0).collect();
        for (batch, got) in qs
            .chunks(ANSWER_BATCH_GRADES)
            .zip(runs.chunks(ANSWER_BATCH_GRADES))
        {
            let mut user = String::new();
            for (i, (q, r)) in batch.iter().zip(got).enumerate() {
                user.push_str(&format!(
                    "{}. question: {}\n   reference: {}\n   answer: {}\n",
                    i + 1,
                    q.q,
                    q.gold,
                    r.answer.replace('\n', " ")
                ));
            }
            let count = batch.len();
            let (g, _) = judge
                .complete(
                    GRADE_ANSWERS_SYSTEM,
                    &user,
                    crate::time::now_secs(),
                    &|reply| numbered(reply, "grades", "grade", count),
                )
                .map_err(|e| invalid(format!("the grader gave no usable answer: {}", e.why)))?;
            grades.extend(g);
        }
        table.push((arm, runs, grades));
    }

    println!(
        "{} questions from {} project(s) ({}; split {}); agent: {agent_spec}; grader: {judge_spec}\n",
        sample.len(),
        projects.len(),
        projects.into_iter().collect::<Vec<_>>().join(", "),
        split.name()
    );
    println!(
        "{:<12} {:>7} {:>7} {:>6} {:>8} {:>7} {:>13} {:>13}",
        "", "correct", "partial", "wrong", "notfound", "steps", "tokens median", "tokens mean"
    );
    for (arm, runs, grades) in &table {
        let c = |l: &str| grades.iter().filter(|g| g.as_str() == l).count();
        let totals: Vec<usize> = runs.iter().map(|r| (r.input + r.output) as usize).collect();
        let (t50, _) = percentiles(totals.clone());
        println!(
            "{:<12} {:>7} {:>7} {:>6} {:>8} {:>7.1} {:>13} {:>13}",
            arm.name(),
            c("correct"),
            c("partial"),
            c("wrong"),
            c("not_found"),
            runs.iter().map(|r| r.steps).sum::<usize>() as f64 / runs.len().max(1) as f64,
            t50,
            totals.iter().sum::<usize>() / totals.len().max(1)
        );
    }
    println!("\n(tokens: the provider's own counts, input and output of every turn, summed)\n");
    let qs: Vec<&Q> = sample.iter().map(|x| x.0).collect();
    let set = set_hash(&qs);
    let stamp = receipt::stamp();
    for (arm, runs, grades) in &table {
        let correct = grades.iter().filter(|g| g.as_str() == "correct").count();
        println!(
            "{:<12} correct {}",
            arm.name(),
            stats::percent(correct, grades.len())
        );
        // The judge in the header names both models: a change of either
        // one makes another measurement.
        let mut receipt = Receipt::new(
            "agent-cost",
            arm.name(),
            &format!("agent {agent_spec}; grader {judge_spec}"),
            split.name(),
            set,
        );
        for ((q, run), grade) in qs.iter().zip(runs).zip(grades) {
            receipt.push(
                &q.id,
                &q.session,
                grade == "correct",
                grade,
                &[&q.q, &q.gold, &run.answer],
            );
        }
        let slug: String = arm.name().replace(' ', "-");
        let path = receipt.write(&reports_dir(corpus), &format!("agent-cost-{slug}-{stamp}"))?;
        println!("  receipts: {}", path.display());
    }
    let correct = table.first().map_or(0, |(_, _, g)| {
        g.iter().filter(|g| g.as_str() == "correct").count()
    });
    println!(
        "{}",
        stats::detectable_line(correct, sample.len(), "questions")
    );
    Ok(true)
}
