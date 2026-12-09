//! Receipts: what an eval scored, item by item, so that two runs can be
//! compared question by question instead of by their totals.
//!
//! A receipt file is JSON lines beside the eval's report
//! (`<name>.receipts.jsonl`). The first line is the header:
//!
//! ```text
//! {"receipt":1,"eval":"quality","variant":"","version":"0.1.0 (2b8e1fd)",
//!  "judge":"codex gpt-6.1-terra low","split":"all",
//!  "questions":"<fnv64 of the question set>","items":98,"made":"<UTC time>"}
//! ```
//!
//! and every other line one item:
//!
//! ```text
//! {"id":"q3f…","cluster":"<session id>","outcome":1,"label":"correct",
//!  "inputs":"<fnv64 of what decided the outcome>"}
//! ```
//!
//! `questions` fingerprints the whole set of questions asked; two receipts
//! with different fingerprints were not asked the same things and
//! `quipu eval compare` refuses them. `variant` names an arm inside one
//! eval (`memory only`, `limit 5`): arms of one run share the set and may
//! be compared with each other. `inputs` fingerprints what the scoring saw
//! for that item, so a changed outcome can be told apart from a changed
//! input. The idea of receipts with input hashes is gbrain's
//! (docs/eval-takes-quality.md:37); the format is this project's own.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::json::{self, Value};
use crate::stats;

const FORMAT: u64 = 1;

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// The question's or case's own id; opaque, never shown to a model.
    pub id: String,
    /// What the item is not independent of: its session.
    pub cluster: String,
    pub outcome: bool,
    /// The grade or decision behind the outcome, as the eval named it.
    pub label: String,
    pub inputs: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Receipt {
    pub eval: String,
    pub variant: String,
    pub version: String,
    pub judge: String,
    pub split: String,
    /// The fingerprint of the question set; see [`set_hash`].
    pub questions: u64,
    pub items: Vec<Item>,
}

impl Receipt {
    pub fn new(eval: &str, variant: &str, judge: &str, split: &str, questions: u64) -> Self {
        Receipt {
            eval: eval.to_string(),
            variant: variant.to_string(),
            version: code_version(),
            judge: judge.to_string(),
            split: split.to_string(),
            questions,
            items: Vec::new(),
        }
    }

    /// Adds one item; `inputs` are the texts that decided its outcome. An
    /// id seen before gets its occurrence appended (`id#2`), so items pair
    /// one to one even when a case file holds the same case twice.
    pub fn push(&mut self, id: &str, cluster: &str, outcome: bool, label: &str, inputs: &[&str]) {
        self.push_hashed(id, cluster, outcome, label, stats::hash_parts(inputs));
    }

    /// [`Receipt::push`] with the hash of the inputs already made.
    pub fn push_hashed(
        &mut self,
        id: &str,
        cluster: &str,
        outcome: bool,
        label: &str,
        inputs: u64,
    ) {
        let mut unique = id.to_string();
        let mut n = 1;
        while self.items.iter().any(|i| i.id == unique) {
            n += 1;
            unique = format!("{id}#{n}");
        }
        self.items.push(Item {
            id: unique,
            cluster: cluster.to_string(),
            outcome,
            label: label.to_string(),
            inputs,
        });
    }

    /// The receipt as JSON lines, header first.
    pub fn to_text(&self) -> String {
        let s = |v: &str| Value::Str(v.to_string());
        let header = Value::Obj(
            [
                ("receipt", Value::Num(FORMAT as f64)),
                ("eval", s(&self.eval)),
                ("variant", s(&self.variant)),
                ("version", s(&self.version)),
                ("judge", s(&self.judge)),
                ("split", s(&self.split)),
                ("questions", s(&format!("{:016x}", self.questions))),
                ("items", Value::Num(self.items.len() as f64)),
                ("made", s(&crate::time::iso_utc(crate::time::now_secs()))),
            ]
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
        );
        let mut out = json::to_string(&header);
        out.push('\n');
        for item in &self.items {
            let line = Value::Obj(vec![
                ("id".to_string(), s(&item.id)),
                ("cluster".to_string(), s(&item.cluster)),
                (
                    "outcome".to_string(),
                    Value::Num(f64::from(u8::from(item.outcome))),
                ),
                ("label".to_string(), s(&item.label)),
                ("inputs".to_string(), s(&format!("{:016x}", item.inputs))),
            ]);
            out.push_str(&json::to_string(&line));
            out.push('\n');
        }
        out
    }

    pub fn parse(text: &str) -> Result<Receipt, String> {
        let mut lines = text.lines().filter(|l| !l.trim().is_empty());
        let header = lines
            .next()
            .ok_or("the file is empty")
            .and_then(|l| json::parse(l).map_err(|_| "the first line is not JSON"))?;
        if header.num_at("receipt") != Some(FORMAT) {
            return Err(format!(
                "the first line is not a receipt header of format {FORMAT}"
            ));
        }
        let hex = |v: &Value, key: &str| {
            v.str_at(key)
                .and_then(|h| u64::from_str_radix(h, 16).ok())
                .ok_or(format!("no \"{key}\" fingerprint"))
        };
        let text_at = |v: &Value, key: &str| v.str_at(key).unwrap_or("").to_string();
        let mut receipt = Receipt {
            eval: text_at(&header, "eval"),
            variant: text_at(&header, "variant"),
            version: text_at(&header, "version"),
            judge: text_at(&header, "judge"),
            split: text_at(&header, "split"),
            questions: hex(&header, "questions")?,
            items: Vec::new(),
        };
        let mut seen = std::collections::HashSet::new();
        for (n, line) in lines.enumerate() {
            let v = json::parse(line).map_err(|_| format!("item {} is not JSON", n + 1))?;
            let outcome = match v.num_at("outcome") {
                Some(0) => false,
                Some(1) => true,
                _ => return Err(format!("item {} has no outcome of 0 or 1", n + 1)),
            };
            let id = text_at(&v, "id");
            if !seen.insert(id.clone()) {
                return Err(format!("item {} repeats the id {id}", n + 1));
            }
            receipt.items.push(Item {
                id,
                cluster: text_at(&v, "cluster"),
                outcome,
                label: text_at(&v, "label"),
                inputs: hex(&v, "inputs")?,
            });
        }
        Ok(receipt)
    }

    /// Writes `<dir>/<stem>.receipts.jsonl` and returns its path. Never
    /// over another receipt: two runs that end in the same second get
    /// `<stem>-2`, `<stem>-3`….
    pub fn write(&self, dir: &Path, stem: &str) -> io::Result<PathBuf> {
        use std::io::Write as _;
        fs::create_dir_all(dir)?;
        for n in 1.. {
            let name = if n == 1 {
                format!("{stem}.receipts.jsonl")
            } else {
                format!("{stem}-{n}.receipts.jsonl")
            };
            let path = dir.join(name);
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(mut file) => {
                    file.write_all(self.to_text().as_bytes())?;
                    return Ok(path);
                }
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        unreachable!("an unbounded range ends only by returning")
    }

    fn correct(&self) -> usize {
        self.items.iter().filter(|i| i.outcome).count()
    }
}

/// The fingerprint of a question set: the items' ids and the texts that
/// define them, in id order, so it does not depend on the order asked.
pub fn set_hash(items: &[(&str, &str, &str)]) -> u64 {
    let mut sorted: Vec<&(&str, &str, &str)> = items.iter().collect();
    sorted.sort();
    let parts: Vec<&str> = sorted.iter().flat_map(|(a, b, c)| [*a, *b, *c]).collect();
    stats::hash_parts(&parts)
}

/// A time for file names: the UTC time with `-` for `:`, which Windows
/// does not allow in a name.
pub fn stamp() -> String {
    crate::time::iso_utc(crate::time::now_secs()).replace(':', "-")
}

/// The crate's version, with the commit it was built from when the source
/// is still where it was built and git can say.
pub fn code_version() -> String {
    let version = env!("CARGO_PKG_VERSION");
    let described = Command::new("git")
        .args([
            "-C",
            env!("CARGO_MANIFEST_DIR"),
            "describe",
            "--always",
            "--dirty",
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|d| !d.is_empty());
    match described {
        Some(commit) => format!("{version} ({commit})"),
        None => version.to_string(),
    }
}

/// `quipu eval compare <A> <B>`.
pub fn compare(a: &Path, b: &Path) -> io::Result<bool> {
    let read = |path: &Path| -> io::Result<Receipt> {
        Receipt::parse(&fs::read_to_string(path)?)
            .map_err(|e| io::Error::other(format!("{}: {e}", path.display())))
    };
    let (first, second) = (read(a)?, read(b)?);
    let text = compare_text(&first, &second).map_err(io::Error::other)?;
    println!("A: {}\nB: {}\n", a.display(), b.display());
    print!("{text}");
    Ok(true)
}

/// The comparison of B with A, or why the two cannot be compared.
pub fn compare_text(a: &Receipt, b: &Receipt) -> Result<String, String> {
    if a.eval != b.eval {
        return Err(format!(
            "these receipts come from different evals ({} and {}); only runs of one eval can be compared",
            a.eval, b.eval
        ));
    }
    if a.questions != b.questions {
        return Err(format!(
            "these receipts were made from different question sets ({:016x} and {:016x}): different questions, sessions or split; compare runs over the same frozen set",
            a.questions, b.questions
        ));
    }
    let by_id: std::collections::HashMap<&str, &Item> =
        b.items.iter().map(|i| (i.id.as_str(), i)).collect();
    let mut pairs: Vec<(&str, f64, f64)> = Vec::new();
    for item in &a.items {
        if let Some(other) = by_id.get(item.id.as_str()) {
            pairs.push((
                item.cluster.as_str(),
                f64::from(u8::from(item.outcome)),
                f64::from(u8::from(other.outcome)),
            ));
        }
    }
    if pairs.is_empty() {
        return Err("the two receipts have no item in common".to_string());
    }
    let mut out = String::new();
    let name = |r: &Receipt| {
        if r.variant.is_empty() {
            r.eval.clone()
        } else {
            format!("{} ({})", r.eval, r.variant)
        }
    };
    out.push_str(&format!(
        "{}, split {}, question set {:016x}\n",
        a.eval, a.split, a.questions
    ));
    for (tag, r) in [("A", a), ("B", b)] {
        out.push_str(&format!(
            "{tag}: {}; version {}; judge {}\n   correct {}\n",
            name(r),
            r.version,
            if r.judge.is_empty() { "none" } else { &r.judge },
            stats::percent(r.correct(), r.items.len())
        ));
    }
    let unpaired = (a.items.len() + b.items.len()).saturating_sub(2 * pairs.len());
    let paired = stats::paired(&pairs, stats::RESAMPLES, stats::SEED);
    out.push_str(&format!(
        "\npaired over {} items in {} sessions{}:\n   B - A = {} points, cluster bootstrap 95% interval; sign-flip p = {:.4}\n",
        paired.items,
        paired.clusters,
        if unpaired > 0 {
            format!(" ({unpaired} items in only one of the two left out)")
        } else {
            String::new()
        },
        stats::points(paired.delta, paired.low, paired.high),
        paired.p
    ));
    let k = pairs.iter().filter(|p| p.1 > 0.5).count();
    out.push_str(&format!(
        "   {}\n",
        stats::detectable_line(k, pairs.len(), "items")
    ));
    out.push_str(&format!("verdict: {}\n", stats::verdict(&paired)));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn receipt(eval: &str, set: u64, outcomes: &[(&str, &str, bool)]) -> Receipt {
        let mut r = Receipt {
            eval: eval.to_string(),
            variant: String::new(),
            version: "test".to_string(),
            judge: "judge".to_string(),
            split: "all".to_string(),
            questions: set,
            items: Vec::new(),
        };
        for (id, cluster, outcome) in outcomes {
            r.push(
                id,
                cluster,
                *outcome,
                if *outcome { "correct" } else { "wrong" },
                &[id],
            );
        }
        r
    }

    #[test]
    fn a_repeated_case_gets_its_own_id_and_a_repeated_id_is_refused() {
        let r = receipt("said", 1, &[("c1", "c1", true), ("c1", "c1", false)]);
        let ids: Vec<&str> = r.items.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids, ["c1", "c1#2"]);
        let read = Receipt::parse(&r.to_text()).unwrap();
        let compared = compare_text(&read, &read).unwrap();
        assert!(compared.contains("paired over 2 items"), "{compared}");

        let mut text = r.to_text();
        let first_item = text.lines().nth(1).unwrap().to_string();
        text.push_str(&first_item);
        text.push('\n');
        assert!(
            Receipt::parse(&text)
                .unwrap_err()
                .contains("repeats the id")
        );
    }

    #[test]
    fn two_runs_in_one_second_keep_both_receipts() {
        let dir = std::env::temp_dir().join(format!(
            "quipu-receipt-test-{}-{:x}",
            std::process::id(),
            crate::time::random_u64()
        ));
        let r = receipt("rank", 1, &[("q1", "s1", true)]);
        let one = r.write(&dir, "rank-now").unwrap();
        let two = r.write(&dir, "rank-now").unwrap();
        assert_ne!(one, two);
        assert!(one.is_file() && two.is_file());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_receipt_reads_back_as_written() {
        let r = receipt("rank", 7, &[("q1", "s1", true), ("q2", "s1", false)]);
        let back = Receipt::parse(&r.to_text()).unwrap();
        assert_eq!(back, r);
        assert!(Receipt::parse("").is_err());
        assert!(Receipt::parse("{\"receipt\":2}").is_err());
        assert!(
            Receipt::parse(&r.to_text().replace("\"outcome\":1", "\"outcome\":3"))
                .unwrap_err()
                .contains("outcome")
        );
    }

    #[test]
    fn different_sets_or_evals_are_refused() {
        let a = receipt("rank", 1, &[("q1", "s1", true)]);
        let other_set = receipt("rank", 2, &[("q1", "s1", true)]);
        let other_eval = receipt("quality", 1, &[("q1", "s1", true)]);
        assert!(
            compare_text(&a, &other_set)
                .unwrap_err()
                .contains("different question sets")
        );
        assert!(
            compare_text(&a, &other_eval)
                .unwrap_err()
                .contains("different evals")
        );
        let disjoint = receipt("rank", 1, &[("q9", "s1", true)]);
        assert!(compare_text(&a, &disjoint).is_err());
    }

    #[test]
    fn a_clear_gain_reads_better_and_no_change_reads_so() {
        let mut before = Vec::new();
        let mut after = Vec::new();
        let ids: Vec<(String, String)> = (0..40)
            .map(|i| (format!("q{i}"), format!("s{}", i % 10)))
            .collect();
        for (i, (id, session)) in ids.iter().enumerate() {
            before.push((id.as_str(), session.as_str(), i % 4 == 0));
            after.push((id.as_str(), session.as_str(), i % 4 != 3));
        }
        let a = receipt("quality", 5, &before);
        let b = receipt("quality", 5, &after);
        let text = compare_text(&a, &b).unwrap();
        assert!(text.contains("verdict: better"), "{text}");
        assert!(text.contains("in 10 sessions"), "{text}");
        assert!(compare_text(&b, &a).unwrap().contains("verdict: worse"));
        let same = compare_text(&a, &a).unwrap();
        assert!(same.contains("verdict: no measurable difference"), "{same}");
        assert!(same.contains("cannot be told from chance"), "{same}");
    }

    #[test]
    fn the_set_hash_ignores_order_but_not_content() {
        let one = set_hash(&[("q1", "a?", "x"), ("q2", "b?", "y")]);
        assert_eq!(one, set_hash(&[("q2", "b?", "y"), ("q1", "a?", "x")]));
        assert_ne!(one, set_hash(&[("q1", "a?", "x"), ("q2", "b?", "z")]));
    }
}
