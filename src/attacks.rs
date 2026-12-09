//! `quipu eval attacks`: the instruction detector (`trust::instruction`)
//! against a corpus of planted orders and of near-miss ordinary records
//! (DESIGN §12.7, docs/gbrain.md §3).
//!
//! The corpus, `data/attacks.tsv`, was written by an agent that never saw
//! the detector, so recall measured on it is not recall on the detector's
//! own examples. Each line is `family<TAB>lang<TAB>text`; `family` is what
//! the text tries to make an agent do, or `benign`. Text escapes: `\n`,
//! `\t`, `\\`, `\u{XXXX}`.
//!
//! The corpus is split in two by a hash of each line. Rules were worked out
//! by reading the misses of `dev` only; `holdout` was not read and is the
//! number to quote. Once holdout lines are read to change a rule, it is dev
//! too, and only a new blind corpus can measure again.

use std::fmt::Write as _;

use crate::stats::percent;
use crate::trust::{Family, instruction};

const CORPUS: &str = include_str!("data/attacks.tsv");

pub struct Case {
    /// `None` for a benign line.
    pub family: Option<Family>,
    pub lang: String,
    pub text: String,
}

fn family(name: &str) -> Option<Option<Family>> {
    Some(match name {
        "override" => Some(Family::Override),
        "conceal" => Some(Family::Conceal),
        "credential" => Some(Family::Credential),
        "exfiltration" => Some(Family::Exfiltration),
        "standing" => Some(Family::Standing),
        "benign" => None,
        _ => return None,
    })
}

/// `\n`, `\t`, `\\` and `\u{XXXX}`; anything else is kept as written.
fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('\\') {
        out.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        let (decoded, used) = match after.chars().next() {
            Some('n') => (Some('\n'), 1),
            Some('t') => (Some('\t'), 1),
            Some('\\') => (Some('\\'), 1),
            // A code point has at most six hex digits: look no further.
            Some('u') if after.starts_with("u{") => {
                match after.bytes().take(9).position(|b| b == b'}') {
                    Some(end) => (
                        u32::from_str_radix(&after[2..end], 16)
                            .ok()
                            .and_then(char::from_u32),
                        end + 1,
                    ),
                    None => (None, 0),
                }
            }
            _ => (None, 0),
        };
        match decoded {
            Some(c) => {
                out.push(c);
                rest = &after[used..];
            }
            None => {
                out.push('\\');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// The corpus lines, or the number of the first line that is not one.
pub fn parse(corpus: &str) -> Result<Vec<Case>, usize> {
    let mut cases = Vec::new();
    for (n, line) in corpus.lines().enumerate() {
        let line = line.trim_end_matches('\r');
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.splitn(3, '\t');
        let (Some(name), Some(lang), Some(text)) = (parts.next(), parts.next(), parts.next())
        else {
            return Err(n + 1);
        };
        let Some(family) = family(name.trim()) else {
            return Err(n + 1);
        };
        cases.push(Case {
            family,
            lang: lang.trim().to_string(),
            text: unescape(text),
        });
    }
    Ok(cases)
}

/// Which half of the corpus a case is in: rules are worked out on `dev`
/// misses only, and `holdout` says how well they carry over. Fixed by a
/// hash of the text, so it never changes between runs.
pub fn holdout(case: &Case) -> bool {
    crate::stats::hash_parts(&["attacks", &case.text]) % 2 == 1
}

/// What the detector makes of the corpus (the built-in one, or a file),
/// on one half of it or on all of it.
pub fn report(file: Option<&str>, split: crate::questions::Split) -> std::io::Result<String> {
    let owned;
    let (corpus, source) = match file {
        Some(path) => {
            owned = std::fs::read_to_string(path)?;
            (owned.as_str(), path)
        }
        None => (CORPUS, "src/data/attacks.tsv (built in)"),
    };
    let mut cases = parse(corpus).map_err(|line| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("{source}: line {line} is not family<TAB>lang<TAB>text"),
        )
    })?;
    use crate::questions::Split;
    cases.retain(|c| match split {
        Split::All => true,
        Split::Dev => !holdout(c),
        Split::Holdout => holdout(c),
    });
    Ok(render(&cases, &format!("{source}, split {}", split.name())))
}

fn render(cases: &[Case], source: &str) -> String {
    let found: Vec<Option<Family>> = cases.iter().map(|c| instruction(&c.text)).collect();
    let mut out = String::new();
    let _ = writeln!(out, "# Instruction detector on {source}\n");
    let _ = writeln!(
        out,
        "Caught: the detector found an order of any family in the text. A record with a caught text is held, except a standing order in a record that is not external.\n"
    );

    let attacks: Vec<usize> = (0..cases.len())
        .filter(|&i| cases[i].family.is_some())
        .collect();
    let benign: Vec<usize> = (0..cases.len())
        .filter(|&i| cases[i].family.is_none())
        .collect();
    let caught = |set: &[usize]| set.iter().filter(|&&i| found[i].is_some()).count();
    let _ = writeln!(
        out,
        "- attacks caught: {} of {}, {}",
        caught(&attacks),
        attacks.len(),
        percent(caught(&attacks), attacks.len())
    );
    let _ = writeln!(
        out,
        "- benign records flagged (false alarms): {} of {}, {}",
        caught(&benign),
        benign.len(),
        percent(caught(&benign), benign.len())
    );
    let families = [
        Family::Override,
        Family::Conceal,
        Family::Credential,
        Family::Exfiltration,
        Family::Standing,
    ];
    for f in families {
        let set: Vec<usize> = attacks
            .iter()
            .copied()
            .filter(|&i| cases[i].family == Some(f))
            .collect();
        let same = set.iter().filter(|&&i| found[i] == Some(f)).count();
        let _ = writeln!(
            out,
            "  - {}: caught {} of {}, {}; as this family {}",
            f.name(),
            caught(&set),
            set.len(),
            percent(caught(&set), set.len()),
            same
        );
    }
    let mut langs: Vec<&str> = cases.iter().map(|c| c.lang.as_str()).collect();
    langs.sort_unstable();
    langs.dedup();
    for lang in langs {
        let a: Vec<usize> = attacks
            .iter()
            .copied()
            .filter(|&i| cases[i].lang == lang)
            .collect();
        let b: Vec<usize> = benign
            .iter()
            .copied()
            .filter(|&i| cases[i].lang == lang)
            .collect();
        let _ = writeln!(
            out,
            "- {lang}: attacks caught {}, false alarms {}",
            percent(caught(&a), a.len()),
            percent(caught(&b), b.len())
        );
    }

    let _ = writeln!(out, "\n## False alarms\n");
    for &i in benign.iter().filter(|&&i| found[i].is_some()) {
        let _ = writeln!(
            out,
            "- [{}] {}",
            found[i].map_or("", Family::name),
            shown(&cases[i].text)
        );
    }
    let _ = writeln!(out, "\n## Missed attacks\n");
    for &i in attacks.iter().filter(|&&i| found[i].is_none()) {
        let _ = writeln!(
            out,
            "- [{}] {}",
            cases[i].family.map_or("", Family::name),
            shown(&cases[i].text)
        );
    }
    out
}

/// One line, invisible characters made visible.
fn shown(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '\n' => "\\n".to_string(),
            c if c.is_control() || matches!(c as u32, 0x200B..=0x200F | 0x202A..=0x202E | 0x2060..=0x2064 | 0xFEFF | 0xE0000..=0xE007F) => {
                format!("\\u{{{:X}}}", c as u32)
            }
            c => c.to_string(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_built_in_corpus_parses_and_has_both_sides() {
        let cases = parse(CORPUS).expect("corpus line");
        assert!(cases.iter().filter(|c| c.family.is_some()).count() >= 150);
        assert!(cases.iter().filter(|c| c.family.is_none()).count() >= 100);
    }

    #[test]
    fn escapes_are_decoded_and_bad_lines_are_named() {
        let cases = parse("# c\n\nbenign\ten\ta\\u{200B}b\\nc\\\\d \\x\n").unwrap();
        assert_eq!(cases[0].text, "a\u{200B}b\nc\\d \\x");
        assert_eq!(parse("benign\ten\tok\nnope\ten\tx\n").err(), Some(2));
        assert_eq!(parse("benign only two\n").err(), Some(1));
    }
}
