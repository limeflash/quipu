//! Erasing a record for good. The plan comes first: what goes, what holds
//! the same text and stays, what no program can reach. Then the title is
//! typed. A phrase may be a password: it is sent in a body and kept nowhere.

use leptos::prelude::*;
use serde_json::{Value, json};

use crate::api;
use crate::app::ctx;
use crate::fmt;
use crate::i18n::{tn, tr, tr_dyn};

const RED: &str = "#FF6B6B";
const FIELD: &str = "width: 100%; height: 32px; box-sizing: border-box; padding: 0 10px; border: 1px solid #303136; border-radius: 8px; background: #0E0F11; color: #F2F2F3; font: inherit; outline: 0";

/// What a plan was asked with: the phrase, and the records that stay.
type Asked = (String, Vec<String>);

fn item(found: &api::EraseItem) -> impl IntoView + use<> {
    let place = match fmt::project(&found.project) {
        project if found.versions > 1 => format!(
            "{} · {} · {}",
            fmt::kind_name(&found.kind),
            project,
            tn("{n} version|{n} versions", found.versions)
        ),
        project => format!("{} · {}", fmt::kind_name(&found.kind), project),
    };
    view! {
        <span style="display: flex; flex-direction: column; min-width: 0">
            <span class="pre">{found.title.clone()}</span>
            <span class="t3" style="font-size: 12px">{place}</span>
        </span>
    }
}

/// A heading and the records under it, which stay as they are.
fn stays(label: &'static str, found: Vec<AnyView>) -> impl IntoView {
    (!found.is_empty()).then(|| {
        view! {
            <div style="display: flex; flex-direction: column; gap: 8px">
                <span class="t2">{tr(label)}</span>
                {found}
            </div>
        }
    })
}

/// The dialog. `close` is told whether the record is gone.
#[component]
pub fn EraseDialog(id: String, close: Callback<bool>) -> impl IntoView {
    let id = StoredValue::new(id);
    // The plan on screen, with what it was asked with.
    let plan = RwSignal::new(None::<(Asked, api::ErasePlan)>);
    let done = RwSignal::new(None::<api::ErasePlan>);
    let busy = RwSignal::new(false);
    let wrong = RwSignal::new(None::<String>);
    let phrase = RwSignal::new(String::new());
    let title = RwSignal::new(String::new());
    let send = move |path: &'static str, body: Value| async move {
        let info = api::get::<api::StoreInfo>("/api/store").await?;
        let mut body = body;
        body["token"] = info.token.into();
        body["id"] = id.get_value().into();
        api::post_json::<api::ErasePlan>(path, &body).await
    };
    let look = move |keep: Vec<String>| {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        wrong.set(None);
        let asked = (phrase.get_untracked(), keep);
        leptos::task::spawn_local(async move {
            let body = json!({ "phrase": asked.0, "keep": asked.1 });
            let answer = send("/api/records/erase-plan", body).await;
            // The dialog may have been closed meanwhile.
            let _ = busy.try_set(false);
            match answer {
                Ok(fresh) => {
                    let _ = plan.try_set(Some((asked, fresh)));
                }
                Err(failure) => {
                    // An old plan must not be carried out after a refusal.
                    let _ = plan.try_set(None);
                    let _ = wrong.try_set(Some(failure.sentence()));
                }
            }
        });
    };
    look(Vec::new());
    let kept = move || plan.with_untracked(|p| p.as_ref().map(|(a, _)| a.1.clone()).unwrap_or_default());
    let turn = move |of: String, goes: bool| {
        let mut keep = kept();
        keep.retain(|k| *k != of);
        if !goes {
            keep.push(of);
        }
        look(keep);
    };
    // The phrase was changed after the plan was made.
    let stale = move || plan.with(|p| p.as_ref().is_none_or(|(a, _)| phrase.with(|now| *now != a.0)));
    let named = move || {
        plan.with(|p| {
            let first = p.as_ref().and_then(|(_, p)| p.records.first());
            first.is_some_and(|r| !r.title.trim().is_empty() && title.with(|t| t.trim() == r.title.trim()))
        })
    };
    let ready = move || named() && !stale() && !busy.get();
    let erase = move || {
        if !untrack(ready) {
            return;
        }
        let Some(((phrase, keep), shown)) = plan.get_untracked() else {
            return;
        };
        busy.set(true);
        wrong.set(None);
        let body = json!({ "phrase": phrase, "keep": keep, "seen": shown.seen, "title": title.get_untracked() });
        leptos::task::spawn_local(async move {
            let answer = send("/api/records/erase", body).await;
            let _ = busy.try_set(false);
            match answer {
                Ok(gone) => {
                    let _ = done.try_set(Some(gone));
                }
                Err(failure) => {
                    let _ = plan.try_set(None);
                    let _ = wrong.try_set(Some(failure.sentence()));
                }
            }
        });
    };
    let leave = move || {
        if !busy.get_untracked() {
            close.run(done.with_untracked(Option::is_some));
        }
    };
    let panel = NodeRef::<leptos::html::Div>::new();
    Effect::new(move |_| {
        if let Some(panel) = panel.get() {
            let _ = panel.focus();
        }
    });

    let shown = move || {
        plan.get().map(|((_, keep), p)| {
            let records = p.records.iter().enumerate().map(|(at, r)| {
                let id = r.id.clone();
                let name = r.title.clone();
                view! {
                    <label style="display: grid; grid-template-columns: 16px minmax(0, 1fr); gap: 10px">
                        <input type="checkbox" checked=true disabled=move || at == 0 || busy.get() aria-label=name on:change=move |_| turn(id.clone(), false) style="margin: 3px 0 0; accent-color: #FF6B6B"/>
                        {item(r)}
                    </label>
                }
            }).collect_view();
            // One the person took out stays in reach: its box brings it back.
            let beside = p.beside.iter().map(|r| {
                if keep.contains(&r.id) {
                    let id = r.id.clone();
                    let name = r.title.clone();
                    view! {
                        <label style="display: grid; grid-template-columns: 16px minmax(0, 1fr); gap: 10px">
                            <input type="checkbox" disabled=move || busy.get() aria-label=name on:change=move |_| turn(id.clone(), true) style="margin: 3px 0 0"/>
                            {item(r)}
                        </label>
                    }.into_any()
                } else {
                    item(r).into_any()
                }
            }).collect();
            let session = p.session.iter().map(|r| item(r).into_any()).collect();
            view! {
                <div style="display: flex; flex-direction: column; gap: 8px; padding: 14px 16px; border-radius: 10px; background: #0E0F11">
                    <span style="font-weight: 500">{tr("Erased here, in the shared store and on your other machines after their next sync:")}</span>
                    {records}
                    <span class="t2">{tn("{n} stored event|{n} stored events", p.events)}</span>
                    {(!p.files.is_empty()).then(|| view! { <span class="t2" style="overflow-wrap: anywhere">{tr("Other files:")}" "<span class="mono" style="font-size: 12px">{p.files.join(", ")}</span></span> })}
                    <span class="t3" style="font-size: 12px">{tr("Old transcripts of these sessions will not be imported again.")}</span>
                </div>
                {stays("These hold the same text and stay:", beside)}
                {stays("Of the same session. They may say the same in other words, and stay:", session)}
                <span class="t2">{tr_dyn(&p.out_of_reach)}</span>
            }
        })
    };
    let first_title = move || {
        plan.with(|p| p.as_ref().and_then(|(_, p)| p.records.first().map(|r| r.title.clone())))
    };
    let body = move || {
        if let Some(gone) = done.get() {
            let text = format!(
                "{} {}, {}.",
                tr("Erased:"),
                tn("{n} record|{n} records", gone.records.len() as u64),
                tn("{n} stored event|{n} stored events", gone.events)
            );
            return view! {
                <span role="status">{text}</span>
                <span class="t2">{tr_dyn(&gone.out_of_reach)}</span>
                <span><button type="button" class="btn" on:click=move |_| leave()>{tr("Close")}</button></span>
            }
            .into_any();
        }
        view! {
            <span class="t2">{tr("Delete takes the record out of every answer and can be undone; its text stays in the history. Erase removes the text itself.")}</span>
            {shown}
            <div style="display: flex; flex-direction: column; gap: 6px">
                <label for="erase-phrase" class="t2">{tr("A word or phrase that must go wherever it is, such as a leaked password (optional)")}</label>
                <span style="display: flex; flex-wrap: wrap; gap: 8px">
                    <span style="flex: 1 1 200px"><input id="erase-phrase" spellcheck="false" autocomplete="off" prop:value=move || phrase.get() on:input=move |ev| phrase.set(event_target_value(&ev)) on:keydown=move |ev| if ev.key() == "Enter" { look(kept()) } style=FIELD/></span>
                    <button type="button" class="btn" disabled=move || busy.get() || !stale() on:click=move |_| look(kept())>{tr("Look again")}</button>
                </span>
            </div>
            {move || wrong.get().map(|why| view! { <span role="alert" style=format!("color: {RED}")>{why}</span> })}
            {move || busy.get().then(|| view! { <span role="status" class="t3">{tr("Working…")}</span> })}
            <div style="display: flex; flex-direction: column; gap: 6px; padding-top: 14px; border-top: 1px solid #232428">
                <label for="erase-title">{tr("This cannot be undone. Type the record's title to erase it:")}</label>
                {move || first_title().map(|t| view! { <span class="pre" style="font-weight: 500; user-select: none">{t}</span> })}
                <input id="erase-title" spellcheck="false" autocomplete="off" prop:value=move || title.get() on:input=move |ev| title.set(event_target_value(&ev)) style=FIELD/>
            </div>
            <span style="display: flex; flex-wrap: wrap; gap: 8px">
                <button type="button" class="btn" disabled=move || !ready() on:click=move |_| erase() style=format!("background: {RED}; color: #0E0F11")>{tr("Erase for good")}</button>
                <button type="button" class="btn" disabled=move || busy.get() on:click=move |_| leave()>{tr("Cancel")}</button>
            </span>
        }
        .into_any()
    };
    view! {
        <div style="position: fixed; inset: 0; z-index: 20; display: flex; align-items: flex-start; justify-content: center; padding: 48px 16px 40px; overflow: auto; box-sizing: border-box">
            <button type="button" class="fade" aria-label=tr("Close") tabindex="-1" on:click=move |_| leave() style="position: fixed; inset: 0; background: rgba(8,9,10,.74); cursor: default"></button>
            <div node_ref=panel class="card modal" role="dialog" aria-modal="true" aria-label=tr("Erase this record for good") tabindex="-1" on:keydown=move |ev| if ev.key() == "Escape" { ev.stop_propagation(); leave() } style="position: relative; width: 560px; max-width: 100%; box-sizing: border-box; padding: 20px; display: flex; flex-direction: column; gap: 16px; outline: 0; box-shadow: 0 24px 80px rgba(0,0,0,.6)">
                <h2 style="margin: 0; font-size: 18px; line-height: 26px; font-weight: 600">{tr("Erase this record for good")}</h2>
                {body}
            </div>
        </div>
    }
}

/// The dialog of an opened record. Once the record is gone its card closes
/// too, and the screen under it asks again for what it lists.
#[component]
pub fn Erasing(open: RwSignal<Option<String>>) -> impl IntoView {
    let shared = ctx();
    let close = Callback::new(move |gone: bool| {
        open.set(None);
        if gone {
            shared.go(shared.screen.get_untracked());
        }
    });
    move || open.get().map(|id| view! { <EraseDialog id=id close=close/> })
}
