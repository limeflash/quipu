//! The session opened over the current screen.
use super::sessions::state_word;
use crate::{
    api,
    app::{Failed, Text, ctx},
    fmt,
    i18n::tr,
};
use leptos::prelude::*;

#[component]
pub fn SessionModal(id: String) -> impl IntoView {
    let shared = ctx();
    let detail = LocalResource::new(move || {
        let id = id.clone();
        async move { api::get::<api::SessionDetail>(&format!("/api/sessions/{}", api::enc(&id))).await }
    });
    view! {
      <div style="position: fixed; inset: 0; z-index: 10; display: flex; align-items: flex-start; justify-content: center; padding: 64px 20px 40px; overflow: auto; box-sizing: border-box">
        <button type="button" class="fade" aria-label=tr("Close") on:click=move |_| shared.session.set(None) style="position: fixed; inset: 0; background: rgba(8,9,10,.74); cursor: default"></button>
        <aside class="card modal" role="dialog" aria-modal="true" aria-label=tr("Session") style="position: relative; flex: none; width: 640px; box-sizing: border-box; box-shadow: 0 24px 80px rgba(0,0,0,.6); padding: 20px; display: flex; flex-direction: column; gap: 16px">
          <div style="display: flex; align-items: center; gap: 12px"><span class="t3 mono" style="font-size: 12px">{move || detail.get().and_then(Result::ok).map(|d| { let s = d.session; let word = state_word(&s.state); view! { {format!("{} · {} · ", word, fmt::project(&s.project))}{s.machine.map(|m| view! { <fmt::MachineName id=m/> })} } })}</span><button type="button" class="btn" on:click=move |_| shared.session.set(None) style="margin-left: auto; height: 28px; padding: 0 10px; font-weight: 400">{tr("Close")}</button></div>
          {move || match detail.get() {
            None => ().into_any(), Some(Err(e)) => view! { <Failed failure=e/> }.into_any(), Some(Ok(d)) => {
              let s = d.session; let title = fmt::session_title(&s); let first = s.first_at.as_deref().unwrap_or(""); let last = s.last_at.as_deref().unwrap_or("");
              let times = format!("{} – {} · {}", fmt::date_time(first), fmt::clock(last), fmt::span(first, last));
              let note = match s.state.as_str() { "running" => tr("Still running. It is summarised after the turn ends and the batch is compressed."), "waiting" => tr("Captured. It is waiting for a model to turn it into records."), "unfinished" => tr("The agent stopped before its turn ended and changed no file. It is recorded as it is a day after its last event."), "parked" => tr("Failed three times and was set aside."), "done" => tr("The event timeline stays on this machine for 14 days. Viewing it is not built yet."), _ => "" };
              let blocks = s.summary.map(|sum| vec![("Goal", sum.goal, false), ("Discoveries", sum.discoveries, false), ("Accomplished", sum.accomplished, false), ("Next steps", sum.next_steps, false), ("Files", sum.files, true)]).unwrap_or_default();
              view! { <h2 style="margin: 0; font-size: 18px; line-height: 26px; font-weight: 600; letter-spacing: -0.01em">{title}</h2><span class="t2">{times}</span>
                {blocks.into_iter().filter(|(_, lines, _)| !lines.is_empty()).map(|(name, lines, mono)| view! { <div style="display: flex; flex-direction: column"><span class="t3 mono" style="font-size: 12px; padding-bottom: 6px">{tr(name)}</span>{lines.into_iter().map(|line| view! { <span style="display: grid; grid-template-columns: 20px minmax(0, 1fr); color: #DCDCDF"><span class="mono t3">"●"</span><span class=if mono { "mono" } else { "" }><Text text=line/></span></span> }).collect_view()}</div> }).collect_view()}
                {(!note.is_empty()).then(|| view! { <span class="t2">{note}</span> })}
                <div style="display: flex; flex-direction: column; gap: 2px"><span class="t3 mono" style="font-size: 12px; padding-bottom: 6px">{tr("[ RECORDS FROM THIS SESSION ]")}</span>{d.records.into_iter().map(|r| { let id = r.id; let color = fmt::kind_color(&r.kind); let kind = fmt::kind_name(&r.kind); let when = fmt::ago(&r.written_at); view! { <button type="button" class="row" on:click=move |_| shared.record.set(Some(id.clone())) style="width:100%;display:grid;grid-template-columns:104px minmax(0,1fr) auto;gap:10px;padding:0 10px;border-radius:8px;align-items:center;min-height:32px"><span class="tag" style=format!("color:{color}")>{kind}</span><span>{r.title}</span><span class="t3">{when}</span></button> } }).collect_view()}</div>
              }.into_any()
            }
          }}
        </aside>
      </div>
    }
}
