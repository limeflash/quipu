//! The Telegram card of the Security page: the owner's own bot, which tells
//! that a session was closed and opens it from the phone. Connecting takes
//! three steps, and the server holds which one it is at: the page only asks.
//!
//! The bot's key is never in a signal: it is in its field until it is sent,
//! and the field is emptied before the answer comes.

use std::time::Duration;

use leptos::prelude::*;
use leptos::wasm_bindgen::JsCast;
use serde_json::{Value, json};

use super::security::{ALERT_MARK, CHECK_MARK, GREEN, GREY, ORANGE, RED, WARN_MARK, mark};
use crate::api::{self, Failure, TelegramPerson};
use crate::fmt;
use crate::i18n::{tf, tr};

/// How often the state is asked for while a code is awaited, and once
/// connected. Without a bot it is not asked for.
const STEP_MS: f64 = 2_000.0;
const ON_MS: f64 = 15_000.0;
/// The code's own countdown gives way to the server's when they are this far apart.
const DRIFT_MS: f64 = 1_500.0;
/// "Yes" takes the place of other buttons: a click meant for them is not an answer.
const SETTLE_MS: f64 = 600.0;
/// A sender picks their own name, and any length of it.
const NAME: usize = 48;

const LOCK_MARK: &str = "M6.5 11h11a1.5 1.5 0 0 1 1.5 1.5v7a1.5 1.5 0 0 1-1.5 1.5h-11A1.5 1.5 0 0 1 5 19.5v-7A1.5 1.5 0 0 1 6.5 11zM8 11V7.5a4 4 0 0 1 8 0V11";
const CLOCK_MARK: &str = "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM12 7v5.5l3.5 2";

#[derive(Debug, Clone, Copy, PartialEq)]
enum Phase {
    Loading,
    Failed,
    Off,
    /// The server has no bot yet: only this page knows of the first step.
    Key,
    Code,
    Confirm,
    On,
}

impl Phase {
    /// The step it stands at, from 1; 0 outside the steps.
    fn step(self) -> u8 {
        match self {
            Phase::Key => 1,
            Phase::Code => 2,
            Phase::Confirm => 3,
            _ => 0,
        }
    }
}

/// A request that changes something. One at a time.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Act {
    Connect,
    Code,
    Yes,
    No,
    Notify(bool),
    Test,
    Disconnect,
}

/// What is wrong, as the server names it.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Trouble {
    Network,
    Used,
    Key,
}

fn trouble(name: &str) -> Option<Trouble> {
    match name {
        "network" => Some(Trouble::Network),
        "used" => Some(Trouble::Used),
        "key" => Some(Trouble::Key),
        _ => None,
    }
}

/// It in a few words.
fn in_short(wrong: Trouble) -> &'static str {
    match wrong {
        Trouble::Network => tr("Telegram does not answer"),
        Trouble::Used => tr("This bot is used on another computer"),
        Trouble::Key => tr("Telegram does not accept the bot key"),
    }
}

/// Why a request failed, in words.
fn words(failure: &Failure) -> String {
    let known = match failure {
        Failure::Said(name) => trouble(name),
        _ => None,
    };
    known.map_or_else(|| failure.sentence(), |wrong| in_short(wrong).to_string())
}

/// A name someone else chose, made safe to show: one line, no characters that
/// hide or turn the text around, not longer than [`NAME`].
fn shown_name(name: &str) -> String {
    let plain: String = name
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|c| {
            !c.is_control()
                && !matches!(c, '\u{ad}' | '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
        })
        .collect();
    let plain = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    if plain.chars().count() > NAME {
        let cut: String = plain.chars().take(NAME).collect();
        format!("{}…", cut.trim_end())
    } else {
        plain
    }
}

/// A Telegram username that may go into an address or after an `@`.
fn username(name: Option<&str>) -> Option<&str> {
    name.filter(|n| {
        (1..=64).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    })
}

fn person(from: &TelegramPerson) -> (String, Option<String>) {
    let at = username(from.username.as_deref()).map(|n| format!("@{n}"));
    let name = shown_name(from.name.as_deref().unwrap_or_default());
    match (name.is_empty(), at) {
        (true, Some(at)) => (at, None),
        (true, None) => (tr("Someone without a name").to_string(), None),
        (false, at) => (name, at),
    }
}

fn when(iso: &str) -> String {
    match fmt::day_of(iso) {
        fmt::Day::Today => tf("today at {time}", &[("time", fmt::clock(iso))]),
        fmt::Day::Yesterday => tf("yesterday at {time}", &[("time", fmt::clock(iso))]),
        fmt::Day::Other => fmt::date_time(iso),
    }
}

async fn post(path: &str, mut body: Value) -> Result<Value, Failure> {
    let store = api::get::<api::StoreInfo>("/api/store").await?;
    body["token"] = json!(store.token);
    api::post_json::<Value>(path, &body).await
}

#[derive(Clone, Copy)]
struct Card {
    /// The last answer. One that fails later leaves it as it is.
    info: RwSignal<Option<api::Telegram>>,
    /// Why there is no first answer.
    failed: RwSignal<Option<String>>,
    /// The first step is open.
    keying: RwSignal<bool>,
    busy: RwSignal<Option<Act>>,
    /// What could not be done, said above the rest.
    said: RwSignal<Option<String>>,
    /// The last sender was not the owner.
    again: RwSignal<bool>,
    /// Seconds the code still works for.
    left: RwSignal<Option<u64>>,
    until: StoredValue<Option<f64>>,
    /// Counts what was done here: an answer asked for before it is old.
    turn: StoredValue<u32>,
    pending: StoredValue<Option<u32>>,
    asked: StoredValue<f64>,
    /// Something was done, and what came of it is not known yet.
    stale: StoredValue<bool>,
    /// The first step was left while the key was being checked.
    quitting: StoredValue<bool>,
    section: NodeRef<leptos::html::Section>,
}

impl Card {
    fn phase(self) -> Phase {
        let state = self.info.with(|i| i.as_ref().map(|i| i.state.clone()));
        match state.as_deref() {
            None if self.failed.with(Option::is_some) => Phase::Failed,
            None => Phase::Loading,
            Some("code") => Phase::Code,
            Some("confirm") => Phase::Confirm,
            Some("on") => Phase::On,
            Some(_) if self.keying.get() => Phase::Key,
            Some(_) => Phase::Off,
        }
    }

    fn part<T: PartialEq + Send + Sync + 'static>(
        self,
        read: impl Fn(&api::Telegram) -> T + Send + Sync + 'static,
    ) -> Memo<Option<T>> {
        Memo::new(move |_| self.info.with(|i| i.as_ref().map(&read)))
    }

    fn holds_focus(self) -> bool {
        let focused = document().active_element();
        match (self.section.try_get_untracked().flatten(), focused) {
            (Some(section), Some(focused)) => section.contains(Some(&focused)),
            _ => false,
        }
    }

    /// Makes a change that may take the focused thing off the page. The focus
    /// then goes to where the card stands now, and only if it was in the card.
    fn steady(self, change: impl FnOnce()) {
        let held = self.holds_focus();
        change();
        if !held {
            return;
        }
        set_timeout(
            move || {
                // Gone with the thing that held it, or left on the title of
                // a step that is not the current one.
                let lost = document().active_element().is_none_or(|e| {
                    e.tag_name().eq_ignore_ascii_case("body")
                        || e.matches("[tabindex='-1']:not(.tg-here, .tg-ask)")
                            .unwrap_or_default()
                });
                if lost {
                    self.focus(".tg-here");
                }
            },
            Duration::ZERO,
        );
    }

    fn focus(self, what: &str) {
        let found = self
            .section
            .try_get_untracked()
            .flatten()
            .and_then(|s| s.query_selector(what).ok().flatten())
            .and_then(|e| e.dyn_into::<leptos::web_sys::HtmlElement>().ok());
        if let Some(found) = found {
            let _ = found.focus();
        }
    }

    fn focus_soon(self, what: &'static str) {
        set_timeout(move || self.focus(what), Duration::ZERO);
    }

    fn take(self, fresh: api::Telegram) {
        self.steady(|| {
            let until = fresh.left.map(|s| js_sys::Date::now() + s as f64 * 1_000.0);
            let same = self
                .info
                .with_untracked(|i| i.as_ref().is_some_and(|i| i.code == fresh.code));
            let near = match (self.until.get_value(), until) {
                (Some(a), Some(b)) => same && (a - b).abs() < DRIFT_MS,
                _ => false,
            };
            if !near {
                self.until.set_value(until);
            }
            self.count_down();
            if fresh.state != "off" {
                self.keying.set(false);
            }
            if fresh.state != "code" {
                self.again.set(false);
            }
            if self.info.with_untracked(|i| i.as_ref() != Some(&fresh)) {
                self.info.set(Some(fresh));
            }
        });
    }

    fn count_down(self) {
        let left = self
            .until
            .get_value()
            .map(|until| ((until - js_sys::Date::now()) / 1_000.0).ceil().max(0.0) as u64);
        if self.left.get_untracked() != left {
            // At 0 the code goes from the page, and its buttons with it.
            self.steady(|| self.left.set(left));
        }
    }

    async fn refresh(self) {
        let Some(turn) = self.turn.try_get_value() else {
            return;
        };
        self.pending.set_value(Some(turn));
        self.asked.set_value(js_sys::Date::now());
        let answer = api::get::<api::Telegram>("/api/telegram").await;
        if self.turn.try_get_value() != Some(turn) {
            return;
        }
        self.pending.set_value(None);
        match answer {
            Ok(fresh) if !fresh.state.is_empty() => {
                self.stale.set_value(false);
                self.take(fresh);
            }
            // What is on the page stays; the header says that nothing answers.
            other => {
                if self.info.with_untracked(Option::is_none) {
                    let why = match other {
                        Err(failure) => failure.sentence(),
                        Ok(_) => tr("The answer could not be read").to_string(),
                    };
                    self.steady(|| self.failed.set(Some(why)));
                }
            }
        }
    }

    fn ask(self) {
        let turn = self.turn.try_get_value();
        if turn.is_some() && self.pending.get_value() != turn {
            leptos::task::spawn_local(self.refresh());
        }
    }

    /// Once a second: the countdown, and the next question when it is time.
    fn tick(self) {
        self.count_down();
        let every = if self.stale.get_value() {
            Some(STEP_MS)
        } else {
            self.info
                .with_untracked(|i| match i.as_ref()?.state.as_str() {
                    "code" | "confirm" => Some(STEP_MS),
                    "on" => Some(ON_MS),
                    _ => None,
                })
        };
        // The timer is not exact: a little early is on time.
        if every.is_some_and(|ms| js_sys::Date::now() - self.asked.get_value() > ms - 200.0) {
            self.ask();
        }
    }

    fn act(
        self,
        act: Act,
        path: &'static str,
        body: Value,
        done: impl FnOnce(Result<(), Failure>) + 'static,
    ) {
        if self.busy.get_untracked().is_some() {
            return;
        }
        self.busy.set(Some(act));
        self.said.set(None);
        leptos::task::spawn_local(async move {
            let answer = post(path, body).await;
            // The page was left.
            if self.busy.try_set(None).is_some() {
                return;
            }
            self.turn.update_value(|t| *t += 1);
            if act == Act::Connect && self.quitting.get_value() {
                self.quitting.set_value(false);
                if answer.is_ok() {
                    self.disconnect();
                }
                return;
            }
            match answer {
                Ok(answer) => {
                    match serde_json::from_value::<api::Telegram>(answer) {
                        Ok(fresh) if !fresh.state.is_empty() => self.take(fresh),
                        _ => {
                            self.stale.set_value(true);
                            self.ask();
                        }
                    }
                    done(Ok(()));
                }
                Err(failure) => {
                    self.ask();
                    done(Err(failure));
                }
            }
        });
    }

    /// Like [`Card::act`]; a failure is said above the rest.
    fn act_or_say(self, act: Act, path: &'static str, body: Value) {
        self.act(act, path, body, move |answer| {
            // Disconnected meanwhile: the card shows that by itself.
            if let Err(failure) = answer
                && !matches!(&failure, Failure::Said(why) if why == "off")
            {
                self.said.try_set(Some(tf(
                    "That did not work. {why}",
                    &[("why", words(&failure))],
                )));
            }
        });
    }

    fn disconnect(self) {
        self.act_or_say(Act::Disconnect, "/api/telegram/disconnect", json!({}));
    }

    fn quit(self) {
        if self.keying.get_untracked() {
            // Nothing is connected yet, unless the key is on its way.
            if self.busy.get_untracked() == Some(Act::Connect) {
                self.quitting.set_value(true);
            }
            self.steady(|| self.keying.set(false));
        } else {
            self.disconnect();
        }
    }
}

#[component]
pub fn Telegram(
    /// A decision came from the phone: the list above may be old.
    #[prop(into)]
    decided: Callback<()>,
) -> impl IntoView {
    let card = Card {
        info: RwSignal::new(None),
        failed: RwSignal::new(None),
        keying: RwSignal::new(false),
        busy: RwSignal::new(None),
        said: RwSignal::new(None),
        again: RwSignal::new(false),
        left: RwSignal::new(None),
        until: StoredValue::new(None),
        turn: StoredValue::new(0),
        pending: StoredValue::new(None),
        asked: StoredValue::new(0.0),
        stale: StoredValue::new(false),
        quitting: StoredValue::new(false),
        section: NodeRef::new(),
    };
    card.ask();
    let clock = set_interval_with_handle(move || card.tick(), Duration::from_secs(1));
    on_cleanup(move || {
        if let Ok(handle) = clock {
            handle.clear();
        }
    });

    let decisions = card.part(|i| i.decisions.clone());
    Effect::new(move |before: Option<Option<Vec<api::TelegramDecision>>>| {
        let now = decisions.get();
        if let Some(Some(before)) = before
            && now.as_ref().is_some_and(|now| *now != before)
        {
            decided.run(());
        }
        now
    });

    let phase = Memo::new(move |_| card.phase());
    // The steps are one place: going through them does not draw it anew.
    let place = Memo::new(move |_| match phase.get() {
        Phase::Code | Phase::Confirm => Phase::Key,
        other => other,
    });
    let sender = card.part(|i| i.from.clone());
    // The third step comes by itself, so it is told to those who do not see it.
    let news = move || {
        (phase.get() == Phase::Confirm).then(|| {
            let (name, at) = sender
                .get()
                .flatten()
                .map(|p| person(&p))
                .unwrap_or_default();
            let who = at.map_or(name.clone(), |at| format!("{name} {at}"));
            format!("{} {who}. {}", tr("The code came from"), tr("Is this you?"))
        })
    };
    let wrong = card.part(|i| {
        i.trouble
            .as_deref()
            .map(|t| trouble(t).unwrap_or(Trouble::Network))
    });

    view! {
        <section
            class="card sx-card"
            aria-labelledby="tg-name"
            aria-busy=move || (phase.get() == Phase::Loading).to_string()
            node_ref=card.section
        >
            <div class="tg-hd">
                <h2 id="tg-name" tabindex="-1" class:tg-here=move || phase.get().step() == 0>"Telegram"</h2>
                <Show when=move || phase.get() == Phase::On>
                    <span class="tg-st" role="status">
                        <span class="tg-dot" class:tg-hollow=move || wrong.get().flatten().is_some() aria-hidden="true"></span>
                        {move || match wrong.get().flatten() {
                            None => tr("Connected"),
                            Some(Trouble::Network) => tr("No connection"),
                            Some(Trouble::Used) => tr("Used on another computer"),
                            Some(Trouble::Key) => tr("The key no longer works"),
                        }}
                    </span>
                </Show>
                <Show when=move || { phase.get().step() > 0 }>
                    <button type="button" class="tg-mini tg-end" on:click=move |_| card.quit()>{tr("Stop")}</button>
                </Show>
            </div>
            <p class="sx-unseen" role="status">{news}</p>
            {move || card.said.get().map(|why| view! {
                <p class="tg-ln tg-err" role="alert">{mark(ALERT_MARK, 16, RED)}<span>{why}</span></p>
            })}
            {move || match place.get() {
                Phase::Loading => view! {
                    <div class="sx-empty" style="gap: 0">
                        <p role="status" class="sx-unseen">{tr("Loading")}</p>
                        <span class="sx-sk" style="width: min(320px, 70%)" aria-hidden="true"></span>
                    </div>
                }.into_any(),
                Phase::Failed => view! { <NotLoaded card=card/> }.into_any(),
                Phase::Off => view! { <Pitch card=card/> }.into_any(),
                Phase::On => view! { <Connected card=card/> }.into_any(),
                _ => view! { <Steps card=card phase=phase/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn NotLoaded(card: Card) -> impl IntoView {
    view! {
        <div class="sx-empty" role="alert">
            <span style="padding-top: 2px">{mark(ALERT_MARK, 16, RED)}</span>
            <div>
                <span style="font-weight: 500">{tr("This card did not load")}</span>
                <span class="t2">{move || card.failed.get()}</span>
                <span style="padding-top: 8px">
                    <button type="button" class="btn" on:click=move |_| {
                        card.steady(|| card.failed.set(None));
                        card.ask();
                    }>{tr("Try again")}</button>
                </span>
            </div>
        </div>
    }
}

/// What goes to Telegram, and what a phone in other hands can do.
fn honest() -> impl IntoView {
    view! {
        <span style="display: block">{tr("Paths, project names and the text of the work never go to Telegram")}</span>
        <span style="display: block">{tr("Whoever holds your unlocked phone can open a closed session")}</span>
    }
}

/// No bot: what it is for, beside a picture of a message.
#[component]
fn Pitch(card: Card) -> impl IntoView {
    let machine = card.part(|i| i.machine.clone());
    view! {
        <div class="tg-off">
            <div class="tg-pitch">
                <p class="tg-lead">{tr("Get a message when a session closes, and open it from your phone")}</p>
                <button
                    type="button"
                    class="btn sx-main"
                    aria-disabled=move || card.busy.get().is_some().to_string()
                    on:click=move |_| {
                        if card.busy.get_untracked().is_none() {
                            card.said.set(None);
                            card.keying.set(true);
                            card.focus_soon(".tg-f input");
                        }
                    }
                >
                    {tr("Connect")}
                </button>
                <p class="t3" style="font-size: 12px">{honest()}</p>
            </div>
            <div class="tg-pv" aria-hidden="true">
                <svg width="28" height="28" viewBox="0 0 40 40" style="flex: none; border-radius: 50%">
                    <rect width="40" height="40" fill="#E2A85A"/>
                    <path d="M10 12h20M14 12v14M20 12v9M26 12v16" fill="none" stroke="#17181B" stroke-width="2.4" stroke-linecap="round"/>
                    <rect x="10.8" y="20.8" width="6.4" height="6.4" rx="1.6" fill="#17181B"/>
                    <rect x="16.8" y="16.2" width="6.4" height="6.4" rx="1.6" fill="#17181B"/>
                    <rect x="22.8" y="23.4" width="6.4" height="6.4" rx="1.6" fill="#17181B"/>
                </svg>
                <div class="tg-bub">
                    <div class="tg-msg">
                        <b>{tr("Session closed")}</b>
                        <span>{tr("Computer")}": "<bdi>{move || machine.get().filter(|m| !m.is_empty()).unwrap_or_else(|| "PC-1".to_string())}</bdi></span>
                        <span>{tr("Session")}": "<bdi>"861fe559"</bdi></span>
                        <span>{tr("Reason")}": "{tr("touched a closed folder")}</span>
                    </div>
                    <div class="tg-pb">{tr("Open")}</div>
                    <div class="tg-pb">{tr("Keep closed")}</div>
                </div>
            </div>
        </div>
    }
}

#[component]
fn Steps(card: Card, phase: Memo<Phase>) -> impl IntoView {
    let bot = card.part(|i| i.bot.clone());
    let at_bot = move || {
        bot.get()
            .flatten()
            .and_then(|b| username(Some(&b)).map(|b| format!("@{b}")))
    };
    let step = move |n: u8, title: &'static str| {
        let here = move || phase.get().step() == n;
        let done = move || phase.get().step() > n;
        view! {
            <span class="tg-num" class:tg-now=here class:tg-done=done>
                {move || if done() {
                    view! { {mark(CHECK_MARK, 14, GREEN)}<span class="sx-unseen">{tr("Done")}</span> }.into_any()
                } else {
                    n.into_any()
                }}
            </span>
            <span class="tg-t">
                <span tabindex="-1" class:tg-here=here class:t2=done class:t3=move || phase.get().step() < n>{tr(title)}</span>
                {move || (n == 1 && done()).then(at_bot).flatten().map(|b| view! { <bdi dir="ltr" class="tg-id">{b}</bdi> })}
            </span>
        }
    };
    let current = move |n: u8| move || (phase.get().step() == n).then_some("step");
    view! {
        <ol class="tg-steps">
            <li class="tg-step" aria-current=current(1)>
                {step(1, "Create a bot in @BotFather and paste its key")}
                <Show when=move || phase.get() == Phase::Key><KeyStep card=card/></Show>
            </li>
            <li class="tg-step" aria-current=current(2)>
                {step(2, "Send this code to the bot")}
                <Show when=move || phase.get() == Phase::Code><CodeStep card=card/></Show>
            </li>
            <li class="tg-step" aria-current=current(3)>
                {step(3, "The code came from")}
                <Show when=move || phase.get() == Phase::Confirm><WhoStep card=card/></Show>
            </li>
        </ol>
    }
}

#[component]
fn KeyStep(card: Card) -> impl IntoView {
    let field = NodeRef::<leptos::html::Input>::new();
    let empty = RwSignal::new(true);
    let shown = RwSignal::new(false);
    let error = RwSignal::new(None::<(bool, String)>);
    let busy = move || card.busy.get() == Some(Act::Connect);
    let send = move || {
        let Some(input) = field.get_untracked() else {
            return;
        };
        let key = input.value().trim().to_string();
        if key.is_empty() || card.busy.get_untracked().is_some() {
            return;
        }
        // Gone from the page before it is known whether it works.
        input.set_value("");
        empty.set(true);
        shown.set(false);
        error.set(None);
        card.act(
            Act::Connect,
            "/api/telegram/connect",
            json!({ "key": key }),
            move |answer| {
                let Err(failure) = answer else { return };
                let known = match &failure {
                    Failure::Said(name) => trouble(name),
                    _ => None,
                };
                let why = match known {
                    Some(Trouble::Key) => tr(
                        "The key was rejected. Copy it from the @BotFather reply once more",
                    )
                    .to_string(),
                    Some(Trouble::Used) => tr(
                        "This bot is already connected to another computer. Each computer needs a bot of its own",
                    )
                    .to_string(),
                    Some(Trouble::Network) => {
                        tr("No connection to Telegram. Check the internet and paste the key again")
                            .to_string()
                    }
                    None => failure.sentence(),
                };
                let of_key = matches!(known, Some(Trouble::Key | Trouble::Used));
                if error.try_set(Some((of_key, why))).is_none() {
                    card.focus_soon(".tg-f input");
                }
            },
        );
    };
    let bad = move || error.with(|e| e.as_ref().is_some_and(|(of_key, _)| *of_key));
    view! {
        <div class="tg-body">
            <p class="t2" style="max-width: 64ch; text-wrap: pretty">
                {tr("Send /newbot to @BotFather in Telegram and pick a name for the bot. It answers with a key, copy the whole of it")}
                " "
                <a class="sx-link" href="https://t.me/BotFather" target="_blank" rel="noopener noreferrer">{tr("Open @BotFather")}</a>
            </p>
            <div class="tg-row">
                <span class="tg-f" class:tg-bad=bad>
                    <input
                        node_ref=field
                        type=move || if shown.get() { "text" } else { "password" }
                        dir=move || (!empty.get()).then_some("ltr")
                        placeholder=tr("Bot key")
                        aria-label=tr("Bot key")
                        aria-invalid=move || bad().to_string()
                        aria-describedby="tg-key-note"
                        autocomplete="off"
                        autocapitalize="off"
                        spellcheck="false"
                        on:input=move |ev| {
                            empty.set(event_target_value(&ev).trim().is_empty());
                            error.set(None);
                        }
                        on:keydown=move |ev| if ev.key() == "Enter" && !ev.is_composing() { send() }
                    />
                    <button type="button" class="tg-mini" aria-label=move || if shown.get() { tr("Hide the key") } else { tr("Show the key") } on:click=move |_| shown.update(|s| *s = !*s)>
                        {move || if shown.get() { tr("Hide") } else { tr("Show") }}
                    </button>
                </span>
                <button
                    type="button"
                    class="btn sx-main"
                    disabled=move || empty.get() && !busy()
                    aria-disabled=move || busy().to_string()
                    on:click=move |_| send()
                >
                    {move || if busy() { tr("Checking…") } else { tr("Check") }}
                </button>
            </div>
            {move || error.get().map(|(_, why)| view! {
                <p class="tg-err" role="alert">{mark(ALERT_MARK, 16, RED)}<span>{why}</span></p>
            })}
            <p id="tg-key-note" class="t3" style="font-size: 12px">{tr("The key stays on this computer and is not shown again")}</p>
        </div>
    }
}

#[component]
fn CodeStep(card: Card) -> impl IntoView {
    let code = card.part(|i| i.code.clone().unwrap_or_default());
    let bot = card.part(|i| i.bot.clone());
    let ended = card.part(|i| i.expired);
    // Otherwise the page would wait for a code that cannot arrive.
    let wrong = card.part(|i| {
        i.trouble
            .as_deref()
            .map(|t| trouble(t).unwrap_or(Trouble::Network))
    });
    let expired = Memo::new(move |_| ended.get() == Some(true) || card.left.get() == Some(0));
    let copied = RwSignal::new(false);
    let copy = move |_| {
        let code = code.get_untracked().unwrap_or_default();
        let _ = window().navigator().clipboard().write_text(&code);
        copied.set(true);
        set_timeout(
            move || {
                copied.try_set(false);
            },
            Duration::from_secs(2),
        );
    };
    let address = move || {
        let bot = bot.get().flatten()?;
        let code = code.get().filter(|c| !c.is_empty())?;
        Some(format!(
            "https://t.me/{}?start={}",
            username(Some(&bot))?,
            api::enc(&code)
        ))
    };
    // Two groups to read, one word to copy.
    let halves = move || {
        let code = code.get().unwrap_or_default();
        let at = code
            .char_indices()
            .nth(code.chars().count().div_ceil(2))
            .map_or(code.len(), |(at, _)| at);
        view! { {code[..at].to_string()}<span style="margin-inline-start: .4em">{code[at..].to_string()}</span> }
    };
    let time = move || {
        card.left.get().map(|s| {
            tf(
                "Valid for {time}",
                &[("time", format!("{}:{:02}", s / 60, s % 60))],
            )
        })
    };
    let newer = move |_| {
        card.act_or_say(Act::Code, "/api/telegram/code", json!({}));
    };
    view! {
        <div class="tg-body">
            <Show when=move || card.again.get()>
                <p class="t2" role="status">{tr("That code no longer works. Send the new one from your own phone")}</p>
            </Show>
            <Show
                when=move || !expired.get()
                fallback=move || view! {
                    <p class="tg-err" role="alert">{mark(CLOCK_MARK, 16, ORANGE)}<span>{tr("The code has expired")}</span></p>
                    <div>
                        <button type="button" class="btn sx-main" aria-disabled=move || card.busy.get().is_some().to_string() on:click=newer>{tr("New code")}</button>
                    </div>
                }
            >
                <div class="tg-code">
                    <bdi dir="ltr" class="tg-big">{halves}</bdi>
                    <span class="tg-row">
                        <button type="button" class="btn" on:click=copy>{move || if copied.get() { tr("Copied") } else { tr("Copy") }}</button>
                        {move || address().map(|to| view! {
                            <a class="btn sx-main" href=to target="_blank" rel="noopener noreferrer">{tr("Open the bot")}</a>
                        })}
                    </span>
                    <span class="sx-unseen" role="status">{move || copied.get().then(|| tr("Copied"))}</span>
                </div>
                <p class="tg-wait"><span class="sx-ring" aria-hidden="true"></span><span>{tr("Waiting for the code.")}" "<span class="t3" style="font-variant-numeric: tabular-nums">{time}</span></span></p>
                {move || wrong.get().flatten().map(|wrong| view! {
                    <p class="tg-err" role="alert">{mark(WARN_MARK, 16, ORANGE)}<span>{in_short(wrong)}</span></p>
                })}
            </Show>
        </div>
    }
}

/// Who sent the code. The name is theirs to choose, so nothing here leans to
/// "yes": neither the focus nor a click that was meant for something else.
#[component]
fn WhoStep(card: Card) -> impl IntoView {
    let from = card.part(|i| i.from.clone().unwrap_or_default());
    let since = StoredValue::new(js_sys::Date::now());
    // Another sender: the time to look starts again.
    Effect::new(move |_| {
        from.track();
        since.set_value(js_sys::Date::now());
    });
    let who = Memo::new(move |_| person(&from.get().unwrap_or_default()));
    let initial = move || {
        who.with(|(name, _)| {
            name.chars()
                .find(|c| c.is_alphanumeric())
                .map_or("?".to_string(), |c| c.to_uppercase().to_string())
        })
    };
    let answer = move |yes: bool| {
        if js_sys::Date::now() - since.get_value() < SETTLE_MS {
            return;
        }
        let act = if yes { Act::Yes } else { Act::No };
        card.act(
            act,
            "/api/telegram/confirm",
            json!({ "yes": yes }),
            move |answer| match answer {
                Ok(()) => {
                    if !yes {
                        card.again.try_set(true);
                    }
                }
                Err(failure) => {
                    card.said.try_set(Some(tf(
                        "That did not work. {why}",
                        &[("why", words(&failure))],
                    )));
                }
            },
        );
    };
    let busy = move || card.busy.get().is_some().to_string();
    view! {
        <div class="tg-body">
            <div class="tg-who">
                <span class="tg-face" aria-hidden="true">{initial}</span>
                <span style="display: flex; flex-direction: column; min-width: 0">
                    <bdi class="tg-name">{move || who.with(|w| w.0.clone())}</bdi>
                    {move || match who.with(|w| w.1.clone()) {
                        Some(at) => view! { <bdi dir="ltr" class="tg-id" style="text-align: start">{at}</bdi> }.into_any(),
                        None => view! { <span class="t3" style="font-size: 12px">{tr("no username")}</span> }.into_any(),
                    }}
                </span>
            </div>
            <p>{tr("Is this you?")}</p>
            <div class="tg-row">
                <button type="button" class="btn sx-main" aria-disabled=busy on:click=move |_| answer(true)>{tr("Yes, it’s me")}</button>
                <button type="button" class="btn" aria-disabled=busy on:click=move |_| answer(false)>{tr("No")}</button>
            </div>
        </div>
    }
}

#[component]
fn Connected(card: Card) -> impl IntoView {
    let bot = card
        .part(|i| username(i.bot.as_deref()).map_or_else(|| "—".to_string(), |b| format!("@{b}")));
    let owner = card.part(|i| i.from.as_ref().map(person));
    let machine = card.part(|i| i.machine.clone());
    let seen = card.part(|i| i.last_seen.clone());
    let wrong = card.part(|i| {
        i.trouble
            .as_deref()
            .map(|t| trouble(t).unwrap_or(Trouble::Network))
    });
    let decisions = card.part(|i| i.decisions.clone());
    let saved = card.part(|i| i.notify);
    // The switch is where it was put, until the answer says otherwise.
    let notify = Memo::new(move |_| match card.busy.get() {
        Some(Act::Notify(on)) => on,
        _ => saved.get().unwrap_or_default(),
    });

    let asking = RwSignal::new(false);
    let test = RwSignal::new(None::<Result<(), String>>);
    let ask_off = move |_| {
        test.set(None);
        asking.set(true);
        card.focus_soon(".tg-ask");
    };
    let keep = move || {
        asking.set(false);
        card.focus_soon(".tg-offer");
    };
    let send_test = move |_| {
        if card.busy.get_untracked().is_some() {
            return;
        }
        test.set(None);
        card.act(Act::Test, "/api/telegram/test", json!({}), move |answer| {
            test.try_set(Some(answer.map_err(|failure| words(&failure))));
        });
    };
    // The server tries by itself; this only asks it how that went.
    let checking = RwSignal::new(false);
    let still = RwSignal::new(false);
    Effect::new(move |_| {
        wrong.track();
        still.set(false);
    });
    let check = move |_| {
        if checking.get_untracked() {
            return;
        }
        checking.set(true);
        still.set(false);
        leptos::task::spawn_local(async move {
            card.refresh().await;
            checking.try_set(false);
            still.try_set(true);
        });
    };

    let trouble_line = move || {
        wrong.get().flatten().map(|wrong| {
            let text = match wrong {
                Trouble::Network => tr("No connection to Telegram. Messages and decisions from the phone don’t arrive now, but you can open sessions on this page"),
                Trouble::Used => tr("Another computer uses this bot too, so messages and decisions from the phone get lost. Disconnect it here and connect a bot of its own"),
                Trouble::Key => tr("Telegram no longer accepts the bot key: it was replaced, or the bot was deleted. Messages and decisions from the phone don’t arrive. Disconnect and connect again with a new key"),
            };
            view! {
                <div class="tg-ln" role="alert">
                    <p class="tg-err" style="flex: 1 1 280px">{mark(WARN_MARK, 16, ORANGE)}<span>{text}</span></p>
                    {(wrong == Trouble::Network).then(|| view! {
                        <button type="button" class="btn" aria-disabled=move || checking.get().to_string() on:click=check>
                            {move || if checking.get() { tr("Checking…") } else { tr("Check connection") }}
                        </button>
                        <Show when=move || still.get()>
                            <p class="t3 tg-still">{tr("Still no connection. Quipu keeps trying by itself")}</p>
                        </Show>
                    })}
                    {(wrong != Trouble::Network).then(|| view! {
                        <button type="button" class="btn" on:click=ask_off>{tr("Disconnect")}</button>
                    })}
                </div>
            }
        })
    };

    view! {
        {trouble_line}
        <dl class="tg-kv">
            <div><dt>{tr("Bot")}</dt><dd><bdi dir="ltr" class="tg-id" style="color: #F2F2F3">{bot}</bdi></dd></div>
            <div><dt>{tr("Account")}</dt><dd>
                {move || match owner.get().flatten() {
                    Some((name, at)) => view! { <bdi>{name}</bdi>" "{at.map(|at| view! { <bdi dir="ltr" class="tg-id">{at}</bdi> })} }.into_any(),
                    None => "—".into_any(),
                }}
            </dd></div>
            <div><dt>{tr("This computer")}</dt><dd><bdi>{machine}</bdi></dd></div>
            <div><dt>{tr("Last contact")}</dt><dd>{move || seen.get().flatten().map_or_else(|| "—".to_string(), |at| when(&at))}</dd></div>
        </dl>
        <div class="tg-ln">
            <span style="flex: 1; min-width: 0; display: flex; flex-direction: column">
                <span>{tr("Tell me about closed sessions")}</span>
                <Show when=move || !notify.get()>
                    <span class="t3" style="font-size: 12px">{tr("The bot is silent now. You can open sessions on this page")}</span>
                </Show>
            </span>
            <button
                type="button"
                role="switch"
                class="tg-sw"
                aria-checked=move || notify.get().to_string()
                aria-label=tr("Tell me about closed sessions")
                on:click=move |_| {
                    let on = !notify.get_untracked();
                    card.act_or_say(Act::Notify(on), "/api/telegram/notify", json!({ "on": on }));
                }
            ><i></i></button>
        </div>
        <div class="tg-log">
            <h3 class="t2">{tr("Decisions from the phone")}</h3>
            <Show
                when=move || decisions.with(|d| d.as_ref().is_some_and(|d| !d.is_empty()))
                fallback=|| view! { <p class="t3">{tr("No decisions yet")}</p> }
            >
                <ul>
                    {move || decisions.get().unwrap_or_default().into_iter().take(5).map(|d| view! {
                        <li class="tg-dec">
                            {if d.opened { mark(CHECK_MARK, 16, GREEN).into_any() } else { mark(LOCK_MARK, 16, GREY).into_any() }}
                            <span>{if d.opened { tr("Opened") } else { tr("Kept closed") }}</span>
                            <bdi dir="ltr" class="tg-id" style="justify-self: start">{d.session}</bdi>
                            <span>{when(&d.at)}</span>
                        </li>
                    }).collect_view()}
                </ul>
            </Show>
        </div>
        <div class="tg-ln">
            <Show
                when=move || asking.get()
                fallback=move || view! {
                    <button type="button" class="btn" aria-disabled=move || card.busy.get().is_some().to_string() on:click=send_test>{tr("Send a test message")}</button>
                    <span role="status">
                        {move || match (card.busy.get(), test.get()) {
                            (Some(Act::Test), _) => view! { <span class="t2">{tr("Sending…")}</span> }.into_any(),
                            (_, Some(Ok(()))) => view! { <span class="t2">{tr("Sent. Have a look in Telegram")}</span> }.into_any(),
                            (_, Some(Err(why))) => view! { <span style=format!("color: {RED}")>{tf("Not sent. {why}", &[("why", why)])}</span> }.into_any(),
                            _ => ().into_any(),
                        }}
                    </span>
                    <button type="button" class="btn tg-end tg-offer" on:click=ask_off>{tr("Disconnect")}</button>
                }
            >
                <div
                    class="tg-ask"
                    role="group"
                    aria-label=tr("Disconnect")
                    tabindex="-1"
                    on:keydown=move |ev| if ev.key() == "Escape" {
                        ev.stop_propagation();
                        keep();
                    }
                >
                    <p class="t2" style="flex: 1 1 300px; text-wrap: pretty">
                        <b style="font-weight: 500; color: #F2F2F3">{tr("Disconnect?")}</b>" "
                        {tr("Messages will stop, and the key will be removed from this computer")}
                    </p>
                    <span class="tg-row">
                        <button type="button" class="btn" style=format!("color: {RED}") aria-disabled=move || card.busy.get().is_some().to_string() on:click=move |_| card.disconnect()>{tr("Disconnect")}</button>
                        <button type="button" class="btn" on:click=move |_| keep()>{tr("Cancel")}</button>
                    </span>
                </div>
            </Show>
        </div>
        <p class="tg-foot">{honest()}</p>
    }
}
