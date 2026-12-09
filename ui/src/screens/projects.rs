//! The projects in this space.
use crate::{
    api,
    app::{Failed, ctx},
    fmt,
    i18n::{tf, tr},
};
use leptos::prelude::*;

#[component]
pub fn Projects() -> impl IntoView {
    let data =
        LocalResource::new(move || async move { api::get::<api::Projects>("/api/projects").await });
    view! { <section class="card" style="flex: 1; align-self: flex-start; min-width: 0; padding: 20px 8px 8px; display: flex; flex-direction: column; gap: 8px">
            <div style="display: flex; align-items: baseline; gap: 10px; padding: 0 12px 4px"><h1 style="margin: 0; font-size: 18px; line-height: 26px; font-weight: 600; letter-spacing: -0.01em">{tr("Projects")}</h1><span class="t2">{move || data.get().and_then(Result::ok).map(|d| {
        let synced = ctx().status.with(|s| s.as_ref().and_then(|s| s.as_ref().ok()).is_some_and(|s| s.sync.as_ref().is_some_and(|sync| sync.paired)));
        let n = d.projects.iter().filter(|p| p.records > 0).count().to_string();
        if synced {
            tf("{n} with records. They sync to this space's other machines", &[("n", n)])
        } else {
            tf("{n} with records. None leave this machine, because no store is connected", &[("n", n)])
        }
    })}</span></div>
            <div class="t3" style="display: grid; grid-template-columns: minmax(0, 1fr) 64px 96px 96px 96px; gap: 16px; padding: 0 12px; font-size: 12px"><span>{tr("Project")}</span><span style="text-align: right">{tr("Records")}</span><span>{tr("Last written")}</span><span>{tr("Machines")}</span><span>{tr("Sharing")}</span></div>
            <div style="display: flex; flex-direction: column; gap: 2px">{move || data.get().map(|result| match result {
                Err(failure) => view! { <Failed failure=failure/> }.into_any(),
                Ok(d) if d.projects.is_empty() => view! { <span class="t2" style="padding: 4px 12px 12px">{tr("No projects yet")}</span> }.into_any(),
                Ok(d) => d.projects.into_iter().enumerate().map(|(i, p)| { let key = p.key.clone(); let color = ["#4C8DFF", "#3DDC6E", "#F2468E", "#9B6BFF", "#22C7D9", "#F5C518", "#A1A1AA", "#FF8A3D", "#FF4D5E"][i % 9];
                    view! { <button type="button" class="row" on:click=move |_| { ctx().project_card.set(Some(key.clone())); } style="width: 100%; display: grid; grid-template-columns: minmax(0, 1fr) 64px 96px 96px 96px; gap: 16px; align-items: center; padding: 10px 12px; border-radius: 10px">
                        <span style="display: flex; align-items: center; gap: 10px; min-width: 0"><span style=format!("width:8px;height:8px;border-radius:2px;flex:none;background:{color}")></span><span style="display: flex; flex-direction: column; min-width: 0"><span>{fmt::project(&p.key)}</span><span class="t3 mono" style="font-size: 12px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap">{p.key}</span></span></span>
                        <span style="text-align: right; font-variant-numeric: tabular-nums">{fmt::count(p.records as u64)}</span><span class="t2">{fmt::ago(&p.last_written_at)}</span><span class="t2 mono" style="font-size: 12px">"—"</span><span class="t3">"—"</span>
                    </button> }
                }).collect_view().into_any(),
            })}</div>
        </section> }
}
