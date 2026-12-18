//! The keys the models need, and a place to put one.
//!
//! A key typed here goes to the server once, is tried against the provider
//! and kept (in the space's private credentials file) only if the provider
//! takes it. It is never shown again, and the field is emptied either way.

use leptos::prelude::*;

use crate::api;
use crate::app::Failed;
use crate::i18n::{tf, tr};

/// What the last try of each key said, by key name: (name, ok, text). It lives
/// above the rows because a saved key makes the list ask again, and the rows
/// are drawn anew.
type Results = RwSignal<Vec<(String, bool, String)>>;

/// One key: what it is for, whether it is there, and a field.
#[component]
fn KeyRow(
    key: api::ModelKey,
    token: String,
    results: Results,
    /// Asks the list again once something was saved.
    reload: Callback<()>,
) -> impl IntoView {
    let value = RwSignal::new(String::new());
    let shown = RwSignal::new(false);
    let busy = RwSignal::new(false);
    let name = key.name.clone();
    let name_said = key.name.clone();
    let rejected = key.rejected_at.clone();
    let (swatch, state_color, state) = if let Some(at) = &rejected {
        let time = crate::fmt::clock(at);
        (
            "#FF6B6B",
            "#FF6B6B",
            if key.name == crate::screens::access_hint::CLAUDE_TOKEN {
                tf(
                    "Refused, seen {time}. Models that use it don’t answer until you paste a new one",
                    &[("time", time)],
                )
            } else {
                tf(
                    "Rejected by {provider}, seen {time}. Models that use it don’t answer until you paste a new one",
                    &[("provider", key.label.clone()), ("time", time)],
                )
            },
        )
    } else if key.in_file {
        (
            "#3DDC6E",
            "#C9CACE",
            tr("Saved. A hook started by an agent can use it").to_string(),
        )
    } else if key.set {
        (
            "#F5C518",
            "#F5C518",
            tr(
                "Only in the environment of this page\u{2019}s program. A hook started by an agent does not see that: save it here too",
            )
            .to_string(),
        )
    } else {
        (
            "#FF6B6B",
            "#FF6B6B",
            tr("Missing. Events wait in the queue and no records are written from them")
                .to_string(),
        )
    };
    let placeholder = if rejected.is_some() {
        tr("Paste the new key")
    } else if key.in_file {
        tr("Paste a new key to replace it")
    } else {
        tr("Paste the key")
    };
    let aria = tf("{label} key", &[("label", key.label.clone())]);
    let save = move |_| {
        let typed = value.get_untracked().trim().to_string();
        if busy.get_untracked() || typed.is_empty() {
            return;
        }
        busy.set(true);
        results.update(|r| r.retain(|(n, ..)| *n != name));
        let body = serde_json::json!({ "token": token, "name": name, "value": typed });
        let name = name.clone();
        leptos::task::spawn_local(async move {
            let answer = api::post_json::<api::KeyResult>("/api/models/key", &body).await;
            drop(body);
            // Whatever the answer, what was typed is not kept in the page.
            value.set(String::new());
            shown.set(false);
            busy.set(false);
            let said = match answer {
                Ok(result) if result.ok => {
                    let ms = result.probes.first().and_then(|p| p.ms).unwrap_or(0);
                    // A key taken while the model was busy: it is saved, and
                    // the service's words say what it answered.
                    let busy = result.probes.first().and_then(|p| p.said.clone());
                    reload.run(());
                    (
                        true,
                        match busy {
                            Some(why) => tf(
                                "Saved. The service took the key but could not answer now: {why}",
                                &[("why", why)],
                            ),
                            None => tf(
                                "The provider took it ({ms} ms). Saved",
                                &[("ms", ms.to_string())],
                            ),
                        },
                    )
                }
                Ok(result) => {
                    let why = result
                        .probes
                        .iter()
                        .find_map(|p| p.said.clone())
                        .unwrap_or_else(|| tr("the provider did not take it").to_string());
                    (false, tf("Not saved. {why}", &[("why", why)]))
                }
                Err(failure) => (false, failure.sentence()),
            };
            results.update(|r| r.push((name, said.0, said.1)));
        });
    };
    let empty = move || value.with(|v| v.trim().is_empty());
    view! {
        <div class="keybox" style="display: flex; flex-direction: column; gap: 10px; padding: 14px; border-radius: 10px; background: #0E0F11">
            <div style="display: flex; align-items: baseline; gap: 10px">
                <span style="font-weight: 600">{key.label.clone()}</span>
                <span class="mono t2" style="font-size: 12px">{key.name.clone()}</span>
                <span class="mono t3" style="margin-left: auto; font-size: 12px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap">{key.models.join(", ")}</span>
            </div>
            <div style="display: flex; align-items: center; gap: 8px">
                <span style=format!("width:8px;height:8px;border-radius:2px;flex:none;box-sizing:border-box;{}", if rejected.is_some() { format!("border:1.5px solid {swatch}") } else { format!("background:{swatch}") })></span>
                <span style=format!("color:{state_color}")>{state}</span>
            </div>
            <div class="wrap-narrow" style="display: flex; align-items: center; gap: 8px">
                <span style="flex: 1; display: flex; align-items: center; gap: 8px; height: 34px; padding: 0 10px; border: 1px solid #303136; border-radius: 8px; background: #17181B">
                    <input
                        type=move || if shown.get() { "text" } else { "password" }
                        prop:value=move || value.get()
                        on:input=move |ev| value.set(event_target_value(&ev))
                        placeholder=placeholder
                        aria-label=aria
                        id=crate::screens::access_hint::key_input_id(&key.name)
                        spellcheck="false"
                        autocomplete="off"
                        style="flex: 1; min-width: 0; background: none; border: 0; outline: 0; color: #F2F2F3; font: 12px 'Geist Mono', ui-monospace, monospace"
                    />
                    <button type="button" class="t2" style="font-size: 12px" on:click=move |_| shown.update(|s| *s = !*s)>
                        {move || if shown.get() { tr("Hide") } else { tr("Show") }}
                    </button>
                </span>
                <button
                    type="button"
                    class="btn"
                    disabled=move || busy.get() || empty()
                    on:click=save
                    style=move || if busy.get() || empty() { "opacity:.45;cursor:not-allowed" } else { "background:#F2F2F3;color:#0E0F11" }
                >
                    {move || if busy.get() { tr("Trying it\u{2026}") } else { tr("Save and test") }}
                </button>
            </div>
            {move || {
                let said = results.with(|r| r.iter().find(|(n, ..)| *n == name_said).cloned());
                said.filter(|_| !busy.get()).map(|(_, ok, text)| view! {
                    <span style=format!("font-size: 12px;color:{}", if ok { "#3DDC6E" } else { "#FF6B6B" })>{text}</span>
                })
            }}
        </div>
    }
}

#[component]
pub fn ModelKeys(
    /// Counts up when the models changed, so the list is asked for again.
    version: RwSignal<u32>,
) -> impl IntoView {
    let info = LocalResource::new(move || {
        version.track();
        async { api::get::<api::ModelKeys>("/api/models/keys").await }
    });
    let reload = Callback::new(move |()| info.refetch());
    let results: Results = RwSignal::new(Vec::new());
    view! {
        {move || info.get().map(|answer| match answer {
            Err(failure) => view! { <Failed failure=failure/> }.into_any(),
            Ok(keys) if keys.keys.is_empty() => ().into_any(),
            Ok(keys) => {
                let token = keys.token.clone();
                view! {
                    <section class="card" style="padding: 20px; display: flex; flex-direction: column; gap: 12px">
                        <div style="display: flex; align-items: baseline; gap: 10px">
                            <span class="t3 mono" style="font-size: 12px">{tr("[ KEYS ]")}</span>
                            <span class="t2">{tr("The models above need these to answer")}</span>
                        </div>
                        {keys.keys.into_iter().map(|key| view! { <KeyRow key=key token=token.clone() results=results reload=reload/> }).collect_view()}
                        <span class="t3" style="font-size: 12px">
                            {tr("A key is tried with one real request first and kept only if the provider takes it. It is stored in a file only you can read and is never shown again")}
                        </span>
                    </section>
                }.into_any()
            }
        })}
    }
}
