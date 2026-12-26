//! Models and their call usage: the chain with its rows, the form that adds
//! a model, the day-by-day calls and the keys the models need.
use crate::screens::limit_hint::{self, AMBER, RED};
use crate::screens::model_ops::{AddForm, EditForm, Ops};
use crate::{
    api,
    app::{Failed, ctx},
    fmt,
    i18n::{tf, tr},
};
use leptos::prelude::*;
use std::collections::BTreeMap;

/// The note above the chain, as the design words it for each condition:
/// its color and its sentence. Only the models that are in use count: one
/// switched off by hand is not a backup.
fn chain_note(models: &[api::Model], waiting: usize) -> Option<(&'static str, String)> {
    let usable = |m: &&api::Model| m.usable();
    if models.is_empty() {
        return None;
    }
    if !models.iter().any(api::Model::usable) {
        return Some((
            "#FF6B6B",
            tf(
                "No model can be reached. {n} captured events are waiting, and nothing is lost",
                &[("n", fmt::count(waiting as u64))],
            ),
        ));
    }
    let on: Vec<&api::Model> = models
        .iter()
        .filter(|m| m.state != "switched_off")
        .collect();
    match on.as_slice() {
        [_] => Some((
            "#F5C518",
            tr("There is no backup. If this model stops answering, sessions wait until it is back")
                .to_string(),
        )),
        [main, rest @ ..] if !usable(main) => {
            let at = rest.iter().position(usable)?;
            let n = (at + 1).to_string();
            let limited = rest[at].hourly_limit.is_some();
            let kind = main.name.split(':').next().unwrap_or("");
            let text = match main.locked() {
                Some(a) if a.kind == "signin" => tf(
                    if limited {
                        "{agent} on this computer isn’t signed in. Backup {n} is writing the records, within its hourly limit"
                    } else {
                        "{agent} on this computer isn’t signed in. Backup {n} is writing the records"
                    },
                    &[("agent", a.agent.clone()), ("n", n)],
                ),
                Some(_) => tf(
                    if limited {
                        "{provider} rejected the key of the main model. Backup {n} is writing the records, within its hourly limit"
                    } else {
                        "{provider} rejected the key of the main model. Backup {n} is writing the records"
                    },
                    &[("provider", provider(kind)), ("n", n)],
                ),
                None if main.limit.as_ref().is_some_and(|l| l.resets_at.is_some()) => tf(
                    "{provider} has used up its limit. Backup {n} is writing the records until it resets",
                    &[("provider", provider(kind)), ("n", n)],
                ),
                None => tf(
                    if limited {
                        "The main model is not answering. Backup {n} is writing the records, within its hourly limit"
                    } else {
                        "The main model is not answering. Backup {n} is writing the records"
                    },
                    &[("n", n)],
                ),
            };
            Some(("#FF8A3D", text))
        }
        _ => None,
    }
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

/// One model of the chain. `rank` is its place among the models in use (the
/// main one is 0) and `None` when it is switched off; `main_down` says the
/// main model is not answering, `more` that another one in use follows.
fn model_row(
    m: api::Model,
    rank: Option<usize>,
    main_down: bool,
    more: bool,
    ops: Ops,
) -> impl IntoView {
    let on = rank.is_some();
    let main = rank == Some(0);
    let accent = ctx().accent();
    let role = match rank {
        None => tr("off").to_string(),
        Some(0) => tr("main").to_string(),
        Some(n) => tf("backup {n}", &[("n", n.to_string())]),
    };
    let num = rank.map_or("–".to_string(), |n| (n + 1).to_string());
    let locked = m.locked().cloned();
    let spent = m.limit.clone().filter(|_| locked.is_none());
    let color = match (&spent, m.usable()) {
        _ if m.resting => "#85868C",
        (Some(_), _) => AMBER,
        (None, true) => "#3DDC6E",
        (None, false) => RED,
    };
    // The state says what happened and when it is tried again, as the
    // design's "Timed out, next try 13:20".
    let by_hand = m.detail.contains("by hand");
    let next = match (&m.until, by_hand) {
        (Some(t), false) => Some(fmt::clock(t)),
        _ => None,
    };
    let state = match (m.state.as_str(), &next) {
        ("ready", _) if main_down && rank == Some(1) => tr("Writing the records now").to_string(),
        ("ready", _) => tr("Ready").to_string(),
        ("waiting", Some(time)) if m.resting => {
            tf("Resting until {time}", &[("time", time.clone())])
        }
        ("waiting", Some(time)) => tf("Not answering, next try {time}", &[("time", time.clone())]),
        ("waiting", None) => tr("Not answering").to_string(),
        (_, Some(time)) => tf("Switched off, next try {time}", &[("time", time.clone())]),
        (_, None) => tr("Switched off").to_string(),
    };
    let (kind, model_name) = m
        .name
        .split_once(':')
        .map_or(("", m.name.as_str()), |(k, n)| (k, n));
    let aria = tf("Use {model}", &[("model", model_name.to_string())]);
    // Under the name: a try on its way, what the last one said, a line set by
    // hand, why the model is off, or its use this hour.
    let sub_default = if by_hand {
        tr("Switched off by hand").to_string()
    } else if let Some(a) = &locked {
        format!("{} · {}", crate::screens::access_hint::word(a), provider(kind))
    } else if let Some(limit) = &spent {
        format!("{} · {}", limit_hint::spent(limit), provider(kind))
    } else if let Some(word) = limit_hint::error_word(&m.detail).filter(|_| m.state == "waiting" && !m.resting) {
        format!("{word} · {}", provider(kind))
    } else {
        format!("{state} · {}", provider(kind))
    };
    // This hour: the calls made, against the limit when there is one.
    let (used, limit) = (m.calls_this_hour, m.hourly_limit.filter(|n| *n != 0));
    let of = match limit {
        Some(n) => tf("of {limit}", &[("limit", n.to_string())]),
        None => tr("no limit").to_string(),
    };
    let (bar_used, bar_rest) = match limit {
        Some(n) => (used.min(n), n.saturating_sub(used)),
        None => (usize::from(used > 0), usize::from(used == 0)),
    };
    // The day shows only where it has a limit.
    let day = m.daily_limit.filter(|n| *n != 0).map(|most| {
        view! {
            <span style="display: flex; align-items: baseline; justify-content: space-between; font-size: 12px">
                <span class="t3">{tr("24 hours")}</span>
                <span style="font-variant-numeric: tabular-nums">{m.calls_today.to_string()}" "<span class="t3">{tf("of {limit}", &[("limit", most.to_string())])}</span></span>
            </span>
        }
    });
    let mut meter = Meter {
        label: tr("This hour"),
        value: used.to_string(),
        of,
        bars: (bar_used as u64, bar_rest as u64),
        color: if on { "#F2F2F3" } else { "#85868C" },
        rest: if limit.is_some() { ".16" } else { ".06" },
        tip: String::new(),
    };
    // A spent limit counts down to its reset instead.
    if let Some((l, resets)) = spent.as_ref().and_then(|l| Some((l, l.resets_at.as_ref()?))) {
        let left = fmt::until(resets).min(l.seconds);
        meter = Meter {
            label: tr("Resets in"),
            value: fmt::left(resets),
            of: String::new(),
            bars: if l.seconds > 0 { (l.seconds - left, left) } else { (1, 0) },
            color: AMBER,
            rest: ".16",
            tip: fmt::date_time(resets),
        };
    }
    let name = m.name.clone();
    // The place of this line in the config's list, which the buttons move.
    let place = {
        let name = name.clone();
        move || {
            ops.chain
                .with(|c| c.lines.iter().position(|l| l.name == name))
        }
    };
    let line = {
        let (name, fallback) = (name.clone(), m.name.replacen(':', " ", 1));
        move || {
            ops.chain
                .with(|c| {
                    c.lines
                        .iter()
                        .find(|l| l.name == name)
                        .map(|l| l.text.clone())
                })
                .unwrap_or_else(|| fallback.clone())
        }
    };
    let hand = Signal::derive({
        let name = name.clone();
        move || {
            ops.chain
                .with(|c| c.lines.iter().any(|l| l.name == name && l.custom))
        }
    });
    // The page writes a line anew when it changes one, so a line whose options
    // it may not write is changed in the config file.
    let edit_tip = move || {
        if hand.get() {
            tr("Its options were set by hand in the config file. Change it there")
        } else {
            tr("Change the model")
        }
    };
    let name_edit = name.clone();
    let locked_sub = locked.is_some();
    let is_spent = spent.is_some();
    let failing = locked.is_none() && !by_hand && !m.resting && m.state != "ready" && !m.detail.is_empty();
    let sub = {
        let name = name.clone();
        move || {
            let (color, text) = if ops.trying.with(|t| t.contains(&name)) {
                ("#F2F2F3", tr("Trying…").to_string())
            } else if let Some((_, ok, text)) = ops
                .said
                .with(|s| s.iter().find(|(n, ..)| *n == name).cloned())
            {
                match limit_hint::error_word(&text) {
                    _ if ok => ("#3DDC6E", text),
                    _ if is_spent => (AMBER, tr("Checked, still over the limit").to_string()),
                    Some(word) => (RED, word),
                    None => (RED, text),
                }
            } else if hand.get() {
                (
                    "#85868C",
                    tr("Has options set by hand, kept as they are").to_string(),
                )
            } else if locked_sub {
                (RED, sub_default.clone())
            } else if is_spent {
                (AMBER, sub_default.clone())
            } else if failing && on {
                (RED, sub_default.clone())
            } else {
                ("#85868C", sub_default.clone())
            };
            view! { <span title=text.clone() style=format!("font-size:12px;min-width:0;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;color:{color}")>{text.clone()}</span> }
        }
    };
    let count = move || ops.chain.with(|c| c.lines.len());
    let (place_up, place_down, place_rm) = (place.clone(), place.clone(), place);
    let up_dead = Signal::derive({
        let place = place_up.clone();
        move || place().is_none_or(|at| at == 0)
    });
    let down_dead = Signal::derive({
        let place = place_down.clone();
        move || place().is_none_or(|at| at + 1 == count())
    });
    let (name_main, name_probe, name_switch) = (name.clone(), name.clone(), name);
    let dot = if !on {
        "border:1px solid #85868C".to_string()
    } else if locked.is_some() {
        "border:1.5px solid #FF6B6B".to_string()
    } else if spent.is_some() {
        format!("border:1.5px solid {AMBER}")
    } else {
        format!("background:{color}")
    };
    let no_main = Signal::derive(move || ops.busy.get() || main || !on);
    // The note under the row, until a try of this model is on its way or
    // has said something of its own.
    let waits = {
        let name = name_probe.clone();
        let text = limit_hint::sentence(&m, &provider(kind), more);
        let link = spent.map(|l| l.link).unwrap_or_default();
        let (locked, seen, detail) = (locked.is_some(), m.failed_at.clone(), m.detail.clone());
        move || {
            if locked || ops.trying.with(|t| t.contains(&name)) {
                return None;
            }
            let said = ops
                .said
                .with(|s| s.iter().find(|(n, ..)| *n == name).cloned());
            match said {
                Some((_, true, _)) => None,
                // A probe that failed on its own: nothing waits for it.
                Some((_, false, said)) if !is_spent => Some(limit_hint::hint(
                    ops,
                    name.clone(),
                    tr("The check failed. This is what came back").to_string(),
                    None,
                    String::new(),
                    &said,
                )),
                _ => failing.then(|| {
                    limit_hint::hint(ops, name.clone(), text.clone(), seen.clone(), link.clone(), &detail)
                }),
            }
        }
    };
    let hint = locked.map(|a| {
        let (name, provider) = (name_probe.clone(), provider(kind));
        move || {
            let quiet = ops.trying.with(|t| t.contains(&name))
                || ops.said.with(|s| s.iter().any(|(n, ..)| *n == name));
            (!quiet).then(|| crate::screens::access_hint::hint(a.clone(), provider.clone(), None))
        }
    });
    let icon = |path: &'static str| {
        view! {
            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d=path></path></svg>
        }
    };
    view! {
        <div class="mrow" style=format!("opacity:{}{}", if on { "1" } else { "0.65" }, if on { "" } else { ";margin-top:8px" })>
            <span class="mono" style=format!("font-size:12px;width:24px;height:24px;line-height:24px;text-align:center;border-radius:6px;background:{};color:{}", if main { accent } else { "#232428" }, if main { "#0E0F11" } else { "#9A9BA1" })>{num}</span>
            <span style="display: flex; flex-direction: column; gap: 4px; min-width: 0">
                <span style="display: flex; align-items: baseline; gap: 8px; min-width: 0">
                    <button type="button" class="nm" disabled=move || ops.busy.get() || hand.get() title=edit_tip aria-label=edit_tip on:click=move |_| ops.editing.update(|open| *open = if open.as_deref() == Some(name_edit.as_str()) { None } else { Some(name_edit.clone()) })>
                        <span class="mono" style="font-size: 12px; font-weight: 500; overflow: hidden; text-overflow: ellipsis; white-space: nowrap">{line}</span>
                        <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" style="flex: none"><path d="M4 20h4L19 9l-4-4L4 16zM13.5 6.5l4 4"></path></svg>
                    </button>
                    <span style=format!("font-size:12px;white-space:nowrap;color:{}", if main { accent } else { "#85868C" })>{role}</span>
                </span>
                <span style="display: flex; align-items: center; gap: 8px; min-width: 0">
                    <span style=format!("width:8px;height:8px;border-radius:2px;flex:none;box-sizing:border-box;{dot}")></span>
                    {sub}
                </span>
            </span>
            <span class="mrow-use" title=meter.tip style="display: flex; flex-direction: column; gap: 8px">
                <span style="display: flex; align-items: baseline; justify-content: space-between; gap: 8px; font-size: 12px; white-space: nowrap">
                    <span class="t3">{meter.label}</span>
                    <span style="font-variant-numeric: tabular-nums">{meter.value}" "<span class="t3">{meter.of}</span></span>
                </span>
                <span aria-hidden="true" style="display: flex; gap: 2px; height: 4px">
                    <span style=format!("border-radius:2px;flex:{} 1 0;background:{};min-width:{}", meter.bars.0, meter.color, if meter.bars.0 > 0 { "3px" } else { "0" })></span>
                    <span style=format!("border-radius:2px;flex:{} 1 0;background:rgba(242,242,243,{})", meter.bars.1, meter.rest)></span>
                </span>
                {day}
            </span>
            <span class="mrow-ctl">
                <button type="button" class="icn" aria-label=tr("Make main") title=tr("Make main") disabled=move || no_main.get() on:click=move |_| ops.make_main(name_main.clone())>{icon("M5 4h14M12 20V9M7 13l5-5 5 5")}</button>
                <button type="button" class="icn" aria-label=tr("Move up") title=tr("Move up") disabled=move || ops.busy.get() || up_dead.get() on:click=move |_| { if let Some(at) = place_up() { ops.move_by(at, true) } }>{icon("M12 19V5M6 11l6-6 6 6")}</button>
                <button type="button" class="icn" aria-label=tr("Move down") title=tr("Move down") disabled=move || ops.busy.get() || down_dead.get() on:click=move |_| { if let Some(at) = place_down() { ops.move_by(at, false) } }>{icon("M12 5v14M6 13l6 6 6-6")}</button>
                <button type="button" class="icn rmi" aria-label=tr("Remove") title=tr("Remove") disabled=move || ops.busy.get() on:click=move |_| { if let Some(at) = place_rm() { ops.remove(at) } }>{icon("M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13")}</button>
                <span aria-hidden="true" style="width: 1px; height: 18px; margin: 0 6px; background: #232428"></span>
                <button type="button" class="btn" disabled=move || ops.busy.get() on:click=move |_| ops.probe(Some(name_probe.clone())) style="height: 28px; padding: 0 10px; font-size: 12px; font-weight: 400; white-space: nowrap">{tr("Probe")}</button>
                <button type="button" role="switch" aria-checked=if on { "true" } else { "false" } aria-label=aria disabled=move || ops.busy.get() on:click=move |_| ops.switch(name_switch.clone(), !on) style=format!("width:34px;height:20px;border-radius:10px;padding:2px;margin-left:4px;display:flex;justify-content:{};background:{};transition:background .2s", if on { "flex-end" } else { "flex-start" }, if on { "#3DDC6E" } else { "#303136" })>
                    <span style=format!("width:16px;height:16px;border-radius:50%;background:{}", if on { "#0E0F11" } else { "#85868C" })></span>
                </button>
            </span>
        </div>
        {hint}
        {waits}
    }
}

/// The small bar of a row: the calls of this hour, or the time to a reset.
struct Meter {
    label: &'static str,
    value: String,
    of: String,
    /// The filled part and the rest, in any unit.
    bars: (u64, u64),
    color: &'static str,
    rest: &'static str,
    tip: String,
}

/// A model of the status by name: itself, its place among the models in use,
/// whether the main one is down, and whether another one in use follows it.
fn placed(
    status: RwSignal<Option<Result<api::Status, api::Failure>>>,
    name: &str,
) -> Option<(api::Model, Option<usize>, bool, bool)> {
    status.with(|s| {
        let models = &s.as_ref()?.as_ref().ok()?.models;
        let at = models.iter().position(|m| m.name == name)?;
        // A model switched off by hand has no place in the order of the others.
        let on = |m: &api::Model| m.state != "switched_off";
        let rank = on(&models[at]).then(|| models[..at].iter().filter(|m| on(m)).count());
        let main_down = models.iter().find(|m| on(m)).is_some_and(|m| !m.usable());
        let more = rank.is_some() && models[at + 1..].iter().any(on);
        Some((models[at].clone(), rank, main_down, more))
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
    view! { <div style="flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 16px"><section class="card" style="padding: 20px; display: flex; flex-direction: column; gap: 16px"><div style="display: flex; align-items: center; gap: 10px"><div style="display: flex; flex-direction: column; gap: 2px; margin-right: auto"><h1 style="margin: 0; font-size: 18px; line-height: 26px; font-weight: 600; letter-spacing: -0.01em">{tr("Models and cost")}</h1><span class="t2">{tr("A model turns each captured session into records. They are tried from the top down, and every change is written at once")}</span></div><button type="button" class="btn" disabled=move || ops.busy.get() on:click=move |_| ops.probe(None) style=move || format!("flex:none;white-space:nowrap;{}", if ops.busy.get() { "opacity:.5;cursor:default" } else { "" })>{move || if ops.probing_all.get() { tr("Probing") } else { tr("Probe all") }}</button></div>
    {move || ctx().status.get().map(|r| match r { Err(f) => view!{<Failed failure=f/>}.into_any(), Ok(s) => {
       let modelless = s.modelless();
       let empty = s.models.is_empty() && !modelless;
       let note = chain_note(&s.models, s.capture.waiting);
       view! {
           {note.map(|(color, text)| view! { <div role="status" style="display: flex; align-items: center; gap: 10px; padding: 10px 14px; border-radius: 10px; background: #0E0F11"><span style=format!("width:8px;height:8px;border-radius:2px;flex:none;background:{color}")></span><span>{text}</span></div> })}
           {modelless.then(|| view! { <crate::screens::model_ops::Unused ops=ops/> })}
           {empty.then(|| view! { <div style="padding: 16px; border-radius: 10px; border: 1px dashed #303136; display: flex; flex-direction: column; gap: 2px"><span>{tr("No model yet")}</span><span class="t2">{tr("Sessions are captured but not turned into records. Add the first model below")}</span></div> })}
       }.into_any() } })}
    <div style="display: flex; flex-direction: column">
        <For each=move || names.get() key=|name| name.clone() children=move |name: String| {
            let (row, open, after) = (name.clone(), name.clone(), name);
            view! {
                {move || placed(status, &row).map(|(m, rank, main_down, more)| model_row(m, rank, main_down, more, ops))}
                {move || (ops.editing.get().as_deref() == Some(open.as_str())).then(|| view! { <EditForm ops=ops/> })}
                {move || placed(status, &after).is_some_and(|p| p.3).then(|| view! { <span class="mono t3" aria-hidden="true" style="padding-left: 27px; font-size: 12px; line-height: 20px"><span style="color: #3A3B41">"│"</span>"  "{tr("if it does not answer")}</span> })}
            }
        }/>
    </div>
    <crate::screens::model_second::SecondOpinion ops=ops/>
    <AddForm ops=ops/>
    </section>
    {move || calls.get().map(|r| match r { Err(f) => view!{<Failed failure=f/>}.into_any(), Ok(c) => { let main = ctx().status.with(|s| s.as_ref().and_then(|s| s.as_ref().ok()).and_then(|s| s.models.iter().find(|m| m.role == "main")).map(|m| m.name.clone())).unwrap_or_default(); let today = (js_sys::Date::now() / 86400000.0).floor() as i64; let mut cols = vec![(0u64,0u64);30]; let mut providers = BTreeMap::<String,(u64,u64,u64,u64)>::new(); for d in c.days { let day = (js_sys::Date::parse(&d.day) / 86400000.0).floor() as i64; let i = day - today + 29; if (0..30).contains(&i) { let col = &mut cols[i as usize]; if d.backend == main { col.0 += d.calls; } else { col.1 += d.calls; } } let v = providers.entry(d.backend.split(':').next().unwrap_or("").to_string()).or_default(); v.0 += d.calls; v.1 += d.input_tokens; v.2 += d.output_tokens; v.3 += d.cached_tokens; } let max = cols.iter().map(|(a,b)| a+b).max().unwrap_or(0); let scale = 4u64.max(max.div_ceil(11)); let total: u64 = providers.values().map(|v| v.0).sum(); let first = js_sys::Date::new(&(((today-29) as f64 * 86400000.0).into())).to_iso_string().as_string().unwrap_or_default(); view!{<section class="card" style="padding: 20px; display: flex; flex-direction: column; gap: 12px"><div style="display: flex; align-items: baseline; gap: 10px"><span class="t3 mono" style="font-size: 12px">{tr("[ CALLS PER DAY, 30 DAYS ]")}</span><span class="t2" style="margin-left: auto; display: flex; align-items: center; gap: 8px"><span style="width: 8px; height: 8px; border-radius: 2px; background: #4C8DFF"></span>{tr("main")}<span style="width: 8px; height: 8px; border-radius: 2px; background: #FF8A3D; margin-left: 8px"></span>{tr("backups")}</span></div><div aria-hidden="true" style="display: grid; grid-template-columns: repeat(30, minmax(0, 1fr)); gap: 4px; align-items: end; height: 96px">{cols.into_iter().enumerate().map(|(d,(a,b))| { let n = (a+b).div_ceil(scale); let main_n = if a+b == 0 {0} else { ((n as f64 * a as f64 / (a+b) as f64).round() as u64).min(n) }; view!{<div style="display: flex; flex-direction: column-reverse; align-items: center; gap: 3px">{(0..n).map(|k| view!{<span class="px" style=format!("width:100%;max-width:14px;height:6px;border-radius:2px;background:{};animation-delay:{}ms", if k < main_n {"#4C8DFF"} else {"#FF8A3D"}, d*18+k as usize*30)></span>}).collect_view()}</div>} }).collect_view()}</div><div class="t3 mono" style="display: flex; justify-content: space-between; font-size: 11px"><span>{fmt::date(&first)}</span><span>{tf("one square is {n} calls", &[("n", scale.to_string())])}</span><span>{tr("today")}</span></div><div class="calls-table" tabindex="0" role="group" aria-label=tr("Calls")><div style="display: grid; grid-template-columns: minmax(96px, 1fr) 80px 96px 112px 96px 72px; gap: 8px 16px; padding-top: 12px; border-top: 1px solid #232428"><span class="t3">{tr("Provider")}</span><span class="t3" style="text-align: right">{tr("Calls")}</span><span class="t3" style="text-align: right">{tr("Tokens in")}</span><span class="t3" style="text-align: right">{tr("From cache")}</span><span class="t3" style="text-align: right">{tr("Tokens out")}</span><span class="t3" style="text-align: right">{tr("Share")}</span>{providers.into_iter().map(|(name,(n,i,o,c))| { let missing = n > 0 && i == 0 && o == 0; let no_cache = c == 0 && matches!(name.as_str(), "ollama" | "codex"); view!{<span>{name}</span><span style="text-align: right">{fmt::count(n)}</span><span class=if missing {"t3"} else {""} style="text-align: right">{if missing {tr("not reported").into()} else {fmt::tokens(i)}}</span><span class=if missing || no_cache {"t3"} else {""} style="text-align: right">{if missing || no_cache { tr("not reported").to_string() } else if i == 0 { "–".to_string() } else { format!("{} ({} %)", fmt::tokens(c), (c as f64 * 100.0 / i as f64).round() as u64) }}</span><span class=if missing {"t3"} else {""} style="text-align: right">{if missing {tr("not reported").into()} else {fmt::tokens(o)}}</span><span style="text-align: right">{format!("{} %", if total == 0 {0} else {(n as f64 * 100.0 / total as f64).round() as u64})}</span>} }).collect_view()}</div></div></section>}.into_any() } })}
    <crate::screens::model_keys::ModelKeys version=ops.version/>
    </div> }
}
