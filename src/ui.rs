//! `quipu ui`: a window onto one space, in the browser (docs/UI.md
//! part C).
//!
//! A small HTTP server on `127.0.0.1` that answers the read requests of the
//! contract with JSON and hands out the interface's built files. It writes
//! nothing to the space. Three fences stand between the memory and anything
//! else on the machine:
//!
//! - it listens on the loopback address only;
//! - a request must name this server in `Host`, so a page that points its own
//!   name at 127.0.0.1 gets nothing, and an `Origin` it carries must be this
//!   server's too;
//! - a request must carry the key printed at start, kept in a cookie no
//!   other site's request brings along. A browser does send it to other ports
//!   of 127.0.0.1: a known limit, cookies do not tell ports apart.
//!
//! The key is not put in the browser's arguments, which other users of the
//! machine can read: the browser is given a file of the owner's that leads to
//! the address.

use std::collections::HashMap;
use std::fs;
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

use crate::index::{Entry, Index};
use crate::json::{self, Value};
use crate::record::{self, EXCHANGE, SUMMARY, USER_SCOPE, Version};
use crate::search::{self, Query};
use crate::view::View;
use crate::{chain, cli, drain, space, time};

mod erase;
mod keys;
mod models;
mod permissions;
mod resources;
mod settings;
mod store;
mod telegram;

/// Tried first; any free port is taken when it is in use.
const DEFAULT_PORT: u16 = 4780;
/// The server stops after this long without a request (UI.md A.1).
const IDLE_SECS: u64 = 30 * 60;
/// The start of the name of the file that hands the key to the browser.
const OPEN_PAGE: &str = "ui-open-";
/// How long it stays when no browser came for it.
const OPEN_PAGE_SECS: u64 = 5 * 60;
/// A request line and its headers; a browser sends well under this.
const MAX_HEAD: usize = 16 * 1024;
/// The text a person pastes to see what would be stored of it.
const MAX_BODY: usize = 64 * 1024;
const READ_TIMEOUT: Duration = Duration::from_secs(5);
/// The whole of one request, head and body, however slowly it comes.
const REQUEST_DEADLINE: Duration = Duration::from_secs(15);
/// Connections served at once; a browser opens about six.
const MAX_CONNECTIONS: usize = 32;
const COOKIE: &str = "quipu_ui";
/// Spool files read to list the sessions that are not records yet.
const PENDING_FILES: usize = 20_000;
/// A session with an event this recent and no closed turn is running.
const RUNNING_SECS: u64 = 30 * 60;
const DEFAULT_PAGE: usize = 50;
const MAX_PAGE: usize = 200;
const MAX_SEARCH: usize = 50;

/// Where the built interface is looked for, after `--assets` and this.
const ASSETS_ENV: &str = "QUIPU_UI_DIR";

/// The name the page's start-up lines are served under.
const BOOT_SCRIPT: &str = "boot.js";

const REDACT_PATH: &str = "/api/redact";
const REOPEN_PATH: &str = "/api/sessions/reopen";
/// Closed sessions sent to the page; the rest are counted.
const CLOSED_SHOWN: usize = 500;
/// The requests that are sent with POST.
const POSTED: [&str; 35] = [
    REOPEN_PATH,
    "/api/permissions/answer",
    "/api/telegram/connect",
    "/api/telegram/code",
    "/api/telegram/confirm",
    "/api/telegram/notify",
    "/api/telegram/test",
    "/api/telegram/disconnect",
    "/api/records/forget",
    "/api/records/erase-plan",
    "/api/records/erase",
    "/api/records/move",
    "/api/records/restore",
    "/api/agents/install",
    "/api/agents/uninstall",
    "/api/settings/language",
    "/api/settings/writer",
    "/api/settings/second-opinion",
    "/api/settings/pace",
    "/api/settings/deny",
    "/api/settings/start-chars",
    "/api/settings/helper-commands",
    "/api/settings/arrival",
    "/api/index/rebuild",
    "/api/store/rotate",
    "/api/models/chain",
    "/api/models/probe",
    "/api/models/switch",
    "/api/models/key",
    REDACT_PATH,
    "/api/store/check",
    "/api/store/connect",
    "/api/store/keys",
    "/api/store/disconnect",
    "/api/pair/show",
];
/// Days of the hour-by-hour activity and of the calls per day.
const ACTIVITY_DAYS: u64 = 8;
const CALL_DAYS: u64 = 30;

const NO_ASSETS: &str = "<!doctype html><meta charset=\"utf-8\"><title>Quipu</title>\
<body style=\"font:16px system-ui;margin:48px;max-width:640px\">\
<h1>Quipu is running, the interface files are not here</h1>\
<p>The requests under <code>/api/</code> answer. To get the pages, build them and start again:</p>\
<pre>cd ui &amp;&amp; trunk build --release\nquipu ui --space NAME --assets ui/dist</pre>";

const NO_KEY: &str =
    "This address needs the key. Open the address that `quipu ui` printed when it started.";

struct Request {
    method: String,
    path: String,
    query: Vec<(String, String)>,
    host: String,
    cookie: String,
    /// Sent by a browser with a request of a script and with every POST.
    origin: Option<String>,
    /// What the head says follows it; only the redaction trial sends any.
    content_length: usize,
    body: String,
}

impl Request {
    fn param(&self, name: &str) -> Option<&str> {
        self.query
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }
}

struct Response {
    status: u16,
    kind: &'static str,
    body: Vec<u8>,
    /// Extra header lines, each ending in CRLF.
    extra: String,
}

impl Response {
    fn text(status: u16, body: &str) -> Response {
        Response {
            status,
            kind: "text/plain; charset=utf-8",
            body: body.as_bytes().to_vec(),
            extra: String::new(),
        }
    }

    fn json(status: u16, value: &Value) -> Response {
        Response {
            status,
            kind: "application/json; charset=utf-8",
            body: json::to_string(value).into_bytes(),
            extra: String::new(),
        }
    }
}

/// What went wrong with a request, as the contract's error object.
struct Problem(u16, String);

impl From<io::Error> for Problem {
    fn from(e: io::Error) -> Problem {
        Problem(500, format!("the memory cannot be read: {e}"))
    }
}

type Answer = Result<Value, Problem>;

struct Server {
    space: String,
    dir: PathBuf,
    key: String,
    port: u16,
    assets: Option<PathBuf>,
    /// What a request that changes this machine must carry in its body: a
    /// page of another site cannot read it, so it cannot send one.
    token: String,
    /// One request that changes the store at a time.
    changing: std::sync::Mutex<()>,
    /// Where the agents keep their configuration.
    agents: crate::agents::Roots,
    /// How the owner's bot is reached.
    phone: telegram::Phone,
}

/// The last seven days of agents using the memory, oldest first: per day
/// `[searches that found something, followed by opening one]`, and the
/// prompt reminders sent in that week.
fn recall_json(dir: &Path, now: u64) -> Value {
    let since = now.saturating_sub(7 * 86_400);
    let reminders = std::fs::read_to_string(dir.join(crate::remind::LOG))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split('\t').next()?.parse::<u64>().ok())
        .filter(|&at| at >= since)
        .count();
    obj(vec![
        (
            "days",
            Value::Arr(
                crate::mcp::recall_days(dir, now, 7)
                    .into_iter()
                    .map(|(found, opened)| Value::Arr(vec![n(found), n(opened)]))
                    .collect(),
            ),
        ),
        ("reminders", n(reminders)),
    ])
}

fn obj(members: Vec<(&str, Value)>) -> Value {
    Value::Obj(
        members
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
    )
}

fn s(text: &str) -> Value {
    Value::Str(text.to_string())
}

fn n(number: usize) -> Value {
    Value::Num(number as f64)
}

/// Why a model cannot answer, for the page: `null`, or its kind (`signin`
/// or `key`), when it was seen, what was said, and how to fix it — the
/// command that signs its agent in, or the key that was refused.
fn access_json(locked: Option<&crate::access::Locked>, provider: &str, fix: (&str, &str)) -> Value {
    let Some(l) = locked else {
        return Value::Null;
    };
    let (agent, key) = match provider {
        "claude" => ("Claude Code", fix.1),
        "codex" => ("Codex", fix.1),
        "ollama" => ("", "OLLAMA_API_KEY"),
        "opencode" => ("", "OPENCODE_API_KEY"),
        service => ("", crate::worth::service_secret(service).unwrap_or("")),
    };
    obj(vec![
        ("kind", s(l.lock.word())),
        ("seen", at(l.at)),
        ("said", s(&l.said)),
        ("agent", s(agent)),
        ("command", s(fix.0)),
        ("key", s(key)),
    ])
}

fn at(unix_secs: u64) -> Value {
    Value::Str(time::iso_utc(unix_secs))
}

fn hex_digit(b: u8) -> Option<u8> {
    (b as char).to_digit(16).map(|d| d as u8)
}

/// `%41+b` → `A b`. Bytes that are not UTF-8 afterwards are replaced.
fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' => match (
                bytes.get(i + 1).copied().and_then(hex_digit),
                bytes.get(i + 2).copied().and_then(hex_digit),
            ) {
                (Some(high), Some(low)) => {
                    out.push(high * 16 + low);
                    i += 2;
                }
                _ => out.push(b'%'),
            },
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The request line and the headers that matter, from a request head.
fn parse_head(head: &str) -> Option<Request> {
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let (method, target) = (first.next()?, first.next()?);
    first.next()?.strip_prefix("HTTP/1.")?;
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let mut request = Request {
        method: method.to_string(),
        path: decode(&path.replace('+', "%2B")),
        query: query
            .split('&')
            .filter(|pair| !pair.is_empty())
            .map(|pair| {
                let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
                (decode(name), decode(value))
            })
            .collect(),
        host: String::new(),
        cookie: String::new(),
        origin: None,
        content_length: 0,
        body: String::new(),
    };
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        match name.to_ascii_lowercase().as_str() {
            "host" => request.host = value.trim().to_string(),
            "cookie" => request.cookie = value.trim().to_string(),
            "origin" => request.origin = Some(value.trim().to_string()),
            "content-length" => request.content_length = value.trim().parse().unwrap_or(usize::MAX),
            _ => {}
        }
    }
    Some(request)
}

fn read_request(stream: &mut TcpStream) -> Option<Request> {
    // The read timeout is per read: a client sending a byte at a time would
    // hold a slot for ever without a deadline for the whole request.
    let deadline = std::time::Instant::now() + REQUEST_DEADLINE;
    let read = |stream: &mut TcpStream, buf: &mut [u8]| -> Option<usize> {
        if std::time::Instant::now() > deadline {
            return None;
        }
        match stream.read(buf) {
            Ok(0) | Err(_) => None,
            Ok(got) => Some(got),
        }
    };
    let mut bytes = Vec::new();
    let mut buf = [0u8; 2048];
    let end = loop {
        if let Some(at) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
            break at + 4;
        }
        if bytes.len() > MAX_HEAD {
            return None;
        }
        let got = read(stream, &mut buf)?;
        bytes.extend_from_slice(&buf[..got]);
    };
    let mut request = parse_head(std::str::from_utf8(&bytes[..end]).ok()?)?;
    if request.content_length > MAX_BODY {
        return None;
    }
    let mut body = bytes.split_off(end);
    while body.len() < request.content_length {
        let got = read(stream, &mut buf)?;
        body.extend_from_slice(&buf[..got]);
    }
    body.truncate(request.content_length);
    request.body = String::from_utf8_lossy(&body).into_owned();
    Some(request)
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        303 => "See Other",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        _ => "Internal Server Error",
    }
}

fn send(stream: &mut TcpStream, response: &Response) -> io::Result<()> {
    // Nothing is cached: the pages show a memory that changes. The policy
    // lets the page run its own files and WebAssembly, and nothing from
    // anywhere else.
    let head = format!(
        "HTTP/1.1 {} {}\r\nContent-Type: {}\r\nContent-Length: {}\r\n\
Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n\
X-Frame-Options: DENY\r\nCross-Origin-Resource-Policy: same-origin\r\n\
Content-Security-Policy: default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; \
style-src 'self' 'unsafe-inline'; img-src 'self' data:; connect-src 'self'; \
frame-ancestors 'none'; base-uri 'none'; form-action 'none'\r\n{}Connection: close\r\n\r\n",
        response.status,
        reason(response.status),
        response.kind,
        response.body.len(),
        response.extra
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(&response.body)?;
    stream.flush()
}

/// Equal, in time that does not depend on where they differ.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0, |acc, (x, y)| acc | (x ^ y))
            == 0
}

fn content_type(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "wasm" => "application/wasm",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    }
}

/// The bundler writes the few lines that start the page into the page
/// itself, and the policy sent with every answer runs no script written into
/// a page. So the page is served with those lines moved to a file of their
/// own: `(page, script)`. A page without such a block is returned as it is.
fn split_inline_script(html: &str) -> (String, String) {
    const OPEN: &str = "<script type=\"module\">";
    const CLOSE: &str = "</script>";
    let Some(start) = html.find(OPEN) else {
        return (html.to_string(), String::new());
    };
    let body = start + OPEN.len();
    let Some(len) = html[body..].find(CLOSE) else {
        return (html.to_string(), String::new());
    };
    (
        format!(
            "{}<script type=\"module\" src=\"/{BOOT_SCRIPT}\">{}",
            &html[..start],
            &html[body + len..]
        ),
        html[body..body + len].to_string(),
    )
}

/// A path is a name inside the assets folder only when every part of it is
/// a plain file name.
fn plain_path(path: &str) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for part in path.split('/').filter(|p| !p.is_empty()) {
        let plain = !part.starts_with('.')
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'));
        if !plain {
            return None;
        }
        out.push(part);
    }
    Some(out)
}

fn positive(request: &Request, name: &str, default: usize, max: usize) -> Result<usize, Problem> {
    match request.param(name) {
        None | Some("") => Ok(default),
        Some(text) => match text.parse::<usize>() {
            Ok(value) if (1..=max).contains(&value) => Ok(value),
            _ => Err(Problem(
                400,
                format!("{name} takes a number from 1 to {max}"),
            )),
        },
    }
}

/// `before=<written_at>`: the Unix second it names.
fn before(request: &Request) -> Result<Option<u64>, Problem> {
    match request.param("before") {
        None | Some("") => Ok(None),
        Some(text) => time::parse_iso_utc(text).map(Some).ok_or_else(|| {
            Problem(
                400,
                "before takes a time like 2026-11-24T09:12:40Z".to_string(),
            )
        }),
    }
}

/// The first `limit` of `sorted` (newest first) written before `before`,
/// then every further one of the same second as the last: a page ends on a
/// whole second, so the next page, which starts before it, misses nothing.
fn page(sorted: &[Entry], before: Option<u64>, limit: usize) -> (&[Entry], Option<u64>) {
    let second = |e: &Entry| e.meta.hlc / 1000;
    let from = sorted.partition_point(|e| before.is_some_and(|b| second(e) >= b));
    let rest = &sorted[from..];
    if rest.len() <= limit {
        return (rest, None);
    }
    let last = second(&rest[limit - 1]);
    let end = limit + rest[limit..].partition_point(|e| second(e) == last);
    if end == rest.len() {
        (rest, None)
    } else {
        (&rest[..end], Some(last))
    }
}

impl Server {
    fn index(&self) -> io::Result<Index> {
        Index::open(&self.dir)
    }

    /// An answer from the index, which is repaired when a file of it is
    /// damaged (see [`Index::ask`]).
    fn reading(&self, mut answer: impl FnMut(&Index) -> Answer) -> Answer {
        self.index()?.ask_or(|index| answer(index))
    }

    /// Every live record, newest first.
    fn live(index: &Index) -> io::Result<Vec<Entry>> {
        let mut entries = index.current()?;
        entries.retain(|e| !e.meta.deleted);
        entries.sort_by_key(|e| (std::cmp::Reverse(e.meta.hlc), e.meta.id));
        Ok(entries)
    }

    fn views(
        index: &Index,
        entries: &[Entry],
        replaced: &HashMap<u128, u128>,
    ) -> io::Result<Vec<Value>> {
        entries
            .iter()
            .map(|e| {
                let record = index.read(e)?;
                Ok(View {
                    record: &record,
                    found_by: None,
                    replaced_by: replaced.get(&record.id).copied(),
                }
                .json())
            })
            .collect()
    }

    fn status(&self) -> Answer {
        let now = time::now_secs();
        let health = drain::Health::of(&self.dir);
        let day = drain::calls_since(&self.dir, &time::iso_utc(now.saturating_sub(86_400)));
        // A store that cannot be read is said under `store`.
        let written = self
            .index()
            .and_then(|index| index.written_since(now.saturating_sub(86_400) * 1000))
            .unwrap_or(0);
        let pending = drain::pending(&self.dir, PENDING_FILES);
        let oldest = pending
            .iter()
            .filter(|p| !p.parked)
            .map(|p| p.first_at)
            .min();
        let models = health.chain.report(now);
        let queue = crate::pace::Queue::of(&self.dir, &health, now);
        // Imported sessions go on when nothing live waits.
        let old_sessions = crate::old_sessions::waiting(&self.dir);

        let mut problems: Vec<Value> = health
            .problems
            .iter()
            .map(|what| obj(vec![("what", s(what)), ("action", Value::Null)]))
            .collect();
        let mut problem = |what: String, action: Option<&str>| {
            problems.push(obj(vec![
                ("what", Value::Str(what)),
                ("action", action.map_or(Value::Null, s)),
            ]))
        };
        // One that waits for its own limit is in order.
        let none_ready = models
            .iter()
            .all(|m| m.condition != chain::Condition::Ready && !m.resting || m.access.is_some());
        if let Some(warning) = queue.warning(now) {
            problem(warning, None);
        }
        let waiting = health.wait_for_model();
        if waiting > 0 && models.is_empty() {
            problem(
                format!(
                    "No model is connected, so {} captured event(s) are waiting and only what was asked and answered is being recorded.",
                    waiting
                ),
                Some("models"),
            );
        } else if waiting > 0 && none_ready {
            problem(
                format!(
                    "No model can be reached, so {} captured event(s) are waiting and only what was asked and answered is being recorded.",
                    waiting
                ),
                Some("models"),
            );
        }
        if health.parked > 0 {
            problem(
                format!(
                    "{} session(s) could not be turned into records and were set aside.",
                    health.parked
                ),
                Some("retry_parked"),
            );
        }

        if let Some(line) = day.unknown_openings() {
            problem(line, None);
        }
        if let Some(line) = drain::Calls::lost_rules(&self.dir, now) {
            problem(line, None);
        }
        let unfinished = crate::hook::closed(&self.dir)
            .iter()
            .filter(|c| c.why == crate::hook::Why::Unfinished)
            .count();
        if unfinished > 0 {
            problem(
                format!(
                    "{unfinished} session(s) are closed because a call could not be checked. They are listed in Security."
                ),
                Some("security"),
            );
        }

        let store = match self.index().and_then(|mut index| {
            let live = index.ask(|index| Self::live(index))?;
            Ok((index, live))
        }) {
            Ok((mut index, live)) => {
                let mut projects: Vec<u64> = live
                    .iter()
                    .map(|e| e.meta.project)
                    .filter(|&p| p != search::project_hash(USER_SCOPE))
                    .collect();
                projects.sort_unstable();
                projects.dedup();
                let (runs, tail) = index.shape();
                if let Ok(open) = index.ask(|index| crate::heads::open(&self.dir, index))
                    && !open.is_empty()
                {
                    problem(
                        format!(
                            "{} record(s) were edited on two machines at once. The later edit is current and both are kept: {}.",
                            open.len(),
                            open.iter()
                                .map(|p| format!("#{}", record::short_id(p.id)))
                                .collect::<Vec<_>>()
                                .join(", ")
                        ),
                        None,
                    );
                }
                if index.damaged > 0 {
                    problem(
                        format!(
                            "{} part(s) of the log are damaged and were read only in part.",
                            index.damaged
                        ),
                        // The index may hold the last good copy.
                        None,
                    );
                }
                let (summary, exchange) = (search::kind_hash(SUMMARY), search::kind_hash(EXCHANGE));
                obj(vec![
                    (
                        "records",
                        n(live
                            .iter()
                            .filter(|e| e.meta.kind != summary && e.meta.kind != exchange)
                            .count()),
                    ),
                    // What a space that writes without a model holds instead.
                    (
                        "exchanges",
                        n(live.iter().filter(|e| e.meta.kind == exchange).count()),
                    ),
                    ("projects", n(projects.len())),
                    ("index_files", n(runs)),
                    ("segments_not_indexed", n(tail)),
                    ("damaged", n(index.damaged)),
                ])
            }
            Err(e) => {
                problem(format!("The store cannot be read: {e}."), Some("reindex"));
                Value::Null
            }
        };

        // `null` for a space that stays on this machine.
        let sync = crate::sync::standing(&self.dir).map_or(Value::Null, |standing| {
            if let Some(why) = &standing.problem {
                problem(format!("Sync is set up wrongly: {why}."), None);
            } else if !standing.paired {
                problem(
                    "A store is named but this machine has no key for it: run quipu pair show, or quipu pair join.".to_string(),
                    None,
                );
            }
            obj(vec![
                ("store", s(&standing.store)),
                ("paired", Value::Bool(standing.paired)),
                (
                    "other_machines",
                    Value::Arr(
                        standing
                            .others
                            .iter()
                            .map(|m| Value::Str(format!("{m:016x}")))
                            .collect(),
                    ),
                ),
                ("last_cycle_at", standing.last_cycle.map_or(Value::Null, at)),
            ])
        });
        let machine = space::read_config(&self.dir).map_or(0, |c| c.machine_id);
        Ok(obj(vec![
            ("space", s(&self.space)),
            ("machine", Value::Str(format!("{machine:016x}"))),
            (
                "platforms",
                Value::Obj(
                    crate::sync::platforms(&self.dir, machine)
                        .into_iter()
                        .map(|(id, os)| (id, Value::Str(os)))
                        .collect(),
                ),
            ),
            ("recall", recall_json(&self.dir, now)),
            (
                "capture",
                obj(vec![
                    ("waiting", n(health.waiting)),
                    ("oldest_waiting_at", oldest.map_or(Value::Null, at)),
                    ("parked", n(health.parked)),
                ]),
            ),
            (
                "compression",
                obj(vec![
                    (
                        "last_24h",
                        obj(vec![
                            ("records", n(written)),
                            ("calls", Value::Num(day.calls as f64)),
                            ("input_tokens", Value::Num(day.input_tokens as f64)),
                            ("cached_tokens", Value::Num(day.cached_tokens as f64)),
                            ("output_tokens", Value::Num(day.output_tokens as f64)),
                            ("failed_rounds", Value::Num(day.failed as f64)),
                        ]),
                    ),
                    (
                        "second_opinion",
                        health.judge.as_ref().map_or(Value::Null, |judge| {
                            obj(vec![
                                ("name", s(&judge.name)),
                                ("judged", Value::Num(day.judged as f64)),
                                ("doubted", Value::Num(day.doubted as f64)),
                                (
                                    "access",
                                    access_json(
                                        crate::access::known(&self.dir, "second_opinion").as_ref(),
                                        judge.name.split(':').next().unwrap_or(""),
                                        ("", ""),
                                    ),
                                ),
                            ])
                        }),
                    ),
                ]),
            ),
            (
                "models",
                Value::Arr(
                    models
                        .iter()
                        .map(|m| {
                            let mut members = vec![
                                ("name", s(&m.name)),
                                ("role", s(&m.role)),
                                (
                                    "state",
                                    s(match m.condition {
                                        chain::Condition::Ready => "ready",
                                        chain::Condition::Waiting => "waiting",
                                        chain::Condition::SwitchedOff => "switched_off",
                                    }),
                                ),
                            ];
                            if m.until > 0 {
                                members.push(("until", at(m.until)));
                            }
                            members.push(("calls_this_hour", n(m.calls_this_hour)));
                            members.push((
                                "hourly_limit",
                                if m.limits.hourly > 0 {
                                    n(m.limits.hourly)
                                } else {
                                    Value::Null
                                },
                            ));
                            members.push(("calls_today", n(m.calls_today)));
                            members.push((
                                "daily_limit",
                                if m.limits.daily > 0 {
                                    n(m.limits.daily)
                                } else {
                                    Value::Null
                                },
                            ));
                            members.push(("resting", Value::Bool(m.resting)));
                            members.push(("detail", s(&m.detail)));
                            if m.failed_at > 0 {
                                members.push(("failed_at", at(m.failed_at)));
                            }
                            if let Some(l) = &m.limit {
                                let mut limit = vec![
                                    ("window", s(&l.window)),
                                    ("seconds", n(crate::limit::length(&l.window) as usize)),
                                    ("link", s(&l.link)),
                                ];
                                if l.resets_at > 0 {
                                    limit.push(("resets_at", at(l.resets_at)));
                                }
                                members.push(("limit", obj(limit)));
                            }
                            members.push((
                                "access",
                                access_json(m.access.as_ref(), &m.provider, m.fix),
                            ));
                            obj(members)
                        })
                        .collect(),
                ),
            ),
            ("writer", s(health.writer.as_str())),
            (
                "queue",
                obj(vec![
                    ("events", n(queue.events)),
                    ("since", queue.since.map_or(Value::Null, at)),
                    ("goes_on", queue.goes_on.map_or(Value::Null, at)),
                    ("limited", Value::Bool(queue.limited)),
                    ("behind", Value::Bool(queue.behind)),
                    ("pace", n(health.pace.minutes as usize)),
                    ("old_sessions", n(old_sessions)),
                    (
                        "old_sessions_stop",
                        Value::Str(format!(
                            "quipu import sessions claude --space {} --cancel",
                            self.space
                        )),
                    ),
                ]),
            ),
            ("store", store),
            ("sync", sync),
            ("problems", Value::Arr(problems)),
        ]))
    }

    fn projects(&self, index: &Index) -> Answer {
        let names: HashMap<u64, String> = index
            .projects()?
            .into_iter()
            .map(|(name, _)| (search::project_hash(&name), name))
            .collect();
        let summary = search::kind_hash(SUMMARY);
        let exchange = search::kind_hash(EXCHANGE);
        // key → (records, sessions, newest clock)
        let mut found: HashMap<u64, (usize, usize, u64)> = HashMap::new();
        for e in Self::live(index)? {
            if e.meta.kind == exchange {
                continue;
            }
            let row = found.entry(e.meta.project).or_default();
            if e.meta.kind == summary {
                row.1 += 1;
            } else {
                row.0 += 1;
            }
            row.2 = row.2.max(e.meta.hlc);
        }
        found.remove(&search::project_hash(USER_SCOPE));
        let mut rows: Vec<(String, (usize, usize, u64))> = found
            .into_iter()
            .map(|(hash, row)| (names.get(&hash).cloned().unwrap_or_default(), row))
            .collect();
        rows.sort_by(|a, b| (b.1.2, &a.0).cmp(&(a.1.2, &b.0)));
        Ok(obj(vec![(
            "projects",
            Value::Arr(
                rows.into_iter()
                    .map(|(key, (records, sessions, newest))| {
                        obj(vec![
                            ("key", Value::Str(key)),
                            ("records", n(records)),
                            ("sessions", n(sessions)),
                            ("last_written_at", at(newest / 1000)),
                        ])
                    })
                    .collect(),
            ),
        )]))
    }

    /// Every live record as one short row, for the map of the memory:
    /// `[project, kind, machine, written, flags, id]`, where the first three
    /// are places in the lists beside it, `written` is Unix seconds, and
    /// `flags` is 1 for out of date plus 2 for doubted. Oldest first.
    fn map(&self, index: &Index) -> Answer {
        let replaced = index.superseded()?;
        let names: HashMap<u64, String> = index
            .projects()?
            .into_iter()
            .map(|(name, _)| (search::project_hash(&name), name))
            .collect();
        let summary = search::kind_hash(SUMMARY);
        let kinds: Vec<u32> = record::KINDS.iter().map(|k| search::kind_hash(k)).collect();
        let mut entries = Self::live(index)?;
        let exchange = search::kind_hash(EXCHANGE);
        entries.retain(|e| e.meta.kind != summary && e.meta.kind != exchange);
        entries.reverse();

        // Projects in the order of their newest record, as `/api/projects`.
        let mut projects: Vec<u64> = Vec::new();
        for e in entries.iter().rev() {
            if !projects.contains(&e.meta.project) {
                projects.push(e.meta.project);
            }
        }
        let mut machines: Vec<u64> = Vec::new();
        let mut dots = Vec::with_capacity(entries.len());
        for e in &entries {
            let m = &e.meta;
            let machine = machines
                .iter()
                .position(|&x| x == m.machine)
                .unwrap_or_else(|| {
                    machines.push(m.machine);
                    machines.len() - 1
                });
            dots.push(Value::Arr(vec![
                n(projects.iter().position(|&p| p == m.project).unwrap_or(0)),
                // A kind this version does not know is drawn as the last one.
                n(kinds
                    .iter()
                    .position(|&k| k == m.kind)
                    .unwrap_or(kinds.len())),
                n(machine),
                Value::Num((m.hlc / 1000) as f64),
                n(usize::from(replaced.contains_key(&m.id)) + 2 * usize::from(m.weak)),
                Value::Str(record::short_id(m.id)),
            ]));
        }
        Ok(obj(vec![
            (
                "projects",
                Value::Arr(
                    projects
                        .iter()
                        .map(|hash| Value::Str(names.get(hash).cloned().unwrap_or_default()))
                        .collect(),
                ),
            ),
            (
                "kinds",
                Value::Arr(
                    record::KINDS
                        .iter()
                        .copied()
                        .chain(["other"])
                        .map(s)
                        .collect(),
                ),
            ),
            (
                "machines",
                Value::Arr(
                    machines
                        .iter()
                        .map(|m| Value::Str(format!("{m:016x}")))
                        .collect(),
                ),
            ),
            ("dots", Value::Arr(dots)),
        ]))
    }

    /// What an agent is given at the start of a session in a project, as
    /// `quipu context` builds it, with how much of its budget it uses.
    fn block(&self, request: &Request) -> Answer {
        let project = request.param("project").unwrap_or("").to_lowercase();
        let config = space::read_config(&self.dir)?;
        let found = self
            .index()?
            .ask(|index| crate::context::gather(index, &project, &config))?;
        let budget = config.start_chars();
        let block = crate::context::render_within(
            budget,
            &project,
            "",
            "",
            &found.records,
            &found.about_user,
            &|id| found.superseded.contains_key(&id),
            None,
            &found.lately,
            time::now_secs(),
        );
        Ok(obj(vec![
            ("project", Value::Str(project)),
            ("chars", n(block.as_ref().map_or(0, |b| b.chars().count()))),
            ("budget", n(budget)),
            ("block", block.map_or(Value::Null, Value::Str)),
        ]))
    }

    /// Records written per hour and machine over the last days: the week of
    /// squares on the Sessions screen. `hours` are `[hour, machine,
    /// records]`, the hour as Unix seconds of its start; a page lays them
    /// out in its own time zone.
    fn activity(&self, index: &Index) -> Answer {
        let since = time::now_secs().saturating_sub(ACTIVITY_DAYS * 86_400);
        let mut machines: Vec<u64> = Vec::new();
        let mut hours: Vec<(u64, usize, usize)> = Vec::new();
        for e in Self::live(index)? {
            let at = e.meta.hlc / 1000;
            if at < since {
                break;
            }
            let hour = at - at % 3600;
            let machine = machines
                .iter()
                .position(|&m| m == e.meta.machine)
                .unwrap_or_else(|| {
                    machines.push(e.meta.machine);
                    machines.len() - 1
                });
            match hours.iter_mut().find(|h| h.0 == hour && h.1 == machine) {
                Some(found) => found.2 += 1,
                None => hours.push((hour, machine, 1)),
            }
        }
        hours.sort_unstable();
        Ok(obj(vec![
            (
                "machines",
                Value::Arr(
                    machines
                        .iter()
                        .map(|m| Value::Str(format!("{m:016x}")))
                        .collect(),
                ),
            ),
            (
                "hours",
                Value::Arr(
                    hours
                        .into_iter()
                        .map(|(hour, machine, records)| {
                            Value::Arr(vec![Value::Num(hour as f64), n(machine), n(records)])
                        })
                        .collect(),
                ),
            ),
        ]))
    }

    /// Model calls per day and backend over the last thirty days.
    fn calls(&self) -> Answer {
        let since = time::iso_utc(time::now_secs().saturating_sub(CALL_DAYS * 86_400));
        Ok(obj(vec![(
            "days",
            Value::Arr(
                drain::calls_by_day(&self.dir, &since)
                    .into_iter()
                    .map(|d| {
                        obj(vec![
                            ("day", Value::Str(d.day)),
                            ("backend", Value::Str(d.backend)),
                            ("calls", Value::Num(d.calls as f64)),
                            ("input_tokens", Value::Num(d.input_tokens as f64)),
                            ("cached_tokens", Value::Num(d.cached_tokens as f64)),
                            ("output_tokens", Value::Num(d.output_tokens as f64)),
                        ])
                    })
                    .collect(),
            ),
        )]))
    }

    /// Whether this space refuses a repository, by its address.
    fn refused(&self, request: &Request) -> Answer {
        let address = request.param("address").unwrap_or("").trim();
        let config = space::read_config(&self.dir)?;
        // A key is accepted as it is; anything else is read as a remote.
        let key = crate::project::normalize_remote(address).or_else(|| {
            (address.split('/').count() >= 3 && !address.contains(' '))
                .then(|| address.to_lowercase())
        });
        let pattern = key.as_ref().and_then(|key| {
            config
                .deny_remotes
                .iter()
                .find(|p| crate::project::matches(p, key))
        });
        Ok(obj(vec![
            ("key", key.as_deref().map_or(Value::Null, s)),
            ("refused", Value::Bool(pattern.is_some())),
            ("pattern", pattern.map_or(Value::Null, |p| s(p))),
        ]))
    }

    /// `GET /api/closed`: what the space refuses, and the sessions the fence
    /// has closed for it, newest first,
    /// each with its reason and the last thing the memory has of it.
    fn closed(&self, index: &Index) -> Answer {
        use crate::hook::Why;
        let closed = crate::hook::closed(&self.dir);
        let config = space::read_config(&self.dir)?;
        let rules = |list: &[String]| Value::Arr(list.iter().map(|r| s(r)).collect());
        let ids = closed.iter().take(CLOSED_SHOWN);
        let ids = ids.map(|c| c.session.as_str()).collect();
        let origins = crate::coverage::origins(&self.agents.home, &self.space, &ids);
        let mut sessions = Vec::new();
        for c in closed.iter().take(CLOSED_SHOWN) {
            let records = index.by_session(&c.session)?;
            let last = records
                .iter()
                .filter(|r| !r.deleted)
                .max_by_key(|r| (r.kind == SUMMARY, r.hlc));
            let (why, rule) = match &c.why {
                Why::Refused(rule) => ("refused", Some(rule)),
                Why::Unknown => ("unknown", None),
                Why::Checking => ("checking", None),
                Why::Unfinished => ("unfinished", None),
            };
            let origin = origins.get(&c.session);
            let text = |t: Option<&String>| t.map_or(Value::Null, |t| s(t));
            sessions.push(obj(vec![
                ("id", s(&c.session)),
                ("agent", origin.map_or(Value::Null, |o| s(o.agent))),
                ("folder", text(origin.and_then(|o| o.folder.as_ref()))),
                ("name", text(origin.and_then(|o| o.name.as_ref()))),
                ("prompt", text(origin.and_then(|o| o.prompt.as_ref()))),
                (
                    "automatic",
                    Value::Bool(origin.is_some_and(|o| o.automatic)),
                ),
                ("closed_at", at(c.at)),
                ("why", s(why)),
                ("rule", rule.map_or(Value::Null, |r| s(r))),
                ("project", last.map_or(Value::Null, |r| s(&r.project))),
                ("title", last.map_or(Value::Null, |r| s(&r.title))),
            ]));
        }
        Ok(obj(vec![
            ("deny_paths", rules(&config.deny_paths)),
            ("deny_remotes", rules(&config.deny_remotes)),
            ("count", n(closed.len())),
            ("sessions", Value::Arr(sessions)),
        ]))
    }

    /// `POST /api/sessions/reopen`: `id` (the full id). Takes the fence's
    /// marks off one session, as the owner's word.
    fn session_reopen(&self, request: &Request) -> Answer {
        let body = self.changing(request)?;
        let id = body.str_at("id").unwrap_or("");
        let _one = self.changing.lock().unwrap_or_else(|e| e.into_inner());
        if !crate::hook::closed(&self.dir)
            .iter()
            .any(|c| c.session == id)
        {
            return Err(Problem(404, "this session is not closed".into()));
        }
        crate::hook::reopen(&self.dir, id)?;
        Ok(obj(vec![("ok", Value::Bool(true))]))
    }

    /// What the settings screens state as fact.
    fn about(&self) -> Answer {
        let config = space::read_config(&self.dir)?;
        Ok(obj(vec![
            ("version", s(env!("CARGO_PKG_VERSION"))),
            ("space", s(&self.space)),
            ("data_dir", Value::Str(self.dir.display().to_string())),
            ("machine", Value::Str(format!("{:016x}", config.machine_id))),
            ("language", s(config.language())),
            (
                "deny_remotes",
                Value::Arr(config.deny_remotes.iter().map(|p| s(p)).collect()),
            ),
            ("second_opinion", s(&config.second_opinion)),
            (
                "event_retention_days",
                Value::Num(drain::EVENT_RETENTION_DAYS as f64),
            ),
            ("idle_minutes", Value::Num((IDLE_SECS / 60) as f64)),
        ]))
    }

    fn search(&self, request: &Request) -> Answer {
        let text = request.param("q").unwrap_or("").trim();
        if text.is_empty() {
            return Err(Problem(
                400,
                "q is empty: nothing to search for".to_string(),
            ));
        }
        let project = request.param("project").map(str::to_lowercase);
        let query = Query {
            without: None,
            text,
            project: project.as_deref(),
            kind: request.param("kind").filter(|k| !k.is_empty()),
            strict: false,
            limit: positive(request, "limit", 10, MAX_SEARCH)?,
            now_ms: time::now_ms(),
        };
        let keep_replaced = request.param("include_replaced") == Some("true");
        let hits = self.index()?.ask(|index| index.search(&query))?;
        let views: Vec<View> = hits
            .iter()
            .filter(|h| keep_replaced || h.superseded_by.is_none())
            .map(|h| View {
                record: &h.record,
                found_by: Some(h.stage.label()),
                replaced_by: h.superseded_by,
            })
            .collect();
        Ok(crate::view::search_json(text, query.project, &views))
    }

    fn record(&self, index: &Index, wanted: &str) -> Answer {
        let missing = || Problem(404, format!("no single record matches {wanted:?}"));
        if wanted.len() < record::MIN_ID_PREFIX {
            return Err(missing());
        }
        let record = index
            .by_prefix(wanted)?
            .filter(|r| !r.deleted)
            .ok_or_else(missing)?;
        Ok(View {
            record: &record,
            found_by: None,
            replaced_by: index.superseded()?.get(&record.id).copied(),
        }
        .json())
    }

    /// `POST /api/records/forget` and `/restore`: `id` (the full id). Forget
    /// writes a tombstone over the record; restore puts back the version
    /// before the current one, which undoes a forget. Both spread at the
    /// next sync.
    fn record_change(&self, request: &Request, forget: bool) -> Answer {
        let body = self.changing(request)?;
        let id = body
            .str_at("id")
            .and_then(record::parse_id)
            .ok_or_else(|| Problem(400, "which record? give its full id".into()))?;
        let _one = self.changing.lock().unwrap_or_else(|e| e.into_inner());
        let done = if forget {
            crate::heads::forget(&self.dir, id)
        } else {
            crate::heads::restore(&self.dir, id, None)
        };
        let version = done.map_err(|why| Problem(409, why))?;
        crate::sync::start_detached(&self.dir, &self.space);
        Ok(obj(vec![
            ("ok", Value::Bool(true)),
            ("id", Value::Str(record::id_hex(version.id))),
            ("deleted", Value::Bool(version.deleted)),
        ]))
    }

    /// `POST /api/records/move`: `id` (the full id) and `project` (a
    /// repository key). Writes a new version in that project; it spreads at
    /// the next sync. Moving it back the same way undoes it.
    fn record_move(&self, request: &Request) -> Answer {
        let body = self.changing(request)?;
        let id = body
            .str_at("id")
            .filter(|id| record::parse_id(id).is_some())
            .ok_or_else(|| Problem(400, "which record? give its full id".into()))?;
        let project = body
            .str_at("project")
            .filter(|p| !p.is_empty())
            .ok_or_else(|| Problem(400, "which project? give its key".into()))?;
        let _one = self.changing.lock().unwrap_or_else(|e| e.into_inner());
        let version =
            crate::heads::move_record(&self.dir, id, project).map_err(|why| Problem(409, why))?;
        crate::sync::start_detached(&self.dir, &self.space);
        Ok(obj(vec![
            ("ok", Value::Bool(true)),
            ("id", Value::Str(record::id_hex(version.id))),
            ("project", s(&version.project)),
        ]))
    }

    /// Every version of a record the log holds, newest first, each as a
    /// record with `"version"` (what `quipu restore --version` takes) and
    /// `"current"`; and whether two of them were written without knowledge
    /// of each other and nobody has settled it.
    fn history(&self, index: &Index, wanted: &str) -> Answer {
        let missing = || Problem(404, format!("no single record matches {wanted:?}"));
        if wanted.len() < record::MIN_ID_PREFIX {
            return Err(missing());
        }
        let head = index.by_prefix(wanted)?.ok_or_else(missing)?;
        let versions = crate::log::history(&self.dir, head.id)?
            .iter()
            .map(|version| {
                let Value::Obj(mut members) = (View {
                    record: version,
                    found_by: None,
                    replaced_by: None,
                })
                .json() else {
                    return Value::Null;
                };
                members.push(("version".to_string(), Value::Str(version.hlc.to_string())));
                members.push((
                    "current".to_string(),
                    Value::Bool(version.identity() == head.identity()),
                ));
                Value::Obj(members)
            })
            .collect();
        let two_heads = crate::heads::open(&self.dir, index)?
            .iter()
            .any(|pair| pair.id == head.id);
        Ok(obj(vec![
            ("id", Value::Str(record::id_hex(head.id))),
            ("two_heads", Value::Bool(two_heads)),
            ("versions", Value::Arr(versions)),
        ]))
    }

    fn records(&self, index: &Index, request: &Request) -> Answer {
        let replaced = index.superseded()?;
        let keep_replaced = request.param("include_replaced") == Some("true");
        let project = request
            .param("project")
            .map(|p| search::project_hash(&p.to_lowercase()));
        let kind = request.param("kind").filter(|k| !k.is_empty());
        let summary = search::kind_hash(SUMMARY);
        let exchange = search::kind_hash(EXCHANGE);

        let mut entries = Self::live(index)?;
        entries.retain(|e| {
            e.meta.kind != summary
                && e.meta.kind != exchange
                && project.is_none_or(|p| e.meta.project == p)
                && (keep_replaced || !replaced.contains_key(&e.meta.id))
        });
        // How many of each kind there are, before the kind filter: the
        // counts on the filter itself.
        let kinds: Vec<Value> = record::KINDS
            .iter()
            .map(|name| {
                let hash = search::kind_hash(name);
                (name, entries.iter().filter(|e| e.meta.kind == hash).count())
            })
            .filter(|(_, count)| *count > 0)
            .map(|(name, count)| obj(vec![("kind", s(name)), ("count", n(count))]))
            .collect();
        if let Some(kind) = kind {
            let hash = search::kind_hash(kind);
            entries.retain(|e| e.meta.kind == hash);
        }
        let limit = positive(request, "limit", DEFAULT_PAGE, MAX_PAGE)?;
        let (shown, next) = page(&entries, before(request)?, limit);
        Ok(obj(vec![
            ("count", n(shown.len())),
            ("total", n(entries.len())),
            ("kinds", Value::Arr(kinds)),
            ("results", Value::Arr(Self::views(index, shown, &replaced)?)),
            ("next_before", next.map_or(Value::Null, at)),
        ]))
    }

    /// A session as the contract has it. `summary` is its summary record,
    /// `pending` its events that are not records yet.
    fn session(
        index: &Index,
        id: &str,
        summary: Option<&Version>,
        pending: &[&drain::Pending],
        now: u64,
    ) -> io::Result<Value> {
        let records = index.by_session(id)?;
        let written = records.iter().filter(|r| !r.deleted);
        let first_record = written.clone().map(|r| r.hlc / 1000).min();
        let last_record = written.clone().map(|r| r.hlc / 1000).max();
        let first = pending.iter().map(|p| p.first_at).chain(first_record).min();
        let last = pending.iter().map(|p| p.last_at).chain(last_record).max();
        let waiting = pending
            .iter()
            .filter(|p| !p.parked)
            .max_by_key(|p| p.last_at);
        let state = match waiting {
            Some(p) if !p.ended && p.last_at + RUNNING_SECS > now => "running",
            Some(p) if p.open => "unfinished",
            Some(_) => "waiting",
            None if summary.is_none() && pending.iter().any(|p| p.parked) => "parked",
            None => "done",
        };
        let project = summary
            .map(|r| r.project.clone())
            .or_else(|| {
                pending
                    .iter()
                    .map(|p| p.project.clone())
                    .find(|p| !p.is_empty())
            })
            .unwrap_or_default();
        Ok(obj(vec![
            ("id", s(id)),
            ("project", Value::Str(project)),
            (
                "machine",
                summary
                    .or(records.first())
                    .map_or(Value::Null, |r| Value::Str(format!("{:016x}", r.machine))),
            ),
            ("first_at", first.map_or(Value::Null, at)),
            ("last_at", last.map_or(Value::Null, at)),
            ("state", s(state)),
            ("records", n(written.filter(|r| r.kind != SUMMARY).count())),
            (
                "summary",
                summary.map_or(Value::Null, |r| {
                    View {
                        record: r,
                        found_by: None,
                        replaced_by: None,
                    }
                    .json()
                    .get("summary")
                    .cloned()
                    .unwrap_or(Value::Null)
                }),
            ),
        ]))
    }

    fn sessions(&self, index: &Index, request: &Request) -> Answer {
        let now = time::now_secs();
        let project = request.param("project").map(str::to_lowercase);
        let hash = project.as_deref().map(search::project_hash);
        let summary = search::kind_hash(SUMMARY);
        let mut entries = Self::live(index)?;
        entries.retain(|e| e.meta.kind == summary && hash.is_none_or(|p| e.meta.project == p));
        let limit = positive(request, "limit", DEFAULT_PAGE, MAX_PAGE)?;
        let cut = before(request)?;
        let (shown, next) = page(&entries, cut, limit);

        let pending = drain::pending(&self.dir, PENDING_FILES);
        let mut out = Vec::new();
        let mut listed: Vec<String> = Vec::new();
        for e in shown {
            let record = index.read(e)?;
            let own: Vec<&drain::Pending> = pending
                .iter()
                .filter(|p| p.session == record.session)
                .collect();
            out.push(Self::session(
                index,
                &record.session,
                Some(&record),
                &own,
                now,
            )?);
            listed.push(record.session);
        }
        // Sessions with nothing recorded yet have no place in the order of
        // summaries: they lead the first page.
        if cut.is_none() {
            let known: Vec<String> = entries
                .iter()
                .map(|e| index.read(e).map(|r| r.session))
                .collect::<io::Result<_>>()?;
            let mut fresh: Vec<&str> = pending
                .iter()
                .filter(|p| project.as_deref().is_none_or(|key| p.project == key))
                .map(|p| p.session.as_str())
                .filter(|id| !known.iter().any(|k| k == id))
                .collect();
            fresh.dedup();
            fresh.sort_unstable();
            fresh.dedup();
            let mut head = Vec::new();
            for id in fresh {
                let own: Vec<&drain::Pending> =
                    pending.iter().filter(|p| p.session == id).collect();
                let last = own.iter().map(|p| p.last_at).max().unwrap_or(0);
                head.push((last, Self::session(index, id, None, &own, now)?));
            }
            head.sort_by_key(|(last, _)| std::cmp::Reverse(*last));
            out.splice(0..0, head.into_iter().map(|(_, session)| session));
        }
        Ok(obj(vec![
            ("sessions", Value::Arr(out)),
            ("next_before", next.map_or(Value::Null, at)),
        ]))
    }

    fn one_session(&self, index: &Index, id: &str) -> Answer {
        let replaced = index.superseded()?;
        let records: Vec<Version> = index
            .by_session(id)?
            .into_iter()
            .filter(|r| !r.deleted)
            .collect();
        let pending = drain::pending(&self.dir, PENDING_FILES);
        let own: Vec<&drain::Pending> = pending.iter().filter(|p| p.session == id).collect();
        if records.is_empty() && own.is_empty() {
            return Err(Problem(404, format!("no session {id:?}")));
        }
        let summary = records.iter().find(|r| r.kind == SUMMARY);
        Ok(obj(vec![
            (
                "session",
                Self::session(index, id, summary, &own, time::now_secs())?,
            ),
            (
                "records",
                Value::Arr(
                    records
                        .iter()
                        .filter(|r| r.kind != SUMMARY)
                        .map(|record| {
                            View {
                                record,
                                found_by: None,
                                replaced_by: replaced.get(&record.id).copied(),
                            }
                            .json()
                        })
                        .collect(),
                ),
            ),
        ]))
    }

    fn user(&self, index: &Index) -> Answer {
        let replaced = index.superseded()?;
        let scope = search::project_hash(USER_SCOPE);
        let rule = search::kind_hash(record::USER_KINDS[0]);
        let mut entries = Self::live(index)?;
        entries.retain(|e| e.meta.project == scope && !replaced.contains_key(&e.meta.id));
        // Rules first; inside each group the order stays newest first.
        entries.sort_by_key(|e| e.meta.kind != rule);
        Ok(obj(vec![
            ("count", n(entries.len())),
            (
                "results",
                Value::Arr(Self::views(index, &entries, &replaced)?),
            ),
        ]))
    }

    fn api(&self, request: &Request) -> Answer {
        let parts: Vec<&str> = request.path.split('/').filter(|p| !p.is_empty()).collect();
        match parts[1..] {
            ["status"] => self.status(),
            ["projects"] => self.reading(|index| self.projects(index)),
            ["map"] => self.reading(|index| self.map(index)),
            ["block"] => self.block(request),
            ["activity"] => self.reading(|index| self.activity(index)),
            ["calls"] => self.calls(),
            ["refused"] => self.refused(request),
            ["about"] => self.about(),
            ["redact"] => Ok(obj(vec![(
                "text",
                Value::Str(crate::redact::redact(&request.body)),
            )])),
            ["search"] => self.search(request),
            ["records"] => self.reading(|index| self.records(index, request)),
            ["records", "forget"] => self.record_change(request, true),
            ["records", "restore"] => self.record_change(request, false),
            ["records", "move"] => self.record_move(request),
            ["records", "erase-plan"] => self.record_erase(request, false),
            ["records", "erase"] => self.record_erase(request, true),
            ["records", id] => self.reading(|index| self.record(index, id)),
            ["records", id, "history"] => self.reading(|index| self.history(index, id)),
            ["sessions"] => self.reading(|index| self.sessions(index, request)),
            ["sessions", "reopen"] => self.session_reopen(request),
            ["sessions", id] => self.reading(|index| self.one_session(index, id)),
            ["closed"] => self.reading(|index| self.closed(index)),
            ["telegram"] => self.telegram(),
            ["telegram", "connect"] => self.telegram_connect(request),
            ["telegram", "code"] => self.telegram_code(request),
            ["telegram", "confirm"] => self.telegram_confirm(request),
            ["telegram", "notify"] => self.telegram_notify(request),
            ["telegram", "test"] => self.telegram_test(request),
            ["telegram", "disconnect"] => self.telegram_disconnect(request),
            ["user"] => self.reading(|index| self.user(index)),
            ["permissions"] => self.permissions(),
            ["permissions", "answer"] => self.permission_answer(request),
            ["models", "keys"] => self.models_keys(),
            ["models", "available"] => self.models_available(),
            ["models", "chain"] if request.method == "GET" => self.models_chain(),
            ["models", "chain"] => self.models_set_chain(request),
            ["models", "probe"] => self.models_probe(request),
            ["models", "switch"] => self.models_switch(request),
            ["models", "key"] => self.models_key(request),
            ["resources"] => self.resources(),
            ["settings"] => self.settings(),
            ["settings", "language"] => self.settings_language(request),
            ["settings", "writer"] => self.settings_writer(request),
            ["settings", "pace"] => self.settings_pace(request),
            ["settings", "second-opinion"] => self.settings_second_opinion(request),
            ["settings", "deny"] => self.settings_deny(request),
            ["settings", "start-chars"] => self.settings_start_chars(request),
            ["settings", "helper-commands"] => self.settings_helper_commands(request),
            ["settings", "arrival"] => self.settings_arrival(request),
            ["import", "waiting"] => self.import_waiting(),
            ["quality"] => self.quality(),
            ["agents"] => self.agents(),
            ["agents", "install"] => self.agent_change(request, true),
            ["agents", "uninstall"] => self.agent_change(request, false),
            ["index", "rebuild"] => self.rebuild_index(request),
            ["store", "rotate"] => self.store_rotate(request),
            ["store"] => self.store(),
            ["store", "check"] => self.store_check(request),
            ["store", "connect"] => self.store_connect(request),
            ["store", "keys"] => self.store_keys(request),
            ["store", "disconnect"] => self.store_disconnect(request),
            ["pair", "show"] => self.pair_show(request),
            ["machines"] => self.machines(),
            _ => Err(Problem(404, format!("no such request: {}", request.path))),
        }
    }

    fn asset(&self, path: &str) -> Response {
        let Some(dir) = &self.assets else {
            return Response {
                status: 200,
                kind: "text/html; charset=utf-8",
                body: NO_ASSETS.as_bytes().to_vec(),
                extra: String::new(),
            };
        };
        let Some(name) = plain_path(path) else {
            return Response::text(404, "not found");
        };
        let found = |kind: &'static str, body: Vec<u8>| Response {
            status: 200,
            kind,
            body,
            extra: String::new(),
        };
        // A path with no file name in it is a screen of the page itself.
        let is_page = name.extension().is_none() || name == Path::new("index.html");
        if is_page || name == Path::new(BOOT_SCRIPT) {
            let Ok(html) = fs::read_to_string(dir.join("index.html")) else {
                return Response::text(404, "not found");
            };
            let (page, script) = split_inline_script(&html);
            return if is_page {
                found("text/html; charset=utf-8", page.into_bytes())
            } else {
                found("text/javascript; charset=utf-8", script.into_bytes())
            };
        }
        let file = dir.join(name);
        match fs::read(&file) {
            Ok(body) => found(content_type(&file), body),
            Err(_) => Response::text(404, "not found"),
        }
    }

    /// Where this server's copy of the key waits for the browser.
    fn open_page(&self) -> PathBuf {
        self.dir
            .join("state")
            .join(format!("{OPEN_PAGE}{}.html", self.port))
    }

    /// Writes the file the browser is opened with: the owner's alone, it
    /// leads to the address with the key.
    fn write_open_page(&self) -> io::Result<PathBuf> {
        let page = self.open_page();
        if let Some(dir) = page.parent() {
            fs::create_dir_all(dir)?;
        }
        let body = format!(
            "<!doctype html><meta charset=\"utf-8\"><meta name=\"referrer\" content=\"no-referrer\">\
<meta http-equiv=\"refresh\" content=\"0; url=http://127.0.0.1:{}/?key={}&amp;from=file\"><title>Quipu</title>\n",
            self.port, self.key
        );
        crate::newfile::replace_private(&page, &body)?;
        Ok(page)
    }

    /// Whether the request names this server and, if a browser says which
    /// page sent it, that page is this server's.
    fn addressed_here(&self, request: &Request) -> Result<(), &'static str> {
        let hosts = [
            format!("127.0.0.1:{}", self.port),
            format!("localhost:{}", self.port),
        ];
        if !hosts.contains(&request.host) {
            return Err("this server answers only under its own address");
        }
        match &request.origin {
            Some(origin)
                if !hosts
                    .iter()
                    .any(|host| origin.strip_prefix("http://") == Some(host)) =>
            {
                Err("this server answers only its own pages")
            }
            _ => Ok(()),
        }
    }

    fn key_in_address(&self, request: &Request) -> bool {
        request.param("key").is_some_and(|k| same(k, &self.key))
    }

    fn key_in_cookie(&self, request: &Request) -> bool {
        request
            .cookie
            .split(';')
            .filter_map(|pair| pair.trim().split_once('='))
            .any(|(name, value)| name == COOKIE && same(value, &self.key))
    }

    /// One connection: a request and its answer. Only a request with the key
    /// counts as use of the server.
    fn serve(&self, stream: &mut TcpStream, last: &AtomicU64) {
        if let Some(request) = read_request(stream) {
            if self.addressed_here(&request).is_ok()
                && (self.key_in_address(&request) || self.key_in_cookie(&request))
            {
                last.store(time::now_secs(), Ordering::Relaxed);
            }
            let _ = send(stream, &self.answer(&request));
        }
    }

    fn answer(&self, request: &Request) -> Response {
        // Nearly everything reads. A body is taken by the redaction trial,
        // which changes nothing, and by the requests about the store, which
        // do and so ask for the page's token as well (`store.rs`).
        let posted = request.method == "POST" && POSTED.contains(&request.path.as_str());
        if request.method != "GET" && !posted {
            return Response::text(405, "this request is not answered here");
        }
        if let Err(why) = self.addressed_here(request) {
            return Response::text(403, why);
        }
        // The address printed at start carries the key once; from then on it
        // lives in a cookie that scripts cannot read and that no request
        // started by another site brings along.
        if self.key_in_address(request) {
            let cookie = format!(
                "Set-Cookie: {COOKIE}={}; Path=/; HttpOnly; SameSite=Strict\r\n",
                self.key
            );
            // Come from the file the browser was opened with: a redirect
            // would still count as that file's request and leave the cookie
            // behind, so this page moves on by itself. The file has done its
            // work.
            if request.param("from") == Some("file") {
                let _ = fs::remove_file(self.open_page());
                return Response {
                    status: 200,
                    kind: "text/html; charset=utf-8",
                    body: b"<!doctype html><meta charset=\"utf-8\"><meta http-equiv=\"refresh\" content=\"0; url=/\"><title>Quipu</title>".to_vec(),
                    extra: cookie,
                };
            }
            return Response {
                status: 303,
                kind: "text/plain; charset=utf-8",
                body: Vec::new(),
                extra: format!("Location: /\r\n{cookie}"),
            };
        }
        if !self.key_in_cookie(request) {
            return Response::text(403, NO_KEY);
        }
        if request.path == "/api" || request.path.starts_with("/api/") {
            return match self.api(request) {
                Ok(value) => Response::json(200, &value),
                Err(Problem(status, message)) => {
                    Response::json(status, &obj(vec![("error", Value::Str(message))]))
                }
            };
        }
        self.asset(&request.path)
    }
}

/// 128 bits from the operating system, as hex.
#[cfg(unix)]
fn secret_key() -> io::Result<String> {
    let mut bytes = [0u8; 16];
    fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// 128 bits from the operating system, as hex.
#[cfg(windows)]
fn secret_key() -> io::Result<String> {
    #[link(name = "bcrypt")]
    unsafe extern "system" {
        fn BCryptGenRandom(
            algorithm: *mut core::ffi::c_void,
            buffer: *mut u8,
            len: u32,
            flags: u32,
        ) -> i32;
    }
    const USE_SYSTEM_PREFERRED_RNG: u32 = 2;
    let mut bytes = [0u8; 16];
    let status = unsafe {
        BCryptGenRandom(
            std::ptr::null_mut(),
            bytes.as_mut_ptr(),
            bytes.len() as u32,
            USE_SYSTEM_PREFERRED_RNG,
        )
    };
    if status != 0 {
        return Err(io::Error::other("the system gave no random bytes"));
    }
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

/// The built interface: where `--assets` or the environment says, else
/// beside the program, else in the source tree the program was built in.
fn find_assets(named: Option<&str>) -> Option<PathBuf> {
    let beside = crate::drain::own_program().ok().and_then(|exe| {
        let dir = exe.parent()?.to_path_buf();
        Some([dir.join("ui"), dir.join("../../ui/dist")])
    });
    named
        .map(PathBuf::from)
        .or_else(|| std::env::var_os(ASSETS_ENV).map(PathBuf::from))
        .into_iter()
        .chain(beside.into_iter().flatten())
        .find(|dir| dir.join("index.html").is_file())
}

/// Opens a file in the browser. The file, not the address: see the top.
fn browser_command(page: &Path) -> std::process::Command {
    let mut command = if cfg!(target_os = "macos") {
        std::process::Command::new("open")
    } else if cfg!(windows) {
        std::process::Command::new("cmd")
    } else {
        std::process::Command::new("xdg-open")
    };
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Quoted by hand: `cmd` would cut a path at an `&` that is not.
        command.raw_arg(format!("/C start \"\" \"{}\"", page.display()));
    }
    #[cfg(not(windows))]
    command.arg(page);
    command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    command
}

/// `quipu ui --space <name> [--port N] [--assets DIR] [--no-open]`.
pub fn run(args: &[String]) -> i32 {
    let fail = |message: &str| {
        eprintln!("quipu ui: {message}");
        1
    };
    let Some(args) = cli::parse(args) else {
        return fail("a flag is missing its value");
    };
    let dir = match cli::open_space(&args) {
        Ok(dir) => dir,
        Err(code) => return code,
    };
    let wanted = match args.get("port").map(str::parse::<u16>) {
        None => None,
        Some(Ok(port)) if port > 0 => Some(port),
        Some(_) => return fail("--port takes a number from 1 to 65535"),
    };
    let bind = |port: u16| TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, port)));
    let listener = match wanted {
        Some(port) => bind(port),
        None => bind(DEFAULT_PORT).or_else(|_| bind(0)),
    };
    let listener = match listener {
        Ok(listener) => listener,
        Err(e) => return fail(&format!("cannot listen on 127.0.0.1: {e}")),
    };
    let port = match listener.local_addr() {
        Ok(addr) => addr.port(),
        Err(e) => return fail(&format!("cannot listen on 127.0.0.1: {e}")),
    };
    let key = match secret_key() {
        Ok(key) => key,
        Err(e) => return fail(&format!("cannot make a key for this run: {e}")),
    };
    // Housekeeping once, at start; the requests only read.
    if let Ok(mut index) = Index::open(&dir) {
        let _ = index.maintain();
    }
    let server = Arc::new(Server {
        space: args.get("space").unwrap_or("").to_string(),
        dir,
        key,
        port,
        assets: find_assets(args.get("assets")),
        changing: std::sync::Mutex::new(()),
        agents: crate::agents::Roots {
            home: crate::agents::user_home(),
            use_cli: true,
            claude_dir: None,
        },
        phone: telegram::PHONE,
        token: match secret_key() {
            Ok(token) => token,
            Err(e) => {
                eprintln!("quipu ui: {e}");
                return 1;
            }
        },
    });
    let url = format!("http://127.0.0.1:{port}/?key={}", server.key);
    println!("{url}");
    if server.assets.is_none() {
        eprintln!(
            "quipu ui: the interface files were not found; only /api/ answers (see --assets)"
        );
    }
    eprintln!(
        "quipu ui: space {:?}, stops by itself after {} minutes without use; Ctrl-C stops it now",
        server.space,
        IDLE_SECS / 60
    );
    (server.phone.start)(&server.dir, &server.space);
    // What a server that was killed could not take away.
    crate::newfile::sweep(&server.dir.join("state"), IDLE_SECS, |path| {
        !path
            .file_name()
            .is_some_and(|name| name.to_string_lossy().starts_with(OPEN_PAGE))
    });
    if !args.has("no-open") {
        match server.write_open_page() {
            Ok(page) => {
                let _ = browser_command(&page).spawn();
            }
            Err(e) => eprintln!("quipu ui: open the address above yourself ({e})"),
        }
    }

    let last = Arc::new(AtomicU64::new(time::now_secs()));
    {
        let last = Arc::clone(&last);
        let page = server.open_page();
        std::thread::spawn(move || {
            let started = time::now_secs();
            loop {
                std::thread::sleep(Duration::from_secs(20));
                let idle = time::now_secs().saturating_sub(last.load(Ordering::Relaxed));
                if idle >= IDLE_SECS || time::now_secs().saturating_sub(started) >= OPEN_PAGE_SECS {
                    let _ = fs::remove_file(&page);
                }
                if idle >= IDLE_SECS {
                    eprintln!(
                        "quipu ui: not used for {} minutes, stopping",
                        IDLE_SECS / 60
                    );
                    std::process::exit(0);
                }
            }
        });
    }
    let busy = Arc::new(AtomicUsize::new(0));
    for stream in listener.incoming() {
        let Ok(mut stream) = stream else { continue };
        if busy.load(Ordering::Relaxed) >= MAX_CONNECTIONS {
            continue;
        }
        busy.fetch_add(1, Ordering::Relaxed);
        let (server, last, busy) = (Arc::clone(&server), Arc::clone(&last), Arc::clone(&busy));
        std::thread::spawn(move || {
            // The slot is given back whatever happens to this request,
            // a panic included.
            struct Slot(Arc<AtomicUsize>);
            impl Drop for Slot {
                fn drop(&mut self) {
                    self.0.fetch_sub(1, Ordering::Relaxed);
                }
            }
            let _slot = Slot(busy);
            let _ = stream.set_read_timeout(Some(READ_TIMEOUT));
            let _ = stream.set_write_timeout(Some(READ_TIMEOUT));
            server.serve(&mut stream, &last);
        });
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::log;

    pub(super) const KEY: &str = "0123456789abcdef0123456789abcdef";
    pub(super) const TOKEN: &str = "fedcba9876543210fedcba9876543210";

    pub(super) fn server(records: Vec<Version>) -> Server {
        let root = crate::newfile::scratch("ui");
        let dir = space::init_in(&root, "personal").unwrap();
        if !records.is_empty() {
            log::append(&dir, 7, &records).unwrap();
        }
        Server {
            space: "personal".into(),
            dir,
            key: KEY.into(),
            port: 4780,
            assets: None,
            token: TOKEN.into(),
            changing: std::sync::Mutex::new(()),
            agents: crate::agents::Roots {
                home: crate::newfile::scratch("agents-home"),
                use_cli: false,
                claude_dir: None,
            },
            phone: telegram::stand_in(),
        }
    }

    pub(super) fn record(id: u128, secs: u64, kind: &str, project: &str, title: &str) -> Version {
        Version {
            id,
            hlc: secs * 1000,
            machine: 7,
            kind: kind.into(),
            origin: record::CAPTURED.into(),
            project: project.into(),
            session: "s-1".into(),
            title: title.into(),
            what: format!("{title}, in full."),
            ..Version::default()
        }
    }

    fn get(server: &Server, target: &str) -> (u16, Value) {
        let head = format!(
            "GET {target} HTTP/1.1\r\nHost: 127.0.0.1:4780\r\nCookie: a=b; {COOKIE}={KEY}\r\n\r\n"
        );
        let response = server.answer(&parse_head(&head).unwrap());
        let body = String::from_utf8(response.body).unwrap();
        (response.status, json::parse(&body).unwrap_or(Value::Null))
    }

    #[test]
    fn a_request_head_gives_its_path_its_decoded_query_and_its_two_headers() {
        let r = parse_head(
            "GET /api/search?q=staging%20port+now&project=a%2Fb HTTP/1.1\r\nhost: localhost:1\r\nCookie: k=v\r\n\r\n",
        )
        .unwrap();
        assert_eq!((r.method.as_str(), r.path.as_str()), ("GET", "/api/search"));
        assert_eq!(r.param("q"), Some("staging port now"));
        assert_eq!(r.param("project"), Some("a/b"));
        assert_eq!((r.host.as_str(), r.cookie.as_str()), ("localhost:1", "k=v"));
        assert!(parse_head("nonsense\r\n\r\n").is_none());
    }

    #[test]
    fn nothing_is_answered_without_the_right_host_and_the_key() {
        let server = server(Vec::new());
        let ask = |head: &str| server.answer(&parse_head(head).unwrap());
        let no_cookie = ask("GET /api/status HTTP/1.1\r\nHost: 127.0.0.1:4780\r\n\r\n");
        assert_eq!(no_cookie.status, 403);
        let wrong = ask(&format!(
            "GET /api/status HTTP/1.1\r\nHost: 127.0.0.1:4780\r\nCookie: {COOKIE}=nope\r\n\r\n"
        ));
        assert_eq!(wrong.status, 403);
        let other_host = ask(&format!(
            "GET /api/status HTTP/1.1\r\nHost: evil.example:4780\r\nCookie: {COOKIE}={KEY}\r\n\r\n"
        ));
        assert_eq!(other_host.status, 403);
        let post = ask(&format!(
            "POST /api/status HTTP/1.1\r\nHost: 127.0.0.1:4780\r\nCookie: {COOKIE}={KEY}\r\n\r\n"
        ));
        assert_eq!(post.status, 405);
        let entry = ask(&format!(
            "GET /?key={KEY} HTTP/1.1\r\nHost: localhost:4780\r\n\r\n"
        ));
        assert_eq!(entry.status, 303);
        assert!(entry.extra.contains(&format!(
            "{COOKIE}={KEY}; Path=/; HttpOnly; SameSite=Strict"
        )));
        assert_eq!(get(&server, "/api/status").0, 200);
    }

    #[test]
    fn every_screen_is_answered_when_a_file_of_the_index_is_damaged() {
        let server = server(Vec::new());
        for n in 1..=5 {
            let record = Version {
                id: n << 96,
                hlc: 6_000 + n as u64,
                machine: 7,
                kind: SUMMARY.into(),
                project: "github.com/acme/api".into(),
                session: "s1".into(),
                title: "Port".into(),
                ..Version::default()
            };
            log::append(&server.dir, 7, &[record]).unwrap();
        }
        let id = record::id_hex(1 << 96);
        for path in [
            "status",
            "projects",
            "map",
            "activity",
            "records",
            &format!("records/{id}"),
            &format!("records/{id}/history"),
            "sessions",
            "sessions/s1",
            "closed",
            "user",
        ] {
            let target = format!("/api/{path}");
            Index::open(&server.dir).unwrap().maintain().unwrap();
            assert_eq!(server.index().unwrap().shape().0, 1, "there is a file");
            let whole = get(&server, &target);
            assert_eq!(whole.0, 200, "{path}");
            crate::index::damage_runs(&server.dir);
            let repaired = get(&server, &target);
            assert_eq!(repaired.0, 200, "{path}");
            if path != "status" {
                assert_eq!(repaired.1, whole.1, "{path}");
            }
        }
    }

    #[test]
    fn a_request_from_another_origin_is_refused_whatever_it_carries() {
        let server = server(Vec::new());
        let ask = |method: &str, origin: &str| {
            let head = format!(
                "{method} /api/redact HTTP/1.1\r\nHost: 127.0.0.1:4780\r\nCookie: {COOKIE}={KEY}\r\nOrigin: {origin}\r\n\r\n"
            );
            server.answer(&parse_head(&head).unwrap()).status
        };
        // Another port of this machine is another origin, and gets the cookie.
        for origin in [
            "http://127.0.0.1:9000",
            "http://localhost:9000",
            "https://127.0.0.1:4780",
            "http://evil.example",
            "null",
            "",
        ] {
            assert_eq!(ask("POST", origin), 403, "{origin:?}");
            assert_eq!(ask("GET", origin), 403, "{origin:?}");
        }
        for origin in ["http://127.0.0.1:4780", "http://localhost:4780"] {
            assert_eq!(ask("POST", origin), 200, "{origin}");
        }
    }

    #[test]
    fn a_stranger_does_not_keep_an_idle_server_running() {
        let server = server(Vec::new());
        let listener = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0))).unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = Server { port, ..server };
        let last = AtomicU64::new(0);
        let ask = |head: String| {
            let mut client = TcpStream::connect(("127.0.0.1", port)).unwrap();
            client.write_all(head.as_bytes()).unwrap();
            let (mut stream, _) = listener.accept().unwrap();
            server.serve(&mut stream, &last);
            drop(stream);
            let mut reply = String::new();
            client.read_to_string(&mut reply).unwrap();
            reply
        };
        let host = format!("Host: 127.0.0.1:{port}");
        for head in [
            format!("GET /api/about HTTP/1.1\r\n{host}\r\n\r\n"),
            format!("GET /?key=nope HTTP/1.1\r\n{host}\r\n\r\n"),
            format!(
                "GET /api/about HTTP/1.1\r\n{host}\r\nCookie: {COOKIE}={KEY}\r\nOrigin: http://127.0.0.1:1\r\n\r\n"
            ),
        ] {
            assert!(ask(head).starts_with("HTTP/1.1 403"));
            assert_eq!(last.load(Ordering::Relaxed), 0);
        }
        let reply = ask(format!(
            "GET /api/about HTTP/1.1\r\n{host}\r\nCookie: {COOKIE}={KEY}\r\n\r\n"
        ));
        assert!(reply.starts_with("HTTP/1.1 200"), "{reply}");
        assert!(last.load(Ordering::Relaxed) > 0);
    }

    #[test]
    fn the_key_is_not_in_the_browser_s_arguments_and_the_page_that_holds_it_goes() {
        let server = server(Vec::new());
        let page = server.write_open_page().unwrap();
        assert!(page.starts_with(&server.dir));
        let written = fs::read_to_string(&page).unwrap();
        let address = format!("http://127.0.0.1:4780/?key={KEY}&amp;from=file");
        assert!(written.contains(&address), "{written}");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&page).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        let command = browser_command(&page);
        for arg in command.get_args() {
            assert!(!arg.to_string_lossy().contains(KEY), "{arg:?}");
        }
        // The browser arrives: it gets the cookie on a page that moves on by
        // itself, and the file is gone.
        let head = format!("GET /?key={KEY}&from=file HTTP/1.1\r\nHost: 127.0.0.1:4780\r\n\r\n");
        let answer = server.answer(&parse_head(&head).unwrap());
        assert_eq!(answer.status, 200);
        assert!(answer.extra.contains("SameSite=Strict"));
        assert!(
            String::from_utf8(answer.body)
                .unwrap()
                .contains("content=\"0; url=/\"")
        );
        assert!(!page.exists());
    }

    #[test]
    fn records_page_by_time_and_carry_the_counts_of_their_kinds() {
        let server = server(vec![
            record(1, 100, "decision", "github.com/a/b", "one"),
            record(2, 200, "bugfix", "github.com/a/b", "two"),
            record(3, 200, "bugfix", "github.com/a/b", "three"),
            record(4, 300, "decision", "github.com/c/d", "four"),
            record(5, 400, SUMMARY, "github.com/a/b", "a summary"),
        ]);
        let (status, first) = get(&server, "/api/records?project=github.com/a/b&limit=1");
        assert_eq!(status, 200);
        // The page was asked for one record and ends on a whole second.
        assert_eq!(first.num_at("count"), Some(2));
        assert_eq!(first.num_at("total"), Some(3));
        let next = first.str_at("next_before").unwrap().to_string();
        let (_, second) = get(
            &server,
            &format!("/api/records?project=github.com/a/b&limit=1&before={next}"),
        );
        let titles: Vec<&str> = second
            .get("results")
            .and_then(Value::as_array)
            .unwrap()
            .iter()
            .filter_map(|r| r.str_at("title"))
            .collect();
        assert_eq!(titles, ["one"]);
        assert_eq!(second.get("next_before"), Some(&Value::Null));
        let kinds = json::to_string(first.get("kinds").unwrap());
        assert_eq!(
            kinds,
            r#"[{"kind":"decision","count":1},{"kind":"bugfix","count":2}]"#
        );
        assert_eq!(get(&server, "/api/records?limit=0").0, 400);
        assert_eq!(get(&server, "/api/records?before=yesterday").0, 400);
    }

    #[test]
    fn the_page_connects_a_bot_and_every_change_needs_the_token() {
        let server = server(Vec::new());
        let post = |path: &str, body: String| {
            let head = format!(
                "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:4780\r\nCookie: {COOKIE}={KEY}\r\nContent-Length: {}\r\n\r\n",
                body.len()
            );
            let mut request = parse_head(&head).unwrap();
            request.body = body;
            let response = server.answer(&request);
            let text = String::from_utf8(response.body).unwrap();
            (response.status, text)
        };
        // Made while the test runs: no key is written here.
        let key = |first: char| format!("{first}{}:{}", "1".repeat(8), "a".repeat(35));
        let with_token = |fields: &str| format!("{{\"token\":\"{TOKEN}\"{fields}}}");
        let paths: Vec<&str> = POSTED
            .into_iter()
            .filter(|p| p.starts_with("/api/telegram/"))
            .collect();
        assert_eq!(paths.len(), 6);
        for path in &paths {
            let body = format!("{{\"key\":\"{}\",\"yes\":true,\"on\":false}}", key('1'));
            assert_eq!(post(path, body).0, 403, "{path} without the token");
            let get = get(&server, path).0;
            assert_eq!(get, 405, "{path} by GET");
        }
        assert!(!server.dir.join("telegram.json").exists());

        let shown = || get(&server, "/api/telegram").1;
        assert_eq!(shown().str_at("state"), Some("off"));
        for (first, word) in [('4', "key"), ('5', "used"), ('6', "network")] {
            let fields = format!(",\"key\":\"{}\"", key(first));
            let (status, text) = post("/api/telegram/connect", with_token(&fields));
            assert_eq!(status, 400, "{text}");
            assert_eq!(text, format!("{{\"error\":\"{word}\"}}"));
        }
        let (status, text) = post("/api/telegram/test", with_token(""));
        assert_eq!((status, text.as_str()), (400, "{\"error\":\"off\"}"));

        let mut answers = String::new();
        let mut ok = |path: &str, fields: &str| {
            let (status, text) = post(path, with_token(fields));
            assert_eq!(status, 200, "{path}: {text}");
            answers += &text;
            json::parse(&text).unwrap()
        };
        let fields = format!(",\"key\":\"{}\"", key('1'));
        let v = ok("/api/telegram/connect", &fields);
        assert_eq!(v.str_at("state"), Some("code"));
        assert_eq!(v.str_at("bot"), Some("acme_bot"));
        let code = v.str_at("code").unwrap().to_string();
        assert_eq!(code.len(), 6);
        let v = ok("/api/telegram/code", "");
        assert_ne!(v.str_at("code"), Some(code.as_str()));
        let v = ok("/api/telegram/confirm", ",\"yes\":true");
        assert_eq!(v.str_at("state"), Some("code"), "nobody to confirm");
        crate::telegram::tests::connect_owner(&server.dir, "en");
        let v = ok("/api/telegram/notify", ",\"on\":false");
        assert_eq!(v.get("notify"), Some(&Value::Bool(false)));
        ok("/api/telegram/test", "");
        assert_eq!(shown().str_at("state"), Some("on"));
        let v = ok("/api/telegram/disconnect", "");
        assert_eq!(v.str_at("state"), Some("off"));
        assert!(!answers.contains(&"a".repeat(35)), "{answers}");
        assert!(!answers.contains("4200000001"), "{answers}");
    }

    #[test]
    fn the_page_lists_closed_sessions_and_opens_one() {
        let server = server(vec![record(1, 100, "config", "github.com/a/b", "the port")]);
        let config = server.dir.join(space::CONFIG_FILE);
        let text = fs::read_to_string(&config).unwrap();
        fs::write(
            &config,
            format!("{text}\ndeny_remotes = github.com/acme/*\n"),
        )
        .unwrap();
        let denied = server.dir.join(crate::hook::DENIED_DIR);
        fs::create_dir_all(&denied).unwrap();
        let rule = "deny_remotes = github.com/acme/*";
        let mark = format!("at = 2026-01-02T03:04:05Z\nrule = {rule}\n");
        fs::write(denied.join("s-1"), mark).unwrap();
        fs::write(denied.join("s-2"), "").unwrap();
        let projects = server.agents.home.join(".claude/projects/acme");
        fs::create_dir_all(&projects).unwrap();
        let line = r#"{"type":"user","cwd":"/code/acme","message":{"role":"user","content":"fix the port"}}"#;
        fs::write(projects.join("s-2.jsonl"), line).unwrap();
        let listed = || get(&server, "/api/closed").1;
        let list = listed();
        assert_eq!(list.num_at("count"), Some(2));
        let two = &list.get("sessions").unwrap().as_array().unwrap()[0];
        assert_eq!(two.str_at("prompt"), Some("fix the port"));
        assert_eq!(two.str_at("folder"), Some("/code/acme"));
        assert_eq!(two.str_at("agent"), Some("claude"));
        let one = list.get("sessions").unwrap().as_array().unwrap()[1].clone();
        assert_eq!(one.str_at("id"), Some("s-1"));
        assert_eq!(one.str_at("rule"), Some(rule));
        assert_eq!(one.str_at("title"), Some("the port"));
        let open = |body: String| {
            let head = format!(
                "POST {REOPEN_PATH} HTTP/1.1\r\nHost: 127.0.0.1:4780\r\nCookie: {COOKIE}={KEY}\r\nContent-Length: {}\r\n\r\n",
                body.len()
            );
            let mut request = parse_head(&head).unwrap();
            request.body = body;
            server.answer(&request).status
        };
        assert_ne!(open("{\"id\":\"s-1\"}".into()), 200, "needs the token");
        let with_token = |id: &str| format!("{{\"token\":\"{TOKEN}\",\"id\":\"{id}\"}}");
        assert_eq!(open(with_token("s-9")), 404);
        assert_eq!(listed().num_at("count"), Some(2));
        assert_eq!(open(with_token("s-1")), 200);
        assert_eq!(listed().num_at("count"), Some(1));
    }

    #[test]
    fn the_page_forgets_a_record_and_brings_it_back() {
        let id = 0xaaaa_0000_0000_0000_0000_0000_0000_0001u128;
        let server = server(vec![record(
            id,
            100,
            "config",
            "github.com/a/b",
            "staging port is 6432",
        )]);
        let full = record::id_hex(id);
        let change = |path: &str, body: String| {
            let head = format!(
                "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:4780\r\nCookie: {COOKIE}={KEY}\r\nContent-Length: {}\r\n\r\n",
                body.len()
            );
            let mut request = parse_head(&head).unwrap();
            request.body = body;
            server.answer(&request).status
        };
        let with_token = |id: &str| format!("{{\"token\":\"{TOKEN}\",\"id\":\"{id}\"}}");

        assert_eq!(
            change("/api/records/forget", format!("{{\"id\":\"{full}\"}}")),
            403,
            "no token"
        );
        assert_eq!(change("/api/records/forget", with_token("nonsense")), 400);
        assert_eq!(get(&server, "/api/records/aaaa0000").0, 200);

        assert_eq!(change("/api/records/forget", with_token(&full)), 200);
        assert_eq!(
            get(&server, "/api/records/aaaa0000").0,
            404,
            "gone from the page"
        );
        assert_eq!(
            change("/api/records/forget", with_token(&full)),
            409,
            "already forgotten"
        );

        assert_eq!(change("/api/records/restore", with_token(&full)), 200);
        assert_eq!(get(&server, "/api/records/aaaa0000").0, 200, "back again");

        let move_to = |project: &str| {
            change(
                "/api/records/move",
                format!("{{\"token\":\"{TOKEN}\",\"id\":\"{full}\",\"project\":\"{project}\"}}"),
            )
        };
        assert_eq!(move_to(""), 400, "no project");
        assert_eq!(move_to("github.com/a/other"), 200);
        assert_eq!(
            get(&server, "/api/records/aaaa0000").1.str_at("project"),
            Some("github.com/a/other")
        );
        assert_eq!(move_to("github.com/a/other"), 409, "already there");
    }

    #[test]
    fn projects_sessions_one_record_and_search_answer_the_contract() {
        let server = server(vec![
            record(
                0xaaaa_0000_0000_0000_0000_0000_0000_0001,
                100,
                "config",
                "github.com/a/b",
                "staging port is 6432",
            ),
            record(2, 400, SUMMARY, "github.com/a/b", "a summary"),
            record(3, 500, "preference", USER_SCOPE, "answer in Russian"),
        ]);
        let (_, projects) = get(&server, "/api/projects");
        assert_eq!(
            json::to_string(&projects),
            r#"{"projects":[{"key":"github.com/a/b","records":1,"sessions":1,"last_written_at":"1970-01-01T00:06:40Z"}]}"#
        );
        let (_, sessions) = get(&server, "/api/sessions");
        let session = &sessions.get("sessions").and_then(Value::as_array).unwrap()[0];
        assert_eq!(session.str_at("id"), Some("s-1"));
        assert_eq!(session.str_at("state"), Some("done"));
        assert_eq!(session.str_at("first_at"), Some("1970-01-01T00:01:40Z"));
        // The rule about the user was written in the same session.
        assert_eq!(session.num_at("records"), Some(2));
        let (status, one) = get(&server, "/api/sessions/s-1");
        assert_eq!(status, 200);
        assert_eq!(
            one.get("records").and_then(Value::as_array).unwrap().len(),
            2
        );
        assert_eq!(get(&server, "/api/sessions/none").0, 404);

        let (status, found) = get(&server, "/api/records/aaaa0000");
        assert_eq!(
            (status, found.str_at("title")),
            (200, Some("staging port is 6432"))
        );
        assert_eq!(get(&server, "/api/records/aaaa").0, 404);
        assert_eq!(get(&server, "/api/records/ffffffff").0, 404);

        let (_, hits) = get(&server, "/api/search?q=staging+port");
        assert_eq!(hits.num_at("count"), Some(1));
        assert_eq!(get(&server, "/api/search?q=").0, 400);
        let (_, map) = get(&server, "/api/map");
        assert_eq!(
            json::to_string(&map).replace(&json::to_string(map.get("kinds").unwrap()), "[]"),
            r#"{"projects":["@user","github.com/a/b"],"kinds":[],"machines":["0000000000000007"],"dots":[[1,5,0,100,0,"aaaa0000"],[0,9,0,500,0,"00000000"]]}"#
        );
        let (_, user) = get(&server, "/api/user");
        assert_eq!(user.num_at("count"), Some(1));
        assert_eq!(get(&server, "/api/nothing").0, 404);
    }

    #[test]
    fn the_block_the_activity_the_calls_and_the_settings_facts_are_answered() {
        let now = time::now_secs();
        let server = server(vec![
            record(
                1,
                now - 30,
                "config",
                "github.com/a/b",
                "staging port is 6432",
            ),
            record(2, now - 20, "preference", USER_SCOPE, "answer in Russian"),
        ]);
        fs::write(
            server.dir.join(space::CONFIG_FILE),
            "machine_id = 7\ndeny_remotes = github.com/acme-corp/*\n",
        )
        .unwrap();
        fs::create_dir_all(server.dir.join("state")).unwrap();
        fs::write(
            server.dir.join("state/calls.jsonl"),
            format!(
                "{{\"at\":\"{at}\",\"backend\":\"ollama:m\",\"in\":100,\"cached\":40,\"out\":10,\"records\":2,\"dry_run\":false}}\n\
                 {{\"at\":\"{at}\",\"backend\":\"ollama:m\",\"in\":50,\"out\":5,\"records\":1,\"dry_run\":false}}\n\
                 {{\"at\":\"{at}\",\"second_opinion\":\"x\",\"judged\":3,\"doubted\":1,\"in\":9}}\n\
                 {{\"at\":\"{at}\",\"unknown_opening\":\"new-message\"}}\n",
                at = time::iso_utc(now)
            ),
        )
        .unwrap();

        let (_, block) = get(&server, "/api/block?project=github.com/a/b");
        let text = block.str_at("block").unwrap();
        assert!(text.contains("staging port is 6432") && text.contains("answer in Russian"));
        assert_eq!(block.num_at("chars"), Some(text.chars().count() as u64));
        assert_eq!(block.num_at("budget"), Some(crate::context::BUDGET as u64));

        let problems = json::to_string(get(&server, "/api/status").1.get("problems").unwrap());
        assert!(problems.contains("<new-message>"), "{problems}");

        let (_, activity) = get(&server, "/api/activity");
        let hours = activity.get("hours").and_then(Value::as_array).unwrap();
        let written: f64 = hours
            .iter()
            .map(|h| match h.as_array().unwrap()[2] {
                Value::Num(n) => n,
                _ => 0.0,
            })
            .sum();
        assert_eq!(written, 2.0);

        let (_, calls) = get(&server, "/api/calls");
        let day = &calls.get("days").and_then(Value::as_array).unwrap()[0];
        assert_eq!(
            (
                day.num_at("calls"),
                day.num_at("input_tokens"),
                day.num_at("cached_tokens"),
                day.num_at("output_tokens")
            ),
            (Some(2), Some(150), Some(40), Some(15))
        );

        let (_, yes) = get(
            &server,
            "/api/refused?address=git@github.com:Acme-Corp/secret.git",
        );
        assert_eq!(yes.get("refused"), Some(&Value::Bool(true)));
        assert_eq!(yes.str_at("key"), Some("github.com/acme-corp/secret"));
        let (_, no) = get(&server, "/api/refused?address=github.com/me/mine");
        assert_eq!(no.get("refused"), Some(&Value::Bool(false)));
        let (_, unknown) = get(&server, "/api/refused?address=nonsense");
        assert_eq!(unknown.get("key"), Some(&Value::Null));

        let (_, about) = get(&server, "/api/about");
        assert_eq!(about.str_at("machine"), Some("0000000000000007"));
        assert_eq!(about.num_at("event_retention_days"), Some(14));
    }

    #[test]
    fn a_pasted_text_comes_back_as_it_would_be_stored_and_nothing_else_takes_a_body() {
        let server = server(Vec::new());
        let head = |path: &str| {
            format!(
                "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:4780\r\nCookie: {COOKIE}={KEY}\r\nContent-Length: 0\r\n\r\n"
            )
        };
        let mut request = parse_head(&head("/api/redact")).unwrap();
        request.body = "token ghp_0123456789abcdefghijklmnopqrstuvwxyzAB here".into();
        let response = server.answer(&request);
        let body = String::from_utf8(response.body).unwrap();
        assert_eq!(response.status, 200);
        assert!(
            body.contains("[SECRET:") && !body.contains("ghp_0123"),
            "{body}"
        );
        assert_eq!(
            server
                .answer(&parse_head(&head("/api/status")).unwrap())
                .status,
            405
        );
    }

    #[test]
    fn only_plain_names_inside_the_assets_folder_are_served() {
        let mut server = server(Vec::new());
        let dir = server.dir.join("assets");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("index.html"), "<p>page").unwrap();
        fs::write(dir.join("app.js"), "1").unwrap();
        fs::write(server.dir.join("secret.txt"), "no").unwrap();
        server.assets = Some(dir);
        let body = |path: &str| {
            let r = server.asset(path);
            (r.status, r.kind, String::from_utf8(r.body).unwrap())
        };
        assert_eq!(
            body("/app.js"),
            (200, "text/javascript; charset=utf-8", "1".into())
        );
        fs::write(
            server.assets.as_ref().unwrap().join("index.html"),
            "<head><script type=\"module\">init();</script></head><p>page",
        )
        .unwrap();
        assert_eq!(
            body("/sessions").2,
            "<head><script type=\"module\" src=\"/boot.js\"></script></head><p>page"
        );
        assert_eq!(
            body("/boot.js"),
            (200, "text/javascript; charset=utf-8", "init();".into())
        );
        fs::write(
            server.assets.as_ref().unwrap().join("index.html"),
            "<p>page",
        )
        .unwrap();
        assert_eq!(body("/records/7d03c332").2, "<p>page");
        assert_eq!(body("/").2, "<p>page");
        for path in [
            "/../secret.txt",
            "/%2e%2e/secret.txt",
            "/.hidden.js",
            "/a\\b.js",
            "/gone.js",
        ] {
            assert_eq!(server.asset(&decode(path)).status, 404, "{path}");
        }
    }

    #[test]
    fn the_server_answers_over_a_real_connection() {
        let server = server(vec![record(1, 100, "decision", "github.com/a/b", "one")]);
        let listener = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0))).unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = Server { port, ..server };
        let asked = std::thread::spawn(move || {
            let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
            write!(
                stream,
                "GET /api/records HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nCookie: {COOKIE}={KEY}\r\n\r\n"
            )
            .unwrap();
            let mut reply = String::new();
            stream.read_to_string(&mut reply).unwrap();
            reply
        });
        let (mut stream, _) = listener.accept().unwrap();
        let request = read_request(&mut stream).unwrap();
        send(&mut stream, &server.answer(&request)).unwrap();
        drop(stream);
        let reply = asked.join().unwrap();
        assert!(reply.starts_with("HTTP/1.1 200 OK\r\n"), "{reply}");
        assert!(reply.contains("Content-Security-Policy: default-src 'self'"));
        assert!(reply.ends_with("\"next_before\":null}"), "{reply}");
    }
}
