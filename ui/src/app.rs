//! The frame every screen sits in: the header with the search field, the
//! sections on the left, and what the screens share.

use leptos::prelude::*;

use crate::api::{self, Failure, Status};
use crate::fmt::{self, Piece};
use crate::i18n::{tn, tr};
use crate::screens::{
    machines::Machines, models::Models, overview::Overview, privacy::Privacy,
    project::ProjectModal, projects::Projects, record::RecordModal, records::Records,
    security::Security, session::SessionModal, sessions::Sessions, settings::Settings,
    sharing::Sharing, storage::Storage, user::User,
};

/// How often the header asks the server how the memory is doing.
const STATUS_EVERY_MS: u64 = 20_000;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Screen {
    Overview,
    Sessions,
    Records,
    Projects,
    User,
    Models,
    Security,
    Privacy,
    Settings,
    Storage,
    Machines,
    Sharing,
}

/// What the screens share. Get it with [`ctx`].
#[derive(Clone, Copy)]
pub struct Ctx {
    pub screen: RwSignal<Screen>,
    /// The "Add a machine" dialog of Machines is open. Storage sets it to
    /// send the person there with the dialog already up.
    pub open_pair: RwSignal<bool>,
    /// The text in the search field. Not empty: Records shows a search.
    pub query: RwSignal<String>,
    /// Only this project's records and sessions; `None` is every project.
    /// `Some("")` is "no project".
    pub project: RwSignal<Option<String>>,
    /// The id of the record opened over the screen.
    pub record: RwSignal<Option<String>>,
    /// The id of the session opened over the screen.
    pub session: RwSignal<Option<String>>,
    /// The ids of the records the current screen lists, in its order: what
    /// the arrows of an opened record step through.
    pub record_list: RwSignal<Vec<String>>,
    /// The key of the project whose card is opened over the screen.
    pub project_card: RwSignal<Option<String>>,
    /// A project the map of the Overview should open focused on, once.
    pub map_focus: RwSignal<Option<String>>,
    /// Counts up when a project is pinned or unpinned anywhere, so that the
    /// map and the Projects screen read the pins again.
    pub pins: RwSignal<u32>,
    /// How many permissions wait for the person's yes or no.
    pub asks: RwSignal<u64>,
    /// What the first screen waits for, for the header; empty when nothing.
    pub first: RwSignal<&'static str>,
    /// The last answer of `/api/status`; `None` until the first one.
    pub status: RwSignal<Option<Result<Status, Failure>>>,
}

pub fn ctx() -> Ctx {
    expect_context::<Ctx>()
}

/// Asks for the status now. A change that the status tells of calls this
/// instead of waiting for the next turn.
pub fn ask_status(status: RwSignal<Option<Result<Status, Failure>>>) {
    leptos::task::spawn_local(async move {
        let answer = api::get::<Status>("/api/status").await;
        status.set(Some(answer));
    });
}

impl Ctx {
    /// This machine's id, empty until the status is known.
    pub fn machine(&self) -> String {
        self.status
            .with(|s| {
                s.as_ref()
                    .and_then(|s| s.as_ref().ok())
                    .map(|s| s.machine.clone())
            })
            .unwrap_or_default()
    }

    /// A machine's platform (`macos`, `windows`, `linux`), once known.
    pub fn platform(&self, id: &str) -> Option<String> {
        self.status.with(|s| {
            s.as_ref()
                .and_then(|s| s.as_ref().ok())
                .and_then(|s| s.platforms.get(id).cloned())
        })
    }

    /// The accent of the space: one color for personal, another for work.
    pub fn accent(&self) -> &'static str {
        let work = self.status.with(|s| {
            s.as_ref()
                .and_then(|s| s.as_ref().ok())
                .is_some_and(|s| s.space == "work")
        });
        if work { "#7FB7C9" } else { "#E2A85A" }
    }

    pub fn go(&self, screen: Screen) {
        self.record.set(None);
        self.session.set(None);
        self.project_card.set(None);
        self.record_list.set(Vec::new());
        self.screen.set(screen);
    }
}

/// Text from memory, shown as text: backquoted spans as code, removed
/// secrets as a neutral chip, and the words of `highlight` marked.
#[component]
pub fn Text(#[prop(into)] text: String, #[prop(optional)] highlight: Vec<String>) -> impl IntoView {
    fmt::pieces(&text, &highlight)
        .into_iter()
        .map(|piece| match piece {
            Piece::Plain(t) => view! { <span>{t}</span> }.into_any(),
            Piece::Code(t) => view! { <code>{t}</code> }.into_any(),
            Piece::Secret(kind) => {
                view! { <span class="secret" title=tr("A secret was removed here before anything was stored")>{tr("secret removed: ")} {kind}</span> }
                    .into_any()
            }
            Piece::Hit(t) => view! { <mark>{t}</mark> }.into_any(),
        })
        .collect_view()
}

/// The card shown in place of a screen's content when a request failed.
#[component]
pub fn Failed(failure: Failure) -> impl IntoView {
    let stopped = failure == Failure::NotAnswering;
    view! {
        <section class="card" role="alert" style="padding: 16px 20px; display: flex; align-items: flex-start; gap: 12px">
            <span style="width: 8px; height: 8px; margin-top: 6px; border-radius: 2px; flex: none; box-sizing: border-box; border: 1px solid #9A9BA1"></span>
            <div style="flex: 1; display: flex; flex-direction: column; gap: 4px">
                <span style="font-weight: 600">{failure.sentence()}</span>
                <Show when=move || stopped>
                    <span class="t2">
                        {tr("The window closes itself after 30 minutes without use. Capture and search keep working without it. Start it again with ")}
                        <code>"quipu ui --space " {move || ctx().status.with(|s| s.as_ref().and_then(|s| s.as_ref().ok()).map(|s| s.space.clone())).unwrap_or_else(|| "NAME".to_string())}</code>
                    </span>
                </Show>
            </div>
        </section>
    }
}

const ICONS: [(&str, &str); 11] = [
    ("grid", "M4 4h6v6H4zM14 4h6v6h-6zM14 14h6v6h-6zM4 14h6v6H4z"),
    ("term", "M4 17l6-6-6-6M12 19h8"),
    ("list", "M9 6h11M9 12h11M9 18h11M4 6h.01M4 12h.01M4 18h.01"),
    (
        "folder",
        "M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z",
    ),
    ("monitor", "M3 4h18v12H3zM8 20h8M12 16v4"),
    (
        "db",
        "M4 6c0-1.7 3.6-3 8-3s8 1.3 8 3-3.6 3-8 3-8-1.3-8-3zM4 6v12c0 1.7 3.6 3 8 3s8-1.3 8-3V6M4 12c0 1.7 3.6 3 8 3s8-1.3 8-3",
    ),
    (
        "cpu",
        "M6 6h12v12H6zM9 2v4M15 2v4M9 18v4M15 18v4M2 9h4M2 15h4M18 9h4M18 15h4",
    ),
    (
        "users",
        "M16 21v-2a4 4 0 0 0-4-4H7a4 4 0 0 0-4 4v2M9.5 11a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM21 21v-2a4 4 0 0 0-3-3.9M16 3.1a4 4 0 0 1 0 7.8",
    ),
    (
        "user",
        "M20 21v-2a4 4 0 0 0-4-4H8a4 4 0 0 0-4 4v2M12 11a4 4 0 1 0 0-8 4 4 0 0 0 0 8z",
    ),
    ("shield", "M12 21s8-4 8-10V5l-8-3-8 3v6c0 6 8 10 8 10z"),
    (
        "lock",
        "M6.5 11h11a1.5 1.5 0 0 1 1.5 1.5v7a1.5 1.5 0 0 1-1.5 1.5h-11A1.5 1.5 0 0 1 5 19.5v-7A1.5 1.5 0 0 1 6.5 11zM8 11V7.5a4 4 0 0 1 8 0V11M12 15v2",
    ),
];
const SLIDERS: &str = "M4 21v-7M4 10V3M12 21v-9M12 8V3M20 21v-5M20 12V3M2 14h4M10 8h4M18 16h4";

fn icon(name: &str) -> &'static str {
    ICONS
        .iter()
        .find(|(n, _)| *n == name)
        .map_or(SLIDERS, |(_, path)| path)
}

/// The sections: group, then `(label, icon, screen)`.
const NAV: [(&str, &[(&str, &str, Screen)]); 3] = [
    (
        "Memory",
        &[
            ("Overview", "grid", Screen::Overview),
            ("Sessions", "term", Screen::Sessions),
            ("Records", "list", Screen::Records),
            ("Projects", "folder", Screen::Projects),
            ("About you", "user", Screen::User),
        ],
    ),
    (
        "Connections",
        &[
            ("Machines", "monitor", Screen::Machines),
            ("Storage & sync", "db", Screen::Storage),
            ("Models & cost", "cpu", Screen::Models),
            ("Sharing", "users", Screen::Sharing),
        ],
    ),
    (
        "This space",
        &[
            ("Security", "lock", Screen::Security),
            ("Privacy", "shield", Screen::Privacy),
            ("Settings", "sliders", Screen::Settings),
        ],
    ),
];

/// The color and the words of the header's health mark.
fn health(status: &Option<Result<Status, Failure>>, first: &'static str) -> (&'static str, bool, String) {
    const GREEN: &str = "#3DDC6E";
    const RED: &str = "#FF6B6B";
    const ORANGE: &str = "#FF8A3D";
    const GREY: &str = "#85868C";
    match status {
        None => (GREY, true, tr("Connecting").to_string()),
        Some(Err(_)) => (GREY, true, tr("Not connected").to_string()),
        Some(Ok(s)) if s.faults().next().is_some() => (
            RED,
            false,
            tn("{n} problem|{n} problems", s.faults().count() as u64),
        ),
        Some(Ok(s)) if s.none_answers() && s.locked() > 0 => {
            (RED, false, tr("No model can answer").to_string())
        }
        Some(Ok(s)) if s.locked() > 0 => (
            ORANGE,
            false,
            tn("{n} problem|{n} problems", s.locked() as u64),
        ),
        // An empty space is no fault: it says what it waits for.
        Some(Ok(s)) if !first.is_empty() && s.empty() => {
            (GREY, true, first.to_string())
        }
        Some(Ok(s)) if s.models.is_empty() && !s.modelless() => {
            (ORANGE, false, tr("Capturing, not compressing").to_string())
        }
        Some(Ok(s)) if s.store.is_none() || s.empty() => {
            (GREY, true, tr("Nothing captured yet").to_string())
        }
        Some(Ok(_)) => (GREEN, false, tr("Memory is being written").to_string()),
    }
}

#[component]
pub fn App() -> impl IntoView {
    let shared = Ctx {
        screen: RwSignal::new(Screen::Overview),
        open_pair: RwSignal::new(false),
        query: RwSignal::new(String::new()),
        project: RwSignal::new(None),
        record: RwSignal::new(None),
        session: RwSignal::new(None),
        record_list: RwSignal::new(Vec::new()),
        project_card: RwSignal::new(None),
        map_focus: RwSignal::new(None),
        pins: RwSignal::new(0),
        asks: RwSignal::new(0),
        first: RwSignal::new(""),
        status: RwSignal::new(None),
    };
    provide_context(shared);
    crate::screens::permissions::count(shared);

    let ask = move || ask_status(shared.status);
    ask();
    let _ = set_interval_with_handle(ask, std::time::Duration::from_millis(STATUS_EVERY_MS));

    let search = NodeRef::<leptos::html::Input>::new();
    // `/` puts the cursor in the search field, Escape closes what is open.
    window_event_listener(leptos::ev::keydown, move |ev| {
        let typing = document()
            .active_element()
            .is_some_and(|el| matches!(el.tag_name().as_str(), "INPUT" | "TEXTAREA" | "SELECT"));
        match ev.key().as_str() {
            "/" if !typing => {
                ev.prevent_default();
                if let Some(input) = search.get() {
                    let _ = input.focus();
                }
            }
            "Escape" => {
                if shared.open_pair.get_untracked() {
                    shared.open_pair.set(false);
                } else if shared.record.get_untracked().is_some() {
                    shared.record.set(None);
                } else if shared.project_card.get_untracked().is_some() {
                    shared.project_card.set(None);
                } else if shared.session.get_untracked().is_some() {
                    shared.session.set(None);
                }
            }
            _ => {}
        }
    });

    let counts = move |label: &str| -> String {
        if label == "About you" {
            let asks = shared.asks.get();
            return if asks > 0 { asks.to_string() } else { String::new() };
        }
        shared.status.with(|s| {
            let Some(Ok(s)) = s else {
                return String::new();
            };
            match (label, &s.store) {
                ("Records", Some(store)) => fmt::count(store.records as u64),
                ("Projects", Some(store)) => store.projects.to_string(),
                ("Overview", _) if s.faults().next().is_some() => s.faults().count().to_string(),
                _ => String::new(),
            }
        })
    };

    view! {
        <div style="min-height: 100vh; display: flex; justify-content: center">
        <div style="width: 1040px; max-width: 100%; flex: none; display: flex; flex-direction: column">
            <header style="display: flex; flex-wrap: wrap; align-items: center; gap: 12px 20px; padding: 14px 20px">
                <div style="display: flex; align-items: center; gap: 10px">
                    <svg width="20" height="20" viewBox="0 0 20 20" fill="none" aria-hidden="true">
                        <rect x="2" y="2" width="4" height="4" rx="1" fill="#4C8DFF"/>
                        <rect x="8" y="2" width="4" height="4" rx="1" fill="#3DDC6E"/>
                        <rect x="14" y="2" width="4" height="4" rx="1" fill="#F2468E"/>
                        <rect x="2" y="8" width="4" height="4" rx="1" fill="#4C8DFF" opacity=".35"/>
                        <rect x="8" y="8" width="4" height="4" rx="1" fill="#3DDC6E"/>
                        <rect x="14" y="8" width="4" height="4" rx="1" fill="#F2468E" opacity=".35"/>
                        <rect x="8" y="14" width="4" height="4" rx="1" fill="#3DDC6E" opacity=".35"/>
                    </svg>
                    <span style="font-weight: 600; font-size: 14px">"Quipu"</span>
                    <span style=move || format!("display: flex; align-items: center; gap: 6px; height: 24px; padding: 0 8px; border-radius: 6px; background: #1E1F23; color: {}; font-weight: 500", shared.accent())>
                        <span style=move || format!("width: 6px; height: 6px; border-radius: 2px; background: {}", shared.accent())></span>
                        {move || shared.status.with(|s| s.as_ref().and_then(|s| s.as_ref().ok()).map(|s| s.space.clone())).unwrap_or_default()}
                    </span>
                </div>
                <label style="flex: 1 1 280px; max-width: 480px; display: flex; align-items: center; gap: 10px; height: 34px; padding: 0 10px; border-radius: 10px; background: #17181B; border: 1px solid #232428">
                    <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="#85868C" stroke-width="2" aria-hidden="true"><circle cx="11" cy="11" r="7"/><path d="m20 20-3.5-3.5"/></svg>
                    <input
                        node_ref=search
                        aria-label=tr("Search memory")
                        placeholder=tr("Search memory")
                        prop:value=move || shared.query.get()
                        on:input=move |ev| {
                            shared.query.set(event_target_value(&ev));
                            if shared.screen.get_untracked() != Screen::Records {
                                shared.go(Screen::Records);
                            }
                        }
                        style="flex: 1; min-width: 0; background: transparent; border: 0; outline: 0; color: #F2F2F3; font: inherit"
                    />
                    <kbd>"/"</kbd>
                </label>
                <span class="t2" style="margin-left: auto; display: flex; align-items: center; gap: 8px">
                    <span style=move || {
                        let (color, hollow, _) = shared.status.with(|s| health(s, shared.first.get()));
                        if hollow {
                            format!("width: 8px; height: 8px; border-radius: 2px; box-sizing: border-box; border: 1px solid {color}")
                        } else {
                            format!("width: 8px; height: 8px; border-radius: 2px; background: {color}")
                        }
                    }></span>
                    {move || shared.status.with(|s| health(s, shared.first.get())).2}
                </span>
            </header>

            <div style="flex: 1; display: flex">
                <nav class="shell-nav" aria-label=tr("Sections") style="flex: none; width: 188px; box-sizing: border-box; padding: 8px 8px 20px 12px; display: flex; flex-direction: column; gap: 20px">
                    {NAV
                        .iter()
                        .map(|&(group, items)| {
                            view! {
                                <div style="display: flex; flex-direction: column; gap: 2px">
                                    <span class="t3" style="padding: 0 10px 6px; font-size: 12px">{tr(group)}</span>
                                    {items
                                        .iter()
                                        .map(|&(label, ic, target)| {
                                            let on = move || shared.screen.get() == target;
                                            view! {
                                                <button
                                                    type="button"
                                                    class="row"
                                                    on:click=move |_| shared.go(target)
                                                    aria-current=move || on().then_some("page")
                                                    style=move || format!(
                                                        "display: flex; align-items: center; gap: 12px; height: 32px; padding: 0 10px; border-radius: 8px; {}",
                                                        if on() { "color: #F2F2F3; background: #1E1F23" } else { "color: #9A9BA1" },
                                                    )
                                                >
                                                    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke=move || if on() { shared.accent() } else { "#85868C" } stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" style="flex: none" aria-hidden="true">
                                                        <path d=icon(ic)></path>
                                                    </svg>
                                                    <span style="flex: 1; min-width: 0; white-space: nowrap; overflow: hidden; text-overflow: ellipsis" title=tr(label)>{tr(label)}</span>
                                                    <span style=move || format!(
                                                        "font-size: 12px; font-variant-numeric: tabular-nums; color: {}",
                                                        match label { "Overview" => "#FF6B6B", "About you" => "#F5C518", _ => "#85868C" },
                                                    )>{move || counts(label)}</span>
                                                </button>
                                            }
                                        })
                                        .collect_view()}
                                </div>
                            }
                        })
                        .collect_view()}
                </nav>

                <main class="shell-main" style="flex: 1; min-width: 0; padding: 8px 22px 24px 8px; display: flex; flex-direction: column">
                    {move || match shared.screen.get() {
                        Screen::Overview => view! { <Overview/> }.into_any(),
                        Screen::Sessions => view! { <Sessions/> }.into_any(),
                        Screen::Records => view! { <Records/> }.into_any(),
                        Screen::Projects => view! { <Projects/> }.into_any(),
                        Screen::User => view! { <User/> }.into_any(),
                        Screen::Models => view! { <Models/> }.into_any(),
                        Screen::Security => view! { <Security/> }.into_any(),
                        Screen::Privacy => view! { <Privacy/> }.into_any(),
                        Screen::Storage => view! { <Storage/> }.into_any(),
                        Screen::Machines => view! { <Machines/> }.into_any(),
                        Screen::Sharing => view! { <Sharing/> }.into_any(),
                        Screen::Settings => view! { <Settings/> }.into_any(),
                    }}
                </main>
            </div>
            {move || shared.project_card.get().map(|key| view! { <ProjectModal key=key/> })}
            {move || shared.session.get().map(|id| view! { <SessionModal id=id/> })}
            {move || shared.record.get().map(|id| view! { <RecordModal id=id/> })}
        </div>
        </div>
    }
}
