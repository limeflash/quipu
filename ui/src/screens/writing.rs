//! Who writes the records of the space, how often, and what an agent is
//! given: a card of Settings. Every change is written at once.

use std::sync::LazyLock;

use leptos::prelude::*;
use serde_json::{Value, json};

use crate::api;
use crate::app::{Screen, ctx};
use crate::i18n::{tf, tn, tr};
use crate::screens::settings::AgentList;
use crate::screens::slider::{Scale, Slider};

const RED: &str = "#FF6B6B";
const AMBER: &str = "#F5C518";

/// One way to go, in the words of the page.
struct Way {
    /// As the config names it.
    id: &'static str,
    name: &'static str,
    does: &'static str,
    /// What it costs, then what is not kept. Empty for none.
    notes: &'static [&'static str],
}

const WRITERS: [Way; 4] = [
    Way {
        id: "model",
        name: "A model",
        does: "Turns each piece of work into decisions, lessons, fixes and a summary.",
        notes: &["Costs calls to the models on Models and cost."],
    },
    Way {
        id: "labels",
        name: "Conversations, with search words",
        does: "Keeps what was asked and answered, failed commands and changed files. A model only adds search words.",
        notes: &["Costs one short call for each exchange.", NOT_DRAWN],
    },
    Way {
        id: "agent",
        name: "Conversations, and the agent's own notes",
        does: "Keeps the same, calls no model. The working agent writes down what matters itself. An experiment.",
        notes: &[
            "Costs a little of the agent's own work. At most twelve notes per session, with Claude Code only. Start a new session for it to take effect.",
            NOT_DRAWN,
        ],
    },
    Way {
        id: "exchanges",
        name: "Conversations only",
        does: "Keeps what was asked and answered, failed commands and changed files. Calls no model.",
        notes: &["Costs nothing.", NOT_DRAWN],
    },
];
const NOT_DRAWN: &str = "Not kept: decisions, lessons and rules are not drawn from your work by themselves. What is recorded this way is not gone through again if you switch back.";

const HELPERS: [Way; 3] = [
    Way {
        id: "full",
        name: "Full",
        does: "The command and what it printed.",
        notes: &[],
    },
    Way {
        id: "short",
        name: "Short",
        does: "One line with the command. What it printed is not kept.",
        notes: &[],
    },
    Way {
        id: "off",
        name: "Off",
        does: "Nothing of it is kept.",
        notes: &[],
    },
];

const ARRIVALS: [Way; 2] = [
    Way {
        id: "off",
        name: "Off",
        does: "An agent has the memory of the project its session began in.",
        notes: &[],
    },
    Way {
        id: "on",
        name: "On",
        does: "When a session moves into another project, the agent is given that project's memory once, up to 1,600 characters. Each time costs tokens.",
        notes: &[],
    },
];

const START_MIN: u64 = 3200;
const START_MAX: u64 = 9000;
static START_STOPS: LazyLock<Vec<u64>> =
    LazyLock::new(|| (START_MIN..=START_MAX).step_by(100).collect());

fn start_scale() -> Scale {
    Scale {
        stops: &START_STOPS,
        min: START_MIN,
        max: START_MAX,
        default: START_MIN,
        empty: None,
        say: |n| {
            tf(
                "{n} characters, about {tokens} tokens",
                &[("n", crate::fmt::count(n)), ("tokens", crate::fmt::count(n / 4))],
            )
        },
        unit: "characters",
    }
}

const PACE: Scale = Scale {
    stops: &[0, 5, 10, 15, 20, 30, 45, 60, 90, 120, 180, 240, 360, 480, 720, 1440],
    min: 1,
    max: 1440,
    default: 0,
    empty: Some("off"),
    say: |n| match n {
        0 => tr("Off: after every turn").to_string(),
        n if n % 60 == 0 => tn("Every hour|Every {n} hours", n / 60),
        n => tn("Every minute|Every {n} minutes", n),
    },
    unit: "minutes",
};

/// A choice of a few, each with its sentence: radio buttons.
fn choice(
    label: &'static str,
    help: &'static str,
    group: &'static str,
    ways: &'static [Way],
    chosen: Signal<String>,
    busy: Signal<bool>,
    pick: Callback<String>,
) -> impl IntoView {
    let default = ways[0].id;
    view! {
        <fieldset class="ch">
            <legend>{tr(label)}</legend>
            {(!help.is_empty()).then(|| view! { <span class="t3" style="font-size: 12px">{tr(help)}</span> })}
            <div class="ch-list">
                {ways
                    .iter()
                    .map(|way| {
                        let id = way.id;
                        let on = move || chosen.with(|c| c == id);
                        view! {
                            <label class="ch-way" class:ch-on=on>
                                <input type="radio" name=group value=id prop:checked=on on:click=move |ev| if busy.get_untracked() { ev.prevent_default() } on:change=move |_| pick.run(id.to_string())/>
                                <span class="ch-text">
                                    <span><span style="font-weight: 500">{tr(way.name)}</span>{(id == default).then(|| view! { <span class="t3" style="font-size: 12px">{format!(" · {}", tr("default"))}</span> })}</span>
                                    <span class="t2" style="font-size: 12px">{tr(way.does)}</span>
                                    {way.notes.iter().map(|note| view! { <span class="t3" style="font-size: 12px">{tr(note)}</span> }).collect_view()}
                                </span>
                            </label>
                        }
                    })
                    .collect_view()}
            </div>
        </fieldset>
    }
}

/// A line of the config that says nothing the program knows.
fn odd(problem: impl Fn() -> Option<String> + Send + Sync + 'static) -> impl IntoView {
    move || {
        problem().map(|why| view! { <span role="alert" style=format!("font-size: 12px; color: {AMBER}; padding-bottom: 14px; display: block; overflow-wrap: anywhere")>{why}</span> })
    }
}

#[component]
pub fn Writing(
    info: RwSignal<api::SettingsInfo>,
    reload: Callback<()>,
    agents: AgentList,
) -> impl IntoView {
    let shared = ctx();
    let busy = RwSignal::new(false);
    // What the last request said when it failed, under the part that asked.
    let failed = RwSignal::new(None::<(&'static str, String)>);
    const WRITER: &str = "/api/settings/writer";
    // Sends one setting. `apply` puts it into what the page shows at once;
    // when it is refused, what was shown before comes back.
    let send = move |path: &'static str, body: Value, apply: Box<dyn FnOnce(&mut api::SettingsInfo)>| {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        failed.set(None);
        let before = info.get_untracked();
        let mut body = body;
        body["token"] = Value::String(before.token.clone());
        info.update(apply);
        leptos::task::spawn_local(async move {
            if let Err(failure) = api::post_json::<Value>(path, &body).await {
                failed.set(Some((path, failure.sentence())));
                info.set(before);
            } else if path == WRITER {
                // The instructions an agent was given may not fit any more.
                agents.load();
                crate::app::ask_status(shared.status);
            }
            busy.set(false);
            reload.run(());
        });
    };
    let said = move |path: &'static str| {
        move || {
            failed.get().filter(|(p, _)| *p == path).map(|(_, why)| view! {
                <span role="alert" style=format!("display: block; padding-bottom: 14px; font-size: 12px; color: {RED}")>{why}</span>
            })
        }
    };
    let writer = Signal::derive(move || info.with(|i| i.writer.name.clone()));
    let helpers = Signal::derive(move || info.with(|i| i.helper_commands.name.clone()));
    let arrival = Signal::derive(move || {
        if info.with(|i| i.arrival) { "on" } else { "off" }.to_string()
    });
    const PACES: &str = "/api/settings/pace";
    const START: &str = "/api/settings/start-chars";
    const HELPER: &str = "/api/settings/helper-commands";
    const ARRIVAL: &str = "/api/settings/arrival";
    let pick_writer = Callback::new(move |name: String| {
        send(WRITER, json!({ "name": name }), Box::new(move |i| i.writer.name = name))
    });
    let pick_helpers = Callback::new(move |name: String| {
        send(HELPER, json!({ "name": name }), Box::new(move |i| i.helper_commands.name = name))
    });
    let pick_arrival = Callback::new(move |name: String| {
        let on = name == "on";
        send(ARRIVAL, json!({ "on": on }), Box::new(move |i| i.arrival = on))
    });
    let save_pace = Callback::new(move |minutes: u64| {
        send(PACES, json!({ "minutes": minutes }), Box::new(move |i| i.pace.minutes = minutes))
    });
    let save_start = Callback::new(move |chars: u64| {
        send(START, json!({ "chars": chars }), Box::new(move |i| i.start_chars.value = chars))
    });
    // Only while it is true: the paragraph of Claude Code is behind.
    let install_again = move || {
        let space = info.with(|i| i.space.clone());
        writer.with(|w| w == "agent")
            && agents.info.with(|a| {
                a.agents.iter().any(|x| {
                    x.id == "claude-code" && x.repair.is_some() && !x.outdated_elsewhere(&space)
                })
            })
    };
    let uses_models = move || writer.with(|w| w == "model" || w == "labels");
    view! {
        <section class="card" style="padding: 0 20px">
            {crate::screens::settings::head("[ WRITING ]", "What is recorded, how often, and what agents are given")}
            {choice("Who writes the records", "Holds from the next turn. Records already written stay", "writer", &WRITERS, writer, busy.into(), pick_writer)}
            {odd(move || info.with(|i| i.writer.problem.clone()))}
            {said(WRITER)}
            <Show when=install_again>
                <span role="status" style=format!("display: block; padding-bottom: 14px; font-size: 12px; color: {AMBER}")>{tr("Then press Update for Claude Code above: its instructions change.")}</span>
            </Show>
            <Show when=uses_models>
                <button type="button" class="t2" on:click=move |_| shared.go(Screen::Models) style="display: block; margin-bottom: 14px; font-size: 12px">{tr("Models and cost →")}</button>
            </Show>
            <Slider label="How often records are written" help="Rarer rounds read more turns at once. Records appear later. The end of a session and a compacted conversation do not wait." scale=PACE saved=Signal::derive(move || info.with(|i| i.pace.minutes)) busy=busy save=save_pace/>
            {odd(move || info.with(|i| i.pace.problem.clone()))}
            {said(PACES)}
            <Slider label="Size of the memory block" help="What an agent is given when a session starts. A larger block has room for more of your rules (up to 4,000 characters); every new session pays for it in tokens." scale=start_scale() saved=Signal::derive(move || info.with(|i| i.start_chars.value)) busy=busy save=save_start/>
            {said(START)}
            {choice("Commands of helper agents that worked", "Failed commands, prompts, reports and changed files are always kept. Claude Code only", "helpers", &HELPERS, helpers, busy.into(), pick_helpers)}
            {odd(move || info.with(|i| i.helper_commands.problem.clone()))}
            {said(HELPER)}
            {choice("Memory on moving into a project", "Claude Code only", "arrival", &ARRIVALS, arrival, busy.into(), pick_arrival)}
            {said(ARRIVAL)}
        </section>
    }
}
