//! The records about the user.
use crate::{
    api,
    app::{Failed, Text, ctx},
    fmt,
    i18n::tr,
};
use leptos::prelude::*;

#[component]
pub fn User() -> impl IntoView {
    let data = LocalResource::new(move || async move { api::get::<api::User>("/api/user").await });
    view! { <div style="flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 16px"><crate::screens::permissions::Permissions changed=Callback::new(move |()| data.refetch())/><section class="card" style="min-width: 0; padding: 20px 8px 8px; display: flex; flex-direction: column; gap: 4px">
        <div style="display: flex; align-items: baseline; gap: 10px; padding: 0 12px 8px"><h1 style="margin: 0; font-size: 18px; line-height: 26px; font-weight: 600; letter-spacing: -0.01em">{tr("About you")}</h1><span class="t2">{tr("Agents get these in every project. Rules come first")}</span></div>
        {move || data.get().map(|result| match result {
            Err(failure) => view! { <Failed failure=failure/> }.into_any(),
            Ok(data) if data.results.is_empty() => view! { <span class="t2" style="padding: 4px 12px 12px">{tr("Nothing yet. Rules and facts about you are collected from what you tell agents")}</span> }.into_any(),
            Ok(data) => [ ("[ RULES ]", "preference"), ("[ FACTS ]", "user_fact") ].into_iter().filter_map(|(label, kind)| {
                let items: Vec<_> = data.results.iter().filter(|r| r.kind == kind).cloned().collect();
                if items.is_empty() { return None; }
                Some(view! { <span class="t3 mono" style="font-size: 11px; padding: 10px 12px 4px">{tr(label)}</span>
                    {items.into_iter().map(|r| { let id = r.id.clone(); let (machine_id, ago) = (r.machine.clone(), fmt::ago(&r.written_at));
                        view! { <button type="button" class="row" on:click=move |_| ctx().record.set(Some(id.clone())) style="width: 100%; display: grid; grid-template-columns: 8px minmax(0, 1fr) auto; gap: 12px; align-items: baseline; padding: 10px 12px; border-radius: 10px">
                            <span style="width:8px;height:8px;border-radius:2px;background:#E2A85A"></span><span style="display: flex; flex-direction: column; gap: 2px; min-width: 0"><span>{r.title}</span><span class="t3" style="font-size: 12px"><Text text=r.what/></span></span><span class="t3" style="font-size: 12px; white-space: nowrap"><fmt::MachineName id=machine_id/>" · "{ago}</span>
                        </button> }
                    }).collect_view()}
                })
            }).collect_view().into_any(),
        })}
    </section></div> }
}
