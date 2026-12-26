//! The call log: one line per model call, and the sums made of it.

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::Path;

use crate::chain::Call;
use crate::json::{self, Value};
use crate::time;

use super::session::Session;

pub(super) const CALLS_FILE: &str = "state/calls.jsonl";

/// Model calls counted from the call log.
#[derive(Default)]
pub struct Calls {
    pub calls: u64,
    pub input_tokens: u64,
    pub cached_tokens: u64,
    pub output_tokens: u64,
    /// Rounds in which no model answered.
    pub failed: u64,
    /// Records a second opinion was had on, and how many it doubted.
    pub judged: u64,
    pub doubted: u64,
    /// See [`capture::Event::unknown_opening`]: each name and its prompts.
    openings: BTreeMap<String, u64>,
    /// Records about the user left out because their check gave no answer in
    /// three rounds.
    pub lost_rules: u64,
}

impl Calls {
    /// Of a week, since nothing else is left of them.
    pub fn lost_rules(space_dir: &Path, now: u64) -> Option<String> {
        let since = time::iso_utc(now.saturating_sub(7 * 86_400));
        let lost = calls_since(space_dir, &since).lost_rules;
        (lost > 0).then(|| {
            format!(
                "{lost} thing(s) you said about yourself or how you work were not recorded in the last 7 days: the model that checks them gave no answer three times. Say them again, or write them with `quipu add`."
            )
        })
    }

    pub fn unknown_openings(&self) -> Option<String> {
        let names: Vec<String> = self.openings.keys().map(|n| format!("<{n}>")).collect();
        (!names.is_empty()).then(|| {
            format!(
                "{} prompt(s) read in the last 24 h began with {} and were taken for your words, but a program may have written them.",
                self.openings.values().sum::<u64>(),
                names.join(", ")
            )
        })
    }
}

/// The real (not dry-run) calls logged at or after `since`, an ISO time.
/// A missing log is no calls; a line that cannot be read is skipped.
pub fn calls_since(space_dir: &Path, since: &str) -> Calls {
    let mut total = Calls::default();
    for line in fs::read_to_string(space_dir.join(CALLS_FILE))
        .unwrap_or_default()
        .lines()
    {
        let Ok(v) = json::parse(line) else {
            continue;
        };
        if v.str_at("at").is_none_or(|at| at < since)
            || v.get("dry_run") == Some(&Value::Bool(true))
        {
            continue;
        }
        let num = |key: &str| v.num_at(key).unwrap_or(0);
        if v.get("second_opinion").is_some() {
            total.judged += num("judged");
            total.doubted += num("doubted");
        } else if let Some(name) = v.str_at("unknown_opening") {
            *total.openings.entry(name.to_string()).or_default() += 1;
        } else if v.get("lost_rule").is_some() {
            total.lost_rules += 1;
        } else if v.get("user_check").is_some() {
            continue;
        } else if v.get("error").is_some() {
            total.failed += 1;
        } else {
            // An answer kept from an earlier round was counted then.
            total.calls += u64::from(v.num_at("attempts") != Some(0));
            total.input_tokens += num("in");
            total.cached_tokens += num("cached");
            total.output_tokens += num("out");
        }
    }
    total
}

/// The calls of one backend on one UTC day.
#[derive(Debug, Default, PartialEq)]
pub struct DayCalls {
    /// `2026-11-24`.
    pub day: String,
    pub backend: String,
    pub calls: u64,
    pub input_tokens: u64,
    /// Of the input tokens, those read from the provider's cache.
    pub cached_tokens: u64,
    pub output_tokens: u64,
}

/// The real model calls logged at or after `since`, added up per day and
/// backend, oldest day first. Second opinions and failed rounds are not
/// model calls and are left out.
pub fn calls_by_day(space_dir: &Path, since: &str) -> Vec<DayCalls> {
    let mut out: Vec<DayCalls> = Vec::new();
    for line in fs::read_to_string(space_dir.join(CALLS_FILE))
        .unwrap_or_default()
        .lines()
    {
        let Ok(v) = json::parse(line) else {
            continue;
        };
        let (Some(at), Some(backend)) = (v.str_at("at"), v.str_at("backend")) else {
            continue;
        };
        if at < since
            || at.len() < 10
            || v.get("dry_run") == Some(&Value::Bool(true))
            || v.get("error").is_some()
            || v.num_at("attempts") == Some(0)
        {
            continue;
        }
        let day = &at[..10];
        let row = match out
            .iter()
            .position(|r| r.day == day && r.backend == backend)
        {
            Some(i) => &mut out[i],
            None => {
                out.push(DayCalls {
                    day: day.to_string(),
                    backend: backend.to_string(),
                    ..DayCalls::default()
                });
                out.last_mut().expect("just pushed")
            }
        };
        row.calls += 1;
        row.input_tokens += v.num_at("in").unwrap_or(0);
        row.cached_tokens += v.num_at("cached").unwrap_or(0);
        row.output_tokens += v.num_at("out").unwrap_or(0);
    }
    out.sort_by(|a, b| (&a.day, &a.backend).cmp(&(&b.day, &b.backend)));
    out
}

impl Session<'_> {
    /// Adds an answered call to the round's report. An answer kept from an
    /// earlier round was counted then.
    pub(super) fn count(&mut self, call: &Call) {
        if call.attempts == 0 {
            return;
        }
        self.report.calls += 1;
        self.report.tokens.0 += call.input_tokens;
        self.report.tokens.1 += call.cached_tokens;
        self.report.tokens.2 += call.output_tokens;
    }

    /// One line per model call: the source of every cost number.
    pub(super) fn log_call(
        &self,
        project: &str,
        call: &Call,
        records: usize,
        dropped: usize,
        error: Option<&str>,
    ) {
        let mut members = vec![
            ("at".to_string(), Value::Str(time::iso_utc(self.opts.now))),
            ("session".to_string(), Value::Str(self.id.clone())),
            ("project".to_string(), Value::Str(project.to_string())),
            ("backend".to_string(), Value::Str(call.backend.clone())),
            ("in".to_string(), Value::Num(call.input_tokens as f64)),
            ("cached".to_string(), Value::Num(call.cached_tokens as f64)),
            ("out".to_string(), Value::Num(call.output_tokens as f64)),
            ("records".to_string(), Value::Num(records as f64)),
            ("dropped".to_string(), Value::Num(dropped as f64)),
            ("attempts".to_string(), Value::Num(f64::from(call.attempts))),
            ("ms".to_string(), Value::Num(call.ms as f64)),
            ("dry_run".to_string(), Value::Bool(self.opts.dry_run)),
        ];
        if let Some(error) = error {
            members.push(("error".to_string(), Value::Str(error.to_string())));
        }
        if call.lost_links > 0 {
            members.push(("lost_links".to_string(), Value::Num(call.lost_links as f64)));
        }
        if !call.note.is_empty() {
            members.push(("note".to_string(), Value::Str(call.note.clone())));
        }
        self.append_call_line(&Value::Obj(members));
    }

    pub(super) fn append_call_line(&self, line: &Value) {
        let path = self.opts.space_dir.join(CALLS_FILE);
        let line = format!("{}\n", json::to_string(line));
        if let Some(dir) = path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        // One short append per call; lines from two processes do not mix.
        if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = file.write_all(line.as_bytes());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drain::drain;
    use crate::drain::tests::*;

    #[test]
    fn a_prompt_that_opens_like_an_unknown_program_is_counted_once() {
        let space = temp_space();
        let run = || drain(&opts(&space, false), &chain(&space, vec![Ok(REPLY)])).unwrap();
        handed(&space, 1, "<new-message from=\"a\">the port is 6432");
        for n in 2..42 {
            spool(&space, n, "s1", "event", "Edit", "/nowhere/a.rs", "- a", "");
        }
        // The turn goes on: the prompt is read now and again at its end.
        assert_eq!(run().calls, 1);
        assert!(calls_since(&space, "1970").unknown_openings().is_none());
        let too_long = format!("<{}-x> hi", "a".repeat(40));
        let known = [
            "<task-notification>ok",
            "<b>why</b>",
            "<-- this",
            "a <b-c>",
            "<2024-12-01 10:00> the hook failed",
            "<a-b@c> wrote",
            &too_long,
        ];
        for (n, text) in known.iter().enumerate() {
            handed(&space, 50 + n, text);
        }
        let members = r#""hook_event_name":"UserPromptSubmit","prompt":"<codex-tag> hi""#;
        hooked_by("codex", &space, 58, members);
        spool(&space, 60, "s1", "turn_end", "", "", "", "Done.");
        drain(&opts(&space, true), &chain(&space, vec![Ok(REPLY)])).unwrap();
        assert!(calls_since(&space, "1970").unknown_openings().is_none());
        run();
        let day = calls_since(&space, "1970");
        assert_eq!(day.calls, 2, "the line is no call");
        let said = day.unknown_openings().unwrap();
        assert!(said.starts_with("1 prompt(s)") && said.contains("<new-message>"));
        fs::remove_dir_all(&space).unwrap();
    }
}
