//! Secret redaction. Runs before anything is written to disk or sent to a
//! model (docs/DESIGN.md §2.3).
//!
//! Every rule scans the original text and proposes byte spans. A span is
//! accepted only if it does not overlap one accepted earlier, so rules run in
//! priority order and can never nest placeholders inside each other.
//! Placeholders already present in the input are protected the same way.
//!
//! The rule set and its false-positive guards follow the table in
//! docs/engram.md §4. `std` has no regular expressions, so each rule is a
//! small hand-written scanner.
//!
//! The seed-phrase rule uses the BIP-39 English word list, embedded as data
//! from `src/data/bip39-english.txt` (the published standard list).

use std::sync::OnceLock;

/// Replaces secrets with `[SECRET:<rule>]`.
pub fn redact(text: &str) -> String {
    apply(text, &scan(text), 0, text.len())
}

/// The part `from..to` of `text`, redacted. The rules also see `margin` bytes
/// on either side, so a secret that the edge of the part would split is still
/// recognised, and goes as a whole.
pub fn redact_part(text: &str, from: usize, to: usize, margin: usize) -> String {
    let to = text.floor_char_boundary(to.min(text.len()));
    let from = text.floor_char_boundary(from.min(to));
    let start = text.floor_char_boundary(from.saturating_sub(margin));
    let end = text.ceil_char_boundary(to.saturating_add(margin).min(text.len()));
    let window = &text[start..end];
    apply(window, &scan(window), from - start, to - start)
}

/// The accepted spans of `text`, in order of position.
fn scan(text: &str) -> Vec<Hit> {
    let mut scan = Scan {
        text,
        b: text.as_bytes(),
        hits: Vec::new(),
    };
    scan.placeholders();
    scan.seed_phrases();
    scan.private_keys();
    scan.provider_keys();
    scan.url_credentials();
    scan.auth_headers();
    scan.cli_passwords();
    scan.cli_secrets();
    scan.sshpass();
    scan.sshpass_environment();
    scan.mysql_passwords();
    scan.curl_basic_auth();
    scan.cookies();
    scan.powershell();
    scan.xml_secrets();
    scan.assigned_secrets();
    scan.password_prose();
    scan.bare_passwords();
    scan.hits.sort_by_key(|h| h.start);
    scan.hits
}

/// Writes `text[from..to]` with every hit that reaches into it replaced.
fn apply(text: &str, hits: &[Hit], from: usize, to: usize) -> String {
    let mut out = String::with_capacity(to - from);
    let mut at = from;
    for hit in hits {
        if hit.end <= from || hit.start >= to {
            continue;
        }
        let start = hit.start.max(from);
        out.push_str(&text[at..start]);
        if hit.rule.is_empty() {
            out.push_str(&text[start..hit.end.min(to)]);
        } else {
            out.push_str("[SECRET:");
            out.push_str(hit.rule);
            out.push(']');
        }
        at = hit.end.min(to);
    }
    out.push_str(&text[at..to]);
    out
}

struct Hit {
    start: usize,
    end: usize,
    /// Empty for a protected span that is copied through unchanged.
    rule: &'static str,
}

struct Scan<'a> {
    text: &'a str,
    b: &'a [u8],
    hits: Vec<Hit>,
}

/// Values that follow a secret-looking key but are words about a secret, not
/// a secret. English and Russian.
const NOT_SECRET: &[&str] = &[
    "required",
    "optional",
    "needed",
    "missing",
    "empty",
    "invalid",
    "incorrect",
    "correct",
    "wrong",
    "hashed",
    "rotated",
    "expired",
    "changed",
    "reset",
    "stored",
    "encrypted",
    "redacted",
    "masked",
    "hidden",
    "visible",
    "provided",
    "generated",
    "entered",
    "unknown",
    "different",
    "undefined",
    "null",
    "none",
    "true",
    "false",
    "string",
    "str",
    "number",
    "boolean",
    "bool",
    "bytes",
    "password",
    "secret",
    "token",
    "changeme",
    "placeholder",
    "example",
    "your_password",
    "your-password",
    "нужен",
    "нужна",
    "сброшен",
    "неверный",
    "неправильный",
    "изменён",
    "изменен",
    "обязателен",
    "пустой",
    "хранится",
    "зашифрован",
    "истёк",
    "истек",
    "скрыт",
];

/// Key names that contain a secret word but hold counts, names or locations.
const BENIGN_KEY_PARTS: &[&str] = &["tokens", "tokeniz"];
const BENIGN_KEY_SUFFIXES: &[&str] = &[
    "_count", "_limit", "_type", "_name", "_path", "_file", "_url", "_uri", "_dir", "_len",
    "_length", "_ttl", "_expiry", "_expires", "_id", "-count", "-limit", "-type", "-name",
];

/// Labels of two words, as a person writes them in a note (`API Key: …`,
/// `Secret Key = …`). The single-word rule stops at the space.
const SPACED_KEY_WORDS: &[&str] = &[
    "api key",
    "api token",
    "access key",
    "access token",
    "auth key",
    "auth token",
    "secret key",
    "private key",
    "client secret",
];

const KEY_WORDS: &[&str] = &[
    "api_key",
    "apikey",
    "api-key",
    "secret",
    "token",
    "password",
    "passwd",
    "credential",
    "bearer",
    "mnemonic",
    "passphrase",
    "private_key",
    "access_key",
    "auth_key",
    // Azure connection strings.
    "accountkey",
    "sharedaccesskey",
];

/// Names that hold a secret only as the whole last part of a key (`DB_PASS`,
/// `Pwd`, `smtpPass`), and only with a value that looks made up.
const WEAK_KEY_WORDS: &[&str] = &["pass", "pwd"];

/// Flags whose following word is a key or a token.
const SECRET_FLAGS: &[&str] = &[
    "--token",
    "--api-key",
    "--apikey",
    "--api_key",
    "--auth-token",
    "--access-token",
    "--client-secret",
    "--secret-key",
];

/// How far past a command's name, or a header's, its secret is looked for.
/// Bounded, so that a long line costs no more than its length.
const LINE_REACH: usize = 4096;
/// How far a password is followed past a `;`, `,` or `)` inside it.
const WORD_REACH: usize = 256;
/// The longest `Cookie:` header read: more than a server takes.
const COOKIE_REACH: usize = 32 * 1024;

/// PowerShell parameters whose value is a secret. `true`: a token, told from
/// a word about one by its length and a digit.
const PS_PARAMETERS: &[(&str, bool)] = &[
    ("-password", false),
    ("-apikey", false),
    ("-clientsecret", false),
    ("-token", true),
    ("-accesstoken", true),
];

/// The verbs of cmdlets that hand a secret on: `Read-Host` is not a password.
const PS_VERBS: &[&str] = &[
    "convertto-",
    "convertfrom-",
    "read-",
    "get-",
    "new-",
    "unprotect-",
    "invoke-",
    "import-",
];

const BIP39_ENGLISH: &str = include_str!("data/bip39-english.txt");
/// A wallet seed phrase has at least this many words.
const SEED_MIN_WORDS: usize = 12;
/// Longest run of punctuation, digits and spaces allowed between two words
/// (covers numbered lists such as `1. abandon 2. ability`).
const SEED_MAX_GAP: usize = 8;

/// The word list, sorted, one word per line in the source file.
fn bip39() -> &'static [&'static str] {
    static WORDS: OnceLock<Vec<&'static str>> = OnceLock::new();
    WORDS.get_or_init(|| BIP39_ENGLISH.lines().collect())
}

fn is_seed_word(word: &[u8]) -> bool {
    if !(3..=8).contains(&word.len()) {
        return false;
    }
    let mut lower = [0u8; 8];
    for (to, from) in lower.iter_mut().zip(word) {
        *to = from.to_ascii_lowercase();
    }
    let lower = &lower[..word.len()];
    bip39()
        .binary_search_by(|w| w.as_bytes().cmp(lower))
        .is_ok()
}

/// An Ollama key: 32 hex digits, a dot, and a base64 tail.
fn ollama_key_len(b: &[u8]) -> Option<usize> {
    if b.len() < 54 || !b[..32].iter().all(u8::is_ascii_hexdigit) || b[32] != b'.' {
        return None;
    }
    let tail = b[33..]
        .iter()
        .take_while(|&&c| {
            c.is_ascii_alphanumeric() || matches!(c, b'+' | b'/' | b'_' | b'-' | b'=')
        })
        .count();
    (tail >= 20).then_some(33 + tail)
}

/// `<8-10 digits>:<35 token bytes>`, the shape of a Telegram bot token.
fn telegram_token_len(b: &[u8]) -> Option<usize> {
    let digits = b.iter().take_while(|c| c.is_ascii_digit()).count();
    if !(8..=10).contains(&digits) || b.get(digits) != Some(&b':') {
        return None;
    }
    let tail = b[digits + 1..]
        .iter()
        .take_while(|&&c| is_token_byte(c))
        .count();
    (tail == 35).then_some(digits + 1 + tail)
}

/// A Discord bot token: `[MNO]` and 23-27 letters or digits, a dot, 6-7
/// token bytes, a dot, 27-40 token bytes.
fn discord_token_len(b: &[u8]) -> Option<usize> {
    if !matches!(b.first(), Some(b'M' | b'N' | b'O')) {
        return None;
    }
    let one = b.iter().take_while(|c| c.is_ascii_alphanumeric()).count();
    if !(24..=28).contains(&one) || b.get(one) != Some(&b'.') {
        return None;
    }
    let two = b[one + 1..]
        .iter()
        .take_while(|&&c| is_token_byte(c))
        .count();
    let at = one + 1 + two;
    if !(6..=7).contains(&two) || b.get(at) != Some(&b'.') {
        return None;
    }
    let three = b[at + 1..]
        .iter()
        .take_while(|&&c| is_token_byte(c))
        .count();
    (27..=40).contains(&three).then_some(at + 1 + three)
}

fn is_token_byte(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c == b'-'
}

fn is_key_byte(c: u8) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b'.')
}

fn find(b: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if from >= b.len() || needle.is_empty() {
        return None;
    }
    b[from..]
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|p| p + from)
}

/// ASCII case-insensitive search. `needle` must be lowercase.
fn find_ci(b: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if from >= b.len() || needle.is_empty() {
        return None;
    }
    b[from..]
        .windows(needle.len())
        .position(|w| w.eq_ignore_ascii_case(needle))
        .map(|p| p + from)
}

fn starts_ci(b: &[u8], at: usize, needle: &[u8]) -> bool {
    b.get(at..at + needle.len())
        .is_some_and(|w| w.eq_ignore_ascii_case(needle))
}

fn skip_blanks(b: &[u8], mut at: usize) -> usize {
    while matches!(b.get(at), Some(b' ' | b'\t')) {
        at += 1;
    }
    at
}

/// Past the `\` of a quote written `\"`, as JSON inside a string writes it.
fn past_escape(b: &[u8], at: usize) -> usize {
    let escaped = b.get(at) == Some(&b'\\') && matches!(b.get(at + 1), Some(b'"' | b'\''));
    at + usize::from(escaped)
}

/// A value starting at `at`: quoted (the quotes must match and close on the
/// same line) or a bare run. Returns `(start, end, quoted)` of the inside.
fn value_at(b: &[u8], at: usize) -> Option<(usize, usize, bool)> {
    let first = *b.get(at)?;
    if matches!(first, b'"' | b'\'' | b'`') {
        // A quote written `\"` (JSON inside a string) closes at the next `\"`;
        // a plain one at the next quote that is not escaped.
        let escaped = at > 0 && b[at - 1] == b'\\';
        let mut end = at + 1;
        let mut fallback = None;
        let mut slashes = 0usize;
        while let Some(&c) = b.get(end) {
            if c == b'\n' {
                break;
            }
            if c == first {
                match (escaped, slashes) {
                    (true, 1) => return Some((at + 1, end - 1, true)),
                    (true, 0) => return Some((at + 1, end, true)),
                    (false, n) if n % 2 == 0 => return Some((at + 1, end, true)),
                    _ => {
                        fallback.get_or_insert(end);
                    }
                }
            }
            slashes = if c == b'\\' { slashes + 1 } else { 0 };
            end += 1;
        }
        // A Windows path can end in a backslash: the first quote, then. A
        // quote that is never closed (a line cut short) hides no value: what
        // follows it is read as a bare one.
        return match fallback {
            Some(end) => Some((at + 1, end, true)),
            None => bare_value(b, at + 1),
        };
    }
    bare_value(b, at)
}

/// The unquoted value at `at`: up to a blank or a mark that ends it.
fn bare_value(b: &[u8], at: usize) -> Option<(usize, usize, bool)> {
    let mut end = at;
    while let Some(&c) = b.get(end) {
        if c.is_ascii_whitespace()
            || matches!(c, b',' | b';' | b')' | b'}' | b']' | b'"' | b'\'' | b'`')
        {
            break;
        }
        end += 1;
    }
    (end > at).then_some((at, end, false))
}

/// An unquoted value ends at `;`, `,` or `)`, but a password may hold them.
/// When more follows straight on, the value is the whole word, up to the next
/// `name=value` or what reads as code.
fn whole_word(b: &[u8], end: usize) -> usize {
    if !matches!(b.get(end), Some(b';' | b',' | b')')) {
        return end;
    }
    let limit = b.len().min(end + WORD_REACH);
    let mut at = end;
    while at < limit {
        let c = b[at];
        if c.is_ascii_whitespace() || matches!(c, b'"' | b'\'' | b'`') {
            break;
        }
        if matches!(c, b';' | b',' | b')') {
            // `).then`, `){`, `)>`, `)->`: the code around the value.
            let code = matches!(b.get(at + 1), Some(b'.' | b'{' | b'<' | b'>'))
                || b[at + 1..].starts_with(b"->");
            if code || names_a_key(b, at) {
                break;
            }
        }
        at += 1;
    }
    // The limit may have fallen inside a character.
    while b.get(at).is_some_and(|c| c & 0xC0 == 0x80) {
        at += 1;
    }
    while at > end
        && matches!(
            b[at - 1],
            b';' | b',' | b')' | b'.' | b':' | b'!' | b'?' | b']' | b'}' | b'&' | b'|' | b'\\'
        )
    {
        at -= 1;
    }
    at
}

/// Whether the separator at `at` is followed by the next key: `name=`,
/// `name: `, or a connection string's `User Id=`.
fn names_a_key(b: &[u8], at: usize) -> bool {
    let spaced = b[at] == b';';
    let mut i = at + 1;
    if !b
        .get(i)
        .is_some_and(|c| c.is_ascii_alphabetic() || *c == b'_')
    {
        return false;
    }
    while i < at + 40
        && b.get(i)
            .is_some_and(|&c| is_key_byte(c) || (spaced && c == b' '))
    {
        i += 1;
    }
    match b.get(i) {
        Some(b'=') => true,
        Some(b':') => b
            .get(i + 1)
            .is_none_or(|c| c.is_ascii_whitespace() || matches!(c, b'"' | b'\'')),
        _ => false,
    }
}

/// `a.b.c`, each part a name: a member of something, not a password.
fn is_member_path(value: &str) -> bool {
    value.contains('.')
        && value.split('.').all(|part| {
            part.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
                && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        })
}

/// What a weak key name (`pass`, `pwd`) or a value on a line of its own must
/// look like to be taken for a secret.
fn looks_secret(value: &str) -> bool {
    looks_generated(value) && !value.contains("::") && !is_member_path(value)
}

/// A value written out, not a variable or a `<placeholder>`: what a flag that
/// takes only a password is given.
fn is_literal(value: &str) -> bool {
    !value.is_empty() && !value.starts_with(['$', '<', '{', '%', '['])
}

/// How far after the word "password" its value is looked for.
const PROSE_REACH: usize = 80;

/// Letters together with digits or symbols, eight or more: a password
/// someone made up or a generator produced, not a word of the sentence.
fn looks_generated(value: &str) -> bool {
    value.chars().count() >= 8
        && value.chars().any(char::is_alphabetic)
        && value.chars().any(|c| {
            c.is_ascii_digit() || (c.is_ascii_punctuation() && !matches!(c, '-' | '_' | '.' | '/'))
        })
}

fn is_plain_word(value: &str) -> bool {
    !value.is_empty()
        && value
            .chars()
            .all(|c| c.is_alphabetic() || matches!(c, '_' | '-' | '.'))
}

fn is_placeholder_like(value: &str) -> bool {
    let lower = value.to_lowercase();
    value.starts_with(['$', '<', '{', '[', '%'])
        || value.starts_with("--")
        || value
            .chars()
            .all(|c| matches!(c, '*' | 'x' | 'X' | '.' | '-'))
        || value.chars().all(|c| c.is_ascii_digit())
        || NOT_SECRET.contains(&lower.trim_end_matches(['.', ',', '!', '?']))
}

/// `&name`, or the rest of `"KEY=" + value`: code, not the value of a key.
fn is_reference(value: &str) -> bool {
    value.trim_start().starts_with('+')
        || value.strip_prefix('&').is_some_and(|rest| {
            rest.chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '_' | '.'))
        })
}

/// `name@host.tld`, all of it lower case past the `@`: an address, which the
/// field of a user may well hold.
fn is_email(value: &str) -> bool {
    let Some((name, host)) = value.split_once('@') else {
        return false;
    };
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '+' | '-');
    let label = |l: &str| {
        !l.is_empty()
            && l.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    };
    !name.is_empty()
        && name.chars().all(plain)
        && host.split('.').all(label)
        && host
            .rsplit_once('.')
            .is_some_and(|(_, top)| top.len() >= 2 && top.chars().all(|c| c.is_ascii_lowercase()))
}

/// The name of a PowerShell cmdlet, in any case.
fn is_cmdlet(value: &str) -> bool {
    PS_VERBS.iter().any(|verb| {
        value
            .get(..verb.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(verb))
            && value.len() > verb.len()
            && value[verb.len()..].chars().all(|c| c.is_ascii_alphabetic())
    })
}

/// How often letters turn to digits and back: `TestBase64Decode` 2,
/// `Xk9mQ2vLp7z` 6. More than [`MADE_UP`] is no name a person gives.
fn turns(value: &str) -> usize {
    value
        .as_bytes()
        .windows(2)
        .filter(|w| {
            (w[0].is_ascii_alphabetic() && w[1].is_ascii_digit())
                || (w[0].is_ascii_digit() && w[1].is_ascii_alphabetic())
        })
        .count()
}

const MADE_UP: usize = 3;

/// An unquoted value that is an expression or a type, not a literal. What
/// stands before the bracket of a call is a name: a password with a bracket
/// after it is not.
fn looks_like_code(value: &str) -> bool {
    value
        .find(['(', '[', '<', '{'])
        .is_some_and(|at| at < 8 || turns(&value[..at]) <= MADE_UP)
        || ["process.", "os.", "env.", "std::", "self.", "this."]
            .iter()
            .any(|p| value.starts_with(p))
}

/// A path or URL is a location, not a secret, unless it carries one in its
/// query string.
fn is_location(value: &str) -> bool {
    let b = value.as_bytes();
    let drive =
        b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/');
    let looks = value.starts_with(['/', '~'])
        || value.starts_with("./")
        || value.starts_with("../")
        || drive
        || value.contains("://");
    if !looks {
        return false;
    }
    let lower = value.to_ascii_lowercase();
    !["token=", "key=", "secret=", "password="]
        .iter()
        .any(|q| lower.contains(q))
}

impl Scan<'_> {
    fn add(&mut self, start: usize, end: usize, rule: &'static str) -> bool {
        // A span off a character boundary would panic later: widen it.
        let start = self.text.floor_char_boundary(start.min(self.text.len()));
        let mut end = self.text.ceil_char_boundary(end.min(self.text.len()));
        // Running into what an earlier rule took: what is before it still
        // goes, if it is long enough to have been a secret.
        if let Some(next) = self
            .hits
            .iter()
            .filter(|h| start < h.start && h.start < end)
            .map(|h| h.start)
            .min()
        {
            if next - start < 6 {
                return false;
            }
            end = next;
        }
        // A rule that found more of the same value takes the place of the one
        // that stopped inside it.
        self.hits
            .retain(|h| h.rule.is_empty() || h.start != start || h.end >= end);
        if start >= end || self.taken(start, end) {
            return false;
        }
        self.hits.push(Hit { start, end, rule });
        true
    }

    /// Where the value from `start` ends, given where its bare run does: with
    /// the marks inside it if the whole word can be a secret, else before the
    /// first of them, else nowhere. What follows a value may not be part of
    /// it, and must not make it pass for a location or code.
    fn secret_end(
        &self,
        start: usize,
        run: usize,
        quoted: bool,
        secret: impl Fn(&str, usize) -> bool,
    ) -> Option<usize> {
        let whole = if quoted { run } else { whole_word(self.b, run) };
        [whole, run]
            .into_iter()
            .find(|&end| secret(self.str(start, end), end))
    }

    fn taken(&self, start: usize, end: usize) -> bool {
        self.hits.iter().any(|h| start < h.end && h.start < end)
    }

    fn str(&self, start: usize, end: usize) -> &str {
        // A rule that works byte by byte can stop inside a character: the
        // whole character then, never nothing, which would pass for a
        // placeholder and leave the secret where it is.
        let start = self.text.floor_char_boundary(start.min(self.text.len()));
        let end = self.text.ceil_char_boundary(end.min(self.text.len()));
        self.text.get(start..end).unwrap_or("")
    }

    /// Keeps `[SECRET:…]` and `[REDACTED]` already in the input intact.
    fn placeholders(&mut self) {
        let mut from = 0;
        while let Some(p) = find(self.b, b"[SECRET:", from) {
            from = p + 8;
            if let Some(close) = self.b[from..].iter().take(60).position(|&c| c == b']') {
                self.add(p, from + close + 1, "");
            }
        }
        let mut from = 0;
        while let Some(p) = find(self.b, b"[REDACTED]", from) {
            from = p + 10;
            self.add(p, from, "");
        }
    }

    /// Twelve or more BIP-39 words in a row. Ordinary prose never gets that
    /// far: the list has no "the", "a", "is", "to", "of" or "and".
    fn seed_phrases(&mut self) {
        let b = self.b;
        let (mut start, mut end, mut count) = (0, 0, 0);
        let mut i = 0;
        while i < b.len() {
            if !b[i].is_ascii_alphabetic() {
                i += 1;
                continue;
            }
            let word_start = i;
            while i < b.len() && b[i].is_ascii_alphabetic() {
                i += 1;
            }
            // Part of a longer non-ASCII word, not a word of its own.
            let glued = (word_start > 0 && b[word_start - 1] >= 0x80)
                || b.get(i).is_some_and(|&c| c >= 0x80);
            let is_word = !glued && is_seed_word(&b[word_start..i]);
            let continues = count > 0 && {
                let gap = &b[end..word_start];
                gap.len() <= SEED_MAX_GAP
                    && gap.iter().all(|c| c.is_ascii() && !c.is_ascii_alphabetic())
            };
            if is_word && continues {
                count += 1;
                end = i;
                continue;
            }
            if count >= SEED_MIN_WORDS {
                self.add(start, end, "seed-phrase");
            }
            (start, end, count) = if is_word {
                (word_start, i, 1)
            } else {
                (0, 0, 0)
            };
        }
        if count >= SEED_MIN_WORDS {
            self.add(start, end, "seed-phrase");
        }
    }

    fn private_keys(&mut self) {
        let mut from = 0;
        while let Some(begin) = find(self.b, b"-----BEGIN ", from) {
            from = begin + 11;
            let header_end = (from + 60).min(self.b.len());
            // `RSA PRIVATE KEY-----`, and PGP's `PRIVATE KEY BLOCK-----`.
            if find(&self.b[..header_end], b"PRIVATE KEY", from).is_none() {
                continue;
            }
            // A block cut off by truncation is redacted to the end.
            let end = find(self.b, b"-----END ", from)
                .and_then(|e| find(self.b, b"-----", e + 9))
                .map_or(self.b.len(), |e| e + 5);
            self.add(begin, end, "private-key-block");
            from = end;
        }
        // A block whose head was cut off before redaction: the body and its
        // end line stay recognisable by the end line, so all before it goes.
        if let Some(end_at) = find(self.b, b"-----END ", 0) {
            let header_end = (end_at + 70).min(self.b.len());
            let is_key = find(&self.b[..header_end], b"PRIVATE KEY", end_at).is_some();
            let has_begin = find(&self.b[..end_at], b"-----BEGIN ", 0).is_some();
            if is_key && !has_begin {
                let end = find(self.b, b"-----", end_at + 9).map_or(self.b.len(), |e| e + 5);
                self.add(0, end, "private-key-block");
            }
        }
    }

    fn provider_keys(&mut self) {
        // (prefix, rule, minimum length after the prefix). Order matters:
        // longer prefixes first.
        const PREFIXES: &[(&str, &str, usize)] = &[
            // This program's own pairing string: the key of a whole space.
            ("quipu-pair-", "quipu-pairing", 64),
            ("sk-ant-", "anthropic-key", 20),
            ("sk-or-", "openrouter-key", 20),
            ("sk-proj-", "openai-key", 20),
            ("sk-", "openai-key", 32),
            ("github_pat_", "github-token", 40),
            ("ghp_", "github-token", 30),
            ("gho_", "github-token", 30),
            ("ghu_", "github-token", 30),
            ("ghs_", "github-token", 30),
            ("ghr_", "github-token", 30),
            ("xoxb-", "slack-token", 10),
            ("xoxp-", "slack-token", 10),
            ("xoxa-", "slack-token", 10),
            ("xoxr-", "slack-token", 10),
            ("xoxs-", "slack-token", 10),
            ("AIza", "google-api-key", 35),
            ("sk_live_", "stripe-key", 16),
            ("sk_test_", "stripe-key", 16),
            ("rk_live_", "stripe-key", 16),
            ("rk_test_", "stripe-key", 16),
            ("npm_", "npm-token", 36),
            ("xai-", "xai-key", 40),
            ("AGE-SECRET-KEY-1", "age-secret-key", 40),
            ("GOCSPX-", "google-oauth-secret", 20),
            ("glpat-", "gitlab-token", 20),
            ("hf_", "huggingface-token", 30),
            ("ya29.", "google-oauth-token", 30),
            // Gaps named by Hindsight's public list (memory_defense.py).
            ("pplx-", "perplexity-key", 40),
            ("r8_", "replicate-token", 30),
            ("dop_v1_", "digitalocean-token", 60),
            ("doo_v1_", "digitalocean-token", 60),
            ("dor_v1_", "digitalocean-token", 60),
            ("dapi", "databricks-token", 32),
            ("pypi-", "pypi-token", 50),
            ("shpat_", "shopify-token", 32),
            ("shpss_", "shopify-token", 32),
            ("shpca_", "shopify-token", 32),
            ("shppa_", "shopify-token", 32),
            ("sq0atp-", "square-token", 22),
            ("sq0csp-", "square-token", 40),
            ("SG.", "sendgrid-key", 60),
            ("key-", "mailgun-key", 32),
            ("SK", "twilio-key", 32),
        ];
        let b = self.b;
        let mut i = 0;
        while i < b.len() {
            let boundary = i == 0 || !is_token_byte(b[i - 1]);
            if boundary && let Some(len) = ollama_key_len(&b[i..]) {
                self.add(i, i + len, "ollama-key");
                i += len;
                continue;
            }
            // A Telegram bot token, also inside `…/bot<token>/…`.
            if (boundary || b[..i].ends_with(b"bot"))
                && let Some(len) = telegram_token_len(&b[i..])
            {
                self.add(i, i + len, "telegram-token");
                i += len;
                continue;
            }
            if boundary && let Some(len) = discord_token_len(&b[i..]) {
                self.add(i, i + len, "discord-token");
                i += len;
                continue;
            }
            if !boundary
                || !matches!(
                    b[i],
                    b's' | b'g'
                        | b'x'
                        | b'A'
                        | b'r'
                        | b'n'
                        | b'e'
                        | b'q'
                        | b'h'
                        | b'y'
                        | b'B'
                        | b'p'
                        | b'd'
                        | b'S'
                        | b'k'
                        | b'G'
                )
            {
                i += 1;
                continue;
            }
            let rest = &b[i..];
            // `Bearer <token>` without `Authorization:` before it.
            let after_header = b[i.saturating_sub(20)..i]
                .to_ascii_lowercase()
                .trim_ascii_end()
                .ends_with(b"authorization:");
            if !after_header && let Some(token) = rest.strip_prefix(b"Bearer ") {
                let run = token
                    .iter()
                    .take_while(|&&c| is_token_byte(c) || c == b'.')
                    .count();
                if run >= 20 {
                    self.add(i + 7, i + 7 + run, "bearer-token");
                    i += 7 + run;
                    continue;
                }
            }
            if let Some(path) = rest.strip_prefix(b"hooks.slack.com/services/") {
                let run = path
                    .iter()
                    .take_while(|&&c| is_token_byte(c) || c == b'/')
                    .count();
                if run >= 20 {
                    self.add(i, i + 25 + run, "slack-webhook");
                    i += 25 + run;
                    continue;
                }
            }
            let mut end = None;
            for &(prefix, rule, min) in PREFIXES {
                if !rest.starts_with(prefix.as_bytes()) {
                    continue;
                }
                let body = &rest[prefix.len()..];
                // A SendGrid key is two parts joined by a dot.
                let run = body
                    .iter()
                    .take_while(|&&c| is_token_byte(c) || (prefix == "SG." && c == b'.'))
                    .count();
                let token = &body[..run];
                let plausible = match prefix {
                    // Also common word beginnings ("sk-learn", "key-value"):
                    // ask for a digit.
                    "sk-" | "key-" | "dapi" => token.iter().any(u8::is_ascii_digit),
                    // A Twilio key is exactly 32 lower-case hex digits.
                    "SK" => {
                        run == 32
                            && token
                                .iter()
                                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(c))
                    }
                    _ => true,
                };
                if run >= min && plausible {
                    end = Some((i + prefix.len() + run, rule));
                }
                break;
            }
            if end.is_none() && (rest.starts_with(b"AKIA") || rest.starts_with(b"ASIA")) {
                let run = rest[4..]
                    .iter()
                    .take_while(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
                    .count();
                let closed = rest.get(20).is_none_or(|c| !c.is_ascii_alphanumeric());
                if run == 16 && closed {
                    end = Some((i + 20, "aws-access-key"));
                }
            }
            if end.is_none() && rest.starts_with(b"eyJ") {
                end = jwt_end(rest).map(|len| (i + len, "jwt"));
            }
            match end {
                Some((end, rule)) => {
                    self.add(i, end, rule);
                    i = end;
                }
                None => i += 1,
            }
        }
    }

    /// `scheme://user:password@host` keeps the scheme and the user.
    fn url_credentials(&mut self) {
        let b = self.b;
        let mut from = 0;
        while let Some(p) = find(b, b"://", from) {
            from = p + 3;
            let limit = (from + 300).min(b.len());
            let seg_end = b[from..limit]
                .iter()
                .position(|&c| {
                    c == b'/'
                        || c.is_ascii_whitespace()
                        || matches!(c, b'"' | b'\'' | b'<' | b'>' | b'`')
                })
                .map_or(limit, |x| from + x);
            let seg = &b[from..seg_end];
            let Some(at) = seg.iter().rposition(|&c| c == b'@') else {
                continue;
            };
            let Some(colon) = seg[..at].iter().position(|&c| c == b':') else {
                continue;
            };
            let (start, end) = (from + colon + 1, from + at);
            let pass = self.str(start, end);
            if !pass.is_empty() && !is_placeholder_like(pass) {
                self.add(start, end, "url-credentials");
            }
        }
    }

    /// `Authorization: Bearer|Basic|Token <value>`.
    fn auth_headers(&mut self) {
        let b = self.b;
        let mut from = 0;
        while let Some(p) = find_ci(b, b"authorization", from) {
            from = p + 13;
            let mut at = from;
            if matches!(b.get(at), Some(b'"' | b'\'')) {
                at += 1;
            }
            at = skip_blanks(b, at);
            if !matches!(b.get(at), Some(b':' | b'=')) {
                continue;
            }
            at = skip_blanks(b, at + 1);
            if matches!(b.get(at), Some(b'"' | b'\'')) {
                at += 1;
            }
            let Some(scheme) = [&b"bearer "[..], b"basic ", b"token "]
                .into_iter()
                .find(|s| starts_ci(b, at, s))
            else {
                continue;
            };
            let start = skip_blanks(b, at + scheme.len());
            let run = b[start..]
                .iter()
                .take_while(|&&c| {
                    !c.is_ascii_whitespace() && !matches!(c, b'"' | b'\'' | b',' | b'`')
                })
                .count();
            if run >= 12 && !is_placeholder_like(self.str(start, start + run)) {
                self.add(start, start + run, "auth-header");
            }
        }
    }

    /// `--password value` and `-p'value'`. The `=` form is an assignment and
    /// is handled by `assigned_secrets`. The short form needs quotes, so
    /// `docker run -p 8080:8080` survives.
    fn cli_passwords(&mut self) {
        let b = self.b;
        let mut from = 0;
        while let Some(p) = find_ci(b, b"--password", from) {
            from = p + 10;
            if !matches!(b.get(from), Some(b' ' | b'\t')) {
                continue;
            }
            let at = past_escape(b, skip_blanks(b, from));
            if let Some((start, run, quoted)) = value_at(b, at)
                && let Some(end) = self.secret_end(start, run, quoted, |value, _| {
                    value.len() >= 6
                        && (quoted || !value.starts_with('-'))
                        && !is_placeholder_like(value)
                })
            {
                self.add(start, end, "cli-password");
            }
        }
        let mut from = 0;
        while let Some(p) = find(b, b" -p", from) {
            from = p + 3;
            let at = past_escape(b, from);
            if !matches!(b.get(at), Some(b'"' | b'\'')) {
                continue;
            }
            // Only what is closed: `'… -p'` ends a quoted line of its own.
            if let Some((start, end, true)) = value_at(b, at)
                && end - start >= 6
                && !is_placeholder_like(self.str(start, end))
            {
                self.add(start, end, "cli-password");
            }
        }
    }

    /// `--token value` and the like: at least eight characters with a digit,
    /// so that words about a token stay.
    fn cli_secrets(&mut self) {
        let b = self.b;
        for flag in SECRET_FLAGS {
            let mut from = 0;
            while let Some(p) = find_ci(b, flag.as_bytes(), from) {
                from = p + flag.len();
                if !matches!(b.get(from), Some(b' ' | b'\t')) {
                    continue;
                }
                let at = past_escape(b, skip_blanks(b, from));
                let Some((start, run, quoted)) = value_at(b, at) else {
                    continue;
                };
                if let Some(end) = self.secret_end(start, run, quoted, |value, _| {
                    value.len() >= 8
                        && value.bytes().any(|c| c.is_ascii_digit())
                        && !is_placeholder_like(value)
                        && !is_location(value)
                        && (quoted || !(value.starts_with('-') || looks_like_code(value)))
                }) {
                    self.add(start, end, "cli-secret");
                }
            }
        }
    }

    /// `sshpass -p value` and `-pvalue`. Only sshpass's own options are
    /// read: the `-p` of the `ssh` after them is a port.
    fn sshpass(&mut self) {
        let b = self.b;
        let mut from = 0;
        while let Some(p) = find(b, b"sshpass", from) {
            from = p + 7;
            let mut at = from;
            for _ in 0..8 {
                let next = skip_blanks(b, at);
                if next == at || b.get(next) != Some(&b'-') {
                    break;
                }
                let word = b[next..]
                    .iter()
                    .take(LINE_REACH)
                    .take_while(|c| !c.is_ascii_whitespace())
                    .count();
                at = next + word;
                match b.get(next + 1) {
                    Some(b'p') => {
                        let value_from = if word == 2 {
                            skip_blanks(b, at)
                        } else {
                            next + 2
                        };
                        let value_from = past_escape(b, value_from);
                        if let Some((start, run, quoted)) = value_at(b, value_from)
                            && let Some(end) = self.secret_end(start, run, quoted, |value, end| {
                                // In prose, "sshpass -p flag" names the flag.
                                let prose = !quoted
                                    && is_plain_word(value)
                                    && !["ssh", "scp", "sftp", "rsync"]
                                        .iter()
                                        .any(|c| starts_ci(b, skip_blanks(b, end), c.as_bytes()));
                                value.len() >= 4 && is_literal(value) && !prose
                            })
                        {
                            self.add(start, end, "cli-password");
                        }
                        break;
                    }
                    // Options that take a value of their own.
                    Some(b'f' | b'd' | b'P') if word == 2 => {
                        let next = skip_blanks(b, at);
                        at = next
                            + b[next..]
                                .iter()
                                .take(LINE_REACH)
                                .take_while(|c| !c.is_ascii_whitespace())
                                .count();
                    }
                    _ => {}
                }
            }
        }
    }

    /// `SSHPASS=value`, which `sshpass -e` reads: the name ends in no word
    /// that means a secret by itself.
    fn sshpass_environment(&mut self) {
        let b = self.b;
        let mut from = 0;
        while let Some(p) = find(b, b"SSHPASS", from) {
            from = p + 7;
            let mut at = past_escape(b, from);
            at += usize::from(matches!(b.get(at), Some(b'"' | b'\'')));
            at = skip_blanks(b, at);
            let assigned = match b.get(at) {
                Some(b'=') => true,
                Some(b':') => false,
                _ => continue,
            };
            if b.get(at + 1) == Some(&b'=') {
                continue;
            }
            let at = past_escape(b, skip_blanks(b, at + 1));
            let Some((start, run, quoted)) = value_at(b, at) else {
                continue;
            };
            // `SSHPASS: command` in a log is no assignment.
            if let Some(end) = self.secret_end(start, run, quoted, |value, _| {
                value.len() >= 4
                    && is_literal(value)
                    && (assigned || quoted || !is_plain_word(value))
            }) {
                self.add(start, end, "cli-password");
            }
        }
    }

    /// `mysql -pvalue` (and `mariadb`, `mysqldump`, …): the password is glued
    /// to the flag; `-p` alone asks for it.
    fn mysql_passwords(&mut self) {
        let b = self.b;
        for name in [&b"mysql"[..], b"mariadb"] {
            let mut from = 0;
            // In any case: Windows finds `MYSQL.EXE` as well.
            while let Some(p) = find_ci(b, name, from) {
                from = p + name.len();
                if p > 0 && is_token_byte(b[p - 1]) {
                    continue;
                }
                let mut at = from;
                while b
                    .get(at)
                    .is_some_and(|&c| c.is_ascii_alphabetic() || matches!(c, b'-' | b'_'))
                    && at < from + 16
                {
                    at += 1;
                }
                if starts_ci(b, at, b".exe") {
                    at += 4;
                    // `"C:\…\mysql.exe" -u…`
                    at = past_escape(b, at);
                    at += usize::from(matches!(b.get(at), Some(b'"' | b'\'')));
                }
                if !matches!(b.get(at), Some(b' ' | b'\t')) {
                    continue;
                }
                // The words of this one command.
                let limit = b.len().min(at + LINE_REACH);
                let mut login = false;
                // Each `-p`, though the program heeds the last one only.
                let mut found = Vec::new();
                while at < limit {
                    at = skip_blanks(b, at);
                    let Some(&first) = b.get(at) else { break };
                    if matches!(first, b'\n' | b';' | b'|' | b'&') {
                        break;
                    }
                    let mut end = at;
                    let mut quote = None;
                    while end < limit {
                        let c = b[end];
                        match quote {
                            Some(q) if c == q => quote = None,
                            None if matches!(c, b'"' | b'\'') => quote = Some(c),
                            None if c.is_ascii_whitespace() => break,
                            _ if c == b'\n' => break,
                            _ => {}
                        }
                        end += 1;
                    }
                    let word = &b[at..end];
                    login |= [&b"-u"[..], b"--user", b"-h", b"--host"]
                        .iter()
                        .any(|f| word.starts_with(f));
                    if word.len() > 2 && word.starts_with(b"-p") {
                        found.push((at + 2, end));
                    }
                    at = end.max(at + 1);
                }
                for (start, end) in found {
                    self.glued_password(start, end, login);
                }
            }
        }
    }

    /// What is glued to `mysql`'s `-p`, up to `end`.
    fn glued_password(&mut self, mut start: usize, mut end: usize, login: bool) {
        let b = self.b;
        let quote_at = past_escape(b, start);
        if matches!(b.get(quote_at), Some(b'"' | b'\'')) {
            let Some((s, e, _)) = value_at(b, quote_at) else {
                return;
            };
            (start, end) = (s, e);
        } else {
            // Unquoted, it ends where the text around it starts.
            if let Some(quote) = b[start..end]
                .iter()
                .position(|c| matches!(c, b'"' | b'\'' | b'`'))
            {
                end = start + quote;
            }
            while end > start && matches!(b[end - 1], b';' | b')' | b'&' | b'|') {
                end -= 1;
            }
        }
        let value = self.str(start, end);
        // `docker run mysql -p3306:3306` maps a port.
        let mapped = value.trim_end_matches("/tcp").trim_end_matches("/udp");
        let port_map = mapped.contains(':')
            && mapped
                .bytes()
                .all(|c| c.is_ascii_digit() || matches!(c, b':' | b'.'));
        // `find -name mysql -print` is not a password.
        if value.len() >= 4 && is_literal(value) && !port_map && (login || !is_plain_word(value)) {
            self.add(start, end, "cli-password");
        }
    }

    /// `Cookie:` and `Set-Cookie:`: the values of their `name=value` pairs.
    fn cookies(&mut self) {
        let b = self.b;
        let mut from = 0;
        // The next line end, found once for all the headers on a line.
        let mut newline = 0;
        // How far pairs have been read: what follows is not read again.
        let mut done = 0;
        while let Some(p) = find_ci(b, b"cookie", from) {
            from = p + 6;
            let mut at = from;
            if matches!(b.get(at), Some(b'"' | b'\'')) {
                at += 1;
            }
            at = skip_blanks(b, at);
            if b.get(at) != Some(&b':') {
                continue;
            }
            at = skip_blanks(b, at + 1);
            let quote = b
                .get(at)
                .copied()
                .filter(|c| matches!(c, b'"' | b'\'' | b'`'));
            at += usize::from(quote.is_some());
            if newline < at {
                newline = find(b, b"\n", at).unwrap_or(b.len());
            }
            let limit = newline.min(at + COOKIE_REACH);
            let line = quote
                .and_then(|quote| b[at..limit].iter().position(|&c| c == quote))
                .map_or(limit, |x| at + x);
            while at < line {
                at = skip_blanks(b, at);
                let pair_end = b[at..line]
                    .iter()
                    .position(|&c| c == b';')
                    .map_or(line, |x| at + x);
                let name = b[at..pair_end]
                    .iter()
                    .take_while(|&&c| is_key_byte(c))
                    .count();
                if name > 0 && b.get(at + name) == Some(&b'=') {
                    let attribute = [&b"path"[..], b"domain", b"expires", b"max-age", b"samesite"]
                        .iter()
                        .any(|a| b[at..at + name].eq_ignore_ascii_case(a));
                    let mut start = at + name + 1;
                    start += usize::from(matches!(b.get(start), Some(b'"' | b'\'')));
                    // What a cookie's value may not hold (RFC 6265). A `,` and
                    // a backtick are sent all the same: the value is taken
                    // with them, or up to the first if that is no secret.
                    let until = |stops: &[u8]| {
                        let pair = &b[start.min(pair_end)..pair_end];
                        let ends = |c: &u8| c.is_ascii_whitespace() || stops.contains(c);
                        start + pair.iter().position(ends).unwrap_or(pair.len())
                    };
                    let secret = |end: &usize| {
                        let value = self.str(start, *end);
                        let random = value.len() >= 24
                            || (value.len() >= 8 && value.bytes().any(|c| c.is_ascii_digit()));
                        random && !is_placeholder_like(value) && !value.contains('(')
                    };
                    let end = [until(b"\"'\\"), until(b"\"'\\,`")]
                        .into_iter()
                        .find(secret);
                    if let Some(end) = end.filter(|_| !attribute) {
                        self.add(start, end, "cookie");
                    }
                }
                at = pair_end + 1;
                // A header named within a header: from its first `;` on, the
                // pairs are those already read.
                if at < done {
                    break;
                }
            }
            done = done.max(line);
        }
    }

    /// PowerShell: what `ConvertTo-SecureString` is given, and the value of
    /// `-Password`, `-ApiKey`, `-Token` and the like.
    fn powershell(&mut self) {
        const CMDLET: &[u8] = b"convertto-securestring";
        let b = self.b;
        let word = |at: usize| {
            b[at..]
                .iter()
                .take(LINE_REACH)
                .take_while(|&&c| !c.is_ascii_whitespace() && !matches!(c, b':' | b'"' | b'\''))
                .count()
        };
        let mut from = 0;
        while let Some(p) = find_ci(b, CMDLET, from) {
            from = p + CMDLET.len();
            let mut at = skip_blanks(b, from);
            // Past its parameters, to the text it is given.
            for _ in 0..8 {
                if b.get(at) != Some(&b'-') {
                    break;
                }
                let name = &b[at..at + word(at)];
                // These take a value of their own.
                let takes =
                    name.eq_ignore_ascii_case(b"-key") || name.eq_ignore_ascii_case(b"-securekey");
                at += name.len();
                at += usize::from(b.get(at) == Some(&b':'));
                at = skip_blanks(b, at);
                if takes {
                    at = skip_blanks(b, at + word(at));
                }
            }
            let Some((start, end, quoted)) = value_at(b, past_escape(b, at)) else {
                continue;
            };
            let value = self.str(start, end);
            if value.len() >= 4 && is_literal(value) && (quoted || !is_plain_word(value)) {
                self.add(start, end, "cli-password");
            }
        }
        for &(parameter, token) in PS_PARAMETERS {
            let mut from = 0;
            while let Some(p) = find_ci(b, parameter.as_bytes(), from) {
                from = p + parameter.len();
                // A parameter is a word of its own: not `--token`, `x-token`.
                let apart = p == 0 || matches!(b[p - 1], b' ' | b'\t' | b'\n');
                if !apart || !matches!(b.get(from), Some(b' ' | b'\t' | b':')) {
                    continue;
                }
                let mut at = from + usize::from(b.get(from) == Some(&b':'));
                at = past_escape(b, skip_blanks(b, at));
                let Some((start, run, quoted)) = value_at(b, at) else {
                    continue;
                };
                if let Some(end) = self.secret_end(start, run, quoted, |value, _| {
                    let long = if token {
                        value.len() >= 8 && value.bytes().any(|c| c.is_ascii_digit())
                    } else {
                        value.len() >= if quoted { 4 } else { 6 }
                    };
                    long && is_literal(value)
                        && !is_placeholder_like(value)
                        && !is_location(value)
                        && (quoted
                            || !(value.starts_with('-')
                                || is_plain_word(value)
                                || looks_like_code(value)))
                }) {
                    self.add(start, end, "cli-secret");
                }
            }
        }
    }

    /// A word that can only be a made-up password: 12 to 64 ASCII characters
    /// with upper and lower case letters, a digit and two of `!#$%&*^~` (not
    /// all `*`, which is arithmetic in code), and
    /// none of the characters of paths, URLs, mail, code or prose around it.
    /// Catches a password typed bare, as `ssh 10.0.0.1 admin <it>`, which no
    /// keyword names (found 2026-12-20 in a real prompt). Markdown emphasis
    /// at the edges, `&&`, `**` and URL escapes (`%2F`) are not passwords:
    /// over 2.3 million transcript lines these were the false hits, with code
    /// (`2*rowHeight`, `+$Value`). A password with one symbol, as
    /// `2024!Welcome`, is let through: that shape is common in code.
    fn bare_passwords(&mut self) {
        let text = self.text;
        for raw in text.split(char::is_whitespace) {
            // Taken from the slice itself: a space can be one byte or three.
            let start = raw.as_ptr() as usize - text.as_ptr() as usize;
            let word = raw.trim_matches(['*', '_', '#', '!', '~']);
            let offset = raw.find(word).unwrap_or(0);
            let b = word.as_bytes();
            let escaped = b
                .windows(3)
                .any(|w| w[0] == b'%' && w[1].is_ascii_hexdigit() && w[2].is_ascii_hexdigit());
            if !(12..=64).contains(&b.len())
                || !word.is_ascii()
                || escaped
                || word.contains("&&")
                || word.contains("**")
                || word.contains([
                    '/', '\\', '.', ':', '=', '(', ')', '[', ']', '{', '}', '<', '>', '"', '\'',
                    '`', ',', ';', '|', '@',
                ])
                || is_placeholder_like(word)
            {
                continue;
            }
            let symbols: Vec<u8> = b
                .iter()
                .copied()
                .filter(|c| b"!#$%&*^~".contains(c))
                .collect();
            if b.iter().any(u8::is_ascii_uppercase)
                && b.iter().any(u8::is_ascii_lowercase)
                && b.iter().any(u8::is_ascii_digit)
                && symbols.len() >= 2
                && symbols.iter().any(|&c| c != b'*')
            {
                self.add(start + offset, start + offset + word.len(), "bare-password");
            }
        }
    }

    /// `curl -u user:password`. A real user name is required, so
    /// `date -u +%H:%M:%S` survives.
    fn curl_basic_auth(&mut self) {
        let b = self.b;
        let mut line_start = 0;
        while line_start < b.len() {
            let line_end = b[line_start..]
                .iter()
                .position(|&c| c == b'\n')
                .map_or(b.len(), |x| line_start + x);
            let line = &b[..line_end];
            if let Some(curl) = find_ci(line, b"curl", line_start) {
                for flag in [&b" -u "[..], b" --user "] {
                    let Some(p) = find(line, flag, curl) else {
                        continue;
                    };
                    let at = past_escape(line, skip_blanks(line, p + flag.len()));
                    let Some((start, end, _)) = value_at(line, at) else {
                        continue;
                    };
                    let value = &line[start..end];
                    let Some(colon) = value.iter().position(|&c| c == b':') else {
                        continue;
                    };
                    let user_ok = colon > 0
                        && value[0].is_ascii_alphanumeric()
                        && !value[..colon].contains(&b'+');
                    let (ps, pe) = (start + colon + 1, end);
                    if user_ok && pe > ps && !is_placeholder_like(self.str(ps, pe)) {
                        self.add(ps, pe, "cli-basic-auth");
                    }
                }
            }
            line_start = line_end + 1;
        }
    }

    /// `<password>value</password>` and similar; the tags must match.
    fn xml_secrets(&mut self) {
        const TAGS: &[&str] = &[
            "password",
            "passwd",
            "secret",
            "token",
            "apikey",
            "api_key",
            "access_token",
            "client_secret",
        ];
        let b = self.b;
        for tag in TAGS {
            let open = format!("<{tag}>");
            let close = format!("</{tag}>");
            let mut from = 0;
            while let Some(p) = find_ci(b, open.as_bytes(), from) {
                let start = p + open.len();
                from = start;
                let limit = (start + 500).min(b.len());
                let Some(end) = find_ci(&b[..limit], close.as_bytes(), start) else {
                    continue;
                };
                let value = self.str(start, end);
                if !value.trim().is_empty()
                    && !value.contains('<')
                    && !is_placeholder_like(value.trim())
                {
                    self.add(start, end, "xml-secret");
                }
            }
        }
    }

    /// `KEY=value`, `"key": "value"`, `key: value`, `export KEY=value` where
    /// the key name contains a secret word.
    fn assigned_secrets(&mut self) {
        let b = self.b;
        let mut i = 0;
        let mut done_until = 0;
        while i < b.len() {
            let spaced = SPACED_KEY_WORDS
                .iter()
                .find(|w| starts_ci(b, i, w.as_bytes()))
                .filter(|_| i == 0 || !is_key_byte(b[i - 1]));
            let named = spaced.is_some()
                || (matches!(
                    b[i].to_ascii_lowercase(),
                    b'a' | b's' | b't' | b'p' | b'c' | b'b' | b'm'
                ) && KEY_WORDS.iter().any(|w| starts_ci(b, i, w.as_bytes())));
            let weak = !named && self.weak_key_at(i);
            if !named && !weak {
                i += 1;
                continue;
            }
            let mut key_start = i;
            while key_start > 0 && is_key_byte(b[key_start - 1]) {
                key_start -= 1;
            }
            let mut key_end = i + spaced.map_or(0, |w| w.len());
            while key_end < b.len() && is_key_byte(b[key_end]) {
                key_end += 1;
            }
            i = key_end.max(i + 1);
            if key_end <= done_until {
                continue;
            }
            done_until = key_end;
            self.assignment(key_start, key_end, weak);
        }
    }

    /// Whether `pass` or `pwd` stands at `i` as the last part of a key: after
    /// a separator or a change of case, and with nothing of the key after it.
    fn weak_key_at(&self, i: usize) -> bool {
        let b = self.b;
        WEAK_KEY_WORDS.iter().any(|w| {
            starts_ci(b, i, w.as_bytes())
                && !b.get(i + w.len()).is_some_and(|&c| is_key_byte(c))
                && (i == 0
                    || !b[i - 1].is_ascii_alphabetic()
                    || (b[i - 1].is_ascii_lowercase() && b[i].is_ascii_uppercase()))
        })
    }

    fn assignment(&mut self, key_start: usize, key_end: usize, weak: bool) {
        let b = self.b;
        let key = self.str(key_start, key_end).to_ascii_lowercase();
        if BENIGN_KEY_PARTS.iter().any(|p| key.contains(p))
            || BENIGN_KEY_SUFFIXES.iter().any(|s| key.ends_with(s))
        {
            return;
        }
        let mut at = key_end;
        if b.get(at) == Some(&b'\\') && matches!(b.get(at + 1), Some(b'"' | b'\'')) {
            at += 1;
        }
        if matches!(b.get(at), Some(b'"' | b'\'')) {
            at += 1;
        }
        at = skip_blanks(b, at);
        let sep = match b.get(at) {
            Some(&c @ (b':' | b'=')) => c,
            _ => return,
        };
        at += 1;
        match (sep, b.get(at)) {
            (b'=', Some(b'=')) => return, // comparison
            (b':', Some(b'=')) | (b'=', Some(b'>')) => at += 1,
            _ => {}
        }
        // `--token-color: #fff` is a CSS custom property, not an assignment.
        if sep == b':' && key.starts_with("--") {
            return;
        }
        at = skip_blanks(b, at);
        // JSON inside a string: `\"api_key\": \"…\"`.
        if b.get(at) == Some(&b'\\') && matches!(b.get(at + 1), Some(b'"' | b'\'')) {
            at += 1;
        }
        // `password:` with the value on the line below (YAML, pretty JSON).
        let mut below = false;
        if sep == b':'
            && let Some(next) = self.value_below(key_start, at)
        {
            (at, below) = (next, true);
        }
        let Some((start, run, quoted)) = value_at(b, at) else {
            return;
        };
        let secret = |value: &str, _| {
            if value.len() < 8 || is_placeholder_like(value) || is_location(value) {
                return false;
            }
            if quoted {
                // Three or more words in quotes is a sentence.
                if value.split_whitespace().count() >= 3 {
                    return false;
                }
            } else if is_plain_word(value) || looks_like_code(value) || is_cmdlet(value) {
                return false;
            }
            if (weak || (below && !quoted)) && !looks_secret(value) {
                return false;
            }
            // A bare `pass:` is a key only where a key stands, and `PASS:` is
            // a line of a test log.
            !(weak
                && (is_reference(value)
                    || (["user", "login", "mail"].iter().any(|k| key.contains(k))
                        && is_email(value))
                    || (sep == b':' && !quoted && self.is_mark(key_start, value))))
        };
        if let Some(end) = self.secret_end(start, run, quoted, secret) {
            self.add(start, end, "assigned-secret");
        }
    }

    /// Whether a bare `pass` or `pwd` at `at`, before a `:`, is a word of a
    /// line rather than a key: the `PASS` of a test log, `second pass:`. Only
    /// if `value` could be the name of a test or a thing: what looks made up
    /// is a password wherever it stands.
    fn is_mark(&self, at: usize, value: &str) -> bool {
        if value.contains(['!', '#', '$', '%', '^', '&', '*', '@']) || turns(value) > MADE_UP {
            return false;
        }
        let b = self.b;
        let key: &[u8] = &b[at..(at + 5).min(b.len())];
        let bare = WEAK_KEY_WORDS.iter().any(|w| {
            key.get(..w.len())
                .is_some_and(|k| k.eq_ignore_ascii_case(w.as_bytes()))
                && !key.get(w.len()).is_some_and(|&c| is_key_byte(c))
        });
        if !bare {
            return false;
        }
        if b[at..].starts_with(b"PASS") {
            return !self.follows_a_user(at);
        }
        // `second pass: O2-regalloc`, but `root pass: Summer2024x`.
        if !value.contains(['-', '_', '/', '.']) {
            return false;
        }
        let mut before = at;
        while before > 0 && matches!(b[before - 1], b' ' | b'\t') {
            before -= 1;
        }
        match before.checked_sub(1).map(|i| b[i]) {
            None => false,
            // The mark of a list item.
            Some(b'-') => !b[..before - 1]
                .iter()
                .rev()
                .take_while(|&&c| c != b'\n')
                .all(|&c| matches!(c, b' ' | b'\t')),
            Some(c) => !matches!(c, b'\n' | b'{' | b',' | b'(' | b'"' | b'\'' | b'\\'),
        }
    }

    /// Whether the line before the one of `at` names a user or a host: then
    /// what follows is a list of credentials, not a test log.
    fn follows_a_user(&self, at: usize) -> bool {
        const REACH: usize = 200;
        let near = &self.b[at.saturating_sub(REACH)..at];
        let mut lines = near.rsplit(|&c| c == b'\n');
        let own = lines.next().unwrap_or_default();
        [own, lines.next().unwrap_or_default()].iter().any(|line| {
            line.iter().any(|c| matches!(c, b':' | b'='))
                && [&b"user"[..], b"login", b"host", b"mail"]
                    .iter()
                    .any(|w| find_ci(line, w, 0).is_some())
        })
    }

    /// Where the value of a key that ends its line starts: the next line, if
    /// it is indented further and holds one word or one quoted text. `at` is
    /// what follows the key's `:`.
    fn value_below(&self, key_start: usize, at: usize) -> Option<usize> {
        let b = self.b;
        // Only a block mark may stand between the `:` and the line's end.
        let mut end = at;
        if matches!(b.get(end), Some(b'|' | b'>')) {
            end += 1;
            end += usize::from(matches!(b.get(end), Some(b'-' | b'+')));
        }
        end = skip_blanks(b, end);
        end += usize::from(b.get(end) == Some(&b'\r'));
        if b.get(end) != Some(&b'\n') {
            return None;
        }
        let mut line = key_start;
        while line > 0 && b[line - 1] != b'\n' {
            line -= 1;
        }
        let key = skip_blanks(b, line);
        let next = end + 1;
        let value = skip_blanks(b, next);
        if value - next <= key - line {
            return None;
        }
        if matches!(b.get(value), Some(b'"' | b'\'')) {
            return Some(value);
        }
        // Unquoted, only where the key starts its own line: `if not token:`
        // ends a line too.
        if !b[key..key_start]
            .iter()
            .all(|c| matches!(c, b' ' | b'-' | b'"' | b'\''))
        {
            return None;
        }
        let word = b[value..]
            .iter()
            .take(LINE_REACH)
            .take_while(|c| !c.is_ascii_whitespace())
            .count();
        let after = skip_blanks(b, value + word);
        let alone = matches!(b.get(after), None | Some(b'\r' | b'\n'));
        (word > 0 && alone && b[value + word - 1] != b':').then_some(value)
    }

    /// "the password is hunter22", "пароль: qwerty123".
    fn password_prose(&mut self) {
        const WORDS: &[&str] = &[
            "password",
            "passphrase",
            "passwd",
            "пароль",
            "Пароль",
            "ПАРОЛЬ",
            "пасс",
            "мнемоника",
            "Мнемоника",
        ];
        let b = self.b;
        for word in WORDS {
            let ascii = word.is_ascii();
            let mut from = 0;
            loop {
                let found = if ascii {
                    find_ci(b, word.as_bytes(), from)
                } else {
                    find(b, word.as_bytes(), from)
                };
                let Some(p) = found else { break };
                let after = p + word.len();
                from = after;
                let before_ok = self.text[..p]
                    .chars()
                    .next_back()
                    .is_none_or(|c| !c.is_alphanumeric());
                let after_ok = self.text[after..]
                    .chars()
                    .next()
                    .is_none_or(|c| !c.is_alphanumeric());
                if before_ok && after_ok {
                    self.prose_value(after);
                }
            }
        }
    }

    fn prose_value(&mut self, after_word: usize) {
        let b = self.b;
        let mut at = skip_blanks(b, after_word);
        let rest = &self.text[at..];
        let connector = ["is ", "was ", ": ", "= ", "— ", "- ", "это ", ":", "="]
            .into_iter()
            .find(|c| rest.starts_with(c));
        // "The root password on port 222 is X": the value a few words on.
        // Only something that looks made, not said, counts at that distance.
        let mut distant = false;
        match connector {
            Some(c) => at = skip_blanks(b, at + c.len()),
            // Without a connector only a quoted value counts
            // (`PASSWORD 'x'` in SQL, not "password required").
            None if at > after_word && matches!(b.get(at), Some(b'"' | b'\'')) => {}
            None => {
                let line = rest.lines().next().unwrap_or("");
                let near: String = line.chars().take(PROSE_REACH).collect();
                let near = near.split(['.', '!', '?', ';']).next().unwrap_or("");
                let Some((offset, c)) = [" is ", " was ", " — ", " это ", ": "]
                    .into_iter()
                    .filter_map(|c| near.find(c).map(|i| (i, c)))
                    .min()
                else {
                    return;
                };
                at = skip_blanks(b, at + offset + c.len());
                distant = true;
            }
        }
        let Some((start, short, quoted)) = value_at(b, at) else {
            return;
        };
        let trimmed = |mut end: usize| {
            while !quoted && end > start && matches!(b[end - 1], b'.' | b',' | b'!' | b'?' | b':') {
                end -= 1;
            }
            end
        };
        let secret = |_: &str, end: usize| {
            let value = self.str(start, trimmed(end));
            value.chars().count() >= 6
                && !is_placeholder_like(value)
                && (quoted || !(looks_like_code(value) || is_cmdlet(value)))
        };
        let Some(end) = self.secret_end(start, short, quoted, secret).map(trimmed) else {
            return;
        };
        let value = self.str(start, end);
        if distant && !looks_generated(value) {
            return;
        }
        if !quoted && is_plain_word(value) {
            // A plain word followed by more words on the line is prose.
            let tail = self.text[end..].lines().next().unwrap_or("");
            if tail
                .trim_start_matches(['.', ',', ' '])
                .chars()
                .next()
                .is_some_and(char::is_alphabetic)
            {
                return;
            }
        }
        self.add(start, end, "password-prose");
    }
}

/// Length of a JWT (`eyJ….eyJ….sig`) at the start of `b`, if there is one.
fn jwt_end(b: &[u8]) -> Option<usize> {
    let seg = |from: usize| b[from..].iter().take_while(|&&c| is_token_byte(c)).count();
    let first = seg(0);
    if first < 10 || b.get(first) != Some(&b'.') {
        return None;
    }
    let second = seg(first + 1);
    if second < 10 || b.get(first + 1 + second) != Some(&b'.') {
        return None;
    }
    let third = seg(first + second + 2);
    (third >= 10).then_some(first + second + third + 2)
}

/// Test material shared by the unit tests and `quipu eval redaction`.
/// Secrets are assembled at run time so that no real-looking token sits in
/// the source tree.
pub mod corpus {
    /// `(rule, text, the secret that must not survive)`.
    pub fn seeded() -> Vec<(&'static str, String, String)> {
        let body = "A1b2C3d4E5f6G7h8J9k0L1m2N3p4Q5r6S7t8U9v0";
        let mut out = Vec::new();
        let mut add =
            |rule: &'static str, text: String, secret: String| out.push((rule, text, secret));

        let k = format!("sk-{}-api03-{body}", "ant");
        add("anthropic-key", format!("export ANTHROPIC={k}"), k);
        let k = format!("sk-{}-v1-{body}", "or");
        add("openrouter-key", format!("key {k} used"), k);
        let k = format!("sk-{}-{body}", "proj");
        add("openai-key", format!("OPENAI {k}"), k);
        let k = format!("gh{}_{}", "p", &body[..36]);
        add("github-token", format!("git clone with {k}"), k);
        let k = format!("xox{}-1234567890-{}", "b", &body[..20]);
        add("slack-token", format!("slack: {k}"), k);
        let k = format!("AK{}QWERTY12ASDFGH34", "IA");
        add("aws-access-key", format!("aws id {k} here"), k);
        let k = format!("AI{}{}", "za", &body[..35]);
        add("google-api-key", format!("maps {k}"), k);
        let k = format!("sk_{}_{}", "live", &body[..24]);
        add("stripe-key", format!("stripe {k}"), k);
        let k = format!("np{}_{}", "m", &body[..36]);
        add("npm-token", format!("//registry/:_authToken {k}"), k);
        let k = format!("eyJ{}.eyJ{}.{}", &body[..20], &body[..24], &body[..30]);
        add("jwt", format!("cookie session={k};"), k);

        let pem = format!(
            "-----BEGIN RSA {} KEY-----\nMIIEvQ{body}\n-----END RSA {} KEY-----",
            "PRIVATE", "PRIVATE"
        );
        add(
            "private-key-block",
            format!("cat key\n{pem}\ndone"),
            format!("MIIEvQ{body}"),
        );
        add(
            "url-credentials",
            "postgres://app:Zx9-qwPl33mNa@db.internal:5432/main".into(),
            "Zx9-qwPl33mNa".into(),
        );
        add(
            "auth-header",
            "curl -H 'Authorization: Bearer q8Zt3LmN0pXv7RsKd2Wy' https://x".into(),
            "q8Zt3LmN0pXv7RsKd2Wy".into(),
        );
        add(
            "cli-password",
            "mysql -u root -p'Tr0ub4dor&3x' db".into(),
            "Tr0ub4dor&3x".into(),
        );
        add(
            "cli-password",
            "tool --password Kq7mmZp21x run".into(),
            "Kq7mmZp21x".into(),
        );
        add(
            "cli-basic-auth",
            "curl -u deploy:Hq71xPz0LL https://api.example.com".into(),
            "Hq71xPz0LL".into(),
        );
        add(
            "xml-secret",
            "<config><password>Gh7#kLp02Qa</password></config>".into(),
            "Gh7#kLp02Qa".into(),
        );
        add(
            "assigned-secret",
            "DB_PASSWORD=mN8vBq2LxZ7w".into(),
            "mN8vBq2LxZ7w".into(),
        );
        add(
            "assigned-secret",
            "{\"client_secret\": \"vT4nQz81LmPx0aWe\"}".into(),
            "vT4nQz81LmPx0aWe".into(),
        );
        add(
            "assigned-secret",
            "api_key: 9fK2mQ7xLp0ZaB31".into(),
            "9fK2mQ7xLp0ZaB31".into(),
        );
        add(
            "assigned-secret",
            "X-Api-Key: 5tGb8NhY2uJm4KiL".into(),
            "5tGb8NhY2uJm4KiL".into(),
        );
        add(
            "password-prose",
            "the admin password is hunter22x for now".into(),
            "hunter22x".into(),
        );
        add(
            "password-prose",
            "пароль: Qwerty123z, не теряй".into(),
            "Qwerty123z".into(),
        );
        add(
            "password-prose",
            "Entware root password on the router port 222 is Zq%7XRe*wB4tGh&d, not the default"
                .into(),
            "Zq%7XRe*wB4tGh&d".into(),
        );
        add(
            "password-prose",
            "пароль от роутера на порту 222 это Kp4$vTn9!wqz".into(),
            "Kp4$vTn9!wqz".into(),
        );
        add(
            "password-prose",
            "CREATE USER app PASSWORD 'pg_S3cretz1'".into(),
            "pg_S3cretz1".into(),
        );
        add(
            "assigned-secret",
            "MYSQL_PWD=mN8vBq2Lx,Z7wQp3".into(),
            "Z7wQp3".into(),
        );
        add(
            "assigned-secret",
            "db:\n  password:\n    Kq7mmZp21x\n".into(),
            "Kq7mmZp21x".into(),
        );
        add(
            "cli-password",
            "mysql -uroot -pHq71xPz0LL db".into(),
            "Hq71xPz0LL".into(),
        );
        add(
            "cli-password",
            "sshpass -p Hq71xPz0LL ssh deploy@host".into(),
            "Hq71xPz0LL".into(),
        );
        add(
            "cli-secret",
            "deploy --token q8Zt3LmN0pXv7RsKd2Wy now".into(),
            "q8Zt3LmN0pXv7RsKd2Wy".into(),
        );
        add(
            "cookie",
            "Cookie: session=q8Zt3LmN0pXv7RsKd2Wy".into(),
            "q8Zt3LmN0pXv7RsKd2Wy".into(),
        );
        let k = format!("GOC{}-{}", "SPX", &body[..28]);
        add("google-oauth-secret", format!("client {k} set"), k);
        let k = format!("AGE-{}-KEY-1{}", "SECRET", "QPZRY9X8GF".repeat(6));
        add("age-secret-key", format!("identity {k} here"), k);
        // The published all-purpose test mnemonic, not a real wallet.
        let phrase = "legal winner thank year wave sausage worth useful legal winner thank yellow";
        add(
            "seed-phrase",
            format!("backup words: {phrase}."),
            "winner thank year wave".into(),
        );
        let numbered: Vec<String> = phrase
            .split(' ')
            .enumerate()
            .map(|(n, w)| format!("{}. {w}", n + 1))
            .collect();
        add("seed-phrase", numbered.join("\n"), "2. winner".into());
        out
    }

    /// Texts that must pass through unchanged.
    pub fn harmless() -> Vec<&'static str> {
        vec![
            "commit 3f2a9c1e8b7d6a5f4e3d2c1b0a9f8e7d6c5b4a39 fixed the parser",
            "id 550e8400-e29b-41d4-a716-446655440000 was created",
            "docker run -p 8080:8080 --name web nginx",
            "date -u +%H:%M:%S",
            "the password is required when the token expires",
            "the password field on the login form is validated before submit",
            "password rotation for the service account is 90 days by policy",
            "the password prompt in version 2 was replaced by SSO",
            "пароль от админки на проде это отдельная история",
            "password: required",
            "пароль нужен только на проде",
            "пароль сброшен вчера",
            "max_tokens: 4096, input_tokens=128000, token_count = 9000000",
            "let token: CancellationToken = source.token();",
            "password: Optional[str] = None",
            "token = get_token(session)",
            "API_KEY=${OPENROUTER_KEY}",
            "password = os.environ[\"DB_PASS\"]",
            ":root { --token-color: #ff00aa; --secret-shadow: 0 0 4px rgba(0,0,0,.5); }",
            "secret_path = /etc/quipu/secrets/store.bin",
            "token_url: https://auth.example.com/oauth/token",
            "if password == expected_password { ok() }",
            "see https://example.com/docs/passwords for the policy",
            "the skill sk-learn-style naming is fine",
            "passwords are hashed with a per-user salt",
            "previous value [SECRET:assigned-secret] stays, and [REDACTED] too",
            "git clone https://github.com/owner/repo.git",
            "mkdir -p dir && cp -p a b",
            "let token: String = String::new();",
            "pass: true",
            "Cookie: see the docs",
            "mysql -p shop < dump.sql",
            "sshpass -f /etc/secret ssh -p 2222 me@host",
            "ssh git@github.com:owner/repo.git",
            "tokenizer = trigram remove_diacritics 1",
            "the actor will act about the idea and add air to the area again",
            "legal winner thank year wave sausage worth useful legal winner thank",
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seeded_secrets_are_removed() {
        for (rule, text, secret) in corpus::seeded() {
            let out = redact(&text);
            assert!(!out.contains(&secret), "{rule}: secret survived in {out:?}");
            assert!(
                out.contains(&format!("[SECRET:{rule}]")),
                "{rule}: wrong rule in {out:?}"
            );
        }
    }

    #[test]
    fn a_password_typed_after_a_login_is_removed() {
        let value = "Qw%ERT*abCd7XyZz&LMN";
        for text in [
            format!("ssh 192.168.1.1 admin {value} yes the cable works"),
            format!("login admin password {value}"),
        ] {
            let out = redact(&text);
            assert!(!out.contains(value), "survived in {out:?}");
        }
        for harmless in [
            "height = 2*rowHeight*Scale3 and **Session_2026** and HEAD~3^2",
            "see %2FUsers%2FMeAcme1 and make&&Test1Build&&run and 2024!Welcome",
        ] {
            assert_eq!(redact(harmless), harmless, "false positive");
        }
    }

    #[test]
    fn harmless_text_is_untouched() {
        for text in corpus::harmless() {
            assert_eq!(redact(text), text, "false positive");
        }
    }

    #[test]
    fn a_key_labelled_in_two_words_is_removed() {
        for text in [
            "API Key: vZ3qL8mN2pX7rT4kW9yB6cD1fG5hJ0aE",
            "Secret Key = 'Qw8eR4tY2uI9oP3aS7dF'",
            "deepinfra access token: hK29xLmQ7pZ0vB4n",
            "Client Secret: \"x9T2mQ8vL4pZ7nB3\"",
        ] {
            let out = redact(text);
            assert!(out.contains("[SECRET:assigned-secret]"), "kept in {out:?}");
        }
        for text in [
            "API key: see the dashboard",
            "the API key: rotate it every month",
            "Where the access key lives: in the vault",
            "public key: ssh-ed25519",
            "a mapi key: 7",
        ] {
            assert_eq!(redact(text), text, "false positive");
        }
    }

    #[test]
    fn keeps_scheme_and_user_of_a_url() {
        let out = redact("https://bob:s3cr3tPw@host/path");
        assert_eq!(out, "https://bob:[SECRET:url-credentials]@host/path");
    }

    #[test]
    fn redacting_twice_changes_nothing() {
        for (_, text, _) in corpus::seeded() {
            let once = redact(&text);
            assert_eq!(redact(&once), once, "a second pass redacted again");
        }
    }

    #[test]
    fn truncated_private_key_is_redacted_to_the_end() {
        let text = format!("-----BEGIN {} KEY-----\nMIIabc", "PRIVATE");
        assert_eq!(redact(&text), "[SECRET:private-key-block]");
    }

    /// A deterministic generator (xorshift), so a failure can be repeated.
    struct Gen(u64);

    impl Gen {
        fn below(&mut self, n: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 % n as u64) as usize
        }
    }

    const ODD: &[&str] = &[
        " ",
        "\n",
        "\t",
        "\u{a0}",
        "\u{202f}",
        "\u{3000}",
        "\u{2003}",
        "😀",
        "ключ",
        "пароль",
        "é",
        "word",
        "z",
        ":",
        "=",
        ";",
        ",",
        ")",
        "\"",
        "\\",
        "-p",
        "--token",
        "mysql",
        "sshpass",
        "Cookie:",
        "pass",
        "://",
        "@",
    ];

    fn noise(gen_: &mut Gen) -> String {
        (0..gen_.below(12))
            .map(|_| ODD[gen_.below(ODD.len())])
            .collect()
    }

    #[test]
    fn any_utf8_around_any_secret_is_handled() {
        let seeded = corpus::seeded();
        let mut gen_ = Gen(0x9e37_79b9_7f4a_7c15);
        for round in 0..3000 {
            let (_, text, _) = &seeded[round % seeded.len()];
            // Anything may stand around and inside: no panic.
            let mut mixed = format!("{}{text}{}", noise(&mut gen_), noise(&mut gen_));
            for _ in 0..gen_.below(3) {
                let at = mixed.floor_char_boundary(gen_.below(mixed.len() + 1));
                mixed.insert_str(at, &noise(&mut gen_));
            }
            let _ = redact(&mixed);
            let cut = mixed.floor_char_boundary(gen_.below(mixed.len() + 1));
            let _ = redact(&mixed[..cut]);
            let _ = redact(&mixed[cut..]);
            let _ = crate::clean::clean(&mixed, 64);
        }
    }

    /// Lines that name their secret, at a random place among text of every
    /// width. Deterministic: a failure is the same on every run.
    #[test]
    fn a_planted_secret_never_survives() {
        const SECRET: &str = "Tr0ub4dor3xQ7z";
        const LEADS: &[&str] = &[
            "export DB_PASSWORD=",
            "api_key: ",
            "--password ",
            "--token \\\"",
            "--password \"",
            "sshpass -p ",
            "SSHPASS=",
            "mysql -uroot -p",
            "MYSQL.EXE -u root -p",
            "curl -u bob:",
            "Cookie: a=1; sid=",
            "-ApiKey ",
            "ConvertTo-SecureString -String '",
            "https://bob:",
            "the password is ",
        ];
        const PIECES: &[&str] = &[
            "a", "Z", "7", " ", "\n", "\t", ",", ";", ")", "(", ".", ":", "=", "-", "中", "é",
            "😀", "\u{a0}", "\u{3000}", "\"", "'", "\\", "`", "#", "cookie", "pass", "mysql", "-p",
            "://", "token", "password", "{", "}", "<", ">", "|", "&", "@", "$",
        ];
        let mut gen_ = Gen(0x2545_f491_4f6c_dd1d);
        let mut text_of = |most: usize| {
            let count = gen_.below(most);
            (0..count)
                .map(|_| PIECES[gen_.below(PIECES.len())])
                .collect::<String>()
        };
        for round in 0..6_000 {
            let lead = LEADS[round % LEADS.len()];
            let before = text_of(30);
            // Straight after the secret: more of the word it would be part
            // of, or a mark that ends it and then anything.
            let glued: String = [",a", ";a", "),a", ",", " ", "\n", "@h "][round / 7 % 7].into();
            let filler = "中".repeat(if round % 5 == 0 { 60 + round % 80 } else { 0 });
            let glued = match lead {
                "https://bob:" => "@host.example/".to_string(),
                _ => glued,
            };
            // A quote that is opened is closed, as a shell would need.
            let close = match lead.chars().next_back() {
                Some('"') if lead.ends_with("\\\"") => "\\\"",
                Some('"') => "\"",
                Some('\'') => "'",
                _ => "",
            };
            let text = format!(
                "{before}\n{lead}{SECRET}{close}{glued}{filler}{}",
                text_of(30)
            );
            let out = redact(&text);
            assert!(!out.contains(SECRET), "{round} {text:?} -> {out:?}");
            for limit in [40, 400] {
                let out = crate::clean::clean(&text, limit);
                assert!(!out.contains(SECRET), "{round} {limit} {text:?} -> {out:?}");
            }
        }
    }

    #[test]
    fn odd_spaces_never_move_the_span_off_the_password() {
        let value = "Qw%ERT*abCd7XyZz&LMN";
        for gap in ["\u{a0}", "\u{202f}", "\u{3000}", "\u{2003}"] {
            for n in [1, 2, 14] {
                for text in [
                    format!("a{gap}{value}"),
                    format!("{}login {value} end", format!("ab{gap}").repeat(n)),
                    format!("ключ{gap}😀{gap}{value}{gap}конец"),
                ] {
                    let out = redact(&text);
                    assert!(!out.contains("XyZz"), "{text:?} -> {out:?}");
                    assert!(out.contains("[SECRET:bare-password]"), "{out:?}");
                }
            }
        }
    }

    #[test]
    fn secrets_named_by_the_audit_are_removed() {
        for (text, secret) in [
            ("DB_PASS=hunter2hunter9", "hunter2hunter9"),
            ("MYSQL_PWD=hunter2hunter9", "hunter2hunter9"),
            (
                "Server=db;User Id=sa;Pwd=hunter2hunter9;Database=x",
                "hunter2hunter9",
            ),
            (
                "deploy --token hunter2hunter9abcdef",
                "hunter2hunter9abcdef",
            ),
            (
                "deploy --api-key 'hunter2hunter9abcdef' now",
                "hunter2hunter9abcdef",
            ),
            ("sshpass -p hunter2hunter9 ssh a@b", "hunter2hunter9"),
            (
                "sshpass -v -phunter2hunter9 ssh -p 2222 h",
                "hunter2hunter9",
            ),
            ("sshpass -p 'hunter two' scp a h:", "hunter two"),
            ("mysql -uroot -phunter2hunter9 db", "hunter2hunter9"),
            ("mysqldump -h db -u app -pZk9;mQ2vLp db > x", "mQ2vLp"),
            ("docker exec db mariadb -u root -p'x1y2z3' db", "x1y2z3"),
            ("{\"pass\": \"hunter2hunter9\"}", "hunter2hunter9"),
            (
                "{\"user\": \"a\", \"smtpPass\": \"hunter2hunter9\"}",
                "hunter2hunter9",
            ),
            (
                "Cookie: session=hunter2hunter9abcdef0123",
                "hunter2hunter9abcdef0123",
            ),
            (
                "curl -H 'Cookie: a=1; sid=Zq81mmLp0Xc7Rt2v; b=2' https://x",
                "Zq81mmLp0Xc7Rt2v",
            ),
            (
                "Set-Cookie: id=Zq81mmLp0Xc7Rt2v; Path=/; HttpOnly",
                "Zq81mmLp0Xc7Rt2v",
            ),
            (
                "AccountName=a;AccountKey=abcdEFGH1234567890abcdEFGH==;EndpointSuffix=x",
                "abcdEFGH1234567890",
            ),
            ("password:\n  hunter2hunter9\nuser: bob", "hunter2hunter9"),
            (
                "db:\r\n  secret: |\r\n    hunter2hunter9\r\n",
                "hunter2hunter9",
            ),
            ("{\"password\":\n    \"hunter2hunter9\"}", "hunter2hunter9"),
            ("\"password\": \"ab\\\"cdefgh1234\"", "cdefgh1234"),
            ("{\"client_secret\":\"ab\\\"cd efgh1234\"}", "efgh1234"),
            ("DB_PASSWORD=Tr0ub4)dor3xQzz9", "dor3xQzz9"),
            ("DB_PASSWORD=Zk9;mQ2vLp8sWx4", "mQ2vLp8sWx4"),
            ("DB_PASSWORD=mN8vBq2Lx,Z7wQp3", "Z7wQp3"),
            ("password=abcd1234,EfGh5678", "EfGh5678"),
            ("the password is Tr0ub4)dor3xQzz9 today", "dor3xQzz9"),
            ("tool --password Kq7;mmZp21x run", "mmZp21x"),
        ] {
            let out = redact(text);
            assert!(!out.contains(secret), "{text:?} -> {out:?}");
        }
        // Built here, not written out, so no scanner takes them for real keys.
        let age = format!("AGE-SECRET-KEY-1{}", "QPZRY9X8GF".repeat(6));
        let oauth = format!("GOC{}-{}", "SPX", "aB3".repeat(9));
        for secret in [age, oauth] {
            let out = redact(&format!("the key is {secret} ok"));
            assert!(!out.contains(&secret[8..]), "{out:?}");
        }
    }

    #[test]
    fn ordinary_code_and_prose_beside_the_new_rules_are_untouched() {
        for text in [
            "mkdir -p dir/sub && cp -p a b",
            "find . -name mysql -print",
            "[\"find . -name mysql -print\",\"ls\"]",
            "fn(token: Token)->Result<(), Error>",
            "mysql -p shop < dump.sql",
            "mysql -h db -P 3306 -u app -p",
            "sshpass -p \"$SSH_PASS\" ssh -p 2222 a@b",
            "sshpass -f /etc/secret ssh -p 2222 a@b",
            "sshpass -e ssh -p 22022 a@b",
            "run sshpass -p with care",
            "token: String,\n    pass: true,",
            "pass: true",
            "bypass: enabled4all, compass: north123east",
            "let pass = self.first_pass();",
            "pass: Vec::with_capacity(8),",
            "first_pass = results.shadow2",
            "PWD=/Users/me/code/acme2 OLDPWD=/tmp/x9",
            "Cookie: see the docs",
            "const cookie: string = readCookie(name)",
            "Set-Cookie: theme=dark; Path=/; Expires=Wed, 21 Oct 2015 07:28:00 GMT",
            "deploy --token $TOKEN --api-key <your-api-key>",
            "deploy --token-file /run/secrets/token2 --tokens 40000000",
            "cargo login --token your-token-here",
            "password:\n  required: true\n  minLength: 8",
            "if not password:\n    return_error2(code)",
            "secret:\n  secretName: tls",
            "a password:\n- is required",
            "get_secret(token=settings.token, retry=3)",
            "f(token=get_token(), user=me)",
            "token = session.get(\"id\");",
            "-----\npass:\n  - one\n  - two",
        ] {
            assert_eq!(redact(text), text, "false positive");
        }
    }

    #[test]
    fn survives_odd_input() {
        for text in [
            "",
            "://",
            "password",
            "token=",
            "-----BEGIN ",
            "sk-",
            "eyJ",
            "пароль:",
            "\u{0}\u{1}",
            "a://b:@c",
            "curl -u :",
        ] {
            let _ = redact(text);
        }
    }

    #[test]
    fn gaps_found_by_the_closing_review_are_closed() {
        let hex = "0123456789abcdef".repeat(8);
        for (text, secret) in [
            (format!("run this: quipu-pair-2-{hex}"), format!("quipu-pair-2-{hex}")),
            ("export XAI_KEY xai-AbCdEfGhIjKlMnOpQrStUvWxYz0123456789abcdEF".to_string(), "xai-AbCdEfGhIjKlMnOpQrStUvWxYz0123456789abcdEF".to_string()),
            ("token glpat-AbCdEfGhIjKlMnOpQrSt12".to_string(), "glpat-AbCdEfGhIjKlMnOpQrSt12".to_string()),
            ("hf_AbCdEfGhIjKlMnOpQrStUvWxYz0123456 is mine".to_string(), "hf_AbCdEfGhIjKlMnOpQrStUvWxYz0123456".to_string()),
            ("got ya29.a0AfB_byC1234567890abcdefghijklmnop".to_string(), "ya29.a0AfB_byC1234567890abcdefghijklmnop".to_string()),
            ("key 0123456789abcdef0123456789abcdef.AbCdEfGhIjKlMnOpQrStUvWx".to_string(), "0123456789abcdef0123456789abcdef.AbCdEfGhIjKlMnOpQrStUvWx".to_string()),
            ("curl -H 'Bearer AbCdEfGhIjKlMnOpQrStUvWxYz012345'".to_string(), "AbCdEfGhIjKlMnOpQrStUvWxYz012345".to_string()),
            ("https://hooks.slack.com/services/T0000/B0000/XXXXXXXXXXXXXXXXXXXXXXXX".to_string(), "T0000/B0000/XXXXXXXXXXXXXXXXXXXXXXXX".to_string()),
            ("{\\\"api_key\\\": \\\"zq81Lm0Pq7Rs9Tu2\\\"}".to_string(), "zq81Lm0Pq7Rs9Tu2".to_string()),
            ("-----BEGIN PGP PRIVATE KEY BLOCK-----\nlQOYBF0abc\n-----END PGP PRIVATE KEY BLOCK-----".to_string(), "lQOYBF0abc".to_string()),
            ("Qx7bodyOfAKeyWhoseHeadWasCut\n-----END RSA PRIVATE KEY-----".to_string(), "Qx7bodyOfAKeyWhoseHeadWasCut".to_string()),
        ] {
            let out = redact(&text);
            assert!(!out.contains(&secret), "{text:?} -> {out:?}");
        }
    }

    #[test]
    fn provider_tokens_from_the_public_list_are_caught() {
        // Built here, not written out, so no scanner takes them for real keys.
        let a = |n: usize| "aB3".repeat(n).chars().take(n).collect::<String>();
        let hex = |n: usize| {
            "0a1b2c3d4e5f6789"
                .repeat(4)
                .chars()
                .take(n)
                .collect::<String>()
        };
        for secret in [
            format!("pplx-{}", a(48)),
            format!("r8_{}", a(37)),
            format!("dop_v1_{}", hex(64)),
            format!("dapi{}", hex(32)),
            format!("pypi-{}", a(60)),
            format!("shpat_{}", hex(32)),
            format!("sq0atp-{}", a(22)),
            format!("SG.{}.{}", a(22), a(43)),
            format!("key-{}", hex(32)),
            format!("SK{}", hex(32)),
            format!("{}:{}", "1234567890", a(35)),
            format!("M{}.{}.{}", a(25), a(6), a(38)),
        ] {
            let text = format!("the key is {secret} ok");
            let out = redact(&text);
            assert!(!out.contains(&secret), "{text:?} -> {out:?}");
        }
        let bot = format!("{}:{}", "1234567890", a(35));
        let out = redact(&format!("curl https://api.telegram.org/bot{bot}/getMe"));
        assert!(!out.contains(&bot), "{out}");
        // Ordinary words with the same beginnings stay.
        for text in [
            "a key-value store and SKIP_THIS_STEP",
            "dapi is a word, sk-learn too",
            "at 12345678:30 the build ran",
        ] {
            assert_eq!(redact(text), text);
        }
    }

    #[test]
    fn what_follows_a_value_does_not_save_it() {
        for text in [
            "[![cov](https://cov.example/badge.svg?token=Hq71xPz0LL)](https://cov.example/x)",
            "set token=Hq71xPz0LL),see://there",
            "the password is Hq71xPz0LL),then(call)",
        ] {
            let out = redact(text);
            assert!(!out.contains("Hq71"), "{text} -> {out}");
        }
        for text in [
            "f.pass = &emptyPass",
            r#"env = append(env, "PWD="+cmd.Dir, "GOROOT="+root)"#,
        ] {
            assert_eq!(redact(text), text, "false positive");
        }
    }

    #[test]
    fn a_wide_character_where_the_reach_ends_does_not_leave_the_secret() {
        let secret = "Tr0ub4dor3xQ";
        for before in [
            "export DB_PASSWORD=",
            "--password ",
            "--token ",
            "sshpass -p ",
            "the password is ",
        ] {
            // Every place the limit can fall within a character.
            for pad in ["", "b", "bb"] {
                let text = format!("{before}{secret},a{pad}{}", "中".repeat(200));
                let out = redact(&text);
                assert!(!out.contains(secret), "{before:?} {pad:?}");
            }
        }
    }

    #[test]
    fn a_value_in_escaped_quotes_after_a_flag_is_removed() {
        for (text, secret) in [
            (r#"mysql -uroot -p\"Hq71xPz0LLmm\" db"#, "Hq71xPz0LLmm"),
            (
                r#"deploy --token \"q8Zt3LmN0pXv7RsK\" now"#,
                "q8Zt3LmN0pXv7RsK",
            ),
            (r#"sshpass -p \"Hq71xPz0LLmm\" ssh a@b"#, "Hq71xPz0LLmm"),
            (r#"sshpass -p\"Hq71xPz0LLmm\" ssh a@b"#, "Hq71xPz0LLmm"),
            (
                r#"mysqldump --password \"Hq71xPz0LLmm\" db"#,
                "Hq71xPz0LLmm",
            ),
            (r#"sevenzip x -p\"Hq71xPz0LLmm\" a.7z"#, "Hq71xPz0LLmm"),
            (r#"curl -u \"bob:Hq71xPz0LLmm\" x"#, "Hq71xPz0LLmm"),
        ] {
            let out = redact(text);
            assert!(!out.contains(secret), "{text} -> {out}");
        }
    }

    #[test]
    fn test_logs_prose_and_port_maps_stay() {
        for text in [
            "--- PASS: TestBase64Decode (0.00s)",
            "    --- PASS: TestParse/utf8_input (0.00s)",
            "PASS: test-sha256",
            "XPASS: test-sha512",
            "second pass: O2-regalloc",
            "first pass: x86_64-lowering",
            "userPass: user@example.com",
            "docker run --rm mysql -p3306:3306",
            "docker run -d mysql -p127.0.0.1:3306:3306/tcp",
            "$password = Read-Host -AsSecureString",
            "parse('1 b -w 7 -p'.split()), namespace=C)",
            "Get-Help about -Password parameters",
            "cargo test -- --exact -Token type_of_token",
        ] {
            assert_eq!(redact(text), text, "false positive");
        }
    }

    #[test]
    fn a_pass_key_of_a_file_or_an_object_is_still_removed() {
        for text in [
            "pass: Hq71-xPz0",
            "  - pass: Hq71-xPz0",
            "{ user: 'bob', pass: Hq71-xPz0 }",
            "\"pass\": \"Hq71-xPz0\"",
            "the config has db_pass: Hq71-xPz0",
            "smtpPass: Hq71-xPz0",
            "PASS=Hq71-xPz0",
            "userPass: Hq71x@Pz0.Ab1",
            // Beside prose, or in a list of credentials.
            "USER: admin\nPASS: Hq71#mQ2vLp7z",
            "user=admin\nPASS: Hq71summer",
            "root pass: Hq71summer",
            "- admin pass: Hq71#mQ2vLp7z",
            "the db pwd: Hq71mQ2vLp7z",
            "PASS: Hq71mQ2vLp7z",
            // An address is one only in the field of a user.
            "DB_PASS=Hq71mQ2vLp7@prod.internal",
            "smtp_pass: Hq71etValue9@mail.example",
            // A bracket after it does not make it code.
            "DB_PASSWORD=Hq71Q2vLp7[1]",
            "deploy --password=Hq71Q2vLp7<b>",
            // More of a value found by a later rule.
            "DB_PASSWORD=Hq71Q2vLp7,Hq71://q",
        ] {
            let out = redact(text);
            assert!(!out.contains("Hq71"), "{text} -> {out}");
        }
    }

    #[test]
    fn sshpass_environment_windows_mysql_and_long_cookies_are_removed() {
        for text in [
            "SSHPASS=Hq71xPz sshpass -e ssh a@b".to_string(),
            "export SSHPASS='Hq71xPz'".to_string(),
            "$env:SSHPASS = \"Hq71xPz\"".to_string(),
            "mysql.exe -uroot -pHq71xPz db".to_string(),
            r#""C:\mysql\bin\mysql.exe" -uroot -pHq71xPz db"#.to_string(),
            "MYSQL -uroot -pHq71xPz db".to_string(),
            "MySqlDump.EXE -u root -pHq71xPz db".to_string(),
            "Cookie: sid=Hq71x,Hq71LLmmQ9w".into(),
            "Cookie: session=a1b2c3d4e5,Hq71vNb2TTrrW5e".into(),
            "Cookie: session=a1b2c3d4e5`Hq71vNb2TTrrW5e; b=1".into(),
            "fetch(u, {Cookie: `sid=Hq71xPz0LL`}, f(x))".into(),
            format!("Cookie: {}sessionid=Hq71xPz", "a=1; ".repeat(1200))
                .replace("Hq71xPz", "Hq71xPz0LL"),
        ] {
            let out = redact(&text);
            assert!(!out.contains("Hq71xPz"), "{text:.60} -> {out:.200}");
        }
    }

    #[test]
    fn powershell_secrets_are_removed() {
        for text in [
            "ConvertTo-SecureString -String 'Hq71xPz' -AsPlainText -Force",
            "ConvertTo-SecureString \"Hq71xPz\" -AsPlainText -Force",
            "$password = ConvertTo-SecureString \"Hq71xPz\" -AsPlainText -Force",
            "$pw = convertto-securestring -AsPlainText -Force -String Hq71xPz",
            "$s = ConvertTo-SecureString -Force -AsPlainText 'Hq71xPz'",
            "Publish-Module -ApiKey Hq71xPz0LLmm -Path .",
            "Connect-Thing -Token \"Hq71xPz0LLmm\"",
            "New-Login -Name bob -Password Hq71xPz",
            "New-Login -Password:'Hq71 xPz' -Name bob",
            "Set-Thing -ClientSecret Hq71xPz0LLmm -AccessToken Hq71xPz0LLmm",
        ] {
            let out = redact(text);
            assert!(!out.contains("Hq71"), "{text} -> {out}");
        }
        for text in [
            "ConvertTo-SecureString $plain -AsPlainText -Force",
            "$password = ConvertTo-SecureString \"Hq71xPz\" -AsPlainText",
        ] {
            let out = redact(text);
            assert!(out.contains("ConvertTo-SecureString"), "{text} -> {out}");
        }
    }
}
