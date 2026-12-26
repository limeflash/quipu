//! `quipu import recallium`: the memories of a Recallium that runs on this
//! machine, asked for through its own interface (MCP over http on 127.0.0.1).
//! Its database is never opened and nothing in it is changed: the three calls
//! in [`Call`] are all this file can make, and all of them only read.
//!
//! A search finds by likeness, so it cannot say that it has shown everything.
//! It is asked only for the highest number in use; then every number up to it
//! is opened, and past it until none answers for a long stretch. A record's
//! id is made from its number and this machine, so a second run asks only for
//! what is not here yet: that is also how a broken run goes on.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use super::intake::{Fate, Intake, refuses};
use super::{read_map, translate};
use crate::cli::Args;
use crate::json::{self, Value};
use crate::record::{self, USER_SCOPE, Version};
use crate::{chain, project, time};

const PORT: u16 = 8002;
const TIMEOUT: Duration = Duration::from_secs(70);
/// The most ids its `expand_memories` takes at once.
const EXPAND: usize = 10;
/// Numbers without a record before the end is believed.
const GAP: u64 = 1000;
const PAGE: usize = 100;
/// Records collected before they are written.
const HANDFUL: usize = 200;
const MAX_TEXT: usize = 100_000;
const MAX_TITLE: usize = 150;
/// Its name for what belongs to every project.
const GLOBAL: &str = "__global__";
/// In a map file: leave this project out.
const LEAVE_OUT: &str = "-";

#[derive(Clone, Copy)]
enum Call {
    Projects,
    Search,
    Expand,
}

struct Client {
    url: String,
    session: String,
    calls: u64,
}

impl Client {
    fn open(port: u16) -> Result<Client, String> {
        let mut client = Client {
            url: format!("http://127.0.0.1:{port}/mcp"),
            session: String::new(),
            calls: 0,
        };
        let hello = r#"{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"quipu","version":"1"}}"#;
        client.rpc("initialize", Some(hello), true)?;
        client.rpc("notifications/initialized", None, false)?;
        Ok(client)
    }

    fn ask(&mut self, call: Call, arguments: &str) -> Result<String, String> {
        let name = match call {
            Call::Projects => "list_projects",
            Call::Search => "search_memories",
            Call::Expand => "expand_memories",
        };
        let params = format!(r#"{{"name":"{name}","arguments":{arguments}}}"#);
        let answer = self.rpc("tools/call", Some(&params), true)?;
        let result = answer.get("result");
        let text: Vec<&str> = result
            .and_then(|r| r.get("content"))
            .and_then(Value::as_array)
            .unwrap_or(&[])
            .iter()
            .filter_map(|part| part.str_at("text"))
            .collect();
        if text.is_empty() || result.and_then(|r| r.get("isError")) == Some(&Value::Bool(true)) {
            return Err(format!("Recallium refused {name}"));
        }
        Ok(text.join("\n"))
    }

    /// One request; its answer, or `Null` for a notification, which has none.
    fn rpc(&mut self, method: &str, params: Option<&str>, answers: bool) -> Result<Value, String> {
        self.calls += 1;
        let mut body = format!(r#"{{"jsonrpc":"2.0","method":"{method}""#);
        if answers {
            body.push_str(&format!(r#","id":{}"#, self.calls));
        }
        if let Some(params) = params {
            body.push_str(&format!(r#","params":{params}"#));
        }
        body.push('}');
        let mut curl = Command::new("curl");
        // No proxy: what is asked and answered stays on this machine.
        curl.args(["-q", "-sS", "-i", "--noproxy", "*", "--proto", "=http"])
            .args(["--max-time", "60", "-H", "Content-Type: application/json"])
            .args(["-H", "Accept: application/json, text/event-stream"]);
        if !self.session.is_empty() {
            curl.args(["-H", &format!("Mcp-Session-Id: {}", self.session)]);
        }
        curl.args(["--data-binary", "@-", &self.url]);
        let (code, out, err) =
            chain::run(curl, body.as_bytes(), TIMEOUT).map_err(|e| format!("curl: {e}"))?;
        if code != Some(0) {
            return Err(format!(
                "Recallium does not answer at {}: {}",
                self.url,
                err.trim()
            ));
        }
        let (head, body) = out
            .split_once("\r\n\r\n")
            .ok_or("Recallium's answer has no header")?;
        let status = head.split(' ').nth(1).unwrap_or("");
        if !status.starts_with('2') {
            return Err(format!("Recallium answered HTTP {status}"));
        }
        for line in head.lines() {
            if let Some((name, value)) = line.split_once(':')
                && name.eq_ignore_ascii_case("mcp-session-id")
            {
                self.session = value.trim().to_string();
            }
        }
        if !answers {
            return Ok(Value::Null);
        }
        // Plain JSON, or an event stream with the answer in one `data:` line.
        std::iter::once(body)
            .chain(body.lines().filter_map(|l| l.strip_prefix("data:")))
            .filter_map(|text| json::parse(text.trim()).ok())
            .find(|answer| answer.num_at("id") == Some(self.calls))
            .ok_or_else(|| format!("Recallium's answer to {method} cannot be read"))
    }
}

/// `### <n>. <icon> Memory #<number>`, as a search and an opening both print it.
fn heading(line: &str) -> Option<(usize, u64)> {
    let (n, rest) = line.strip_prefix("### ")?.split_once(". ")?;
    let (_, number) = rest.rsplit_once("Memory #")?;
    Some((n.parse().ok()?, number.trim().parse().ok()?))
}

/// The projects it lists, each with the number of memories it says it has.
fn listed(client: &mut Client) -> Result<BTreeMap<String, usize>, String> {
    let mut out = BTreeMap::new();
    for page in 0.. {
        let text = client.ask(
            Call::Projects,
            &format!(r#"{{"limit":{PAGE},"offset":{}}}"#, page * PAGE),
        )?;
        let before = out.len();
        let mut name = None;
        for line in text.lines() {
            if let Some(title) = line.strip_prefix("## ") {
                name = Some(title.trim().to_string());
            } else if let Some(count) = line.strip_prefix("**Memories:**")
                && let Some(name) = name.take()
            {
                out.insert(name, count.trim().parse().unwrap_or(0));
            }
        }
        if out.len() == before {
            break;
        }
    }
    Ok(out)
}

/// The highest number any project's search shows.
fn highest<'a>(
    client: &mut Client,
    projects: impl Iterator<Item = &'a String>,
) -> Result<u64, String> {
    let mut top = 0;
    for name in projects {
        let name = json::to_string(&Value::Str(name.clone()));
        let text = client.ask(
            Call::Search,
            &format!(r#"{{"query":"latest","project_name":{name},"limit":{PAGE}}}"#),
        )?;
        let shown = text.lines().filter_map(heading).map(|(_, number)| number);
        top = shown.fold(top, u64::max);
    }
    Ok(top)
}

/// One memory as an opening prints it.
#[derive(Debug, Default, PartialEq)]
struct Memory {
    number: u64,
    project: String,
    kind: String,
    /// `MM/DD/YYYY`: the interface tells the day only.
    date: String,
    files: Vec<String>,
    tags: Vec<String>,
    text: String,
}

/// The memories in an opening's answer, and the numbers and projects of
/// those without a full content that can be read.
fn opened(answer: &str, asked: &[u64]) -> (Vec<Memory>, Vec<(u64, String)>) {
    // A memory's own text can hold a line like a heading: only the next
    // number in order, and one that was asked for, starts another memory.
    let mut blocks: Vec<(u64, Vec<&str>)> = Vec::new();
    for line in answer.lines() {
        match heading(line) {
            Some((n, number))
                if n == blocks.len() + 1
                    && asked.contains(&number)
                    && blocks.iter().all(|(seen, _)| *seen != number) =>
            {
                blocks.push((number, Vec::new()));
            }
            _ => {
                if let Some((_, lines)) = blocks.last_mut() {
                    lines.push(line);
                }
            }
        }
    }
    let mut out = Vec::new();
    let mut unread = Vec::new();
    for (number, lines) in blocks {
        match memory(number, &lines) {
            Some(memory) => out.push(memory),
            None => unread.push((number, project_in(&lines).unwrap_or("?").to_string())),
        }
    }
    (out, unread)
}

/// The project a memory's first lines name.
fn project_in<'a>(lines: &[&'a str]) -> Option<&'a str> {
    let facts = lines.iter().find_map(|l| l.strip_prefix("**Project:** "))?;
    Some(facts.split_once(" | **Type:** ")?.0.trim())
}

fn memory(number: u64, lines: &[&str]) -> Option<Memory> {
    let start = lines.iter().position(|l| *l == "**Full Content:**")? + 1;
    let (head, body) = lines.split_at(start);
    // The last fence closes the text: it can have fences of its own.
    let open = body.iter().position(|l| l.starts_with("```"))?;
    let close = body.iter().rposition(|l| l.trim_end() == "```")?;
    if close <= open {
        return None;
    }
    let facts = head.iter().find_map(|l| l.strip_prefix("**Project:** "))?;
    let (_, facts) = facts.split_once(" | **Type:** ")?;
    let (kind, date) = facts.split_once(" | **Date:** ")?;
    let list = |label: &str| {
        head.iter()
            .find_map(|l| l.strip_prefix(label))
            .unwrap_or("")
            .split(',')
            .map(|item| item.trim().to_string())
            .filter(|item| !item.is_empty())
            .collect()
    };
    Some(Memory {
        number,
        project: project_in(head)?.to_string(),
        kind: kind.trim().to_string(),
        date: date.split_whitespace().next()?.to_string(),
        files: list("**Related files:** "),
        tags: list("**Tags:** "),
        text: body[open + 1..close].join("\n"),
    })
}

/// The memory's clock: noon of its day, and within a day the order of the
/// numbers. Never later than now.
fn clock(date: &str, number: u64) -> Option<u64> {
    let mut parts = date.split('/');
    let (month, day, year) = (parts.next()?, parts.next()?, parts.next()?);
    let noon = time::parse_iso_utc(&format!("{year}-{month}-{day}T12:00:00Z"))?;
    Some((noon * 1000 + number % 36_000_000).min(time::now_ms()))
}

fn kind_of(memory: &Memory) -> &'static str {
    match memory.kind.as_str() {
        "rule" if memory.project == GLOBAL => "preference",
        "rule" | "decision" => "decision",
        "design" => "architecture",
        "debug" => "bugfix",
        "feature" => "feature",
        "code-snippet" => "pattern",
        _ => "discovery",
    }
}

fn title_of(text: &str) -> String {
    let line = text.lines().find(|l| l.chars().any(char::is_alphanumeric));
    let line = line.unwrap_or("").trim_matches(['#', '*', '-', ' ']);
    if line.chars().count() <= MAX_TITLE {
        return line.to_string();
    }
    line.chars().take(MAX_TITLE - 1).collect::<String>() + "…"
}

fn id_of(machine: u64, number: u64) -> u128 {
    record::keyed_id(&["recallium", &format!("{machine:016x}"), &number.to_string()])
}

/// Where an old project's memories go: a key, or `None` to leave them out.
fn place_for(name: &str, map: &HashMap<String, String>, fenced: bool) -> Option<String> {
    match map.get(name).map(String::as_str) {
        Some(LEAVE_OUT) => None,
        Some(key) => Some(key.to_string()),
        None if name == GLOBAL => Some(String::new()),
        // Recallium knows a project by a word, not by its repository, so
        // nothing tells whether the space refuses it: the person has to.
        None if fenced => None,
        None => Some(format!("{}{}", project::LOCAL, name.to_lowercase())),
    }
}

/// What a run saw beside what the intake counts.
#[derive(Default)]
struct Seen {
    opened: usize,
    here: usize,
    refused_files: usize,
    undated: Vec<u64>,
    unread: Vec<u64>,
    projects: BTreeMap<String, Count>,
}

/// What became of one old project's memories.
#[derive(Default)]
struct Count {
    enter: usize,
    wait: usize,
    /// Permissions that wait for the person's yes.
    held: usize,
    /// Kept out by the space's rules, or for want of a line in the map.
    fenced: usize,
    unread: usize,
    /// Left out by the map, or without a date that can be read.
    other: usize,
}

impl Seen {
    fn of(&mut self, project: &str) -> &mut Count {
        self.projects.entry(project.to_string()).or_default()
    }

    /// Hands the versions in, each with the old name of its project.
    fn hand_in(
        &mut self,
        intake: &mut Intake,
        held: &mut Vec<(String, Version)>,
    ) -> Result<(), String> {
        let (names, versions): (Vec<String>, Vec<Version>) = held.drain(..).unzip();
        for (name, fate) in names.iter().zip(intake.take(versions)?) {
            let count = self.of(name);
            match fate {
                Fate::Enters => count.enter += 1,
                Fate::Waits => count.wait += 1,
                Fate::Held => count.held += 1,
                Fate::Refused => count.fenced += 1,
                Fate::HereAlready | Fate::Ahead => count.other += 1,
            }
        }
        Ok(())
    }
}

pub fn import(dir: &Path, args: &Args) -> Result<(), String> {
    let port = match args.get("port") {
        Some(port) => port.parse().map_err(|_| "--port is a number")?,
        None => PORT,
    };
    let map = match args.get("map") {
        Some(path) => read_map(Path::new(path))?,
        None => HashMap::new(),
    };
    for line in run(dir, port, &map, args.has("dry-run"))? {
        println!("{line}");
    }
    Ok(())
}

fn run(
    dir: &Path,
    port: u16,
    map: &HashMap<String, String>,
    dry: bool,
) -> Result<Vec<String>, String> {
    if let Some((name, key)) = map
        .iter()
        .find(|(_, key)| *key != LEAVE_OUT && !key.contains('/'))
    {
        return Err(format!(
            "the map gives {name:?} the project {key:?}: it takes host/owner/repo, local/<name>, or - to leave it out"
        ));
    }
    let mut intake = Intake::open(dir, MAX_TEXT, dry)?;
    let mut client = Client::open(port)?;
    let listed = listed(&mut client)?;
    let top = highest(&mut client, listed.keys())?;
    let mut seen = Seen::default();
    let mut held = Vec::new();
    let walked = walk(&mut client, &mut intake, map, top, &mut seen, &mut held);
    // What came before a failure is kept: the next run goes on from there.
    seen.hand_in(&mut intake, &mut held)?;
    let mut said = intake.report();
    said.extend(account(&seen, &listed, map, &intake));
    if let Err(why) = walked {
        for line in said {
            println!("{line}");
        }
        return Err(format!("{why}. Run the same command again to go on"));
    }
    Ok(said)
}

/// Opens every number that is not here yet and hands in what it finds.
fn walk(
    client: &mut Client,
    intake: &mut Intake,
    map: &HashMap<String, String>,
    top: u64,
    seen: &mut Seen,
    held: &mut Vec<(String, Version)>,
) -> Result<(), String> {
    let machine = intake.config.machine_id;
    let fenced = !intake.config.deny_remotes.is_empty() || !intake.config.deny_paths.is_empty();
    let mut last = top;
    let mut next = 1;
    while next <= last + GAP {
        let mut ask = Vec::new();
        while ask.len() < EXPAND && next <= last + GAP {
            if intake.has(id_of(machine, next)) {
                seen.here += 1;
                last = last.max(next);
            } else {
                ask.push(next);
            }
            next += 1;
        }
        if ask.is_empty() {
            break;
        }
        let ids: Vec<String> = ask.iter().map(u64::to_string).collect();
        let answer = client.ask(
            Call::Expand,
            &format!(r#"{{"memory_ids":[{}]}}"#, ids.join(",")),
        )?;
        let (memories, unread) = opened(&answer, &ask);
        if memories.is_empty() && unread.is_empty() && !answer.contains("Not_Found") {
            return Err("Recallium's answer has a layout this version does not know".into());
        }
        for (number, name) in unread {
            last = last.max(number);
            seen.unread.push(number);
            seen.of(&name).unread += 1;
        }
        for memory in memories {
            last = last.max(memory.number);
            seen.opened += 1;
            let refused = |file: &String| {
                let path = Path::new(file);
                path.is_absolute() && project::path_refused(path, &intake.config.deny_paths)
            };
            if memory.files.iter().any(refused) {
                seen.refused_files += 1;
                seen.of(&memory.project).fenced += 1;
                continue;
            }
            let Some(project) = place_for(&memory.project, map, fenced) else {
                let by_map = map.contains_key(&memory.project);
                let count = seen.of(&memory.project);
                *(if by_map {
                    &mut count.other
                } else {
                    &mut count.fenced
                }) += 1;
                continue;
            };
            // By the repository, while it is known: a rule becomes a record
            // about the user, which names none.
            if refuses(&intake.config, &project) {
                seen.of(&memory.project).fenced += 1;
                continue;
            }
            let name = memory.project.clone();
            match version(memory, project, machine) {
                Ok(version) => held.push((name, version)),
                Err(number) => {
                    seen.undated.push(number);
                    seen.of(&name).other += 1;
                }
            }
        }
        if held.len() >= HANDFUL {
            seen.hand_in(intake, held)?;
        }
    }
    Ok(())
}

fn version(memory: Memory, project: String, machine: u64) -> Result<Version, u64> {
    let kind = kind_of(&memory);
    Ok(Version {
        id: id_of(machine, memory.number),
        hlc: clock(&memory.date, memory.number).ok_or(memory.number)?,
        kind: kind.to_string(),
        project: if kind == "preference" {
            USER_SCOPE.to_string()
        } else {
            project
        },
        title: title_of(&memory.text),
        what: memory.text,
        place: memory.files.join(", "),
        keywords: memory.tags,
        sources: vec![
            format!("recallium:{}", memory.number),
            format!("recallium-type:{}", memory.kind),
        ],
        ..Version::default()
    })
}

/// The numbers a person compares, and every project with where it went.
fn account(
    seen: &Seen,
    listed: &BTreeMap<String, usize>,
    map: &HashMap<String, String>,
    intake: &Intake,
) -> Vec<String> {
    let total: usize = listed.values().sum();
    let mut out = vec![format!(
        "Recallium lists {total} memories in {} projects; opened now: {}, here from an earlier run: {}",
        listed.len(),
        seen.opened,
        seen.here
    )];
    if seen.refused_files > 0 {
        out.push(format!(
            "{} left out: they name files in a folder the space refuses",
            seen.refused_files
        ));
    }
    for (numbers, why) in [
        (&seen.undated, "a date that cannot be read"),
        (&seen.unread, "having no full content that can be read"),
    ] {
        if !numbers.is_empty() {
            let shown: Vec<String> = numbers.iter().take(20).map(|n| format!("#{n}")).collect();
            out.push(format!(
                "{} left out for {why}: {}{}",
                numbers.len(),
                shown.join(" "),
                if numbers.len() > shown.len() {
                    " …"
                } else {
                    ""
                }
            ));
        }
    }
    if !intake.waiting.is_empty() {
        out.push(format!(
            "{} record(s) wait for a translation in all: {} batch(es) of at most {}",
            intake.waiting.len(),
            translate::batches(&intake.waiting),
            translate::USUAL
        ));
    }
    out.push("   enter    wait     ask  fenced no text   other  project".into());
    let fenced = !intake.config.deny_remotes.is_empty() || !intake.config.deny_paths.is_empty();
    let names: HashSet<&String> = listed.keys().chain(seen.projects.keys()).collect();
    let mut names: Vec<&String> = names.into_iter().collect();
    names.sort();
    for name in names {
        let to = match place_for(name, map, fenced) {
            Some(key) if key.is_empty() => "no project; its rules become records about you".into(),
            Some(key) => key,
            None if map.contains_key(name) => "left out by the map".to_string(),
            None => "LEFT OUT: the space refuses some repositories or folders, and only the map \
                     can say this is none of them"
                .to_string(),
        };
        let none = Count::default();
        let c = seen.projects.get(name).unwrap_or(&none);
        out.push(format!(
            "{:>8}{:>8}{:>8}{:>8}{:>8}{:>8}  {name:<40} -> {to}",
            c.enter, c.wait, c.held, c.fenced, c.unread, c.other
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::Index;
    use crate::{newfile, space};
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    /// Stands for the type of a memory printed without its full content.
    const NO_TEXT: &str = "no text";

    /// A memory as the old program prints it, its text with a fence and a
    /// line like a heading in it.
    fn printed(n: usize, number: u64, project: &str, kind: &str, files: &str) -> String {
        if kind == NO_TEXT {
            return format!(
                "### {n}. 📌 Memory #{number}\n**Project:** {project} | **Type:** debug | **Date:** 08/15/2026\n\n"
            );
        }
        format!(
            "### {n}. 📌 Memory #{number}\n**Project:** {project} | **Type:** {kind} | **Date:** 08/15/2026\n\
             **Related files:** {files}\n**Tags:** port, staging\n\n💡 **Summary:** Short.\n\n\
             **Full Content:**\n```\n## Port of item {number} that the server listens on for the staging proxy\n```\nport = 8443\n```\n### 9. 📌 Memory #1\nToken ghp_0123456789abcdefghijklmnopqrstuvwxyzAB\n```\n\n"
        )
    }

    /// (number, project, type, files) of each memory; after `fail_after`
    /// openings the server refuses. Returns its port and the numbers asked.
    fn stub(
        memories: Vec<(u64, &'static str, &'static str, String)>,
        fail_after: usize,
    ) -> (u16, Arc<Mutex<Vec<Vec<u64>>>>) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let asked = Arc::new(Mutex::new(Vec::new()));
        let log = asked.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut got = Vec::new();
                let request = loop {
                    let mut part = [0; 4096];
                    let n = stream.read(&mut part).unwrap();
                    got.extend_from_slice(&part[..n]);
                    let text = String::from_utf8_lossy(&got).into_owned();
                    if let Some((head, body)) = text.split_once("\r\n\r\n") {
                        let length = head
                            .lines()
                            .find_map(|l| {
                                l.to_lowercase()
                                    .strip_prefix("content-length:")
                                    .map(|v| v.trim().parse::<usize>().unwrap())
                            })
                            .unwrap();
                        if body.len() >= length {
                            if !body.contains("initialize\"") {
                                assert!(head.to_lowercase().contains("mcp-session-id: s-1"));
                            }
                            break json::parse(body).unwrap();
                        }
                    }
                    assert!(n > 0);
                };
                let params = request.get("params");
                let name = params.and_then(|p| p.str_at("name")).unwrap_or("");
                let arguments = params.and_then(|p| p.get("arguments"));
                let mut status = "200 OK";
                let text = match name {
                    "" => String::new(),
                    "list_projects" if arguments.unwrap().num_at("offset") == Some(0) => {
                        "# Projects\n\n## alpha\n**Memories:** 2\n\n## __global__\n**Memories:** 1\n"
                            .to_string()
                    }
                    "list_projects" => "# Projects\n".to_string(),
                    "search_memories" => "### 1. 📌 Memory #12\n".to_string(),
                    "expand_memories" => {
                        let ids: Vec<u64> = arguments
                            .and_then(|a| a.get("memory_ids"))
                            .and_then(Value::as_array)
                            .unwrap()
                            .iter()
                            .map(|v| match v {
                                Value::Num(n) => *n as u64,
                                _ => panic!("an id is a number"),
                            })
                            .collect();
                        let mut log = log.lock().unwrap();
                        log.push(ids.clone());
                        if log.len() > fail_after {
                            status = "500 Oops";
                        }
                        let found: Vec<String> = memories
                            .iter()
                            .filter(|m| ids.contains(&m.0))
                            .enumerate()
                            .map(|(n, m)| printed(n + 1, m.0, m.1, m.2, &m.3))
                            .collect();
                        if found.is_empty() {
                            "Not_Found: none".to_string()
                        } else {
                            format!("# Expanded\n\n{}", found.concat())
                        }
                    }
                    other => panic!("{other} is not a call that only reads"),
                };
                let id = request.num_at("id").unwrap_or(0);
                let text = json::to_string(&Value::Str(text));
                let body = format!(
                    "event: message\ndata: {{\"jsonrpc\":\"2.0\",\"id\":{id},\"result\":{{\"content\":[{{\"type\":\"text\",\"text\":{text}}}],\"isError\":false}}}}\n\n"
                );
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status}\r\nMcp-Session-Id: s-1\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        (port, asked)
    }

    fn records(dir: &Path) -> Vec<Version> {
        let index = Index::open(dir).unwrap();
        let mut all: Vec<Version> = index
            .current()
            .unwrap()
            .iter()
            .map(|e| index.read(e).unwrap())
            .collect();
        all.sort_by_key(|v| v.hlc);
        all
    }

    fn three() -> Vec<(u64, &'static str, &'static str, String)> {
        vec![
            (3, "alpha", "debug", "src/a.rs, src/b.rs".into()),
            (12, "alpha", "working-notes", String::new()),
            (15, GLOBAL, "rule", String::new()),
        ]
    }

    #[test]
    fn memories_come_over_with_text_kind_day_project_and_files() {
        let dir = space::init_in(&newfile::scratch("recallium-a"), "personal").unwrap();
        let (port, asked) = stub(three(), usize::MAX);
        let map = HashMap::from([("alpha".to_string(), "github.com/acme/api".to_string())]);
        run(&dir, port, &map, true).unwrap();
        assert!(records(&dir).is_empty(), "a dry run writes nothing");
        let said = run(&dir, port, &map, false).unwrap().join("\n");
        assert!(said.contains("lists 3 memories") && said.contains("opened now: 3"));

        let all = records(&dir);
        let kinds: Vec<&str> = all.iter().map(|v| v.kind.as_str()).collect();
        assert_eq!(kinds, ["bugfix", "discovery", "preference"]);
        assert_eq!(all[0].project, "github.com/acme/api");
        assert_eq!(all[2].project, USER_SCOPE);
        assert_eq!(
            all[0].title,
            "Port of item 3 that the server listens on for the staging proxy"
        );
        assert_eq!(all[0].place, "src/a.rs, src/b.rs");
        assert_eq!(all[0].keywords, ["port", "staging"]);
        assert_eq!(all[0].sources, ["recallium:3", "recallium-type:debug"]);
        assert!(time::iso_utc(all[0].hlc / 1000).starts_with("2026-08-15T12:00"));
        // The whole text, past its own fence and heading, without the secret.
        assert!(all[0].what.contains("port = 8443\n```\n### 9."));
        assert!(all[0].what.contains("[SECRET:") && !all[0].what.contains("ghp_0123"));

        // A second run asks for none of them and doubles nothing.
        asked.lock().unwrap().clear();
        run(&dir, port, &map, false).unwrap();
        let again = asked.lock().unwrap().concat();
        assert!(!again.contains(&3) && !again.contains(&12) && again.contains(&4));
        assert_eq!(records(&dir).len(), 3);
    }

    #[test]
    fn a_run_that_breaks_keeps_what_came_and_the_next_goes_on() {
        let dir = space::init_in(&newfile::scratch("recallium-b"), "personal").unwrap();
        let (port, _) = stub(three(), 1);
        let why = run(&dir, port, &HashMap::new(), false).unwrap_err();
        assert!(why.contains("HTTP 500"), "{why}");
        assert_eq!(records(&dir).len(), 1);
        let (port, _) = stub(three(), usize::MAX);
        run(&dir, port, &HashMap::new(), false).unwrap();
        let all = records(&dir);
        assert_eq!(all.len(), 3);
        assert_eq!(all[0].project, "local/alpha");
    }

    #[test]
    fn a_space_with_a_fence_takes_only_projects_the_person_has_named() {
        let base = newfile::scratch("recallium-c");
        let dir = space::init_in(&base.join("home"), "personal").unwrap();
        let work = base.join("work");
        let config = dir.join("config");
        let text = std::fs::read_to_string(&config).unwrap();
        let rules = format!(
            "deny_remotes = github.com/corp/*\ndeny_paths = {}\n",
            work.display()
        );
        std::fs::write(&config, text + &rules).unwrap();
        let inside = work.join("a.rs").display().to_string();
        let (port, _) = stub(
            vec![
                (3, "alpha", "debug", String::new()),
                (4, "alpha", "debug", inside),
                (5, "beta", "debug", String::new()),
                (6, "gamma", "debug", String::new()),
                (7, GLOBAL, "rule", String::new()),
            ],
            usize::MAX,
        );
        let map = HashMap::from([
            ("alpha".to_string(), "local/alpha".to_string()),
            ("gamma".to_string(), "github.com/corp/api".to_string()),
            (GLOBAL.to_string(), "github.com/corp/api".to_string()),
        ]);
        let said = run(&dir, port, &map, false).unwrap().join("\n");
        let all = records(&dir);
        assert_eq!(all.len(), 1, "{said}");
        assert_eq!(all[0].sources[0], "recallium:3");
        assert!(said.contains("LEFT OUT"), "{said}");
    }

    #[test]
    fn a_dry_run_counts_each_project_and_what_becomes_of_it() {
        let base = newfile::scratch("recallium-e");
        let dir = space::init_in(&base, "personal").unwrap();
        let config = dir.join("config");
        let text = std::fs::read_to_string(&config).unwrap();
        // Everything here is English, so in this space it all waits.
        let text = text + "language = Russian\ndeny_remotes = github.com/corp/*\n";
        std::fs::write(&config, text).unwrap();
        let (port, _) = stub(
            vec![
                (3, "alpha", "debug", String::new()),
                (4, "alpha", "debug", String::new()),
                (5, "alpha", NO_TEXT, String::new()),
                (6, "gamma", "debug", String::new()),
                (7, "beta", "debug", String::new()),
                (8, "delta", "debug", String::new()),
            ],
            usize::MAX,
        );
        let map = HashMap::from([
            ("alpha".to_string(), "local/alpha".to_string()),
            ("gamma".to_string(), "github.com/corp/api".to_string()),
            ("delta".to_string(), LEAVE_OUT.to_string()),
        ]);
        let said = run(&dir, port, &map, true).unwrap();
        let row = |name: &str| -> Vec<usize> {
            let line = said
                .iter()
                .find(|l| l.contains(&format!("  {name} ")))
                .unwrap();
            line.split_whitespace()
                .map_while(|w| w.parse().ok())
                .collect()
        };
        assert_eq!(row("alpha"), [0, 2, 0, 0, 1, 0], "{said:?}");
        assert_eq!(row("gamma"), [0, 0, 0, 1, 0, 0]);
        assert_eq!(row("beta"), [0, 0, 0, 1, 0, 0]);
        assert_eq!(row("delta"), [0, 0, 0, 0, 0, 1]);
        let said = said.join("\n");
        assert!(said.contains("2 record(s) wait for a translation in all: 1 batch(es)"));
        assert!(
            said.contains("no full content that can be read: #5"),
            "{said}"
        );
        assert!(records(&dir).is_empty() && translate::load(&dir).unwrap().is_empty());
    }

    #[test]
    fn nothing_there_is_an_error() {
        let dir = space::init_in(&newfile::scratch("recallium-d"), "personal").unwrap();
        // A port that was free a moment ago.
        let port = TcpListener::bind(("127.0.0.1", 0))
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        assert!(run(&dir, port, &HashMap::new(), false).is_err());
        assert!(clock("15/08/2026", 1).is_none(), "a day is not a month");
    }
}
