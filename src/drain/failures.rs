//! Why a session could not be finished, what is remembered of its tries, and
//! when it is parked.

use std::path::{Path, PathBuf};
use std::{fs, io};

use crate::chain::Got;
use crate::{kept_answer, space};

use super::events::release;
use super::{Options, Report};

/// Failed rounds before a session is parked.
pub(super) const MAX_ATTEMPTS: u32 = 3;
/// Sessions that kept failing, set aside.
pub(crate) const PARKED_DIR: &str = "state/parked";
pub(super) const ATTEMPTS_DIR: &str = "state/attempts";

/// What is remembered of a session that was begun and not finished: a file
/// of its own with the numbers in this order. Earlier versions wrote only the
/// first.
#[derive(Default)]
pub(super) struct Failures {
    /// Failed tries that count, since the last part that was finished.
    pub(super) tries: u32,
    /// Unix seconds of the last failure, counted or not. For a session that
    /// was begun and has not failed since, when its work began.
    pub(super) last_at: u64,
    /// How often the check of a record about the user got no answer, since
    /// the last finished part. Counted apart: the rule is given up for its
    /// own failures.
    pub(super) checks: u32,
    /// How often the size of a part has been halved for this session.
    pub(super) halvings: u32,
    /// The name of the last request of the user's that a finished part was
    /// shown (see [`stem`]).
    pub(super) sent: String,
}

impl Failures {
    pub(super) fn file(space_dir: &Path, session: &str) -> PathBuf {
        space_dir.join(ATTEMPTS_DIR).join(space::safe_name(session))
    }

    pub(super) fn of(space_dir: &Path, session: &str) -> Failures {
        let text = fs::read_to_string(Failures::file(space_dir, session)).unwrap_or_default();
        let mut words = text.split_whitespace();
        let mut next = || words.next().and_then(|n| n.parse().ok()).unwrap_or(0);
        Failures {
            tries: next() as u32,
            last_at: next(),
            checks: next() as u32,
            halvings: next() as u32,
            sent: words.next().unwrap_or("").to_string(),
        }
    }

    pub(super) fn save(&self, space_dir: &Path, session: &str) {
        if fs::create_dir_all(space_dir.join(ATTEMPTS_DIR)).is_ok() {
            let line = format!(
                "{} {} {} {} {}",
                self.tries, self.last_at, self.checks, self.halvings, self.sent
            );
            let _ = fs::write(Failures::file(space_dir, session), line);
        }
    }

    /// Ends the count: the session's events are records now, or parked.
    pub(super) fn settle(space_dir: &Path, session: &str) {
        let _ = fs::remove_file(Failures::file(space_dir, session));
        kept_answer::settle(space_dir, session);
    }
}

/// Why a session could not be finished.
pub(super) struct Fail {
    pub(super) why: String,
    pub(super) cause: Cause,
    /// Whether it was the check of a record about the user that failed.
    pub(super) check: bool,
}

#[derive(Clone, Copy)]
pub(super) enum Cause {
    /// The disk, not the batch: counted against no session, so that a full
    /// disk or a locked file does not park everything in three rounds.
    Store,
    /// The model gave no usable answer.
    Model(Got),
}

impl Cause {
    /// Whether the model works, so that only this session's request fails.
    pub(super) fn model_works(self) -> bool {
        matches!(self, Cause::Model(Got::Empty | Got::Unusable))
    }

    /// Whether the round was a failed try of the session.
    pub(super) fn counts(self) -> bool {
        self.model_works() || matches!(self, Cause::Model(Got::TooMuch))
    }

    /// Whether less at once may help.
    fn shrinks(self) -> bool {
        matches!(self, Cause::Model(Got::Empty | Got::TooMuch))
    }

    /// Whether a model was asked for this session and failed it.
    fn asked(self) -> bool {
        !matches!(self, Cause::Store | Cause::Model(Got::NotAsked))
    }
}

impl From<io::Error> for Fail {
    fn from(e: io::Error) -> Fail {
        Fail {
            why: format!("store: {e}"),
            cause: Cause::Store,
            check: false,
        }
    }
}

/// Puts the events of a session that could not be finished back for the next
/// round, or parks them when this was the last try that counts.
pub(super) fn set_back(opts: &Options, report: &mut Report, id: &str, claim: &Path, fail: &Fail) {
    let mut past = Failures::of(opts.space_dir, id);
    if fail.check {
        past.checks += u32::from(fail.cause.counts());
    } else {
        past.tries += u32::from(fail.cause.counts());
        past.halvings += u32::from(past.tries == 2 && fail.cause.shrinks());
    }
    if fail.cause.asked() {
        past.last_at = opts.now;
    }
    if opts.dry_run || past.tries < MAX_ATTEMPTS {
        if !opts.dry_run && fail.cause.asked() {
            past.save(opts.space_dir, id);
        }
        release(claim, &opts.space_dir.join(space::SPOOL_DIR));
        report.failed += 1;
    } else {
        let parked =
            opts.space_dir
                .join(PARKED_DIR)
                .join(format!("{}-{}", space::safe_name(id), opts.now));
        release(claim, &parked);
        let _ = fs::write(parked.join("why.txt"), &fail.why);
        Failures::settle(opts.space_dir, id);
        report.parked += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chain::Chain;
    use crate::chain::Class;
    use crate::drain::drain;
    use crate::drain::session::MAX_BATCH_CHARS;
    use crate::drain::tests::*;
    use crate::drain::waiting::backlog;
    use crate::drain::waiting::pending;
    use crate::drain::waiting::unpark;

    #[test]
    fn a_batch_that_keeps_failing_is_parked_after_three_rounds() {
        let space = temp_space();
        turn(&space, "s1", 1);
        for round in 1..=2 {
            let report = drain(
                &opts(&space, false),
                &chain(&space, vec![Ok("nonsense"), Ok("more nonsense")]),
            )
            .unwrap();
            assert_eq!(
                (
                    report.failed,
                    report.parked,
                    files(&space.join(space::SPOOL_DIR))
                ),
                (1, 0, 4),
                "round {round}"
            );
        }
        let report = drain(
            &opts(&space, false),
            &chain(&space, vec![Ok("nonsense"), Ok("more nonsense")]),
        )
        .unwrap();
        assert_eq!(
            (
                report.failed,
                report.parked,
                files(&space.join(space::SPOOL_DIR))
            ),
            (0, 1, 0)
        );
        assert_eq!(backlog(&space), (0, 1));
        let parked = fs::read_dir(space.join(PARKED_DIR))
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        assert_eq!(files(&parked), 4, "parked events are kept, not deleted");
        assert!(
            fs::read_to_string(parked.join("why.txt"))
                .unwrap()
                .contains("unusable reply")
        );
        assert_eq!(unpark(&space).unwrap(), 1);
        assert_eq!(backlog(&space), (4, 0));
        let failed = Failures::of(&space, "s1");
        assert_eq!((failed.tries, failed.last_at), (0, NOW));
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn when_no_backend_can_answer_nothing_is_lost_and_nothing_counts_as_a_failed_try() {
        let space = temp_space();
        turn(&space, "s1", 1);
        turn(&space, "s2", 10);
        for _ in 0..5 {
            let report = drain(
                &opts(&space, false),
                &chain(&space, vec![Err(Class::Quota)]),
            )
            .unwrap();
            assert!(report.no_model.is_some() && report.parked == 0);
            assert_eq!(
                files(&space.join(space::SPOOL_DIR)),
                8,
                "both sessions stay queued"
            );
        }
        assert_eq!(
            Failures::of(&space, "s1").tries,
            0,
            "an unavailable model is not the batch's fault"
        );
        fs::remove_dir_all(&space).unwrap();
    }

    /// Fails at each prompt that holds one of `words` and answers the others
    /// with [`REPLY`]. Counts the prompts.
    struct FailsAt {
        words: &'static [&'static str],
        class: Class,
        asked: std::rc::Rc<std::cell::Cell<usize>>,
    }

    impl crate::chain::Backend for FailsAt {
        fn name(&self) -> &str {
            "fake:some"
        }
        fn provider(&self) -> &str {
            "fake"
        }
        fn call(
            &self,
            _system: &str,
            user: &str,
        ) -> Result<crate::chain::Reply, crate::chain::Failure> {
            self.asked.set(self.asked.get() + 1);
            if self.words.iter().any(|word| user.contains(word)) {
                return Err(crate::chain::Failure {
                    class: self.class,
                    message: "failed on purpose".into(),
                });
            }
            Ok(crate::chain::Reply {
                text: REPLY.into(),
                input_tokens: 1,
                cached_tokens: 0,
                output_tokens: 1,
            })
        }
    }

    /// A chain of one [`FailsAt`] and its count of prompts.
    fn fails_at(
        space: &Path,
        words: &'static [&'static str],
        class: Class,
    ) -> (Chain, std::rc::Rc<std::cell::Cell<usize>>) {
        let asked = std::rc::Rc::default();
        let backend = FailsAt {
            words,
            class,
            asked: std::rc::Rc::clone(&asked),
        };
        (Chain::new(vec![Box::new(backend)], space), asked)
    }

    #[test]
    fn a_request_a_working_model_gives_nothing_for_is_parked_and_holds_nobody_back() {
        for class in [Class::Empty, Class::Refused] {
            let space = temp_space();
            let ill = &["Signed: s2.", "Signed: s4."];
            let (chain, _) = fails_at(&space, ill, class);
            long_turn(&space, "s2", 1);
            long_turn(&space, "s4", 5);
            for round in 0..=4 {
                long_turn(&space, "s1", 100 * round + 10);
                long_turn(&space, "s3", 100 * round + 40);
                let report = drain(&opts_after(&space, 10 * round as u64), &chain).unwrap();
                // Whose fault a refusal is shows only behind an answer; that
                // of an empty reply a small request tells at once.
                let expected = match (class, round) {
                    (Class::Refused, 0 | 1) => (0, 0, true),
                    (Class::Refused, 4) | (Class::Empty, 2) => (2, 2, false),
                    _ => (2, 0, false),
                };
                let parked = report.parked;
                assert_eq!((report.calls, parked, report.no_model.is_some()), expected);
            }
            assert_eq!(backlog(&space), (0, 2));

            long_turn(&space, "s2", 1000);
            for round in 5..9 {
                let report = drain(&opts_after(&space, 10 * round), &chain).unwrap();
                assert_eq!(report.no_model.is_some(), class == Class::Refused);
            }
            // The only session there is ends as well.
            let left = if class == Class::Refused {
                (4, 2)
            } else {
                (0, 3)
            };
            assert_eq!(backlog(&space), left);
            fs::remove_dir_all(&space).unwrap();
        }
    }

    #[test]
    fn a_model_with_only_empty_replies_is_asked_for_one_session_a_round() {
        let space = temp_space();
        for (n, session) in ["s1", "s2", "s3"].into_iter().enumerate() {
            long_turn(&space, session, 1 + 10 * n);
        }
        let (chain, asked) = fails_at(&space, &["Signed: ", "connection test"], Class::Empty);
        for (minute, asks) in [(0, 3), (9, 0), (10, 3), (19, 0), (20, 3)] {
            let report = drain(&opts_after(&space, minute), &chain).unwrap();
            assert!(report.no_model.is_some());
            assert_eq!(
                asked.replace(0),
                asks,
                "{minute}: with one repair and one small request"
            );
            for session in ["s1", "s2", "s3"] {
                assert_eq!(Failures::of(&space, session).tries, 0);
                assert_eq!(exchanges(&space, session), 1);
            }
        }
        assert_eq!(backlog(&space), (12, 0));
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn a_session_that_gets_further_is_not_parked() {
        let space = temp_space();
        let big = "x".repeat(MAX_BATCH_CHARS / 2 + 100);
        for (n, file) in ["/nowhere/a", "/nowhere/b", "/nowhere/c"]
            .iter()
            .enumerate()
        {
            spool(&space, 1 + n, "s1", "event", "Edit", file, &big, "");
        }
        spool(&space, 9, "s1", "turn_end", "", "", "", "Done.");
        let part = Ok(r#"{"records":[]}"#);
        for answered in [0, 0, 1, 1] {
            let script = [vec![part; answered], vec![Ok("nonsense"); 2]].concat();
            let report = drain(&opts(&space, false), &chain(&space, script)).unwrap();
            assert_eq!((report.failed, report.parked), (1, 0));
        }
        assert_eq!(Failures::of(&space, "s1").tries, 1, "since the last part");
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn what_is_too_much_for_a_local_model_is_halved_and_then_parked() {
        let space = temp_space();
        long_turn(&space, "s1", 1);
        long_turn(&space, "s2", 11);
        let (chain, asked) = fails_at(&space, &["Signed: s1."], Class::TooMuch);
        let round = |n: u64| drain(&opts_after(&space, 3 * n), &chain).unwrap();
        assert_eq!((round(0).failed, asked.get()), (2, 1), "s2 waits a round");
        assert_eq!((round(1).failed, asked.get()), (1, 3), "s2 is answered");
        let past = Failures::of(&space, "s1");
        assert_eq!((past.tries, past.halvings), (2, 1));
        assert_eq!((round(2).parked, asked.get()), (1, 4));

        // Half the size: each of two changes is a part of its own.
        let big = "x".repeat(MAX_BATCH_CHARS / 3);
        for (n, file) in ["/nowhere/a", "/nowhere/b"].iter().enumerate() {
            spool(&space, 31 + n, "s3", "event", "Edit", file, &big, "");
        }
        spool(&space, 39, "s3", "turn_end", "", "", "", "Done.");
        past.save(&space, "s3");
        assert_eq!((round(3).failed, asked.get()), (0, 6));
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn a_session_that_times_out_waits_from_then_on_and_is_not_parked() {
        let space = temp_space();
        for (n, session) in ["s1", "s2", "s3"].into_iter().enumerate() {
            long_turn(&space, session, 1 + 10 * n);
        }
        let words = &["Signed: s1.", "Signed: s2."];
        let (chain, asked) = fails_at(&space, words, Class::Transient);
        // A round a minute. The chain rests the model for two after a
        // time-out: the round between asks nobody and moves nobody.
        let mut prompts = Vec::new();
        for minute in 0..9 {
            if minute == 5 {
                // Its turn ended a little after s2 had failed.
                long_turn(&space, "s4", 60 + 120 + 30);
            }
            let report = drain(&opts_after(&space, minute), &chain).unwrap();
            assert!(report.no_model.is_some() && report.parked == 0);
            prompts.push(asked.replace(0));
        }
        // s1, then s2, then s3 is answered and s1 has its turn again. After it
        // s2 comes before s4, which is answered next.
        assert_eq!(prompts, [1, 0, 1, 0, 2, 0, 1, 0, 2]);
        let waits = |session| pending(&space, 100).iter().any(|p| p.session == session);
        assert!(!waits("s3") && !waits("s4"));
        let past = |session| Failures::of(&space, session);
        assert_eq!((past("s1").tries, past("s1").last_at), (0, NOW + 480));
        assert_eq!((past("s2").tries, past("s2").last_at), (0, NOW + 360));
        // What an earlier version wrote.
        fs::write(Failures::file(&space, "s9"), "2").unwrap();
        assert_eq!((past("s9").tries, past("s9").last_at), (2, 0));
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn a_disk_error_ends_the_round_at_once() {
        let space = temp_space();
        long_turn(&space, "s1", 1);
        long_turn(&space, "s2", 10);
        fs::write(space.join("log"), "in the way of the folder").unwrap();
        let report = drain(&opts(&space, false), &chain(&space, vec![Ok(REPLY)])).unwrap();
        assert_eq!((report.sessions, report.failed), (1, 1));
        assert!(report.no_model.unwrap().starts_with("store: "));
        assert_eq!(files(&space.join(space::SPOOL_DIR)), 8);
        fs::remove_dir_all(&space).unwrap();
    }
}
