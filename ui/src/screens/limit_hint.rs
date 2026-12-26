//! The note under a model that waits: its usage limit is spent, or its last
//! call failed. It says when the model is asked again, and keeps what the
//! provider answered behind a button, so that no raw answer lies on the page.
use crate::{
    api, fmt,
    i18n::{tf, tr},
    screens::model_ops::Ops,
};
use leptos::prelude::*;

pub use crate::screens::bits::AMBER;

/// The words under the name of a model whose limit is spent.
pub fn spent(limit: &api::Limit) -> &'static str {
    match limit.window.as_str() {
        "weekly" => tr("Weekly limit used up"),
        "monthly" => tr("Monthly limit used up"),
        "daily" => tr("Daily limit used up"),
        "5-hour" => tr("5-hour limit used up"),
        _ => tr("Usage limit used up"),
    }
}

/// `Error 502` for an answer that starts with `HTTP 502`.
pub fn error_word(said: &str) -> Option<String> {
    let code: String = plain(said)
        .strip_prefix("HTTP ")?
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    (!code.is_empty()).then(|| tf("Error {code}", &[("code", code)]))
}

/// A probe puts its class before what was said: `Quota: HTTP 429…`.
fn plain(said: &str) -> &str {
    ["Quota: ", "Retired: ", "Auth: ", "Transient: ", "Output: "]
        .iter()
        .find_map(|class| said.strip_prefix(class))
        .unwrap_or(said)
}

/// The provider's answer as a person can read it: the kind of error and its
/// sentence when the answer is JSON of the usual shape, else as it came.
fn readable(said: &str) -> String {
    let said = plain(said);
    let Some((head, body)) = said.split_once(": ") else {
        return said.to_string();
    };
    let Ok(json) = serde_json::from_str::<serde_json::Value>(body) else {
        return said.to_string();
    };
    let error = json.get("error").unwrap_or(&json);
    let text = |key: &str| error.get(key).and_then(|v| v.as_str()).unwrap_or("");
    match (text("type"), text("message")) {
        (_, "") => said.to_string(),
        ("", message) => format!("{head}\n{message}"),
        (kind, message) => format!("{head} {kind}\n{message}"),
    }
}

/// `13:20` today, `26 Nov, 00:00` on another day.
fn when(iso: &str) -> String {
    if fmt::day_of(iso) == fmt::Day::Today {
        fmt::clock(iso)
    } else {
        fmt::date_time(iso)
    }
}

/// What the note under a waiting model says. `more` is whether another
/// model in use follows it.
pub fn sentence(m: &api::Model, provider: &str, more: bool) -> String {
    let who = || ("provider", provider.to_string());
    let next = m.until.as_deref().map(when).unwrap_or_default();
    let Some(limit) = &m.limit else {
        let form = if error_word(&m.detail).is_some() {
            "{provider} answered with an error. Quipu tries this model again at {time}"
        } else {
            "No answer from {provider}. Quipu tries this model again at {time}"
        };
        return tf(form, &[who(), ("time", next)]);
    };
    let Some(resets) = &limit.resets_at else {
        return tf(
            "{provider} did not say when its limit resets. Quipu tries this model again at {time}",
            &[who(), ("time", next)],
        );
    };
    let mut text = tf(
        if more {
            "{provider} takes requests again on {when}. Until then Quipu skips this model and goes to the next one"
        } else {
            "{provider} takes requests again on {when}. Until then Quipu skips this model"
        },
        &[who(), ("when", when(resets))],
    );
    if !limit.link.is_empty() {
        text.push_str(". ");
        text.push_str(&tf(
            "To use it sooner, let {provider} charge your balance, then press Probe",
            &[who()],
        ));
    }
    text
}

/// The note itself. `link` is where the limit can be lifted; the server lets
/// only the provider's own address through.
pub fn hint(
    ops: Ops,
    name: String,
    text: String,
    seen: Option<String>,
    link: String,
    said: &str,
) -> impl IntoView + use<> {
    let raw = readable(said);
    let open = {
        let name = name.clone();
        Signal::derive(move || ops.raw_open.with(|o| o.contains(&name)))
    };
    let flip = move |_| {
        ops.raw_open.update(|o| {
            if o.contains(&name) {
                o.retain(|n| *n != name);
            } else {
                o.push(name.clone());
            }
        });
    };
    let link = link.starts_with("https://").then(|| {
        view! {
            <a class="btn md-go" href=link target="_blank" rel="noopener noreferrer">
                {tr("Turn on Use balance")}
                <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M7 17L17 7M9 7h8v8"></path></svg>
            </a>
        }
    });
    view! {
        <div class="md-hint" role="note">
            <p>{text}</p>
            {link}
            <div class="md-hr">
                <button type="button" class="md-rb" aria-expanded=move || open.get().to_string() on:click=flip>
                    {move || if open.get() { tr("Hide the provider’s answer") } else { tr("Show the provider’s answer") }}
                    {crate::screens::bits::chevron()}
                </button>
                {seen.map(|t| view! { <span class="t3">{tf("seen {time}", &[("time", when(&t))])}</span> })}
            </div>
            {move || open.get().then(|| view! { <div class="mono md-raw q-in" dir="ltr">{raw.clone()}</div> })}
        </div>
    }
}
