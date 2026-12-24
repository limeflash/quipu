//! Privacy controls and local redaction preview.
use crate::{
    api,
    app::Failed,
    fmt::{self, Piece},
    i18n::{tf, tn, tr},
};
use leptos::prelude::*;
use std::time::Duration;

#[component]
pub fn Privacy() -> impl IntoView {
    let about = LocalResource::new(|| async { api::get::<api::About>("/api/about").await });
    let text = RwSignal::new(String::new());
    let address = RwSignal::new(String::new());
    let preview = RwSignal::new(None::<Result<String, api::Failure>>);
    let refused = RwSignal::new(None::<Result<api::Refused, api::Failure>>);
    let on_text = move |ev| {
        let value = event_target_value(&ev);
        text.set(value.clone());
        preview.set(None);
        set_timeout(
            move || {
                if text.get_untracked() == value && !value.is_empty() {
                    leptos::task::spawn_local(async move {
                        let r = api::redact(&value).await;
                        if text.get_untracked() == value {
                            preview.set(Some(r));
                        }
                    });
                }
            },
            Duration::from_millis(300),
        );
    };
    let on_address = move |ev| {
        let value = event_target_value(&ev);
        address.set(value.clone());
        refused.set(None);
        set_timeout(
            move || {
                if address.get_untracked() == value && !value.is_empty() {
                    leptos::task::spawn_local(async move {
                        let r = api::get::<api::Refused>(&format!(
                            "/api/refused?address={}",
                            api::enc(&value)
                        ))
                        .await;
                        if address.get_untracked() == value {
                            refused.set(Some(r));
                        }
                    });
                }
            },
            Duration::from_millis(300),
        );
    };
    view! { <div style="flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 16px"><section class="card" style="padding: 20px; display: flex; flex-direction: column; gap: 12px"><div style="display: flex; align-items: baseline; gap: 10px"><h1 style="margin: 0; font-size: 18px; line-height: 26px; font-weight: 600; letter-spacing: -0.01em">{tr("Privacy")}</h1><span class="t2">{tr("Secrets are removed before anything touches the disk")}</span></div><span class="t3 mono" style="font-size: 12px">{tr("[ TRY IT. RUNS ON THIS MACHINE ]")}</span><div style="display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 12px"><label class="t3" style="display: flex; flex-direction: column; gap: 6px; font-size: 12px">{tr("Paste any text")}<textarea on:input=on_text spellcheck="false" style="height: 120px; resize: none; padding: 10px 12px; border: 1px solid #232428; border-radius: 10px; background: #0E0F11; color: #F2F2F3; font: 12px/20px 'Geist Mono', ui-monospace, monospace; outline: 0"></textarea></label><div class="t3" style="display: flex; flex-direction: column; gap: 6px; font-size: 12px">{tr("What would be stored")}<div class="mono" style="height: 120px; box-sizing: border-box; overflow: auto; padding: 10px 12px; border-radius: 10px; background: #0E0F11; color: #DCDCDF; font-size: 12px; line-height: 20px; white-space: pre-wrap; overflow-wrap: anywhere">{move || preview.get().and_then(Result::ok).map(|s| fmt::pieces(&s, &[]).into_iter().map(|p| match p { Piece::Secret(k) => view!{<span style="padding: 1px 6px; border-radius: 5px; background: #232428; color: #9A9BA1">{format!("[SECRET:{k}]")}</span>}.into_any(), Piece::Code(t) => view!{<span>{format!("`{t}`")}</span>}.into_any(), Piece::Plain(t) | Piece::Hit(t) => view!{<span>{t}</span>}.into_any() }).collect_view())}</div></div></div>
    {move || preview.get().map(|r| match r { Err(f) => view!{<Failed failure=f/>}.into_any(), Ok(s) => { let n = fmt::pieces(&s, &[]).iter().filter(|p| matches!(p, Piece::Secret(_))).count(); let note = if n == 0 { tr("Nothing here looks like a secret. ").to_string() } else { tn("{n} secret would be removed. |{n} secrets would be removed. ", n as u64) }; view!{<span class="t3">{format!("{note}{}", tr("This is the same scanner that reads every captured event"))}</span>}.into_any() } })}</section>
    {move || about.get().map(|r| match r { Err(f) => view!{<Failed failure=f/>}.into_any(), Ok(a) => view!{<section class="card" style="padding: 20px; display: flex; flex-direction: column; gap: 10px"><span class="t3 mono" style="font-size: 12px">{tr("[ REPOSITORIES THIS SPACE REFUSES ]")}</span><div style="display: flex; flex-wrap: wrap; gap: 6px">{if a.deny_remotes.is_empty() { view!{<span class="t2">{tr("None. This space records every repository")}</span>}.into_any() } else { a.deny_remotes.into_iter().map(|p| view!{<span class="mono" style="padding: 2px 8px; border-radius: 6px; background: #232428; font-size: 12px">{p}</span>}).collect_view().into_any() }}</div><label class="t3" style="display: flex; align-items: center; gap: 10px; font-size: 12px">{tr("Test a repository address")}<input on:input=on_address spellcheck="false" style="flex: 1; height: 32px; padding: 0 10px; border: 1px solid #232428; border-radius: 8px; background: #0E0F11; color: #F2F2F3; font: 12px 'Geist Mono', ui-monospace, monospace; outline: 0"/></label>{move || refused.get().map(|r| match r { Err(f) => view!{<Failed failure=f/>}.into_any(), Ok(r) => { let (color,line) = match r.key { None => ("#5C5D63", tr("Not a repository address").to_string()), Some(k) if r.refused => ("#FF6B6B", tf("{key} is refused, it matches {pattern}. Nothing from it is captured", &[("key", k), ("pattern", r.pattern.unwrap_or_default())])), Some(k) => ("#3DDC6E", tf("{key} is allowed in this space", &[("key", k)])) }; view!{<div style="display: flex; align-items: center; gap: 8px"><span style=format!("width:8px;height:8px;border-radius:2px;background:{color}")></span><span>{line}</span></div>}.into_any() } })}</section><section class="card" style="padding: 20px; display: flex; flex-direction: column; gap: 12px"><div style="display: flex; align-items: center; gap: 12px; padding-top: 12px; border-top: 1px solid #232428"><span style="flex: 1">{tn("Raw events are kept for {n} day on this machine and are never synced|Raw events are kept for {n} days on this machine and are never synced", u64::from(a.event_retention_days))}<br/><span class="t3">{tn("Records and summaries stay. Session timelines for the last {n} day are lost|Records and summaries stay. Session timelines for the last {n} days are lost", u64::from(a.event_retention_days))}</span></span><button type="button" class="btn" disabled title=tr("Not available yet") style="color: #FF6B6B">{tr("Delete all raw events")}</button></div></section>}.into_any() })}
    </div> }
}
