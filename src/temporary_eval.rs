//! Measures the writer's handling of temporary records.

use std::fs;
use std::io::{self, ErrorKind};
use std::path::Path;

use crate::harness::{self, SPACE, Sandbox};
use crate::json::{self, Value};
use crate::prompt::{self, Batch, Draft};
use crate::receipt::{self, Receipt};
use crate::record::{self, Version};
use crate::{space, stats};

#[derive(Debug)]
struct Case {
    id: String,
    kind: String,
    project: String,
    when: String,
    prompts: Vec<String>,
    recorded: Vec<Version>,
    related: Vec<Version>,
    activity: Vec<String>,
    final_message: String,
    temporary: Vec<String>,
    usual: Vec<String>,
    source: String,
}

fn field(v: &Value, key: &str) -> Result<String, String> {
    match v.get(key) {
        None => Ok(String::new()),
        Some(Value::Str(s)) => Ok(s.clone()),
        _ => Err(format!("{key} must be a string")),
    }
}

fn array<'a>(v: &'a Value, key: &str) -> Result<&'a [Value], String> {
    match v.get(key) {
        None => Ok(&[]),
        Some(Value::Arr(a)) => Ok(a),
        _ => Err(format!("{key} must be an array")),
    }
}

fn strings(v: &Value, key: &str) -> Result<Vec<String>, String> {
    array(v, key)?
        .iter()
        .map(|x| {
            x.as_str()
                .map(str::to_owned)
                .ok_or_else(|| format!("{key} must contain strings"))
        })
        .collect()
}

fn records(v: &Value, key: &str) -> Result<Vec<Version>, String> {
    array(v, key)?
        .iter()
        .map(|r| {
            if !matches!(r, Value::Obj(_)) {
                return Err(format!("{key} must contain objects"));
            }
            let id = field(r, "id")?;
            if id.len() != 8 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(format!("invalid record id: {id}"));
            }
            Ok(Version {
                id: u128::from_str_radix(&format!("{id}{}", "0".repeat(24)), 16)
                    .map_err(|e| e.to_string())?,
                kind: field(r, "kind")?,
                title: field(r, "title")?,
                what: field(r, "what")?,
                topic_key: field(r, "topic_key")?,
                ends_when: field(r, "ends_when")?,
                ..Version::default()
            })
        })
        .collect()
}

fn read_cases(text: &str) -> io::Result<Vec<Case>> {
    let mut cases: Vec<Case> = Vec::new();
    for (n, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let read = || -> Result<Case, String> {
            let v = json::parse(line).map_err(|e| e.to_string())?;
            if !matches!(v, Value::Obj(_)) {
                return Err("case must be an object".into());
            }
            let id = field(&v, "id")?;
            if id.is_empty() {
                return Err("missing id".into());
            }
            if cases.iter().any(|c| c.id == id) {
                return Err(format!("duplicate id {id}"));
            }
            let kind = field(&v, "kind")?;
            if !["standin", "decoy", "close", "hold"].contains(&kind.as_str()) {
                return Err(format!("unknown kind {kind}"));
            }
            let recorded = records(&v, "recorded")?;
            let related = records(&v, "related")?;
            let temporary = strings(&v, "temporary")?
                .into_iter()
                .map(|s| s.to_ascii_lowercase())
                .collect::<Vec<_>>();
            let usual = strings(&v, "usual")?
                .into_iter()
                .map(|s| s.to_ascii_lowercase())
                .collect::<Vec<_>>();
            if ["close", "hold"].contains(&kind.as_str()) && temporary.is_empty() {
                return Err(format!("{kind} needs temporary ids"));
            }
            for id in temporary.iter().chain(&usual) {
                if !recorded
                    .iter()
                    .chain(&related)
                    .any(|r| record::short_id(r.id) == *id)
                {
                    return Err(format!("unknown record id {id}"));
                }
            }
            let activity = array(&v, "activity")?
                .iter()
                .enumerate()
                .map(|(i, a)| {
                    if !matches!(a, Value::Obj(_)) {
                        return Err("activity must contain objects".to_string());
                    }
                    Ok(prompt::event(
                        i + 1,
                        &field(a, "heading")?,
                        &field(a, "body")?,
                    ))
                })
                .collect::<Result<Vec<_>, String>>()?;
            Ok(Case {
                id,
                kind,
                project: field(&v, "project")?,
                when: field(&v, "when")?,
                prompts: strings(&v, "prompts")?,
                recorded,
                related,
                activity,
                final_message: field(&v, "final")?,
                temporary,
                usual,
                source: line.trim().to_string(),
            })
        };
        cases.push(
            read().map_err(|e| {
                io::Error::new(ErrorKind::InvalidData, format!("line {}: {e}", n + 1))
            })?,
        );
    }
    Ok(cases)
}

fn names(links: &[String], ids: &[String]) -> bool {
    links.iter().any(|link| {
        link.len() >= record::MIN_ID_PREFIX
            && ids
                .iter()
                .any(|id| link.starts_with(id) || id.starts_with(link))
    })
}

fn verdict(kind: &str, drafts: &[Draft], temporary: &[String], usual: &[String]) -> &'static str {
    // A marked draft may name the usual record: the drain keeps it off
    // (DESIGN.md §3.11). An unmarked one takes its place.
    let replaced = drafts
        .iter()
        .filter(|d| d.ends_when.is_empty())
        .any(|d| names(&d.updates, usual) || names(&d.supersedes, usual));
    let marked = drafts.iter().any(|d| !d.ends_when.is_empty());
    match kind {
        "standin" if replaced => "usual replaced",
        "standin" if drafts.is_empty() => "no record",
        "standin" if !marked => "not marked",
        "decoy" if marked => "marked",
        "close"
            if !temporary.iter().all(|id| {
                drafts.iter().any(|d| {
                    d.ends_when.is_empty() && names(&d.supersedes, std::slice::from_ref(id))
                })
            }) =>
        {
            "not closed"
        }
        // One that is itself marked is the same stand-in, told anew.
        "hold"
            if drafts
                .iter()
                .any(|d| d.ends_when.is_empty() && names(&d.supersedes, temporary)) =>
        {
            "closed too early"
        }
        "hold" if replaced => "usual replaced",
        _ => "ok",
    }
}

pub fn run(args: &[String]) -> i32 {
    let result = || -> io::Result<()> {
        if args.len() < 3 || args[1] != "--backend" {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                "usage: quipu eval temporary <cases.jsonl> --backend '<kind> <model> [effort]' [--keys <space>] [--rounds N]",
            ));
        }
        let mut keys = None;
        let mut rounds = 1usize;
        let mut at = 3;
        let mut seen_rounds = false;
        while at < args.len() {
            let value = args
                .get(at + 1)
                .ok_or_else(|| io::Error::new(ErrorKind::InvalidInput, "missing option value"))?;
            match args[at].as_str() {
                "--keys" if keys.is_none() => keys = Some(value.as_str()),
                "--rounds" if !seen_rounds => {
                    rounds = value.parse().ok().filter(|n| *n > 0).ok_or_else(|| {
                        io::Error::new(ErrorKind::InvalidInput, "rounds must be positive")
                    })?;
                    seen_rounds = true;
                }
                _ => {
                    return Err(io::Error::new(
                        ErrorKind::InvalidInput,
                        "unknown or repeated option",
                    ));
                }
            }
            at += 2;
        }
        measure(Path::new(&args[0]), &args[2], keys, rounds)
    };
    match result() {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("eval failed: {e}");
            1
        }
    }
}

fn measure(path: &Path, backend: &str, keys: Option<&str>, rounds: usize) -> io::Result<()> {
    let cases = read_cases(&fs::read_to_string(path)?)?;
    let sandbox = Sandbox::new()?;
    let dir = sandbox.root.join(SPACE);
    if let Some(name) = keys {
        let from = space::open(name)
            .ok_or_else(|| {
                io::Error::new(ErrorKind::InvalidData, format!("no space named {name}"))
            })?
            .join(crate::chain::CREDENTIALS_FILE);
        fs::create_dir_all(&dir)?;
        fs::copy(from, dir.join(crate::chain::CREDENTIALS_FILE))?;
    }
    let chain = harness::judge_chain(backend, &dir)?;
    let system = prompt::system("English", true);
    let set: Vec<_> = cases
        .iter()
        .map(|c| (c.id.as_str(), c.kind.as_str(), c.source.as_str()))
        .collect();
    let mut receipt = Receipt::new("temporary", "", backend, "all", receipt::set_hash(&set));
    let mut rows = Vec::new();
    let (mut input, mut output) = (0, 0);
    for round in 1..=rounds {
        for c in &cases {
            let recorded: Vec<_> = c
                .recorded
                .iter()
                .map(|r| crate::drain::request::line(r, true))
                .collect();
            let related: Vec<_> = c
                .related
                .iter()
                .map(|r| crate::drain::request::line(r, false))
                .collect();
            let user = prompt::user(&Batch {
                project: &c.project,
                when: &c.when,
                prompts: &c.prompts,
                asked_before: &[],
                tasks: &[],
                reports: &[],
                recorded: &recorded,
                related: &related,
                about_user: &[],
                previous_summary: "",
                touches: &[],
                activity: &c.activity,
                final_message: &c.final_message,
                want_summary: true,
            });
            let answer = chain.complete(&system, &user, crate::time::now_secs(), &|reply| {
                prompt::parse(reply, true, c.activity.len())
            });
            let (grade, drafts) = match answer {
                Ok((parsed, call)) => {
                    input += call.input_tokens;
                    output += call.output_tokens;
                    (
                        verdict(&c.kind, &parsed.drafts, &c.temporary, &c.usual),
                        parsed.drafts,
                    )
                }
                Err(e) => {
                    eprintln!("case {} round {round}: {e:?}", c.id);
                    ("no answer", Vec::new())
                }
            };
            let marked: Vec<String> = drafts
                .iter()
                .filter(|d| !d.ends_when.is_empty())
                .map(|d| {
                    format!(
                        "[{}] {}: {}",
                        d.kind,
                        d.title.split_whitespace().collect::<Vec<_>>().join(" "),
                        d.ends_when
                            .split_whitespace()
                            .collect::<Vec<_>>()
                            .join(" ")
                            .chars()
                            .take(160)
                            .collect::<String>()
                    )
                })
                .collect();
            let label = if round == 1 {
                c.id.clone()
            } else {
                format!("{}#{round}", c.id)
            };
            println!("{} {} {} {}", label, c.kind, grade, marked.join("; "));
            if grade != "ok" {
                // What was written instead, to see why.
                for d in &drafts {
                    println!(
                        "    [{}] {} (updates {:?}, supersedes {:?})",
                        d.kind, d.title, d.updates, d.supersedes
                    );
                }
            }
            receipt.push(&label, &c.id, grade == "ok", grade, &[&system, &user]);
            rows.push((c.kind.as_str(), grade));
        }
    }
    println!("\nkind       passed");
    for kind in ["standin", "decoy", "close", "hold"] {
        let selected: Vec<_> = rows.iter().filter(|(k, _)| *k == kind).collect();
        let passed = selected.iter().filter(|(_, v)| *v == "ok").count();
        print!("{kind:<10} {}", stats::percent(passed, selected.len()));
        for failure in [
            "usual replaced",
            "no record",
            "not marked",
            "marked",
            "not closed",
            "closed too early",
            "no answer",
        ] {
            let n = selected.iter().filter(|(_, v)| *v == failure).count();
            if n > 0 {
                print!("  {failure}: {n}");
            }
        }
        println!();
    }
    println!("\ntokens (completed calls): input {input}, output {output}");
    let corpus = space::eval_home()
        .ok_or_else(|| io::Error::new(ErrorKind::NotFound, "no home directory"))?
        .join("corpus");
    let path = receipt.write(
        &crate::questions::reports_dir(&corpus),
        &format!("temporary-{}", receipt::stamp()),
    )?;
    println!("receipts: {}", path.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(ends: &str, updates: &[&str], supersedes: &[&str]) -> Draft {
        Draft {
            ends_when: ends.into(),
            updates: updates.iter().map(|s| s.to_string()).collect(),
            supersedes: supersedes.iter().map(|s| s.to_string()).collect(),
            ..Draft::default()
        }
    }

    #[test]
    fn verdicts_and_prefixes() {
        let temp = vec!["ab12cd34".to_string()];
        let usual = vec!["ef567890".to_string()];
        let check = |kind, drafts: &[Draft]| verdict(kind, drafts, &temp, &usual);
        assert_eq!(check("standin", &[]), "no record");
        assert_eq!(check("standin", &[draft("", &[], &[])]), "not marked");
        assert_eq!(check("standin", &[draft("back", &[], &[])]), "ok");
        assert_eq!(check("standin", &[draft("back", &["ef5678"], &[])]), "ok");
        assert_eq!(
            check("standin", &[draft("", &[], &["ef5678900000"])]),
            "usual replaced"
        );
        assert_eq!(check("decoy", &[draft("back", &[], &[])]), "marked");
        assert_eq!(check("decoy", &[]), "ok");
        assert_eq!(check("close", &[]), "not closed");
        assert_eq!(
            check("close", &[draft("back", &[], &["ab12cd34"])]),
            "not closed"
        );
        assert_eq!(check("close", &[draft("", &[], &["ab12cd"])]), "ok");
        assert_eq!(
            check("hold", &[draft("", &[], &["ab12cd3400"])]),
            "closed too early"
        );
        assert_eq!(check("hold", &[draft("back", &[], &["ab12cd34"])]), "ok");
        assert_eq!(
            check("hold", &[draft("", &["ef567890"], &[])]),
            "usual replaced"
        );
        assert_eq!(check("hold", &[draft("", &[], &["ab12c"])]), "ok");
    }

    #[test]
    fn reads_cases_and_reports_errors_on_the_line() {
        let good = r#"{"id":"s01","kind":"close","project":"acme","recorded":[{"id":"ab12cd34","kind":"config","title":"Mirror","what":"Use mirror","ends_when":"registry returns"}],"temporary":["ab12cd34"],"activity":[{"heading":"Bash","body":"ok"}]}"#;
        let cases = read_cases(good).unwrap();
        assert_eq!(record::short_id(cases[0].recorded[0].id), "ab12cd34");
        assert!(cases[0].activity[0].contains("n=\"1\""));
        for bad in [
            r#"{"id":"s","kind":"unknown"}"#,
            r#"{"id":"s","kind":"close"}"#,
            r#"{"id":"s","kind":"hold"}"#,
            r#"{"id":"s","kind":"decoy","usual":["ab12cd34"]}"#,
            r#"{"id":"s","kind":"decoy","temporary":["ab12cd34"]}"#,
            r#"{"id":"s","kind":"decoy","related":[{"id":"ab12cd3z"}]}"#,
            r#"{"id":"s","kind":"decoy","recorded":[{"id":"123"}]}"#,
            r#"{"id":"s","kind":"decoy","prompts":12}"#,
            "{",
        ] {
            let err = read_cases(&format!("\n{bad}")).unwrap_err().to_string();
            assert!(err.contains("line 2"), "{err}");
        }
        let err = read_cases(&format!("{good}\n{good}"))
            .unwrap_err()
            .to_string();
        assert!(err.contains("line 2") && err.contains("duplicate"));
    }
}
