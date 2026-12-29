//! What the eval commands share: a throwaway space to run the real hook
//! and drain in, a model to ask, and how a record is shown to it.
//! Nothing here is used outside `quipu eval`.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::chain::{self, Chain};
use crate::json::{self, Value};
use crate::record::Version;
use crate::{space, time};

/// The name of the one space an eval run works in.
pub const SPACE: &str = "eval";

pub fn invalid(what: String) -> io::Error {
    io::Error::other(what)
}

/// A throwaway root with one initialised space, removed on drop.
pub struct Sandbox {
    pub root: PathBuf,
    keep: bool,
}

impl Sandbox {
    pub fn new() -> io::Result<Self> {
        let root = std::env::temp_dir().join(format!(
            "quipu-evalrun-{}-{:x}",
            std::process::id(),
            crate::time::random_u64()
        ));
        space::init_in(&root, SPACE)?;
        Ok(Sandbox { root, keep: false })
    }

    /// A space under `root` that outlives the run: either an existing one,
    /// to be measured again, or a new one whose records are worth keeping.
    pub fn kept(root: &Path) -> io::Result<Self> {
        space::init_in(root, SPACE)?;
        Ok(Sandbox {
            root: root.to_path_buf(),
            keep: true,
        })
    }

    pub fn spool(&self) -> PathBuf {
        self.root.join(SPACE).join(space::SPOOL_DIR)
    }

    pub fn hook(&self, exe: &Path, payload: &[u8]) -> io::Result<()> {
        let mut child = Command::new(exe)
            .args(["hook", "claude", "--space", SPACE])
            .env(space::HOME_ENV, &self.root)
            .env(space::NO_AUTODRAIN_ENV, "1")
            .env_remove(space::INTERNAL_ENV)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        if let Some(mut stdin) = child.stdin.take() {
            // The hook may exit before reading everything; that is its call.
            let _ = stdin.write_all(payload);
        }
        child.wait().map(|_| ())
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        if self.keep {
            return;
        }
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// The chain of one backend that judges, or why it cannot be used.
pub fn judge_chain(judge: &str, space_dir: &Path) -> io::Result<Chain> {
    let (chain, problems) = chain::from_config(&[judge.to_string()], space_dir);
    if chain.is_empty() {
        return Err(invalid(format!(
            "the judge backend cannot be used: {}",
            problems.join("; ")
        )));
    }
    Ok(chain)
}

/// `{"<key>": [{"n": 1, "<field>": "…"}, …]}` → the field of items 1..=count.
pub fn numbered(reply: &str, key: &str, field: &str, count: usize) -> Result<Vec<String>, String> {
    let value = json::first_object(reply)?;
    let items = value
        .get(key)
        .and_then(Value::as_array)
        .ok_or_else(|| format!("no \"{key}\" array"))?;
    let mut out = vec![String::new(); count];
    for item in items {
        let n = item.num_at("n").unwrap_or(0) as usize;
        if (1..=count).contains(&n) {
            out[n - 1] = item.str_at(field).unwrap_or("").trim().to_string();
        }
    }
    match out.iter().position(String::is_empty) {
        Some(missing) => Err(format!("item {} has no \"{field}\"", missing + 1)),
        None => Ok(out),
    }
}

pub struct Asker<'a> {
    pub chain: &'a Chain,
    pub calls: usize,
}

impl Asker<'_> {
    pub fn ask<T>(
        &mut self,
        system: &str,
        user: &str,
        parse: &dyn Fn(&str) -> Result<T, String>,
    ) -> io::Result<T> {
        self.calls += 1;
        self.chain
            .complete(system, user, time::now_secs(), parse)
            .map(|(value, _)| value)
            .map_err(|e| invalid(format!("the eval model gave no usable answer: {}", e.why)))
    }
}

pub fn show(record: &Version) -> String {
    crate::worth::text(record)
}

/// How much of one record a judge or reader is shown. Ordinary records fit
/// whole; only session summaries are longer.
pub const SHOWN_CHARS: usize = 1800;
const SHOWN_HEAD: usize = 400;

/// A record as shown to a model in the eval: whole when it fits, otherwise
/// its head and the lines that share the most words with `needle`, in their
/// own order. A plain cut at a fixed length hid every fact past the cut —
/// in a summary that is most of them.
pub fn shown(record: &Version, needle: &str) -> String {
    let text = show(record);
    if text.chars().count() <= SHOWN_CHARS {
        return text.replace('\n', " ");
    }
    let mut words: Vec<String> = crate::search::tokenize(needle)
        .into_iter()
        .filter(|w| crate::search::telling(w))
        .collect();
    words.sort();
    words.dedup();
    let head: String = text.chars().take(SHOWN_HEAD).collect();
    let rest: String = text.chars().skip(SHOWN_HEAD).collect();
    let lines: Vec<&str> = rest.lines().filter(|l| !l.trim().is_empty()).collect();
    let mut order: Vec<(usize, usize)> = lines
        .iter()
        .enumerate()
        .map(|(i, line)| {
            let low = line.to_lowercase();
            (i, words.iter().filter(|w| low.contains(w.as_str())).count())
        })
        .filter(|&(_, score)| score > 0)
        .collect();
    order.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let mut left = SHOWN_CHARS - SHOWN_HEAD;
    let mut picked = Vec::new();
    for (i, _) in order {
        let len = lines[i].chars().count();
        if len > left {
            continue;
        }
        left -= len;
        picked.push(i);
    }
    picked.sort_unstable();
    let mut out = head.replace('\n', " ");
    for i in picked {
        out.push_str(" … ");
        out.push_str(lines[i].trim());
    }
    out
}

pub const QUERIES_SYSTEM: &str = "A coding agent wants to look each numbered question up in its memory. The memory holds short records written in English and is searched by keywords. For each question write two search queries, each of two to four keywords and never a sentence: \"a\" in English, naming the thing asked about; \"b\" with the question's own most specific words (names, identifiers, numbers), in the question's language.\n\
Reply with one JSON object and nothing else: {\"queries\": [{\"n\": 1, \"a\": \"...\", \"b\": \"...\"}]}";

#[cfg(test)]
mod shown_tests {
    use super::*;

    #[test]
    fn a_long_record_keeps_the_line_the_question_is_about() {
        let mut what = String::from("Session summary of a long day.\n");
        for i in 0..200 {
            what.push_str(&format!("- step {i} touched nothing of interest here\n"));
        }
        what.push_str("- The revised spec was committed as 0b6df5c and pushed.\n");
        let record = Version {
            kind: "summary".to_string(),
            title: "Session summary".to_string(),
            what,
            ..Version::default()
        };
        let out = shown(&record, "which commit holds the revised spec");
        assert!(out.contains("0b6df5c"), "{out}");
        assert!(out.chars().count() <= SHOWN_CHARS + 200);
        assert!(!out.contains('\n'));
    }

    #[test]
    fn a_short_record_is_shown_whole() {
        let record = Version {
            kind: "config".to_string(),
            title: "t".to_string(),
            what: "one\ntwo".to_string(),
            ..Version::default()
        };
        assert_eq!(shown(&record, "anything"), "(config) t one two");
    }
}
