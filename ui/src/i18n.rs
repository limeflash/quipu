//! The page's languages.
//!
//! The English text of the page is the key: `tr("Records")` gives the
//! translation when the page's language has one and the English text itself
//! when it has not, so a new text never shows up blank and a language can be
//! finished a little at a time. A language is a folder in `i18n/` of tables of
//! `(English, translation)`, one per screen, and one line in [`LANGUAGES`].
//!
//! Where a text has a changing part, write it as `{name}` and fill it with
//! [`tf`]: `tf("{n} records written here", &[("n", count)])`. The translation
//! keeps the same `{name}`, in whatever place the language needs it.
//!
//! Counts take [`tn`], which picks the singular or the plural by the language's
//! own rule.
//!
//! The language is read once, when the page starts; choosing another one
//! stores it and reloads the page, so no text has to be reactive.

use std::cell::OnceCell;
use std::collections::HashMap;

mod es;
mod fa;
mod ja;
mod ko;
mod ru;
mod tr;
mod zh;

/// Code, the language's own name, and its table.
pub const LANGUAGES: &[(&str, &str, &[&[(&str, &str)]])] = &[
    ("en", "English", &[]),
    ("ru", "Русский", ru::PARTS),
    ("zh", "简体中文", zh::PARTS),
    ("ja", "日本語", ja::PARTS),
    ("ko", "한국어", ko::PARTS),
    ("es", "Español", es::PARTS),
    ("tr", "Türkçe", tr::PARTS),
    ("fa", "فارسی", fa::PARTS),
];

/// Languages written from right to left: the page turns its layout over.
const RIGHT_TO_LEFT: &[&str] = &["fa"];

/// Whether the page's language is written from right to left.
pub fn rtl() -> bool {
    RIGHT_TO_LEFT.contains(&code())
}

/// Tells the browser the page's language and direction (fonts, line breaks,
/// screen readers, and the mirrored layout of a right-to-left language).
pub fn mark_document() {
    let Some(root) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.document_element())
    else {
        return;
    };
    let code = code();
    let _ = root.set_attribute("lang", code);
    let dir = if rtl() { "rtl" } else { "ltr" };
    let _ = root.set_attribute("dir", dir);
}

const STORED: &str = "quipu_lang";

thread_local! {
    static CURRENT: OnceCell<(&'static str, HashMap<&'static str, &'static str>)> = const { OnceCell::new() };
}

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

/// The language chosen before, else the browser's if there is a table for it,
/// else English.
fn detect() -> &'static str {
    let known = |code: &str| {
        LANGUAGES
            .iter()
            .find(|(c, ..)| *c == code)
            .map(|(c, ..)| *c)
    };
    storage()
        .and_then(|s| s.get_item(STORED).ok().flatten())
        .and_then(|code| known(&code))
        .or_else(|| {
            let preferred = web_sys::window()?.navigator().language()?;
            known(preferred.split('-').next()?)
        })
        .unwrap_or("en")
}

fn with_current<T>(f: impl FnOnce(&(&'static str, HashMap<&'static str, &'static str>)) -> T) -> T {
    CURRENT.with(|cell| {
        let current = cell.get_or_init(|| {
            let code = detect();
            let table = LANGUAGES
                .iter()
                .find(|(c, ..)| *c == code)
                .map(|(.., parts)| parts.iter().flat_map(|part| part.iter().copied()).collect())
                .unwrap_or_default();
            (code, table)
        });
        f(current)
    })
}

/// The code of the page's language: `en`, `ru`.
pub fn code() -> &'static str {
    with_current(|(code, _)| *code)
}

/// The text in the page's language.
pub fn tr(english: &'static str) -> &'static str {
    with_current(|(_, table)| table.get(english).copied().unwrap_or(english))
}

/// The translation of a sentence that arrives from the server, when the
/// table has it; the sentence as it came when not. For the few plain
/// sentences the server says itself (a refusal, a probe's result).
pub fn tr_dyn(text: &str) -> String {
    with_current(|(_, table)| {
        table
            .get(text)
            .map_or_else(|| text.to_string(), |t| (*t).to_string())
    })
}

/// The text in the page's language, with each `{name}` replaced.
pub fn tf(english: &'static str, parts: &[(&str, String)]) -> String {
    let mut out = tr(english).to_string();
    for (name, value) in parts {
        out = out.replace(&format!("{{{name}}}"), value);
    }
    out
}

/// A count and the noun that goes with it, in the page's language. The key
/// is the English singular and plural joined by `|` (`"{n} record|{n} records"`);
/// a translation holds as many forms, also joined by `|`, as its language has
/// (Russian: one, few, many: `"{n} запись|{n} записи|{n} записей"`).
pub fn tn(forms: &'static str, n: u64) -> String {
    let number = n.to_string();
    let english: Vec<&str> = forms.split('|').collect();
    let chosen = match with_current(|(_, table)| table.get(forms).copied()) {
        Some(translated) => {
            let own: Vec<&str> = translated.split('|').collect();
            let at = if code() == "ru" || code() == "uk" {
                // 1, 21, 31… one; 2–4, 22–24… few; the rest many.
                match (n % 10, n % 100) {
                    (1, r) if r != 11 => 0,
                    (2..=4, r) if !(12..=14).contains(&r) => 1,
                    _ => 2,
                }
            } else {
                usize::from(n != 1)
            };
            own.get(at).or(own.last()).copied().unwrap_or(forms)
        }
        None => english
            .get(usize::from(n != 1))
            .or(english.first())
            .copied()
            .unwrap_or(forms),
    };
    chosen.replace("{n}", &number)
}

/// Stores the choice and reloads the page in it.
pub fn choose(code: &str) {
    if let Some(storage) = storage() {
        let _ = storage.set_item(STORED, code);
    }
    if let Some(window) = web_sys::window() {
        let _ = window.location().reload();
    }
}
