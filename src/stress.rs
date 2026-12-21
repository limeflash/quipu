//! `quipu eval store-stress`: several processes write to one log and keep
//! one index at once, and are killed at random moments; afterwards every
//! version whose write was acknowledged must still be found, nothing may
//! read as damaged, and the index must answer as one rebuilt from the log
//! does (docs/DESIGN.md §4.1, §12.7).
//!
//! The workers are this program again (`eval store-stress-worker`), so a
//! kill is a real one: SIGKILL on Unix, TerminateProcess on Windows.

use std::collections::HashMap;
use std::fs;
use std::io::{self, BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use crate::harness::{SPACE, Sandbox};
use crate::index::Index;
use crate::record::Version;
use crate::search::Query;
use crate::stats::Lcg;

/// A word only one record has: `mk<worker>x<n>`.
fn marker(worker: u64, n: u64) -> String {
    format!("mk{worker}x{n}")
}

fn id(worker: u64, n: u64) -> u128 {
    (u128::from(worker) << 64) | u128::from(n + 1)
}

/// One worker: appends small segments for ever, and every few of them
/// opens the index, maintains it and looks for what it just wrote. Prints
/// `ok <id> <hlc>` once a segment is durable, `miss <id>` when its own
/// acknowledged record was not found, `error <text>` on a failed step.
pub fn worker(space_dir: &Path, worker: u64, seed: u64, compact: bool) -> i32 {
    let mut rng = Lcg(seed);
    let mut out = io::stdout();
    let mut written: Vec<u64> = Vec::new();
    let mut next = 0u64;
    let mut clock = crate::time::now_ms() * 1000;
    let mut round = 0u64;
    loop {
        round += 1;
        let batch: Vec<Version> = (0..1 + rng.next(5))
            .map(|_| {
                // Mostly new records; now and then a new version of an old one.
                let n = if !written.is_empty() && rng.next(10) < 3 {
                    written[rng.next(written.len())]
                } else {
                    next += 1;
                    written.push(next);
                    next
                };
                clock = clock.max(crate::time::now_ms() * 1000) + 1;
                Version {
                    id: id(worker, n),
                    hlc: clock,
                    machine: 1,
                    kind: "decision".into(),
                    origin: "captured".into(),
                    project: format!("github.com/acme/p{}", n % 3),
                    title: format!("{} stress record v{clock}", marker(worker, n)),
                    what: "kept under load ".repeat(1 + rng.next(20)),
                    ..Version::default()
                }
            })
            .collect();
        // Two versions of one record in one segment are not allowed.
        let mut batch_ids = std::collections::HashSet::new();
        let batch: Vec<Version> = batch
            .into_iter()
            .filter(|v| batch_ids.insert(v.id))
            .collect();
        match crate::log::append(space_dir, 1, &batch) {
            Ok(_) => {
                let mut line = String::new();
                for v in &batch {
                    line.push_str(&format!("ok {:x} {}\n", v.id, v.hlc));
                }
                let _ = out.write_all(line.as_bytes());
                let _ = out.flush();
            }
            Err(e) => {
                let _ = writeln!(out, "error append {e}");
            }
        }
        // Every fifth segment, a compaction too, by every worker at once:
        // no lock, as when a drain and a test run overlap.
        if compact && round.is_multiple_of(5) {
            let policy = crate::log::Policy {
                small: 1 << 20,
                target: 64 << 10,
                min_inputs: 4,
                min_age_secs: 0,
            };
            if let Err(e) = crate::log::compact(space_dir, &policy) {
                let _ = writeln!(out, "error compact {e}");
            }
        }
        if round.is_multiple_of(3) {
            let last = &batch[batch.len() - 1];
            match Index::open(space_dir).and_then(|mut index| {
                index.maintain()?;
                let word = last.title.split(' ').next().unwrap_or_default().to_string();
                let hits = index.search(&Query {
                    text: &word,
                    strict: true,
                    limit: 3,
                    ..Query::default()
                })?;
                Ok(hits.iter().any(|h| h.record.id == last.id))
            }) {
                Ok(true) => {}
                Ok(false) => {
                    let _ = writeln!(out, "miss {:x}", last.id);
                }
                Err(e) => {
                    let _ = writeln!(out, "error index {e}");
                }
            }
        }
    }
}

struct Seen {
    acked: HashMap<u128, u64>,
    misses: usize,
    errors: Vec<String>,
}

fn collect(child: &mut Child, seen: &mut Seen) {
    let Some(stdout) = child.stdout.take() else {
        return;
    };
    for line in BufReader::new(stdout).lines().map_while(Result::ok) {
        let mut words = line.split(' ');
        match words.next() {
            Some("ok") => {
                let id = words.next().and_then(|s| u128::from_str_radix(s, 16).ok());
                let hlc = words.next().and_then(|s| s.parse::<u64>().ok());
                if let (Some(id), Some(hlc)) = (id, hlc) {
                    let kept = seen.acked.entry(id).or_insert(0);
                    *kept = (*kept).max(hlc);
                }
            }
            Some("miss") => seen.misses += 1,
            Some("error") => seen.errors.push(line.clone()),
            _ => {}
        }
    }
}

fn count_files(dir: &Path, wanted: &dyn Fn(&str) -> bool) -> usize {
    let mut n = 0;
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        if path.is_dir() {
            n += count_files(&path, wanted);
        } else if wanted(&entry.file_name().to_string_lossy()) {
            n += 1;
        }
    }
    n
}

pub fn run(workers: usize, rounds: usize, compact: bool) -> io::Result<bool> {
    let exe = std::env::current_exe()?;
    let sandbox = Sandbox::new()?;
    let space_dir = sandbox.root.join(SPACE);
    let mut rng = Lcg(7);
    let mut seen = Seen {
        acked: HashMap::new(),
        misses: 0,
        errors: Vec::new(),
    };
    let start = Instant::now();
    for round in 0..rounds {
        let mut children = Vec::new();
        for w in 0..workers {
            let worker = (round * workers + w) as u64;
            children.push(
                Command::new(&exe)
                    .args(["eval", "store-stress-worker"])
                    .arg(&space_dir)
                    .arg(worker.to_string())
                    .arg(rng.next(1 << 30).to_string())
                    .arg(if compact { "compact" } else { "plain" })
                    .stdin(Stdio::null())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null())
                    .spawn()?,
            );
        }
        std::thread::sleep(Duration::from_millis(50 + rng.next(450) as u64));
        // Killed one at a time, a few milliseconds apart, so that kills land
        // in every step: writing, flushing, renaming, merging, removing.
        for child in &mut children {
            let _ = child.kill();
            std::thread::sleep(Duration::from_millis(rng.next(15) as u64));
        }
        for child in &mut children {
            collect(child, &mut seen);
            let _ = child.wait();
        }
    }
    let load_s = start.elapsed().as_secs_f64();

    let listed = crate::log::listing(&space_dir)?;
    let log_files = listed.len();
    let originals: usize = listed.iter().map(|s| s.originals.len()).sum();
    // What the killed processes left behind, before anyone tidies up.
    let tmp = count_files(&space_dir, &|n: &str| n.ends_with(".tmp"));
    let index = Index::open(&space_dir)?;
    let (runs_before, tail_before) = index.shape();
    let damaged = index.damaged;
    let check = |index: &Index| -> io::Result<(usize, usize, HashMap<u128, u64>)> {
        let current: HashMap<u128, u64> = index
            .current()?
            .into_iter()
            .map(|e| (e.meta.id, e.meta.hlc))
            .collect();
        let lost = seen
            .acked
            .iter()
            .filter(|(id, hlc)| current.get(id).is_none_or(|have| have < hlc))
            .count();
        let unacked = current
            .keys()
            .filter(|id| !seen.acked.contains_key(id))
            .count();
        Ok((lost, unacked, current))
    };
    let (lost, unacked, current) = check(&index)?;

    // Search finds a sample of acknowledged records by their own word.
    let mut ids: Vec<u128> = seen.acked.keys().copied().collect();
    ids.sort_unstable();
    let mut not_found = 0;
    let sample = ids.len().min(300);
    for i in 0..sample {
        let id = ids[i * ids.len() / sample];
        let word = marker((id >> 64) as u64, (id as u64) - 1);
        let hits = index.search(&Query {
            text: &word,
            strict: true,
            limit: 3,
            ..Query::default()
        })?;
        if !hits.iter().any(|h| h.record.id == id) {
            not_found += 1;
        }
    }
    drop(index);

    // One more maintenance pass, then a rebuild from the log alone: both
    // must hold exactly the same current versions.
    let mut index = Index::open(&space_dir)?;
    index.maintain()?;
    let (runs_after, _) = Index::open(&space_dir)?.shape();
    // And one compaction pass, as the next drain would make.
    let mut files_after = log_files;
    if compact {
        crate::log::compact(
            &space_dir,
            &crate::log::Policy {
                min_age_secs: 0,
                ..crate::log::Policy::default()
            },
        )?;
        files_after = crate::log::listing(&space_dir)?.len();
        let (_, _, after) = check(&Index::open(&space_dir)?)?;
        if after != current {
            println!("  compaction changed what the index holds");
            return Ok(false);
        }
    }
    crate::index::clear(&space_dir)?;
    let rebuilt = Index::open(&space_dir)?;
    let (_, _, fresh) = check(&rebuilt)?;
    let differ = fresh
        .iter()
        .filter(|(id, hlc)| current.get(id) != Some(hlc))
        .count()
        + current.keys().filter(|id| !fresh.contains_key(id)).count();

    println!(
        "store stress: {} {}, {workers} writer(s) × {rounds} round(s) killed at random{}, {load_s:.1} s",
        std::env::consts::OS,
        std::env::consts::ARCH,
        if compact {
            ", compacting the log as they go"
        } else {
            ""
        }
    );
    println!(
        "  log: {log_files} segment file(s) holding {originals} original(s); {files_after} after one more compaction"
    );
    println!(
        "  acknowledged: {} record(s); {} more written but killed before the acknowledgement",
        seen.acked.len(),
        unacked
    );
    println!("  lost acknowledged versions: {lost}");
    println!("  damaged log segments: {damaged}; temporary files left by kills: {tmp}");
    println!(
        "  workers that missed their own record: {}; failed steps: {}",
        seen.misses,
        seen.errors.len()
    );
    for e in seen.errors.iter().take(5) {
        println!("    {e}");
    }
    println!(
        "  search found {}/{sample} sampled records by their word",
        sample - not_found
    );
    println!(
        "  runs on disk: {runs_before} after the kills ({tail_before} segment(s) unindexed), {runs_after} after one more pass"
    );
    println!("  differences from an index rebuilt from the log: {differ}");
    Ok(lost == 0 && damaged == 0 && seen.misses == 0 && not_found == 0 && differ == 0)
}
