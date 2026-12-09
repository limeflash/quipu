//! The project card opened over the current screen.
use crate::{
    api,
    app::{Failed, Screen, ctx},
    fmt,
    i18n::{tf, tr},
};
use leptos::prelude::*;

const COLORS: [&str; 9] = [
    "#4C8DFF", "#3DDC6E", "#F2468E", "#9B6BFF", "#22C7D9", "#F5C518", "#A1A1AA", "#FF8A3D",
    "#FF4D5E",
];

#[component]
pub fn ProjectModal(key: String) -> impl IntoView {
    let shared = ctx();
    let request_key = key.clone();
    let block = LocalResource::new(move || {
        let key = request_key.clone();
        async move { api::get::<api::Block>(&format!("/api/block?project={}", api::enc(&key))).await }
    });
    let projects =
        LocalResource::new(move || async move { api::get::<api::Projects>("/api/projects").await });
    let color_key = key.clone();
    let color_key = StoredValue::new(color_key);
    let color = move || {
        projects
            .get()
            .and_then(Result::ok)
            .and_then(|p| {
                p.projects
                    .iter()
                    .position(|p| color_key.with_value(|key| p.key == *key))
            })
            .map(|i| COLORS[i % COLORS.len()])
    };
    let name = fmt::project(&key);
    let full_key = if key.is_empty() {
        tr("sessions outside any repository").to_string()
    } else {
        key.clone()
    };
    view! {
      <div style="position: fixed; inset: 0; z-index: 10; display: flex; align-items: flex-start; justify-content: center; padding: 64px 20px 40px; overflow: auto; box-sizing: border-box">
        <button type="button" class="fade" aria-label=tr("Close") on:click=move |_| shared.project_card.set(None) style="position: fixed; inset: 0; background: rgba(8,9,10,.74); cursor: default"></button>
        <aside class="card modal" role="dialog" aria-modal="true" aria-label=tr("Project") style="position: relative; flex: none; width: 680px; max-width: 100%; box-sizing: border-box; box-shadow: 0 24px 80px rgba(0,0,0,.6); padding: 20px; display: flex; flex-direction: column; gap: 20px">
          <div style="display: flex; align-items: center; gap: 10px"><span style=move || format!("width:8px;height:8px;border-radius:2px;flex:none;background:{}", color().unwrap_or("transparent"))></span><span style="font-size: 18px; font-weight: 600">{name}</span><span class="t3 mono" style="font-size: 12px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap">{full_key}</span><button type="button" class="btn" on:click=move |_| shared.project_card.set(None) style="margin-left: auto; height: 28px; padding: 0 10px; font-weight: 400">{tr("Close")}</button></div>
          {move || projects.get().and_then(Result::err).map(|failure| view! { <Failed failure=failure/> })}
          <div style="display: flex; flex-direction: column; gap: 8px"><span class="t3 mono" style="font-size: 11px">{tr("[ CARD ]")}</span><span class="t3">{tr("The card is built from the events of the last 14 days. It is not built yet")}</span></div>
          {move || block.get().map(|result| match result { Err(failure) => view! { <Failed failure=failure/> }.into_any(), Ok(b) => {
              let used = if b.budget == 0 { 0 } else { ((b.chars as f64 / b.budget as f64 * 40.0).round() as usize).min(40) };
              let size = tf("{n} of {max} characters", &[("n", fmt::count(b.chars as u64)), ("max", fmt::count(b.budget as u64))]);
              let content = b.block.unwrap_or_else(|| tr("Nothing: this project has no records and nothing is known about you yet").into());
              view! { <div style="display: flex; flex-direction: column; gap: 8px"><div style="display: flex; align-items: center; gap: 10px"><span class="t3 mono" style="font-size: 11px">{tr("[ WHAT AN AGENT GETS AT SESSION START ]")}</span><span style="margin-left: auto; display: flex; gap: 2px" aria-hidden="true">{(0..40).map(|j| view! { <span style=move || format!("width:4px;height:4px;border-radius:1px;background:{}", if j < used { color().unwrap_or("transparent") } else { "rgba(255,255,255,.1)" })></span> }).collect_view()}</span><span class="t2" style="font-size: 12px; font-variant-numeric: tabular-nums">{size}</span></div><div class="mono" style="padding: 12px 14px; border-radius: 10px; background: #0E0F11; font-size: 12px; line-height: 20px; color: #C9CACE; white-space: pre-wrap; overflow-wrap: anywhere; max-height: 280px; overflow: auto">{content}</div></div> }.into_any()
          } })}
          <div style="display: flex; align-items: center; gap: 8px; margin: 0 -20px -20px; padding: 14px 20px; border-top: 1px solid #232428"><button type="button" class="btn" on:click=move |_| { shared.query.set(String::new()); shared.project.set(Some(key.clone())); shared.go(Screen::Records); } style="background: #F2F2F3; color: #0E0F11">{tr("Open records")}</button><button type="button" class="btn" disabled title=tr("Not available yet")>{tr("Keep on this machine only")}</button><button type="button" class="btn" disabled title=tr("Not available yet")>{tr("Merge with another key")}</button></div>
        </aside>
      </div>
    }
}
