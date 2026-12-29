//! The searchable, filterable records screen.
use crate::{
    api,
    app::{Failed, Text, ctx},
    fmt,
    i18n::{tf, tr},
};
use leptos::prelude::*;
use std::time::Duration;

fn address(query: &str, project: &Option<String>, kind: &Option<String>, old: bool) -> String {
    let mut path = if query.is_empty() {
        "/api/records?limit=50".to_string()
    } else {
        format!("/api/search?q={}&limit=50", api::enc(query))
    };
    if let Some(p) = project {
        path.push_str(&format!("&project={}", api::enc(p)));
    }
    if let Some(k) = kind {
        path.push_str(&format!("&kind={}", api::enc(k)));
    }
    if old {
        path.push_str("&include_replaced=true");
    }
    path
}
fn words(q: &str) -> Vec<String> {
    q.split_whitespace().map(|s| s.to_lowercase()).collect()
}
fn chip_style(active: bool) -> &'static str {
    if active {
        "display:flex;align-items:center;gap:6px;height:24px;padding:0 8px;border-radius:6px;font-size:12px;transition:background .2s;background:#F2F2F3;color:#0E0F11"
    } else {
        "display:flex;align-items:center;gap:6px;height:24px;padding:0 8px;border-radius:6px;font-size:12px;transition:background .2s;background:#232428;color:#C9CACE"
    }
}
#[component]
pub fn Records() -> impl IntoView {
    let shared = ctx();
    let kind = RwSignal::new(None::<String>);
    let old = RwSignal::new(false);
    let query = RwSignal::new(shared.query.get_untracked().trim().to_string());
    Effect::new(move |_| {
        let q = shared.query.get().trim().to_string();
        if q.is_empty() {
            query.set(q);
        } else {
            let handle =
                set_timeout_with_handle(move || query.set(q), Duration::from_millis(150)).ok();
            on_cleanup(move || {
                if let Some(h) = handle {
                    h.clear();
                }
            });
        }
    });
    let projects =
        LocalResource::new(move || async move { api::get::<api::Projects>("/api/projects").await });
    let last_kinds = RwSignal::new(Vec::<api::KindCount>::new());
    let last_total = RwSignal::new(0usize);
    let extra = RwSignal::new(Vec::<api::Record>::new());
    let next = RwSignal::new(None::<String>);
    let page_error = RwSignal::new(None::<api::Failure>);
    let loading_more = RwSignal::new(false);
    let resource = LocalResource::new(move || {
        let q = query.get();
        let p = shared.project.get();
        let k = kind.get();
        let o = old.get();
        extra.set(Vec::new());
        next.set(None);
        page_error.set(None);
        loading_more.set(false);
        async move {
            let path = address(&q, &p, &k, o);
            if q.is_empty() {
                let result = api::get::<api::Records>(&path).await;
                if let Ok(ref r) = result {
                    last_kinds.set(r.kinds.clone());
                    last_total.set(r.kinds.iter().map(|k| k.count).sum());
                    next.set(r.next_before.clone());
                }
                result.map(|r| (r.total, r.results))
            } else {
                // The kind filter needs its kinds even when the screen opens on a search.
                if last_kinds.get_untracked().is_empty() {
                    if let Ok(list) = api::get::<api::Records>(&address("", &p, &None, o)).await {
                        last_kinds.set(list.kinds);
                    }
                }
                api::get::<api::Search>(&path)
                    .await
                    .map(|r| (r.count, r.results))
            }
        }
    });
    Effect::new(move |_| {
        let mut ids: Vec<String> = resource
            .get()
            .and_then(Result::ok)
            .map(|(_, records)| records.into_iter().map(|r| r.id).collect())
            .unwrap_or_default();
        ids.extend(extra.get().into_iter().map(|r| r.id));
        shared.record_list.set(ids);
    });
    view! {
      <div style="flex: 1; min-width: 0; display: flex; align-items: flex-start; gap: 16px">
      <section class="card" style="flex: 1; min-width: 0; padding: 20px 8px 8px; display: flex; flex-direction: column; gap: 12px">
        <div style="display: flex; align-items: baseline; gap: 10px; padding: 0 12px">
          <h1 style="margin: 0; font-size: 18px; line-height: 26px; font-weight: 600; letter-spacing: -0.01em; overflow: hidden; text-overflow: ellipsis; white-space: nowrap">{move || { let q = query.get(); if !q.is_empty() { q } else { shared.project.get().map(|p| fmt::project(&p)).unwrap_or_else(|| tr("Records").into()) } }}</h1>
          <span class="t2" style="white-space: nowrap">{move || resource.get().and_then(Result::ok).map(|(n, rows)| if query.get().is_empty() { tf("{shown} shown of {total}", &[("shown", fmt::count((rows.len()+extra.get().len()) as u64)), ("total", fmt::count(n as u64))]) } else { tf("{n} found", &[("n", fmt::count(n as u64))]) }).unwrap_or_default()}</span>
        </div>
        <div role="group" aria-label=tr("Filter by kind") style="display: flex; flex-wrap: wrap; gap: 4px; padding: 0 12px">
          <button type="button" style=move || chip_style(kind.get().is_none()) on:click=move |_| kind.set(None)>{tr("All")} <span style="color: #85868C; font-variant-numeric: tabular-nums">{move || if query.get().is_empty() { last_total.get().to_string() } else { String::new() }}</span></button>
          {move || last_kinds.get().into_iter().map(|item| { let k = item.kind.clone(); let k2 = k.clone(); let k3 = k.clone(); let color = fmt::kind_color(&k); view! { <button type="button" style=move || chip_style(kind.get().as_ref() == Some(&k)) on:click=move |_| kind.update(|v| { if v.as_ref() == Some(&k2) { *v = None } else { *v = Some(k2.clone()) } })><span style=format!("width:6px;height:6px;border-radius:2px;background:{color}")></span>{fmt::kind_name(&k3)}<span style="color: #85868C; font-variant-numeric: tabular-nums">{move || if query.get().is_empty() { item.count.to_string() } else { String::new() }}</span></button> } }).collect_view()}
        </div>
        <div style="display: flex; flex-wrap: wrap; align-items: center; gap: 6px 12px; padding: 0 12px">
          <label class="t3" style="display: flex; align-items: center; gap: 6px; font-size: 12px">{tr("Project")} <select class="sel" prop:value=move || shared.project.get().map(|p| format!("p{p}")).unwrap_or_default() on:change=move |ev| { let v = event_target_value(&ev); shared.project.set(v.strip_prefix('p').map(str::to_string)); }><option value="">{tr("Every project")}</option>{move || projects.get().and_then(Result::ok).map(|p| p.projects.into_iter().map(|p| view! { <option value=format!("p{}", p.key) title=p.key.clone()>{fmt::project(&p.key)}</option> }).collect_view())}</select></label>
          <button type="button" aria-pressed=move || old.get().to_string() on:click=move |_| old.update(|o| *o = !*o) class="t2" style="display: flex; align-items: center; gap: 6px; font-size: 12px; margin-left: auto"><span style=move || format!("width:10px;height:10px;border-radius:3px;box-sizing:border-box;{}", if old.get() { "background:#F2F2F3" } else { "border:1px solid #85868C" })></span>{tr("Show out of date")}</button>
        </div>
        {move || projects.get().and_then(Result::err).map(|failure| view! { <Failed failure=failure/> })}
        {move || resource.get().map(|result| match result {
          Err(failure) => view! { <Failed failure=failure/> }.into_any(),
          Ok((_, mut rows)) => { rows.extend(extra.get()); let q = query.get(); let weak = !q.is_empty() && !rows.is_empty() && rows.iter().all(|r| matches!(r.found_by.as_deref(), Some("any word" | "fragments"))); let n = rows.len();
            view! {
              {weak.then(|| view! { <div class="t2" style="padding: 0 12px; font-size: 12px">{tf("0 match every word. {n} match only some and rank lower", &[("n", n.to_string())])}</div> })}
              <div style="display: flex; flex-direction: column; gap: 2px">{rows.into_iter().map(|r| { let id = r.id.clone(); let outdated = r.replaced_by.is_some(); let sw = format!("width:8px;height:8px;flex:none;box-sizing:border-box;border-radius:2px;{}{}", if outdated { format!("border:1px solid {}", fmt::kind_color(&r.kind)) } else { format!("background:{}", fmt::kind_color(&r.kind)) }, if r.doubted { ";opacity:.45" } else { "" }); let title_style = format!("{}color:{}", if outdated { "text-decoration:line-through;text-decoration-color:#5C5D63;" } else { "" }, if outdated || r.doubted { "#9A9BA1" } else { "#F2F2F3" }); let highlights = words(&q); view! {
                <button type="button" class="row" on:click=move |_| shared.record.set(Some(id.clone())) style="width:100%;display:grid;grid-template-columns:104px minmax(0,1fr) 112px 56px;gap:16px;align-items:start;padding:10px 12px;border-radius:10px">
                  <span style="display: flex; align-items: center; gap: 8px; height: 20px"><span style=sw></span><span class="t2">{fmt::kind_name(&r.kind)}</span></span>
                  <span style="display: flex; flex-direction: column; gap: 2px; min-width: 0"><span style=title_style><Text text=r.title highlight=highlights/></span><span class="t3" style="font-size: 12px; overflow:hidden; text-overflow:ellipsis; white-space:nowrap"><Text text=r.what/>{(!r.until.is_empty()).then(|| if fmt::ended(&r.until) { tf(" · ended {day}", &[("day", fmt::date(&r.until))]) } else { tf(" · holds until {day}", &[("day", fmt::date(&r.until))]) })}{(!r.ends_when.is_empty() && !fmt::ended(&r.until)).then(|| view! { <span title=tf("Temporary, until: {event}", &[("event", r.ends_when.clone())])>{format!(" · {}", tr("temporary"))}</span> })}{(!r.branch.is_empty()).then(|| format!(" · {}", r.branch))}{r.doubted.then(|| view! { <span title=tr("A second opinion doubted this is worth keeping. It is still found, but ranked lower")>{format!(" · {}", tr("doubted"))}</span> })}{match r.origin.as_str() { "agent" => Some(tr("by hand")), "agent-note" => Some(tr("agent's note")), _ => None }.map(|by| format!(" · {by}"))}</span></span>
                  <span class="t3" title=r.project.clone() style="overflow: hidden; text-overflow: ellipsis; white-space: nowrap">{fmt::project(&r.project)}</span><span class="t3" style="text-align: right; font-variant-numeric: tabular-nums">{fmt::ago(&r.written_at)}</span>
                </button> } }).collect_view()}</div>
              {(n == 0).then(|| view! { <div class="t2" style="padding: 0 12px 12px">{if !q.is_empty() { tr("Nothing matches. Try fewer words") } else if shared.project.get().is_none() && kind.get().is_none() && !old.get() { tr("No records yet. They appear after the first session is captured and compressed") } else { tr("No records match these filters") }} " " {shared.project.get().is_some().then(|| view! { <button type="button" style="color: #4C8DFF" on:click=move |_| shared.project.set(None)>{tr("Search every project")}</button> })} " " {(!q.is_empty()).then(|| view! { <button type="button" style="color: #4C8DFF" on:click=move |_| shared.query.set(String::new())>{tr("Clear the search")}</button> })}</div> })}
            }.into_any()
          }
        })}
        {move || page_error.get().map(|failure| view! { <Failed failure=failure/> })}
        <Show when=move || query.get().is_empty() && next.get().is_some()><button type="button" class="btn" disabled=move || loading_more.get() on:click=move |_| { let Some(before) = next.get_untracked() else { return }; let p = shared.project.get_untracked(); let k = kind.get_untracked(); let o = old.get_untracked(); let base = address("", &p, &k, o); loading_more.set(true); page_error.set(None); leptos::task::spawn_local(async move { let result = api::get::<api::Records>(&format!("{base}&before={}", api::enc(&before))).await; if query.get_untracked().is_empty() && shared.project.get_untracked() == p && kind.get_untracked() == k && old.get_untracked() == o { match result { Ok(r) => { extra.update(|v| v.extend(r.results)); next.set(r.next_before); }, Err(e) => page_error.set(Some(e)) } loading_more.set(false); } }); }>{tr("Show more")}</button></Show>
      </section></div>
    }
}
