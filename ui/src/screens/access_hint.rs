//! The note under a model that cannot answer because it is not signed in or
//! its key was refused: what happened, when it was seen, and the one thing
//! that fixes it (a command to copy, or the key field to open).
use crate::{
    api, fmt,
    i18n::{tf, tr},
};
use leptos::prelude::*;
use std::time::Duration;

/// The token Claude Code is run with when one is set. Refused, it is
/// replaced like a key, though its agent calls that a sign-in.
pub const CLAUDE_TOKEN: &str = "QUIPU_CLAUDE_TOKEN";

/// The id of a key's input in the keys box, so a note can open it.
pub fn key_input_id(name: &str) -> String {
    format!("key-{name}")
}

/// Scrolls to a key's input and puts the cursor in it.
pub fn open_key(name: &str) {
    let id = key_input_id(name);
    let Some(el) = window().document().and_then(|d| d.get_element_by_id(&id)) else {
        return;
    };
    // Into the middle of the window, as the design has it.
    let top = el.get_bounding_client_rect().top();
    let half = window()
        .inner_height()
        .ok()
        .and_then(|h| h.as_f64())
        .unwrap_or(0.0)
        / 2.0;
    window().scroll_by_with_x_and_y(0.0, top - half + 20.0);
    if let Some(input) = wasm_bindgen::JsCast::dyn_ref::<web_sys::HtmlElement>(&el) {
        let _ = input.focus();
    }
}

/// The words under the name of a model that cannot answer: "Sign-in
/// needed" or "Key rejected".
pub fn word(access: &api::Access) -> &'static str {
    if access.kind == "signin" {
        tr("Sign-in needed")
    } else {
        tr("Key rejected")
    }
}

/// The note itself. `provider` is the provider's name as the page writes
/// it; `then` is what follows the sentence for a refused key (the second
/// opinion says what happens to the records meanwhile).
pub fn hint(access: api::Access, provider: String, then: Option<&'static str>) -> impl IntoView {
    let token = access.key == CLAUDE_TOKEN;
    let text = if token {
        tr("The Claude Code token Quipu uses was refused, so this model won’t answer. Make a new one in a terminal and paste it below").to_string()
    } else if access.kind == "signin" {
        tf(
            "{agent} on this computer isn’t signed in, so this model won’t answer. Sign in from a terminal, then press Probe",
            &[("agent", access.agent.clone())],
        )
    } else {
        let mut t = tf(
            "{provider} rejected the key. Paste a new one and the model is checked again",
            &[("provider", provider)],
        );
        if let Some(then) = then {
            t.push_str(". ");
            t.push_str(tr(then));
        }
        t
    };
    let seen = tf("seen {time}", &[("time", fmt::clock(&access.seen))]);
    let copied = RwSignal::new(false);
    let command = access.command.clone();
    let copy = {
        let command = command.clone();
        move |_| {
            let _ = window().navigator().clipboard().write_text(&command);
            copied.set(true);
            set_timeout(move || copied.set(false), Duration::from_secs(2));
        }
    };
    let chip = (!command.is_empty()).then(|| {
        view! {
            <div style="display: flex; align-items: center; gap: 8px; max-width: 400px; height: 40px; padding: 0 6px 0 12px; border: 1px solid #303136; border-radius: 8px; background: #17181B">
                <span class="mono t3" aria-hidden="true" style="font-size: 12px">"$"</span>
                <span class="mono" style="flex: 1; min-width: 0; font-size: 12px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap">{command}</span>
                <button type="button" class="btn" aria-live="polite" on:click=copy style=move || format!("height: 28px; padding: 0 10px; font-size: 12px; font-weight: 400; display: flex; align-items: center; gap: 6px; white-space: nowrap;{}", if copied.get() { " color: #3DDC6E" } else { "" })>
                    {move || if copied.get() {
                        view! { <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 12.5l4.5 4.5L19 7"></path></svg> }.into_any()
                    } else {
                        view! { <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="9" y="9" width="11" height="11" rx="2"></rect><path d="M5 15V6a2 2 0 0 1 2-2h8"></path></svg> }.into_any()
                    }}
                    {move || if copied.get() { tr("Copied") } else { tr("Copy") }}
                </button>
            </div>
        }
    });
    let replace = (access.kind == "key" || token).then(|| {
        let key = access.key.clone();
        view! {
            <div style="display: flex; flex-wrap: wrap; align-items: center; gap: 12px">
                <button type="button" class="btn" on:click=move |_| open_key(&key) style="height: 32px; background: #F2F2F3; color: #0E0F11">{tr("Replace key")}</button>
                <span class="t3" style="font-size: 12px">{tr("Opens the key field below. The old key is never shown")}</span>
            </div>
        }
    });
    view! {
        <div class="acc-hint" role="note">
            <div style="display: flex; align-items: baseline; gap: 16px; padding-top: 12px; border-top: 1px solid #232428">
                <span style="flex: 1; min-width: 0; font-size: 13px; line-height: 20px; color: #C9CACE">{text}</span>
                <span class="mono t3" style="flex: none; font-size: 11px">{seen}</span>
            </div>
            {chip}
            {replace}
        </div>
    }
}
