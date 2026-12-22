//! Minimal JSON: parse text into a tree and write a tree back.
//!
//! Written here because the project takes no crates (DEPENDENCIES.md). It
//! accepts standard JSON only, bounds nesting depth, and never panics on
//! malformed input: hook payloads and model replies are untrusted.

use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Num(f64),
    /// A number as it was written, only from [`parse_keeping_numbers`]; it is
    /// written back the same.
    Raw(String),
    Str(String),
    Arr(Vec<Value>),
    /// Key order is kept; lookups are linear, which is fine for small objects.
    Obj(Vec<(String, Value)>),
}

impl Value {
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Obj(members) => members.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[Value]> {
        match self {
            Value::Arr(items) => Some(items),
            _ => None,
        }
    }

    pub fn str_at(&self, key: &str) -> Option<&str> {
        self.get(key)?.as_str()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Error {
    pub pos: usize,
    pub msg: &'static str,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} at byte {}", self.msg, self.pos)
    }
}

impl std::error::Error for Error {}

const MAX_DEPTH: usize = 128;

/// A payload as text. Windows PowerShell 5.1 puts a byte-order mark before
/// whatever it pipes to a program; with it the payload is not JSON, and the
/// event was dropped without a word.
pub fn text_of(bytes: &[u8]) -> Option<&str> {
    let text = std::str::from_utf8(bytes).ok()?;
    Some(text.strip_prefix('\u{feff}').unwrap_or(text))
}

pub fn parse(text: &str) -> Result<Value, Error> {
    parse_as(text, false)
}

/// [`parse`] for a file of someone else's that is written back: every number
/// is a [`Value::Raw`], since an `f64` would change a large integer, `1e999`
/// or `1.0`.
pub fn parse_keeping_numbers(text: &str) -> Result<Value, Error> {
    parse_as(text, true)
}

fn parse_as(text: &str, keep_numbers: bool) -> Result<Value, Error> {
    let mut p = Parser {
        text,
        bytes: text.as_bytes(),
        pos: 0,
        keep_numbers,
    };
    p.skip_ws();
    let value = p.value(0)?;
    p.skip_ws();
    if p.pos != p.bytes.len() {
        return Err(p.err("trailing data"));
    }
    Ok(value)
}

struct Parser<'a> {
    text: &'a str,
    bytes: &'a [u8],
    pos: usize,
    keep_numbers: bool,
}

impl Parser<'_> {
    fn err(&self, msg: &'static str) -> Error {
        Error { pos: self.pos, msg }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\n' | b'\r' | b'\t')) {
            self.pos += 1;
        }
    }

    fn value(&mut self, depth: usize) -> Result<Value, Error> {
        if depth > MAX_DEPTH {
            return Err(self.err("nesting too deep"));
        }
        match self.peek() {
            Some(b'{') => self.object(depth),
            Some(b'[') => self.array(depth),
            Some(b'"') => self.string().map(Value::Str),
            Some(b't') => self.literal("true", Value::Bool(true)),
            Some(b'f') => self.literal("false", Value::Bool(false)),
            Some(b'n') => self.literal("null", Value::Null),
            Some(b'-' | b'0'..=b'9') => self.number(),
            Some(_) => Err(self.err("unexpected character")),
            None => Err(self.err("unexpected end")),
        }
    }

    fn literal(&mut self, word: &str, value: Value) -> Result<Value, Error> {
        if self.bytes[self.pos..].starts_with(word.as_bytes()) {
            self.pos += word.len();
            Ok(value)
        } else {
            Err(self.err("invalid literal"))
        }
    }

    fn number(&mut self) -> Result<Value, Error> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        let digits = |p: &mut Self| {
            let from = p.pos;
            while matches!(p.peek(), Some(b'0'..=b'9')) {
                p.pos += 1;
            }
            p.pos > from
        };
        if !digits(self) {
            return Err(self.err("invalid number"));
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            if !digits(self) {
                return Err(self.err("invalid number"));
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            if !digits(self) {
                return Err(self.err("invalid number"));
            }
        }
        if self.keep_numbers {
            return Ok(Value::Raw(self.text[start..self.pos].to_string()));
        }
        self.text[start..self.pos]
            .parse::<f64>()
            .map(Value::Num)
            .map_err(|_| Error {
                pos: start,
                msg: "invalid number",
            })
    }

    fn string(&mut self) -> Result<String, Error> {
        self.pos += 1;
        let mut out = String::new();
        loop {
            let run = self.pos;
            while let Some(c) = self.peek() {
                if c == b'"' || c == b'\\' || c < 0x20 {
                    break;
                }
                self.pos += 1;
            }
            // `run..pos` starts and ends next to ASCII bytes, so it is a
            // valid slice of the UTF-8 source.
            out.push_str(&self.text[run..self.pos]);
            match self.peek() {
                Some(b'"') => {
                    self.pos += 1;
                    return Ok(out);
                }
                Some(b'\\') => {
                    self.pos += 1;
                    self.escape(&mut out)?;
                }
                Some(_) => return Err(self.err("control character in string")),
                None => return Err(self.err("unterminated string")),
            }
        }
    }

    fn escape(&mut self, out: &mut String) -> Result<(), Error> {
        let c = self.peek().ok_or_else(|| self.err("unterminated string"))?;
        self.pos += 1;
        match c {
            b'"' => out.push('"'),
            b'\\' => out.push('\\'),
            b'/' => out.push('/'),
            b'b' => out.push('\u{8}'),
            b'f' => out.push('\u{c}'),
            b'n' => out.push('\n'),
            b'r' => out.push('\r'),
            b't' => out.push('\t'),
            b'u' => {
                let first = self.hex4()?;
                let code = if (0xD800..0xDC00).contains(&first) {
                    // A high surrogate must be followed by `\uDC00..DFFF`.
                    if self.bytes[self.pos..].starts_with(b"\\u") {
                        let save = self.pos;
                        self.pos += 2;
                        let second = self.hex4()?;
                        if (0xDC00..0xE000).contains(&second) {
                            0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00)
                        } else {
                            self.pos = save;
                            0xFFFD
                        }
                    } else {
                        0xFFFD
                    }
                } else {
                    first
                };
                out.push(char::from_u32(code).unwrap_or('\u{FFFD}'));
            }
            _ => return Err(self.err("invalid escape")),
        }
        Ok(())
    }

    fn hex4(&mut self) -> Result<u32, Error> {
        let end = self.pos + 4;
        let digits = self
            .bytes
            .get(self.pos..end)
            .ok_or_else(|| self.err("invalid \\u escape"))?;
        let mut code = 0u32;
        for &d in digits {
            let v = (d as char)
                .to_digit(16)
                .ok_or_else(|| self.err("invalid \\u escape"))?;
            code = code * 16 + v;
        }
        self.pos = end;
        Ok(code)
    }

    fn array(&mut self, depth: usize) -> Result<Value, Error> {
        self.pos += 1;
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(Value::Arr(items));
        }
        loop {
            self.skip_ws();
            items.push(self.value(depth + 1)?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(Value::Arr(items));
                }
                _ => return Err(self.err("expected , or ]")),
            }
        }
    }

    fn object(&mut self, depth: usize) -> Result<Value, Error> {
        self.pos += 1;
        let mut members = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(Value::Obj(members));
        }
        loop {
            self.skip_ws();
            if self.peek() != Some(b'"') {
                return Err(self.err("expected a key"));
            }
            let key = self.string()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return Err(self.err("expected :"));
            }
            self.pos += 1;
            self.skip_ws();
            members.push((key, self.value(depth + 1)?));
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(Value::Obj(members));
                }
                _ => return Err(self.err("expected , or }")),
            }
        }
    }
}

/// The first complete JSON object in a model reply. Fences, chatter before
/// it and anything after it — a remark, a second object — are ignored.
pub fn first_object(reply: &str) -> Result<Value, String> {
    let start = reply.find('{').ok_or("no JSON object in the reply")?;
    let (mut depth, mut in_string, mut escaped) = (0usize, false, false);
    for (at, c) in reply[start..].char_indices() {
        if in_string {
            match c {
                _ if escaped => escaped = false,
                '\\' => escaped = true,
                '"' => in_string = false,
                _ => {}
            }
            continue;
        }
        match c {
            '"' => in_string = true,
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return parse(&reply[start..=start + at])
                        .map_err(|e| format!("not valid JSON: {e}"));
                }
            }
            _ => {}
        }
    }
    Err("the JSON object in the reply is not closed".to_string())
}

impl Value {
    /// A non-negative whole number under `key`, or `None`.
    pub fn num_at(&self, key: &str) -> Option<u64> {
        match self.get(key) {
            Some(Value::Num(n)) if *n >= 0.0 => Some(*n as u64),
            _ => None,
        }
    }
}

pub fn write_str(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

pub fn write(value: &Value, out: &mut String) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Num(n) => {
            if !n.is_finite() {
                out.push_str("null");
            } else if n.fract() == 0.0 && n.abs() < 1e15 {
                out.push_str(&format!("{}", *n as i64));
            } else {
                out.push_str(&format!("{n}"));
            }
        }
        Value::Raw(number) => out.push_str(number),
        Value::Str(s) => write_str(s, out),
        Value::Arr(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write(item, out);
            }
            out.push(']');
        }
        Value::Obj(members) => {
            out.push('{');
            for (i, (key, item)) in members.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_str(key, out);
                out.push(':');
                write(item, out);
            }
            out.push('}');
        }
    }
}

pub fn to_string(value: &Value) -> String {
    let mut out = String::new();
    write(value, &mut out);
    out
}

/// The same value laid out with two spaces to a level, as the agents' own
/// settings files are: used when a file a person also reads and edits is
/// rewritten.
pub fn to_string_pretty(value: &Value) -> String {
    fn go(value: &Value, level: usize, out: &mut String) {
        let pad = |out: &mut String, level: usize| out.push_str(&"  ".repeat(level));
        match value {
            Value::Arr(items) if !items.is_empty() => {
                out.push_str("[\n");
                for (i, item) in items.iter().enumerate() {
                    pad(out, level + 1);
                    go(item, level + 1, out);
                    out.push_str(if i + 1 < items.len() { ",\n" } else { "\n" });
                }
                pad(out, level);
                out.push(']');
            }
            Value::Obj(members) if !members.is_empty() => {
                out.push_str("{\n");
                for (i, (key, item)) in members.iter().enumerate() {
                    pad(out, level + 1);
                    write_str(key, out);
                    out.push_str(": ");
                    go(item, level + 1, out);
                    out.push_str(if i + 1 < members.len() { ",\n" } else { "\n" });
                }
                pad(out, level);
                out.push('}');
            }
            other => write(other, out),
        }
    }
    let mut out = String::new();
    go(value, 0, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let src = r#"{"a":[1,2.5,-3e2,true,false,null],"b":{"c":"x\ny"},"d":""}"#;
        let v = parse(src).unwrap();
        assert_eq!(v.get("b").unwrap().str_at("c"), Some("x\ny"));
        assert_eq!(parse(&to_string(&v)).unwrap(), v);
    }

    #[test]
    fn numbers_can_be_kept_as_written() {
        let src = "[9007199254740993,1e999,1.0,-0,2.50E+3]";
        assert_eq!(to_string(&parse_keeping_numbers(src).unwrap()), src);
        assert!(parse_keeping_numbers("[1.]").is_err());
        assert_eq!(parse("[1.0]").unwrap(), Value::Arr(vec![Value::Num(1.0)]));
    }

    #[test]
    fn unicode_and_escapes() {
        let v = parse(r#""пароль \u00e9 \ud83d\ude00 \ud83d x""#).unwrap();
        assert_eq!(v.as_str(), Some("пароль é 😀 \u{FFFD} x"));
        let mut out = String::new();
        write_str("a\"b\\c\u{1}", &mut out);
        assert_eq!(out, r#""a\"b\\c\u0001""#);
    }

    #[test]
    fn rejects_malformed() {
        for bad in [
            "",
            "{",
            "[1,]",
            "{\"a\"}",
            "tru",
            "\"abc",
            "1 2",
            "{\"a\":1,}",
            "-",
            "1.",
            "\"\\x\"",
        ] {
            assert!(parse(bad).is_err(), "accepted {bad:?}");
        }
    }

    #[test]
    fn depth_is_bounded() {
        let deep = "[".repeat(100_000);
        assert!(parse(&deep).is_err());
    }

    #[test]
    fn the_first_object_is_taken_whatever_follows_it() {
        let reply =
            "Sure:\n{\"a\": {\"b\": \"} not the end {\"}}\n\nNote: {this} is extra. {\"c\": 1}";
        assert_eq!(
            first_object(reply).unwrap().get("a").unwrap().str_at("b"),
            Some("} not the end {")
        );
        assert!(first_object("{\"a\": 1").is_err());
        assert!(first_object("nothing here").is_err());
    }
}
