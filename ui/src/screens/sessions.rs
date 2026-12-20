//! The sessions list, activity week and filters.
use crate::{
    api,
    app::{Failed, ctx},
    fmt,
    i18n::{tf, tr},
};
use leptos::prelude::*;

fn day_key(d: &js_sys::Date) -> String {
    format!("{}-{}-{}", d.get_full_year(), d.get_month(), d.get_date())
}
pub fn day_name(d: &js_sys::Date, today: bool) -> String {
    if today {
        tr("Today").into()
    } else {
        format!(
            "{} {}",
            [
                tr("Sun"),
                tr("Mon"),
                tr("Tue"),
                tr("Wed"),
                tr("Thu"),
                tr("Fri"),
                tr("Sat")
            ][d.get_day() as usize],
            d.get_date()
        )
    }
}

/// A session's state as a word in the page's language.
pub fn state_word(state: &str) -> String {
    match state {
        "running" => tr("running"),
        "waiting" => tr("waiting"),
        "unfinished" => tr("turn not ended"),
        "done" => tr("done"),
        "parked" => tr("parked"),
        other => other,
    }
    .to_string()
}

#[component]
pub fn Sessions() -> impl IntoView {
    let shared = ctx();
    let state = RwSignal::new(String::new());
    let machine = RwSignal::new(String::new());
    let day = RwSignal::new(None::<String>);
    let pages = RwSignal::new(Vec::<api::Session>::new());
    let next = RwSignal::new(None::<String>);
    let more_error = RwSignal::new(None::<api::Failure>);
    let loading_more = RwSignal::new(false);
    let projects =
        LocalResource::new(|| async { api::get::<api::Projects>("/api/projects").await });
    let activity =
        LocalResource::new(|| async { api::get::<api::Activity>("/api/activity").await });
    let sessions = LocalResource::new(move || {
        let project = shared.project.get();
        async move {
            let mut path = "/api/sessions?limit=50".to_string();
            if let Some(p) = project {
                path.push_str(&format!("&project={}", api::enc(&p)));
            }
            api::get::<api::Sessions>(&path).await
        }
    });
    Effect::new(move |_| {
        if let Some(Ok(page)) = sessions.get() {
            pages.set(page.sessions);
            next.set(page.next_before);
            more_error.set(None);
        }
    });
    let show_more = move |_| {
        let Some(before) = next.get_untracked() else {
            return;
        };
        let project = shared.project.get_untracked();
        loading_more.set(true);
        leptos::task::spawn_local(async move {
            let mut path = format!("/api/sessions?limit=50&before={}", api::enc(&before));
            if let Some(ref p) = project {
                path.push_str(&format!("&project={}", api::enc(p)));
            }
            let result = api::get::<api::Sessions>(&path).await;
            if shared.project.get_untracked() == project {
                match result {
                    Ok(page) => {
                        pages.update(|p| p.extend(page.sessions));
                        next.set(page.next_before);
                        more_error.set(None);
                    }
                    Err(e) => more_error.set(Some(e)),
                }
            }
            loading_more.set(false);
        });
    };
    view! {
      <div style="flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 16px">
        <section class="card" style="padding: 20px; display: flex; flex-direction: column; gap: 16px">
          <div style="display: flex; align-items: baseline; gap: 10px"><h1 style="margin: 0; font-size: 18px; line-height: 26px; font-weight: 600; letter-spacing: -0.01em">{tr("Sessions")}</h1><span class="t2">{tr("Last 7 days. One square is one hour")}</span>
            <span style="margin-left: auto; display: flex; align-items: center; gap: 16px"><span class="t2" style="display: flex; align-items: center; gap: 8px"><span style="width: 10px; height: 10px; border-radius: 3px; background: #4C8DFF"></span>{tr("this machine")}</span>
              {move || activity.get().and_then(Result::ok).filter(|a| a.machines.iter().any(|m| m != &shared.machine())).map(|_| view! { <span class="t2" style="display: flex; align-items: center; gap: 8px"><span style="width: 10px; height: 10px; border-radius: 3px; background: #FF8A3D"></span>{tr("another machine")}</span> })}
            </span>
          </div>
          {move || match activity.get() {
            None => ().into_any(), Some(Err(e)) => view! { <Failed failure=e/> }.into_any(), Some(Ok(a)) => {
              let now = js_sys::Date::new_0();
              let today_key = day_key(&now); let hour = now.get_hours(); let this = shared.machine();
              let columns = (0..7).map(|dd| {
                let date = js_sys::Date::new(&now.get_time().into());
                date.set_hours(12); date.set_time(date.get_time() - f64::from(6 - dd) * 86_400_000.0);
                let key = day_key(&date); let is_today = key == today_key; let name = day_name(&date, is_today);
                let mut colors = [None; 24];
                for (seconds, index, count) in &a.hours {
                  if *count == 0 { continue; }
                  let d = js_sys::Date::new(&(seconds * 1000.0).into());
                  if day_key(&d) == key {
                    if let Some(id) = a.machines.get(*index) {
                      let color = if !this.is_empty() && id == &this { "#4C8DFF" } else { "#FF8A3D" };
                      let slot = &mut colors[d.get_hours() as usize];
                      if slot.is_none() || color == "#4C8DFF" { *slot = Some(color); }
                    }
                  }
                }
                let count = colors.iter().filter(|c| c.is_some()).count();
                let sum = if count == 0 { "—".into() } else { tf("{n} h", &[("n", count.to_string())]) };
                let aria = tf("{name}, {count} hours of sessions", &[("name", name.clone()), ("count", count.to_string())]);
                let cells = colors.into_iter().enumerate().map(|(hh, color)| {
                  let color = if is_today && hh == hour as usize { Some("#FFFFFF") } else { color };
                  let fill = if let Some(c) = color { format!("background:{c};box-shadow:0 0 8px {c}") } else if is_today && hh > hour as usize { "box-shadow:inset 0 0 0 1px rgba(255,255,255,.07)".into() } else { "background:rgba(255,255,255,.07)".into() };
                  let style = format!("border-radius:3px;animation-delay:{}ms;{fill}", dd * 60 + hh as i32 * 12);
                  view! { <span class="px" style=style></span> }
                }).collect_view();
                let selected = key.clone(); let name_key = key.clone(); let click_key = key.clone();
                view! { <button type="button" class="row" aria-label=aria on:click=move |_| day.update(|d| *d = if d.as_ref() == Some(&click_key) { None } else { Some(click_key.clone()) }) style=move || format!("display:flex;flex-direction:column;gap:8px;padding:8px;border-radius:10px;{}", if day.get().as_ref() == Some(&selected) { "background:#232428" } else { "" })>
                  <span style="display: grid; grid-template-columns: repeat(6, minmax(0, 1fr)); grid-template-rows: repeat(4, 13px); gap: 3px">{cells}</span>
                  <span style="display: flex; align-items: baseline; justify-content: space-between; font-size: 12px"><span style=move || format!("color:{}", if is_today || day.get().as_ref() == Some(&name_key) { "#F2F2F3" } else { "#9A9BA1" })>{name}</span><span class="t3">{sum}</span></span>
                </button> }
              }).collect_view();
              view! { <div style="display: grid; grid-template-columns: 56px repeat(7, minmax(0, 1fr)); gap: 10px"><div class="t3" style="display: grid; grid-template-rows: repeat(4, 13px); gap: 3px; padding: 9px 0; font-size: 11px; line-height: 13px"><span>{tr("night")}</span><span>{tr("morning")}</span><span>{tr("day")}</span><span>{tr("evening")}</span></div>{columns}</div> }.into_any()
            }
          }}
        </section>
        <div style="display: flex; align-items: flex-start; gap: 16px">
        <section class="card" style="flex: 1; min-width: 0; padding: 16px 8px 8px; display: flex; flex-direction: column; gap: 8px">
          <div style="display: flex; align-items: center; gap: 12px"><span class="t3 mono" style="font-size: 12px; padding-left: 12px; margin-right: auto">{move || {
            if let Some(key) = day.get() { let now = js_sys::Date::new_0(); let name = (0..7).find_map(|i| { let d = js_sys::Date::new(&now.get_time().into()); d.set_hours(12); d.set_time(d.get_time() - f64::from(6-i) * 86_400_000.0); (day_key(&d) == key).then(|| day_name(&d, i == 6)) }).unwrap_or_default(); format!("[ {} ]", name.to_uppercase()) } else { tr("[ NEWEST FIRST ]").into() }
          }}</span><div style="display: flex; flex-wrap: wrap; align-items: center; gap: 6px 12px; padding: 0 12px 0 0">
            <label class="t3" style="display: flex; align-items: center; gap: 6px; font-size: 12px">{tr("Project")}<select class="sel" prop:value=move || shared.project.get().map(|p| format!("p{p}")).unwrap_or_default() on:change=move |ev| { let v = event_target_value(&ev); shared.project.set(v.strip_prefix('p').map(str::to_string)); }><option value="">{tr("All")}</option>{move || projects.get().and_then(Result::ok).map(|p| p.projects.into_iter().map(|p| { let value = format!("p{}", p.key); let name = fmt::project(&p.key); view! { <option value=value>{name}</option> } }).collect_view())}</select></label>
            <label class="t3" style="display: flex; align-items: center; gap: 6px; font-size: 12px">{tr("Machine")}<select class="sel" prop:value=move || machine.get() on:change=move |ev| machine.set(event_target_value(&ev))><option value="">{tr("All")}</option>{move || { let this = shared.machine(); let mut ids: Vec<_> = pages.get().into_iter().filter_map(|s| s.machine).filter(|id| id != &this).collect(); ids.sort(); ids.dedup(); let mut opts = Vec::new(); if !this.is_empty() { opts.push(this.clone()); } opts.extend(ids); opts.into_iter().map(|id| { let name = fmt::machine(&id, &this); view! { <option value=id>{name}</option> } }).collect_view() }}</select></label>
            <label class="t3" style="display: flex; align-items: center; gap: 6px; font-size: 12px">{tr("State")}<select class="sel" prop:value=move || state.get() on:change=move |ev| state.set(event_target_value(&ev))><option value="">{tr("All")}</option><option value="running">{tr("running")}</option><option value="waiting">{tr("waiting")}</option><option value="unfinished">{tr("turn not ended")}</option><option value="done">{tr("done")}</option><option value="parked">{tr("parked")}</option></select></label>
          </div></div>
          {move || match projects.get() { Some(Err(e)) => Some(view! { <Failed failure=e/> }), _ => None }}
          {move || match sessions.get() {
            None => ().into_any(), Some(Err(e)) => view! { <Failed failure=e/> }.into_any(), Some(Ok(_)) => {
              let filter = state.get(); let m = machine.get(); let selected_day = day.get();
              let list: Vec<_> = pages.get().into_iter().filter(|s| (filter.is_empty() || s.state == filter) && (m.is_empty() || s.machine.as_deref() == Some(m.as_str())) && selected_day.as_ref().is_none_or(|key| s.last_at.as_deref().and_then(fmt::millis).is_some_and(|ms| day_key(&js_sys::Date::new(&ms.into())) == *key))).collect();
              if list.is_empty() { let empty = pages.get().is_empty() && shared.project.get().is_none() && filter.is_empty() && m.is_empty() && selected_day.is_none(); view! { <span class="t2" style="padding: 4px 12px 12px">{if empty { tr("No sessions yet. Install the hooks into an agent and start one") } else { tr("No sessions match these filters") }}" "{selected_day.is_some().then(|| view! { <button type="button" style="color: #4C8DFF" on:click=move |_| day.set(None)>{tr("Show all days")}</button> })}</span> }.into_any() }
              else { view! { <div style="display: flex; flex-direction: column; gap: 2px">{list.into_iter().map(|s| {
                let id = s.id.clone(); let selected = s.id.clone(); let title = fmt::session_title(&s); let title_color = if s.summary.is_some() { "#F2F2F3" } else { "#9A9BA1" };
                let project = fmt::project(&s.project); let machine = s.machine.clone(); let duration = fmt::span(s.first_at.as_deref().unwrap_or(""), s.last_at.as_deref().unwrap_or(""));
                let records = if s.records == 0 { "—".into() } else { tf("{n} rec", &[("n", s.records.to_string())]) }; let when = fmt::ago(s.last_at.as_deref().unwrap_or(""));
                let word = s.state.clone(); let dot = if word == "waiting" || word == "unfinished" || word == "parked" { "○" } else { "●" }; let color_state = word.clone();
                view! { <button type="button" class="row" on:click=move |_| shared.session.set(Some(id.clone())) style=move || format!("width:100%;display:grid;grid-template-columns:104px minmax(0,1fr) 112px 56px;gap:16px;align-items:start;padding:10px 12px;border-radius:10px;{}", if shared.session.get().as_ref() == Some(&selected) { "background:#232428" } else { "" })>
                  <span style="display: flex; align-items: baseline; gap: 8px"><span class="mono" style=move || format!("color:{}", match color_state.as_str() { "running" => shared.accent(), "waiting" => "#F5C518", "done" => "#3DDC6E", "parked" => "#FF6B6B", _ => "#85868C" })>{dot}</span><span style=move || format!("color:{}", match word.as_str() { "running" => shared.accent(), "waiting" => "#F5C518", "done" => "#3DDC6E", "parked" => "#FF6B6B", _ => "#85868C" })>{state_word(&word)}</span></span>
                  <span style="display: flex; flex-direction: column; gap: 2px; min-width: 0"><span style=format!("color:{title_color}")>{title}</span><span class="t3" style="font-size: 12px">{project}" · "{machine.clone().map(|m| view! { <fmt::MachineName id=m/> })}" · "{duration}</span></span><span class="t3">{records}</span><span class="t3" style="text-align: right">{when}</span>
                </button> }
              }).collect_view()}</div> }.into_any() }
            }
          }}
          {move || more_error.get().map(|e| view! { <Failed failure=e/> })}
          <Show when=move || next.get().is_some()><button type="button" class="btn" disabled=move || loading_more.get() on:click=show_more>{tr("Show more")}</button></Show>
        </section></div>
      </div>
    }
}
