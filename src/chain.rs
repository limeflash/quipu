//! The model chain (docs/DESIGN.md §9).
//!
//! A chain is an ordered list of backends: the first is the main one, the
//! rest are backups. A call goes to the first backend that is allowed to
//! take it. What a backend answered is checked by the caller; a reply that
//! does not pass is sent back once with the reason, and then the next
//! backend is tried.
//!
//! Failures are classified, and each class has its own consequence
//! (docs/engram.md §3.4): a quota error backs off with doubling delays,
//! a retired model is switched off until the configuration changes, an
//! authentication error blocks the whole provider for this call, a network
//! error and a refused request are retried soon, a model that replies with
//! no text a little later. State is kept in a small file so that every
//! process honours the same back-off.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::json::{self, Value};
use crate::limit::{self, Limit};
use crate::pace::{DAY, HOUR, Limits};

pub mod local;

const CALL_TIMEOUT: Duration = Duration::from_secs(180);
/// An agent's own sign-in check is local and quick; a hung one tells nothing.
const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(10);
const QUOTA_FIRST_BLOCK: u64 = 900;
const QUOTA_MAX_BLOCK: u64 = 7200;
const AUTH_BLOCK: u64 = 3600;
const TRANSIENT_BLOCK: u64 = 120;
/// How long a model rests that gave nothing, also when asked again.
const EMPTY_BLOCK: u64 = 600;
/// A model its provider says is gone is left alone for a day, not for good:
/// the verdict is read from an error message and can be wrong.
const RETIRED_BLOCK: u64 = 86_400;
const STATE_FILE: &str = "state/chain.json";
/// How much of a failure's text is kept: enough for the sentence that says
/// when a limit resets and where to lift it.
const MAX_SAID: usize = 600;

pub struct Reply {
    pub text: String,
    /// All input tokens, cached ones included.
    pub input_tokens: u64,
    /// The part of the input the provider served from its cache.
    pub cached_tokens: u64,
    pub output_tokens: u64,
}

/// The small fixed request that tells whether a backend works.
const PROBE: (&str, &str) = (
    "Reply with one JSON object and nothing else: {\"records\": []}",
    "This is a connection test. There is nothing to record.",
);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    /// 429, "usage limit": back off, doubling.
    Quota,
    /// 404/410, "model not found": off until the configuration changes.
    Retired,
    /// 401/403, not signed in: the provider is skipped.
    Auth,
    /// 400/413/422: this one request is refused, it may be too long.
    Refused,
    /// Network, 5xx, timeout: try again soon.
    Transient,
    /// The request is too much for a model on this machine: it did not end in
    /// its time, or does not fit into its context.
    TooMuch,
    /// The backend answered, but not with a model's reply.
    Output,
    /// The model replied with no text.
    Empty,
}

#[derive(Debug)]
pub struct Failure {
    pub class: Class,
    pub message: String,
}

impl Failure {
    fn new(class: Class, message: impl Into<String>) -> Failure {
        let message: String = message.into();
        // A provider may quote what it was sent, and this text is written
        // down. Cut before shortening: half a secret would pass the rules.
        Failure {
            class,
            message: crate::redact::redact(&message)
                .chars()
                .take(MAX_SAID)
                .collect(),
        }
    }
}

pub trait Backend {
    /// Unique in a chain, e.g. `ollama:deepseek-v4.1-flash`.
    fn name(&self) -> &str;
    /// Backends of one provider share credentials.
    fn provider(&self) -> &str;
    fn call(&self, system: &str, user: &str) -> Result<Reply, Failure>;
    /// Whether its command-line agent says it is signed in, asked without a
    /// request to the model. `None` for a backend with no such agent, or
    /// when the agent could not tell.
    fn signed_in(&self) -> Option<bool> {
        None
    }
    /// Whether [`Backend::signed_in`] has anyone to ask.
    fn has_sign_in(&self) -> bool {
        false
    }
    /// How a person restores its access: the command that signs its agent
    /// in or makes a new token, and the secret it is saved as, if any.
    fn access_fix(&self) -> (&'static str, &'static str) {
        ("", "")
    }
}

#[derive(Debug, PartialEq)]
pub struct NoAnswer {
    pub why: String,
    pub got: Got,
}

/// The most that any backend gave when none gave a usable answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Got {
    /// Nothing was sent: there is no backend, or every one is waiting.
    NotAsked,
    /// No word of a model: none could be reached, or its limit is used up.
    Silence,
    /// The request is too much for a model on this machine, and no other
    /// backend waits out a limit.
    TooMuch,
    /// A refusal, or no text also when asked again, from a backend that has
    /// just answered another request, when no other backend waits out a
    /// limit: the fault is this one's. Else it is [`Got::Silence`].
    Empty,
    /// Text that could not be used: the request, not the chain, is the
    /// likely problem.
    Unusable,
}

/// What one completed call cost.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Call {
    pub backend: String,
    pub input_tokens: u64,
    pub cached_tokens: u64,
    pub output_tokens: u64,
    /// Model requests made, repairs and failed backends included.
    pub attempts: u32,
    pub ms: u64,
    /// Something about this call worth a line in the call log: why a reply
    /// was sent back for repair (a repair costs the whole prompt again), or
    /// what the caller let pass.
    pub note: String,
    /// Links to other records in the reply that led nowhere, as the caller
    /// counted them.
    pub lost_links: usize,
}

#[derive(Debug, Default, Clone, PartialEq)]
struct BackendState {
    blocked_until: u64,
    strikes: u32,
    disabled: bool,
    last_error: String,
    /// When it last failed; 0 when it has not since it last answered.
    failed_at: u64,
    /// The usage limit the last failure was about.
    limit: Option<Limit>,
    /// Times of the calls of the last day.
    calls: Vec<u64>,
}

pub struct Chain {
    backends: Vec<Box<dyn Backend>>,
    /// Those of each backend, in the same order.
    limits: Vec<Limits>,
    state_path: PathBuf,
    space_dir: PathBuf,
    /// When each backend last answered.
    answered: RefCell<HashMap<String, u64>>,
}

impl Chain {
    pub fn new(backends: Vec<Box<dyn Backend>>, space_dir: &Path) -> Chain {
        Chain {
            limits: vec![Limits::default(); backends.len()],
            backends,
            state_path: space_dir.join(STATE_FILE),
            space_dir: space_dir.to_path_buf(),
            answered: RefCell::default(),
        }
    }

    /// The same chain with the limits of its backends, in their order.
    pub fn limited(mut self, limits: Vec<Limits>) -> Chain {
        assert_eq!(limits.len(), self.backends.len());
        self.limits = limits;
        self
    }

    pub fn is_empty(&self) -> bool {
        self.backends.is_empty()
    }

    pub fn has_provider(&self, provider: &str) -> bool {
        self.backends.iter().any(|b| b.provider() == provider)
    }

    fn load(&self) -> HashMap<String, BackendState> {
        let mut out = HashMap::new();
        let Some(Value::Obj(members)) = fs::read_to_string(&self.state_path)
            .ok()
            .and_then(|t| json::parse(&t).ok())
        else {
            return out;
        };
        for (name, v) in members {
            let num = |key: &str| v.num_at(key).unwrap_or(0);
            out.insert(
                name,
                BackendState {
                    blocked_until: num("blocked_until"),
                    strikes: num("strikes") as u32,
                    disabled: v.get("disabled") == Some(&Value::Bool(true)),
                    last_error: v.str_at("last_error").unwrap_or("").to_string(),
                    failed_at: num("failed_at"),
                    limit: v.get("limit").map(|l| Limit {
                        window: l.str_at("window").unwrap_or("").to_string(),
                        resets_at: l.num_at("resets_at").unwrap_or(0),
                        link: l.str_at("link").unwrap_or("").to_string(),
                    }),
                    calls: v
                        .get("calls")
                        .and_then(Value::as_array)
                        .map(|c| {
                            c.iter()
                                .filter_map(|n| {
                                    if let Value::Num(n) = n {
                                        Some(*n as u64)
                                    } else {
                                        None
                                    }
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                },
            );
        }
        out
    }

    /// Written whole and renamed. Two processes saving at once: the last one
    /// wins, which loses at most one back-off and is accepted.
    fn save(&self, state: &HashMap<String, BackendState>) {
        let mut members: Vec<(String, Value)> = state
            .iter()
            .map(|(name, s)| {
                let mut fields = vec![
                    (
                        "blocked_until".to_string(),
                        Value::Num(s.blocked_until as f64),
                    ),
                    ("strikes".to_string(), Value::Num(f64::from(s.strikes))),
                    ("disabled".to_string(), Value::Bool(s.disabled)),
                    ("last_error".to_string(), Value::Str(s.last_error.clone())),
                    ("failed_at".to_string(), Value::Num(s.failed_at as f64)),
                    (
                        "calls".to_string(),
                        Value::Arr(s.calls.iter().map(|&t| Value::Num(t as f64)).collect()),
                    ),
                ];
                if let Some(l) = &s.limit {
                    fields.push((
                        "limit".to_string(),
                        Value::Obj(vec![
                            ("window".to_string(), Value::Str(l.window.clone())),
                            ("resets_at".to_string(), Value::Num(l.resets_at as f64)),
                            ("link".to_string(), Value::Str(l.link.clone())),
                        ]),
                    ));
                }
                (name.clone(), Value::Obj(fields))
            })
            .collect();
        members.sort_by(|a, b| a.0.cmp(&b.0));
        let Some(dir) = self.state_path.parent() else {
            return;
        };
        let tmp = dir.join(format!(
            ".chain-{}-{:x}.tmp",
            std::process::id(),
            crate::time::random_u64()
        ));
        if fs::create_dir_all(dir).is_ok()
            && crate::newfile::write_private(&tmp, &json::to_string(&Value::Obj(members))).is_ok()
            && fs::rename(&tmp, &self.state_path).is_err()
        {
            let _ = fs::remove_file(&tmp);
        }
    }

    /// Sends one request through the chain. `check` turns a reply into a
    /// value or says why it is unusable. `Err` carries why no backend could
    /// answer; nothing was lost and the caller should try again later.
    pub fn complete<T>(
        &self,
        system: &str,
        user: &str,
        now: u64,
        check: &dyn Fn(&str) -> Result<T, String>,
    ) -> Result<(T, Call), NoAnswer> {
        let mut state = self.load();
        let mut call = Call::default();
        let mut reasons = Vec::new();
        let mut no_auth: Vec<String> = Vec::new();
        let mut got = Got::NotAsked;
        let mut one_is_limited = false;
        let started = Instant::now();

        for (backend, limits) in self.backends.iter().zip(&self.limits) {
            let name = backend.name();
            let st = state.entry(name.to_string()).or_default();
            st.calls.retain(|&t| t + DAY > now);
            if st.disabled {
                if st.blocked_until > now {
                    reasons.push(format!("{name}: switched off ({})", st.last_error));
                    continue;
                }
                // A day has passed: what looked gone for good may have been
                // a wrong guess from an error text. Try it once more.
                st.disabled = false;
            }
            if no_auth.iter().any(|p| p == backend.provider()) {
                continue;
            }
            let limit = limits.rest(&st.calls, now);
            let until = limit
                .as_ref()
                .map_or(0, |(until, _)| *until)
                .max(st.blocked_until);
            if until > now {
                // Until its rests are at their longest: a limit that comes
                // back four times in a row may be used up for days.
                // One whose end the provider named counts while that is near.
                let named = st.limit.as_ref().is_some_and(|l| l.resets_at > now);
                one_is_limited |= limit.is_some()
                    || (1..4).contains(&st.strikes)
                    || (named && !st.disabled && until - now <= DAY);
                reasons.push(format!(
                    "{name}: waiting {} min",
                    (until - now).div_ceil(60)
                ));
                continue;
            }

            let answered = self.answered.borrow().get(name).copied();
            let works = answered.is_some_and(|at| now < at + EMPTY_BLOCK);
            let mut mute = !works;
            let mut prompt = user.to_string();
            for round in 0..2 {
                call.attempts += 1;
                got = got.max(Got::Silence);
                st.calls.push(now);
                let mut empty = false;
                let problem = match backend.call(system, &prompt) {
                    Ok(reply) => {
                        got = Got::Unusable;
                        mute = false;
                        call.input_tokens += reply.input_tokens;
                        call.cached_tokens += reply.cached_tokens;
                        call.output_tokens += reply.output_tokens;
                        match check(&reply.text) {
                            Ok(value) => {
                                st.strikes = 0;
                                st.last_error.clear();
                                st.failed_at = 0;
                                st.limit = None;
                                crate::access::clear(&self.space_dir, name);
                                crate::access::touch(&self.space_dir, name, now);
                                self.answered.borrow_mut().insert(name.to_string(), now);
                                call.backend = name.to_string();
                                call.ms = started.elapsed().as_millis() as u64;
                                self.save(&state);
                                return Ok((value, call));
                            }
                            Err(reason) => reason,
                        }
                    }
                    Err(failure) if matches!(failure.class, Class::Output | Class::Empty) => {
                        empty = failure.class == Class::Empty;
                        if works && round > 0 && empty {
                            got = got.max(Got::Empty);
                        }
                        failure.message
                    }
                    Err(failure) => {
                        st.last_error.clone_from(&failure.message);
                        st.failed_at = now;
                        st.limit = None;
                        match failure.class {
                            Class::Quota => {
                                let limit = limit::read(&failure.message, now);
                                if limit.resets_at > now {
                                    // The provider named the time: asking
                                    // before it only collects refusals.
                                    st.strikes = 0;
                                    st.blocked_until = limit.resets_at;
                                } else {
                                    st.strikes += 1;
                                    st.blocked_until = now
                                        + (QUOTA_FIRST_BLOCK << (st.strikes - 1).min(8))
                                            .min(QUOTA_MAX_BLOCK);
                                }
                                st.limit = Some(limit);
                            }
                            Class::Retired => {
                                st.disabled = true;
                                st.blocked_until = now + RETIRED_BLOCK;
                            }
                            Class::Auth => {
                                // Not waiting for its limit any more.
                                st.strikes = 0;
                                st.blocked_until = now + AUTH_BLOCK;
                                no_auth.push(backend.provider().to_string());
                                crate::access::record(
                                    &self.space_dir,
                                    name,
                                    crate::access::Lock::of_provider(backend.provider()),
                                    &failure.message,
                                    crate::access::Source::Call,
                                    now,
                                );
                            }
                            Class::Refused if works => got = got.max(Got::Empty),
                            Class::TooMuch => {
                                got = got.max(Got::TooMuch);
                                st.blocked_until = now + TRANSIENT_BLOCK;
                            }
                            Class::Refused | Class::Transient | Class::Output | Class::Empty => {
                                st.blocked_until = now + TRANSIENT_BLOCK
                            }
                        }
                        reasons.push(format!("{name}: {}", failure.message));
                        break;
                    }
                };
                // An unusable reply is not the backend's fault: no penalty,
                // one repair round, then the next backend. One with no text
                // in it may be: a model that gives nothing else rests.
                if round == 0 {
                    call.note = problem.clone();
                    prompt = format!(
                        "{user}\n\n## Your previous reply was rejected\n{problem}\nReply again with one JSON object and nothing else."
                    );
                } else {
                    // A small request tells whether the model gives nothing
                    // at all or only nothing for this one.
                    let room = limits.rest(&st.calls, now).is_none();
                    if mute && empty && room {
                        call.attempts += 1;
                        st.calls.push(now);
                        if let Ok(reply) = backend.call(PROBE.0, PROBE.1) {
                            call.input_tokens += reply.input_tokens;
                            call.cached_tokens += reply.cached_tokens;
                            call.output_tokens += reply.output_tokens;
                            self.answered.borrow_mut().insert(name.to_string(), now);
                            got = got.max(Got::Empty);
                            mute = false;
                        }
                    }
                    if mute {
                        st.strikes = 0;
                        st.last_error.clone_from(&problem);
                        st.blocked_until = now + EMPTY_BLOCK;
                    }
                    reasons.push(format!("{name}: unusable reply ({problem})"));
                }
            }
        }
        self.save(&state);
        // That one may still take what the others gave nothing for.
        if one_is_limited && matches!(got, Got::Empty | Got::TooMuch) {
            got = Got::Silence;
        }
        let why = if reasons.is_empty() {
            "no model is configured for this space".to_string()
        } else {
            reasons.join("; ")
        };
        Err(NoAnswer { why, got })
    }

    /// Sends one small fixed request to every backend, ignoring back-off
    /// and budgets: a check of credentials and model names. Returns, per
    /// backend, its latency and token counts or why it failed.
    pub fn probe(
        &self,
        check: &dyn Fn(&str) -> Result<(), String>,
    ) -> Vec<(String, Result<Call, String>)> {
        self.backends
            .iter()
            .map(|b| (b.name().to_string(), self.probe_one(b.as_ref(), check)))
            .collect()
    }

    /// One small fixed request to one backend; what it shows about access
    /// is kept (see [`crate::access`]).
    fn probe_one(
        &self,
        b: &dyn Backend,
        check: &dyn Fn(&str) -> Result<(), String>,
    ) -> Result<Call, String> {
        let started = Instant::now();
        let now = crate::time::now_secs();
        crate::access::touch(&self.space_dir, b.name(), now);
        // It is not held back by a limit, but it counts.
        let mut state = self.load();
        let st = state.entry(b.name().to_string()).or_default();
        st.calls.push(now);
        self.save(&state);
        match b.call(PROBE.0, PROBE.1) {
            Ok(reply) => check(&reply.text)
                .map(|()| {
                    // It answered: whatever kept it out of the chain is
                    // over, and `status` should say so.
                    let mut state = self.load();
                    let st = state.entry(b.name().to_string()).or_default();
                    *st = BackendState {
                        calls: std::mem::take(&mut st.calls),
                        ..BackendState::default()
                    };
                    self.save(&state);
                    crate::access::clear(&self.space_dir, b.name());
                })
                .map(|()| Call {
                    backend: b.name().to_string(),
                    input_tokens: reply.input_tokens,
                    cached_tokens: reply.cached_tokens,
                    output_tokens: reply.output_tokens,
                    attempts: 1,
                    ms: started.elapsed().as_millis() as u64,
                    ..Call::default()
                }),
            Err(failure) => {
                if failure.class == Class::Auth {
                    crate::access::record(
                        &self.space_dir,
                        b.name(),
                        crate::access::Lock::of_provider(b.provider()),
                        &failure.message,
                        crate::access::Source::Call,
                        now,
                    );
                }
                if failure.class == Class::Quota {
                    self.keep_limit(b.name(), &failure.message, now);
                }
                Err(format!("{:?}: {}", failure.class, failure.message))
            }
        }
    }

    /// Keeps a limit that a probe ran into, when the answer says when it
    /// resets: the next call would only be refused too.
    fn keep_limit(&self, name: &str, said: &str, now: u64) {
        let limit = limit::read(said, now);
        let mut state = self.load();
        let st = state.entry(name.to_string()).or_default();
        // One switched off by hand stays so.
        if limit.resets_at <= now || st.disabled {
            return;
        }
        st.strikes = 0;
        st.blocked_until = limit.resets_at;
        st.last_error = said.to_string();
        st.failed_at = now;
        st.limit = Some(limit);
        self.save(&state);
    }

    /// Sends one small request to each backend that went a day without a
    /// call or a probe, so that a backup that lost its sign-in or its key is
    /// known before it is needed. Backends switched off or waiting are left
    /// alone. Returns the names tried.
    pub fn check_idle(&self, now: u64, check: &dyn Fn(&str) -> Result<(), String>) -> Vec<String> {
        let state = self.load();
        let mut tried = Vec::new();
        for (b, limits) in self.backends.iter().zip(&self.limits) {
            let st = state.get(b.name()).cloned().unwrap_or_default();
            if st.blocked_until > now
                || limits.rest(&st.calls, now).is_some()
                || !crate::access::due(&self.space_dir, b.name(), now)
            {
                continue;
            }
            let _ = self.probe_one(b.as_ref(), check);
            tried.push(b.name().to_string());
        }
        tried
    }

    /// Counts a request to a service beside the chain (a second opinion, the
    /// check of a record about the user) as one of the backend that would be
    /// asked now, so that the limits hold for all that is sent. The error says
    /// that a limit is used up: the request must not be sent.
    pub fn count_beside(&self, now: u64) -> Result<(), String> {
        let mut state = self.load();
        let mut full = None;
        for (b, limits) in self.backends.iter().zip(&self.limits) {
            let st = state.entry(b.name().to_string()).or_default();
            if st.blocked_until > now {
                continue;
            }
            if *limits == Limits::default() {
                return Ok(());
            }
            if let Some((_, why)) = limits.rest(&st.calls, now) {
                full.get_or_insert(format!("{}: {why}", b.name()));
                continue;
            }
            st.calls.push(now);
            self.save(&state);
            return Ok(());
        }
        full.map_or(Ok(()), Err)
    }

    /// When the queue goes on, while no backend is asked and at least one
    /// rests only because its limit is used up. That is planned: nothing is
    /// wrong, and nobody has to do anything.
    pub fn rest(&self, now: u64) -> Option<u64> {
        let state = self.load();
        let mut limited = false;
        let mut first = None;
        for (b, limits) in self.backends.iter().zip(&self.limits) {
            let st = state.get(b.name()).cloned().unwrap_or_default();
            let limit = limits.rest(&st.calls, now).map(|(until, _)| until);
            let blocked = Some(st.blocked_until).filter(|&until| until > now);
            let until = limit.max(blocked)?;
            if !(st.disabled && blocked.is_some()) {
                limited |= limit.is_some() && blocked.is_none();
                first = Some(first.map_or(until, |f: u64| f.min(until)));
            }
        }
        first.filter(|_| limited)
    }

    /// Whether some backend is in order. One that waits for its own limit
    /// is (see [`Chain::rest`]). A chain with every backend failing or
    /// switched off writes nothing, like an empty one.
    pub fn any_ready(&self, now: u64) -> bool {
        let state = self.load();
        self.backends
            .iter()
            .any(|b| state.get(b.name()).is_none_or(|st| st.blocked_until <= now))
    }

    /// Switches a backend off by hand (until switched on again), or on. A
    /// model that was switched off because it answered "gone" is switched on
    /// by the same call.
    pub fn switch(&self, name: &str, on: bool) {
        let mut state = self.load();
        let st = state.entry(name.to_string()).or_default();
        st.failed_at = 0;
        st.limit = None;
        if on {
            st.disabled = false;
            st.blocked_until = 0;
            st.strikes = 0;
            st.last_error.clear();
        } else {
            st.disabled = true;
            // Far enough that it stays off; the day-long retry does not apply.
            st.blocked_until = 4_102_444_800; // 2100-01-01
            st.last_error = "switched off by hand".to_string();
        }
        self.save(&state);
    }

    /// Each backend's place in the chain and condition, main first.
    pub fn report(&self, now: u64) -> Vec<Standing> {
        let state = self.load();
        self.backends
            .iter()
            .zip(&self.limits)
            .enumerate()
            .map(|(i, (b, limits))| {
                let st = state.get(b.name()).cloned().unwrap_or_default();
                // Its own fault first: only that needs a person.
                let failing = st.blocked_until > now;
                let limit = limits.rest(&st.calls, now).filter(|_| !failing);
                let blocked = failing || limit.is_some();
                let calls_since = |span| st.calls.iter().filter(|&&t| t + span > now).count();
                let ask = || b.signed_in();
                let access = if st.disabled && st.blocked_until > now {
                    // Off by hand or gone: its access does not matter now.
                    None
                } else {
                    crate::access::checked(
                        &self.space_dir,
                        b.name(),
                        now,
                        b.has_sign_in().then_some(&ask as &dyn Fn() -> Option<bool>),
                    )
                };
                Standing {
                    name: b.name().to_string(),
                    provider: b.provider().to_string(),
                    fix: b.access_fix(),
                    access,
                    role: if i == 0 {
                        "main".to_string()
                    } else {
                        format!("backup {i}")
                    },
                    calls_this_hour: calls_since(HOUR),
                    calls_today: calls_since(DAY),
                    limits: *limits,
                    resting: limit.is_some(),
                    condition: match (blocked, st.disabled) {
                        (true, true) if failing => Condition::SwitchedOff,
                        (true, _) => Condition::Waiting,
                        (false, _) => Condition::Ready,
                    },
                    until: match &limit {
                        Some((until, _)) => *until,
                        None if failing => st.blocked_until,
                        None => 0,
                    },
                    failed_at: if failing { st.failed_at } else { 0 },
                    limit: st.limit.filter(|_| failing && !st.disabled),
                    detail: match limit {
                        Some((_, why)) => why,
                        None if failing => st.last_error,
                        None => String::new(),
                    },
                }
            })
            .collect()
    }

    /// One line per backend, for `quipu status`.
    pub fn status(&self, now: u64) -> Vec<String> {
        self.report(now)
            .into_iter()
            .map(|s| {
                let locked = s.access.is_some() && s.condition != Condition::SwitchedOff;
                let condition = match s.condition {
                    _ if locked => String::new(),
                    Condition::SwitchedOff => format!(
                        "switched off for {} h: {}",
                        (s.until - now).div_ceil(3600),
                        s.detail
                    ),
                    Condition::Waiting if s.limit.as_ref().is_some_and(|l| l.resets_at > now) => {
                        let window = s.limit.as_ref().map_or("", |l| l.window.as_str());
                        format!(
                            "{} limit used up, resets {}",
                            if window.is_empty() { "usage" } else { window },
                            crate::time::iso_local(s.until)[..16].replace('T', " ")
                        )
                    }
                    Condition::Waiting => {
                        format!("waiting {} min: {}", (s.until - now).div_ceil(60), s.detail)
                    }
                    Condition::Ready => "ready".to_string(),
                };
                let condition = match &s.access {
                    _ if !locked => condition,
                    Some(l) if l.lock == crate::access::Lock::SignIn => format!(
                        "sign-in needed since {}: run `{}`{}, then `quipu probe`",
                        crate::time::iso_local(l.at)[..16].replace('T', " "),
                        s.fix.0,
                        if s.fix.1.is_empty() {
                            String::new()
                        } else {
                            format!(" and save the new token as {} on the page", s.fix.1)
                        }
                    ),
                    Some(l) => format!(
                        "key rejected since {}: {}",
                        crate::time::iso_local(l.at)[..16].replace('T', " "),
                        l.said
                    ),
                    None => "ready".to_string(),
                };
                let of = |most| {
                    if most > 0 {
                        format!("/{most}")
                    } else {
                        String::new()
                    }
                };
                let today = if s.limits.daily > 0 {
                    format!(", {}{} in 24 h", s.calls_today, of(s.limits.daily))
                } else {
                    String::new()
                };
                format!(
                    "{}: {} — {condition}; {}{} calls this hour{today}",
                    s.role,
                    s.name,
                    s.calls_this_hour,
                    of(s.limits.hourly)
                )
            })
            .collect()
    }
}

/// Whether a backend is asked now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Condition {
    Ready,
    /// A passing failure or a rate limit; tried again at `until`.
    Waiting,
    /// Its provider said the model is gone; tried again at `until`.
    SwitchedOff,
}

/// One backend as [`Chain::report`] describes it.
pub struct Standing {
    pub name: String,
    /// `claude`, `codex`, `ollama`, `opencode` or a program's name.
    pub provider: String,
    /// Why it cannot answer, when it is known: not signed in, key refused.
    pub access: Option<crate::access::Locked>,
    /// The command that restores its access and the secret it is saved as.
    pub fix: (&'static str, &'static str),
    pub role: String,
    pub condition: Condition,
    /// Unix seconds; 0 when ready.
    pub until: u64,
    /// When the failure that keeps it waiting was seen; 0 when none.
    pub failed_at: u64,
    /// The usage limit it waits for, when that is why.
    pub limit: Option<Limit>,
    pub detail: String,
    pub calls_this_hour: usize,
    /// In the last 24 hours.
    pub calls_today: usize,
    pub limits: Limits,
    /// It waits for its own limit and nothing else: planned, no fault.
    pub resting: bool,
}

/// Runs a program with `input` on its stdin and a time limit. Returns the
/// exit code (`None` if it was killed), stdout and stderr. A provider key
/// given in `input` (a `curl` config) is cut out of both, so that a service
/// quoting it cannot get it written down.
pub(crate) fn run(
    mut command: Command,
    input: &[u8],
    timeout: Duration,
) -> std::io::Result<(Option<i32>, String, String)> {
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // Its own process group, so that a time-out can end what it started
    // too, and a signal meant for our caller does not end it.
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    // No console window of its own: a server or a hook that has none must
    // not flash one for every request.
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let mut child = command.spawn()?;
    let mut stdin = child.stdin.take();
    let written = input.to_vec();
    // Each pipe gets its own thread so a full pipe cannot stall the child.
    // None of them is joined: a pipe can stay open in a grandchild long
    // after the child is gone, and waiting for it would hang the drain.
    std::thread::spawn(move || {
        if let Some(mut pipe) = stdin.take() {
            let _ = pipe.write_all(&written);
        }
    });
    let read = |pipe: Option<Box<dyn Read + Send>>| {
        let (send, receive) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut text = Vec::new();
            if let Some(pipe) = pipe {
                let _ = pipe.take(MAX_OUTPUT).read_to_end(&mut text);
            }
            let _ = send.send(String::from_utf8_lossy(&text).into_owned());
        });
        receive
    };
    let out = read(
        child
            .stdout
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
    );
    let err = read(
        child
            .stderr
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
    );
    let started = Instant::now();
    let code = loop {
        if let Some(status) = child.try_wait()? {
            break status.code();
        }
        if started.elapsed() > timeout {
            kill_group(&mut child);
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(Duration::from_millis(25));
    };
    // What was written before the child ended is in the pipe already; a
    // reader that is still waiting after this is waiting on someone else.
    let text =
        |pipe: std::sync::mpsc::Receiver<String>| pipe.recv_timeout(PIPE_GRACE).unwrap_or_default();
    let key = bearer_key(input);
    let cut = |text: String| match key {
        Some(key) => text.replace(key, "[key]"),
        None => text,
    };
    Ok((code, cut(text(out)), cut(text(err))))
}

/// The key of a `curl` config's bearer header, as `post_json` and the second
/// opinion write it.
fn bearer_key(config: &[u8]) -> Option<&str> {
    std::str::from_utf8(config)
        .ok()?
        .lines()
        .find_map(|line| {
            line.strip_prefix("header = \"Authorization: Bearer ")?
                .strip_suffix('"')
        })
        .filter(|key| key.len() >= 8)
}

/// The most that is read from a child: no reply is near this, and a child
/// that streams without end must not fill memory.
const MAX_OUTPUT: u64 = 16 * 1024 * 1024;
/// How long a child's output is waited for once the child has ended.
const PIPE_GRACE: Duration = Duration::from_secs(2);

/// Ends a child and, where the system has process groups, everything it
/// started.
fn kill_group(child: &mut std::process::Child) {
    #[cfg(unix)]
    {
        unsafe extern "C" {
            fn kill(pid: i32, signal: i32) -> i32;
        }
        const SIGKILL: i32 = 9;
        // A negative id names the group, which `run` made the child lead.
        if let Ok(pid) = i32::try_from(child.id()) {
            unsafe { kill(-pid, SIGKILL) };
        }
    }
    let _ = child.kill();
}

/// Guesses the class of a failure from what a command-line tool printed.
fn classify(text: &str) -> Class {
    let t = text.to_lowercase();
    // A status code counts only as a number of its own: "429" inside a
    // request id or a token count is not a rate limit.
    let has = |words: &[&str]| {
        words.iter().any(|w| {
            if w.bytes().all(|b| b.is_ascii_digit()) {
                t.split(|c: char| !c.is_ascii_digit()).any(|n| n == *w)
            } else {
                t.contains(w)
            }
        })
    };
    if has(&[
        "usage limit",
        "rate limit",
        "quota",
        "try again at",
        "too many requests",
        "429",
    ]) {
        Class::Quota
    } else if has(&[
        "model not found",
        "unknown model",
        "does not exist",
        "not supported",
        "invalid model",
        "no such model",
    ]) {
        Class::Retired
    } else if has(&[
        "not logged in",
        "please log in",
        "/login",
        "unauthorized",
        "authenticat",
        "oauth",
        "invalid api key",
        "401",
        "403",
    ]) {
        Class::Auth
    } else {
        Class::Transient
    }
}

/// How a command-line agent is started: a program and, when the agent is a
/// script, the script as the program's first argument.
struct Launch {
    program: PathBuf,
    script: Option<PathBuf>,
}

impl Launch {
    fn command(&self) -> Command {
        let mut command = Command::new(&self.program);
        if let Some(script) = &self.script {
            command.arg(script);
        }
        command
    }
}

/// Finds how to start an agent: the program a `program=` option names, else
/// the name itself — except on Windows, where the name is looked up in
/// `PATH` here. Windows starts only an `.exe` by bare name. An agent
/// installed through npm is a `.cmd` shim that runs a script with node, and
/// the shim is never started: it would put the prompt through the command
/// interpreter. The script it names is run with node directly. If nothing
/// is found the name is returned as it is, starting it fails, and the
/// failure says to set `program=`.
fn launch(name: &str, named: Option<&str>) -> Launch {
    let plain = |program: PathBuf| Launch {
        program,
        script: None,
    };
    if let Some(path) = named {
        return plain(PathBuf::from(path));
    }
    if !cfg!(windows) {
        return plain(PathBuf::from(name));
    }
    let dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|path| std::env::split_paths(&path).collect())
        .unwrap_or_default();
    let on_path = |file: &str| dirs.iter().map(|dir| dir.join(file)).find(|f| f.is_file());
    if let Some(exe) = on_path(&format!("{name}.exe")) {
        return plain(exe);
    }
    if let Some(shim) = on_path(&format!("{name}.cmd"))
        && let Some(dir) = shim.parent()
        && let Some(script) = fs::read_to_string(&shim)
            .ok()
            .and_then(|text| shim_script(&text).map(|relative| dir.join(relative)))
            .filter(|script| script.is_file())
    {
        // The shim prefers a node beside itself, as npm's own does.
        let beside = dir.join("node.exe");
        let node = if beside.is_file() {
            Some(beside)
        } else {
            on_path("node.exe")
        };
        if let Some(node) = node {
            return Launch {
                program: node,
                script: Some(script),
            };
        }
    }
    plain(PathBuf::from(name))
}

/// The script an npm `.cmd` shim runs, relative to the shim's directory:
/// the last `"%dp0%\…js"` in it.
fn shim_script(shim: &str) -> Option<&str> {
    const HERE: &str = "\"%dp0%\\";
    let start = shim.rfind(HERE)? + HERE.len();
    let rest = &shim[start..];
    let path = &rest[..rest.find('"')?];
    let script = [".js", ".mjs", ".cjs"]
        .iter()
        .any(|ext| path.ends_with(ext));
    (script && !path.contains("..") && !path.contains('%')).then_some(path)
}

/// Why a program could not be started, with what to do about it.
fn cannot_start(program: &Path, error: &std::io::Error) -> Failure {
    Failure::new(
        Class::Transient,
        format!(
            "cannot start {}: {error} (name the program in the backend line: program=<full path>)",
            program.display()
        ),
    )
}

/// Marks our own child processes so their work is never captured as the
/// person's (by Quipu or by the memory it replaces).
fn mark_internal(command: &mut Command) {
    command
        .env(crate::space::INTERNAL_ENV, "1")
        .env(crate::space::OLD_INTERNAL_ENV, "1");
}

fn scrub_env(command: &mut Command, prefixes: &[&str], keep: &[&str]) {
    for (name, _) in std::env::vars_os() {
        let name = name.to_string_lossy();
        if prefixes.iter().any(|p| name.starts_with(p)) && !keep.contains(&name.as_ref()) {
            command.env_remove(name.as_ref());
        }
    }
}

pub const CREDENTIALS_FILE: &str = "credentials";

/// A provider secret: from the space's `credentials` file (`NAME=value`
/// lines), else from the environment. A key that was saved on purpose (on the
/// page or by `quipu`) wins over whatever an old shell profile still exports:
/// a revoked key left in `~/.zshrc` must not shadow the working one.
///
/// The file is an interim home until the OS key store is wired in
/// (DESIGN.md §7.3). A drain started by a hook does not inherit a shell
/// profile, so the environment alone is not enough. On Unix the file is
/// used only if nobody but its owner can read it.
/// Where `name` is found: `file` wins over `environment`, as in [`secret`].
pub fn secret_source(space_dir: &Path, name: &str) -> Option<&'static str> {
    if secret_in_file(space_dir, name).is_some() {
        return Some("file");
    }
    std::env::var(name)
        .is_ok_and(|v| !v.trim().is_empty())
        .then_some("environment")
}

/// Saves `name=value` in the space's credentials file, leaving every other
/// line as it is. The file is replaced whole and is readable by its owner
/// alone from its first byte.
pub fn save_secret(space_dir: &Path, name: &str, value: &str) -> std::io::Result<()> {
    let path = space_dir.join(CREDENTIALS_FILE);
    let old = fs::read_to_string(&path).unwrap_or_default();
    let mut text: String = old
        .lines()
        .filter(|line| {
            let line = line.trim().strip_prefix("export ").unwrap_or(line.trim());
            line.split_once('=')
                .is_none_or(|(key, _)| key.trim() != name)
        })
        .map(|line| format!("{line}\n"))
        .collect();
    text.push_str(&format!("{name}={value}\n"));
    let tmp = space_dir.join(format!(
        ".{CREDENTIALS_FILE}.{:x}.tmp",
        crate::time::random_u64()
    ));
    crate::newfile::write_private(&tmp, &text)?;
    fs::rename(&tmp, &path)
}

pub fn secret(space_dir: &Path, name: &str) -> Option<String> {
    if let Some(value) = secret_in_file(space_dir, name) {
        return Some(value);
    }
    std::env::var(name)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

pub(crate) fn secret_in_file(space_dir: &Path, name: &str) -> Option<String> {
    let path = space_dir.join(CREDENTIALS_FILE);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if fs::metadata(&path).ok()?.permissions().mode() & 0o077 != 0 {
            return None;
        }
    }
    let text = fs::read_to_string(path).ok()?;
    text.lines()
        .filter_map(|line| {
            line.trim()
                .strip_prefix("export ")
                .unwrap_or(line.trim())
                .split_once('=')
        })
        .find(|(key, _)| key.trim() == name)
        .map(|(_, value)| value.trim().trim_matches(['"', '\'']).to_string())
        .filter(|v| !v.is_empty())
}

/// Ollama Cloud's native chat endpoint, through the system `curl`.
pub struct Ollama {
    name: String,
    model: String,
    think: bool,
    url: String,
    key: String,
    scratch: PathBuf,
}

impl Backend for Ollama {
    fn name(&self) -> &str {
        &self.name
    }

    fn provider(&self) -> &str {
        "ollama"
    }

    fn call(&self, system: &str, user: &str) -> Result<Reply, Failure> {
        let body = Value::Obj(vec![
            ("model".into(), Value::Str(self.model.clone())),
            (
                "messages".into(),
                Value::Arr(vec![message("system", system), message("user", user)]),
            ),
            ("stream".into(), Value::Bool(false)),
            // The answer must land in `content`, not in a reasoning field.
            ("think".into(), Value::Bool(self.think)),
            (
                "options".into(),
                Value::Obj(vec![
                    ("temperature".into(), Value::Num(0.2)),
                    ("num_predict".into(), Value::Num(4096.0)),
                ]),
            ),
        ]);
        let reply = post_json(&self.url, &self.key, &[], &body, &self.scratch)?;
        ollama_reply(&reply)
    }
}

/// The text and the token counts of an answer in Ollama's own format.
fn ollama_reply(reply: &Value) -> Result<Reply, Failure> {
    let text = reply
        .get("message")
        .and_then(|m| m.str_at("content"))
        .unwrap_or("")
        .to_string();
    if text.trim().is_empty() {
        return Err(Failure::new(Class::Empty, "empty reply"));
    }
    let num = |key: &str| reply.num_at(key).unwrap_or(0);
    Ok(Reply {
        text,
        input_tokens: num("prompt_eval_count"),
        cached_tokens: 0,
        output_tokens: num("eval_count"),
    })
}

fn message(role: &str, content: &str) -> Value {
    Value::Obj(vec![
        ("role".into(), Value::Str(role.into())),
        ("content".into(), Value::Str(content.into())),
    ])
}

/// One JSON request to a provider, answered in JSON. The key goes through
/// stdin, so it is not visible in the process list. `headers` are whole
/// header lines of our own making.
fn post_json(
    url: &str,
    key: &str,
    headers: &[String],
    body: &Value,
    scratch: &Path,
) -> Result<Value, Failure> {
    let mut config = format!(
        "header = \"Authorization: Bearer {}\"\n",
        key.replace(['"', '\\', '\n'], "")
    );
    for header in headers {
        config.push_str(&format!(
            "header = \"{}\"\n",
            header.replace(['"', '\\', '\n'], "")
        ));
    }
    let line = Line {
        args: &["--proto", "=https"],
        timeout: CALL_TIMEOUT,
        late: Class::Transient,
    };
    send(&line, url, &config, body, scratch)
}

/// How a request travels.
struct Line<'a> {
    /// What `curl` is told of the way.
    args: &'a [&'a str],
    timeout: Duration,
    /// What it means when the time is up.
    late: Class,
}

/// Sends a request through the system `curl`: the body through a private
/// file, `config` through stdin.
fn send(
    line: &Line,
    url: &str,
    config: &str,
    body: &Value,
    scratch: &Path,
) -> Result<Value, Failure> {
    fs::create_dir_all(scratch).map_err(|e| Failure::new(Class::Transient, e.to_string()))?;
    let file = scratch.join(format!(
        "request-{}-{:x}.json",
        std::process::id(),
        crate::time::random_u64()
    ));
    crate::newfile::write_private(&file, &json::to_string(body))
        .map_err(|e| Failure::new(Class::Transient, e.to_string()))?;
    let mut curl = Command::new("curl");
    curl.args(["-q", "-sS"])
        .args(line.args)
        .arg("--max-time")
        .arg(line.timeout.as_secs().to_string())
        .args(["-K", "-", "-H", "Content-Type: application/json"])
        .arg("--data-binary")
        .arg(format!("@{}", file.display()))
        .args(["-w", "\n%{http_code}", url]);
    let result = run(curl, config.as_bytes(), line.timeout);
    let _ = fs::remove_file(&file);
    let (code, out, err) =
        result.map_err(|e| Failure::new(Class::Transient, format!("curl: {e}")))?;
    if code != Some(0) {
        // Ended by us, or by `curl` itself with its code for a time-out.
        let late = matches!(code, None | Some(28));
        return Err(Failure::new(
            if late { line.late } else { Class::Transient },
            format!("curl failed: {}", err.trim()),
        ));
    }
    let (body, status) = out.rsplit_once('\n').unwrap_or((&out, ""));
    if let Some(class) = http_failure(status.trim()) {
        return Err(Failure::new(
            class,
            format!("HTTP {}: {}", status.trim(), body.trim()),
        ));
    }
    json::parse(body).map_err(|_| Failure::new(Class::Output, "the provider's answer is not JSON"))
}

/// What an HTTP status says of the request it answers; `200` is no failure.
fn http_failure(status: &str) -> Option<Class> {
    match status {
        "200" => None,
        "429" => Some(Class::Quota),
        "404" | "410" => Some(Class::Retired),
        "401" | "403" => Some(Class::Auth),
        "400" | "413" | "422" => Some(Class::Refused),
        _ => Some(Class::Transient),
    }
}

/// An OpenCode Go subscription: its models that speak OpenAI's
/// chat-completions or responses format, through the system `curl`.
pub struct OpenCode {
    name: String,
    model: String,
    /// The model speaks the responses format (`api=responses` on its line).
    responses: bool,
    /// `reasoning_effort`, when the line names one.
    effort: String,
    url: String,
    key: String,
    scratch: PathBuf,
}

impl Backend for OpenCode {
    fn name(&self) -> &str {
        &self.name
    }

    fn provider(&self) -> &str {
        "opencode"
    }

    fn call(&self, system: &str, user: &str) -> Result<Reply, Failure> {
        let model = ("model".into(), Value::Str(self.model.clone()));
        let effort = || Value::Str(self.effort.clone());
        // Reasoning is counted in the same limit as the answer.
        let body = if self.responses {
            let mut body = vec![
                model,
                ("instructions".into(), Value::Str(system.into())),
                ("input".into(), Value::Str(user.into())),
                ("store".into(), Value::Bool(false)),
                ("max_output_tokens".into(), Value::Num(8192.0)),
            ];
            if !self.effort.is_empty() {
                body.push((
                    "reasoning".into(),
                    Value::Obj(vec![("effort".into(), effort())]),
                ));
            }
            body
        } else {
            let mut body = vec![
                model,
                (
                    "messages".into(),
                    Value::Arr(vec![message("system", system), message("user", user)]),
                ),
                ("stream".into(), Value::Bool(false)),
                ("temperature".into(), Value::Num(0.2)),
                ("max_tokens".into(), Value::Num(8192.0)),
            ];
            if !self.effort.is_empty() {
                body.push(("reasoning_effort".into(), effort()));
            }
            body
        };
        // The service asks a client to name itself and to mark each
        // conversation; every call here is a conversation of its own.
        let headers = [
            format!("User-Agent: quipu/{}", env!("CARGO_PKG_VERSION")),
            format!("x-opencode-session: ses_{:016x}", crate::time::random_u64()),
        ];
        let reply = post_json(
            &self.url,
            &self.key,
            &headers,
            &Value::Obj(body),
            &self.scratch,
        )?;
        if self.responses {
            response(&reply)
        } else {
            completion(&reply)
        }
    }
}

/// The text and the token counts of a responses answer: the text parts of
/// its message items, without the reasoning ones.
fn response(reply: &Value) -> Result<Reply, Failure> {
    let items = |value: Option<&Value>| -> Vec<Value> {
        value.and_then(Value::as_array).unwrap_or(&[]).to_vec()
    };
    let text: String = items(reply.get("output"))
        .iter()
        .filter(|item| item.str_at("type") == Some("message"))
        .flat_map(|item| items(item.get("content")))
        .filter(|part| part.str_at("type") == Some("output_text"))
        .filter_map(|part| part.str_at("text").map(str::to_string))
        .collect();
    if text.trim().is_empty() {
        return Err(Failure::new(Class::Empty, "empty reply"));
    }
    let usage = reply.get("usage");
    let num = |key: &str| usage.and_then(|u| u.num_at(key)).unwrap_or(0);
    Ok(Reply {
        text,
        input_tokens: num("input_tokens"),
        cached_tokens: usage
            .and_then(|u| u.get("input_tokens_details"))
            .and_then(|d| d.num_at("cached_tokens"))
            .unwrap_or(0),
        output_tokens: num("output_tokens"),
    })
}

/// The text and the token counts of a chat-completions answer.
fn completion(reply: &Value) -> Result<Reply, Failure> {
    let text = reply
        .get("choices")
        .and_then(Value::as_array)
        .and_then(|c| c.first())
        .and_then(|c| c.get("message"))
        .and_then(|m| m.str_at("content"))
        .unwrap_or("")
        .to_string();
    if text.trim().is_empty() {
        return Err(Failure::new(Class::Empty, "empty reply"));
    }
    let usage = reply.get("usage");
    let num = |key: &str| usage.and_then(|u| u.num_at(key)).unwrap_or(0);
    Ok(Reply {
        text,
        input_tokens: num("prompt_tokens"),
        cached_tokens: usage
            .and_then(|u| u.get("prompt_tokens_details"))
            .and_then(|d| d.num_at("cached_tokens"))
            .unwrap_or(0),
        output_tokens: num("completion_tokens"),
    })
}

/// A Claude subscription through `claude -p`, with tools, hooks, MCP and
/// session persistence switched off.
pub struct Claude {
    name: String,
    model: String,
    effort: String,
    config_dir: Option<String>,
    /// A long-lived token from `claude setup-token`, if one was provided.
    token: Option<String>,
    /// How to start it: see [`launch`].
    program: Launch,
    /// An empty directory the CLI is started in. Started wherever the drain
    /// happened to be, it would read that repository's CLAUDE.md into the
    /// writer's context, unfenced — and from a work repository send it
    /// through a personal provider.
    work_dir: PathBuf,
}

impl Backend for Claude {
    fn name(&self) -> &str {
        &self.name
    }

    fn provider(&self) -> &str {
        "claude"
    }

    fn has_sign_in(&self) -> bool {
        true
    }

    /// With a token from `claude setup-token`, the agent's own login is not
    /// used at all: a new token is the fix, saved where Quipu reads it.
    fn access_fix(&self) -> (&'static str, &'static str) {
        if self.token.is_some() {
            ("claude setup-token", "QUIPU_CLAUDE_TOKEN")
        } else {
            ("claude auth login", "")
        }
    }

    /// `claude auth status` prints `loggedIn` as JSON, with the same
    /// configuration and token as a call.
    fn signed_in(&self) -> Option<bool> {
        fs::create_dir_all(&self.work_dir).ok()?;
        let mut command = self.program.command();
        command.current_dir(&self.work_dir).args(["auth", "status"]);
        self.environment(&mut command);
        let (_, out, _) = run(command, b"", SIGN_IN_TIMEOUT).ok()?;
        match json::parse(out.trim()).ok()?.get("loggedIn") {
            Some(Value::Bool(b)) => Some(*b),
            _ => None,
        }
    }

    fn call(&self, system: &str, user: &str) -> Result<Reply, Failure> {
        fs::create_dir_all(&self.work_dir)
            .map_err(|e| Failure::new(Class::Transient, e.to_string()))?;
        let mut command = self.program.command();
        command.current_dir(&self.work_dir);
        command.args([
            "-p",
            "--model",
            &self.model,
            "--output-format",
            "json",
            "--system-prompt",
            system,
            "--tools",
            "",
            "--strict-mcp-config",
        ]);
        command.args([
            "--disable-slash-commands",
            "--no-session-persistence",
            "--settings",
            "{\"disableAllHooks\":true}",
        ]);
        if !self.effort.is_empty() {
            command.args(["--effort", &self.effort]);
        }
        self.environment(&mut command);
        let (code, out, err) = run(command, user.as_bytes(), CALL_TIMEOUT)
            .map_err(|e| cannot_start(&self.program.program, &e))?;
        let Some(code) = code else {
            return Err(Failure::new(Class::Transient, "claude timed out"));
        };
        let parsed = json::parse(out.trim()).ok();
        let failed = code != 0
            || parsed
                .as_ref()
                .is_some_and(|v| v.get("is_error") == Some(&Value::Bool(true)));
        if failed {
            let said = parsed
                .as_ref()
                .and_then(|v| v.str_at("result"))
                .unwrap_or(out.trim());
            let mut message = format!("{said} {}", err.trim());
            let class = classify(&message);
            if let Some(token) = &self.token {
                message = message.replace(token.as_str(), "[key]");
            }
            return Err(Failure::new(class, message.trim()));
        }
        let Some(reply) = parsed else {
            return Err(Failure::new(Class::Output, "claude printed no JSON"));
        };
        let text = reply.str_at("result").unwrap_or("").to_string();
        if text.trim().is_empty() {
            return Err(Failure::new(Class::Empty, "empty reply"));
        }
        let usage = |key: &str| reply.get("usage").and_then(|u| u.num_at(key)).unwrap_or(0);
        Ok(Reply {
            text,
            input_tokens: usage("input_tokens")
                + usage("cache_creation_input_tokens")
                + usage("cache_read_input_tokens"),
            cached_tokens: usage("cache_read_input_tokens"),
            output_tokens: usage("output_tokens"),
        })
    }
}

impl Claude {
    /// What a call and a sign-in check share: the configuration and token
    /// this backend names, nothing inherited from a desktop app.
    fn environment(&self, command: &mut Command) {
        // Variables inherited from a desktop app point the CLI at the app's
        // relay and break its own login.
        scrub_env(command, &["ANTHROPIC_", "CLAUDE"], &[]);
        if let Some(dir) = &self.config_dir {
            command.env("CLAUDE_CONFIG_DIR", dir);
        }
        if let Some(token) = &self.token {
            command.env("CLAUDE_CODE_OAUTH_TOKEN", token);
        }
        mark_internal(command);
    }
}

/// Codex's features that give a model something to act with: a shell, files,
/// a browser, other agents. The writer answers from what it is sent and needs
/// none of them.
const CODEX_OFF: [&str; 20] = [
    "shell_tool",
    "unified_exec",
    "code_mode",
    "view_image",
    "apps",
    "plugins",
    "remote_plugin",
    "browser_use",
    "browser_use_external",
    "computer_use",
    "in_app_browser",
    "image_generation",
    "multi_agent",
    "multi_agent_v2",
    "goals",
    "tool_suggest",
    "hooks",
    "skill_mcp_dependency_install",
    "sleep_tool",
    "memories",
];
/// Listing features and printing help are local and quick.
const CODEX_ASK_TIMEOUT: Duration = Duration::from_secs(15);

/// Whether an inherited variable is kept from codex: another program's
/// session, or somebody's secret. Its own sign-in (the files under
/// `CODEX_HOME`, `OPENAI_…`) is left to it.
fn kept_from_codex(name: &str) -> bool {
    let name = name.to_ascii_uppercase();
    if name == "CODEX_HOME" || name.starts_with("OPENAI_") {
        return false;
    }
    ["CODEX_", "ANTHROPIC_", "CLAUDE"]
        .iter()
        .any(|p| name.starts_with(p))
        || ["KEY", "TOKEN", "SECRET", "PASSWORD", "PASSWD", "CREDENTIAL"]
            .iter()
            .any(|word| name.contains(word))
}

/// A Codex subscription through `codex exec`, read-only, with its tools
/// switched off and without the user's configuration or hooks.
pub struct Codex {
    name: String,
    model: String,
    effort: String,
    work_dir: PathBuf,
    /// How to start it: see [`launch`].
    program: Launch,
    /// What [`Codex::tools_off`] found, asked once.
    off: std::sync::OnceLock<Vec<String>>,
}

impl Codex {
    fn environment(&self, command: &mut Command) {
        for (name, _) in std::env::vars_os() {
            if kept_from_codex(&name.to_string_lossy()) {
                command.env_remove(&name);
            }
        }
        mark_internal(command);
    }

    /// The arguments that switch its tools off, as far as this codex knows
    /// them: a feature name or an option it does not know ends a run, so
    /// each is asked about first. A codex that cannot list its features has
    /// none to name.
    fn tools_off(&self) -> Result<Vec<String>, Failure> {
        if let Some(off) = self.off.get() {
            return Ok(off.clone());
        }
        // An empty home for the questions: the person's configuration must
        // not decide whether they are answered.
        let home = self.work_dir.join("ask");
        fs::create_dir_all(&home).map_err(|e| Failure::new(Class::Transient, e.to_string()))?;
        let ask = |args: &[&str]| -> Result<Option<String>, Failure> {
            let mut command = self.program.command();
            command.current_dir(&home).args(args);
            self.environment(&mut command);
            command.env("CODEX_HOME", &home);
            let (code, out, _) = run(command, b"", CODEX_ASK_TIMEOUT)
                .map_err(|e| cannot_start(&self.program.program, &e))?;
            match code {
                // Better no answer now than a run with tools on.
                None => Err(Failure::new(Class::Transient, "codex timed out")),
                Some(0) => Ok(Some(out)),
                Some(_) => Ok(None),
            }
        };
        // Web search is a setting, not a feature.
        const NO_SEARCH: &str = "web_search=disabled";
        let mut off = Vec::new();
        let listed = match ask(&["-c", NO_SEARCH, "features", "list"])? {
            Some(list) => {
                off.extend(["-c".to_string(), NO_SEARCH.to_string()]);
                Some(list)
            }
            None => ask(&["features", "list"])?,
        };
        for line in listed.unwrap_or_default().lines() {
            if let Some(name) = line.split_whitespace().next()
                && CODEX_OFF.contains(&name)
            {
                off.extend(["--disable".to_string(), name.to_string()]);
            }
        }
        if ask(&["exec", "--help"])?.is_some_and(|help| help.contains("--no-subagents")) {
            off.push("--no-subagents".to_string());
        }
        Ok(self.off.get_or_init(|| off).clone())
    }
}

impl Backend for Codex {
    fn name(&self) -> &str {
        &self.name
    }

    fn provider(&self) -> &str {
        "codex"
    }

    fn has_sign_in(&self) -> bool {
        true
    }

    fn access_fix(&self) -> (&'static str, &'static str) {
        ("codex login", "")
    }

    /// `codex login status` succeeds when signed in and says "Not logged in"
    /// when not; anything else (no configuration, a crash) tells nothing.
    fn signed_in(&self) -> Option<bool> {
        fs::create_dir_all(&self.work_dir).ok()?;
        let mut command = self.program.command();
        command
            .current_dir(&self.work_dir)
            .args(["login", "status"]);
        self.environment(&mut command);
        let (code, out, err) = run(command, b"", SIGN_IN_TIMEOUT).ok()?;
        let said = format!("{out} {err}").to_lowercase();
        match code {
            Some(0) if !said.contains("not logged in") => Some(true),
            Some(_) if said.contains("not logged in") => Some(false),
            _ => None,
        }
    }

    fn call(&self, system: &str, user: &str) -> Result<Reply, Failure> {
        fs::create_dir_all(&self.work_dir)
            .map_err(|e| Failure::new(Class::Transient, e.to_string()))?;
        let reply_file = self.work_dir.join(format!(
            "reply-{}-{:x}.txt",
            std::process::id(),
            crate::time::random_u64()
        ));
        let mut command = self.program.command();
        command.args([
            "exec",
            "-m",
            &self.model,
            "--ignore-user-config",
            "--ephemeral",
            "-s",
            "read-only",
            "--skip-git-repo-check",
        ]);
        command.args(self.tools_off()?);
        if !self.effort.is_empty() {
            command.args(["-c", &format!("model_reasoning_effort={}", self.effort)]);
        }
        command
            .arg("-C")
            .arg(&self.work_dir)
            .arg("-o")
            .arg(&reply_file)
            // Events as JSON lines on stdout: the only place usage is reported.
            .arg("--json")
            .arg("-");
        self.environment(&mut command);
        let input = format!("{system}\n\n{user}");
        let result = run(command, input.as_bytes(), CALL_TIMEOUT);
        let text = fs::read_to_string(&reply_file).unwrap_or_default();
        let _ = fs::remove_file(&reply_file);
        let (code, out, err) = result.map_err(|e| cannot_start(&self.program.program, &e))?;
        match code {
            None => Err(Failure::new(Class::Transient, "codex timed out")),
            Some(0) if !text.trim().is_empty() => {
                let (input_tokens, cached_tokens, output_tokens) = codex_usage(&out);
                Ok(Reply {
                    text,
                    input_tokens,
                    cached_tokens,
                    output_tokens,
                })
            }
            Some(0) => Err(Failure::new(Class::Empty, "empty reply")),
            Some(_) => {
                let message = format!("{} {}", err.trim(), out.trim());
                Err(Failure::new(classify(&message), message.trim()))
            }
        }
    }
}

/// Token usage from the JSON events of `codex exec --json`: input, cached
/// input, output (reasoning included), summed over the turns of the call.
fn codex_usage(events: &str) -> (u64, u64, u64) {
    let mut total = (0, 0, 0);
    for line in events.lines() {
        let Ok(event) = json::parse(line) else {
            continue;
        };
        if event.str_at("type") != Some("turn.completed") {
            continue;
        }
        let Some(usage) = event.get("usage") else {
            continue;
        };
        let num = |key: &str| usage.num_at(key).unwrap_or(0);
        total.0 += num("input_tokens");
        total.1 += num("cached_input_tokens");
        total.2 += num("output_tokens") + num("reasoning_output_tokens");
    }
    total
}

/// Any program that reads the prompt on stdin and prints the reply. Used by
/// the eval harness to inject failures, and usable for a local model.
pub struct Program {
    name: String,
    program: String,
    args: Vec<String>,
}

impl Backend for Program {
    fn name(&self) -> &str {
        &self.name
    }

    fn provider(&self) -> &str {
        "command"
    }

    fn call(&self, system: &str, user: &str) -> Result<Reply, Failure> {
        let mut command = Command::new(&self.program);
        command.args(&self.args);
        mark_internal(&mut command);
        let input = format!("{system}\n\n{user}");
        let (code, out, err) = run(command, input.as_bytes(), CALL_TIMEOUT).map_err(|e| {
            Failure::new(
                Class::Transient,
                format!("cannot start {}: {e}", self.program),
            )
        })?;
        match code {
            None => Err(Failure::new(Class::Transient, "timed out")),
            Some(0) if !out.trim().is_empty() => Ok(Reply {
                text: out,
                input_tokens: 0,
                cached_tokens: 0,
                output_tokens: 0,
            }),
            Some(0) => Err(Failure::new(Class::Empty, "empty reply")),
            Some(_) => Err(Failure::new(classify(&err), err.trim())),
        }
    }
}

/// Builds the chain from the `backend = …` lines of a space's config, in
/// order. A line that cannot be used is reported, not guessed at.
///
/// ```text
/// backend = ollama deepseek-v4.1-flash
/// backend = ollama glm-5.3-flash think
/// backend = ollama-local <model> timeout=600
/// backend = codex <model> low hourly=20
/// backend = claude claude-sonnet-5-5 high hourly=20 config_dir=/path
/// backend = codex <model> low program=C:\tools\codex.exe
/// backend = command /path/to/program arg
/// ```
///
/// Every kind takes `hourly=` and `daily=`, the most requests it gets in an
/// hour and in 24 hours. A `command` is not given these two as arguments.
pub fn from_config(lines: &[String], space_dir: &Path) -> (Chain, Vec<String>) {
    from_config_with(lines, space_dir, &|name| secret(space_dir, name))
}

/// Like [`from_config`], with the secrets looked up by `lookup`: how a key
/// that has not been saved yet is tried before it is.
pub fn from_config_with(
    lines: &[String],
    space_dir: &Path,
    lookup: &dyn Fn(&str) -> Option<String>,
) -> (Chain, Vec<String>) {
    let mut backends: Vec<Box<dyn Backend>> = Vec::new();
    let mut limits = Vec::new();
    let mut problems = Vec::new();
    for line in lines {
        let words: Vec<&str> = line.split_whitespace().collect();
        let (Some(&kind), Some(&model)) = (words.first(), words.get(1)) else {
            problems.push(format!("backend line needs a kind and a model: {line:?}"));
            continue;
        };
        let options = &words[2..];
        let option = |key: &str| {
            options
                .iter()
                .find_map(|w| w.strip_prefix(key).and_then(|v| v.strip_prefix('=')))
        };
        let plain = options
            .iter()
            .find(|w| !w.contains('='))
            .copied()
            .unwrap_or("");
        let name = format!("{kind}:{model}");
        let (own, unread) = Limits::read(options);
        problems.extend(unread.iter().map(|what| format!("{name}: {what}")));
        match kind {
            "ollama" => match lookup("OLLAMA_API_KEY") {
                Some(key) => backends.push(Box::new(Ollama {
                    name,
                    model: model.to_string(),
                    think: plain == "think",
                    url: option("url")
                        .unwrap_or("https://ollama.com/api/chat")
                        .to_string(),
                    key,
                    scratch: space_dir.join("state/scratch"),
                })),
                None => problems.push(format!("{name}: no OLLAMA_API_KEY in the environment or in the space's credentials file, backend skipped")),
            },
            local::KIND => match local::Local::new(model, options, space_dir) {
                Ok(local) => backends.push(Box::new(local)),
                Err(problem) => problems.push(problem),
            },
            "opencode" => match lookup("OPENCODE_API_KEY") {
                Some(key) => backends.push(Box::new(OpenCode {
                    name,
                    model: model.to_string(),
                    effort: plain.to_string(),
                    responses: option("api") == Some("responses"),
                    url: option("url")
                        .unwrap_or(if option("api") == Some("responses") {
                            "https://opencode.ai/inference/go/openai/v1/responses"
                        } else {
                            "https://opencode.ai/inference/go/openai/v1/chat/completions"
                        })
                        .to_string(),
                    key,
                    scratch: space_dir.join("state/scratch"),
                })),
                None => problems.push(format!("{name}: no OPENCODE_API_KEY in the environment or in the space's credentials file, backend skipped")),
            },
            "claude" => backends.push(Box::new(Claude {
                name,
                model: model.to_string(),
                effort: plain.to_string(),
                config_dir: option("config_dir").map(str::to_string),
                token: lookup("QUIPU_CLAUDE_TOKEN"),
                work_dir: space_dir.join("state/claude-work"),
                program: launch("claude", option("program")),
            })),
            "codex" => backends.push(Box::new(Codex {
                name,
                model: model.to_string(),
                effort: plain.to_string(),
                work_dir: space_dir.join("state/codex-work"),
                program: launch("codex", option("program")),
                off: std::sync::OnceLock::new(),
            })),
            "command" => backends.push(Box::new(Program {
                name,
                program: model.to_string(),
                args: options
                    .iter()
                    .filter(|word| !crate::pace::is_limit(word))
                    .map(|s| (*s).to_string())
                    .collect(),
            })),
            _ => problems.push(format!("unknown backend kind {kind:?}")),
        }
        // Here and nowhere else, whatever kind it was; a skipped line has none.
        limits.resize(backends.len(), own);
    }
    (Chain::new(backends, space_dir).limited(limits), problems)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::cell::RefCell;

    /// A backend that answers from a script, one entry per call.
    pub struct Scripted {
        pub name: String,
        pub provider: String,
        /// The replies, in order. The reply `good: <prompt>` is filled in
        /// with the prompt it answers.
        pub script: RefCell<Vec<Result<String, Class>>>,
    }

    impl Scripted {
        pub fn new(name: &str, script: Vec<Result<&str, Class>>) -> Scripted {
            let script = script
                .into_iter()
                .rev()
                .map(|r| r.map(str::to_string))
                .collect();
            Scripted {
                name: name.into(),
                provider: name.split(':').next().unwrap_or(name).into(),
                script: RefCell::new(script),
            }
        }
    }

    pub fn hourly(hourly: usize) -> Limits {
        Limits { hourly, daily: 0 }
    }

    impl Backend for Scripted {
        fn name(&self) -> &str {
            &self.name
        }
        fn provider(&self) -> &str {
            &self.provider
        }
        fn call(&self, _system: &str, user: &str) -> Result<Reply, Failure> {
            match self.script.borrow_mut().pop() {
                Some(Ok(text)) => Ok(Reply {
                    text: text.replace("<prompt>", user),
                    input_tokens: 10,
                    cached_tokens: 4,
                    output_tokens: 5,
                }),
                Some(Err(class)) => Err(Failure::new(class, format!("{class:?}"))),
                None => Err(Failure::new(Class::Transient, "script exhausted")),
            }
        }
    }

    #[test]
    fn a_saved_key_wins_over_the_environment() {
        // PATH is set in every test run on both systems (HOME is not on
        // Windows): a stand-in for a stale key a shell profile still exports.
        let dir = temp_space();
        assert_eq!(secret_source(&dir, "PATH"), Some("environment"));
        save_secret(&dir, "PATH", "saved-value").unwrap();
        assert_eq!(secret(&dir, "PATH").as_deref(), Some("saved-value"));
        assert_eq!(secret_source(&dir, "PATH"), Some("file"));
    }

    fn temp_space() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "quipu-chain-test-{}-{:x}",
            std::process::id(),
            crate::time::random_u64()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn ok(text: &str) -> Result<String, String> {
        if text.starts_with("good") {
            Ok(text.to_string())
        } else {
            Err("must start with good".to_string())
        }
    }

    fn chain(space: &Path, backends: Vec<Scripted>) -> Chain {
        Chain::new(
            backends
                .into_iter()
                .map(|b| Box::new(b) as Box<dyn Backend>)
                .collect(),
            space,
        )
    }

    #[test]
    fn the_main_backend_answers_when_it_can() {
        let space = temp_space();
        let c = chain(
            &space,
            vec![
                Scripted::new("a:1", vec![Ok("good one")]),
                Scripted::new("b:1", vec![Ok("good two")]),
            ],
        );
        let (text, call) = c.complete("s", "u", 1000, &ok).unwrap();
        assert_eq!(
            (
                text.as_str(),
                call.backend.as_str(),
                call.attempts,
                call.input_tokens
            ),
            ("good one", "a:1", 1, 10)
        );
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn an_unusable_reply_is_sent_back_once_with_the_reason_then_the_backup_is_tried() {
        let space = temp_space();
        let c = chain(
            &space,
            vec![
                Scripted::new("a:1", vec![Ok("bad"), Ok("still bad")]),
                Scripted::new("b:1", vec![Ok("good")]),
            ],
        );
        let (_, call) = c.complete("s", "u", 1000, &ok).unwrap();
        assert_eq!((call.backend.as_str(), call.attempts), ("b:1", 3));
        let useless = chain(
            &space,
            vec![Scripted::new("n:1", vec![Ok("bad"), Ok("bad")])],
        );
        let got = |c: &Chain| c.complete("s", "u", 1000, &ok).unwrap_err().got;
        assert_eq!(got(&useless), Got::Unusable);
        let gone = chain(&space, vec![Scripted::new("g:1", vec![Err(Class::Quota)])]);
        assert_eq!((got(&gone), got(&gone)), (Got::Silence, Got::NotAsked));
        for (n, (script, expected)) in [
            (vec![Err(Class::Transient)], Got::Silence),
            (vec![Err(Class::Empty), Err(Class::Empty)], Got::Silence),
            (vec![Err(Class::Refused)], Got::Silence),
            (vec![Err(Class::Output), Err(Class::Output)], Got::Silence),
            (vec![Ok("bad"), Err(Class::Empty)], Got::Unusable),
        ]
        .into_iter()
        .enumerate()
        {
            let c = chain(&space, vec![Scripted::new(&format!("q:{n}"), script)]);
            assert_eq!(got(&c), expected, "{n}");
        }
        assert!(c.status(1000)[0].contains("ready"), "{:?}", c.status(1000));

        // One that has just answered works: a request it gives nothing for is
        // at fault itself, and the next one is sent.
        let empty = || Err(Class::Empty);
        for (n, script) in [vec![empty(), empty()], vec![Err(Class::Refused)]]
            .into_iter()
            .enumerate()
        {
            let script = [vec![Ok("good")], script].concat().repeat(2);
            let c = chain(&space, vec![Scripted::new(&format!("w:{n}"), script)]);
            let at = |now| {
                c.complete("s", "u", now, &ok)
                    .map(|_| ())
                    .map_err(|e| e.got)
            };
            assert_eq!([at(1000), at(1000)], [Ok(()), Err(Got::Empty)]);
            let later = 1000 + EMPTY_BLOCK;
            assert_eq!([at(1000), at(later)], [Ok(()), Err(Got::Silence)]);
        }
        // Not while another waits out its limit: that one may take it.
        let script = vec![Ok("good"), Err(Class::Refused)];
        let rests = Scripted::new("w:rests", vec![Err(Class::Quota)]);
        let c = chain(&space, vec![rests, Scripted::new("w:backup", script)]);
        c.complete("s", "u", 1000, &ok).unwrap();
        assert_eq!(got(&c), Got::Silence);
        // One that is signed out, or limited again and again, may not.
        for (n, (class, times)) in [(Class::Auth, 1), (Class::Quota, 4)]
            .into_iter()
            .enumerate()
        {
            let main = Scripted::new(&format!("m{n}:out"), vec![Err(class); times]);
            let script = [vec![Ok("good"); times], vec![Err(Class::Refused)]].concat();
            let c = chain(&space, vec![main, Scripted::new(&format!("b:{n}"), script)]);
            let mut now = 1000;
            for _ in 0..times {
                now += QUOTA_MAX_BLOCK;
                c.complete("s", "u", now, &ok).unwrap();
            }
            assert_eq!(c.complete("s", "u", now, &ok).unwrap_err().got, Got::Empty);
        }
        let script = vec![Ok("good"), empty(), Err(Class::Transient)];
        let gone = chain(&space, vec![Scripted::new("w:gone", script)]);
        gone.complete("s", "u", 1000, &ok).unwrap();
        assert_eq!(got(&gone), Got::Silence);

        let repaired = chain(
            &space,
            vec![Scripted::new("r:1", vec![Ok("bad"), Ok("good: <prompt>")])],
        );
        let (text, call) = repaired.complete("s", "u", 1000, &ok).unwrap();
        assert_eq!((call.attempts, call.input_tokens), (2, 20));
        assert!(
            text.starts_with("good: u\n") && text.contains("must start with good"),
            "{text}"
        );
        assert_eq!(call.note, "must start with good");
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn a_request_that_gets_nothing_from_a_working_model_is_told_by_a_small_one() {
        let space = temp_space();
        let script = || vec![Err(Class::Empty), Err(Class::Empty), Ok("anything")];
        let c = chain(&space, vec![Scripted::new("a:1", script())]);
        let gone = c.complete("s", "u", 1000, &ok).unwrap_err();
        assert_eq!(gone.got, Got::Empty);
        assert!(c.any_ready(1000), "it does not rest");
        // Not past the hourly limit.
        let last = vec![Scripted::new("b:1", script())];
        let c = chain(&space, last).limited(vec![hourly(2)]);
        let gone = c.complete("s", "u", 1000, &ok).unwrap_err();
        assert_eq!(gone.got, Got::Silence);
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn a_model_that_gives_nothing_rests_unless_it_has_just_answered() {
        let space = temp_space();
        let nothing = [Err(Class::Empty); 3];
        let once_good = [Err(Class::Empty), Err(Class::Output)];
        let script = [&nothing[..], &[Ok("good")], &once_good, &[Ok("good")]].concat();
        let c = chain(&space, vec![Scripted::new("a:1", script)]);
        let at = |now| {
            c.complete("s", "u", now, &ok)
                .map(|_| ())
                .map_err(|e| e.got)
        };
        assert_eq!(
            [at(1000), at(1060)],
            [Err(Got::Silence), Err(Got::NotAsked)]
        );
        assert!(c.status(1000)[0].contains("waiting 10 min"));
        // A limit is not taken for one that came back.
        assert_eq!(c.load()["a:1"].strikes, 0);
        let now = 1000 + EMPTY_BLOCK;
        assert_eq!([at(now), at(now + 9)], [Ok(()), Err(Got::Silence)]);
        assert_eq!(at(now + 18), Ok(()));
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn a_limit_that_is_over_holds_no_count_back() {
        // The first model was limited once; now it is signed out, or it gives
        // nothing.
        for after in [
            &[Err(Class::Auth)][..],
            &[Err(Class::Empty), Err(Class::Empty)],
        ] {
            let space = temp_space();
            let script = [&[Err(Class::Quota)], after].concat();
            let second = vec![Ok("good"), Ok("good"), Err(Class::Refused)];
            let models = [("a:1", script), ("b:1", second)];
            let models = models.map(|(name, script)| Scripted::new(name, script));
            let c = chain(&space, models.into());
            let now = 1000 + QUOTA_FIRST_BLOCK;
            c.complete("s", "u", 1000, &ok).unwrap();
            c.complete("s", "u", now, &ok).unwrap();
            let refused = c.complete("s", "u", now + 1, &ok).unwrap_err();
            assert_eq!(refused.got, Got::Empty, "{}", refused.why);
            fs::remove_dir_all(&space).unwrap();
        }
    }

    #[test]
    fn quota_backs_off_with_doubling_and_is_remembered_across_processes() {
        let space = temp_space();
        let first = chain(
            &space,
            vec![
                Scripted::new("a:1", vec![Err(Class::Quota)]),
                Scripted::new("b:1", vec![Ok("good")]),
            ],
        );
        assert_eq!(
            first.complete("s", "u", 1000, &ok).unwrap().1.backend,
            "b:1"
        );

        let second = chain(
            &space,
            vec![
                Scripted::new("a:1", vec![Ok("good from a")]),
                Scripted::new("b:1", vec![Ok("good from b")]),
            ],
        );
        assert_eq!(
            second.complete("s", "u", 1600, &ok).unwrap().1.backend,
            "b:1"
        );
        // After the first block of 15 minutes it is tried again.
        assert_eq!(
            second
                .complete("s", "u", 1000 + QUOTA_FIRST_BLOCK, &ok)
                .unwrap()
                .1
                .backend,
            "a:1"
        );

        // A second strike without a success in between would double it; a
        // success in between resets the count.
        let third = chain(&space, vec![Scripted::new("a:1", vec![Err(Class::Quota)])]);
        assert!(third.complete("s", "u", 5000, &ok).is_err());
        assert!(
            third.status(5000)[0].contains("waiting 15 min"),
            "{:?}",
            third.status(5000)
        );
        fs::remove_dir_all(&space).unwrap();
    }

    /// A backend whose limit is spent, in the words OpenCode Go uses.
    struct Spent(RefCell<usize>);

    impl Backend for Spent {
        fn name(&self) -> &str {
            "opencode:m"
        }
        fn provider(&self) -> &str {
            "opencode"
        }
        fn call(&self, _system: &str, _user: &str) -> Result<Reply, Failure> {
            *self.0.borrow_mut() += 1;
            Err(Failure::new(
                Class::Quota,
                "HTTP 429: OpenCode Go usage limit reached (weekly, resets in 1d 9h). To keep going now, turn on Use balance at https://opencode.ai/console/org_EXAMPLE/go?use_balance=1 (it switches back)",
            ))
        }
    }

    #[test]
    fn a_limit_that_says_when_it_resets_is_waited_out() {
        let space = temp_space();
        let make = || {
            Chain::new(
                vec![
                    Box::new(Spent(RefCell::new(0))) as Box<dyn Backend>,
                    Box::new(Scripted::new("b:1", vec![Ok("good"), Ok("good")])),
                ],
                &space,
            )
        };
        let reset = 1000 + 33 * HOUR;
        assert_eq!(make().complete("s", "u", 1000, &ok).unwrap().1.attempts, 2);
        // Far past the longest ordinary back-off it is still not asked.
        let late = make().complete("s", "u", reset - 60, &ok).unwrap().1;
        assert_eq!((late.backend.as_str(), late.attempts), ("b:1", 1));
        // Another process reads the same: the limit, its end and the link.
        let standing = make().report(reset - 60).remove(0);
        let limit = standing.limit.unwrap();
        assert_eq!(
            (limit.window.as_str(), limit.resets_at, standing.until),
            ("weekly", reset, reset)
        );
        assert!(limit.link.ends_with("use_balance=1"), "{}", limit.link);
        assert_eq!(standing.failed_at, 1000);
        assert!(
            make().status(reset - 60)[0].contains("weekly limit used up, resets "),
            "{:?}",
            make().status(reset - 60)
        );
        // Once it has reset the model is ready, and asked again.
        assert!(make().report(reset).remove(0).limit.is_none());
        assert_eq!(make().complete("s", "u", reset, &ok).unwrap().1.attempts, 2);
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn a_limit_with_a_named_end_counts_as_one_only_while_the_end_is_near() {
        // `Spent` resets 33 hours after 1000.
        let reset = 1000 + 33 * HOUR;
        for (asked, got) in [(reset - HOUR, Got::Silence), (reset - DAY - 1, Got::Empty)] {
            let space = temp_space();
            let script = vec![Ok("good"), Ok("good"), Err(Class::Refused)];
            let c = Chain::new(
                vec![
                    Box::new(Spent(RefCell::new(0))),
                    Box::new(Scripted::new("b:1", script)),
                ],
                &space,
            );
            c.complete("s", "u", 1000, &ok).unwrap();
            c.complete("s", "u", asked - 1, &ok).unwrap();
            let refused = c.complete("s", "u", asked, &ok).unwrap_err();
            assert_eq!(refused.got, got, "{}", refused.why);
            fs::remove_dir_all(&space).unwrap();
        }
    }

    #[test]
    fn a_probe_that_meets_a_limit_keeps_it_unless_the_model_is_off() {
        let space = temp_space();
        let c = Chain::new(vec![Box::new(Spent(RefCell::new(0)))], &space);
        let now = crate::time::now_secs();
        assert!(c.probe(&|_| Ok(()))[0].1.is_err());
        assert!(c.report(now).remove(0).limit.is_some());
        c.switch("opencode:m", false);
        assert!(c.probe(&|_| Ok(()))[0].1.is_err());
        let off = c.report(now).remove(0);
        assert!(off.condition == Condition::SwitchedOff && off.limit.is_none());
        // Switched on by hand, it is asked at once.
        c.switch("opencode:m", true);
        assert!(c.any_ready(now));
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn a_retired_model_stays_off_and_an_auth_failure_skips_the_whole_provider() {
        let space = temp_space();
        let c = chain(
            &space,
            vec![
                Scripted::new("x:old", vec![Err(Class::Retired), Ok("good")]),
                Scripted::new("y:1", vec![Err(Class::Auth)]),
                Scripted::new("y:2", vec![Ok("good")]),
            ],
        );
        let error = c.complete("s", "u", 1000, &ok).unwrap_err().why;
        assert!(
            error.contains("x:old") && error.contains("y:1") && !error.contains("y:2"),
            "{error}"
        );
        // Off for a day, then tried again: the verdict came from an error
        // text and may have been wrong.
        assert!(c.status(1000 + 3600)[0].contains("switched off"));
        let (_, call) = c.complete("s", "u", 1000 + RETIRED_BLOCK + 1, &ok).unwrap();
        assert_eq!(call.backend, "x:old");
        assert!(c.status(1000 + RETIRED_BLOCK + 2)[0].contains("ready"));
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn a_request_beside_the_chain_counts_and_waits_for_the_limit() {
        let space = temp_space();
        let one = || Box::new(Scripted::new("fake:1", vec![Ok("yes")])) as Box<dyn Backend>;
        let c = chain(&space, vec![]);
        assert_eq!(c.count_beside(100), Ok(()), "no backend, no limit");
        let c = Chain::new(vec![one()], &space).limited(vec![hourly(2)]);
        assert!(c.count_beside(100).is_ok() && c.count_beside(101).is_ok());
        assert!(c.count_beside(102).unwrap_err().contains("used up"));
        assert!(c.complete("s", "u", 102, &|_| Ok(())).is_err());
        assert!(c.count_beside(100 + HOUR).is_ok());
    }

    #[test]
    fn the_hourly_limit_of_a_backup_is_respected() {
        let space = temp_space();
        let limited = Scripted::new("paid:1", vec![Ok("good"), Ok("good"), Ok("good")]);
        let c = chain(&space, vec![limited]).limited(vec![hourly(2)]);
        assert!(c.complete("s", "u", 1000, &ok).is_ok());
        assert!(c.complete("s", "u", 1100, &ok).is_ok());
        assert!(
            c.complete("s", "u", 1200, &ok)
                .unwrap_err()
                .why
                .contains("waiting")
        );
        assert!(c.complete("s", "u", 1000 + HOUR, &ok).is_ok());
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn a_reply_without_text_is_an_empty_one() {
        let of = |body: &str| json::parse(body).unwrap();
        let chat = completion(&of(r#"{"choices":[{"message":{"content":" "}}]}"#));
        let responses = response(&of(r#"{"output":[]}"#));
        for reply in [chat, responses] {
            assert_eq!(reply.err().map(|f| f.class), Some(Class::Empty));
        }
    }

    #[test]
    fn an_empty_chain_says_so() {
        let space = temp_space();
        let none = chain(&space, vec![])
            .complete("s", "u", 1, &ok)
            .unwrap_err();
        assert_eq!(
            none,
            NoAnswer {
                why: "no model is configured for this space".to_string(),
                got: Got::NotAsked
            }
        );
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn a_chat_completions_answer_gives_its_text_and_counts() {
        let reply = json::parse(
            r#"{"choices":[{"message":{"role":"assistant","reasoning_content":"hm","content":"[]"}}],
                "usage":{"prompt_tokens":120,"completion_tokens":7,"prompt_tokens_details":{"cached_tokens":100}}}"#,
        )
        .unwrap();
        let got = completion(&reply).unwrap();
        assert_eq!(
            (
                got.text.as_str(),
                got.input_tokens,
                got.cached_tokens,
                got.output_tokens
            ),
            ("[]", 120, 100, 7)
        );
        // Only reasoning, no answer: the reply cannot be used.
        let empty =
            json::parse(r#"{"choices":[{"message":{"reasoning_content":"hm","content":""}}]}"#)
                .unwrap();
        assert!(completion(&empty).is_err());
        assert!(completion(&json::parse("{}").unwrap()).is_err());

        let reply = json::parse(
            r#"{"output":[{"type":"reasoning","summary":[]},
                {"type":"message","content":[{"type":"output_text","text":"[]"}]}],
                "usage":{"input_tokens":90,"output_tokens":5,"input_tokens_details":{"cached_tokens":64}}}"#,
        )
        .unwrap();
        let got = response(&reply).unwrap();
        assert_eq!(
            (
                got.text.as_str(),
                got.input_tokens,
                got.cached_tokens,
                got.output_tokens
            ),
            ("[]", 90, 64, 5)
        );
        assert!(response(&json::parse(r#"{"output":[{"type":"reasoning"}]}"#).unwrap()).is_err());

        let space = temp_space();
        let lines = ["opencode kimi-k3 low".to_string()];
        let (chain, problems) = from_config_with(&lines, &space, &|_| None);
        assert!(chain.status(0).is_empty() && problems[0].contains("OPENCODE_API_KEY"));
        let (chain, problems) = from_config_with(&lines, &space, &|_| Some("k".into()));
        assert!(chain.status(0)[0].starts_with("main: opencode:kimi-k3") && problems.is_empty());
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn config_lines_become_backends() {
        let space = temp_space();
        let lines = [
            "codex some-model low hourly=20".to_string(),
            "claude claude-sonnet-5-5 high config_dir=/w".to_string(),
            "command /bin/cat".to_string(),
            "telepathy x".to_string(),
            "codex".to_string(),
        ];
        let (chain, problems) = from_config(&lines, &space);
        let status = chain.status(0);
        assert_eq!(status.len(), 3);
        assert!(
            status[0].starts_with("main: codex:some-model")
                && status[0].contains("0/20")
                && status[1].starts_with("backup 1: claude:")
        );
        assert_eq!(problems.len(), 2, "{problems:?}");
        fs::remove_dir_all(&space).unwrap();
    }

    /// A stand-in for an agent's program: a shell script.
    #[cfg(unix)]
    fn stand_in(dir: &Path, body: &str) -> String {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join("agent.sh");
        fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        path.to_string_lossy().into_owned()
    }

    #[cfg(unix)]
    #[test]
    fn a_secret_in_an_error_is_cut_before_it_is_written_anywhere() {
        let space = temp_space();
        // The token is echoed back where the 300 characters that are kept end,
        // so cutting after shortening would leave the start of it.
        let program = stand_in(
            &space,
            "cat >/dev/null\nprintf '%0230d 401 unauthorized sk-proj-abcdefghijklmnopqrstuvwxyz012345 %s' 0 \"$CLAUDE_CODE_OAUTH_TOKEN\" >&2\nexit 1",
        );
        let lines = [format!("claude m program={program}")];
        let (chain, _) = from_config_with(&lines, &space, &|_| Some("acme-token-ABCDEFGH".into()));
        let why = chain.complete("s", "u", 1000, &ok).unwrap_err().why;
        let probed = chain.probe(&|_| Ok(()))[0].1.clone().unwrap_err();
        let mut seen = vec![why, probed];
        for file in [STATE_FILE, "state/access.json"] {
            seen.push(fs::read_to_string(space.join(file)).unwrap());
        }
        for text in &seen {
            assert!(!text.contains("acme-token"), "{text}");
            assert!(!text.contains("sk-proj-abc"), "{text}");
        }
        fs::remove_dir_all(&space).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn codex_is_started_with_every_tool_it_knows_switched_off() {
        let space = temp_space();
        let seen = space.join("seen");
        // Like codex: an unknown feature name ends the run.
        let program = stand_in(
            &space,
            &format!(
                "case \"$*\" in\n*'features list') printf 'shell_tool  stable  true\\nunified_exec  stable  true\\nview_image  stable  true\\n'; exit 0;;\n*--help) echo '      --no-subagents'; exit 0;;\nesac\ncat >/dev/null\necho \"$*\" > '{}'\nwhile [ $# -gt 0 ]; do [ \"$1\" = -o ] && echo '{{}}' > \"$2\"; shift; done",
                seen.display()
            ),
        );
        let lines = [format!("codex m program={program}")];
        let (chain, _) = from_config_with(&lines, &space, &|_| None);
        assert!(chain.probe(&|_| Ok(()))[0].1.is_ok());
        let args = fs::read_to_string(&seen).unwrap();
        for wanted in [
            "--disable shell_tool",
            "--disable unified_exec",
            "--disable view_image",
            "--no-subagents",
            "-c web_search=disabled",
            "-s read-only",
            "--ignore-user-config",
        ] {
            assert!(args.contains(wanted), "{wanted} in {args}");
        }
        assert!(!args.contains("--disable apps"), "{args}");
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn a_key_given_to_a_program_does_not_come_back_from_it() {
        // `curl` is given the key this way; a service's error may quote it.
        let echo = if cfg!(windows) {
            let mut findstr = Command::new("findstr");
            findstr.arg("^");
            findstr
        } else {
            Command::new("cat")
        };
        let config =
            "header = \"Authorization: Bearer acme-opaque-0000\"\nbad key acme-opaque-0000\n";
        let (_, out, _) = run(echo, config.as_bytes(), Duration::from_secs(10)).unwrap();
        assert!(!out.contains("acme-opaque"), "{out}");
        assert!(out.contains("bad key [key]"), "{out}");
    }

    #[cfg(unix)]
    #[test]
    fn a_codex_that_knows_none_of_the_switches_is_still_called() {
        let space = temp_space();
        // Like an old codex: it ends with an error on anything it is not told.
        let program = stand_in(
            &space,
            "case \"$*\" in\n*features*|*--help|*--disable*|*--no-subagents*|*web_search*) echo 'error: unexpected argument' >&2; exit 2;;\nesac\ncat >/dev/null\nwhile [ $# -gt 0 ]; do [ \"$1\" = -o ] && echo '{}' > \"$2\"; shift; done",
        );
        let lines = [format!("codex m program={program}")];
        let (chain, _) = from_config_with(&lines, &space, &|_| None);
        let probed = &chain.probe(&|_| Ok(()))[0].1;
        assert!(probed.is_ok(), "{probed:?}");
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn codex_is_not_handed_other_peoples_secrets() {
        for gone in [
            "OLLAMA_API_KEY",
            "OPENCODE_API_KEY",
            "ANTHROPIC_API_KEY",
            "ANTHROPIC_BASE_URL",
            "QUIPU_CLAUDE_TOKEN",
            "CLAUDE_CONFIG_DIR",
            "CODEX_SANDBOX",
            "GH_TOKEN",
            "AWS_SECRET_ACCESS_KEY",
            "PGPASSWORD",
        ] {
            assert!(kept_from_codex(gone), "{gone}");
        }
        for needed in [
            "HOME",
            "PATH",
            "PWD",
            "CODEX_HOME",
            "OPENAI_API_KEY",
            "USERPROFILE",
            "APPDATA",
            "LOCALAPPDATA",
            "SystemRoot",
            "ComSpec",
            "PATHEXT",
            "TEMP",
            "HTTPS_PROXY",
            "SSL_CERT_FILE",
        ] {
            assert!(!kept_from_codex(needed), "{needed}");
        }
    }

    #[test]
    fn codex_usage_is_read_from_its_events() {
        let events = "{\"type\":\"thread.started\",\"thread_id\":\"t\"}\nnot json\n{\"type\":\"turn.completed\",\"usage\":{\"input_tokens\":18582,\"cached_input_tokens\":17664,\"cache_write_input_tokens\":0,\"output_tokens\":9,\"reasoning_output_tokens\":3}}\n";
        assert_eq!(codex_usage(events), (18582, 17664, 12));
        assert_eq!(codex_usage(""), (0, 0, 0));
    }

    #[test]
    fn secrets_come_from_the_credentials_file_only_when_it_is_private() {
        let space = temp_space();
        let file = space.join(CREDENTIALS_FILE);
        fs::write(
            &file,
            "# comment\nOTHER=1\nexport QUIPU_TEST_SECRET_X = \"abc123\"\n",
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
            assert_eq!(
                secret(&space, "QUIPU_TEST_SECRET_X"),
                None,
                "a file others can read is not trusted"
            );
            fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
        }
        assert_eq!(
            secret(&space, "QUIPU_TEST_SECRET_X").as_deref(),
            Some("abc123")
        );
        assert_eq!(secret(&space, "QUIPU_TEST_SECRET_MISSING"), None);
        fs::remove_dir_all(&space).unwrap();
    }

    #[test]
    fn failure_text_is_classified() {
        assert_eq!(
            classify("You've hit your usage limit. Try again at 5pm"),
            Class::Quota
        );
        assert_eq!(classify("error: model not found: gpt-0"), Class::Retired);
        assert_eq!(classify("Not logged in. Please run /login"), Class::Auth);
        assert_eq!(
            classify("Failed to authenticate: OAuth session expired and could not be refreshed"),
            Class::Auth
        );
        assert_eq!(classify("connection reset by peer"), Class::Transient);
        assert_eq!(http_failure("400"), Some(Class::Refused));
        assert_eq!(http_failure("503"), Some(Class::Transient));
    }

    #[test]
    fn an_npm_shim_names_the_script_it_runs() {
        let shim = "@ECHO off\r\nIF EXIST \"%dp0%\\node.exe\" (\r\n  SET \"_prog=%dp0%\\node.exe\"\r\n) ELSE (\r\n  SET \"_prog=node\"\r\n)\r\n\r\nendLocal & goto #_undefined_# 2>NUL || title %COMSPEC% & \"%_prog%\"  \"%dp0%\\node_modules\\@openai\\codex\\bin\\codex.js\" %*\r\n";
        assert_eq!(
            shim_script(shim),
            Some("node_modules\\@openai\\codex\\bin\\codex.js")
        );
        // Not a script, or a path that leaves the shim's directory.
        assert_eq!(shim_script("\"%dp0%\\tool.exe\" %*"), None);
        assert_eq!(shim_script("\"%dp0%\\..\\..\\evil.js\" %*"), None);
        assert_eq!(shim_script("echo hello"), None);
    }

    #[test]
    fn a_program_backend_runs_with_a_time_limit() {
        // An echo of the prompt is enough to prove stdin, stdout and exit.
        let (echo, echo_args): (&str, Vec<String>) = if cfg!(windows) {
            ("findstr", vec!["^".into()])
        } else {
            ("cat", vec![])
        };
        let b = Program {
            name: "command:echo".into(),
            program: echo.into(),
            args: echo_args,
        };
        let text = b.call("sys", "usr").unwrap().text;
        // Line ends and a last newline are the echo program's own.
        let lines: Vec<&str> = text.lines().map(str::trim_end).collect();
        assert_eq!(lines, ["sys", "", "usr"]);

        let sleep = if cfg!(windows) {
            let mut ping = Command::new("ping");
            ping.args(["-n", "30", "127.0.0.1"]);
            ping
        } else {
            let mut sleep = Command::new("sleep");
            sleep.arg("30");
            sleep
        };
        let started = Instant::now();
        let (code, ..) = run(sleep, b"", Duration::from_millis(100)).unwrap();
        assert_eq!(code, None, "a hung program must be killed");
        assert!(started.elapsed() < Duration::from_secs(10));
    }
}
