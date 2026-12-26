//! Who writes the records of the space, how often, and what an agent is
//! given: a card of Settings. Every change is written at once.

use std::time::Duration;

use leptos::prelude::*;
use serde_json::{Value, json};

use crate::api;
use crate::app::ctx;
use crate::fmt;
use crate::i18n::{rtl, tf, tr};
use crate::screens::bits::{AMBER, RED, chevron, focus, square};
use crate::screens::settings::AgentList;
use crate::screens::slider::{Scale, Slider, Zero};

const BLUE: &str = "#4C8DFF";
const ORANGE: &str = "#FF8A3D";
const GREEN: &str = "#3DDC6E";
const GOLD: &str = "#E2A85A";
const GREY: &str = "#5C5D63";

/// A line of the little drawing on a tile, with its width in percent.
enum Mark {
    /// What was asked, on the right side, and what was answered.
    Asked(u8),
    Answered(u8),
    /// A record of a color.
    Row(u8, &'static str),
    Words,
}
use Mark::{Answered, Asked, Row, Words};

/// One way to go, in the words of the page.
struct Way {
    /// As the config names it.
    id: &'static str,
    name: &'static str,
    /// A word beside the name. Empty for none, like `cost`.
    tag: &'static str,
    note: &'static str,
    art: &'static [Mark],
    cost: &'static str,
}

const WRITERS: [Way; 4] = [
    Way {
        id: "model",
        name: "A model",
        tag: "default",
        note: "Decisions, lessons, fixes and a summary. Questions and answers are kept too",
        art: &[Asked(56), Answered(78), Row(72, BLUE), Row(52, RED), Row(64, ORANGE), Row(44, GREY)],
        cost: "Calls to your models",
    },
    Way {
        id: "labels",
        name: "Conversations, with search words",
        tag: "",
        note: "Questions, answers, failed commands and changed files. A model only adds search words",
        art: &[Asked(56), Answered(78), Row(40, RED), Words],
        cost: "One short call per exchange",
    },
    Way {
        id: "agent",
        name: "Conversations, and the agent's own notes",
        tag: "experiment",
        note: "The same, and up to 12 notes a session. Claude Code only, from a new session",
        art: &[Asked(56), Answered(78), Row(40, RED), Row(62, GREEN)],
        cost: "A little of the agent’s work",
    },
    Way {
        id: "exchanges",
        name: "Conversations only",
        tag: "",
        note: "The same without notes or search words. No model is called",
        art: &[Asked(56), Answered(78), Row(40, RED)],
        cost: "Nothing",
    },
];
const NOT_DRAWN: &str = "With these three, decisions, lessons and rules are not drawn out by themselves. What is recorded this way is not read again if you go back to a model";

const HELPERS: [Way; 3] = [
    Way {
        id: "full",
        name: "Full",
        tag: "default",
        note: "The command and what it printed",
        art: &[],
        cost: "",
    },
    Way {
        id: "short",
        name: "Short",
        tag: "",
        note: "One line with the command, without what it printed",
        art: &[],
        cost: "",
    },
    Way {
        id: "off",
        name: "Off",
        tag: "",
        note: "Nothing of it is kept",
        art: &[],
        cost: "",
    },
];

/// What is kept of one made-up piece of work: a color, the kind, the text,
/// and whether the text is code.
type Kept = (&'static str, &'static str, &'static str, bool);
const TALK: [Kept; 2] = [
    (GREY, "You asked", "Why does the cart empty itself after login?", false),
    (GREY, "Answered", "The session cookie is replaced, so the cart id is lost", false),
];
const DONE: [Kept; 2] = [
    (RED, "Failed command", "pnpm test cart", true),
    (GREY, "Changed", "cart.ts, session.ts", true),
];
const DRAWN: [Kept; 4] = [
    (BLUE, "Decision", "Merge carts by line, not by replacing one with the other", false),
    (RED, "Fix", "Cart lost its items after login", false),
    (ORANGE, "Lesson", "A new session cookie drops everything tied to the old one", false),
    (GREY, "Summary", "Fixed the cart that emptied itself after login", false),
];
const LABELS: Kept = (GOLD, "Search words", "cart, login, cookie, lost items", false);
const NOTE: Kept = (GREEN, "Agent’s note", "Carts are merged by line now", false);

fn kept(writer: &str) -> Vec<Kept> {
    let mut all: Vec<Kept> = Vec::new();
    if writer == "model" {
        all.extend(DRAWN);
        all.extend(TALK);
        return all;
    }
    all.extend(TALK);
    all.extend(DONE);
    match writer {
        "labels" => all.push(LABELS),
        "agent" => all.push(NOTE),
        _ => {}
    }
    all
}

const START_MIN: u64 = 3200;
const START_MAX: u64 = 9000;
const START: Scale = Scale {
    min: START_MIN,
    top: START_MAX,
    max: START_MAX,
    default: START_MIN,
    zero: Zero::None,
    empty: || START_MIN.to_string(),
    step: Some(100),
    ticks: &[(3200, false), (5000, false), (7000, false), (9000, false)],
    say: |n| {
        tf(
            "{n} characters, about {tokens} tokens",
            &[("n", fmt::count(n)), ("tokens", fmt::count(n / 4))],
        )
    },
    short: fmt::count,
    under: Some(|n| tf("About {n} tokens", &[("n", fmt::count(n / 4))])),
    unit: "characters",
};

/// `10 min`, `2 h`, `1 h 30 min`.
fn time(minutes: u64) -> String {
    match (minutes / 60, minutes % 60) {
        (0, m) => tf("{n} min", &[("n", m.to_string())]),
        (h, 0) => tf("{n} h", &[("n", h.to_string())]),
        (h, m) => tf("{h} h {m} min", &[("h", h.to_string()), ("m", m.to_string())]),
    }
}

fn how_often(minutes: u64) -> String {
    match minutes {
        0 => tr("After every turn").to_string(),
        60 => tr("Every hour").to_string(),
        1440 => tr("Once a day").to_string(),
        n => tf("Every {time}", &[("time", time(n))]),
    }
}

const PACE: Scale = Scale {
    min: 1,
    top: 1440,
    max: 1440,
    default: 0,
    zero: Zero::First,
    empty: || tr("every turn").to_string(),
    step: None,
    ticks: &[(0, false), (10, false), (60, false), (360, true), (1440, false)],
    say: how_often,
    short: |n| match n {
        0 => tr("every turn").to_string(),
        1440 => tr("a day").to_string(),
        n => time(n),
    },
    under: Some(how_often),
    unit: "minutes",
};

fn drawing(art: &'static [Mark]) -> impl IntoView {
    let bar = |width: u8| view! { <b style=format!("width: {width}%")></b> };
    let lines = art
        .iter()
        .map(|mark| match *mark {
            Asked(w) => view! { <span class="ca-l ca-r">{bar(w)}</span> }.into_any(),
            Answered(w) => view! { <span class="ca-l ca-a">{bar(w)}</span> }.into_any(),
            Row(w, color) => view! { <span class="ca-l"><i style=format!("background: {color}")></i>{bar(w)}</span> }.into_any(),
            Words => view! { <span class="ca-l ca-w">{bar(24)}{bar(18)}{bar(30)}</span> }.into_any(),
        })
        .collect_view();
    view! { <span class="ca" aria-hidden="true">{lines}</span> }
}

/// A choice of a few: tiles with a drawing where the ways have one, else
/// rows. The arrows move the keyboard and choose nothing, for a choice is
/// saved at once; `peek` is told what the pointer or the keyboard is on.
fn choice(
    label: &'static str,
    ways: &'static [Way],
    chosen: Signal<String>,
    busy: Signal<bool>,
    saving: Signal<bool>,
    pick: Callback<String>,
    peek: Option<RwSignal<Option<&'static str>>>,
) -> impl IntoView {
    let tiles = !ways[0].art.is_empty();
    let dom = |id: &str| format!("way-{id}");
    let look = move |at: Option<&'static str>| {
        if let Some(peek) = peek {
            peek.set(at);
        }
    };
    let rows = ways
        .iter()
        .enumerate()
        .map(|(at, way)| {
            let id = way.id;
            let on = move || chosen.with(|c| c == id);
            let key = move |ev: web_sys::KeyboardEvent| {
                let back = match ev.key().as_str() {
                    "ArrowDown" => false,
                    "ArrowUp" => true,
                    "ArrowRight" => rtl(),
                    "ArrowLeft" => !rtl(),
                    _ => return,
                };
                ev.prevent_default();
                let to = (at + if back { ways.len() - 1 } else { 1 }) % ways.len();
                focus(dom(ways[to].id));
            };
            let click = move |_| {
                if !busy.get_untracked() && !untrack(on) {
                    pick.run(id.to_string());
                }
            };
            view! {
                <button type="button" role="radio" id=dom(id) class="ch-r" class:ch-busy=move || on() && saving.get()
                    aria-checked=move || on().to_string()
                    tabindex=move || if on() { "0" } else { "-1" }
                    on:click=click on:keydown=key
                    on:mouseenter=move |_| look(Some(id)) on:focus=move |_| look(Some(id)) on:blur=move |_| look(None)
                >
                    {tiles.then(|| drawing(way.art))}
                    <span class="ch-m">
                        <span class="ch-dot">{move || (on() && saving.get()).then(|| view! { <span class="sx-ring"></span> })}</span>
                        <span class="ch-tx">
                            <span class="ch-n">{tr(way.name)}{(!way.tag.is_empty()).then(|| view! { " "<span class="ch-tag">{tr(way.tag)}</span> })}</span>
                            <span class="ch-note">{tr(way.note)}</span>
                        </span>
                    </span>
                    {(!way.cost.is_empty()).then(|| view! { <span class="ch-cost"><em>{tr("Costs")}</em>" "{tr(way.cost)}</span> })}
                </button>
            }
        })
        .collect_view();
    view! {
        <div class=if tiles { "ch-t" } else { "ch" } role="radiogroup" aria-label=tr(label) on:mouseleave=move |_| look(None)>
            {rows}
            {tiles.then(|| view! { <p class="ch-span">{tr(NOT_DRAWN)}</p> })}
        </div>
    }
}

const WRITER: &str = "/api/settings/writer";
const PACES: &str = "/api/settings/pace";
const START_CHARS: &str = "/api/settings/start-chars";
const HELPER: &str = "/api/settings/helper-commands";
const ARRIVAL: &str = "/api/settings/arrival";

#[component]
pub fn Writing(
    info: RwSignal<api::SettingsInfo>,
    reload: Callback<()>,
    agents: AgentList,
) -> impl IntoView {
    let shared = ctx();
    // The setting whose save is on its way.
    let saving = RwSignal::new(None::<&'static str>);
    let busy = Signal::derive(move || saving.with(Option::is_some));
    let just_saved = RwSignal::new(false);
    // What the last request said when it failed, under the part that asked.
    let failed = RwSignal::new(None::<(&'static str, String)>);
    // Sends one setting. `apply` puts it into what the page shows at once;
    // when it is refused, what was shown before comes back.
    let send = move |path: &'static str, body: Value, apply: Box<dyn FnOnce(&mut api::SettingsInfo)>| {
        if busy.get_untracked() {
            return;
        }
        saving.set(Some(path));
        just_saved.set(false);
        failed.set(None);
        let before = info.get_untracked();
        let mut body = body;
        body["token"] = Value::String(before.token.clone());
        info.update(apply);
        leptos::task::spawn_local(async move {
            if let Err(failure) = api::post_json::<Value>(path, &body).await {
                failed.set(Some((path, failure.sentence())));
                info.set(before);
            } else {
                just_saved.set(true);
                set_timeout(move || { just_saved.try_set(false); }, Duration::from_millis(1800));
                if path == WRITER {
                    // The instructions an agent was given may not fit any more.
                    agents.load();
                    crate::app::ask_status(shared.status);
                }
            }
            saving.set(None);
            reload.run(());
        });
    };
    let refused = move |path: &'static str| {
        move || {
            failed.get().filter(|(p, _)| *p == path).map(|(_, why)| view! {
                <p class="q-line" role="alert">{square(RED, false)}<span><span style=format!("color: {RED}")>{tf("Not saved: {why}", &[("why", why)])}</span>". "<span class="t2">{tr("What was set before still holds")}</span></span></p>
            })
        }
    };
    let writer = Signal::derive(move || info.with(|i| i.writer.name.clone()));
    let helpers = Signal::derive(move || info.with(|i| i.helper_commands.name.clone()));
    let arrival = move || info.with(|i| i.arrival);
    let pick_writer = Callback::new(move |name: String| {
        send(WRITER, json!({ "name": name }), Box::new(move |i| { i.writer.name = name; i.writer.problem = None }))
    });
    let pick_helpers = Callback::new(move |name: String| {
        send(HELPER, json!({ "name": name }), Box::new(move |i| { i.helper_commands.name = name; i.helper_commands.problem = None }))
    });
    let save_pace = Callback::new(move |minutes: u64| {
        send(PACES, json!({ "minutes": minutes }), Box::new(move |i| { i.pace.minutes = minutes; i.pace.problem = None }))
    });
    let save_start = Callback::new(move |chars: u64| {
        send(START_CHARS, json!({ "chars": chars }), Box::new(move |i| i.start_chars.value = chars))
    });
    let flip_arrival = move |_| {
        let on = !untrack(arrival);
        send(ARRIVAL, json!({ "on": on }), Box::new(move |i| i.arrival = on))
    };
    // Lines of the config that say nothing the program knows. They stand
    // together on top, for one of them may lie in the folded part.
    let odd = move || {
        info.with(|i| {
            [
                ("writer", &i.writer.problem, &i.writer.value, "Until you choose here, a model writes the records"),
                ("pace", &i.pace.problem, &i.pace.value, "Until you choose here, records are written after every turn"),
                ("helper_commands", &i.helper_commands.problem, &i.helper_commands.value, "Until you choose here, commands of helpers are kept in full"),
            ]
            .into_iter()
            .filter(|(_, problem, ..)| problem.is_some())
            .map(|(name, _, value, then)| view! {
                <p class="q-line">{square(AMBER, false)}<span>{tf("The settings file says “{line}”, which Quipu does not know", &[("line", format!("{name} = {value}"))])}". "<span class="t2">{tr(then)}</span></span></p>
            })
            .collect_view()
        })
    };
    // Only while it is true: the paragraph of Claude Code is behind.
    let install_again = Memo::new(move |_| {
        let space = info.with(|i| i.space.clone());
        writer.with(|w| w == "agent")
            && agents.info.with(|a| {
                a.agents.iter().any(|x| {
                    x.id == "claude-code" && x.repair.is_some() && !x.outdated_elsewhere(&space)
                })
            })
    });
    let peek = RwSignal::new(None::<&'static str>);
    let shown = Memo::new(move |_| {
        let id = peek.get().map_or_else(|| writer.get(), str::to_string);
        WRITERS.iter().find(|w| w.id == id).map_or("model", |w| w.id)
    });
    let preview = move || {
        let id = shown.get();
        let name = WRITERS.iter().find(|w| w.id == id).map_or("", |w| w.name);
        view! {
            <div class="wr-pvh"><span class="t2">{tr("What is kept of one piece of work")}</span><span class="t3">{tr(name)}</span></div>
            <ul>{kept(id).into_iter().map(|(color, kind, text, code)| view! {
                <li class="q-in">{square(color, false)}<span class="wr-k">{tr(kind)}</span>{if code { view! { <span class="mono" dir="ltr">{text}</span> }.into_any() } else { view! { <span>{tr(text)}</span> }.into_any() }}</li>
            }).collect_view()}</ul>
        }
    };
    let more = RwSignal::new(false);
    let folded = move || {
        let kept = match helpers.get().as_str() {
            "short" => tr("Helper commands: short"),
            "off" => tr("Helper commands: off"),
            _ => tr("Helper commands: full"),
        };
        let moving = if arrival() { tr("Memory on moving: on") } else { tr("Memory on moving: off") };
        format!("{kept} · {moving}")
    };
    view! {
        <section class="card wr" aria-label=tr("What is recorded, how often, and what agents are given")>
            <div class="wr-h">
                <span class="t3 mono" style="font-size: 12px">{tr("[ WRITING ]")}</span>
                <span class="t3" role="status" style="font-size: 12px">{move || if busy.get() { tr("Saving…") } else if just_saved.get() { tr("Saved") } else { "" }}</span>
            </div>
            {odd}
            {refused(WRITER)}
            <div class="wr-who">
                <div>
                    <h2 class="wr-q">{tr("Who writes the records")}</h2>
                    <p class="t2 wr-s">{tr("Holds from the next turn. Records already written stay")}</p>
                </div>
                {choice("Who writes the records", &WRITERS, writer, busy, Signal::derive(move || saving.get() == Some(WRITER)), pick_writer, Some(peek))}
                <Show when=move || install_again.get()>
                    <div class="q-line q-in wr-up" role="status">
                        {square(AMBER, false)}
                        <span style="flex: 1">{tr("Update Claude Code for the notes to work")}". "<span class="t2">{tr("Until then only conversations are kept")}</span>{move || agents.note.get().map(|why| view! { <span role="alert" style=format!("display: block; color: {RED}")>{why}</span> })}</span>
                        <button type="button" class="btn" disabled=move || agents.busy.with(Option::is_some) on:click=move |_| agents.install("claude-code")>{tr("Update")}</button>
                    </div>
                </Show>
                <div class="wr-pv">{preview}</div>
            </div>
            <div class="wr-sl">
                <div>
                    <Slider label="How often records are written" help="Rarer rounds read more turns at once, and records appear later. The end of a session does not wait" scale=PACE saved=Signal::derive(move || info.with(|i| i.pace.minutes)) busy=busy save=save_pace/>
                    {refused(PACES)}
                </div>
                <div>
                    <Slider label="Size of the memory block" help="What an agent is given when a session starts. A larger block has room for more of your rules, and every new session pays for it in tokens" scale=START saved=Signal::derive(move || info.with(|i| i.start_chars.value)) busy=busy save=save_start/>
                    {refused(START_CHARS)}
                </div>
            </div>
            <div class="wr-more">
                <button type="button" class="wr-mb" aria-expanded=move || more.get().to_string() on:click=move |_| more.update(|m| *m = !*m)>
                    <span style="font-weight: 500">{tr("More settings")}</span>
                    <span class="t3 wr-s">{folded}</span>
                    {chevron()}
                </button>
                <Show when=move || more.get()>
                    <div class="q-in wr-mo">
                        <div>
                            <h2 class="wr-q">{tr("Commands of helper agents that worked")}</h2>
                            <p class="t2 wr-s" style="margin-bottom: 8px">{tr("Failed commands, prompts, reports and changed files are always kept. Claude Code only")}</p>
                            {choice("Commands of helper agents that worked", &HELPERS, helpers, busy, Signal::derive(move || saving.get() == Some(HELPER)), pick_helpers, None)}
                            {refused(HELPER)}
                        </div>
                        <div class="wr-swr">
                            <div>
                                <h2 class="wr-q" id="wr-move">{tr("Memory on moving into a project")}</h2>
                                <p class="t2 wr-s">{tr("When a session moves into another project, the agent is given that project’s memory once, up to 1,600 characters. Each time costs tokens. Claude Code only")}</p>
                                {refused(ARRIVAL)}
                            </div>
                            <button type="button" role="switch" class="tg-sw" aria-checked=move || arrival().to_string() aria-labelledby="wr-move" on:click=flip_arrival><i></i></button>
                        </div>
                    </div>
                </Show>
            </div>
        </section>
    }
}
