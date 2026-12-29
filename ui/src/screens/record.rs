//! The record opened over the current screen.
use crate::{
    api,
    app::{Failed, Screen, Text, ctx},
    fmt,
    i18n::{tf, tn, tr},
};
use leptos::prelude::*;

fn highlights() -> Vec<String> {
    ctx()
        .query
        .get()
        .split_whitespace()
        .map(|s| s.to_lowercase())
        .collect()
}
fn short(id: &str) -> String {
    id.chars().take(8).collect()
}
fn field(label: &'static str, value: String) -> impl IntoView {
    (!value.is_empty()).then(|| view! { <dt class="t3">{tr(label)}</dt><dd class="pre" style="margin: 0; color: #DCDCDF"><Text text=value highlight=highlights()/></dd> })
}
fn section(label: &'static str, lines: Vec<String>) -> impl IntoView {
    (!lines.is_empty()).then(|| view! { <div><span class="t3">{tr(label)}</span><ul style="margin: 4px 0 0; padding-left: 20px">{lines.into_iter().map(|line| view! { <li class="pre"><Text text=line highlight=highlights()/></li> }).collect_view()}</ul></div> })
}
const PROJECT_COLORS: [&str; 9] = [
    "#4C8DFF", "#3DDC6E", "#F2468E", "#9B6BFF", "#22C7D9", "#F5C518", "#A1A1AA", "#FF8A3D",
    "#FF4D5E",
];
fn history(r: &api::Record) -> impl IntoView + use<> {
    let mut rows: Vec<(String, String, Option<(bool, String)>)> = Vec::new();
    if let Some(id) = &r.replaced_by {
        rows.push((
            String::new(),
            tf("Replaced by #{id}", &[("id", short(id))]),
            Some((false, id.clone())),
        ));
    }
    if r.recorded_again > 0 {
        rows.push((
            fmt::date(&r.written_at),
            tn(
                "Same fact recorded again, {n} time|Same fact recorded again, {n} times",
                r.recorded_again as u64,
            ),
            None,
        ));
    }
    if r.origin == "agent" {
        rows.push((
            fmt::date(&r.written_at),
            tr("Written by hand with quipu add").into(),
            None,
        ));
    } else if r.origin == "agent-note" {
        rows.push((
            fmt::date(&r.written_at),
            tr("Noted by the agent while it worked").into(),
            (!r.session.is_empty()).then(|| (true, r.session.clone())),
        ));
    } else if !r.session.is_empty() {
        rows.push((
            fmt::date(&r.written_at),
            tf("Captured from session {id}", &[("id", short(&r.session))]),
            Some((true, r.session.clone())),
        ));
    }
    for id in &r.replaces {
        rows.push((
            String::new(),
            tf("Replaced #{id}", &[("id", short(id))]),
            Some((false, id.clone())),
        ));
    }
    let len = rows.len();
    view! { <div style="display: flex; flex-direction: column"><span class="t3 mono" style="font-size: 11px; padding-bottom: 8px">{tr("[ HISTORY ]")}</span>{rows.into_iter().enumerate().map(|(i, (date, text, target))| {
        let clickable = target.is_some();
        view! { <button type="button" on:click=move |_| if let Some((session, id)) = &target { if *session { ctx().session.set(Some(id.clone())); ctx().record.set(None); } else { ctx().record.set(Some(id.clone())); } } style=format!("display:grid;grid-template-columns:20px 52px minmax(0,1fr);align-items:baseline;width:100%;cursor:{}", if clickable { "pointer" } else { "default" })><span class="mono" style=format!("color:{}", if i == 0 { "#F2F2F3" } else { "#85868C" })>{if i == 0 { "●" } else { "○" }}</span><span class="t3 mono" style="font-size: 12px">{date}</span><span style=if clickable { "color:#F2F2F3;text-decoration:underline;text-decoration-color:#5C5D63;text-underline-offset:3px" } else { "color:#C9CACE" }>{text}</span></button>{(i + 1 < len).then(|| view! { <span class="mono" aria-hidden="true" style="color: #3A3B41; line-height: 12px">"│"</span> })} }
    }).collect_view()}</div> }
}
fn memory_strip(map: api::Map, r: api::Record) -> impl IntoView {
    let found = map.dots.iter().find(|d| d.5 == r.short_id).map(|d| d.0);
    found.and_then(|pi| {
        let dots: Vec<_> = map.dots.iter().filter(|d| d.0 == pi).collect();
        let pos = dots.iter().position(|d| d.5 == r.short_id)?;
        let start = pos.saturating_sub(200).min(dots.len().saturating_sub(400));
        let color = PROJECT_COLORS[pi % PROJECT_COLORS.len()];
        let key = r.project.clone();
        let bars = dots.iter().enumerate().skip(start).take(400).map(|(j, d)| {
            let style = if j == pos { format!("height:4px;animation:none;border-radius:1px;background:#FFFFFF;box-shadow:0 0 0 2px {color},0 0 10px {color};animation-delay:{}ms;position:relative;z-index:1", 300 + j) } else { format!("height:4px;border-radius:1px;background:{color};opacity:{};animation-delay:{}ms", if js_sys::Date::now() / 1000.0 - d.3 < 604800.0 { "0.9" } else { "0.28" }, (j as f64 * 0.8).round() as usize) };
            view! { <span class="px" style=style></span> }
        }).collect_view();
        Some(view! { <div style="display: flex; flex-direction: column; gap: 10px"><div style="display: flex; align-items: baseline; gap: 8px"><span class="t3 mono" style="font-size: 11px">{tr("[ IN MEMORY ]")}</span><span class="t2" style="font-size: 12px">{tf("One of {n} in {project}", &[("n", fmt::count(dots.len() as u64)), ("project", fmt::project(&r.project))])}</span><button type="button" on:click=move |_| { ctx().map_focus.set(Some(key.clone())); ctx().record.set(None); ctx().go(Screen::Overview); } class="t2" style="margin-left: auto; font-size: 12px">{tr("See on the map →")}</button></div><div aria-hidden="true" style="display: grid; grid-template-columns: repeat(100, 4px); gap: 2px">{bars}</div></div> })
    })
}
/// The mark of a temporary record: the event that ends it, in full, on as many
/// lines as it takes. `over`: replaced, deleted or past its last day, so agents
/// are no longer told to check the event.
fn temporary_tag(r: &api::Record, over: bool) -> impl IntoView + use<> {
    let day = fmt::date(r.confirmed_at.as_ref().unwrap_or(&r.written_at));
    let (hint, look) = if over {
        (
            "It was a temporary stand-in. Kept for history. Last confirmed {day}",
            "border: 1px dashed #3A3B41; color: #85868C",
        )
    } else {
        (
            "A temporary stand-in. Agents are given it with a note to check first whether this has happened. Last confirmed {day}",
            "background: #0E0F11; border: 1px solid #2E2F34; color: #C9CACE",
        )
    };
    let words = tr("Temporary, until: {event}");
    let (before, after) = words.split_once("{event}").unwrap_or((words, ""));
    view! { <span title=tf(hint, &[("day", day)]) style=format!("display: inline-flex; align-items: flex-start; gap: 4px; min-width: 0; padding: 4px 8px; border-radius: 4px; font-size: 12px; line-height: 16px; overflow-wrap: anywhere; {look}")><svg width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" style="flex: none; margin-top: 2.5px"><path d="M6 3h12M6 21h12M8 3v4l8 10v4M16 3v4L8 17v4"></path></svg><span style="min-width: 0">{before}<bdi><Text text=r.ends_when.clone() highlight=highlights()/></bdi>{after}</span></span> }
}
fn start_line(r: &api::Record, deleted: bool) -> impl IntoView + use<> {
    let ended = fmt::ended(&r.until);
    let shown = r.replaced_by.is_none() && !r.doubted && !ended && !deleted && !r.project.is_empty();
    let line = if deleted {
        tr("Left out of the session-start block because it was deleted").into()
    } else if ended {
        tf(
            "Left out of the session-start block because it ended on {day}. It stays here for history",
            &[("day", fmt::date(&r.until))],
        )
    } else if r.replaced_by.is_some() {
        tr("Left out of the session-start block because it was replaced").into()
    } else if r.doubted {
        tr("Left out of the session-start block because it is doubted").into()
    } else if r.project == "@user" {
        tr("Listed first in the session-start block of every project, as a title").into()
    } else if r.project.is_empty() {
        tr("No session-start block lists it: it belongs to no repository").into()
    } else if !r.ends_when.is_empty() {
        tf(
            "Can be listed in the session-start block of {project}, as a title with its event, while it is among the newest. If long unconfirmed, it goes after the others",
            &[("project", r.project.clone())],
        )
    } else {
        tf(
            "Can be listed in the session-start block of {project}, as a title, while it is among the newest",
            &[("project", r.project.clone())],
        )
    };
    view! { <div style="display: flex; align-items: center; gap: 8px"><span style=format!("width:8px;height:8px;flex:none;box-sizing:border-box;border-radius:2px;{}", if shown { "background:#3DDC6E" } else { "border:1px solid #85868C" })></span><span class="t2">{line}</span></div> }
}
/// Delete on the record card takes the record out of every answer at once
/// (`POST /api/records/forget`, which keeps its history), and offers to bring
/// it back (`/restore`) until the card is closed.
#[component]
fn DeleteButton(id: String, gone: RwSignal<bool>) -> impl IntoView {
    let busy = RwSignal::new(false);
    let refused = RwSignal::new(None::<String>);
    let change = move |path: &'static str, deleted: bool| {
        let id = id.clone();
        busy.set(true);
        refused.set(None);
        leptos::task::spawn_local(async move {
            let done = match api::get::<api::StoreInfo>("/api/store").await {
                Ok(info) => {
                    api::post_json::<serde_json::Value>(
                        path,
                        &serde_json::json!({ "token": info.token, "id": id }),
                    )
                    .await
                }
                Err(failure) => Err(failure),
            };
            let _ = busy.try_set(false);
            match done {
                Ok(_) => {
                    let _ = gone.try_set(deleted);
                }
                Err(failure) => {
                    let _ = refused.try_set(Some(failure.sentence()));
                }
            }
        });
    };
    let forget = change.clone();
    let restore = change;
    view! {
      <span style="margin-left: auto; display: flex; flex-wrap: wrap; align-items: center; gap: 8px">
        {move || refused.get().map(|why| view! { <span class="t2" role="alert" style="color: #FF6B6B">{why}</span> })}
        {
            let forget = forget.clone();
            let restore = restore.clone();
            move || {
                let forget = forget.clone();
                let restore = restore.clone();
                if gone.get() {
                    view! {
                      <span class="t2">{tr("Deleted: gone from search and, after the next sync, from your other machines")}</span>
                      <button type="button" class="btn" disabled=move || busy.get() on:click=move |_| restore("/api/records/restore", false)>{tr("Undo")}</button>
                    }.into_any()
                } else {
                    view! {
                      <button type="button" class="btn" disabled=move || busy.get() on:click=move |_| forget("/api/records/forget", true)>{tr("Delete")}</button>
                    }.into_any()
                }
            }
        }
      </span>
    }
}
/// Move to project on the record card: a picker of this memory's projects,
/// then `POST /api/records/move` at once, and a toast with Undo that moves it
/// back the same way.
#[component]
fn MoveButton(id: String, project: String, moved: Callback<String>) -> impl IntoView {
    let open = RwSignal::new(false);
    let busy = RwSignal::new(false);
    let query = RwSignal::new(String::new());
    // (text, the project to move back to for Undo, failed)
    let toast = RwSignal::new(None::<(String, Option<String>, bool)>);
    let projects = LocalResource::new(move || async move { api::get::<api::Projects>("/api/projects").await });
    let current = StoredValue::new(project);
    let id = StoredValue::new(id);
    let go = move |to: String, undo: bool| {
        let from = current.get_value();
        open.set(false);
        busy.set(true);
        leptos::task::spawn_local(async move {
            let done = match api::get::<api::StoreInfo>("/api/store").await {
                Ok(info) => api::post_json::<serde_json::Value>("/api/records/move", &serde_json::json!({ "token": info.token, "id": id.get_value(), "project": to })).await,
                Err(failure) => Err(failure),
            };
            let _ = busy.try_set(false);
            match done {
                Ok(_) => {
                    current.set_value(to.clone());
                    let name = fmt::project(&to);
                    let _ = toast.try_set(Some(if undo { (tf("Moved back to {project}", &[("project", name)]), None, false) } else { (tf("Moved to {project}", &[("project", name)]), Some(from), false) }));
                    moved.run(to);
                }
                Err(failure) => {
                    let _ = toast.try_set(Some((tf("Not moved. {why}", &[("why", failure.sentence())]), None, true)));
                }
            }
        });
    };
    view! {
      <span style="position: relative">
        <button type="button" class="btn" disabled=move || busy.get() aria-expanded=move || open.get().to_string() aria-haspopup="listbox" on:click=move |_| { query.set(String::new()); open.update(|o| *o = !*o); }>{move || if busy.get() { tr("Moving…") } else { tr("Move to project…") }}</button>
        {move || open.get().then(|| view! {
          <div role="dialog" aria-label=tr("Move to project") on:keydown=move |e| if e.key() == "Escape" { e.stop_propagation(); open.set(false); } style="position: absolute; left: 0; bottom: 40px; z-index: 3; width: 300px; padding: 8px; border: 1px solid #2E2F34; border-radius: 12px; background: #17181B; box-shadow: 0 16px 48px rgba(0,0,0,.45); display: flex; flex-direction: column; gap: 4px">
            <span style="display: flex; align-items: center; gap: 8px; height: 32px; padding: 0 10px; border: 1px solid #2E2F34; border-radius: 8px; background: #0E0F11"><input prop:value=move || query.get() on:input=move |e| query.set(event_target_value(&e)) placeholder=tr("Find a project") aria-label=tr("Find a project") autofocus spellcheck="false" style="flex: 1; min-width: 0; background: none; border: 0; outline: 0; color: #F2F2F3; font: inherit; font-size: 13px"/></span>
            <div role="listbox" style="display: flex; flex-direction: column; max-height: 232px; overflow: auto; padding-top: 4px">{move || projects.get().map(|result| match result {
              Err(failure) => view! { <Failed failure=failure/> }.into_any(),
              Ok(list) => {
                let q = query.get().to_lowercase();
                let cur = current.get_value();
                let mut keys: Vec<String> = list.projects.into_iter().map(|p| p.key).filter(|k| !k.is_empty() && (q.is_empty() || k.to_lowercase().contains(&q))).collect();
                keys.sort_by_key(|k| *k != cur);
                if keys.is_empty() { return view! { <span class="t3" style="padding: 12px 10px; font-size: 12px">{tr("No project has that in its name")}</span> }.into_any(); }
                keys.into_iter().take(60).map(|k| { let is_cur = k == cur; let name = fmt::project(&k); let title = k.clone(); view! { <button type="button" role="option" class="row" title=title aria-selected=is_cur.to_string() aria-disabled=is_cur.to_string() on:click=move |_| if !is_cur { go(k.clone(), false) } style=format!("display:flex;flex:none;align-items:center;gap:10px;width:100%;height:32px;padding:0 10px;border-radius:6px;text-align:left;{}", if is_cur { "color:#85868C;cursor:default" } else { "" })><span style="flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap">{name}</span>{is_cur.then(|| view! { <span class="t3" style="font-size: 12px">{tr("current")}</span> })}</button> } }).collect_view().into_any()
              }
            })}</div>
            <span class="t3" style="padding: 4px 10px 2px; font-size: 11px; border-top: 1px solid #232428">{tr("Moves at once. You can undo it right after")}</span>
          </div>
        })}
        {move || toast.get().map(|(text, back, bad)| view! {
          <div role="status" aria-live="polite" style="position: fixed; left: 50%; bottom: 24px; z-index: 30; transform: translateX(-50%); display: flex; align-items: center; gap: 12px; min-height: 40px; padding: 0 6px 0 14px; border: 1px solid #2E2F34; border-radius: 10px; background: #17181B; box-shadow: 0 12px 40px rgba(0,0,0,.45); white-space: nowrap"><span style=format!("width:8px;height:8px;border-radius:2px;background:{}", if bad { "#FF6B6B" } else { "#3DDC6E" })></span><span>{text}</span>{back.map(|to| view! { <button type="button" class="btn" on:click=move |_| { toast.set(None); go(to.clone(), true); } style="height: 28px; padding: 0 10px; font-size: 12px">{tr("Undo")}</button> })}<button type="button" class="btn" aria-label=tr("Close") on:click=move |_| toast.set(None) style="height: 28px; padding: 0 10px; font-size: 12px; background: none">"×"</button></div>
        })}
      </span>
    }
}
#[component]
pub fn RecordModal(id: String) -> impl IntoView {
    let shared = ctx();
    let request_id = id.clone();
    let map = LocalResource::new(move || async move { api::get::<api::Map>("/api/map").await });
    let moved_to = RwSignal::new(None::<(String, String)>);
    // The record the dialog that erases for good is open for.
    let erasing = RwSignal::new(None::<String>);
    let record = LocalResource::new(move || {
        let id = request_id.clone();
        async move { api::get::<api::Record>(&format!("/api/records/{}", api::enc(&id))).await }
    });
    view! {
      <div style="position: fixed; inset: 0; z-index: 10; display: flex; align-items: flex-start; justify-content: center; padding: 64px 20px 40px; overflow: auto; box-sizing: border-box">
        <button type="button" class="fade" aria-label=tr("Close") on:click=move |_| shared.record.set(None) style="position: fixed; inset: 0; background: rgba(8,9,10,.74); cursor: default"></button>
        <aside class="card modal" role="dialog" aria-modal="true" aria-label=tr("Record") style="position: relative; flex: none; width: 640px; max-width: 100%; box-sizing: border-box; box-shadow: 0 24px 80px rgba(0,0,0,.6); padding: 20px; display: flex; flex-direction: column; gap: 20px">
          {move || record.get().map(|result| match result { Err(failure) => view! { <Failed failure=failure/><button type="button" class="btn" on:click=move |_| shared.record.set(None)>{tr("Close")}</button> }.into_any(), Ok(r) => {
            // Where this record stands in the list it was opened from.
            let (place, before, after) = shared.record_list.with_untracked(|list| {
                match list.iter().position(|id| *id == r.id || id.starts_with(&r.short_id)) {
                    Some(at) => (
                        Some((at, list.len())),
                        at.checked_sub(1).and_then(|i| list.get(i).cloned()),
                        list.get(at + 1).cloned(),
                    ),
                    None => (None, None, None),
                }
            });
            let title_style = format!("margin:0;font-size:18px;line-height:26px;font-weight:600;letter-spacing:-0.01em;{}", if r.replaced_by.is_some() { "text-decoration:line-through;text-decoration-color:#5C5D63;color:#9A9BA1" } else { "" });
            let copy_id = r.id.clone();
            let delete_id = r.id.clone();
            let erase_id = r.id.clone();
            let movable = r.project != "@user" && !r.project.is_empty();
            let (move_id, move_project) = (r.id.clone(), r.project.clone());
            // Deleted on this card, until Undo: what the card says of it follows.
            let gone = RwSignal::new(r.deleted);
            let start = { let r = r.clone(); move || start_line(&r, gone.get()) };
            let temporary = (!r.ends_when.is_empty()).then(|| { let r = r.clone(); move || temporary_tag(&r, gone.get() || r.replaced_by.is_some() || fmt::ended(&r.until)) });
            let hist = history(&r); let strip_record = r.clone();
            view! {
              <div style="display: flex; align-items: center; gap: 8px"><span style=format!("width:8px;height:8px;border-radius:2px;background:{}", fmt::kind_color(&r.kind))></span><span>{fmt::kind_name(&r.kind)}</span><span class="t3 mono" style="font-size: 12px">"#" {r.short_id}</span><span class="t3" style="margin-left: auto; font-size: 12px">{place.map(|(at, of)| tf("{at} of {of}", &[("at", (at + 1).to_string()), ("of", of.to_string())]))}</span><button type="button" class="btn" disabled=before.is_none() on:click=move |_| if let Some(id) = before.clone() { shared.record.set(Some(id)) } aria-label=tr("Previous record") style="width: 28px; height: 28px; padding: 0; text-align: center">"↑"</button><button type="button" class="btn" disabled=after.is_none() on:click=move |_| if let Some(id) = after.clone() { shared.record.set(Some(id)) } aria-label=tr("Next record") style="width: 28px; height: 28px; padding: 0; text-align: center">"↓"</button><button type="button" class="btn" on:click=move |_| shared.record.set(None) style="height: 28px; padding: 0 10px; font-weight: 400">{tr("Close")}</button></div>
              <div style="display: flex; flex-direction: column; gap: 8px"><h2 style=title_style><Text text=r.title highlight=highlights()/></h2><span class="t2" title=r.project.clone()>{let (project, id) = (r.project.clone(), r.id.clone()); move || if project == "@user" { tr("About you").to_string() } else { fmt::project(&moved_to.get().filter(|m| m.0 == id).map_or(project.clone(), |m| m.1)) }}" · "<fmt::MachineName id=r.machine.clone()/>" · "{fmt::date_time(&r.written_at)}</span>{(!r.branch.is_empty() || !r.until.is_empty() || !r.ends_when.is_empty()).then(|| { let ended = fmt::ended(&r.until); let (branch, until) = (r.branch.clone(), r.until.clone()); view! { <div style="display: flex; flex-wrap: wrap; gap: 8px">{(!branch.is_empty()).then(|| view! { <span class="mono" title=tr("Learnt on this branch. It may not hold on the default branch") style="display: inline-flex; align-items: center; gap: 4px; height: 24px; padding: 0 8px; border-radius: 4px; font-size: 12px; white-space: nowrap; background: #0E0F11; border: 1px solid #2E2F34; color: #C9CACE"><svg width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="6" cy="5" r="2"></circle><circle cx="6" cy="19" r="2"></circle><circle cx="18" cy="8" r="2"></circle><path d="M6 7v10M18 10c0 4-6 3-11 7"></path></svg>{branch.clone()}</span> })}{(!until.is_empty() && !ended).then(|| view! { <span title=tr("True for a while. After this date it is kept but no longer given to agents") style="display: inline-flex; align-items: center; gap: 4px; height: 24px; padding: 0 8px; border-radius: 4px; font-size: 12px; white-space: nowrap; background: #0E0F11; border: 1px solid #2E2F34; color: #C9CACE"><svg width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><circle cx="12" cy="12" r="8"></circle><path d="M12 8v4l3 2"></path></svg>{tf("Holds until {day}", &[("day", fmt::date(&until))])}</span> })}{ended.then(|| view! { <span title=tr("Kept for history. Agents are no longer given it at session start") style="display: inline-flex; align-items: center; gap: 4px; height: 24px; padding: 0 8px; border-radius: 4px; font-size: 12px; white-space: nowrap; border: 1px dashed #3A3B41; color: #85868C"><svg width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><circle cx="12" cy="12" r="8"></circle><path d="M12 8v4l3 2"></path></svg>{tf("Ended {day}", &[("day", fmt::date(&until))])}</span> })}{temporary}</div> } })}{r.doubted.then(|| view! { <span class="t2">{tr("A second opinion doubted this is worth keeping. It is still found, but ranked lower")}</span> })}{r.replaced_by.map(|id| { let label = short(&id); view! { <span class="t2">{tr("Out of date. Replaced by")}" "<button type="button" style="color: #4C8DFF" on:click=move |_| shared.record.set(Some(id.clone()))>"#"{label.clone()}</button></span> } })}</div>
              <div style="padding: 14px 16px; border-radius: 10px; background: #0E0F11; display: flex; flex-direction: column; gap: 8px"><span class="t3 mono" style="font-size: 11px">{tr("[ MEMORY TEXT, SHOWN AS WRITTEN ]")}</span>{if let Some(s) = r.summary { view! { <div style="color: #DCDCDF; line-height: 22px; display:flex; flex-direction:column; gap:8px">{section("Goal", s.goal)}{section("Discoveries", s.discoveries)}{section("Accomplished", s.accomplished)}{section("Next steps", s.next_steps)}{section("Files", s.files)}</div> }.into_any() } else { view! { <p class="pre" style="margin: 0; color: #DCDCDF; line-height: 22px"><Text text=r.what highlight=highlights()/></p> }.into_any() }}</div>
              <dl style="margin: 0; display: grid; grid-template-columns: 56px minmax(0, 1fr); gap: 10px 16px">{field("Why", r.why)}{field("Where", r.place)}{field("Learned", r.learned)}{(!r.keywords.is_empty()).then(|| view! { <dt class="t3">{tr("words")}</dt><dd style="margin: 0; display: flex; flex-wrap: wrap; gap: 4px">{r.keywords.into_iter().map(|w| view! { <span style="height: 22px; line-height: 22px; padding: 0 8px; border-radius: 6px; background: #232428; font-size: 12px; color: #C9CACE">{w}</span> }).collect_view()}</dd> })}</dl>
              <div class="t2" style="display:flex; flex-wrap:wrap; gap:8px">{(r.recorded_again > 0).then(|| tf("seen ×{n}", &[("n", r.recorded_again.to_string())]))}{(!r.sources.is_empty()).then(|| tn("rests on {n} event|rests on {n} events", r.sources.len() as u64))}{(!r.topic_key.is_empty()).then(|| view! { <span>{r.topic_key}</span> })}{r.replaces.into_iter().map(|id| { let label = short(&id); view! { <button type="button" style="color: #4C8DFF" on:click=move |_| shared.record.set(Some(id.clone()))>{tf("replaces #{id}", &[("id", label.clone())])}</button> } }).collect_view()}</div>
              {hist}{move || { let r = strip_record.clone(); map.get().map(|result| match result { Ok(m) => memory_strip(m, r).into_any(), Err(failure) => view! { <Failed failure=failure/> }.into_any() }) }}{start}
              <div style="display: flex; flex-wrap: wrap; gap: 8px; margin: 0 -20px -20px; padding: 14px 20px; border-top: 1px solid #232428"><button type="button" class="btn" disabled title=tr("Not available yet") style="background: #F2F2F3; color: #0E0F11">{tr("Edit")}</button><button type="button" class="btn" disabled title=tr("Not available yet")>{tr("Mark replaced")}</button><button type="button" class="btn" on:click=move |_| { let _ = window().navigator().clipboard().write_text(&copy_id); }>{tr("Copy id")}</button>{movable.then(|| view! { <MoveButton id=move_id project=move_project moved=Callback::new({ let id = r.id.clone(); move |to| moved_to.set(Some((id.clone(), to))) })/> })}<DeleteButton id=delete_id gone=gone/></div>
              // Set apart from Delete, which can be undone.
              <div class="q er-danger">
                <div><b>{tr("Something here must not exist at all?")}</b><p class="t2">{tr("Delete can be undone and keeps the text in the history. Erase removes the text and cannot be undone")}</p></div>
                <button type="button" class="btn er-line" aria-haspopup="dialog" on:click=move |_| erasing.set(Some(erase_id.clone()))>{tr("Erase for good…")}</button>
              </div>
            }.into_any()
          } })}
        </aside>
        <crate::screens::erase::Erasing open=erasing/>
      </div>
    }
}
