//! What Quipu takes on this machine: memory of its running processes, disk,
//! what was written today. Read from the system as it is now; nothing is
//! kept. Rebuilding the search index is here too, since a far-too-large
//! index is what the page warns about.

use super::store::bad;
use super::*;

/// One running process of this program.
struct Running {
    kind: &'static str,
    rss: u64,
    up_secs: u64,
}

/// `etime` of `ps`: `[[dd-]hh:]mm:ss`.
#[cfg(unix)]
fn elapsed(text: &str) -> u64 {
    let (days, rest) = text
        .split_once('-')
        .map_or((0, text), |(d, r)| (d.parse::<u64>().unwrap_or(0), r));
    let parts: Vec<u64> = rest.split(':').filter_map(|p| p.parse().ok()).collect();
    let secs = parts.iter().fold(0, |acc, p| acc * 60 + p);
    days * 86_400 + secs
}

/// Which part of the program a command line is.
fn kind_of(args: &[&str]) -> Option<&'static str> {
    // The first word is the program; the next one that is not a flag is the command.
    let program = args.first()?;
    let name = program.rsplit(['/', '\\']).next()?.trim_end_matches(".exe");
    if name != "quipu" {
        return None;
    }
    match *args.get(1)? {
        "ui" => Some("ui"),
        "mcp" => Some("mcp"),
        "drain" | "sync" => Some("background"),
        _ => None,
    }
}

#[cfg(unix)]
fn running() -> Vec<Running> {
    let Ok(out) = std::process::Command::new("ps")
        .args(["-axo", "pid=,rss=,etime=,command="])
        .output()
    else {
        return Vec::new();
    };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let _pid = words.next()?;
            let rss: u64 = words.next()?.parse().ok()?;
            let up = elapsed(words.next()?);
            let rest: Vec<&str> = words.collect();
            Some(Running {
                kind: kind_of(&rest)?,
                rss: rss * 1024,
                up_secs: up,
            })
        })
        .collect()
}

#[cfg(windows)]
fn running() -> Vec<Running> {
    let script = "Get-CimInstance Win32_Process -Filter \"Name='quipu.exe'\" | ForEach-Object { \"$($_.WorkingSetSize)|$([int]((Get-Date) - $_.CreationDate).TotalSeconds)|$($_.CommandLine)\" }";
    let mut command = std::process::Command::new("powershell");
    command.args(["-NoProfile", "-NonInteractive", "-Command", script]);
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let Ok(out) = command.output() else {
        return Vec::new();
    };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| {
            let mut parts = line.splitn(3, '|');
            let rss: u64 = parts.next()?.trim().parse().ok()?;
            let up: u64 = parts.next()?.trim().parse().ok()?;
            let command = parts.next()?;
            let words: Vec<&str> = command
                .split_whitespace()
                .map(|w| w.trim_matches('"'))
                .collect();
            // Windows hides an elevated process's command line from one that
            // is not: an agent app run as administrator starts its `quipu
            // mcp` that way. A drain or sync lives seconds, so a quipu.exe
            // whose command line cannot be read is taken for an agent session.
            // ponytail: a guess by lifetime; a pid file per mcp if it misleads.
            let kind = if words.is_empty() {
                "mcp"
            } else {
                kind_of(&words)?
            };
            Some(Running {
                kind,
                rss,
                up_secs: up,
            })
        })
        .collect()
}

fn os_name() -> &'static str {
    match std::env::consts::OS {
        "macos" => "macOS",
        "windows" => "Windows",
        "linux" => "Linux",
        other => other,
    }
}

impl Server {
    /// `GET /api/resources`.
    pub(super) fn resources(&self) -> Answer {
        let procs = running();
        let kinds = ["ui", "mcp", "background"];
        let processes: Vec<Value> = kinds
            .iter()
            .map(|kind| {
                let of: Vec<&Running> = procs.iter().filter(|p| p.kind == *kind).collect();
                obj(vec![
                    ("kind", s(kind)),
                    ("count", n(of.len())),
                    (
                        "rss_bytes",
                        Value::Num(of.iter().map(|p| p.rss).sum::<u64>() as f64),
                    ),
                    (
                        "longest_up_secs",
                        Value::Num(of.iter().map(|p| p.up_secs).max().unwrap_or(0) as f64),
                    ),
                ])
            })
            .collect();
        let memory: u64 = procs.iter().map(|p| p.rss).sum();

        let size = |name: &str| super::store::bytes_under(&self.dir.join(name));
        let (index, log, state, queue) = (
            size("index"),
            size("log"),
            size("state"),
            size("spool") + size("events"),
        );
        let program = crate::drain::own_program()
            .ok()
            .and_then(|p| fs::metadata(p).ok())
            .map_or(0, |m| m.len());

        // Records written in each of the last 24 hours, the newest last.
        let now_ms = time::now_ms();
        let mut hours = [0usize; 24];
        for entry in self.index()?.ask(|index| Self::live(index))? {
            let ago = now_ms.saturating_sub(entry.meta.hlc) / 3_600_000;
            if ago < 24 {
                hours[23 - ago as usize] += 1;
            }
        }
        let since = time::iso_utc(time::now_secs().saturating_sub(86_400));
        let (mut calls, mut input, mut output) = (0u64, 0u64, 0u64);
        for day in drain::calls_by_day(&self.dir, &since[..10]) {
            calls += day.calls;
            input += day.input_tokens;
            output += day.output_tokens;
        }
        Ok(obj(vec![
            ("os", s(os_name())),
            ("version", s(env!("CARGO_PKG_VERSION"))),
            ("processes", Value::Arr(processes)),
            ("memory_bytes", Value::Num(memory as f64)),
            (
                "disk",
                obj(vec![
                    ("index", Value::Num(index as f64)),
                    ("log", Value::Num(log as f64)),
                    ("state", Value::Num(state as f64)),
                    ("queue", Value::Num(queue as f64)),
                    ("program", Value::Num(program as f64)),
                ]),
            ),
            (
                "records_by_hour",
                Value::Arr(hours.iter().map(|h| n(*h)).collect()),
            ),
            ("model_calls", Value::Num(calls as f64)),
            ("tokens_in", Value::Num(input as f64)),
            ("tokens_out", Value::Num(output as f64)),
            // An index many times the size of the log it covers is damaged
            // or bloated: rebuilding brings it back to about 1.5 times.
            (
                "index_bloated",
                Value::Bool(log > 4 << 20 && index > log * 4),
            ),
        ]))
    }

    /// `POST /api/index/rebuild`: throws the search index away and builds it
    /// again from the log. Nothing in the log changes.
    pub(super) fn rebuild_index(&self, request: &Request) -> Answer {
        self.changing(request)?;
        let _one = self.changing.lock().unwrap_or_else(|e| e.into_inner());
        let removed = crate::index::clear(&self.dir).map_err(|e| bad(format!("{e}")))?;
        let mut index = crate::index::Index::open(&self.dir).map_err(|e| bad(format!("{e}")))?;
        index.maintain().map_err(|e| bad(format!("{e}")))?;
        let (runs, tail) = index.shape();
        Ok(obj(vec![
            ("ok", Value::Bool(true)),
            ("removed", n(removed)),
            ("runs", n(runs)),
            ("tail", n(tail)),
        ]))
    }
}
