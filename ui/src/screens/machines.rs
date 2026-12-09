//! Machines: this machine with what it takes (memory, disk, records of the
//! day), the others whose records this space holds, and the dialog that
//! gives the string another machine joins with. The markup follows the
//! design (docs/UI.md); another machine has neither a name nor a system
//! in the data, so the lines that would say them are left out.

use std::time::Duration;

use leptos::prelude::*;
use serde_json::json;

use crate::api::{self, ConnectedStore, Failure, Machine, PairString, Resources, StoreInfo};
use crate::app::{Failed, Screen, ctx};
use crate::fmt;
use crate::i18n::{tf, tn, tr};

/// How often the list is asked for again.
const EVERY_MS: u64 = 20_000;
/// How often the resources of this machine are asked for again.
const RESOURCES_EVERY_MS: u64 = 5_000;
/// How long the pairing string stays on the page once revealed.
const SHOWN_SECS: u32 = 20;
/// What stands in for the string while it is hidden.
const MASKED: &str =
    "•••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••••";
/// The squares of the machines after this one; this one is blue.
const OTHER_COLORS: [&str; 7] = [
    "#FF8A3D", "#9B6BFF", "#3DDC6E", "#F2468E", "#22C7D9", "#F5C518", "#A1A1AA",
];
const TILE: &str = "padding:16px;border-radius:10px;display:flex;flex-direction:column;gap:6px;";
const NOT_BUILT: &str = "opacity:.45;cursor:not-allowed";
const AMBER: &str = "#F5C518";
const MIB: f64 = 1024.0 * 1024.0;
/// The squares of Memory now, however much memory there is.
const MAX_CELLS: usize = 120;
/// The stubs one hour of Records today may stack (what fits in 30 px).
const MAX_STUBS: usize = 6;
/// The page closes itself after this long unused (30 minutes).
const UI_IDLE_SECS: f64 = 1800.0;

/// A count with its noun, the count written as the page writes counts
/// (`1,284`); `forms` is for [`tn`].
fn counted(forms: &'static str, n: u64) -> String {
    tn(forms, n).replacen(&n.to_string(), &fmt::count(n), 1)
}

fn square(color: &str) -> String {
    format!("width:8px;height:8px;border-radius:2px;flex:none;background:{color}")
}

#[component]
pub fn Machines() -> impl IntoView {
    let shared = ctx();
    let answer = RwSignal::new(None::<api::Machines>);
    let info = RwSignal::new(None::<StoreInfo>);
    let failure = RwSignal::new(None::<Failure>);
    let load = move || {
        leptos::task::spawn_local(async move {
            match api::get::<api::Machines>("/api/machines").await {
                Ok(machines) => {
                    let _ = failure.try_set(None);
                    let _ = answer.try_set(Some(machines));
                }
                Err(why) => {
                    let _ = failure.try_set(Some(why));
                }
            }
            // The token of the dialog's request, and when sync last ran.
            if let Ok(store) = api::get::<StoreInfo>("/api/store").await {
                let _ = info.try_set(Some(store));
            }
        });
    };
    load();
    let poll = set_interval_with_handle(load, Duration::from_millis(EVERY_MS));

    // What this machine takes. Held out here, with its own timer, so a new
    // answer touches only the figures and never remounts the screen.
    let used = RwSignal::new(None::<Resources>);
    let load_used = move || {
        leptos::task::spawn_local(async move {
            if let Ok(now) = api::get::<Resources>("/api/resources").await {
                let _ = used.try_set(Some(now));
            }
        });
    };
    load_used();
    let poll_used = set_interval_with_handle(load_used, Duration::from_millis(RESOURCES_EVERY_MS));

    // The screen is drawn from these, so an answer equal to the last one
    // changes nothing on the page.
    let machines = Memo::new(move |_| answer.get());
    let store = Memo::new(move |_| info.with(|i| i.as_ref().and_then(|i| i.store.clone())));
    let loaded = Memo::new(move |_| machines.with(Option::is_some));
    let has_store = Memo::new(move |_| {
        info.with(|i| i.as_ref().map(|i| i.store.is_some()))
            .or_else(|| machines.with(|m| m.as_ref().map(|m| m.store)))
    });
    let count = Memo::new(move |_| machines.with(|m| m.as_ref().map_or(0, |m| m.machines.len())));
    // This machine's id and records, and whether its panel is drawn: only
    // once the resources have come, so without them the plain tile stays.
    let me = Memo::new(move |_| {
        machines.with(|m| {
            m.as_ref().and_then(|m| {
                m.machines
                    .iter()
                    .find(|machine| machine.this)
                    .map(|machine| (machine.id.clone(), machine.records))
            })
        })
    });
    let has_panel = Memo::new(move |_| used.with(Option::is_some));
    let space = Memo::new(move |_| {
        machines
            .with(|m| m.as_ref().map(|m| m.space.clone()))
            .unwrap_or_default()
    });

    // The pairing string lives here and nowhere else, and only while shown.
    let string = RwSignal::new(None::<String>);
    let left = RwSignal::new(0u32);
    let asking = RwSignal::new(false);
    let refused = RwSignal::new(None::<String>);
    let copied = RwSignal::new(false);
    let countdown = StoredValue::new_local(None::<IntervalHandle>);
    let hide = move || {
        if let Some(handle) = countdown.try_update_value(Option::take).flatten() {
            handle.clear();
        }
        let _ = string.try_set(None);
        let _ = left.try_set(0);
        let _ = copied.try_set(false);
    };
    let reveal = move |_| {
        if string.with_untracked(Option::is_some) {
            hide();
            return;
        }
        if asking.get_untracked() {
            return;
        }
        let token = info
            .with_untracked(|i| i.as_ref().map(|i| i.token.clone()))
            .unwrap_or_default();
        asking.set(true);
        refused.set(None);
        leptos::task::spawn_local(async move {
            let shown =
                api::post_json::<PairString>("/api/pair/show", &json!({ "token": token })).await;
            let _ = asking.try_set(false);
            // Closed while the answer was on its way: it is not kept.
            if shared.open_pair.try_get_untracked() != Some(true) {
                return;
            }
            match shown {
                Ok(shown) => {
                    hide();
                    string.set(Some(shown.string));
                    left.set(SHOWN_SECS);
                    let handle = set_interval_with_handle(
                        move || {
                            let now = left.try_get_untracked().unwrap_or(0).saturating_sub(1);
                            if now == 0 {
                                hide();
                            } else {
                                left.set(now);
                            }
                        },
                        Duration::from_secs(1),
                    );
                    countdown.set_value(handle.ok());
                }
                Err(why) => refused.set(Some(why.sentence())),
            }
        });
    };
    let close = move || {
        hide();
        refused.set(None);
        shared.open_pair.set(false);
    };
    // Escape closes the dialog from the frame; the string goes with it.
    Effect::new(move |_| {
        if !shared.open_pair.get() {
            hide();
        }
    });
    on_cleanup(move || {
        if let Ok(handle) = poll {
            handle.clear();
        }
        if let Ok(handle) = poll_used {
            handle.clear();
        }
        hide();
        let _ = shared.open_pair.try_set(false);
    });

    let sub = move || match count.get() {
        0 | 1 => tr("Only this one so far").to_string(),
        2 => tr("Two have written into this space").to_string(),
        3 => tr("Three are paired").to_string(),
        n => tf("{n} are paired", &[("n", n.to_string())]),
    };
    let note = move || {
        if count.get() <= 1 {
            tr(
                "A second machine continues the sessions started here. It is added with one string, shown once",
            )
        } else {
            tr(
                "Removing a machine makes a new key for the space. Every other machine has to be paired again, and what the removed machine already holds cannot be taken back",
            )
        }
    };
    let tiles = move || {
        let list = machines
            .with(|m| m.as_ref().map(|m| m.machines.clone()))
            .unwrap_or_default();
        let alone = list.len() <= 1;
        let panel = has_panel.get();
        let mut others = 0;
        let mut views = list
            .into_iter()
            // This machine is the panel above when that is drawn.
            .filter(|machine| !(machine.this && panel))
            .map(|machine| {
                let color = if machine.this {
                    "#4C8DFF"
                } else {
                    others += 1;
                    OTHER_COLORS[(others - 1) % OTHER_COLORS.len()]
                };
                tile(&machine, color, store)
            })
            .collect::<Vec<_>>();
        if alone {
            views.push(
                view! {
                    <div style=format!("{TILE}border:1px dashed #303136")>
                        <div style="display: flex; align-items: center; gap: 8px">
                            <span style="width:8px;height:8px;border-radius:2px;box-sizing:border-box;border:1px solid #85868C"></span>
                            <span style="font-weight: 600">{tr("No other machine yet")}</span>
                        </div>
                        <span class="t2">{tr("Add one to pick up on it what a session did here")}</span>
                        <span class="t3">
                            {move || if has_store.get() == Some(true) {
                                tr("The store is connected, so pairing takes one string")
                            } else {
                                tr("It needs a connected store first")
                            }}
                        </span>
                        <div style="display: flex; gap: 8px; padding-top: 8px">
                            <button type="button" class="btn" on:click=move |_| shared.open_pair.set(true)>{tr("Add a machine")}</button>
                        </div>
                    </div>
                }
                .into_any(),
            );
        }
        views
    };

    view! {
        <Show
            when=move || loaded.get()
            fallback=move || failure.get().map(|failure| view! { <Failed failure=failure/> })
        >
            // The design's `flex: 1; align-self: flex-start` is for a frame
            // laid out in a row; this one is a column, where the card is
            // already as wide as the frame and as tall as its content.
            <section class="card" style="min-width: 0; padding: 20px; display: flex; flex-direction: column; gap: 16px">
                <div style="display: flex; align-items: baseline; gap: 10px">
                    <h1 style="margin: 0; font-size: 18px; line-height: 26px; font-weight: 600; letter-spacing: -0.01em">{tr("Machines")}</h1>
                    <span class="t2">{sub}</span>
                    <button
                        type="button"
                        class="btn"
                        on:click=move |_| shared.open_pair.set(true)
                        style="margin-left: auto; background: #F2F2F3; color: #0E0F11"
                    >
                        {tr("Add a machine")}
                    </button>
                </div>
                <Show when=move || has_panel.get()>
                    <ThisMachine used=used me=me store=store/>
                </Show>
                <div class="fold" style="display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 16px">{tiles}</div>
                <span class="t3">{note}</span>
            </section>
        </Show>
        <Show when=move || shared.open_pair.get()>
            <div style="position: fixed; inset: 0; z-index: 10; display: flex; align-items: flex-start; justify-content: center; padding: 96px 20px 40px; box-sizing: border-box">
                <button
                    type="button"
                    class="fade"
                    aria-label=tr("Close")
                    on:click=move |_| close()
                    style="position: fixed; inset: 0; background: rgba(8,9,10,.74); cursor: default"
                ></button>
                <div class="card modal" role="dialog" aria-modal="true" aria-label=tr("Add a machine") style="position: relative; width: 560px; max-width: 100%; box-sizing: border-box; padding: 20px; display: flex; flex-direction: column; gap: 16px; box-shadow: 0 24px 80px rgba(0,0,0,.6)">
                    <div style="display: flex; align-items: center">
                        <span style="font-size: 18px; font-weight: 600">{tr("Add a machine")}</span>
                        <button
                            type="button"
                            class="btn"
                            on:click=move |_| close()
                            style="margin-left: auto; height: 28px; padding: 0 10px; font-weight: 400"
                        >
                            {tr("Close")}
                        </button>
                    </div>
                    <span class="t2">{tr("This string is the key to the whole space. Anyone who has it can read this memory. Move it through your password manager, not a chat")}</span>
                    <div style=move || format!(
                        "display: flex; align-items: center; gap: 12px; padding: 12px 14px; border-radius: 10px; background: #0E0F11{}",
                        if has_store.get() == Some(false) { "; opacity: .45" } else { "" },
                    )>
                        <span class="mono" style="flex: 1; min-width: 0; font-size: 12px; overflow-wrap: anywhere; color: #DCDCDF">
                            {move || string.get().unwrap_or_else(|| MASKED.to_string())}
                        </span>
                        // No store, no string: there is nothing to reveal.
                        <Show when=move || has_store.get() == Some(true)>
                            <button
                                type="button"
                                class="btn"
                                disabled=move || asking.get()
                                on:click=reveal
                                style=move || if asking.get() { NOT_BUILT } else { "" }
                            >
                                {move || if string.with(Option::is_some) { tr("Hide") } else { tr("Reveal") }}
                            </button>
                            <button
                                type="button"
                                class="btn"
                                disabled=move || string.with(Option::is_none)
                                title=move || if string.with(Option::is_none) { tr("Reveal the string first") } else { "" }
                                on:click=move |_| {
                                    if let Some(text) = string.get_untracked() {
                                        let _ = window().navigator().clipboard().write_text(&text);
                                        copied.set(true);
                                    }
                                }
                                style=move || if string.with(Option::is_none) { NOT_BUILT } else { "" }
                            >
                                {move || if copied.get() { tr("Copied") } else { tr("Copy") }}
                            </button>
                        </Show>
                    </div>
                    <Show when=move || has_store.get() == Some(true)>
                        <span
                            class="t3"
                            style=move || if refused.with(Option::is_some) { "color: #FF9B9B" } else { "" }
                        >
                            {move || {
                                if let Some(why) = refused.get() {
                                    why
                                } else if left.get() != 0 {
                                    tf("Hidden again in {n} s", &[("n", left.get().to_string())])
                                } else {
                                    tf(
                                        "Hidden. It is shown for {n} seconds at a time",
                                        &[("n", SHOWN_SECS.to_string())],
                                    )
                                }
                            }}
                        </span>
                    </Show>
                    <div style="display: flex; flex-direction: column; gap: 4px; padding-top: 12px; border-top: 1px solid #232428">
                        <span class="t3 mono" style="font-size: 12px">{tr("[ ON THE NEW MACHINE ]")}</span>
                        <span class="t2">
                            {tr("Run")}" " <code>"quipu pair join --space " {move || space.get()}</code> {tr(", paste the string, and wait for the first sync")}
                        </span>
                        <Show when=move || has_store.get() == Some(false)>
                            <span class="t3">{tr("Pairing needs a connected store. This space has none yet, so there is no string to show")}</span>
                        </Show>
                    </div>
                </div>
            </div>
        </Show>
    }
}

/// One machine. Its name, system and version are not in the data, so the
/// tile says what is: what it wrote, and how the exchange with it stands.
fn tile(
    machine: &Machine,
    color: &'static str,
    store: Memo<Option<api::ConnectedStore>>,
) -> AnyView {
    let this = machine.this;
    let title = if this {
        tr("This machine").to_string()
    } else {
        tf(
            "Machine {id}",
            &[("id", machine.id.get(..4).unwrap_or(&machine.id).to_string())],
        )
    };
    let written = if this {
        counted(
            "{n} record written here|{n} records written here",
            machine.records,
        )
    } else if machine.records == 0 {
        tr("Nothing written there yet").to_string()
    } else {
        counted(
            "{n} record written there|{n} records written there",
            machine.records,
        )
    };
    let last = machine.last_at.as_deref().map(|at| {
        tf(
            "Last record written {time}",
            &[("time", fmt::date_time(at))],
        )
    });
    let received = machine.received_packs;
    let exchange = move || {
        if this {
            Some(store.with(synced))
        } else {
            received.map(|n| counted("{n} pack received from it|{n} packs received from it", n))
        }
    };
    let button = if this { tr("Rename") } else { tr("Remove") };
    view! {
        <div style=format!("{TILE}background:#0E0F11")>
            <div style="display: flex; align-items: center; gap: 8px">
                <span style=square(color)></span>
                <span style="font-weight: 600">{title}</span>
                <span class="t3 mono" style="font-size: 12px">{machine.id.clone()}</span>
            </div>
            {last.map(|line| view! { <span class="t2">{line}</span> })}
            <span class="t2">{written}</span>
            {move || exchange().map(|line| view! { <span class="t3">{line}</span> })}
            // The resources of another machine are not in the data yet.
            {(!this).then(|| view! { <span class="t3">{tr("Every machine reports its own resources. They arrive with sync")}</span> })}
            <span style="flex: 1"></span>
            <div style="display: flex; gap: 8px; padding-top: 8px">
                <button
                    type="button"
                    class="btn"
                    disabled
                    title=tr("not built yet")
                    style=format!("{}{NOT_BUILT}", if this { "" } else { "color:#FF6B6B;" })
                >
                    {button}
                </button>
            </div>
        </div>
    }
    .into_any()
}

/// How sync stands on this machine, as a line.
fn synced(store: &Option<ConnectedStore>) -> String {
    match store {
        None => tr("Never synced, no store is connected").to_string(),
        Some(store) => match &store.last_cycle_at {
            Some(at) => tf("Synced {when}", &[("when", fmt::ago(at))]),
            None => tr("Not synced yet").to_string(),
        },
    }
}

/// `58 MB`, `0.3 MB`, `1.1 GB`: a size in the cards of this machine.
fn mb(bytes: f64) -> String {
    let v = bytes / MIB;
    if v >= 1000.0 {
        let text = format!("{:.2}", v / 1024.0);
        format!("{} GB", text.strip_suffix('0').unwrap_or(&text))
    } else if v <= 0.0 {
        "0 MB".to_string()
    } else if v < 0.1 {
        tr("under 0.1 MB").to_string()
    } else if v < 1.0 {
        format!("{v:.1} MB")
    } else {
        format!("{} MB", v.round() as u64)
    }
}

fn process(r: &Resources, kind: &str) -> api::ProcessKind {
    r.processes
        .iter()
        .find(|p| p.kind == kind)
        .cloned()
        .unwrap_or_default()
}

/// A row of Memory now.
#[derive(Clone, PartialEq)]
struct MemRow {
    name: &'static str,
    color: &'static str,
    /// Has memory: a row without any is drawn faint.
    lit: bool,
    value: String,
    sub: String,
    warn: bool,
}

fn mem_rows(r: &Resources) -> Vec<MemRow> {
    let ui = process(r, "ui");
    let mcp = process(r, "mcp");
    let background = process(r, "background");
    let lit = |p: &api::ProcessKind| (p.rss_bytes / MIB).round() >= 1.0;

    let stale = ui.longest_up_secs > UI_IDLE_SECS;
    let ui_sub = if stale {
        let secs = ui.longest_up_secs;
        if secs >= 86_400.0 {
            tn(
                "Up for {n} day. It should close after 30 minutes unused|Up for {n} days. It should close after 30 minutes unused",
                (secs / 86_400.0).round() as u64,
            )
        } else if secs >= 3_600.0 {
            tn(
                "Up for {n} hour. It should close after 30 minutes unused|Up for {n} hours. It should close after 30 minutes unused",
                (secs / 3_600.0).round() as u64,
            )
        } else {
            tn(
                "Up for {n} minute. It should close after 30 minutes unused|Up for {n} minutes. It should close after 30 minutes unused",
                (secs / 60.0).round() as u64,
            )
        }
    } else {
        tr("Closes itself after 30 minutes unused").to_string()
    };
    let mcp_sub = if mcp.count == 0 {
        tr("No agent session is open").to_string()
    } else {
        let each = mcp.rss_bytes / mcp.count as f64 / MIB;
        let size = if each >= 2.0 {
            tf("about {n} MB", &[("n", (each.round() as u64).to_string())])
        } else if each < 1.0 {
            tr("under 1 MB").to_string()
        } else if each.floor() == each.ceil() {
            format!("{} MB", each as u64)
        } else {
            tf(
                "{a} to {b} MB",
                &[
                    ("a", (each.floor() as u64).to_string()),
                    ("b", (each.ceil() as u64).to_string()),
                ],
            )
        };
        tf(
            "{n} open, {size} each",
            &[("n", mcp.count.to_string()), ("size", size)],
        )
    };
    let background_sub = if background.count == 0 {
        tr("Not running. A few seconds at a time").to_string()
    } else {
        tr("Compressing a session right now").to_string()
    };

    vec![
        MemRow {
            name: tr("This page"),
            color: "#4C8DFF",
            lit: lit(&ui),
            value: mb(ui.rss_bytes),
            sub: ui_sub,
            warn: stale,
        },
        MemRow {
            name: tr("Agent sessions"),
            color: "#3DDC6E",
            lit: lit(&mcp),
            value: mb(mcp.rss_bytes),
            sub: mcp_sub,
            warn: false,
        },
        MemRow {
            name: tr("Background work"),
            color: AMBER,
            lit: lit(&background),
            value: mb(background.rss_bytes),
            sub: background_sub,
            warn: false,
        },
    ]
}

/// One square per MB of each row, in the row's colour; scaled down together
/// when there are more than [`MAX_CELLS`].
fn mem_cells(r: &Resources) -> Vec<String> {
    let counts =
        ["ui", "mcp", "background"].map(|kind| (process(r, kind).rss_bytes / MIB).round() as usize);
    let total: usize = counts.iter().sum();
    let colors = ["#4C8DFF", "#3DDC6E", AMBER];
    let mut cells = Vec::new();
    for (q, (&n, color)) in counts.iter().zip(colors).enumerate() {
        let n = if total > MAX_CELLS && n > 0 {
            ((n as f64 * MAX_CELLS as f64 / total as f64).round() as usize).max(1)
        } else {
            n
        };
        for j in 0..n {
            cells.push(format!(
                "width:6px;height:6px;border-radius:1.5px;background:{color};animation-delay:{}ms",
                q * 200 + j * 8
            ));
        }
    }
    cells
}

/// The parts of On disk: name, colour, size.
fn disk_parts(r: &Resources) -> [(&'static str, &'static str, f64); 4] {
    [
        (tr("Search index"), "#9B6BFF", r.disk.index),
        (tr("Log of records"), "#4C8DFF", r.disk.log),
        (tr("State"), "#22C7D9", r.disk.state),
        (tr("Queue of events"), AMBER, r.disk.queue),
    ]
}

fn disk_bar(r: &Resources) -> Vec<String> {
    let parts = disk_parts(r);
    let sum: f64 = parts.iter().map(|part| part.2).sum();
    parts
        .iter()
        .enumerate()
        .map(|(j, (_, color, v))| {
            format!(
                "flex:{} 1 0;min-width:4px;border-radius:3px;background:{color};animation-delay:{}ms",
                v.max(sum * 0.012),
                j * 90
            )
        })
        .collect()
}

/// The last 24 hours, each as the styles of its stubs, the newest last. An
/// empty hour is one grey stub; a busy one stacks up to [`MAX_STUBS`].
fn hour_columns(by_hour: &[usize]) -> Vec<Vec<String>> {
    let last = &by_hour[by_hour.len().saturating_sub(24)..];
    let mut counts = vec![0; 24 - last.len()];
    counts.extend_from_slice(last);
    let most = counts.iter().copied().max().unwrap_or(0);
    counts
        .into_iter()
        .enumerate()
        .map(|(h, n)| {
            if n == 0 {
                return vec![
                    "width:100%;height:3px;border-radius:1px;background:#303136".to_string(),
                ];
            }
            let stubs = if most > MAX_STUBS {
                (n * MAX_STUBS).div_ceil(most)
            } else {
                n
            };
            let opacity = (0.45 + 0.55 * h as f64 / 18.0).min(1.0);
            (0..stubs)
                .map(|j| {
                    format!(
                        "width:100%;height:3px;border-radius:1px;background:#F2F2F3;opacity:{opacity:.2};animation-delay:{}ms",
                        h * 30 + j * 20
                    )
                })
                .collect()
        })
        .collect()
}

const CARD: &str = "padding: 14px; border-radius: 10px; background: #17181B; display: flex; flex-direction: column; gap: 12px";
const CARD_HEAD: &str = "display: flex; align-items: baseline; justify-content: space-between";
const BIG: &str = "font-size: 20px; line-height: 24px; font-weight: 600";

/// This machine: what it is, and what it takes.
#[component]
fn ThisMachine(
    used: RwSignal<Option<Resources>>,
    me: Memo<Option<(String, u64)>>,
    store: Memo<Option<ConnectedStore>>,
) -> impl IntoView {
    let shared = ctx();
    let now = move || used.get().unwrap_or_default();
    // Each figure is a memo, so a new answer redraws only what it changed.
    let facts = Memo::new(move |_| {
        let r = now();
        let records = me.with(|me| me.as_ref().map_or(0, |me| me.1));
        let sync = store.with(synced);
        let mut sync = sync.chars();
        let sync = sync
            .next()
            .map(|c| c.to_lowercase().chain(sync).collect::<String>())
            .unwrap_or_default();
        format!(
            "{} · quipu {} · {} · {sync}",
            r.os,
            r.version,
            counted("{n} record written here|{n} records written here", records)
        )
    });
    let id =
        Memo::new(move |_| me.with(|me| me.as_ref().map(|me| me.0.clone()).unwrap_or_default()));

    let mem_total = Memo::new(move |_| mb(now().memory_bytes));
    let rows = Memo::new(move |_| mem_rows(&now()));
    let cells = Memo::new(move |_| mem_cells(&now()));

    let bloated = Memo::new(move |_| now().index_bloated);
    let disk_total = Memo::new(move |_| mb(disk_parts(&now()).iter().map(|part| part.2).sum()));
    let bar = Memo::new(move |_| disk_bar(&now()));
    let disk_rows = Memo::new(move |_| {
        disk_parts(&now())
            .map(|(name, color, v)| (name, color, mb(v)))
            .to_vec()
    });
    let program = Memo::new(move |_| fmt::bytes(now().disk.program));

    let hours = Memo::new(move |_| hour_columns(&now().records_by_hour));
    let today = Memo::new(move |_| {
        let by_hour = now().records_by_hour;
        let last = &by_hour[by_hour.len().saturating_sub(24)..];
        fmt::count(last.iter().sum::<usize>() as u64)
    });
    let calls = Memo::new(move |_| fmt::count(now().model_calls as u64));
    let tokens = Memo::new(move |_| {
        let r = now();
        tf(
            "{in} tokens in, {out} out",
            &[
                ("in", fmt::tokens(r.tokens_in as u64)),
                ("out", fmt::tokens(r.tokens_out as u64)),
            ],
        )
    });

    // Rebuilding the search index: the token comes from the store's answer
    // at the moment of the click, and the figures are asked for again after.
    let rebuilding = RwSignal::new(false);
    let failed = RwSignal::new(None::<String>);
    let rebuild = move |_| {
        if rebuilding.get_untracked() {
            return;
        }
        rebuilding.set(true);
        failed.set(None);
        leptos::task::spawn_local(async move {
            let done = match api::get::<StoreInfo>("/api/store").await {
                Ok(info) => {
                    api::post_json::<serde_json::Value>(
                        "/api/index/rebuild",
                        &json!({ "token": info.token }),
                    )
                    .await
                }
                Err(why) => Err(why),
            };
            match done {
                Ok(_) => {
                    if let Ok(fresh) = api::get::<Resources>("/api/resources").await {
                        let _ = used.try_set(Some(fresh));
                    }
                }
                Err(why) => {
                    let _ = failed.try_set(Some(why.sentence()));
                }
            }
            let _ = rebuilding.try_set(false);
        });
    };

    view! {
        <div style="display: flex; flex-direction: column; gap: 16px; padding: 16px; border-radius: 12px; background: #0E0F11">
            <div style="display: flex; align-items: center; gap: 12px">
                <span style="width: 10px; height: 10px; border-radius: 3px; flex: none; background: #4C8DFF; box-shadow: 0 0 0 4px rgba(76,141,255,.16)"></span>
                <span style="display: flex; flex-direction: column; gap: 2px; min-width: 0">
                    <span style="display: flex; align-items: baseline; gap: 8px">
                        <span style="font-size: 16px; font-weight: 600">{tr("This machine")}</span>
                        <span class="t3 mono" style="font-size: 12px">{move || id.get()}</span>
                    </span>
                    <span class="t2" style="font-size: 12px">{move || facts.get()}</span>
                </span>
                <button
                    type="button"
                    class="btn"
                    disabled
                    title=tr("not built yet")
                    style=format!("margin-left: auto; height: 28px; font-size: 12px; font-weight: 400;{NOT_BUILT}")
                >
                    {tr("Rename")}
                </button>
            </div>
            <div style="display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 12px">
                <div style=CARD>
                    <span style=CARD_HEAD>
                        <span class="t3" style="font-size: 12px">{tr("Memory now")}</span>
                        <span style=format!("{BIG}; font-variant-numeric: tabular-nums")>{move || mem_total.get()}</span>
                    </span>
                    <span aria-hidden="true" style="display: flex; flex-wrap: wrap; gap: 2px; min-height: 30px; align-content: flex-start">
                        {move || cells.get().into_iter().map(|d| view! { <span class="px" style=d></span> }).collect_view()}
                    </span>
                    <span style="display: flex; flex-direction: column; gap: 8px">
                        {move || rows.get().into_iter().map(|r| {
                            let swatch = format!(
                                "width:8px;height:8px;border-radius:2px;background:{};opacity:{}",
                                r.color,
                                if r.lit { "1" } else { "0.3" }
                            );
                            let sub = format!(
                                "font-size:12px;color:{}",
                                if r.warn { AMBER } else { "#85868C" }
                            );
                            view! {
                                <span style="display: grid; grid-template-columns: 8px minmax(0, 1fr) auto; gap: 8px; align-items: baseline">
                                    <span style=swatch></span>
                                    <span style="display: flex; flex-direction: column; min-width: 0">
                                        <span style="white-space: nowrap; overflow: hidden; text-overflow: ellipsis">{r.name}</span>
                                        <span style=sub>{r.sub}</span>
                                    </span>
                                    <span style="font-variant-numeric: tabular-nums">{r.value}</span>
                                </span>
                            }
                        }).collect_view()}
                    </span>
                </div>
                <div style=CARD>
                    <span style=CARD_HEAD>
                        <span class="t3" style="font-size: 12px">{tr("On disk")}</span>
                        <span style=move || format!("{BIG};color:{}", if bloated.get() { AMBER } else { "#F2F2F3" })>{move || disk_total.get()}</span>
                    </span>
                    <span aria-hidden="true" style="display: flex; gap: 2px; height: 30px; align-items: stretch">
                        {move || bar.get().into_iter().map(|d| view! { <span class="px" style=d></span> }).collect_view()}
                    </span>
                    <span style="display: flex; flex-direction: column; gap: 8px">
                        {move || disk_rows.get().into_iter().enumerate().map(|(j, (name, color, v))| {
                            let swatch = format!("width:8px;height:8px;border-radius:2px;flex:none;background:{color}");
                            let value = format!(
                                "margin-left:auto;font-variant-numeric:tabular-nums;color:{}",
                                if bloated.get() && j == 0 { AMBER } else { "#F2F2F3" }
                            );
                            view! {
                                <span style="display: grid; grid-template-columns: 8px minmax(0, 1fr) auto; gap: 8px; align-items: center">
                                    <span style=swatch></span>
                                    <span class="t2">{name}</span>
                                    <span style=value>{v}</span>
                                </span>
                            }
                        }).collect_view()}
                        <span class="t3" style="font-size: 12px">{move || tf("The program itself is {size}", &[("size", program.get())])}</span>
                    </span>
                </div>
                <div style=CARD>
                    <span style=CARD_HEAD>
                        <span class="t3" style="font-size: 12px">{tr("Records today")}</span>
                        <span style=BIG>{move || today.get()}</span>
                    </span>
                    <span aria-hidden="true" style="display: grid; grid-template-columns: repeat(24, minmax(0, 1fr)); gap: 2px; height: 30px; align-items: end">
                        {move || hours.get().into_iter().map(|stubs| view! {
                            <span style="display: flex; flex-direction: column-reverse; gap: 2px">
                                {stubs.into_iter().map(|d| view! { <span class="px" style=d></span> }).collect_view()}
                            </span>
                        }).collect_view()}
                    </span>
                    <span style="display: flex; flex-direction: column; gap: 8px">
                        <span style="display: grid; grid-template-columns: minmax(0, 1fr) auto; gap: 8px; align-items: baseline">
                            <span style="display: flex; flex-direction: column">
                                <span>{tr("Model calls")}</span>
                                <span class="t3" style="font-size: 12px">{move || tokens.get()}</span>
                            </span>
                            <span style="font-variant-numeric: tabular-nums">{move || calls.get()}</span>
                        </span>
                        <button
                            type="button"
                            class="t2"
                            on:click=move |_| shared.go(Screen::Models)
                            style="align-self: flex-start; font-size: 12px"
                        >
                            {tr("Models and cost →")}
                        </button>
                    </span>
                </div>
            </div>
            <Show when=move || bloated.get()>
                <div style="display: flex; align-items: center; gap: 10px; padding: 10px 12px; border-radius: 8px; background: #17181B">
                    <span style=format!("width: 8px; height: 8px; border-radius: 2px; flex: none; background: {AMBER}")></span>
                    <span style="flex: 1">
                        {tr("The search index is far larger than the log it covers. Rebuilding it brings it back to about one and a half times the log")}
                        {move || failed.get().map(|why| view! { <span style="display: block; color: #FF9B9B">{why}</span> })}
                    </span>
                    <button
                        type="button"
                        class="btn"
                        disabled=move || rebuilding.get()
                        on:click=rebuild
                        style=move || if rebuilding.get() { NOT_BUILT } else { "" }
                    >
                        {move || if rebuilding.get() { tr("Rebuilding…") } else { tr("Rebuild the index") }}
                    </button>
                </div>
            </Show>
            <span class="t3" style="font-size: 12px">{tr("Capture runs as a hook for about 10 ms per event, so it never shows in memory")}</span>
        </div>
    }
}
