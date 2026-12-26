//! How fast a space's queue is worked off (docs/DESIGN.md §9.3): how many
//! requests a model gets in an hour and in a day, how often the program
//! starts a round by itself, and what is told about the work that waits.
//!
//! Waiting for a limit or for the next round is planned and no fault.

use std::fs;
use std::path::Path;

use crate::chain::Chain;
use crate::drain::{Health, Options};
use crate::{space, spool};

pub const HOUR: u64 = 3600;
pub const DAY: u64 = 24 * HOUR;
/// When the last round that asked a model began, in Unix seconds.
const ROUND_FILE: &str = "state/pace";
pub const MAX_MINUTES: u64 = 1440;
/// Work that is older than this while a limit holds the queue shows that
/// more comes in than goes out. A session that never ended waits a day.
const BEHIND: u64 = DAY + HOUR;

/// How many requests a model may be sent; 0 for no limit.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Limits {
    pub hourly: usize,
    pub daily: usize,
}

/// Whether an option of a `backend` line is one of [`Limits`].
pub fn is_limit(option: &str) -> bool {
    option.starts_with("hourly=") || option.starts_with("daily=")
}

impl Limits {
    /// Reads `hourly=` and `daily=` from a line's options, and says which of
    /// them could not be read and so limits nothing.
    pub fn read(options: &[&str]) -> (Limits, Vec<String>) {
        let mut limits = Limits::default();
        let mut problems = Vec::new();
        for option in options.iter().filter(|o| is_limit(o)) {
            let (key, value) = option.split_once('=').unwrap_or_default();
            match value.parse() {
                Ok(most) if key == "hourly" => limits.hourly = most,
                Ok(most) => limits.daily = most,
                Err(_) => problems.push(format!("{option} is not a number and limits nothing")),
            }
        }
        (limits, problems)
    }

    /// When a model that was asked at `calls` may be asked again and which
    /// limit it waits for, or `None` when there is room now.
    pub fn rest(&self, calls: &[u64], now: u64) -> Option<(u64, String)> {
        [(self.hourly, HOUR, "an hour"), (self.daily, DAY, "a day")]
            .into_iter()
            .filter_map(|(most, span, name)| {
                let mut counted: Vec<u64> = calls.iter().map(|at| at + span).collect();
                counted.retain(|&end| end > now);
                counted.sort_unstable();
                (most > 0 && counted.len() >= most).then(|| {
                    let until = counted[counted.len() - most];
                    (
                        until,
                        format!("its limit of {most} calls {name} is used up"),
                    )
                })
            })
            .max()
    }
}

/// The space's `pace` setting: minutes between the rounds that the program
/// starts itself, 0 for off.
pub fn minutes(setting: &str) -> Result<u64, String> {
    match setting {
        "" | "off" => Ok(0),
        _ => match setting.parse() {
            Ok(minutes @ 1..=MAX_MINUTES) => Ok(minutes),
            _ => Err(format!(
                "pace = {setting} is neither off nor 1 to {MAX_MINUTES} minutes, so it is off"
            )),
        },
    }
}

/// The pace a drain keeps.
#[derive(Debug, Default, Clone, Copy)]
pub struct Pace {
    pub minutes: u64,
    /// Whether this drain waits for it. One that a person starts, or the end
    /// of a session, does not.
    pub waits: bool,
}

impl Pace {
    /// The space's own, for a drain that does not wait.
    pub fn of(config: Option<&space::Config>, problems: &mut Vec<String>) -> Pace {
        let minutes = minutes(config.map_or("", |c| c.pace.as_str())).unwrap_or_else(|problem| {
            problems.push(problem);
            0
        });
        let waits = false;
        Pace { minutes, waits }
    }

    /// When the next round is due, if it is not due yet.
    pub fn next(&self, space_dir: &Path, now: u64) -> Option<u64> {
        if self.minutes == 0 {
            return None;
        }
        let last: u64 = fs::read_to_string(space_dir.join(ROUND_FILE))
            .ok()?
            .trim()
            .parse()
            .ok()?;
        let due = last + self.minutes * 60;
        // A clock that was set back does not hold the queue.
        (last <= now && due > now).then_some(due)
    }

    /// Notes that a round which began at `now` asked a model.
    pub fn note(&self, space_dir: &Path, now: u64) {
        if self.minutes > 0 {
            let _ = crate::newfile::replace_private(&space_dir.join(ROUND_FILE), &now.to_string());
        }
    }
}

/// Starts a round that does not wait for the pace: a session ended, or its
/// conversation was compacted and goes on from the memory. Without a pace
/// the end of the turn has started one already.
pub fn start_now(space_dir: &Path, name: &str) {
    let paced = space::read_config(space_dir).is_ok_and(|c| minutes(&c.pace).unwrap_or(0) > 0);
    if paced {
        crate::drain::process::start_own_command("drain", name);
    }
}

/// Why a drain asks no model now although nothing is wrong, if so.
pub fn rest(opts: &Options, chain: &Chain) -> Option<String> {
    let paced = opts.pace.next(opts.space_dir, opts.now);
    let until = paced
        .filter(|_| opts.pace.waits)
        .max(chain.rest(opts.now))?;
    let minutes = until.saturating_sub(opts.now).div_ceil(60);
    Some(format!("a planned rest for {minutes} min"))
}

/// The work that waits to become records.
pub struct Queue {
    pub events: usize,
    /// Unix seconds since when the oldest of them waits.
    pub since: Option<u64>,
    /// When the queue goes on, while a limit or the pace holds it.
    pub goes_on: Option<u64>,
    /// Whether a limit holds it, and not the pace alone.
    pub limited: bool,
    /// More comes in than the limit lets out.
    pub behind: bool,
}

impl Queue {
    pub fn of(space_dir: &Path, health: &Health, now: u64) -> Queue {
        // By when the files were written: an event that was imported or
        // replayed carries an older time in its name.
        let since = spool::list(&space_dir.join(space::SPOOL_DIR))
            .unwrap_or_default()
            .iter()
            .filter_map(|file| fs::metadata(file).ok()?.modified().ok())
            .min()
            .and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|at| at.as_secs());
        let limit = health.chain.rest(now);
        let pace = health.pace.next(space_dir, now);
        Queue {
            events: health.waiting,
            since,
            goes_on: limit.max(pace).filter(|_| health.waiting > 0),
            limited: limit.is_some(),
            behind: limit.is_some() && since.is_some_and(|at| at + BEHIND < now),
        }
    }

    /// What `quipu status` and `mem_status` add about it.
    pub fn lines(&self, now: u64) -> Vec<String> {
        let clock = |at: u64| crate::time::iso_local(at)[..16].replace('T', " ");
        let mut lines = Vec::new();
        if let Some(until) = self.goes_on {
            lines.push(format!(
                "queue: {} event(s) wait for the {}, the oldest since {}; it goes on at {}, or when an agent works next. What was asked and answered is recorded already",
                self.events,
                if self.limited { "limit of the models" } else { "next round (pace)" },
                self.since.map_or("just now".into(), clock),
                clock(until),
            ));
        }
        lines.extend(self.warning(now));
        lines
    }

    pub fn warning(&self, now: u64) -> Option<String> {
        let hours = now.saturating_sub(self.since?) / HOUR;
        self.behind.then(|| {
            format!(
                "queue: the oldest work has waited {hours} h: more comes in than the limit lets out. Raise hourly= or daily=, or add a backup model"
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chain::{self, Got, tests::Scripted};
    use crate::drain::{drain, run_locked, tests as drained};
    use drained::{REPLY, opts_after, temp_space, turn};

    fn scripted(space: &Path, replies: usize, limits: Limits) -> Chain {
        let script = vec![Ok(REPLY); replies];
        Chain::new(vec![Box::new(Scripted::new("fake:1", script))], space).limited(vec![limits])
    }

    fn exchanges(space: &Path, session: &str) -> usize {
        let index = crate::index::Index::open(space).unwrap();
        let records = index.by_session(session).unwrap();
        records.iter().filter(|r| r.kind == "exchange").count()
    }

    /// A turn whose answer is long enough to be kept.
    fn answered(space: &Path, session: &str, first: usize) {
        turn(space, session, first);
        let said = "The hook renames the file and leaves the flush to the drain, which has time.";
        let end = format!("{said} Tests pass on both systems.");
        drained::spool(space, first + 3, session, "turn_end", "", "", "", &end);
    }

    #[test]
    fn a_limit_ends_when_enough_calls_are_old() {
        let limits = Limits {
            hourly: 2,
            daily: 3,
        };
        let until = |calls: &[u64], now| limits.rest(calls, now).map(|(until, _)| until);
        assert_eq!(until(&[1000], 1100), None);
        assert_eq!(until(&[1000, 1050], 1100), Some(1000 + HOUR));
        // A repair took one more than the limit: two have to pass.
        assert_eq!(until(&[1050, 1000, 1060], 1100), Some(1000 + DAY));
        assert_eq!(until(&[1000, 1050], 1000 + HOUR), None);
        assert_eq!(until(&[1000, 1050, 9000], 9000 + HOUR), Some(1000 + DAY));
        assert_eq!(Limits::default().rest(&[1; 999], 2), None);
    }

    #[test]
    fn a_limit_holds_for_every_kind_of_backend() {
        for kind in ["ollama", "opencode", "claude", "codex", "command"] {
            for limit in ["hourly=2", "daily=2"] {
                let space = temp_space();
                let line = [format!("{kind} m {limit}")];
                let (chain, problems) =
                    chain::from_config_with(&line, &space, &|_| Some("-".into()));
                assert!(problems.is_empty(), "{problems:?}");
                assert_eq!(chain.rest(1100), None);
                let calls = format!("{{\"{kind}:m\":{{\"calls\":[1000,1050]}}}}");
                fs::create_dir_all(space.join("state")).unwrap();
                fs::write(space.join("state/chain.json"), calls).unwrap();
                let third = chain.complete("s", "u", 1100, &|_| Ok(())).unwrap_err();
                assert_eq!(third.got, Got::NotAsked, "{kind} {limit}: {}", third.why);
                assert!(chain.rest(1100).is_some());
                assert!(chain.any_ready(1100), "nothing is wrong with it");
                assert!(chain.status(1100)[0].contains("is used up"));
                fs::remove_dir_all(&space).unwrap();
            }
        }
        let (_, problems) =
            chain::from_config(&["claude m hourly=x".into()], Path::new("/nowhere"));
        assert_eq!(problems.len(), 1, "a limit that is not kept is said");
    }

    #[test]
    fn work_over_the_limit_waits_its_turn_and_only_its_exchanges_are_written() {
        let space = temp_space();
        for (n, session) in ["s1", "s2", "s3"].into_iter().enumerate() {
            answered(&space, session, 1 + 10 * n);
        }
        let limits = Limits {
            hourly: 1,
            daily: 0,
        };
        let model = scripted(&space, 3, limits);
        for (hour, left) in [(0, 8), (0, 8), (1, 4), (2, 0)] {
            let report = drain(&opts_after(&space, 61 * hour), &model).unwrap();
            assert!(report.calls <= 1);
            let waiting = spool::list(&space.join(space::SPOOL_DIR)).unwrap();
            assert_eq!(waiting.len(), left, "hour {hour}");
            // The oldest first: what is left are the later sessions.
            let first = 1 + (12 - left) / 4 * 10;
            assert!(waiting.iter().all(|f| {
                let name = f.file_stem().unwrap().to_string_lossy();
                name[..20].parse::<usize>().unwrap() >= first
            }));
            for session in ["s1", "s2", "s3"] {
                assert_eq!(exchanges(&space, session), 1, "{session}, hour {hour}");
            }
        }
        assert_eq!(crate::drain::calls_since(&space, "1970").failed, 0);
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn a_round_that_the_program_starts_waits_for_the_pace() {
        let space = temp_space();
        let model = scripted(&space, 3, Limits::default());
        let run = |minute, waits| {
            let mut opts = opts_after(&space, minute);
            opts.pace = Pace { minutes: 60, waits };
            run_locked(&opts, &model).unwrap().unwrap().calls
        };
        answered(&space, "s1", 1);
        assert_eq!(run(0, true), 1, "none was before it");
        answered(&space, "s2", 11);
        assert_eq!((run(59, true), exchanges(&space, "s2")), (0, 1));
        assert_eq!(run(60, true), 1);
        answered(&space, "s3", 21);
        assert_eq!((run(61, true), run(61, false)), (0, 1), "asked for by hand");
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn the_queue_says_when_it_goes_on_and_that_it_only_grows() {
        let space = temp_space();
        fs::write(
            space.join(space::CONFIG_FILE),
            "machine_id = 7\nbackend = claude m daily=1\npace = 30\n",
        )
        .unwrap();
        fs::create_dir_all(space.join("state")).unwrap();
        turn(&space, "s1", 1);
        let now = crate::time::now_secs();
        let queue = || Queue::of(&space, &Health::of(&space), now);
        assert!(queue().lines(now).is_empty(), "nothing holds it");

        fs::write(space.join(ROUND_FILE), now.to_string()).unwrap();
        assert_eq!(queue().goes_on, Some(now + 1800));
        assert!(queue().lines(now)[0].contains("next round"));
        let state = format!("{{\"claude:m\":{{\"calls\":[{now}]}}}}");
        fs::write(space.join("state/chain.json"), state).unwrap();
        let held = queue();
        assert_eq!((held.goes_on, held.behind), (Some(now + DAY), false));
        assert_eq!(held.lines(now).len(), 1);

        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(BEHIND + 60);
        let file = &spool::list(&space.join(space::SPOOL_DIR)).unwrap()[0];
        let file = fs::OpenOptions::new().write(true).open(file).unwrap();
        file.set_modified(old).unwrap();
        assert!(queue().behind && queue().lines(now)[1].contains("waited 25 h"));
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn a_pace_that_cannot_be_read_is_off_and_said() {
        assert_eq!(
            [minutes(""), minutes("off"), minutes("60")],
            [Ok(0), Ok(0), Ok(60)]
        );
        for wrong in ["0", "hourly", "-5", "1441"] {
            assert!(minutes(wrong).is_err(), "{wrong}");
        }
    }
}
