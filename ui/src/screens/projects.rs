//! The projects in this space: a search, an order, the pinned ones first,
//! and those with nothing new for 30 days in an archive of their own.
use crate::{
    api,
    app::{Failed, ctx},
    fmt,
    i18n::{tf, tr},
    pins::{self, MAX_PINS, Stat},
};
use leptos::prelude::*;

const PROJECT_COLORS: [&str; 9] = [
    "#4C8DFF", "#3DDC6E", "#F2468E", "#9B6BFF", "#22C7D9", "#F5C518", "#A1A1AA", "#FF8A3D",
    "#FF4D5E",
];

#[derive(Clone, Copy, PartialEq)]
enum Order {
    Size,
    Recent,
    Name,
}

/// One row as the screen draws it.
#[derive(Clone)]
pub(crate) struct Row {
    pub p: api::Project,
    /// The swatch: a color, or how it looks on the map without one.
    pub swatch: String,
    pub pinned: bool,
    pub archived: bool,
    /// Has a color of its own on the map.
    pub colored: bool,
    pub days: u32,
}

/// The swatch of each project as the map colors it, and which are in the
/// archive, by the project's place in `list`.
pub(crate) fn rows(list: &[api::Project], space: &str) -> Vec<Row> {
    let keys: Vec<String> = list.iter().map(|p| p.key.clone()).collect();
    let stats: Vec<Stat> = list
        .iter()
        .map(|p| Stat {
            n: p.records,
            days: pins::days_since(&p.last_written_at),
        })
        .collect();
    let pinned = pins::pins(space);
    let (order, top, arch_at) = pins::layout(&keys, &stats, pins::sort(space), &pinned);
    list.iter()
        .enumerate()
        .map(|(i, p)| {
            let place = order.iter().position(|&o| o == i);
            let swatch = match place {
                Some(at) if at < top => format!("background:{}", PROJECT_COLORS[at % PROJECT_COLORS.len()]),
                Some(at) if at >= arch_at => "box-sizing:border-box;border:1px solid #5C5D63".to_string(),
                _ => "background:#7A7C84".to_string(),
            };
            Row {
                p: p.clone(),
                swatch,
                pinned: pinned.contains(&p.key),
                // One without records is not on the map: its age alone says.
                archived: place.map_or(stats[i].days > pins::ARCHIVE_DAYS, |at| at >= arch_at),
                colored: place.is_some_and(|at| at < top),
                days: stats[i].days,
            }
        })
        .collect()
}

#[component]
pub fn Projects() -> impl IntoView {
    let shared = ctx();
    let data =
        LocalResource::new(move || async move { api::get::<api::Projects>("/api/projects").await });
    let query = RwSignal::new(String::new());
    let order = RwSignal::new(Order::Size);
    let space = move || {
        shared
            .status
            .with(|s| s.as_ref().and_then(|s| s.as_ref().ok()).map(|s| s.space.clone()))
            .unwrap_or_default()
    };
    // Every row, recomputed when the pins change anywhere.
    let all = move || {
        shared.pins.track();
        data.get()
            .and_then(Result::ok)
            .map(|d| rows(&d.projects, &space()))
    };
    let sorted = move |archived: bool| {
        let q = query.get().trim().to_lowercase();
        let mut list: Vec<Row> = all()
            .unwrap_or_default()
            .into_iter()
            .filter(|r| r.archived == archived)
            .filter(|r| {
                q.is_empty()
                    || fmt::project(&r.p.key).to_lowercase().contains(&q)
                    || r.p.key.to_lowercase().contains(&q)
            })
            .collect();
        let by = order.get();
        list.sort_by(|a, b| {
            b.pinned.cmp(&a.pinned).then_with(|| match by {
                Order::Name => fmt::project(&a.p.key).cmp(&fmt::project(&b.p.key)),
                Order::Recent => a.days.cmp(&b.days).then(b.p.records.cmp(&a.p.records)),
                Order::Size => b.p.records.cmp(&a.p.records),
            })
        });
        list
    };
    let head = move || {
        let rows = all()?;
        let with = rows.iter().filter(|r| r.p.records > 0).count();
        let archived = rows.iter().filter(|r| r.archived && r.p.records > 0).count();
        let synced = shared.status.with(|s| {
            s.as_ref()
                .and_then(|s| s.as_ref().ok())
                .is_some_and(|s| s.sync.as_ref().is_some_and(|sync| sync.paired))
        });
        let n = [
            ("n", with.to_string()),
            ("active", (with - archived.min(with)).to_string()),
            ("archived", archived.to_string()),
        ];
        Some(if synced {
            tf("{n} with records · {active} active, {archived} in the archive. They sync to this space's other machines", &n)
        } else {
            tf("{n} with records · {active} active, {archived} in the archive. None leave this machine, because no store is connected", &n)
        })
    };
    let row = move |r: Row| {
        let key = r.p.key.clone();
        let pin_key = r.p.key.clone();
        let name = fmt::project(&r.p.key);
        let label = if r.pinned {
            tf("Unpin {name}", &[("name", name.clone())])
        } else {
            tf("Pin {name}", &[("name", name.clone())])
        };
        let full = if r.p.key.is_empty() {
            tr("sessions outside any repository").to_string()
        } else {
            r.p.key.clone()
        };
        let pinned = r.pinned;
        let full_pins = move || {
            shared.pins.track();
            pins::pins(&space()).len() >= MAX_PINS
        };
        view! {
            <div class="lg" style="position: relative">
                <button type="button" class="row" on:click=move |_| shared.project_card.set(Some(key.clone())) style="width: 100%; display: grid; grid-template-columns: minmax(0, 1fr) 64px 104px 96px 72px; gap: 16px; align-items: center; padding: 10px 44px 10px 12px; border-radius: 10px">
                    <span style="display: flex; align-items: center; gap: 10px; min-width: 0">
                        <span style=format!("width:8px;height:8px;border-radius:2px;flex:none;{}", r.swatch)></span>
                        <span style="display: flex; flex-direction: column; min-width: 0; text-align: left">
                            <span style="display: flex; align-items: baseline; gap: 8px">{name}{pinned.then(|| view! { <span class="t3" style="font-size: 12px">{tr("pinned")}</span> })}</span>
                            <span class="t3 mono" style="font-size: 12px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap">{full}</span>
                        </span>
                    </span>
                    <span style=format!("text-align: right; font-variant-numeric: tabular-nums{}", if r.archived { "; color: #9A9BA1" } else { "" })>{fmt::count(r.p.records as u64)}</span>
                    <span class="t2">{fmt::ago(&r.p.last_written_at)}</span>
                    <span class="t2 mono" style="font-size: 12px">"—"</span>
                    <span class="t3">"—"</span>
                </button>
                <button
                    type="button"
                    class=if pinned { "pin pp on" } else { "pin pp" }
                    on:click=move |_| { pins::toggle(&space(), &pin_key, shared.pins); }
                    disabled=move || { !pinned && full_pins() }
                    aria-label=label.clone()
                    title=label
                >
                    <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 4h6l-1 6 3 3H7l3-3zM12 13v7"></path></svg>
                </button>
            </div>
        }
    };
    view! {
        <section class="card" style="flex: 1; align-self: flex-start; min-width: 0; padding: 20px 8px 8px; display: flex; flex-direction: column; gap: 8px">
            <div style="display: flex; flex-direction: column; gap: 2px; padding: 0 12px">
                <h1 style="margin: 0; font-size: 18px; line-height: 26px; font-weight: 600; letter-spacing: -0.01em">{tr("Projects")}</h1>
                <span class="t2">{head}</span>
            </div>
            <div class="wrap-narrow" style="display: flex; align-items: center; gap: 12px; padding: 8px 12px 4px">
                <span style="flex: 1; display: flex; align-items: center; gap: 8px; height: 32px; padding: 0 10px; border: 1px solid #303136; border-radius: 8px; background: #0E0F11; max-width: 320px">
                    <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true" style="color: #85868C; flex: none"><circle cx="11" cy="11" r="6"></circle><path d="M20 20l-4.5-4.5"></path></svg>
                    <input
                        prop:value=move || query.get()
                        on:input=move |ev| query.set(event_target_value(&ev))
                        placeholder=tr("Find a project")
                        aria-label=tr("Find a project")
                        spellcheck="false"
                        style="flex: 1; min-width: 0; background: none; border: 0; outline: 0; color: #F2F2F3; font: inherit; font-size: 13px"
                    />
                    <Show when=move || !query.with(String::is_empty)>
                        <button type="button" class="t3" on:click=move |_| query.set(String::new()) style="font-size: 12px">{tr("Clear")}</button>
                    </Show>
                </span>
                <span class="t3" style="margin-left: auto; font-size: 12px">{tr("Order by")}</span>
                <span role="group" aria-label=tr("Order by") style="display: flex; gap: 2px; padding: 2px; border-radius: 8px; background: #0E0F11">
                    {[(Order::Size, "Size"), (Order::Recent, "Last record"), (Order::Name, "Name")]
                        .into_iter()
                        .map(|(o, label)| view! {
                            <button
                                type="button"
                                on:click=move |_| order.set(o)
                                aria-pressed=move || (order.get() == o).to_string()
                                style=move || format!(
                                    "height: 28px; padding: 0 10px; border-radius: 6px; font-size: 12px; transition: background .15s, color .15s; {}",
                                    if order.get() == o { "background: #26272C; color: #F2F2F3" } else { "color: #9A9BA1" },
                                )
                            >{tr(label)}</button>
                        })
                        .collect_view()}
                </span>
            </div>
            <div class="t3" style="display: grid; grid-template-columns: minmax(0, 1fr) 64px 104px 96px 72px; gap: 16px; padding: 0 44px 0 12px; font-size: 12px">
                <span>{tr("Project")}</span><span style="text-align: right">{tr("Records")}</span><span>{tr("Last written")}</span><span>{tr("Machines")}</span><span>{tr("Sharing")}</span>
            </div>
            {move || data.get().map(|result| match result {
                Err(failure) => view! { <Failed failure=failure/> }.into_any(),
                Ok(d) if d.projects.is_empty() => view! { <span class="t2" style="padding: 4px 12px 12px">{tr("No projects yet")}</span> }.into_any(),
                Ok(_) => {
                    let active = sorted(false);
                    let archived = sorted(true);
                    let none = active.is_empty() && archived.is_empty();
                    let archived_n = archived.len();
                    view! {
                        <div style="display: flex; flex-direction: column; gap: 2px">{active.into_iter().map(row).collect_view()}</div>
                        {(archived_n > 0).then(|| view! {
                            <div style="display: flex; align-items: center; gap: 10px; padding: 12px 12px 4px">
                                <span class="t3 mono" style="font-size: 12px; white-space: nowrap">
                                    {if query.with(|q| q.trim().is_empty()) {
                                        tf("Archive · {n} · nothing new for over 30 days", &[("n", archived_n.to_string())])
                                    } else {
                                        tf("Archive · {n} found · nothing new for over 30 days", &[("n", archived_n.to_string())])
                                    }}
                                </span>
                                <span style="flex: 1; height: 1px; background: #232428"></span>
                            </div>
                            <div style="display: flex; flex-direction: column; gap: 2px">{archived.into_iter().map(row).collect_view()}</div>
                        })}
                        {none.then(|| view! { <div class="t2" style="padding: 24px 12px; text-align: center">{tr("No project has that in its name")}</div> })}
                    }
                    .into_any()
                }
            })}
        </section>
    }
}
