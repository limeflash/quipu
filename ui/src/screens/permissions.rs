//! What agents may do without asking: what the person said that reads like a
//! lasting permission waits here for a yes or a no. The words are recalled
//! data and shown as plain text.

use leptos::prelude::*;
use serde_json::json;

use crate::api;
use crate::app::{Ctx, Failed, Text, ctx};
use crate::fmt;
use crate::i18n::{tf, tn, tr};

/// Counts what waits, for the mark in the list of sections.
pub fn count(shared: Ctx) {
    leptos::task::spawn_local(async move {
        if let Ok(all) = api::get::<api::Permissions>("/api/permissions").await {
            shared.asks.set(all.waiting());
        }
    });
}

/// `changed` runs after an answer: the rules below may be others then.
#[component]
pub fn Permissions(changed: Callback<()>) -> impl IntoView {
    let shared = ctx();
    let list = RwSignal::new(api::Permissions::default());
    let failed = RwSignal::new(None::<api::Failure>);
    let busy = RwSignal::new(false);
    let refused_open = RwSignal::new(false);
    // The id whose answer was not taken, and why.
    let said = RwSignal::new(None::<(String, String)>);
    let load = move || {
        leptos::task::spawn_local(async move {
            match api::get::<api::Permissions>("/api/permissions").await {
                Ok(all) => {
                    shared.asks.set(all.waiting());
                    list.set(all);
                }
                Err(failure) => failed.set(Some(failure)),
            }
        });
    };
    load();
    let answer = move |id: String, yes: bool| {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        said.set(None);
        leptos::task::spawn_local(async move {
            let done = match api::get::<api::StoreInfo>("/api/store").await {
                Ok(info) => {
                    let body = json!({ "token": info.token, "id": id, "yes": yes });
                    api::post_json::<api::Permissions>("/api/permissions/answer", &body).await
                }
                Err(failure) => Err(failure),
            };
            busy.set(false);
            match done {
                Ok(all) => {
                    shared.asks.set(all.waiting());
                    list.set(all);
                    changed.run(());
                }
                Err(failure) => said.set(Some((id, failure.sentence()))),
            }
        });
    };
    let button = move |id: &str, label: &'static str, yes: bool| {
        let id = id.to_string();
        view! { <button type="button" class="btn" disabled=move || busy.get() on:click=move |_| answer(id.clone(), yes)>{tr(label)}</button> }
    };
    let entry = move |p: api::Permission| {
        let waiting = p.state == "waiting";
        let (ask, buttons) = match p.state.as_str() {
            "waiting" if p.project != "@user" => (
                tf(
                    "Not in force. Should this stand as a record of {project}, where every agent reads it?",
                    &[("project", fmt::project(&p.project))],
                ),
                view! { {button(&p.id, "Yes, always", true)}{button(&p.id, "No", false)} }.into_any(),
            ),
            "waiting" => (
                tr("Not in force. Should every agent be allowed this, in every project, from now on?").to_string(),
                view! { {button(&p.id, "Yes, always", true)}{button(&p.id, "No", false)} }.into_any(),
            ),
            "in_force" => (
                tr("In force. It was recorded without asking you. Keep it?").to_string(),
                view! { {button(&p.id, "Keep", true)}{button(&p.id, "Take out", false)} }.into_any(),
            ),
            _ => (
                tr("You said no. It will not be suggested again.").to_string(),
                button(&p.id, "Allow after all", true).into_any(),
            ),
        };
        let origin = match p.origin.as_str() {
            "imported" => Some(tr("from an import")),
            "agent-note" => Some(tr("noted by the agent while it worked")),
            "agent" => Some(tr("from your export, written by hand")),
            _ => None,
        };
        let replaces = (!p.replaces.is_empty())
            .then(|| tf("A yes replaces: {titles}", &[("titles", p.replaces.join("; "))]));
        let (id, session) = (p.id.clone(), p.session.clone());
        view! {
            <div style="display: grid; grid-template-columns: 8px minmax(0, 1fr); gap: 12px; padding: 12px; border-radius: 10px; background: #0E0F11">
                <span style=format!("width: 8px; height: 8px; margin-top: 6px; border-radius: 2px; box-sizing: border-box; {}", if waiting { "background: #F5C518" } else { "border: 1px solid #85868C" })></span>
                <span style="display: flex; flex-direction: column; gap: 4px; min-width: 0">
                    <span class="pre" style="font-weight: 500"><Text text=p.title/>{origin.map(|o| view! { <span class="t3" style="font-size: 12px; font-weight: 400">{format!(" · {o}")}</span> })}</span>
                    <span class="pre t2"><Text text=p.what/></span>
                    <span class="t3" style="font-size: 12px">
                        {fmt::date_time(&p.at)}
                        {(!session.is_empty()).then(|| view! { " · "<button type="button" on:click=move |_| shared.session.set(Some(session.clone())) style="text-decoration: underline; text-decoration-color: #5C5D63; text-underline-offset: 3px">{tr("Open the session")}</button> })}
                    </span>
                    <span style="padding-top: 4px">{ask}</span>
                    {replaces.map(|text| view! { <span class="t2 pre" style="font-size: 12px">{text}</span> })}
                    <span style="display: flex; flex-wrap: wrap; gap: 8px; padding-top: 4px">{buttons}</span>
                    {move || said.get().filter(|(of, _)| *of == id).map(|(_, why)| view! { <span role="alert" style="font-size: 12px; color: #FF6B6B">{why}</span> })}
                </span>
            </div>
        }
    };
    move || {
        let all = list.get();
        let failed = failed.get().map(|failure| view! { <Failed failure=failure/> });
        if all.permissions.is_empty() && all.damaged == 0 {
            return failed.into_any();
        }
        let (refused, open): (Vec<_>, Vec<_>) =
            all.permissions.into_iter().partition(|p| p.state == "refused");
        let count = refused.len();
        view! {
            {failed}
            <section class="card" aria-label=tr("Permissions") style="padding: 20px; display: flex; flex-direction: column; gap: 10px">
                <div style="display: flex; flex-direction: column; gap: 2px">
                    <h2 style="margin: 0; font-size: 15px; line-height: 24px; font-weight: 600">{tr("Permissions")}</h2>
                    <span class="t2">{tr("Something you said reads like a lasting permission. It counts only if you say yes.")}</span>
                </div>
                {open.into_iter().map(entry).collect_view()}
                {(count > 0).then(|| view! {
                    <button type="button" class="t2" aria-expanded=move || refused_open.get().to_string() on:click=move |_| refused_open.update(|o| *o = !*o)>
                        <span class="mono" aria-hidden="true">{move || if refused_open.get() { "− " } else { "+ " }}</span>
                        {tf("Refused ({n})", &[("n", count.to_string())])}
                    </button>
                })}
                {move || refused_open.get().then(|| refused.clone().into_iter().map(entry).collect_view())}
                {(all.damaged > 0).then(|| view! {
                    <span style="font-size: 12px; color: #F5C518">{tn("{n} saved suggestion cannot be read (folder state/permissions).|{n} saved suggestions cannot be read (folder state/permissions).", all.damaged)}</span>
                })}
            </section>
        }
        .into_any()
    }
}
