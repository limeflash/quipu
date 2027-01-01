//! The page's texts of `ui/src/i18n/<language>/choices.rs`: every language
//! has the same ones, with the same `{names}`, and the page uses each. A text
//! that is missing shows in English and nobody notices.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// The string literals of Rust source, as written, without comments.
fn literals(source: &str) -> Vec<String> {
    let mut found = Vec::new();
    for line in source.lines().filter(|l| !l.trim_start().starts_with("//")) {
        let mut rest = line;
        while let Some(start) = rest.find('"') {
            let text = &rest[start + 1..];
            let mut escaped = false;
            let end = text.find(|c| {
                let ends = c == '"' && !escaped;
                escaped = c == '\\' && !escaped;
                ends
            });
            let Some(end) = end else { break };
            found.push(text[..end].to_string());
            rest = &text[end + 1..];
        }
    }
    found
}

/// The `{names}` of a text but for `{n}`, which a language may leave out.
fn names(text: &str) -> Vec<&str> {
    let mut all: Vec<&str> = text
        .split('{')
        .skip(1)
        .filter_map(|part| part.split('}').next())
        .filter(|name| *name != "n")
        .collect();
    all.sort_unstable();
    all.dedup();
    all
}

fn files(dir: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(dir).unwrap();
    entries.map(|e| e.unwrap().path()).collect()
}

#[test]
fn every_language_of_the_page_has_every_text_of_the_choices() {
    let ui = Path::new(env!("CARGO_MANIFEST_DIR")).join("ui/src");
    let mut tables = BTreeMap::new();
    for language in files(&ui.join("i18n")) {
        if !language.is_dir() {
            continue;
        }
        let table = fs::read_to_string(language.join("choices.rs")).unwrap();
        let texts = literals(&table);
        let pairs: BTreeMap<String, String> = texts
            .chunks(2)
            .map(|pair| (pair[0].clone(), pair[1].clone()))
            .collect();
        for (english, own) in &pairs {
            assert_eq!(names(english), names(own), "{language:?}: {english}");
            assert!(!own.is_empty(), "{language:?}: {english}");
        }
        tables.insert(language, pairs);
    }
    assert!(tables.len() >= 7);
    let (_, first) = tables.first_key_value().unwrap();
    for (language, table) in &tables {
        let same = table.keys().eq(first.keys());
        assert!(same, "{language:?} has other texts than the rest");
    }

    let mut used = literals(&fs::read_to_string(ui.join("api.rs")).unwrap());
    let erase = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/erase.rs");
    for file in files(&ui.join("screens")).iter().chain([&erase]) {
        used.extend(literals(&fs::read_to_string(file).unwrap()));
    }
    for english in first.keys() {
        assert!(used.contains(english), "the page does not say: {english}");
    }

    // And the other way round, for the screens these texts were made for.
    let known: Vec<String> = files(tables.first_key_value().unwrap().0)
        .iter()
        .flat_map(|file| literals(&fs::read_to_string(file).unwrap()))
        .collect();
    for screen in [
        "writing",
        "slider",
        "waiting",
        "permissions",
        "erase",
        "first_run",
        "model_ops",
    ] {
        let source = fs::read_to_string(ui.join(format!("screens/{screen}.rs"))).unwrap();
        for text in literals(&source) {
            let sentence =
                text.contains(' ') && text.ends_with(['.', '?', ':']) && !text.contains("{}");
            assert!(
                !sentence || known.contains(&text),
                "{screen}: no language has: {text}"
            );
        }
    }
}
