//! The overview of a space that holds no record yet: what to do now, and the
//! way of a session into the memory with what has happened on it so far. Every
//! mark comes from what Quipu reports, never from a click. It stays for the
//! first record, until the person opens the overview.

use leptos::prelude::*;
use serde_json::{Value, json};

use crate::api;
use crate::app::{Screen, Text, ask_status, ctx};
use crate::fmt;
use crate::i18n::{tf, tn, tr, tr_dyn};
use crate::screens::bits::{RED, focus, square};

const GREEN: &str = "#3DDC6E";
const ORANGE: &str = "#FF8A3D";
const WHITE: &str = "#F2F2F3";
const GREY: &str = "#85868C";
/// The memory's color on the way, and of its first square.
const BLUE: &str = "#4C8DFF";
/// The title: it gets the keyboard when what was clicked goes away.
const TITLE: &str = "first-title";
/// Squares of the small map: 14 in a row, 5 rows.
const CELLS: usize = 70;
/// The commands of the agents that start from a terminal.
const STARTS: [(&str, &str); 3] = [("Claude Code", "claude"), ("Codex", "codex"), ("OpenCode", "opencode")];

/// How the space's model stands.
#[derive(Debug, Clone, Default, PartialEq)]
enum Model {
    #[default]
    None,
    /// This one can answer.
    Ready(String),
    /// This one is connected and cannot.
    Silent(String),
    /// The space writes its records without one.
    NotNeeded,
}

/// What the screen is drawn from, and nothing else of the status.
#[derive(Debug, Clone, Default, PartialEq)]
struct Facts {
    space: String,
    model: Model,
    /// No store; or a store and whether this machine has its key.
    store: Option<bool>,
    waiting: u64,
    parked: u64,
    old_sessions: u64,
    records: u64,
}

impl Facts {
    fn of(s: &api::Status) -> Self {
        // `claude:claude-sonnet-5-6` is the service and the model.
        let name = |m: &api::Model| m.name.split_once(':').map_or(m.name.clone(), |(_, n)| n.to_string());
        let model = if s.modelless() {
            Model::NotNeeded
        } else if let Some(m) = s.models.iter().find(|m| m.usable()) {
            Model::Ready(name(m))
        } else {
            s.models.first().map_or(Model::None, |m| Model::Silent(name(m)))
        };
        Facts {
            space: s.space.clone(),
            model,
            store: s.sync.as_ref().map(|sync| sync.paired),
            waiting: s.capture.waiting as u64,
            parked: s.capture.parked as u64,
            old_sessions: s.queue.old_sessions,
            records: s.kept(),
        }
    }
}

/// How far the space has come.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Stage {
    Agent,
    Model,
    Silent,
    Session,
    Event,
    Record,
}

/// A command with a button that copies it.
fn command(words: Vec<String>, bright: Signal<bool>) -> impl IntoView {
    let copied = RwSignal::new(false);
    let text = words.join(" ");
    let copy = move |_| {
        let _ = window().navigator().clipboard().write_text(&text);
        copied.set(true);
        set_timeout(move || { copied.try_set(false); }, std::time::Duration::from_millis(1600));
    };
    view! {
        <div class="fs-cmd">
            <code>{words.into_iter().map(|w| view! { <span>{w}</span> }).collect_view()}</code>
            <button type="button" class="btn" class:q-pri=move || bright.get() on:click=copy>{move || if copied.get() { tr("Copied") } else { tr("Copy") }}</button>
        </div>
    }
}

fn icon(path: &'static str) -> impl IntoView {
    view! { <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d=path></path></svg> }
}

/// The head of a card on the way: its mark, its name, how it stands.
fn head(name: &'static str, mark: Signal<(&'static str, bool)>, word: Signal<&'static str>) -> impl IntoView {
    view! {
        <div class="fs-sh">
            {move || { let (color, hollow) = mark.get(); square(color, hollow) }}
            <h2>{name}</h2>
            <span>{move || word.get()}</span>
        </div>
    }
}

/// `sessions` is the overview's own list: a session in it means that an event
/// has arrived. `done` closes the screen.
#[component]
pub fn FirstRun(
    status: Memo<Option<api::Status>>,
    sessions: LocalResource<Result<api::Sessions, api::Failure>>,
    done: Callback<()>,
) -> impl IntoView {
    let shared = ctx();
    let facts = Memo::new(move |_| status.with(|s| s.as_ref().map(Facts::of).unwrap_or_default()));
    let lost = Memo::new(move |_| shared.status.with(|s| matches!(s, Some(Err(_)))));
    let agents = RwSignal::new(None::<api::AgentsInfo>);
    let busy = RwSignal::new(None::<String>);
    // The agent that could not be connected, by id and name, and why.
    let failed = RwSignal::new(None::<(String, String, String)>);
    // Why the list of agents could not be read.
    let unread = RwSignal::new(None::<String>);
    let more = RwSignal::new(false);

    let load = move || async move {
        match api::get::<api::AgentsInfo>("/api/agents").await {
            Ok(fresh) => {
                // One that was connected some other way no longer failed.
                failed.try_update(|f| {
                    let held = |id: &String| fresh.agents.iter().any(|a| &a.id == id && a.captures);
                    if f.as_ref().is_some_and(|(id, ..)| held(id)) {
                        *f = None;
                    }
                });
                unread.try_set(None);
                agents.try_set(Some(fresh));
            }
            // The line on the lost connection says it already.
            Err(api::Failure::NotAnswering) => {}
            Err(failure) => { unread.try_set(Some(tr_dyn(&failure.sentence()))); }
        }
    };
    // With every answer of the status: an agent may be connected, and its
    // first event worked off, while the page is open.
    let listed = Memo::new(move |before: Option<&bool>| {
        before == Some(&true)
            || sessions.with(|s| matches!(s, Some(Ok(s)) if !s.sessions.is_empty()))
    });
    Effect::new(move |_| {
        shared.status.track();
        if busy.get_untracked().is_none() {
            leptos::task::spawn_local(load());
        }
        sessions.refetch();
    });
    let connect = move |id: String, name: String| {
        let token = agents.with_untracked(|a| a.as_ref().map(|a| a.token.clone()).unwrap_or_default());
        busy.set(Some(id.clone()));
        failed.set(None);
        leptos::task::spawn_local(async move {
            let body = json!({ "token": token, "agent": id });
            let answer = api::post_json::<Value>("/api/agents/install", &body).await;
            if answer.is_ok() {
                load().await;
            }
            match answer {
                Ok(_) => focus(TITLE.to_string()),
                Err(api::Failure::NotAnswering) => ask_status(shared.status),
                Err(failure) => {
                    failed.try_set(Some((id, name, tr_dyn(&failure.sentence()))));
                    focus(TITLE.to_string());
                }
            }
            busy.try_set(None);
        });
    };

    let ready = Memo::new(move |_| agents.with(Option::is_some));
    let connected = Memo::new(move |_| agents.with(|a| a.as_ref().map(api::AgentsInfo::capturing).unwrap_or_default()));
    let model = Memo::new(move |_| facts.with(|f| f.model.clone()));
    // Once seen it stays so: an event that was worked off no longer waits.
    let arrived = Memo::new(move |before: Option<&bool>| {
        before == Some(&true) || listed.get() || facts.with(|f| f.waiting > 0)
    });
    let stage = Memo::new(move |_| {
        if facts.with(|f| f.records > 0) {
            return Stage::Record;
        }
        if connected.with(Vec::is_empty) {
            return Stage::Agent;
        }
        match model.get() {
            Model::None => Stage::Model,
            Model::Silent(_) => Stage::Silent,
            _ if arrived.get() => Stage::Event,
            _ => Stage::Session,
        }
    });
    // Records that came from another machine or an import are not this way's
    // first one: the overview is the place for them.
    Effect::new(move |_| {
        let foreign = connected.with(Vec::is_empty) || model.get() == Model::None;
        if ready.get() && foreign && facts.with(|f| f.records > 0) {
            done.run(());
        }
    });
    // The only session there is was set aside: no record comes of it.
    let aside = Memo::new(move |_| {
        stage.get() == Stage::Event && facts.with(|f| f.parked > 0 && f.waiting == 0)
    });
    let has_event = Memo::new(move |_| matches!(stage.get(), Stage::Event | Stage::Record));
    let has_record = Memo::new(move |_| stage.get() == Stage::Record);
    let starts = Memo::new(move |_| {
        connected.with(|c| c.iter().find_map(|name| STARTS.iter().find(|(n, _)| n == name).map(|(_, run)| *run)))
    });
    // The header says the same as the screen.
    Effect::new(move |_| {
        let word = match stage.get() {
            _ if !ready.get() => "",
            Stage::Agent => tr("No agent connected"),
            Stage::Model => tr("Sessions wait for a model"),
            Stage::Silent => tr("The model does not answer"),
            Stage::Session => tr("Waiting for the first session"),
            Stage::Event => tr("Waiting for the first record"),
            Stage::Record => "",
        };
        shared.first.set(word);
    });
    on_cleanup(move || shared.first.set(""));

    // The first record itself, once there is one.
    let record = LocalResource::new(move || {
        let there = has_record.get();
        async move {
            if !there {
                return None;
            }
            api::get::<api::Records>("/api/records?limit=1").await.ok()?.results.into_iter().next()
        }
    });
    let record = Memo::new(move |_| record.get().flatten());
    let record_project = Memo::new(move |_| record.with(|r| {
        r.as_ref().filter(|r| r.scope != "user" && !r.project.is_empty()).map(|r| fmt::project(&r.project))
    }));
    let session = Memo::new(move |_| sessions.with(|s| match s {
        Some(Ok(s)) => s.sessions.first().map(|s| (fmt::project(&s.project), s.last_at.as_deref().map(fmt::ago).unwrap_or_default())),
        _ => None,
    }));

    let title = Memo::new(move |_| match stage.get() {
        Stage::Agent => tr("Connect an agent").to_string(),
        Stage::Model => tr("Pick a model").to_string(),
        Stage::Silent => tr("The model cannot answer now").to_string(),
        Stage::Session => connected.with(|c| match c.as_slice() {
            [one] => tf("Start a session in {agent}", &[("agent", one.clone())]),
            _ => tr("Start a session in your agent").to_string(),
        }),
        Stage::Event if aside.get() => tr("The first session was set aside").to_string(),
        Stage::Event => tr("The first event has arrived").to_string(),
        Stage::Record => tr("The first record is written").to_string(),
    });
    let line = move || match stage.get() {
        Stage::Agent => tr("Nothing is captured without it. You can connect several").to_string(),
        Stage::Model => tr("It turns sessions into records. You can do this later: sessions are already kept").to_string(),
        Stage::Silent => tr("Sessions are kept and wait for it. The reason is on the Models screen").to_string(),
        Stage::Session => tr("As usual, in any project. This page checks every 20 seconds").to_string(),
        Stage::Event if aside.get() => tr("It could not be turned into a record. The next session is read as usual").to_string(),
        Stage::Event => tr("The record appears by itself. Keep working, you can close this page").to_string(),
        Stage::Record => record_project.get().map_or_else(
            || tr("The next session starts with it. From here it runs by itself").to_string(),
            |project| tf("The next session in {project} starts with it. From here it runs by itself", &[("project", project)]),
        ),
    };
    let act = move || {
        let (label, go): (_, Callback<()>) = match stage.get() {
            Stage::Model => (tr("Choose a model"), Callback::new(move |()| shared.go(Screen::Models))),
            Stage::Silent => (tr("Open Models"), Callback::new(move |()| shared.go(Screen::Models))),
            Stage::Record => (tr("Open Overview"), done),
            Stage::Session => {
                return starts.get().map(|run| {
                    command(vec![run.to_string()], Signal::derive(move || !lost.get())).into_any()
                });
            }
            _ => return None,
        };
        Some(view! { <button type="button" class="btn q-pri" disabled=move || lost.get() && !has_record.get() on:click=move |_| go.run(())>{label}</button> }.into_any())
    };

    let tiles = move || {
        let first = stage.get() == Stage::Agent;
        if has_record.get() || !(first || more.get()) {
            return None;
        }
        let list = agents.with(|a| a.as_ref().map(|a| a.agents.clone()).unwrap_or_default());
        let (working, missed, lost) = (busy.get(), failed.get().map(|f| f.0), lost.get());
        // One bright tile: the one that failed, else the first that is left.
        let main = (first && working.is_none() && !lost).then(|| {
            let left = || list.iter().filter(|a| !a.captures && a.elsewhere.is_none());
            left().find(|a| Some(&a.id) == missed.as_ref()).or_else(|| left().next()).map(|a| a.id.clone())
        }).flatten();
        let tiles = list.into_iter().map(|a| {
            if a.captures {
                return view! { <div class="fs-ag fs-on"><b>{a.name}</b><span>{square(GREEN, false)}{tr("Agent connected")}</span></div> }.into_any();
            }
            if let Some(space) = a.elsewhere {
                return view! { <div class="fs-ag fs-on"><b>{a.name}</b><span>{tf("Works for {space}", &[("space", space)])}</span></div> }.into_any();
            }
            let own = working.as_ref() == Some(&a.id);
            let bad = missed.as_ref() == Some(&a.id);
            let bright = main.as_ref() == Some(&a.id);
            let word = if own { tr("Connecting…") } else if bad { tr("Try again") } else { tr("Connect") };
            let (id, name) = (a.id, a.name.clone());
            view! {
                <button type="button" class="fs-ag" class:fs-main=bright class:fs-busy=own class:fs-bad=bad disabled=working.is_some() || lost on:click=move |_| connect(id.clone(), name.clone())>
                    <b>{a.name}</b><span>{own.then(|| view! { <span class="sx-ring"></span> })}{word}</span>
                </button>
            }.into_any()
        }).collect_view();
        Some(view! { <div class="fs-ags">{tiles}</div> })
    };
    let failure = move || {
        let connecting = failed.get().map(|(_, name, why)| tf("{agent} is not connected: {why}", &[("agent", name), ("why", why)]));
        connecting.or_else(|| unread.get())
    };
    let failure = move || failure().map(|text| {
        view! { <p class="fs-err" role="alert">{square(RED, false)}<span>{text}</span></p> }
    });
    // Codex captures nothing until its hooks are approved there, and nobody
    // but Codex knows whether they are.
    let codex = Memo::new(move |_| {
        !has_event.get() && agents.with(|a| a.as_ref().is_some_and(|a| a.agents.iter().any(|a| a.id == "codex" && a.captures)))
    });

    // The three places on the way.
    let has_agent = Memo::new(move |_| connected.with(|c| !c.is_empty()));
    let has_model = Memo::new(move |_| matches!(model.get(), Model::Ready(_) | Model::NotNeeded));
    let silent = Memo::new(move |_| matches!(model.get(), Model::Silent(_)));
    let reading = Memo::new(move |_| stage.get() == Stage::Event && !aside.get() && model.get() != Model::NotNeeded);
    let agent_mark = Signal::derive(move || if has_agent.get() { (GREEN, false) } else { (WHITE, true) });
    let agent_word = Signal::derive(move || match stage.get() {
        Stage::Agent => tr("now"),
        Stage::Session => tr("still waiting"),
        _ => tr("ready"),
    });
    let model_mark = Signal::derive(move || match model.get() {
        Model::Silent(_) => (ORANGE, false),
        Model::None => (if has_agent.get() { WHITE } else { GREY }, true),
        _ => (GREEN, false),
    });
    let model_word = Signal::derive(move || match model.get() {
        Model::Silent(_) => tr("no answer"),
        Model::None if has_agent.get() => tr("now"),
        Model::None => tr("next"),
        _ if reading.get() => tr("reading"),
        _ => tr("ready"),
    });
    let model_foot = Memo::new(move |_| {
        let waiting = facts.with(|f| f.waiting);
        match model.get() {
            Model::NotNeeded => (false, tr("Records are kept without a model").to_string()),
            Model::None if waiting > 0 && has_agent.get() => (false, tn("{n} event waits for a model|{n} events wait for a model", waiting)),
            Model::None if has_agent.get() => (false, tr("Turns sessions into records").to_string()),
            Model::None => (false, tr("Not chosen yet").to_string()),
            _ if reading.get() && waiting > 0 => (false, tn("{n} event waits its turn|{n} events wait their turn", waiting)),
            Model::Ready(name) | Model::Silent(name) => (true, name),
        }
    });
    let memory_mark = Signal::derive(move || match stage.get() {
        Stage::Record => (BLUE, false),
        Stage::Event => (WHITE, true),
        _ => (GREY, true),
    });
    let memory_word = Signal::derive(move || match stage.get() {
        Stage::Record => tr("first record"),
        Stage::Event => tr("still waiting"),
        _ => tr("next"),
    });
    let pick = move || {
        let label = match model.get() {
            Model::None if !has_agent.get() => tr("Choose"),
            Model::Ready(_) if !has_event.get() => tr("Change"),
            _ => return None,
        };
        Some(view! { <button type="button" class="q-link" disabled=move || lost.get() || busy.with(Option::is_some) on:click=move |_| shared.go(Screen::Models)>{label}</button> })
    };
    let add = move || {
        let left = agents.with(|a| a.as_ref().is_some_and(|a| a.agents.iter().any(|a| !a.captures && a.elsewhere.is_none())));
        (has_agent.get() && left && !has_record.get()).then(|| view! {
            <button type="button" class="q-link" aria-expanded=move || more.get().to_string() disabled=move || lost.get() on:click=move |_| more.update(|m| *m = !*m)>{move || if more.get() { tr("Show less") } else { tr("Add agent") }}</button>
        })
    };
    let bits = (0..18).map(|i| view! { <i style=format!("--n:{i}")></i> }).collect_view();
    let cells = (0..CELLS).map(|i| {
        let far = f64::hypot((i % 14) as f64, (i / 14) as f64);
        view! { <i class:fs-lit=move || facts.with(|f| (i as u64) < f.records) style=format!("--d:{far:.1}")></i> }
    }).collect_view();

    let old = move || {
        let (n, space) = facts.with(|f| (f.old_sessions, f.space.clone()));
        if n > 0 {
            view! {
                <section><h2>{tn("{n} old session is queued|{n} old sessions are queued", n)}</h2><p>{tr("They are read after the new ones, nothing to do")}</p></section>
            }.into_any()
        } else {
            let words = ["quipu", "import", "sessions", "claude"].map(String::from).into_iter();
            let words = words.chain([format!("--space {space}"), "--dry-run".to_string()]).collect();
            view! {
                <section>
                    <h2>{tr("Bring in past Claude Code sessions")}<span class="fs-tag">{tr("optional")}</span></h2>
                    <p>{tr("This only counts them. Without --dry-run it takes them in, which spends model calls")}</p>
                    {command(words, Signal::stored(false))}
                </section>
            }.into_any()
        }
    };
    let store = move || {
        let (store, space) = facts.with(|f| (f.store, f.space.clone()));
        match store {
            None => view! {
                <section>
                    <h2>{tr("A second computer")}<span class="fs-tag">{tr("optional")}</span></h2>
                    <p>{tr("Only needed if you work on two machines. Local only is a complete setup")}</p>
                    <button type="button" class="q-link fs-end" on:click=move |_| shared.go(Screen::Storage)>{tr("Connect a store")}</button>
                </section>
            }.into_any(),
            Some(true) => view! {
                <section><h2>{tr("A second computer")}</h2><p>{tr("A store is connected, and this machine has its key")}</p></section>
            }.into_any(),
            Some(false) => {
                let pair = |what: &str| command(vec![format!("quipu pair {what}"), format!("--space {space}")], Signal::stored(false));
                view! {
                    <section>
                        <h2>{tr("The store is connected, this machine has no key yet")}</h2>
                        <p>{tr("Without the key the records cannot be read here")}</p>
                        <div class="fs-two"><div><span>{tr("This is the first machine")}</span>{pair("show")}</div><div><span>{tr("The key is on another machine")}</span>{pair("join")}</div></div>
                    </section>
                }.into_any()
            }
        }
    };
    // Each is drawn again only when what it says changes.
    let old_facts = Memo::new(move |_| facts.with(|f| (f.old_sessions, f.space.clone())));
    let store_facts = Memo::new(move |_| facts.with(|f| (f.store, f.space.clone())));

    view! {
        <div class="q"><div class="fs">
            <Show when=move || lost.get()>
                <section class="fs-lost" role="status">
                    {square(RED, false)}
                    <p>{tr("This page lost Quipu. It shows what was known last")}</p>
                    {command(vec!["quipu ui".to_string(), format!("--space {}", facts.with_untracked(|f| f.space.clone()))], Signal::stored(false))}
                </section>
            </Show>
            <Show when=move || !ready.get()>
                <section class="card fs-hero fs-load" aria-busy="true">
                    <div class="fs-do"><div><h1 class="q-sr">{tr("Loading")}</h1><i style="width:280px;height:24px"></i><i style="width:400px"></i></div></div>
                    {failure}
                    <div class="fs-ags">{(0..5).map(|_| view! { <i class="fs-ag"></i> }).collect_view()}</div>
                    <div class="fs-path"><i class="fs-st"></i><b></b><i class="fs-st"></i><b></b><i class="fs-st"></i></div>
                </section>
            </Show>
            <section class="card fs-hero" class:fs-fresh=move || has_record.get() aria-labelledby=TITLE hidden=move || !ready.get()>
                <div class="fs-do"><div><h1 id=TITLE tabindex="-1">{move || title.get()}</h1><p>{line}</p></div>{act}</div>
                {tiles}
                {failure}
                <Show when=move || codex.get()><p class="fs-note">{square("currentColor", true)}{tr("Codex asks to approve the new hooks the first time you open it. Until you approve them nothing is captured from Codex.")}</p></Show>
                <ol class="fs-path">
                    <li class="fs-st" class:fs-now=move || matches!(stage.get(), Stage::Agent | Stage::Session)>
                        {head(tr("Agent session"), agent_mark, agent_word)}
                        <div class="fs-obj"><div class="fs-term">
                            <p>"$ "{move || starts.get()}<Show when=move || !has_event.get()><i></i></Show></p>
                            {move || has_event.get().then(|| session.get()).flatten().map(|(project, when)| view! { <p class="fs-in"><b>{project}</b></p><p class="fs-in fs-late">{when}</p> })}
                        </div></div>
                        <div class="fs-ft"><span>{move || if has_agent.get() { connected.with(|c| c.join(", ")) } else { tr("No agent connected").to_string() }}</span>{add}</div>
                    </li>
                    <li class="fs-cord" class:fs-open=move || has_agent.get() class:fs-go=move || has_event.get() aria-hidden="true"><i></i></li>
                    <li class="fs-st" class:fs-now=move || matches!(stage.get(), Stage::Model | Stage::Silent | Stage::Event) class:fs-wait=move || stage.get() == Stage::Agent && !has_model.get() && !silent.get()>
                        {head(tr("Model"), model_mark, model_word)}
                        <div class="fs-obj"><div class="fs-turn" class:fs-ev=move || has_event.get() class:fs-rec=move || has_record.get() class:fs-off=move || model.get() == Model::NotNeeded aria-hidden="true"><span>{bits}</span>{icon("M5 12h14M13 6l6 6-6 6")}<b></b></div></div>
                        <div class="fs-ft"><span class:mono=move || model_foot.get().0>{move || model_foot.get().1}</span>{pick}</div>
                    </li>
                    <li class="fs-cord" class:fs-open=move || has_agent.get() && has_model.get() class:fs-go=move || has_record.get() class:fs-blue=move || has_record.get() aria-hidden="true"><i></i></li>
                    <li class="fs-st" class:fs-now=move || has_record.get() class:fs-wait=move || !has_record.get()>
                        {head(tr("Memory"), memory_mark, memory_word)}
                        <div class="fs-obj"><div class="fs-grid" aria-hidden="true">{cells}</div></div>
                        <div class="fs-ft"><span>{move || if has_record.get() { fmt::counted("{n} record|{n} records", facts.with(|f| f.records)) } else { tr("One square, one record").to_string() }}</span>{move || record_project.get().map(|p| view! { <span>{p}</span> })}</div>
                    </li>
                </ol>
                <div class="fs-loop" class:fs-rec=move || has_record.get()>
                    <i></i><Show when=move || has_record.get()><i class="fs-back"></i></Show>
                    <svg width="16" height="10" viewBox="0 0 16 10" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3.5 7L8 2.5 12.5 7"></path></svg>
                    <p>{move || if has_record.get() { tr("The next session already remembers this") } else { tr("The next session starts with these records") }}</p>
                </div>
            </section>
            {move || record.get().map(|r| {
                let place = if r.scope == "user" || r.project.is_empty() { String::new() } else { format!(" · {}", fmt::project(&r.project)) };
                view! {
                    <section class="card fs-one">
                        <span class="fs-k">{square(BLUE, false)}{fmt::kind_name(&r.kind)}{place}" · "{fmt::ago(&r.written_at)}</span>
                        <h2><Text text=r.title/></h2>
                        <p class="t2"><Text text=r.what/></p>
                    </section>
                }
            })}
            <Show when=move || ready.get() && !has_record.get()>
                <div class="fs-opt">
                    {move || { old_facts.track(); untrack(old) }}
                    {move || { store_facts.track(); untrack(store) }}
                </div>
            </Show>
            <span class="q-sr" aria-live="polite">{move || ready.get().then(|| title.get())}</span>
        </div></div>
    }
}
