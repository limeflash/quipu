//! Whether what a record names was in what its writer saw
//! (docs/gbrain.md §5).
//!
//! A record that names `src/foo.rs`, `parse_header()`, version 1.4.2 or
//! commit 3fa9c1e when none of them appear in the session's events, prompts
//! or answers was probably made up by the model that wrote it. This module
//! only measures: `quipu eval grounding` runs over a real space, read only,
//! and lists what it could not find, so the rate of real inventions can be
//! told from the rate of false alarms before anything acts on it.
//!
//! The haystack is a superset of what the model saw for the session: every
//! archived event of it (prompts, tool input and output, targets, final
//! messages) and the session's other records. Records of other sessions
//! that were shown as related are not in it, so a name taken from one of
//! them counts as not found: the measured rate is an upper bound.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::io;
use std::path::Path;

use crate::capture::Event;
use crate::index::Index;
use crate::record::{CAPTURED, Version};

/// File extensions that make a word a file name.
const EXTENSIONS: &[&str] = &[
    "rs", "ts", "tsx", "js", "jsx", "mjs", "go", "py", "md", "toml", "json", "jsonl", "swift",
    "kt", "yml", "yaml", "sh", "ps1", "css", "html", "sql", "txt", "lock", "c", "h", "cpp", "java",
    "rb", "php", "vue", "svelte", "xml", "plist", "proto", "cfg", "ini", "env",
];

/// The names in a text that can be checked: file names and paths,
/// identifiers with `_` or an inner capital, versions, commit
/// ids. Each lower-cased, `\` turned into `/`.
pub fn names(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut seen: std::collections::HashSet<String> = Default::default();
    let mut add = |name: String| {
        if !name.is_empty() && seen.insert(name.clone()) {
            out.push(name);
        }
    };
    let cut = |c: char| c.is_whitespace() || "`\"()[]{},;<>'*".contains(c);
    for raw in text.split(cut) {
        let word = raw
            .trim_end_matches(['.', ':', '!', '?'])
            .trim_start_matches(['.', ':', '!', '?']);
        if word.len() < 3 || word.contains("://") {
            continue;
        }
        let lower = lowered(word);
        if NOT_NAMES.contains(&lower.as_str()) {
            continue;
        }
        // Identifiers shorter than 6 (`setX`, `a_b`) are too often
        // ordinary words or made up for the sentence.
        let identifier = is_identifier(word) && word.len() >= 6;
        if is_path(&lower) || is_version(&lower) || is_commit(word) || identifier {
            add(lower);
        }
    }
    out
}

/// Words of Quipu's own record format that a writer sometimes copies into
/// a title: not names from the session.
const NOT_NAMES: &[&str] = &["topic_key", "snake_case", "camelcase"];

/// A file name with a known extension, or a directory path anchored at a
/// root (`/`, `~/`, `./`, `../`, `c:/`). An unanchored `a/b/c` is far more
/// often a list (`en/ru/zh`, `true/false`) than a path, so it is left out.
fn is_path(word: &str) -> bool {
    let last = word.rsplit('/').next().unwrap_or(word);
    let extension = last.rsplit_once('.').is_some_and(|(stem, ext)| {
        stem.starts_with(|c: char| c.is_alphanumeric() || c == '.' || c == '_')
            && EXTENSIONS.contains(&ext)
    });
    let bytes = word.as_bytes();
    let drive = bytes.len() > 3 && bytes[0].is_ascii_alphabetic() && &bytes[1..3] == b":/";
    let anchored = drive
        || ["/", "~/", "./", "../"]
            .iter()
            .any(|root| word.starts_with(root));
    let segments = word
        .split('/')
        .filter(|s| s.chars().any(char::is_alphanumeric))
        .count();
    extension
        || (anchored
            && segments >= 2
            && word
                .chars()
                .all(|c| c.is_alphanumeric() || "/._-~:".contains(c)))
}

fn is_version(word: &str) -> bool {
    let word = word.trim_start_matches('v');
    let parts: Vec<&str> = word.split('.').collect();
    parts.len() >= 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
}

/// A commit id: 7 to 40 hex characters with a letter and a digit, in a
/// word of its own.
fn is_commit(word: &str) -> bool {
    (7..=40).contains(&word.len())
        && word
            .chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        && word.chars().any(|c| c.is_ascii_digit())
        && word.chars().any(|c| c.is_ascii_alphabetic())
}

/// `snake_case` or `camelCase`: letters, digits and `_`, with an `_`
/// between letters or a capital after a lower-case letter.
fn is_identifier(word: &str) -> bool {
    if !word.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        || !word.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
    {
        return false;
    }
    let bytes = word.as_bytes();
    let snake = word.trim_matches('_').contains('_');
    let camel = bytes
        .windows(2)
        .any(|p| p[0].is_ascii_lowercase() && p[1].is_ascii_uppercase());
    snake || camel
}

/// Whether a name appears in the haystack (already lower-cased, `/` for
/// `\`). A path also counts when its file name does: models shorten and
/// lengthen paths (`src/a.rs`, `G:/p/src/a.rs`).
pub fn found(name: &str, haystack: &str) -> bool {
    if haystack.contains(name) {
        return true;
    }
    if !name.contains('/') {
        return false;
    }
    // `~/.claude/x.json` is `c:/users/me/.claude/x.json` in the events.
    let unrooted = name.trim_start_matches(['~', '.', '/']);
    let unrooted = match unrooted.split_once(":/") {
        Some((drive, rest)) if drive.len() == 1 => rest,
        _ => unrooted,
    };
    if unrooted.len() >= 3 && haystack.contains(unrooted) {
        return true;
    }
    let last = name.rsplit('/').find(|s| !s.is_empty()).unwrap_or(name);
    last.len() >= 3 && haystack.contains(last)
}

/// Lower-cased with `\` turned into `/`, as names are.
fn lowered(text: &str) -> String {
    text.to_lowercase().replace('\\', "/")
}

fn record_text(record: &Version) -> String {
    [
        &record.title,
        &record.what,
        &record.why,
        &record.place,
        &record.learned,
        &record.ends_when,
    ]
    .iter()
    .map(|s| s.as_str())
    .collect::<Vec<_>>()
    .join("\n")
}

/// `quipu eval grounding`: names in captured records that the session's
/// archived events and its other records do not contain.
pub fn audit(space_dir: &Path) -> io::Result<String> {
    // The archive, by session: one lower-cased haystack each.
    let mut haystacks: HashMap<String, String> = HashMap::new();
    let mut first_day = String::new();
    let mut on_first_day: std::collections::HashSet<String> = Default::default();
    let archive = space_dir.join(crate::drain::EVENTS_DIR);
    let mut days: Vec<_> = std::fs::read_dir(&archive)?
        .flatten()
        .map(|d| d.path())
        .collect();
    days.sort();
    for day in &days {
        if first_day.is_empty() {
            first_day = day
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
        }
        for file in std::fs::read_dir(day).into_iter().flatten().flatten() {
            let Ok(text) = std::fs::read_to_string(file.path()) else {
                continue;
            };
            let Some(e) = Event::from_json(&text) else {
                continue;
            };
            if day == &days[0] {
                on_first_day.insert(e.session.clone());
            }
            let hay = haystacks.entry(e.session.clone()).or_default();
            for part in [&e.cwd, &e.target, &e.input, &e.output] {
                hay.push_str(&lowered(part));
                hay.push('\n');
            }
        }
    }
    // A session seen on the archive's first day may have begun before it:
    // its records could rest on events that were never archived.
    let cut = on_first_day.len();
    haystacks.retain(|session, _| !on_first_day.contains(session));

    // Every current record, lower-cased once: the session's own records
    // and, as a second tier, the project's records of other sessions, which
    // the writer may have been shown as related.
    let index = Index::open(space_dir)?;
    let mut all: Vec<(Version, String)> = Vec::new();
    for entry in index.current()? {
        if entry.meta.deleted {
            continue;
        }
        let record = index.read(&entry)?;
        let text = lowered(&record_text(&record));
        all.push((record, text));
    }

    let mut checked = 0usize;
    let mut with_names = 0usize;
    let (mut flagged_session, mut flagged) = (0usize, 0usize);
    let (mut names_total, mut missing_session, mut missing_total) = (0usize, 0usize, 0usize);
    let mut examples: Vec<(String, Vec<String>)> = Vec::new();
    let mut by_kind: HashMap<&'static str, (usize, usize)> = HashMap::new();
    for (r, _) in all
        .iter()
        .filter(|(r, _)| r.origin == CAPTURED && haystacks.contains_key(&r.session))
    {
        checked += 1;
        let own = names(&record_text(r));
        if own.is_empty() {
            continue;
        }
        with_names += 1;
        names_total += own.len();
        let hay = &haystacks[&r.session];
        // A record does not ground itself; its session's other records do.
        let others = |same_session: bool| {
            all.iter().filter(move |(o, _)| {
                o.id != r.id
                    && if same_session {
                        o.session == r.session
                    } else {
                        o.project == r.project && o.session != r.session
                    }
            })
        };
        let not_in_session: Vec<&String> = own
            .iter()
            .filter(|n| !found(n, hay) && !others(true).any(|(_, t)| found(n, t)))
            .collect();
        let missing: Vec<String> = not_in_session
            .iter()
            .filter(|n| {
                !r.project.is_empty() && !others(false).any(|(_, t)| found(n, t))
                    || r.project.is_empty()
            })
            .map(|n| (*n).clone())
            .collect();
        missing_session += not_in_session.len();
        missing_total += missing.len();
        flagged_session += usize::from(!not_in_session.is_empty());
        for n in &own {
            let slot = by_kind.entry(name_kind(n)).or_default();
            slot.0 += 1;
            slot.1 += usize::from(missing.contains(n));
        }
        if !missing.is_empty() {
            flagged += 1;
            examples.push((
                format!(
                    "#{} [{}] {}",
                    crate::record::short_id(r.id),
                    r.kind,
                    crate::clean::one_line(&r.title)
                        .chars()
                        .take(90)
                        .collect::<String>()
                ),
                missing,
            ));
        }
    }

    let pct = crate::stats::percent;
    let mut out = String::new();
    let _ = writeln!(out, "# Grounding audit of {}\n", space_dir.display());
    let _ = writeln!(
        out,
        "Captured records of sessions whose events are all archived: the archive starts on {first_day}, and the {cut} sessions seen that day are left out because they may have begun earlier. The haystack is the session's events and its other records. A name not in the session but in another record of the same project may have come from a related record shown to the writer; both counts are given.\n"
    );
    let _ = writeln!(
        out,
        "- records checked: {checked}; with at least one checkable name: {with_names}"
    );
    let _ = writeln!(
        out,
        "- records with a name in neither the session nor the project's other records: {flagged}, {}",
        pct(flagged, with_names)
    );
    let _ = writeln!(
        out,
        "- counting the session alone (upper bound): {flagged_session}, {}",
        pct(flagged_session, with_names)
    );
    let _ = writeln!(
        out,
        "- names not found: {missing_total} of {names_total}, {}; in the session alone: {missing_session}, {}",
        pct(missing_total, names_total),
        pct(missing_session, names_total)
    );
    let mut kinds: Vec<_> = by_kind.into_iter().collect();
    kinds.sort();
    for (kind, (total, missing)) in kinds {
        let _ = writeln!(
            out,
            "  - {kind}: {missing} of {total} not found, {}",
            pct(missing, total)
        );
    }
    let _ = writeln!(
        out,
        "\n## Records with names not found (first {})\n",
        examples.len()
    );
    for (title, missing) in examples {
        let _ = writeln!(out, "- {title}\n  not found: {}", missing.join(", "));
    }
    Ok(out)
}

fn name_kind(name: &str) -> &'static str {
    if is_version(name) {
        "version"
    } else if is_commit(name) {
        "commit"
    } else if is_path(name) {
        "path or file"
    } else {
        "identifier"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checkable_names_are_picked_out() {
        let n = names(
            "Fixed `parse_header()` in src/drain.rs (v1.4.2, commit 3fa9c1e); see Cargo.toml and macOS. The hook is fast.",
        );
        for want in [
            "parse_header",
            "src/drain.rs",
            "v1.4.2",
            "3fa9c1e",
            "cargo.toml",
        ] {
            assert!(n.contains(&want.to_string()), "{want} in {n:?}");
        }
        assert!(
            !n.iter().any(|x| x == "hook" || x == "fast" || x == "macos"),
            "{n:?}"
        );
    }

    #[test]
    fn lists_and_fragments_are_not_paths() {
        // All seen as false alarms on the live store.
        let n = names(
            "Strings in en/ru/zh, flags true/false and 0/1, files {stem}-2.receipts.jsonl, under topic_key x.",
        );
        assert!(n.is_empty(), "{n:?}");
        let n = names("Wrote ~/.claude/settings.json and /usr/local/bin/quipu.");
        assert_eq!(n, ["~/.claude/settings.json", "/usr/local/bin/quipu"]);
    }

    #[test]
    fn a_path_is_found_by_its_file_name() {
        let hay = "edit g:/projects/quipu/src/drain.rs\n";
        assert!(found("src/drain.rs", hay));
        assert!(found("drain.rs", hay));
        assert!(!found("src/trust.rs", hay));
        assert!(found(
            "~/.claude/settings.json",
            "c:/users/me/.claude/settings.json"
        ));
        assert!(!found("parse_header", hay));
    }
}
