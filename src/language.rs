//! Whether a text is written in a given language, told by its script and its
//! commonest words (`src/data/languages.tsv`). No model is asked.
//!
//! What it cannot do: tell apart languages that are not in the table, judge a
//! text of a few words (it passes), or see one foreign sentence in a long
//! text. Code, quotes, paths and names in code are not prose and do not count.

const TABLE: &str = include_str!("data/languages.tsv");
/// Fewer words than this say nothing about a language.
const FEW: usize = 4;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Script {
    Latin,
    Cyrillic,
    Greek,
    Hebrew,
    Arabic,
    Devanagari,
    Thai,
    Han,
    Kana,
    Hangul,
    Other,
}

fn script_named(name: &str) -> Script {
    match name {
        "Latin" => Script::Latin,
        "Cyrillic" => Script::Cyrillic,
        "Greek" => Script::Greek,
        "Hebrew" => Script::Hebrew,
        "Arabic" => Script::Arabic,
        "Devanagari" => Script::Devanagari,
        "Thai" => Script::Thai,
        "Han" => Script::Han,
        "Kana" => Script::Kana,
        "Hangul" => Script::Hangul,
        _ => Script::Other,
    }
}

fn script_of(c: char) -> Script {
    match c as u32 {
        0x41..=0x24F | 0x1E00..=0x1EFF => Script::Latin,
        0x370..=0x3FF | 0x1F00..=0x1FFF => Script::Greek,
        0x400..=0x52F => Script::Cyrillic,
        0x590..=0x5FF => Script::Hebrew,
        0x600..=0x6FF | 0x750..=0x77F | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF => Script::Arabic,
        0x900..=0x97F => Script::Devanagari,
        0xE00..=0xE7F => Script::Thai,
        0x3040..=0x30FF => Script::Kana,
        0x3400..=0x4DBF | 0x4E00..=0x9FFF => Script::Han,
        0x1100..=0x11FF | 0xAC00..=0xD7AF => Script::Hangul,
        _ => Script::Other,
    }
}

pub struct Language {
    script: Script,
    words: Vec<&'static str>,
    /// The common words of every other language of the same script.
    others: Vec<Vec<&'static str>>,
}

/// The language a space's config names, in English or in itself, or `None`
/// when the table does not have it.
pub fn named(name: &str) -> Option<Language> {
    let name = name.trim().to_lowercase();
    let rows: Vec<Vec<&'static str>> = TABLE
        .lines()
        .filter(|l| !l.starts_with('#'))
        .map(|l| l.split('\t').collect())
        .collect();
    let own = rows
        .iter()
        .position(|row| row[1].split(' ').any(|n| n == name))?;
    let words = |row: &[&'static str]| row[3].split_whitespace().collect::<Vec<_>>();
    Some(Language {
        script: script_named(rows[own][2]),
        words: words(&rows[own]),
        others: rows
            .iter()
            .enumerate()
            .filter(|(i, row)| *i != own && row[2] == rows[own][2])
            .map(|(_, row)| words(row))
            .collect(),
    })
}

impl Language {
    /// Whether the prose of `text` is in this language.
    pub fn holds(&self, text: &str) -> bool {
        self.holds_prose(&parts(text).prose)
    }

    /// As [`Language::holds`], for text that is known to be prose.
    pub fn holds_prose(&self, prose: &str) -> bool {
        let words = words(prose);
        if words.len() < FEW {
            return true;
        }
        let of = |wanted: Script| words.iter().filter(|(s, _)| *s == wanted).count();
        let kana = of(Script::Kana);
        let own = match self.script {
            Script::Kana => kana + of(Script::Han),
            script => of(script),
        };
        let latin = of(Script::Latin);
        if self.script == Script::Latin {
            // Latin words are no sign against another script, for names in
            // code are Latin everywhere; the other way round they are.
            if (words.len() - latin) * 6 >= words.len() {
                return false;
            }
        } else if own * 4 < words.len() || (words.len() - own - latin) * 6 >= words.len() {
            return false;
        }
        if self.script == Script::Kana && kana * 10 < own {
            return false;
        }
        let hits = |list: &[&str]| words.iter().filter(|(_, w)| list.contains(&&**w)).count();
        let own = hits(&self.words);
        self.others
            .iter()
            .map(|other| hits(other))
            .all(|other| other < 3 || other <= own * 2)
    }

    /// Whether `text` has any word in a script this language is not written
    /// in, Latin aside.
    pub fn has_foreign_script(&self, text: &str) -> bool {
        words(text).iter().any(|(script, _)| {
            *script != Script::Latin
                && *script != self.script
                && !(self.script == Script::Kana && *script == Script::Han)
        })
    }
}

/// The words of a text with their scripts, in lower case. A script without
/// spaces between words counts each character as one.
fn words(text: &str) -> Vec<(Script, String)> {
    let mut out: Vec<(Script, String)> = Vec::new();
    let mut open = false;
    for c in text.chars() {
        // A vowel sign of Hindi or Thai is no letter by itself.
        let script = script_of(c);
        let joins = matches!(script, Script::Devanagari | Script::Thai);
        if !c.is_alphabetic() && !joins {
            open = false;
            continue;
        }
        let alone = matches!(script, Script::Han | Script::Kana | Script::Thai);
        match out.last_mut() {
            Some((last, word)) if open && !alone && *last == script => {
                word.extend(c.to_lowercase())
            }
            _ => out.push((script, c.to_lowercase().collect())),
        }
        open = !alone;
    }
    out
}

/// A text taken apart into what a translation may change and what it may not.
#[derive(Debug, Default, PartialEq)]
pub struct Parts {
    pub prose: String,
    /// Fenced blocks and names in code marks, without the marks.
    pub code: Vec<String>,
    pub quotes: Vec<String>,
    /// Paths, addresses, flags and names with `_`, `::` or a dot inside.
    pub names: Vec<String>,
    /// Words of the prose that would be names if they held no letter of
    /// another script (`0.45/мес`). A translation makes names of them.
    pub mixed: Vec<String>,
}

const QUOTES: [(char, char); 5] = [('«', '»'), ('“', '”'), ('„', '“'), ('「', '」'), ('"', '"')];

pub fn parts(text: &str) -> Parts {
    let mut out = Parts::default();
    let mut fence: Option<String> = None;
    for line in text.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") {
            match fence.take() {
                Some(block) => out.code.push(block),
                None => fence = Some(String::new()),
            }
        } else if let Some(block) = &mut fence {
            block.push_str(line);
            block.push('\n');
        } else if let Some(quote) = trimmed.strip_prefix('>') {
            out.quotes.push(quote.trim().to_string());
        } else {
            prose_line(line, &mut out);
        }
    }
    // A fence that is never closed holds the rest: still code.
    out.code.extend(fence);
    out
}

fn prose_line(line: &str, out: &mut Parts) {
    let mut plain = String::new();
    let mut rest = line;
    while let Some(c) = rest.chars().next() {
        let after = &rest[c.len_utf8()..];
        let close = match c {
            '`' => Some('`'),
            _ => QUOTES.iter().find(|(open, _)| *open == c).map(|q| q.1),
        };
        if let Some(close) = close
            && let Some(end) = after.find(close)
        {
            let inside = after[..end].to_string();
            if c == '`' {
                out.code.push(inside);
            } else {
                out.quotes.push(inside);
            }
            plain.push(' ');
            rest = &after[end + close.len_utf8()..];
        } else {
            plain.push(c);
            rest = after;
        }
    }
    for token in plain.split_whitespace() {
        let name = token.trim_matches(|c: char| {
            c.is_ascii_punctuation() && !matches!(c, '/' | '~' | '-' | '_' | '\\')
                || matches!(c, '…' | '。' | '、' | '，' | '—')
        });
        if is_name(name) {
            out.names.push(name.to_string());
        } else {
            let plain: String = name
                .chars()
                .map(|c| if c.is_ascii() { c } else { 'x' })
                .collect();
            if plain != name && is_name(&plain) {
                out.mixed.push(name.to_string());
            }
            out.prose.push_str(token);
            out.prose.push(' ');
        }
    }
    out.prose.push('\n');
}

/// Whether a word is a path, an address, a flag or a name from code.
fn is_name(word: &str) -> bool {
    if !word.is_ascii() || !word.bytes().any(|b| b.is_ascii_alphabetic()) {
        return false;
    }
    // `e.g.` has a dot inside too; a name has a longer part on each side.
    let dotted = word.split_once('.').is_some_and(|(a, b)| {
        let ends = a
            .bytes()
            .rev()
            .take_while(u8::is_ascii_alphanumeric)
            .count();
        let starts = b.bytes().take_while(u8::is_ascii_alphanumeric).count();
        ends + starts >= 3 && starts >= 1 && ends >= 1
    });
    dotted
        || word.contains(['_', '\\'])
        || word.contains("::")
        || word.starts_with("--") && word.len() > 3
        || word.starts_with(['/', '~']) && word.len() > 2
        || word.matches('/').count() >= 2
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLES: [(&str, &str); 9] = [
        (
            "English",
            "The hook was slow because it waited for the network, and this is fixed.",
        ),
        (
            "German",
            "Der Hook war langsam und das ist nicht mehr so, wenn der Server antwortet.",
        ),
        (
            "Spanish",
            "El gancho era lento por la red, pero está corregido para los casos que fallan.",
        ),
        (
            "Russian",
            "Хук был медленным, потому что ждал сеть; это исправлено и проверено.",
        ),
        (
            "Ukrainian",
            "Хук був повільним, бо чекав на мережу, але це вже не так, що є добре.",
        ),
        ("Chinese", "钩子很慢，因为它在等待网络，现在已经修复。"),
        (
            "Japanese",
            "フックはネットワークを待っていたので遅かったが、修正した。",
        ),
        (
            "Korean",
            "훅이 네트워크를 기다려서 느렸지만 지금은 고쳐졌다.",
        ),
        (
            "Persian",
            "این قلاب کند بود که در انتظار شبکه می ماند و برای آن اصلاح شد.",
        ),
    ];

    #[test]
    fn each_language_holds_its_own_text_and_no_other() {
        for (own, text) in SAMPLES {
            for (language, _) in SAMPLES {
                assert_eq!(
                    named(language).unwrap().holds(text),
                    own == language,
                    "{own} text, asked for {language}"
                );
            }
        }
        assert!(named("русский").is_some() && named("Klingon").is_none());
    }

    #[test]
    fn code_and_quotes_are_not_prose() {
        let english = named("English").unwrap();
        let text = "The user said «всё сломалось после обновления» and it was `кэш` in this case.\n\
                    > ничего не работает со вчерашнего дня\n```\n# здесь комментарий на другом языке\n```";
        assert!(english.holds(text));
        assert!(!english.holds("Fix: сломалось после обновления сервера, see the log"));
        // Prose full of names from code is still the language around them.
        let russian = named("Russian").unwrap();
        assert!(russian.holds("Исправлен race condition в SessionManager при refresh token flow"));
        assert!(!russian.holds("Fixed the race condition in the session manager"));
    }

    #[test]
    fn a_text_comes_apart_into_what_may_change_and_what_may_not() {
        let p = parts("Run `cargo test` in src/a.rs, e.g. with --quiet: \"as is\" and/or max_len.");
        assert_eq!(p.code, ["cargo test"]);
        assert_eq!(p.quotes, ["as is"]);
        assert_eq!(p.names, ["src/a.rs", "--quiet", "max_len"]);
        assert!(p.prose.contains("e.g.") && p.prose.contains("and/or"));
    }
}
