//! The eval harness (docs/DESIGN.md §12). It measures; it holds no
//! memory logic.
//!
//! The commands and what each measures are listed by `quipu eval` itself
//! ([`USAGE`]).
//!
//! All of them work in a throwaway directory, or in one named with `--keep`
//! or `--store`, and never touch a real space.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::freeze as transcript;
use crate::harness::{SPACE, Sandbox};
use crate::questions::Split;
use crate::receipt::{self, Receipt};
use crate::stats::{self, Lcg};
use crate::{json, redact, space};

const WARMUP: usize = 20;

pub fn run(args: &[String]) -> i32 {
    match args.first().map(String::as_str) {
        Some("hook-latency") => {
            let runs = match args.get(1).map(String::as_str) {
                Some("--runs") => args.get(2).and_then(|n| n.parse().ok()).unwrap_or(0),
                None => 500,
                _ => 0,
            };
            if runs == 0 {
                eprintln!("usage: quipu eval hook-latency [--runs N]");
                return 2;
            }
            report(hook_latency(runs))
        }
        Some("redaction") => report(redaction()),
        // Read only: it opens a real space, but writes nothing to it.
        Some("attacks") => {
            let at = args.iter().position(|a| a == "--split");
            // A bare or repeated --split must not fall back to all: that
            // would show the holdout half by accident.
            if args.iter().filter(|a| *a == "--split").count() > 1
                || at.is_some_and(|i| args.get(i + 1).is_none_or(|v| v.starts_with("--")))
            {
                eprintln!("--split takes one value: dev, holdout or all");
                return 2;
            }
            let split = match Split::parse(at.and_then(|i| args.get(i + 1)).map(String::as_str)) {
                Ok(split) => split,
                Err(e) => {
                    eprintln!("{e}");
                    return 2;
                }
            };
            let file = args[1..]
                .iter()
                .enumerate()
                .find(|(i, a)| Some(i + 1) != at && Some(*i) != at && !a.starts_with("--"))
                .map(|(_, a)| a.as_str());
            match crate::attacks::report(file, split) {
                Ok(text) => {
                    print!("{text}");
                    0
                }
                Err(e) => {
                    eprintln!("eval failed: {e}");
                    1
                }
            }
        }
        Some(which @ ("trust" | "grounding")) => {
            let name = match args.get(1).map(String::as_str) {
                Some("--space") => args.get(2).map_or("", String::as_str),
                None => "personal",
                _ => "",
            };
            let Some(dir) = space::open(name) else {
                eprintln!("no space named '{name}'");
                return 2;
            };
            let audit = if which == "trust" {
                crate::trust::audit
            } else {
                crate::grounding::audit
            };
            match audit(&dir) {
                Ok(text) => {
                    print!("{text}");
                    0
                }
                Err(e) => {
                    eprintln!("eval failed: {e}");
                    1
                }
            }
        }
        Some("freeze") => match args.get(1) {
            Some(transcript) => {
                let out = match (args.get(2).map(String::as_str), args.get(3)) {
                    (Some("--out"), Some(dir)) => Some(PathBuf::from(dir)),
                    _ => None,
                };
                report(freeze(Path::new(transcript), out))
            }
            None => usage(),
        },
        Some("store-stress") => {
            let number = |flag: &str, default: usize| match args.iter().position(|a| a == flag) {
                Some(at) => args.get(at + 1).and_then(|n| n.parse().ok()).unwrap_or(0),
                None => default,
            };
            match (number("--writers", 4), number("--rounds", 20)) {
                (0, _) | (_, 0) => usage(),
                (writers, rounds) => report(crate::stress::run(
                    writers,
                    rounds,
                    args.iter().any(|a| a == "--compact"),
                )),
            }
        }
        Some("store-stress-worker") => match (
            args.get(1),
            args.get(2).and_then(|n| n.parse().ok()),
            args.get(3).and_then(|n| n.parse().ok()),
        ) {
            (Some(dir), Some(worker), Some(seed)) => crate::stress::worker(
                Path::new(dir),
                worker,
                seed,
                args.get(4).is_some_and(|a| a == "compact"),
            ),
            _ => usage(),
        },
        Some("search-latency") => {
            let number = |flag: &str, default: usize| match args.iter().position(|a| a == flag) {
                Some(at) => args.get(at + 1).and_then(|n| n.parse().ok()).unwrap_or(0),
                None => default,
            };
            let (records, per_segment) = (number("--records", 20_000), number("--per-segment", 5));
            if records == 0 || per_segment == 0 {
                usage()
            } else {
                report(search_latency(
                    records,
                    per_segment,
                    args.iter().any(|a| a == "--compact"),
                ))
            }
        }
        Some("quality") => {
            let flag = |name: &str| {
                args.iter()
                    .position(|a| a == name)
                    .and_then(|at| args.get(at + 1))
            };
            let Some(backend) = flag("--backend") else {
                return usage();
            };
            let corpus = match flag("--corpus") {
                Some(dir) => PathBuf::from(dir),
                None => match corpus_dir() {
                    Ok(dir) => dir,
                    Err(e) => {
                        eprintln!("eval failed: {e}");
                        return 1;
                    }
                },
            };
            let sessions = flag("--sessions")
                .and_then(|n| n.parse().ok())
                .unwrap_or(usize::MAX);
            let split = match Split::parse(flag("--split").map(String::as_str)) {
                Ok(split) => split,
                Err(e) => {
                    eprintln!("{e}");
                    return 2;
                }
            };
            let options = crate::quality::Options {
                corpus: &corpus,
                backend,
                judge: flag("--judge").map(String::as_str),
                store: flag("--store").map(PathBuf::from),
                keep: flag("--keep").map(PathBuf::from),
                max_sessions: sessions,
                audit: flag("--audit")
                    .and_then(|n| n.parse().ok())
                    .unwrap_or(crate::quality::AUDIT_SAMPLE),
                second_opinion: flag("--second-opinion").map(String::as_str),
                split,
                keys: flag("--keys").map(String::as_str),
            };
            report(crate::quality::run(&options))
        }
        Some(
            command @ ("questions" | "label" | "rank" | "cost" | "answer-cost" | "agent-cost"),
        ) => {
            let flag = |name: &str| {
                args.iter()
                    .position(|a| a == name)
                    .and_then(|at| args.get(at + 1))
            };
            let corpus = match flag("--corpus")
                .map(PathBuf::from)
                .map_or_else(corpus_dir, Ok)
            {
                Ok(dir) => dir,
                Err(e) => {
                    eprintln!("eval failed: {e}");
                    return 1;
                }
            };
            let store = flag("--store").map(PathBuf::from);
            let split = match Split::parse(flag("--split").map(String::as_str)) {
                Ok(split) => split,
                Err(e) => {
                    eprintln!("{e}");
                    return 2;
                }
            };
            match (command, flag("--judge"), store) {
                ("questions", Some(judge), _) => report(crate::questions::freeze(
                    &corpus,
                    judge,
                    flag("--windows").and_then(|n| n.parse().ok()).unwrap_or(5),
                )),
                ("label", Some(judge), Some(store)) => {
                    report(crate::questions::label(&corpus, &store, judge))
                }
                ("rank", _, Some(store)) => report(crate::questions::rank(&corpus, &store, split)),
                ("answer-cost", Some(judge), Some(store)) => report(crate::questions::answer_cost(
                    &corpus,
                    &store,
                    judge,
                    &flag("--limits")
                        .map(|l| l.split(',').filter_map(|n| n.trim().parse().ok()).collect())
                        .unwrap_or_else(|| vec![5, 10]),
                    flag("--max").and_then(|n| n.parse().ok()).unwrap_or(60),
                    split,
                )),
                ("agent-cost", Some(judge), Some(store)) => match flag("--agent") {
                    Some(agent) => report(crate::agent_eval::run(
                        &corpus,
                        &store,
                        agent,
                        judge,
                        &flag("--arms")
                            .map_or("files,memory,both", String::as_str)
                            .split(',')
                            .collect::<Vec<_>>(),
                        flag("--max").and_then(|n| n.parse().ok()).unwrap_or(30),
                        split,
                    )),
                    None => usage(),
                },
                ("cost", _, Some(store)) => report(crate::questions::cost(&corpus, &store, split)),
                _ => usage(),
            }
        }
        Some("compare") => match (args.get(1), args.get(2)) {
            (Some(a), Some(b)) => report(receipt::compare(Path::new(a), Path::new(b))),
            _ => usage(),
        },
        Some("replay") => match args.get(1) {
            Some(frozen) => report(replay(Path::new(frozen))),
            None => usage(),
        },
        Some("helpers") => match args.get(1) {
            Some(frozen) => report(crate::helper_commands::measure(Path::new(frozen))),
            None => usage(),
        },
        Some("temporary") => crate::temporary_eval::run(&args[1..]),
        Some("said") => match (args.get(1), args.get(2).map(String::as_str), args.get(3)) {
            (Some(cases), Some("--backend"), Some(backend)) => {
                let keys = match (args.get(4).map(String::as_str), args.get(5)) {
                    (Some("--keys"), Some(space)) => Some(space.as_str()),
                    _ => None,
                };
                report(said(Path::new(cases), backend, keys))
            }
            _ => usage(),
        },
        _ => usage(),
    }
}

fn report(result: std::io::Result<bool>) -> i32 {
    match result {
        Ok(true) => 0,
        Ok(false) => 1,
        Err(e) => {
            eprintln!("eval failed: {e}");
            1
        }
    }
}

fn q(s: &str) -> String {
    let mut out = String::new();
    json::write_str(s, &mut out);
    out
}

fn payload(event: &str, rest: &str) -> String {
    format!(
        r#"{{"session_id":"eval-session","cwd":"/work/repo","hook_event_name":"{event}",{rest}}}"#
    )
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    let rank = ((sorted.len() as f64) * p).ceil() as usize;
    sorted[rank.clamp(1, sorted.len()) - 1]
}

fn hook_latency(runs: usize) -> std::io::Result<bool> {
    let exe = std::env::current_exe()?;
    let sandbox = Sandbox::new()?;

    let code = "let value = compute(input)?; // changed line\n".repeat(45); // ~2 KB
    let log = "test module::case_name ... ok (12 ms)\n".repeat(5_400); // ~200 KB
    let transcript = sandbox.root.join("transcript.jsonl");
    let line = format!(
        r#"{{"type":"assistant","message":{{"content":[{{"type":"text","text":{}}}]}}}}"#,
        q(&"Done. ".repeat(300))
    );
    fs::write(
        &transcript,
        format!("{line}\n").repeat(600_000 / (line.len() + 1) + 1),
    )?;

    let classes: Vec<(&str, String, bool)> = vec![
        (
            "Edit, 4 KB",
            payload(
                "PostToolUse",
                &format!(
                    r#""tool_name":"Edit","tool_input":{{"file_path":"/work/repo/src/a.rs","old_string":{},"new_string":{}}}"#,
                    q(&code),
                    q(&code)
                ),
            ),
            true,
        ),
        (
            "Bash, 200 KB output",
            payload(
                "PostToolUse",
                &format!(
                    r#""tool_name":"Bash","tool_input":{{"command":"cargo test"}},"tool_response":{{"stdout":{},"stderr":""}}"#,
                    q(&log)
                ),
            ),
            true,
        ),
        (
            "Read (touch)",
            payload(
                "PostToolUse",
                &format!(
                    r#""tool_name":"Read","tool_input":{{"file_path":"/work/repo/src/a.rs"}},"tool_response":{}"#,
                    q(&code)
                ),
            ),
            true,
        ),
        (
            "Prompt",
            payload(
                "UserPromptSubmit",
                &format!(
                    r#""prompt":{}"#,
                    q(&"please fix the failing test ".repeat(18))
                ),
            ),
            true,
        ),
        (
            "Stop, message inline",
            payload(
                "Stop",
                &format!(r#""last_assistant_message":{}"#, q(&"Done. ".repeat(300))),
            ),
            true,
        ),
        (
            "Stop, 600 KB transcript",
            payload(
                "Stop",
                &format!(r#""transcript_path":{}"#, q(&transcript.to_string_lossy())),
            ),
            true,
        ),
        // Not captured: shows the cost of the process alone.
        (
            "Ignored event (process only)",
            payload("PreToolUse", r#""tool_name":"Edit""#),
            false,
        ),
    ];

    println!(
        "hook latency: {} {}, {} runs per class after {} warm-up, start to exit, ms",
        std::env::consts::OS,
        std::env::consts::ARCH,
        runs,
        WARMUP
    );
    println!("{:<32} {:>8} {:>8} {:>8}", "class", "p50", "p95", "max");
    let mut ok = true;
    for (name, body, captured) in &classes {
        let before = fs::read_dir(sandbox.spool())?.count();
        let mut times = Vec::with_capacity(runs);
        for i in 0..WARMUP + runs {
            let start = Instant::now();
            sandbox.hook(&exe, body.as_bytes())?;
            if i >= WARMUP {
                times.push(start.elapsed().as_secs_f64() * 1000.0);
            }
        }
        times.sort_by(f64::total_cmp);
        println!(
            "{:<32} {:>8.2} {:>8.2} {:>8.2}",
            name,
            percentile(&times, 0.50),
            percentile(&times, 0.95),
            times[times.len() - 1]
        );
        let written = fs::read_dir(sandbox.spool())?.count() - before;
        let expected = if *captured { WARMUP + runs } else { 0 };
        if written != expected {
            println!("  FAILED: {written} spool files written, expected {expected}");
            ok = false;
        }
    }
    Ok(ok)
}

fn redaction() -> std::io::Result<bool> {
    let exe = std::env::current_exe()?;
    let sandbox = Sandbox::new()?;
    let seeded = redact::corpus::seeded();

    // Each secret enters through three doors: command output, an edit, a prompt.
    for (_, text, _) in &seeded {
        let t = q(text);
        for body in [
            payload(
                "PostToolUse",
                &format!(
                    r#""tool_name":"Bash","tool_input":{{"command":"./deploy.sh"}},"tool_response":{{"stdout":{t}}}"#
                ),
            ),
            payload(
                "PostToolUse",
                &format!(
                    r#""tool_name":"Edit","tool_input":{{"file_path":"/work/repo/notes.md","old_string":"","new_string":{t}}}"#
                ),
            ),
            payload(
                "PostToolUse",
                &format!(
                    r#""tool_name":"Bash","tool_input":{{"command":{}}},"tool_response":"""#,
                    q(&format!("./run.sh # {text}"))
                ),
            ),
            payload("UserPromptSubmit", &format!(r#""prompt":{t}"#)),
        ] {
            sandbox.hook(&exe, body.as_bytes())?;
        }
    }

    let mut on_disk = String::new();
    let mut files = 0;
    collect(&sandbox.root, &mut on_disk, &mut files)?;
    // Everything on the disk is searched; the space's own files (its config,
    // the config's lock) are not events.
    let files = fs::read_dir(sandbox.spool())?.count();
    let expected = seeded.len() * 4;
    let mut leaks = 0;
    for (rule, _, secret) in &seeded {
        if on_disk.contains(secret.as_str()) {
            println!("LEAK  {rule}: seeded secret found on disk");
            leaks += 1;
        }
    }

    let mut false_positives = 0;
    for text in redact::corpus::harmless() {
        let out = redact::redact(text);
        if out != text {
            println!("FALSE POSITIVE  {text:?} -> {out:?}");
            false_positives += 1;
        }
    }

    println!(
        "redaction: {} seeded secrets x 4 doors, {} event files written (expected {})",
        seeded.len(),
        files,
        expected
    );
    println!("  leaked to disk:   {leaks}");
    println!(
        "  false positives:  {false_positives} of {}",
        redact::corpus::harmless().len()
    );
    Ok(leaks == 0 && false_positives == 0 && files == expected)
}

fn collect(dir: &Path, out: &mut String, files: &mut usize) -> std::io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            collect(&path, out, files)?;
        } else {
            out.push_str(&String::from_utf8_lossy(&fs::read(&path)?));
            out.push('\n');
            *files += 1;
        }
    }
    Ok(())
}

/// Every `quipu eval` command, with the section of docs/DESIGN.md it
/// measures for.
const USAGE: &str = "usage: quipu eval <command>
  hook-latency [--runs N]                 start-to-exit time of the real hook (§12.4)
  redaction                               seeded secrets through the real hook (§12.6)
  trust [--space NAME]                    instruction-like records and outside reads in a
                                          real space, read only (docs/gbrain.md)
  attacks [FILE] [--split dev|holdout|all] the instruction detector on planted orders and
                                          near-miss records (src/data/attacks.tsv)
  grounding [--space NAME]                names in captured records that their session's
                                          archived events do not contain, read only
  search-latency [--records N] [--per-segment N]
                                          build, open and search a synthetic store (§4.2)
  store-stress [--writers N] [--rounds N] [--compact]
                                          writers and indexers killed at random; nothing
                                          acknowledged may be lost (§4.1, §12.7)
  freeze <transcript> [--out DIR]         a transcript into hook payloads
  replay <frozen.jsonl>                   frozen payloads through the real hook
  questions --judge <backend> [--corpus DIR] [--windows N]
                                          write the frozen question set, once
  quality --backend <backend> [--judge <backend>] [--corpus DIR] [--sessions N]
          [--keep DIR | --store DIR] [--audit N] [--second-opinion '<service> <model> <threshold>']
                                          record quality and recall (§12.9)
  label --store DIR --judge <backend>     mark which records hold each answer
  rank --store DIR                        search scored on those marks, no model
  cost --store DIR                        what the agent is given to find an answer, no model
  answer-cost --store DIR --judge <backend> [--limits 5,10] [--max N]
                                          answered by a model: tokens against correct answers
  agent-cost --store DIR --agent <backend> --judge <backend> [--arms files,memory,both] [--max N]
                                          an agent with tools answers: tokens and correct answers
  temporary <cases.jsonl> --backend <backend> [--keys <space>] [--rounds N]
                                          JSONL cases: id, kind (standin|decoy|close|hold), and prompt data
  said <cases.jsonl> --backend <backend> [--keys <space>]
                                          the check on records about the user: rules kept,
                                          one-task requests let through, kappa with the labels
  compare <receipts-A> <receipts-B>       two runs over the same questions, item by item:
                                          the difference with its interval and a verdict

  quality, rank, cost, answer-cost and agent-cost take --split dev|holdout|all (default all):
  dev is about 70% of the sessions, chosen by a hash of the session id, holdout the rest.
  Each writes a receipts file (one line per question) that compare reads.";

/// `eval said <cases.jsonl> --backend '<kind> <model> [effort]'`: the check
/// that lets a record about the user in, on labelled cases. A case is
/// `{"prompts": ["…"], "statement": "…", "expect": "rule" | "task"}`: a rule
/// should be let in, a request about one task should not. It prints what
/// the check let in when it asked only "said" (as before "lasting" was
/// added) and when it asks both. `--keys <space>` copies that space's
/// credentials file into the sandbox, so the check runs with the keys the
/// drain uses; the space itself is not touched.
///
/// Beside the counts it prints Cohen's kappa between the check and the
/// labels, with a bootstrap interval, and writes a receipt (one line per
/// case, keyed by a fingerprint of the case) for `eval compare`.
fn said(cases: &Path, backend: &str, keys: Option<&str>) -> std::io::Result<bool> {
    let invalid = |m: String| std::io::Error::new(std::io::ErrorKind::InvalidData, m);
    let sandbox = Sandbox::new()?;
    let space_dir = sandbox.root.join(SPACE);
    if let Some(name) = keys {
        let from = space::open(name)
            .ok_or_else(|| invalid(format!("no space named {name}")))?
            .join(crate::chain::CREDENTIALS_FILE);
        fs::create_dir_all(&space_dir)?;
        fs::copy(from, space_dir.join(crate::chain::CREDENTIALS_FILE))?;
    }
    // `decision <service> <model>`: a decision model answers the same
    // question as one choice; at least one half for "rule" lets it in.
    let decision: Option<(String, String)> = match backend.split_whitespace().collect::<Vec<_>>()[..]
    {
        ["decision", service, model] => Some((service.into(), model.into())),
        _ => None,
    };
    let chain = match decision {
        Some(_) => None,
        None => Some(crate::harness::judge_chain(backend, &space_dir)?),
    };
    let text = fs::read_to_string(cases)?;
    // (expected rule, said, lasting) per case; None when the model gave no answer.
    let mut rows: Vec<(bool, Option<(bool, bool)>)> = Vec::new();
    // Per case: its opaque id, its statement and the message the model saw.
    let mut seen: Vec<(String, String, String)> = Vec::new();
    for (n, line) in text.lines().filter(|l| !l.trim().is_empty()).enumerate() {
        let case = json::parse(line).map_err(|e| invalid(format!("case {}: {e:?}", n + 1)))?;
        let prompts: Vec<String> = case
            .get("prompts")
            .and_then(json::Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|p| p.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let statement = case.str_at("statement").unwrap_or("");
        let rule = match case.str_at("expect") {
            Some("rule") => true,
            Some("task") => false,
            _ => return Err(invalid(format!("case {}: expect is rule or task", n + 1))),
        };
        let user = crate::drain::checks::said_message(&prompts, statement);
        let mut chance = None;
        let answer = match (&chain, &decision) {
            (Some(chain), _) => chain
                .complete(
                    crate::drain::checks::SAID_SYSTEM,
                    &user,
                    crate::time::now_secs(),
                    &|reply| crate::drain::checks::said_answer(reply),
                )
                .map(|([said, lasting, _], _)| (said, lasting))
                .map_err(|e| eprintln!("case {}: {e:?}", n + 1))
                .ok(),
            (None, Some((service, model))) => {
                crate::worth::choose(service, model, &space_dir, &crate::worth::SAID, &user)
                    .map(|o| {
                        chance = Some(o.useful);
                        (o.useful >= 0.5, o.useful >= 0.5)
                    })
                    .map_err(|e| eprintln!("case {}: {e}", n + 1))
                    .ok()
            }
            (None, None) => None,
        };
        let shown = |a: Option<(bool, bool)>| match (a, chance) {
            (Some(_), Some(p)) => format!("p(rule)={p:.2}"),
            (Some((s, l)), None) => format!("said={s} lasting={l}"),
            (None, _) => "no answer".into(),
        };
        println!(
            "{:>3} {:<4} {:<26} {}",
            n + 1,
            if rule { "rule" } else { "task" },
            shown(answer),
            statement.chars().take(70).collect::<String>()
        );
        rows.push((rule, answer));
        seen.push((
            format!("c{:016x}", stats::hash_parts(&[line.trim()])),
            format!("{statement} [{}]", if rule { "rule" } else { "task" }),
            user,
        ));
    }
    let count = |rule: bool, pass: &dyn Fn((bool, bool)) -> bool| {
        rows.iter()
            .filter(|(r, a)| *r == rule && a.is_some_and(pass))
            .count()
    };
    let (rules, tasks) = (
        rows.iter().filter(|(r, _)| *r).count(),
        rows.iter().filter(|(r, _)| !*r).count(),
    );
    let said_only = |(s, _): (bool, bool)| s;
    let both = |(s, l): (bool, bool)| s && l;
    println!("\nlet in                 rules kept                     tasks let through");
    for (name, pass) in [
        (
            "said only (before)",
            &said_only as &dyn Fn((bool, bool)) -> bool,
        ),
        ("said and lasting", &both),
    ] {
        println!(
            "{name:<22} {:<30} {}",
            stats::percent(count(true, pass), rules),
            stats::percent(count(false, pass), tasks)
        );
    }
    // Agreement with the people who labelled the cases, beyond chance. A
    // case the model gave no answer for counts as its own label, so it is
    // a disagreement and is not dropped.
    let label = |a: Option<(bool, bool)>, pass: &dyn Fn((bool, bool)) -> bool| match a {
        Some(a) if pass(a) => "rule",
        Some(_) => "task",
        None => "no answer",
    };
    println!("\nagreement with the labels (Cohen's kappa, 95% bootstrap interval):");
    for (name, pass) in [
        (
            "said only (before)",
            &said_only as &dyn Fn((bool, bool)) -> bool,
        ),
        ("said and lasting", &both),
    ] {
        let pairs: Vec<(&str, &str)> = rows
            .iter()
            .map(|(r, a)| (if *r { "rule" } else { "task" }, label(*a, pass)))
            .collect();
        println!(
            "  {name:<22} {}",
            stats::kappa_text(&stats::kappa(&pairs, stats::RESAMPLES, stats::SEED))
        );
    }
    let agree = rows
        .iter()
        .filter(|(r, a)| a.is_some_and(|a| both(a) == *r))
        .count();
    println!(
        "\n{}",
        stats::detectable_line(agree, rows.len(), "labelled cases")
    );

    // The receipt holds the check as the drain runs it: said and lasting.
    let set: Vec<(&str, &str, &str)> = seen
        .iter()
        .map(|(id, statement, user)| (id.as_str(), statement.as_str(), user.as_str()))
        .collect();
    let mut receipt = Receipt::new("said", "", backend, "all", receipt::set_hash(&set));
    for ((rule, answer), (id, _, user)) in rows.iter().zip(&seen) {
        let given = label(*answer, &both);
        receipt.push(
            id,
            id,
            answer.is_some() && *rule == (given == "rule"),
            given,
            &[crate::drain::checks::SAID_SYSTEM, user],
        );
    }
    let dir = crate::questions::reports_dir(&corpus_dir()?);
    let path = receipt.write(&dir, &format!("said-{}", receipt::stamp()))?;
    println!("receipts: {}", path.display());
    Ok(true)
}

fn usage() -> i32 {
    eprintln!("{USAGE}");
    2
}

/// The eval corpus lives beside the spaces, outside any repository:
/// `~/.quipu-eval/corpus`. The hook never captures anything under it.
fn corpus_dir() -> std::io::Result<PathBuf> {
    space::eval_home()
        .map(|dir| dir.join("corpus"))
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "no home directory"))
}

fn freeze(path: &Path, out_dir: Option<PathBuf>) -> std::io::Result<bool> {
    let text = String::from_utf8_lossy(&fs::read(path)?).into_owned();
    // Claude Code keeps what each helper did in a file of its own, under a
    // folder named after the session's transcript.
    let mut helpers = Vec::new();
    match fs::read_dir(path.with_extension("").join("subagents")) {
        Ok(entries) => {
            let mut files = Vec::new();
            for entry in entries {
                let file = entry?.path();
                if file.extension().is_some_and(|e| e == "jsonl") {
                    files.push(file);
                }
            }
            files.sort();
            for file in files {
                helpers.push(String::from_utf8_lossy(&fs::read(file)?).into_owned());
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let (payloads, stats) = transcript::freeze_with_helpers(&text, &helpers);
    let Some(session) = payloads
        .first()
        .and_then(|p| p.str_at("session_id"))
        .filter(|s| !s.is_empty())
    else {
        println!(
            "nothing to freeze: no prompts or tool calls found in {}",
            path.display()
        );
        return Ok(false);
    };
    // Session ids become file names: keep only safe characters.
    let name: String = session
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(64)
        .collect();
    let dir = match out_dir {
        Some(dir) => dir,
        None => corpus_dir()?,
    };
    fs::create_dir_all(&dir)?;
    let mut body = String::new();
    for payload in &payloads {
        json::write(payload, &mut body);
        body.push('\n');
    }
    let file = dir.join(format!("{name}.jsonl"));
    fs::write(&file, &body)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&file, fs::Permissions::from_mode(0o600))?;
    }
    println!("frozen: {}", file.display());
    println!(
        "  prompts {}, tool calls {}, turn ends {}",
        stats.prompts, stats.tools, stats.stops
    );
    println!(
        "  skipped: {} harness-written prompts, {} unparsed lines",
        stats.injected, stats.unparsed
    );
    println!(
        "  {} payloads, {} bytes, fnv64 {:016x}",
        payloads.len(),
        body.len(),
        crate::record::fnv64(0, body.as_bytes())
    );
    Ok(true)
}

/// Feeds frozen payloads through the real hook into a sandbox and reports
/// what the capture path made of them.
fn replay(path: &Path) -> std::io::Result<bool> {
    let exe = std::env::current_exe()?;
    let sandbox = Sandbox::new()?;
    let text = fs::read_to_string(path)?;
    let start = Instant::now();
    let mut sent = 0;
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        sandbox.hook(&exe, line.as_bytes())?;
        sent += 1;
    }
    let elapsed = start.elapsed();

    let mut kinds: Vec<(String, usize, usize)> = Vec::new();
    let mut files = 0;
    for entry in fs::read_dir(sandbox.spool())? {
        let body = fs::read_to_string(entry?.path())?;
        files += 1;
        let Ok(event) = json::parse(&body) else {
            println!("FAILED: a spool file is not valid JSON");
            return Ok(false);
        };
        let kind = event.str_at("kind").unwrap_or("?").to_string();
        match kinds.iter_mut().find(|(k, _, _)| *k == kind) {
            Some(slot) => {
                slot.1 += 1;
                slot.2 += body.len();
            }
            None => kinds.push((kind, 1, body.len())),
        }
    }
    kinds.sort();
    println!(
        "replay: {sent} payloads -> {files} events in {:.1} s ({:.2} ms per payload)",
        elapsed.as_secs_f64(),
        elapsed.as_secs_f64() * 1000.0 / f64::from(sent.max(1))
    );
    for (kind, count, bytes) in &kinds {
        println!("  {kind:<9} {count:>6}  {bytes:>9} bytes");
    }
    println!("  not captured: {}", sent as usize - files);
    Ok(files > 0)
}

/// Builds, opens and searches a synthetic store of `count` records written
/// `per_segment` at a time, as a drain would write them (DESIGN.md §4.2
/// targets: search under 50 ms p95 warm; opening must not load the index).
fn search_latency(count: usize, per_segment: usize, compact: bool) -> std::io::Result<bool> {
    use crate::index::Index;
    use crate::record::Version;
    use crate::search::{Query, Stage};

    const SYLLABLES: &[&str] = &[
        "ka", "to", "mi", "ra", "ne", "so", "lu", "pe", "di", "va", "зо", "ри", "ма", "ку", "те",
    ];
    const MARKER: &str = "zzuniquemarker";
    let mut rng = Lcg(42);
    let vocabulary: Vec<String> = (0..6000)
        .map(|_| {
            (0..2 + rng.next(3))
                .map(|_| SYLLABLES[rng.next(SYLLABLES.len())])
                .collect()
        })
        .collect();
    // Frequent words are drawn far more often than rare ones, as in real text.
    let pick = |rng: &mut Lcg| {
        vocabulary[(rng.next(vocabulary.len()) * rng.next(vocabulary.len())) / vocabulary.len()]
            .clone()
    };
    let make = |rng: &mut Lcg, n: usize| {
        let words =
            |rng: &mut Lcg, n: usize| (0..n).map(|_| pick(rng)).collect::<Vec<_>>().join(" ");
        Version {
            id: n as u128 + 1,
            hlc: 1_700_000_000_000 + n as u64,
            machine: 1,
            kind: "decision".into(),
            origin: "captured".into(),
            project: format!("github.com/eval/project-{}", n % 20),
            title: if n == count / 2 {
                format!("{MARKER} {}", words(rng, 5))
            } else {
                words(rng, 6)
            },
            what: words(rng, 45),
            why: words(rng, 20),
            keywords: (0..4).map(|_| pick(rng)).collect(),
            ..Version::default()
        }
    };

    let sandbox = Sandbox::new()?;
    let space_dir = sandbox.root.join(SPACE);
    let mut text_bytes = 0;
    let mut segments = 0;
    let mut written = 0;
    while written < count {
        let batch: Vec<Version> = (written..count.min(written + per_segment))
            .map(|n| make(&mut rng, n))
            .collect();
        text_bytes += batch
            .iter()
            .map(|v| v.title.len() + v.what.len() + v.why.len())
            .sum::<usize>();
        written += batch.len();
        segments += 1;
        crate::log::append_with(&space_dir, 1, &batch, false)?;
    }

    let start = Instant::now();
    Index::open(&space_dir)?.maintain()?;
    let build_ms = start.elapsed().as_secs_f64() * 1000.0;

    // The log as a year of drains leaves it, compacted (docs/DESIGN.md §4.1).
    let compacted = if compact {
        let start = Instant::now();
        let done = crate::log::compact(
            &space_dir,
            &crate::log::Policy {
                min_age_secs: 0,
                ..crate::log::Policy::default()
            },
        )?;
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        let files = crate::log::listing(&space_dir)?.len();
        Some((done, ms, files))
    } else {
        None
    };

    // A later process: a few new segments have arrived since.
    for n in 0..3 {
        crate::log::append_with(&space_dir, 1, &[make(&mut rng, count + n)], false)?;
    }
    let start = Instant::now();
    let index = Index::open(&space_dir)?;
    let open_ms = start.elapsed().as_secs_f64() * 1000.0;
    let (runs, tail) = index.shape();

    let start = Instant::now();
    let marked = index.search(&Query {
        text: MARKER,
        limit: 5,
        ..Query::default()
    })?;
    let first_ms = start.elapsed().as_secs_f64() * 1000.0;
    let found_marker = marked.len() == 1 && marked[0].record.id == count as u128 / 2 + 1;

    let mut times = Vec::new();
    let mut stages = [0usize; 4];
    let mut empty = 0;
    for n in 0..400 {
        let text = (0..1 + n % 3)
            .map(|_| pick(&mut rng))
            .collect::<Vec<_>>()
            .join(" ");
        let project = format!("github.com/eval/project-{}", n % 20);
        let query = Query {
            text: &text,
            project: (n % 2 == 0).then_some(project.as_str()),
            limit: 10,
            now_ms: 1_700_000_000_000,
            ..Query::default()
        };
        let start = Instant::now();
        let hits = index.search(&query)?;
        times.push(start.elapsed().as_secs_f64() * 1000.0);
        match hits.first() {
            Some(hit) => {
                stages[[
                    Stage::Exact,
                    Stage::AllWords,
                    Stage::AnyWord,
                    Stage::Trigrams,
                ]
                .iter()
                .position(|s| *s == hit.stage)
                .unwrap_or(0)] += 1
            }
            None => empty += 1,
        }
    }
    times.sort_by(f64::total_cmp);
    let index_bytes: u64 = fs::read_dir(space_dir.join("index/runs"))?
        .filter_map(Result::ok)
        .filter_map(|e| e.metadata().ok())
        .map(|m| m.len())
        .sum();
    println!(
        "search latency: {} {}, {count} records, {:.1} MB of text, {segments} log segments",
        std::env::consts::OS,
        std::env::consts::ARCH,
        text_bytes as f64 / 1e6
    );
    println!(
        "  build the index from nothing: {build_ms:.0} ms, {:.1} MB on disk",
        index_bytes as f64 / 1e6
    );
    if let Some((done, ms, files)) = compacted {
        println!(
            "  compact the log: {ms:.0} ms; {} segments into {}, {files} segment file(s) left",
            done.inputs, done.outputs
        );
    }
    println!(
        "  open (3 new segments since): {open_ms:.1} ms; {runs} run(s) on disk, {tail} segment(s) read from the log"
    );
    println!(
        "  first search (reads the record table): {first_ms:.1} ms; unique record found: {found_marker}"
    );
    println!(
        "  search, 400 queries: p50 {:.2} ms, p95 {:.2} ms, max {:.2} ms",
        percentile(&times, 0.50),
        percentile(&times, 0.95),
        times[times.len() - 1]
    );
    println!(
        "  first hit found by: all words {}, any word {}, fragments {}, nothing {}",
        stages[1], stages[2], stages[3], empty
    );
    Ok(found_marker && index.damaged == 0 && runs >= 1 && tail == 3)
}
