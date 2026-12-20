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
    scan.curl_basic_auth();
    scan.xml_secrets();
    scan.assigned_secrets();
    scan.password_prose();
    scan.bare_passwords();

    if scan.hits.iter().all(|h| h.rule.is_empty()) {
        return text.to_string();
    }
    scan.hits.sort_by_key(|h| h.start);
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for hit in &scan.hits {
        out.push_str(&text[at..hit.start]);
        if hit.rule.is_empty() {
            out.push_str(&text[hit.start..hit.end]);
        } else {
            out.push_str("[SECRET:");
            out.push_str(hit.rule);
            out.push(']');
        }
        at = hit.end;
    }
    out.push_str(&text[at..]);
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

/// A value starting at `at`: quoted (the quotes must match and close on the
/// same line) or a bare run. Returns `(start, end, quoted)` of the inside.
fn value_at(b: &[u8], at: usize) -> Option<(usize, usize, bool)> {
    let first = *b.get(at)?;
    if matches!(first, b'"' | b'\'' | b'`') {
        let mut end = at + 1;
        while let Some(&c) = b.get(end) {
            if c == first {
                return Some((at + 1, end, true));
            }
            if c == b'\n' {
                return None;
            }
            end += 1;
        }
        return None;
    }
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

/// An unquoted value that is an expression or a type, not a literal.
fn looks_like_code(value: &str) -> bool {
    value.contains(['(', '[', '<', '{'])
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
        if start >= end || self.hits.iter().any(|h| start < h.end && h.start < end) {
            return false;
        }
        self.hits.push(Hit { start, end, rule });
        true
    }

    fn str(&self, start: usize, end: usize) -> &str {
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
            let at = skip_blanks(b, from);
            if let Some((start, end, quoted)) = value_at(b, at) {
                let value = self.str(start, end);
                if end - start >= 6
                    && (quoted || !value.starts_with('-'))
                    && !is_placeholder_like(value)
                {
                    self.add(start, end, "cli-password");
                }
            }
        }
        let mut from = 0;
        while let Some(p) = find(b, b" -p", from) {
            from = p + 3;
            if !matches!(b.get(from), Some(b'"' | b'\'')) {
                continue;
            }
            if let Some((start, end, _)) = value_at(b, from)
                && end - start >= 6
                && !is_placeholder_like(self.str(start, end))
            {
                self.add(start, end, "cli-password");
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
        let mut at = 0;
        for raw in text.split(|c: char| c.is_whitespace()) {
            let start = at;
            at += raw.len() + 1;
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
                    let at = skip_blanks(line, p + flag.len());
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
            if spaced.is_none()
                && (!matches!(
                    b[i].to_ascii_lowercase(),
                    b'a' | b's' | b't' | b'p' | b'c' | b'b' | b'm'
                ) || !KEY_WORDS.iter().any(|w| starts_ci(b, i, w.as_bytes())))
            {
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
            self.assignment(key_start, key_end);
        }
    }

    fn assignment(&mut self, key_start: usize, key_end: usize) {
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
        let Some((start, end, quoted)) = value_at(b, at) else {
            return;
        };
        let value = self.str(start, end);
        if end - start < 8 || is_placeholder_like(value) || is_location(value) {
            return;
        }
        if quoted {
            // Three or more words in quotes is a sentence.
            if value.split_whitespace().count() >= 3 {
                return;
            }
        } else if is_plain_word(value) || looks_like_code(value) {
            return;
        }
        self.add(start, end, "assigned-secret");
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
        let Some((start, mut end, quoted)) = value_at(b, at) else {
            return;
        };
        if !quoted {
            while end > start && matches!(b[end - 1], b'.' | b',' | b'!' | b'?' | b':') {
                end -= 1;
            }
        }
        let value = self.str(start, end);
        if value.chars().count() < 6
            || is_placeholder_like(value)
            || (!quoted && looks_like_code(value))
        {
            return;
        }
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
}
