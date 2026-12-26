//! Models and their call usage: the chain with its rows, the form that adds
//! a model, the day-by-day calls and the keys the models need.
use crate::screens::bits::{AMBER, RED, focus, square};
use crate::screens::limit_hint;
use crate::screens::model_ops::{AddForm, EditForm, Ops, effort_of};
use crate::{
    api,
    app::{Failed, ctx},
    fmt,
    i18n::{tf, tr},
};
use leptos::prelude::*;
use std::collections::BTreeMap;

/// The note above the chain, about what no row of it can say: its color and
/// its sentence. Only the models that are in use count: one
/// switched off by hand is not a backup.
fn chain_note(models: &[api::Model], waiting: usize) -> Option<(&'static str, String)> {
    if models.is_empty() {
        return None;
    }
    if !models.iter().any(api::Model::usable) {
        return Some((
            RED,
            tf(
                "No model can be reached. {n} captured events are waiting, and nothing is lost",
                &[("n", fmt::count(waiting as u64))],
            ),
        ));
    }
    let on = models.iter().filter(|m| m.state != "switched_off").count();
    // That the main one is down and a backup writes is said in their rows.
    (on == 1).then(|| {
        (
            AMBER,
            tr("There is no backup. If this model stops answering, sessions wait until it is back")
                .to_string(),
        )
    })
}

/// The provider's name as the design writes it under a model.
pub(crate) fn provider(kind: &str) -> String {
    match kind {
        "ollama" => "Ollama Cloud".to_string(),
        "ollama-local" => tr("Ollama on this computer").to_string(),
        "opencode" => "OpenCode Go".to_string(),
        "codex" => "Codex".to_string(),
        "claude" => "Claude".to_string(),
        other => other.to_string(),
    }
}

const GREEN: &str = "#3DDC6E";
const GREY: &str = "#9A9BA1";

/// What stands before the state of a model: a square of a color, full or
/// hollow, or the pause of one that rests by its own limit.
#[derive(Clone, Copy, PartialEq)]
enum Mark {
    Full(&'static str),
    Hollow(&'static str),
    Rest,
}

/// The line under a model's name: its mark, the color of its words, and the
/// words. A usage limit of the provider is told apart from the person's own.
fn state(p: &Placed) -> (Mark, &'static str, String) {
    let m = &p.model;
    let who = provider(m.name.split(':').next().unwrap_or(""));
    let next = m.until.as_deref().map(fmt::clock);
    if m.detail.contains("by hand") {
        return (Mark::Hollow(GREY), GREY, tr("Switched off by you").to_string());
    }
    if let Some(a) = m.locked() {
        let word = crate::screens::access_hint::word(a);
        return (Mark::Hollow(RED), RED, format!("{word} · {who}"));
    }
    if let Some(limit) = &m.limit {
        return (Mark::Hollow(AMBER), AMBER, format!("{} · {who}", limit_hint::spent(limit)));
    }
    let time = |form, time: String| tf(form, &[("time", time)]);
    match (m.state.as_str(), next) {
        ("ready", _) if p.main_down && p.rank == Some(1) => {
            (Mark::Full(GREEN), GREY, format!("{} · {who}", tr("Writing the records now")))
        }
        ("ready", _) => (Mark::Full(GREEN), GREY, format!("{} · {who}", tr("Ready"))),
        ("waiting", Some(t)) if m.resting => {
            (Mark::Rest, GREY, format!("{} · {}", time("Resting until {time}", t), tr("your own limit")))
        }
        ("waiting", next) => {
            let word = limit_hint::error_word(&m.detail).unwrap_or_else(|| match next {
                Some(t) => time("Not answering, next try {time}", t),
                None => tr("Not answering").to_string(),
            });
            (Mark::Full(RED), RED, format!("{word} · {who}"))
        }
        (_, Some(t)) => (Mark::Hollow(GREY), GREY, time("Switched off, next try {time}", t)),
        (_, None) => (Mark::Hollow(GREY), GREY, tr("Switched off").to_string()),
    }
}

/// One count at the side of a row: "20 of 20" with its bar, "4 · no limit"
/// without one, or the time until a spent limit is back.
struct Meter {
    label: &'static str,
    value: String,
    of: String,
    /// The part that is filled, 0 to 100.
    bar: Option<u64>,
    color: &'static str,
    tip: String,
}

fn meters(p: &Placed) -> Vec<Meter> {
    let m = &p.model;
    let part = |n: u64, of: u64| (n.min(of) * 100).checked_div(of).unwrap_or(0);
    let spent = m.limit.as_ref().filter(|_| m.locked().is_none());
    if let Some((limit, resets)) = spent.and_then(|l| Some((l, l.resets_at.as_ref()?))) {
        let gone = limit.seconds.saturating_sub(fmt::until(resets));
        return vec![Meter {
            label: tr("Resets in"),
            value: fmt::left(resets),
            of: String::new(),
            bar: (limit.seconds > 0).then(|| part(gone, limit.seconds)),
            color: AMBER,
            tip: fmt::date_time(resets),
        }];
    }
    let count = |label, used: usize, most: Option<usize>| Meter {
        label,
        value: used.to_string(),
        of: match most {
            Some(n) => tf("of {limit}", &[("limit", n.to_string())]),
            None => format!("· {}", tr("no limit")),
        },
        bar: most.map(|n| part(used as u64, n as u64)),
        color: if m.resting { "#5C5D63" } else { "#C9CACE" },
        tip: String::new(),
    };
    let some = |n: Option<usize>| n.filter(|n| *n != 0);
    let mut all = vec![count(tr("This hour"), m.calls_this_hour, some(m.hourly_limit))];
    // The day shows only where it has a limit.
    if let Some(most) = some(m.daily_limit) {
        all.push(count(tr("24 hours"), m.calls_today, Some(most)));
    }
    all
}

/// `kind:model` as a row writes it. Ollama on this computer is told from its
/// cloud by the line below.
pub(crate) fn title(kind: &str, model: &str) -> String {
    let kind = if kind == "ollama-local" { "ollama" } else { kind };
    format!("{kind} {model}")
}

fn icon(path: &'static str) -> impl IntoView {
    view! {
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d=path></path></svg>
    }
}

/// One model of the chain. The row stands for as long as its model is in the
/// list: an answer that arrives changes its words only, and the keyboard
/// keeps its place.
#[component]
fn Row(name: String, ops: Ops) -> impl IntoView {
    let status = ctx().status;
    let accent = ctx().accent();
    let name = StoredValue::new(name);
    let at = Memo::new(move |_| name.with_value(|n| placed(status, n)));
    let rank = Memo::new(move |_| at.with(|p| p.as_ref().and_then(|p| p.rank)));
    let on = move || rank.get().is_some();
    // Its place in the config's list, which the buttons move, and its line.
    let line = Memo::new(move |_| {
        ops.chain.with(|c| {
            let at = name.with_value(|n| c.lines.iter().position(|l| l.name == *n))?;
            Some((at, c.lines[at].clone()))
        })
    });
    let place = move || line.with(|l| l.as_ref().map(|(at, _)| *at));
    let count = move || ops.chain.with(|c| c.lines.len());
    let open = Memo::new(move |_| ops.editing.with(|e| name.with_value(|n| e.as_ref() == Some(n))));
    let trying = Memo::new(move |_| ops.trying.with(|t| name.with_value(|n| t.contains(n))));
    let said = Memo::new(move |_| ops.said.with(|s| name.with_value(|own| s.iter().find(|(n, ..)| n == own).map(|(_, ok, text)| (*ok, text.clone())))));
    let saved = Memo::new(move |_| ops.saved.with(|s| name.with_value(|n| s.as_ref() == Some(n))));
    // The page writes a line anew when it changes one, so a line whose options
    // it may not write is changed in the config file.
    let hand = Memo::new(move |_| line.with(|l| l.as_ref().is_some_and(|(_, l)| l.custom)));
    let edit_tip = move || {
        if hand.get() {
            tr("Its options were set by hand in the config file. Change it there")
        } else {
            tr("Change the model")
        }
    };
    // What the row is called: while its form is open, what it will be called.
    let shown = Memo::new(move |_| {
        if let Some(draft) = ops.draft.get().filter(|_| open.get()) {
            return draft;
        }
        let own = name.get_value();
        let (kind, model) = own.split_once(':').unwrap_or(("", &own));
        let effort = line.with(|l| l.as_ref().map(|(_, l)| effort_of(&l.text)).unwrap_or_default());
        (title(kind, model), effort, false)
    });
    let role = move || match rank.get() {
        None => None,
        Some(0) => Some(tr("main").to_string()),
        Some(n) => Some(tf("backup {n}", &[("n", n.to_string())])),
    };
    let under = move || {
        let (mark, color, text) = if trying.get() {
            (Mark::Hollow(GREY), GREY, tr("Trying…").to_string())
        } else if let Some((ok, text)) = said.get() {
            let spent = at.with(|p| p.as_ref().is_some_and(|p| p.model.limit.is_some()));
            match limit_hint::error_word(&text) {
                _ if ok => (Mark::Full(GREEN), GREY, text),
                _ if spent => (Mark::Hollow(AMBER), AMBER, tr("Checked, still over the limit").to_string()),
                Some(word) => (Mark::Full(RED), RED, word),
                None => (Mark::Full(RED), RED, text),
            }
        } else if saved.get() {
            (Mark::Hollow(GREY), GREY, tr("Saved, not tried yet").to_string())
        } else if hand.get() {
            let (mark, ..) = at.with(|p| p.as_ref().map(state))?;
            (mark, GREY, tr("Has options set by hand, kept as they are").to_string())
        } else {
            at.with(|p| p.as_ref().map(state))?
        };
        let mark = match mark {
            Mark::Rest => view! { <span class="md-rest"><svg width="10" height="10" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3.4" stroke-linecap="round" aria-hidden="true"><path d="M8 5v14M16 5v14"></path></svg></span> }.into_any(),
            Mark::Full(color) => square(color, false).into_any(),
            Mark::Hollow(color) => square(color, true).into_any(),
        };
        Some(view! { <div class="md-st" style=format!("color: {color}")>{mark}<span>{text}</span></div> })
    };
    let use_now = move || {
        at.with(|p| p.as_ref().map(meters)).map(|all| {
            all.into_iter()
                .map(|m| {
                    view! {
                        <div title=m.tip>
                            <div class="md-mh"><span>{m.label}</span><span><b>{m.value}</b>" "{m.of}</span></div>
                            {m.bar.map(|part| view! { <span class="md-bar" aria-hidden="true"><i style=format!("width:{part}%;background:{}", m.color)></i></span> })}
                        </div>
                    }
                })
                .collect_view()
        })
    };
    // The note under the row: what to do about a model that cannot answer.
    // Not while a try is on its way or the line is being changed.
    let note = move || {
        if trying.get() || open.get() {
            return None;
        }
        let said = said.get();
        let Placed { model: m, rank, more, .. } = at.get()?;
        let own = name.get_value();
        let who = provider(own.split(':').next().unwrap_or(""));
        if let Some(access) = m.locked() {
            return said.is_none().then(|| crate::screens::access_hint::hint(access.clone(), who, None).into_any());
        }
        match said {
            Some((true, _)) => None,
            // A probe that failed on its own: nothing waits for it.
            Some((false, said)) if m.limit.is_none() => {
                let text = tr("The check failed. This is what came back").to_string();
                Some(limit_hint::hint(ops, own, text, None, String::new(), &said).into_any())
            }
            _ => {
                let by_hand = m.detail.contains("by hand");
                let failing = !by_hand && !m.resting && m.state != "ready" && !m.detail.is_empty();
                failing.then(|| {
                    let text = limit_hint::sentence(&m, &who, more && rank.is_some());
                    let link = m.limit.as_ref().map(|l| l.link.clone()).unwrap_or_default();
                    limit_hint::hint(ops, own, text, m.failed_at.clone(), link, &m.detail).into_any()
                })
            }
        }
    };
    let id = move |what: &str| name.with_value(|n| format!("md-{what}-{n}"));
    // A button that moves the line. At the end of the list it does nothing and
    // says so, and does not throw the keyboard off the row.
    let order = move |what: &'static str, word: &'static str, path: &'static str, dead: Signal<bool>, go: Callback<usize>| {
        view! {
            <button type="button" class="icn" class:rmi=what == "rm" id=id(what) aria-label=tr(word) title=tr(word) aria-disabled=move || dead.get().to_string()
                on:click=move |_| {
                    if let Some(at) = untrack(place).filter(|_| !dead.get_untracked() && !ops.busy.get_untracked()) {
                        ops.hold.set(Some(id(what)));
                        go.run(at);
                    }
                }
            >{icon(path)}</button>
        }
    };
    let remove = Callback::new(move |at: usize| {
        // The keyboard goes to the row that takes its place.
        let next = ops.chain.with_untracked(|c| {
            let near = c.lines.get(at + 1).or_else(|| c.lines.get(at.checked_sub(1)?))?;
            Some(format!("md-pen-{}", near.name))
        });
        ops.hold.set(next);
        ops.remove(at);
    });
    let edit = move |_| {
        if open.get_untracked() {
            ops.close();
        } else {
            ops.editing.set(Some(name.get_value()));
            focus("md-model".to_string());
        }
    };
    view! {
        <li class="md-row" class:md-op=move || open.get() class:md-off=move || !on()>
            <div class="md-r">
                <span class="md-n mono" style=move || if rank.get() == Some(0) { format!("background: {accent}; color: #0E0F11") } else { String::new() }>{move || rank.get().map_or("–".to_string(), |n| (n + 1).to_string())}</span>
                <div class="md-w">
                    <div class="md-name">
                        <span class="md-nm mono" title=move || line.with(|l| l.as_ref().map(|(_, l)| l.text.clone())) style=move || if shown.with(|s| s.2) { format!("color: {accent}") } else { String::new() }>{move || shown.with(|s| s.0.clone())}</span>
                        {move || Some(shown.with(|s| s.1.clone())).filter(|w| !w.is_empty()).map(|word| view! { <span class="md-ef mono" title=tr("Effort")>{word}</span> })}
                        <button type="button" class="icn md-pen" id=id("pen") disabled=move || hand.get() || line.with(Option::is_none) aria-expanded=move || open.get().to_string() title=edit_tip aria-label=edit_tip on:click=edit>
                            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 20l1-4L16 5l3 3L8 19z"></path></svg>
                        </button>
                        <span class="md-role" style=move || if rank.get() == Some(0) { format!("color: {accent}") } else { String::new() }>{role}</span>
                    </div>
                    {under}
                </div>
                <div class="md-mt">{use_now}</div>
                <div class="md-a">
                    <div class="md-ord">
                        {order("top", "Make main", "M5 4h14M12 20V9M7 13l5-5 5 5", Signal::derive(move || !rank.get().is_some_and(|n| n > 0)), Callback::new(move |_| ops.make_main(name.get_value())))}
                        {order("up", "Move up", "M12 19V6M6 12l6-6 6 6", Signal::derive(move || place().is_none_or(|at| at == 0)), Callback::new(move |at| ops.move_by(at, true)))}
                        {order("down", "Move down", "M12 5v13M6 12l6 6 6-6", Signal::derive(move || place().is_none_or(|at| at + 1 == count())), Callback::new(move |at| ops.move_by(at, false)))}
                        {order("rm", "Remove", "M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13", Signal::derive(move || place().is_none()), remove)}
                    </div>
                    <button type="button" class="btn md-p" aria-disabled=move || ops.busy.get().to_string() on:click=move |_| ops.probe(Some(name.get_value()))>{tr("Probe")}</button>
                    <button type="button" role="switch" class="tg-sw" aria-checked=move || on().to_string() aria-label=tf("Use {model}", &[("model", name.with_value(|n| n.split_once(':').map_or(n.clone(), |(_, m)| m.to_string())))]) on:click=move |_| ops.switch(name.get_value(), !untrack(on))><i></i></button>
                </div>
            </div>
            {note}
            {move || open.get().then(|| view! { <EditForm ops=ops/> })}
        </li>
    }
}

/// A model of the status and where it stands.
#[derive(Clone, PartialEq)]
struct Placed {
    model: api::Model,
    /// Its place among the models in use (the main one is 0); `None` when it
    /// is switched off.
    rank: Option<usize>,
    /// The main model is not answering.
    main_down: bool,
    /// Another model in use follows it.
    more: bool,
}

fn placed(
    status: RwSignal<Option<Result<api::Status, api::Failure>>>,
    name: &str,
) -> Option<Placed> {
    status.with(|s| {
        let models = &s.as_ref()?.as_ref().ok()?.models;
        let at = models.iter().position(|m| m.name == name)?;
        // A model switched off by hand has no place in the order of the others.
        let on = |m: &api::Model| m.state != "switched_off";
        Some(Placed {
            rank: on(&models[at]).then(|| models[..at].iter().filter(|m| on(m)).count()),
            main_down: models.iter().find(|m| on(m)).is_some_and(|m| !m.usable()),
            more: on(&models[at]) && models[at + 1..].iter().any(on),
            model: models[at].clone(),
        })
    })
}

#[component]
pub fn Models() -> impl IntoView {
    let ops = Ops::new();
    let status = ctx().status;
    // The rows are kept by name: a status that arrives while a model's line is
    // being changed redraws the row and leaves the form under it alone.
    let names = Memo::new(move |_| {
        let mut names: Vec<String> = Vec::new();
        status.with(|s| {
            if let Some(Ok(s)) = s {
                for m in &s.models {
                    if !names.contains(&m.name) {
                        names.push(m.name.clone());
                    }
                }
            }
        });
        names
    });
    let calls = LocalResource::new(|| async { api::get::<api::Calls>("/api/calls").await });
    // A row that was moved, or a model that took a new name, has its place in
    // the page once the list is drawn again: then the keyboard goes to it.
    Effect::new(move |_| {
        names.track();
        if let Some(id) = ops.hold.get_untracked() {
            ops.hold.set(None);
            focus(id);
        }
    });
    let modelless = Memo::new(move |_| status.with(|s| matches!(s, Some(Ok(s)) if s.modelless())));
    view! { <div style="flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 16px"><section class="card" style="padding: 20px; display: flex; flex-direction: column; gap: 16px">
    <div class="q md">
        <div class="md-top">
            <div><h1>{tr("Models and cost")}</h1><p class="t2">{tr("A model turns each captured session into records. They are tried from the top down until one answers")}</p></div>
            <Show when=move || !modelless.get()><button type="button" class="btn" aria-disabled=move || ops.busy.get().to_string() on:click=move |_| ops.probe(None)>{move || if ops.probing_all.get() { tr("Probing") } else { tr("Probe all") }}</button></Show>
        </div>
        <span class="q-sr" role="status">{move || ops.saved.with(Option::is_some).then(|| tr("Saved, not tried yet"))}</span>
        {move || status.get().map(|r| match r { Err(f) => view! { <Failed failure=f/> }.into_any(), Ok(s) => {
            let empty = s.models.is_empty() && !s.modelless();
            let note = chain_note(&s.models, s.capture.waiting);
            view! {
                {note.map(|(color, text)| view! { <p class="md-say q-line" role="status">{square(color, false)}<span>{text}</span></p> })}
                {empty.then(|| view! { <div class="md-none"><span>{tr("No model yet")}</span><p class="t2">{tr("Sessions are captured but not turned into records. Add the first model below")}</p></div> })}
            }.into_any()
        } })}
        <Show when=move || modelless.get()><crate::screens::model_ops::Unused ops=ops/></Show>
        <ol>
            <For each=move || names.get() key=|name| name.clone() children=move |name: String| {
                let after = name.clone();
                view! {
                    <Row name=name ops=ops/>
                    {move || placed(status, &after).is_some_and(|p| p.more).then(|| view! { <li class="md-if mono" aria-hidden="true"><i></i>{tr("if it does not answer")}</li> })}
                }
            }/>
        </ol>
    </div>
    <crate::screens::model_second::SecondOpinion ops=ops/>
    <AddForm ops=ops/>
    </section>
    {move || calls.get().map(|r| match r { Err(f) => view!{<Failed failure=f/>}.into_any(), Ok(c) => { let main = ctx().status.with(|s| s.as_ref().and_then(|s| s.as_ref().ok()).and_then(|s| s.models.iter().find(|m| m.role == "main")).map(|m| m.name.clone())).unwrap_or_default(); let today = (js_sys::Date::now() / 86400000.0).floor() as i64; let mut cols = vec![(0u64,0u64);30]; let mut providers = BTreeMap::<String,(u64,u64,u64,u64)>::new(); for d in c.days { let day = (js_sys::Date::parse(&d.day) / 86400000.0).floor() as i64; let i = day - today + 29; if (0..30).contains(&i) { let col = &mut cols[i as usize]; if d.backend == main { col.0 += d.calls; } else { col.1 += d.calls; } } let v = providers.entry(d.backend.split(':').next().unwrap_or("").to_string()).or_default(); v.0 += d.calls; v.1 += d.input_tokens; v.2 += d.output_tokens; v.3 += d.cached_tokens; } let max = cols.iter().map(|(a,b)| a+b).max().unwrap_or(0); let scale = 4u64.max(max.div_ceil(11)); let total: u64 = providers.values().map(|v| v.0).sum(); let first = js_sys::Date::new(&(((today-29) as f64 * 86400000.0).into())).to_iso_string().as_string().unwrap_or_default(); view!{<section class="card" style="padding: 20px; display: flex; flex-direction: column; gap: 12px"><div style="display: flex; align-items: baseline; gap: 10px"><span class="t3 mono" style="font-size: 12px">{tr("[ CALLS PER DAY, 30 DAYS ]")}</span><span class="t2" style="margin-left: auto; display: flex; align-items: center; gap: 8px"><span style="width: 8px; height: 8px; border-radius: 2px; background: #4C8DFF"></span>{tr("main")}<span style="width: 8px; height: 8px; border-radius: 2px; background: #FF8A3D; margin-left: 8px"></span>{tr("backups")}</span></div><div aria-hidden="true" style="display: grid; grid-template-columns: repeat(30, minmax(0, 1fr)); gap: 4px; align-items: end; height: 96px">{cols.into_iter().enumerate().map(|(d,(a,b))| { let n = (a+b).div_ceil(scale); let main_n = if a+b == 0 {0} else { ((n as f64 * a as f64 / (a+b) as f64).round() as u64).min(n) }; view!{<div style="display: flex; flex-direction: column-reverse; align-items: center; gap: 3px">{(0..n).map(|k| view!{<span class="px" style=format!("width:100%;max-width:14px;height:6px;border-radius:2px;background:{};animation-delay:{}ms", if k < main_n {"#4C8DFF"} else {"#FF8A3D"}, d*18+k as usize*30)></span>}).collect_view()}</div>} }).collect_view()}</div><div class="t3 mono" style="display: flex; justify-content: space-between; font-size: 11px"><span>{fmt::date(&first)}</span><span>{tf("one square is {n} calls", &[("n", scale.to_string())])}</span><span>{tr("today")}</span></div><div class="calls-table" tabindex="0" role="group" aria-label=tr("Calls")><div style="display: grid; grid-template-columns: minmax(96px, 1fr) 80px 96px 112px 96px 72px; gap: 8px 16px; padding-top: 12px; border-top: 1px solid #232428"><span class="t3">{tr("Provider")}</span><span class="t3" style="text-align: right">{tr("Calls")}</span><span class="t3" style="text-align: right">{tr("Tokens in")}</span><span class="t3" style="text-align: right">{tr("From cache")}</span><span class="t3" style="text-align: right">{tr("Tokens out")}</span><span class="t3" style="text-align: right">{tr("Share")}</span>{providers.into_iter().map(|(name,(n,i,o,c))| { let missing = n > 0 && i == 0 && o == 0; let no_cache = c == 0 && matches!(name.as_str(), "ollama" | "codex"); view!{<span>{name}</span><span style="text-align: right">{fmt::count(n)}</span><span class=if missing {"t3"} else {""} style="text-align: right">{if missing {tr("not reported").into()} else {fmt::tokens(i)}}</span><span class=if missing || no_cache {"t3"} else {""} style="text-align: right">{if missing || no_cache { tr("not reported").to_string() } else if i == 0 { "–".to_string() } else { format!("{} ({} %)", fmt::tokens(c), (c as f64 * 100.0 / i as f64).round() as u64) }}</span><span class=if missing {"t3"} else {""} style="text-align: right">{if missing {tr("not reported").into()} else {fmt::tokens(o)}}</span><span style="text-align: right">{format!("{} %", if total == 0 {0} else {(n as f64 * 100.0 / total as f64).round() as u64})}</span>} }).collect_view()}</div></div></section>}.into_any() } })}
    <crate::screens::model_keys::ModelKeys version=ops.version/>
    </div> }
}
