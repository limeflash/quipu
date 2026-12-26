//! The status and recent activity of the space.
use crate::{
    api,
    app::{Failed, Screen, ctx},
    fmt,
    i18n::{tf, tn, tr},
    screens::{limit_hint, map::MemoryMap},
};
use leptos::prelude::*;

#[component]
pub fn Overview() -> impl IntoView {
    let sessions = LocalResource::new(move || async move {
        api::get::<api::Sessions>("/api/sessions?limit=5").await
    });
    // The header asks for the status again every few seconds. The map lives
    // outside what is redrawn for a new answer, and an answer that says the
    // same as the last one redraws nothing.
    let status = Memo::new(move |_| ctx().status.get());
    let answered = Memo::new(move |_| ctx().status.with(|s| matches!(s, Some(Ok(_)))));
    view! { <div style="flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 16px">
        <crate::screens::waiting::Waiting/>
        <Show when=move || answered.get()><MemoryMap/></Show>
        {move || status.get().map(|result| match result {
            Err(failure) => view! { <Failed failure=failure/> }.into_any(),
            Ok(s) => {
                let day = s.compression.last_24h.clone();
                let first = s.store.as_ref().is_some_and(|store| store.records == 0);
                let problems = s.problems.clone();
                let models = s.models.clone();
                let modelless = s.modelless();
                let capture = s.capture.clone();
                let opinion = s.compression.second_opinion.clone();
                let sync = s.sync.clone();
                let recall = s.recall.clone();
                view! {
                    {first.then(|| view! { <section class="card"><div style="display: flex; flex-direction: column; margin: -16px 0 0; border-top: 1px solid #232428">
                            <div style="display: flex; align-items: center; gap: 12px; padding: 14px 20px; border-bottom: 1px solid #232428"><span class="mono t3">"1"</span><div style="flex: 1; display: flex; flex-direction: column"><span style="font-weight: 500">{tr("Install the hooks into an agent")}</span><span class="t2">{tr("Claude Code or Codex. This is what captures a session")}</span></div><button type="button" class="btn" disabled title=tr("Not available yet") style="background: #F2F2F3; color: #0E0F11">{tr("Install hooks")}</button></div>
                            <div style="display: flex; align-items: center; gap: 12px; padding: 14px 20px; border-bottom: 1px solid #232428"><span class="mono t3">"2"</span><div style="flex: 1; display: flex; flex-direction: column"><span style="font-weight: 500">{tr("Choose a model")}</span><span class="t2">{tr("It turns captured sessions into records. You can do this later, capture works without it")}</span></div><button type="button" class="btn" disabled title=tr("Not available yet")>{tr("Choose a model")}</button></div>
                            <div style="display: flex; align-items: center; gap: 12px; padding: 14px 20px"><span class="mono t3">"3"</span><div style="flex: 1; display: flex; flex-direction: column"><span style="font-weight: 500">{tr("Connect a store")}</span><span class="t2">{tr("Only needed for a second machine. Local only is a complete setup")}</span></div><button type="button" class="btn" disabled title=tr("Not available yet")>{tr("Connect a store")}</button></div>
                        </div></section> })}
                    {(!problems.is_empty()).then(|| view! { <section class="card" aria-label=tr("Needs attention") style="padding: 16px 20px 6px; display: flex; flex-direction: column"><span class="t3 mono" style="font-size: 12px; padding-bottom: 6px">{tr("[ NEEDS ATTENTION ]")}</span>{problems.into_iter().map(|p| view! { <div style="display:flex;align-items:center;gap:12px;padding:10px 0;border-top:1px solid #232428"><span style="width:8px;height:8px;border-radius:2px;flex:none;background:#FF6B6B"></span><span style="flex: 1">{p.what}</span>{p.action.and_then(|a| match a.as_str() { "security" => Some(view! { <button type="button" class="t2" on:click=move |_| ctx().go(Screen::Security)>{tr("Open Security →")}</button> }.into_any()), "retry_parked" => Some(not_yet(tr("Retry"))), "reindex" => Some(not_yet(tr("Rebuild index"))), _ => None })}</div> }).collect_view()}</section> })}
                    {(!first).then(|| recall_card(recall))}
                    <section style="display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 16px">
                        <div class="card" style="padding: 16px 20px; display: flex; flex-direction: column; gap: 4px"><span class="t3 mono" style="font-size: 12px">{tr("[ CAPTURE ]")}</span><span style="font-size: 18px; line-height: 26px; font-weight: 600">{if capture.waiting == 0 { tr("Nothing waiting").to_string() } else { fmt::counted("{n} event waiting|{n} events waiting", capture.waiting as u64) }}</span><span class="t2">{capture.oldest_waiting_at.map(|t| tf("oldest {when}", &[("when", fmt::ago(&t))]))}</span><span class="t3">{(capture.parked > 0).then(|| fmt::counted("{n} session set aside|{n} sessions set aside", capture.parked as u64))}</span></div>
                        <div class="card" style="padding: 16px 20px; display: flex; flex-direction: column; gap: 4px"><span class="t3 mono" style="font-size: 12px">{tr("[ MODELS ]")}</span>{if modelless { view! { <span style="font-size: 18px; line-height: 26px; font-weight: 600">{tr("None used")}</span><span class="t2">{tr("This space records without a model")}</span> }.into_any() } else if models.is_empty() { view! { <span style="font-size: 18px; line-height: 26px; font-weight: 600">{tr("None connected")}</span><span class="t2">{tr("Sessions are captured but not turned into records")}</span> }.into_any() } else { models.into_iter().map(|m| { let locked = m.locked().cloned(); let color = if locked.is_some() { "#FF6B6B" } else if m.limit.is_some() { limit_hint::AMBER } else { match m.state.as_str() { "ready" => "#3DDC6E", "waiting" if m.resting => "#85868C", "waiting" => "#FF8A3D", _ => "#FF6B6B" } }; let by_hand = m.detail == "switched off by hand"; let detail = if let Some(a) = &locked { Some(locked_line(a, &m)) } else if let Some(l) = &m.limit { Some(limit_line(l, &m)) } else if m.resting { m.until.as_deref().map(|t| tf("Resting until {time}", &[("time", fmt::clock(t))])) } else if m.state != "ready" { Some(format!("{}{}", limit_hint::error_word(&m.detail).unwrap_or_else(|| fmt::model_detail(&m.detail)), if by_hand { None } else { m.until }.map(|t| tf(" · tried again at {time}", &[("time", fmt::clock(&t))])).unwrap_or_default())) } else { None }; view! { <span class="mono" style="display: flex; gap: 10px; font-size: 12px; line-height: 22px"><span style=format!("color:{color}")>"●"</span><span style="flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap">{m.name}</span><span class="t3">{fmt::role(&m.role)}</span></span><span class="t3" style="padding-left: 18px; font-size: 12px">{detail}</span> } }).collect_view().into_any() }}</div>
                        <div class="card" style="padding: 16px 20px; display: flex; flex-direction: column; gap: 4px"><span class="t3 mono" style="font-size: 12px">{tr("[ RECORDS IN 24 H ]")}</span><span style="font-size: 18px; line-height: 26px; font-weight: 600">{fmt::counted("{n} record|{n} records", day.records)}</span><span class="t2">{tf("model calls: {calls}, tokens in: {input}, out: {output}", &[("calls", fmt::count(day.calls)), ("input", fmt::tokens(day.input_tokens)), ("output", fmt::tokens(day.output_tokens))])}</span><span class="t3">{(day.failed_rounds > 0).then(|| fmt::counted("{n} failed round|{n} failed rounds", day.failed_rounds))}</span><span class="t3">{opinion.map(|o| tf("second opinion: {judged} judged, {doubted} doubted", &[("judged", fmt::count(o.judged)), ("doubted", fmt::count(o.doubted))]))}</span></div>
                        <div class="card" style="padding: 16px 20px; display: flex; flex-direction: column; gap: 4px"><span class="t3 mono" style="font-size: 12px">{tr("[ SYNC ]")}</span>{match sync {
                            None => view! { <span style="font-size: 18px; line-height: 26px; font-weight: 600">{tr("Local only")}</span><span class="t2">{tr("No store connected, which is a complete setup")}</span> }.into_any(),
                            Some(sync) => {
                                let big = match sync.store.as_str() { "folder" => tr("A shared folder").to_string(), other => other.to_string() };
                                let line = if !sync.paired {
                                    tr("Not paired yet. Run quipu pair show, or quipu pair join").to_string()
                                } else {
                                    match sync.other_machines.len() {
                                        0 => tr("Paired. Nothing taken from another machine yet").to_string(),
                                        n => tn("Paired with {n} other machine|Paired with {n} other machines", n as u64),
                                    }
                                };
                                let sub = sync.last_cycle_at.map(|t| tf("Last synced {when}", &[("when", fmt::ago(&t))])).unwrap_or_else(|| tr("Not synced yet").to_string());
                                view! { <span style="font-size: 18px; line-height: 26px; font-weight: 600">{big}</span><span class="t2">{line}</span><span class="t3">{sub}</span> }.into_any()
                            }
                        }}</div>
                    </section>
                    <section class="card" style="padding: 16px 10px 10px; display: flex; flex-direction: column; gap: 8px"><div style="display: flex; justify-content: space-between; padding: 0 10px"><span class="t3 mono" style="font-size: 12px">{tr("[ RECENT SESSIONS ]")}</span><button type="button" class="t2" on:click=move |_| ctx().go(Screen::Sessions)>{tr("All sessions →")}</button></div><div style="display: flex; flex-direction: column">{move || sessions.get().map(|r| match r {
                        Err(failure) => view! { <Failed failure=failure/> }.into_any(),
                        Ok(s) if s.sessions.is_empty() => view! { <span class="t2" style="padding: 4px 10px">{tr("No sessions yet")}</span> }.into_any(),
                        Ok(s) => { let len = s.sessions.len(); s.sessions.into_iter().enumerate().map(|(i,s)| { let (mark, word, color) = fmt::session_state(&s.state); let title = fmt::session_title(&s); let (project_name, machine_id) = (fmt::project(&s.project), s.machine.clone()); let id = s.id.clone(); view! { <button type="button" class="row" on:click=move |_| ctx().session.set(Some(id.clone())) style="width:100%;display:grid;grid-template-columns:20px 76px minmax(0,1fr) auto;gap:10px;padding:0 10px;border-radius:8px;align-items:center;min-height:32px"><span class="mono" style=format!("color:{color}")>{mark}</span><span class="t3 mono" style="font-size: 12px">{s.last_at.as_deref().map(fmt::ago).unwrap_or_default()}</span><span style="white-space:nowrap;overflow:hidden;text-overflow:ellipsis;color:#F2F2F3">{title}</span><span class="t3" style="display: inline-flex; align-items: center; white-space: nowrap">{project_name}" · "{match machine_id { Some(m) => view! { <fmt::MachineName id=m/> }.into_any(), None => "—".into_any() }}" · "{word}</span></button>{(i + 1 < len).then(|| view! { <span class="mono" aria-hidden="true" style="padding-left: 10px; color: #3A3B41; line-height: 12px">"│"</span> })} } }).collect_view().into_any() },
                    })}</div></section>
                }.into_any()
            },
        })}
    </div> }
}

/// The button of a problem the page cannot solve yet.
fn not_yet(label: &'static str) -> AnyView {
    view! { <button type="button" class="btn" disabled title=tr("Not available yet")>{label}</button> }.into_any()
}

/// How often agents opened what a search found, per day of the last week.
fn recall_card(r: api::AgentRecall) -> impl IntoView {
    let found: u64 = r.days.iter().map(|d| d.0).sum();
    let opened: u64 = r.days.iter().map(|d| d.1).sum();
    let len = r.days.len();
    let now = js_sys::Date::now();
    let days = r.days.into_iter().enumerate().map(|(k, (f, o))| {
        let today = k + 1 == len;
        let d = js_sys::Date::new(&(now - ((len - 1 - k) as f64) * 86_400_000.0).into());
        let label = crate::screens::sessions::day_name(&d, today);
        let tip = tf("{day} · {found} found, {opened} opened", &[("day", crate::screens::sessions::day_name(&d, false)), ("found", f.to_string()), ("opened", o.to_string())]);
        let dots = if f == 0 { view! { <span style="width:10px;height:1px;margin-top:9px;background:#3A3B41"></span> }.into_any() } else { (0..f).map(|q| view! { <span style=format!("width:10px;height:10px;border-radius:2px;box-sizing:border-box;flex:none;{}", if q < o { "background:#F2F2F3" } else { "border:1px solid #5C5D63" })></span> }).collect_view().into_any() };
        view! { <div title=tip style=format!("display:flex;flex-direction:column;gap:8px;padding:12px 12px 10px;border-radius:8px;background:#0E0F11{}", if today { ";box-shadow:inset 0 0 0 1px #2E2F34" } else { "" })><span style="display: flex; flex-wrap: wrap; align-content: flex-start; gap: 3px; height: 23px; max-width: 62px; overflow: hidden">{dots}</span><span class="mono" style=format!("font-size:11px;line-height:12px;white-space:nowrap;color:{}", if today { "#C9CACE" } else { "#85868C" })>{label}</span></div> }
    }).collect_view();
    let body = if found == 0 {
        let sub = if r.reminders > 0 { tn("Agents were reminded {n} time. A search shows here once it finds something|Agents were reminded {n} times. A search shows here once it finds something", r.reminders) } else { tr("Searches are counted once agents start asking the memory").to_string() };
        view! { <div style="display: flex; flex-direction: column; gap: 4px"><span style="font-size: 15px; line-height: 24px">{tr("No agent has searched the memory this week")}</span><span class="t3" style="font-size: 12px">{sub}</span></div> }.into_any()
    } else {
        view! {
            <div style="display: flex; align-items: baseline; gap: 12px"><span style="font-size: 24px; line-height: 32px; font-weight: 500; font-variant-numeric: tabular-nums; white-space: nowrap">{tf("{opened} of {found}", &[("opened", opened.to_string()), ("found", found.to_string())])}</span><span class="t2" style="min-width: 0">{tn("search that found something led to the agent opening a record|searches that found something led to the agent opening a record", found)}</span>{(found >= 20).then(|| view! { <span class="mono" style="margin-left: auto; font-size: 13px; color: #C9CACE; font-variant-numeric: tabular-nums">{format!("{} %", (opened * 100 + found / 2) / found)}</span> })}</div>
            <div style="display: grid; grid-template-columns: repeat(7, minmax(0, 1fr)); gap: 8px">{days}</div>
            <div class="t3" style="display: flex; align-items: baseline; gap: 8px; padding-top: 12px; border-top: 1px solid #232428; font-size: 12px"><span>{tr("Reminders to search, sent at session start")}</span><span class="mono" style="color: #C9CACE; font-variant-numeric: tabular-nums">{r.reminders.to_string()}</span></div>
        }.into_any()
    };
    view! {
        <section class="card" aria-label=tr("Agents used the memory") style="padding: 20px; display: flex; flex-direction: column; gap: 16px">
            <div style="display: flex; align-items: baseline; gap: 16px"><span class="t3 mono" style="font-size: 12px">{tr("[ USED BY AGENTS · LAST 7 DAYS ]")}</span>{(found > 0).then(|| view! { <span class="t3" style="margin-left: auto; display: flex; align-items: center; gap: 12px; font-size: 11px; line-height: 16px"><span style="display: inline-flex; align-items: center; gap: 6px"><span style="width: 8px; height: 8px; border-radius: 2px; background: #F2F2F3"></span>{tr("opened")}</span><span style="display: inline-flex; align-items: center; gap: 6px"><span style="width: 8px; height: 8px; border-radius: 2px; box-sizing: border-box; border: 1px solid #5C5D63"></span>{tr("found, not opened")}</span></span> })}</div>
            {body}
        </section>
    }
}

/// Why a model cannot answer, as the overview says it: who refused, and
/// which model of the chain falls silent.
fn locked_line(a: &api::Access, m: &api::Model) -> String {
    let which = if m.role == "main" {
        tr("the main model").to_string()
    } else {
        fmt::role(&m.role)
    };
    let kind = m.name.split(':').next().unwrap_or("");
    let text = if a.key == crate::screens::access_hint::CLAUDE_TOKEN {
        tf(
            "Its Claude Code token was refused, so {which} won’t answer",
            &[("which", which)],
        )
    } else if a.kind == "signin" {
        tf(
            "{agent} on this computer isn’t signed in, so {which} won’t answer",
            &[("agent", a.agent.clone()), ("which", which)],
        )
    } else {
        tf(
            "{provider} rejected the key, so {which} won’t answer",
            &[("provider", crate::screens::models::provider(kind)), ("which", which)],
        )
    };
    format!("{} · {}", crate::screens::access_hint::word(a), text)
}

/// The line under a model whose usage limit is spent.
fn limit_line(l: &api::Limit, m: &api::Model) -> String {
    let next = match (&l.resets_at, &m.until) {
        (Some(resets), _) => format!(" · {} {}", tr("Resets in").to_lowercase(), fmt::left(resets)),
        (None, Some(t)) => tf(" · tried again at {time}", &[("time", fmt::clock(t))]),
        (None, None) => String::new(),
    };
    format!("{}{next}", limit_hint::spent(l))
}
