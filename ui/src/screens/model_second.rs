//! The second opinion on Models and cost: a model outside the chain that
//! reads each record after it is written and doubts the weak ones. Its own
//! block under the chain, with the strip of what it doubted in a day, a
//! change button (the form is in Settings), a probe and a switch.
use crate::screens::model_ops::Ops;
use crate::{
    api,
    app::{Screen, ctx},
    i18n::{tf, tr, tr_dyn},
};
use leptos::prelude::*;
use serde_json::{Value, json};

const GREEN: &str = "#3DDC6E";
const RED: &str = "#FF6B6B";
const AMBER: &str = "#F5C518";
const PROBE_NAME: &str = "second-opinion";

/// `openrouter` as the service is called on a page.
fn service_name(service: &str) -> String {
    match service {
        "openrouter" => "OpenRouter".to_string(),
        other => {
            let mut chars = other.chars();
            chars
                .next()
                .map(|c| c.to_uppercase().collect::<String>() + chars.as_str())
                .unwrap_or_default()
        }
    }
}

#[component]
pub fn SecondOpinion(ops: Ops) -> impl IntoView {
    // Taken once, here: a waiting task has no context to ask later.
    let status = ctx().status;
    let go = ctx();
    let info = RwSignal::new(None::<api::SettingsInfo>);
    let busy = RwSignal::new(false);
    let load = Callback::new(move |()| {
        leptos::task::spawn_local(async move {
            if let Ok(fresh) = api::get::<api::SettingsInfo>("/api/settings").await {
                info.set(Some(fresh));
            }
        });
    });
    load.run(());

    let toggle = move |_| {
        let Some(i) = info.get_untracked() else {
            return;
        };
        if busy.get_untracked() || i.work {
            return;
        }
        let s = i.second_opinion;
        let body = if s.on {
            json!({ "token": i.token, "on": false })
        } else {
            json!({
                "token": i.token,
                "on": true,
                "service": s.service,
                "model": s.model,
                "threshold": s.threshold,
            })
        };
        busy.set(true);
        leptos::task::spawn_local(async move {
            let _ = api::post_json::<Value>("/api/settings/second-opinion", &body).await;
            busy.set(false);
            load.run(());
        });
    };

    view! {
        {move || {
            let i = info.get()?;
            // A work space never has one: the Settings screen says so.
            if i.work {
                return None;
            }
            let s = i.second_opinion;
            let head = view! {
                <div style="display: flex; align-items: baseline; gap: 10px">
                    <span class="t3 mono" style="font-size: 12px">{tr("[ SECOND OPINION ]")}</span>
                    <span class="t3" style="font-size: 12px">{tr("Not part of the chain. It reads each record after it is written")}</span>
                </div>
            };
            if s.model.trim().is_empty() {
                let add = move |_| go.go(Screen::Settings);
                return Some(view! {
                    <div style="display: flex; flex-direction: column; gap: 8px">
                        {head}
                        <div style="display: flex; align-items: center; gap: 14px; padding: 12px 14px; border-radius: 10px; border: 1px dashed #303136">
                            <span aria-hidden="true" style="width: 24px; height: 24px; border-radius: 6px; display: grid; place-items: center; color: #85868C; border: 1px dashed #303136; box-sizing: border-box">
                                <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"><path d="M12 5v14M5 12h14"/></svg>
                            </span>
                            <span style="flex: 1; display: flex; flex-direction: column; gap: 2px">
                                <span>{tr("No second opinion")}</span>
                                <span class="t3" style="font-size: 12px">{tr("Every record is kept as the chain wrote it. A second model can doubt the weak ones and keep them out of session start")}</span>
                            </span>
                            <button type="button" class="btn" on:click=add>{tr("Add one")}</button>
                        </div>
                    </div>
                }.into_any());
            }

            let on = s.on;
            let line = format!("{} {}", s.service, s.model);
            let service = service_name(&s.service);
            let problem = s.problem.clone();
            let counts = status.with(|r| {
                r.as_ref()
                    .and_then(|r| r.as_ref().ok())
                    .and_then(|st| st.compression.second_opinion.clone())
            });
            // Its key was refused: said under the line and in a note.
            let refused = counts
                .as_ref()
                .and_then(|c| c.access.clone())
                .filter(|a| on && a.kind == "key");
            let refused_sub = refused.is_some();
            let refused_service = service.clone();
            let hint_service = service.clone();
            let change = move |_| go.go(Screen::Settings);
            let probe = move |_| {
                if on {
                    ops.probe(Some(PROBE_NAME.to_string()));
                }
            };
            let sub = move || {
                let trying = ops.trying.with(|t| t.iter().any(|n| n == PROBE_NAME));
                let said = ops
                    .said
                    .with(|said| said.iter().find(|(n, ..)| n == PROBE_NAME).cloned());
                if trying {
                    return (tr("Trying…").to_string(), "#F2F2F3");
                }
                if let Some((_, ok, text)) = said {
                    return (text, if ok { GREEN } else { RED });
                }
                if !on {
                    return (
                        tr("Switched off by hand. Records are kept without a second look").to_string(),
                        "#85868C",
                    );
                }
                if refused_sub {
                    return (
                        format!("{} · {}", tr("Key rejected"), refused_service),
                        RED,
                    );
                }
                if let Some(why) = problem.clone() {
                    return (tr_dyn(&why), RED);
                }
                (tf("Ready · {service}", &[("service", service.clone())]), "#9A9BA1")
            };
            let (dot, dot_color) = if !on {
                (false, "")
            } else if refused.is_some() {
                (false, RED)
            } else if s.problem.is_some() {
                (true, RED)
            } else {
                (true, GREEN)
            };
            let strip = if !on {
                view! { <span class="t3" style="font-size: 12px">{tr("Nothing judged while off")}</span> }.into_any()
            } else {
                let (judged, doubted) = counts.map_or((0, 0), |c| (c.judged, c.doubted));
                let kept = judged.saturating_sub(doubted);
                view! {
                    <span style="display: flex; flex-direction: column; gap: 6px">
                        <span style="display: flex; align-items: baseline; justify-content: space-between; font-size: 12px">
                            <span class="t3">{tr("Doubted, 24 h")}</span>
                            <span style="font-variant-numeric: tabular-nums">
                                {tf("{doubted} of {judged}", &[("doubted", doubted.to_string()), ("judged", judged.to_string())])}
                            </span>
                        </span>
                        <span aria-hidden="true" style="display: flex; gap: 2px; height: 4px">
                            <span style=format!("flex: {}; border-radius: 2px; background: {AMBER}", doubted.max(0))></span>
                            <span style=format!("flex: {}; border-radius: 2px; background: #303136", if judged == 0 { 1 } else { kept })></span>
                        </span>
                    </span>
                }
                .into_any()
            };
            let switch_style = format!(
                "width: 34px; height: 20px; border-radius: 10px; padding: 2px; display: flex; flex: none; justify-content: {}; background: {}; transition: background .2s",
                if on { "flex-end" } else { "flex-start" },
                if on { GREEN } else { "#303136" },
            );
            let knob = format!(
                "width: 16px; height: 16px; border-radius: 50%; background: {}",
                if on { "#0E0F11" } else { "#85868C" }
            );
            let probe_style = format!(
                "height: 28px; padding: 0 10px; font-size: 12px; font-weight: 400;{}",
                if on { "" } else { " opacity: .45; cursor: not-allowed" }
            );
            Some(view! {
                <div style="display: flex; flex-direction: column; gap: 8px">
                    {head}
                    <div style=format!("display: grid; grid-template-columns: 24px minmax(0, 1fr) 190px auto; gap: 16px; align-items: center; padding: 12px 14px; border-radius: 10px; background: #0E0F11; transition: opacity .2s; opacity: {}", if on { "1" } else { ".65" })>
                        <span aria-hidden="true" style=format!("width: 24px; height: 24px; border-radius: 6px; display: grid; place-items: center; box-sizing: border-box; border: 1px dashed {}; color: {}", if on { "#85868C" } else { "#303136" }, if on { "#C9CACE" } else { "#85868C" })>
                            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M2 12s3.6-7 10-7 10 7 10 7-3.6 7-10 7S2 12 2 12z"/><path d="M12 9.5a2.5 2.5 0 1 0 0 5 2.5 2.5 0 0 0 0-5z"/></svg>
                        </span>
                        <span style="display: flex; flex-direction: column; gap: 4px; min-width: 0">
                            <span class="mono" style="font-size: 12px; font-weight: 500; overflow: hidden; text-overflow: ellipsis; white-space: nowrap">{line}</span>
                            <span style="display: flex; align-items: center; gap: 8px; min-width: 0">
                                <span style=format!("width: 8px; height: 8px; border-radius: 2px; flex: none; box-sizing: border-box; {}", if dot { format!("background: {dot_color}") } else if dot_color == RED { format!("border: 1.5px solid {RED}") } else { "border: 1px solid #85868C".to_string() })></span>
                                {move || {
                                    let (text, color) = sub();
                                    view! { <span style=format!("font-size: 12px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: {color}")>{text}</span> }
                                }}
                            </span>
                        </span>
                        {strip}
                        <span style="display: flex; align-items: center; gap: 6px; justify-content: flex-end">
                            <button type="button" class="btn" on:click=change style="height: 28px; padding: 0 10px; font-size: 12px; font-weight: 400; white-space: nowrap">{tr("Change")}</button>
                            <button type="button" class="btn" disabled=move || !on || ops.busy.get() on:click=probe style=format!("{probe_style} white-space: nowrap")>{tr("Probe")}</button>
                            <button type="button" role="switch" aria-checked=if on { "true" } else { "false" } aria-label=tr("Second opinion") on:click=toggle style=switch_style>
                                <span style=knob></span>
                            </button>
                        </span>
                    </div>
                    {move || {
                        let quiet = ops.trying.with(|t| t.iter().any(|n| n == PROBE_NAME))
                            || ops.said.with(|said| said.iter().any(|(n, ..)| n == PROBE_NAME));
                        refused.clone().filter(|_| !quiet).map(|a| {
                            crate::screens::access_hint::hint(
                                a,
                                hint_service.clone(),
                                Some("Until then, records are kept without a second look"),
                            )
                        })
                    }}
                </div>
            }.into_any())
        }}
    }
}
