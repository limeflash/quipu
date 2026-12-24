//! Security: the sessions that lost this memory because they touched a closed
//! folder or repository, each with a button that gives the memory back, and
//! below them what is closed. Folders and repositories are only shown here:
//! repositories are changed in Settings, folders in the space's config file.

use std::time::Duration;

use leptos::prelude::*;
use serde_json::{Value, json};

use crate::api::{self, ClosedSession, ClosedSessions, Failure};
use crate::app::{Failed, Screen, ctx};
use crate::fmt;
use crate::i18n::{tf, tn, tr};

/// How often the list is asked for again while a session is being checked,
/// or while the last answer was a failure.
const EVERY_MS: u64 = 5_000;
/// Rows of one group shown before "Show more".
const FIRST: usize = 8;

const RED: &str = "#FF6B6B";
const ORANGE: &str = "#FF8A3D";
const AMBER: &str = "#F5C518";
const GREY: &str = "#85868C";
const GREEN: &str = "#3DDC6E";

const CHIP: &str = "align-self: flex-start; max-width: 100%; box-sizing: border-box; padding: 2px 8px; border-radius: 6px; background: #0E0F11; font-size: 12px; overflow-wrap: anywhere";
const RULE_LIST: &str = "display: flex; flex-direction: column; max-height: 252px; overflow: auto; border-radius: 10px; background: #0E0F11";

/// How a session came to be open again while the page was looking.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Opened {
    /// With the button here.
    Here,
    /// It is not closed any more: its check passed, or it was opened elsewhere.
    Elsewhere,
}

/// A session of the list. One that was opened stays until the page is left,
/// so that its row can say what happened.
#[derive(Debug, Clone, PartialEq)]
struct Row {
    session: ClosedSession,
    opened: Option<Opened>,
}

impl Row {
    fn known(&self) -> bool {
        self.session.why != "unknown"
    }
}

/// The rows after a new answer: what is closed now, and what was in the list
/// before and is open since.
fn merged(old: Vec<Row>, fresh: &ClosedSessions) -> Vec<Row> {
    // The newest come first, so an answer that was cut says nothing about
    // the sessions older than its last one.
    let cut = fresh
        .sessions
        .last()
        .filter(|_| fresh.count > fresh.sessions.len() as u64)
        .map(|last| last.closed_at.clone());
    let mut rows: Vec<Row> = fresh
        .sessions
        .iter()
        .map(|session| Row {
            session: session.clone(),
            opened: None,
        })
        .collect();
    for mut row in old {
        if fresh.sessions.iter().any(|s| s.id == row.session.id) {
            continue;
        }
        if row.opened.is_none() && cut.as_ref().is_none_or(|cut| row.session.closed_at > *cut) {
            row.opened = Some(Opened::Elsewhere);
        }
        if row.opened.is_some() {
            rows.push(row);
        }
    }
    rows.sort_by(|a, b| b.session.closed_at.cmp(&a.session.closed_at));
    rows
}

/// What the rows share with the page.
#[derive(Clone, Copy)]
struct Page {
    rows: RwSignal<Vec<Row>>,
    /// The last answer, for the rules and the count.
    info: RwSignal<ClosedSessions>,
    /// `None` until the first answer.
    load: RwSignal<Option<Result<(), Failure>>>,
    /// Counts the sessions opened here: an answer asked for before the last
    /// one would still show it closed.
    turn: StoredValue<u32>,
    /// The header's status: it and the Overview count these sessions too.
    status: RwSignal<Option<Result<api::Status, Failure>>>,
}

impl Page {
    fn ask(self) {
        let Some(turn) = self.turn.try_get_value() else {
            return;
        };
        leptos::task::spawn_local(async move {
            let answer = api::get::<ClosedSessions>("/api/closed").await;
            if self.turn.try_get_value() != Some(turn) {
                return;
            }
            match answer {
                Ok(fresh) => {
                    self.rows
                        .update(|rows| *rows = merged(std::mem::take(rows), &fresh));
                    self.info.set(fresh);
                    // Set once: every change of it draws the list anew, and
                    // with it closes a confirmation that is open.
                    if self.load.get_untracked() != Some(Ok(())) {
                        self.load.set(Some(Ok(())));
                    }
                }
                // A list that is on the page stays there: the header says
                // that nothing answers. The same failure is said once.
                Err(failure) => {
                    let said = self.load.get_untracked();
                    let now = Some(Err(failure));
                    if said != Some(Ok(())) && said != now {
                        self.load.set(now);
                    }
                }
            }
        });
    }

    /// Whether a new answer may say something else than the last one.
    fn waiting(self) -> bool {
        let checking = self.rows.try_with_untracked(|rows| {
            rows.iter()
                .any(|r| r.opened.is_none() && r.session.why == "checking")
        });
        let failed = self.load.try_with_untracked(|l| matches!(l, Some(Err(_))));
        checking == Some(true) || failed == Some(true)
    }

    fn opened_here(self, id: &str) {
        self.turn.try_update_value(|t| *t += 1);
        self.rows.try_update(|rows| {
            if let Some(row) = rows.iter_mut().find(|r| r.session.id == id) {
                row.opened = Some(Opened::Here);
            }
        });
        self.ask();
        leptos::task::spawn_local(async move {
            let answer = api::get::<api::Status>("/api/status").await;
            self.status.set(Some(answer));
        });
    }
}

#[component]
pub fn Security() -> impl IntoView {
    let page = Page {
        rows: RwSignal::new(Vec::new()),
        info: RwSignal::new(ClosedSessions::default()),
        load: RwSignal::new(None),
        turn: StoredValue::new(0),
        status: ctx().status,
    };
    page.ask();
    let poll = set_interval_with_handle(
        move || {
            if page.waiting() {
                page.ask();
            }
        },
        Duration::from_millis(EVERY_MS),
    );
    on_cleanup(move || {
        if let Ok(handle) = poll {
            handle.clear();
        }
    });

    view! {
        <div style="flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 16px">
            <section class="card" style="padding: 20px 20px 8px; display: flex; flex-direction: column">
                <div style="display: flex; flex-wrap: wrap; align-items: baseline; gap: 0 10px">
                    <h1 style="margin: 0; font-size: 18px; line-height: 26px; font-weight: 600; letter-spacing: -0.01em">{tr("Security")}</h1>
                    <span class="t2">{tr("What is closed to this memory, and the sessions that lost it")}</span>
                </div>
                <div style="display: flex; flex-direction: column; gap: 2px; padding: 16px 0 12px">
                    <h2 class="t3 mono" style="margin: 0; font-size: 12px; line-height: 20px; font-weight: 400">{tr("[ CLOSED SESSIONS ]")}</h2>
                    <span class="t2" style="font-size: 12px">{tr("A closed session cannot read this memory, and its work is not recorded. New sessions work as usual. It is often an accident: an agent looked through many folders at once")}</span>
                </div>
                {move || match page.load.get() {
                    None => view! { <span class="t3" role="status" style="padding: 12px 0; border-top: 1px solid #232428">{tr("Reading")}"…"</span> }.into_any(),
                    Some(Err(failure)) => view! { <div style="padding-bottom: 12px"><Failed failure=failure/></div> }.into_any(),
                    Some(Ok(())) => view! { <Closed page=page/> }.into_any(),
                }}
            </section>
            <Show when=move || matches!(page.load.get(), Some(Ok(())))>
                <Rules info=page.info/>
            </Show>
        </div>
    }
}

/// The closed sessions: those with a reason first, and the ones an older
/// version closed without one under a line of their own, folded while there is
/// something newer to look at.
#[component]
fn Closed(page: Page) -> impl IntoView {
    let rows = page.rows;
    let known = Memo::new(move |_| {
        rows.with(|rows| {
            rows.iter()
                .filter(|r| r.known())
                .cloned()
                .collect::<Vec<_>>()
        })
    });
    let unknown = Memo::new(move |_| {
        rows.with(|rows| {
            rows.iter()
                .filter(|r| !r.known())
                .cloned()
                .collect::<Vec<_>>()
        })
    });
    let chosen = RwSignal::new(None::<bool>);
    let unfolded = Memo::new(move |_| {
        chosen
            .get()
            .unwrap_or_else(|| known.with(|rows| rows.is_empty()))
    });
    let unlisted = Memo::new(move |_| {
        page.info
            .with(|i| i.count.saturating_sub(i.sessions.len() as u64))
    });
    let left =
        move || unknown.with(|rows| rows.iter().filter(|r| r.opened.is_none()).count() as u64);

    view! {
        <Show when=move || rows.with(Vec::is_empty)>
            <div style="display: flex; align-items: baseline; gap: 12px; padding: 12px 0; border-top: 1px solid #232428">
                <span style=format!("width: 8px; height: 8px; border-radius: 2px; flex: none; background: {GREEN}") aria-hidden="true"></span>
                <span style="display: flex; flex-direction: column; gap: 2px; min-width: 0">
                    <span style="font-weight: 500">{tr("No session is closed")}</span>
                    <span class="t2">
                        {move || if page.info.with(|i| i.deny_paths.is_empty() && i.deny_remotes.is_empty()) {
                            tr("Nothing is closed to this memory, so no session can lose it")
                        } else {
                            tr("One that touches a folder or repository from the list below will show here")
                        }}
                    </span>
                </span>
            </div>
        </Show>
        <Group page=page rows=known/>
        <Show when=move || unknown.with(|rows| !rows.is_empty())>
            <div aria-hidden="true" style="border-top: 1px solid #232428"></div>
            <button
                type="button"
                class="row"
                aria-expanded=move || unfolded.get().to_string()
                on:click=move |_| chosen.set(Some(!unfolded.get_untracked()))
                style="display: flex; align-items: center; gap: 16px; padding: 12px; margin: 0 -12px; border-radius: 10px; text-align: start"
            >
                <span style="flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px">
                    <span style="font-weight: 500">{move || match left() {
                        0 => tr("Closed without a saved reason").to_string(),
                        n => format!("{} · {n}", tr("Closed without a saved reason")),
                    }}</span>
                    <span class="t2" style="font-size: 12px">{tr("An older version of Quipu closed them and did not keep the reason: a closed folder or repository, or a check that ran out of time")}</span>
                </span>
                <span class="t2" style="flex: none; display: flex; align-items: center; gap: 8px; font-size: 12px">
                    {move || if unfolded.get() { tr("Hide") } else { tr("Show") }}
                    <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true" style=move || if unfolded.get() { "transform: rotate(180deg)" } else { "" }>
                        <path d="M2 4l3 3 3-3" stroke="#85868C" fill="none" stroke-width="1.4"/>
                    </svg>
                </span>
            </button>
            <Show when=move || unfolded.get()>
                <Group page=page rows=unknown/>
            </Show>
        </Show>
        <Show when=move || { unlisted.get() > 0 }>
            <span class="t3" style="padding: 12px 0; border-top: 1px solid #232428; font-size: 12px">
                {move || tn(
                    "{n} older session is closed too. It shows here once others are opened|{n} older sessions are closed too. They show here as others are opened",
                    unlisted.get(),
                )}
            </span>
        </Show>
    }
}

#[component]
fn Group(page: Page, rows: Memo<Vec<Row>>) -> impl IntoView {
    let all = RwSignal::new(false);
    let shown = move || {
        let mut list = rows.get();
        if !all.get() {
            list.truncate(FIRST);
        }
        list
    };
    let more = move || !all.get() && rows.with(Vec::len) > FIRST;
    view! {
        <For
            each=shown
            key=|r| (r.session.id.clone(), r.session.why.clone(), r.session.closed_at.clone())
            let:row
        >
            <ClosedRow page=page session=row.session/>
        </For>
        <Show when=more>
            <div style="padding: 4px 0 12px">
                <button type="button" class="btn" on:click=move |_| all.set(true)>
                    {tr("Show more")}" · "{move || rows.with(Vec::len).saturating_sub(FIRST)}
                </button>
            </div>
        </Show>
    }
}

/// What kind of thing a rule closes, and the rule without its key.
enum Rule {
    Folder(String),
    Repository(String),
    Other(String),
}

fn rule(text: &str) -> Rule {
    match text.split_once(" = ") {
        Some(("deny_paths", path)) => Rule::Folder(path.to_string()),
        Some(("deny_remotes", pattern)) => Rule::Repository(pattern.to_string()),
        _ => Rule::Other(text.to_string()),
    }
}

/// One session. The button opens a panel under it that says what opening
/// means; only the button in there opens the session.
#[component]
fn ClosedRow(page: Page, session: ClosedSession) -> impl IntoView {
    let shared = ctx();
    let asking = RwSignal::new(false);
    let busy = RwSignal::new(false);
    let failed = RwSignal::new(None::<String>);
    let trigger = NodeRef::<leptos::html::Button>::new();
    let result = NodeRef::<leptos::html::Span>::new();
    let id = StoredValue::new(session.id.clone());
    let opened = Memo::new(move |_| {
        page.rows.with(|rows| {
            id.with_value(|id| {
                rows.iter()
                    .find(|r| r.session.id == *id)
                    .and_then(|r| r.opened)
            })
        })
    });
    // The button that had the focus is gone once the session is open: the
    // line that says so takes it.
    let done_here = RwSignal::new(false);
    Effect::new(move |_| {
        if done_here.get()
            && let Some(line) = result.get()
        {
            let _ = line.focus();
        }
    });
    let close = move || {
        asking.set(false);
        failed.set(None);
        if let Some(button) = trigger.get_untracked() {
            let _ = button.focus();
        }
    };
    let open = move |_| {
        if busy.get_untracked() {
            return;
        }
        let id = id.get_value();
        busy.set(true);
        failed.set(None);
        leptos::task::spawn_local(async move {
            let done = match api::get::<api::StoreInfo>("/api/store").await {
                Ok(info) => {
                    let body = json!({ "token": info.token, "id": id });
                    api::post_json::<Value>("/api/sessions/reopen", &body).await
                }
                Err(failure) => Err(failure),
            };
            if done.is_ok() {
                page.opened_here(&id);
            }
            // The row is gone: its group was folded, or the page was left.
            if busy.try_set(false).is_some() {
                return;
            }
            match done {
                Ok(_) => {
                    asking.set(false);
                    done_here.set(true);
                }
                Err(failure) => {
                    failed.set(Some(failure.sentence()));
                    // It may be open already.
                    page.ask();
                }
            }
        });
    };

    let rule = session.rule.as_deref().map(rule);
    let why = session.why.clone();
    let (mark, color, label) = match (why.as_str(), &rule) {
        ("refused", Some(Rule::Folder(_))) => ("×", RED, tr("Touched a closed folder")),
        ("refused", Some(Rule::Repository(_))) => ("×", RED, tr("Touched a closed repository")),
        ("refused", _) => ("×", RED, tr("Touched something closed")),
        ("checking", _) => ("○", AMBER, tr("Being checked")),
        ("unfinished", _) => ("!", ORANGE, tr("Could not be checked")),
        _ => ("?", GREY, tr("Reason not known")),
    };
    let recorded = match &rule {
        Some(Rule::Folder(_)) => tr(
            "What it does from now on is recorded, including what it remembers from the closed folder",
        ),
        Some(Rule::Repository(_)) => tr(
            "What it does from now on is recorded, including what it remembers from the closed repository",
        ),
        _ => tr(
            "What it does from now on is recorded, including what it may remember from a closed folder or repository",
        ),
    };
    let detail = match why.as_str() {
        "checking" => Some(tr("It opens by itself if it touched nothing closed")),
        "unfinished" => Some(tr(
            "The check of one of its commands did not finish, so it stays closed until you open it",
        )),
        _ => None,
    };
    let checking = why == "checking";
    let place = rule.map(|r| match r {
        Rule::Folder(text) | Rule::Repository(text) | Rule::Other(text) => text,
    });
    // How long ago, and the time itself; a long time ago is only a date.
    let when = session.closed_at.as_deref().map(|at| {
        let (ago, time) = (fmt::ago(at), fmt::date_time(at));
        let text = if ago == fmt::date(at) {
            time
        } else {
            format!("{ago} · {time}")
        };
        // Broken only between the two, not inside a date.
        text.replace(' ', "\u{a0}").replace("\u{a0}·\u{a0}", " · ")
    });
    let project = session
        .project
        .filter(|p| !p.is_empty())
        .map(|p| fmt::project(&p));
    let named = session.title.filter(|t| !t.trim().is_empty());
    let has_name = named.is_some();
    let name = named.clone().unwrap_or_else(|| session.id.clone());
    let button_name = tf("Open again: {name}", &[("name", name)]);

    view! {
        <div
            style="display: grid; grid-template-columns: 12px minmax(0, 1fr); gap: 0 12px; padding: 12px 0; border-top: 1px solid #232428"
            on:keydown=move |ev| {
                if ev.key() == "Escape" && asking.get_untracked() && !busy.get_untracked() {
                    ev.stop_propagation();
                    close();
                }
            }
        >
            <span class="mono" aria-hidden="true" style=move || format!("text-align: center; color: {}", if opened.get().is_some() { GREEN } else { color })>
                {move || if opened.get().is_some() { "●" } else { mark }}
            </span>
            <div style="min-width: 0; display: flex; flex-direction: column">
                <div style="display: flex; flex-wrap: wrap; align-items: center; gap: 10px 16px">
                    <div style="flex: 1 1 260px; min-width: 0; display: flex; flex-direction: column; gap: 4px">
                        {match named {
                            Some(title) => view! {
                                <button type="button" class="nm" title=tr("Show what is recorded of it") on:click=move |_| shared.session.set(Some(id.get_value())) style="align-self: flex-start; max-width: 100%; text-align: start; font-weight: 500">
                                    <span dir="auto" style="min-width: 0; overflow-wrap: anywhere">{title}</span>
                                </button>
                            }.into_any(),
                            None => view! { <bdi class="mono" dir="ltr" style="align-self: flex-start; max-width: 100%; font-size: 12px; overflow-wrap: anywhere">{session.id.clone()}</bdi> }.into_any(),
                        }}
                        <span class="t2">
                            <span style=move || format!("color: {}", if opened.get().is_some() { "#9A9BA1" } else { color })>
                                {move || if checking && opened.get().is_some() { tr("The check is done") } else { label }}
                            </span>
                            {when.map(|when| format!(" · {when}"))}
                        </span>
                        {place.map(|place| view! { <bdi class="mono t2" dir="ltr" style=CHIP>{place}</bdi> })}
                        {move || detail.filter(|_| opened.get().is_none()).map(|detail| view! { <span class="t2" style="font-size: 12px">{detail}</span> })}
                        {has_name.then(|| view! {
                            <span class="t3" style="font-size: 12px; overflow-wrap: anywhere">
                                {project.map(|p| view! { <bdi>{p}</bdi>" · " })}
                                <bdi class="mono" dir="ltr">{session.id.clone()}</bdi>
                            </span>
                        })}
                    </div>
                    <Show when=move || !checking && opened.get().is_none()>
                        <button
                            type="button"
                            class="btn"
                            node_ref=trigger
                            aria-label={
                                let name = button_name.clone();
                                move || (!asking.get()).then(|| name.clone())
                            }
                            aria-expanded=move || asking.get().to_string()
                            disabled=move || busy.get()
                            on:click=move |_| if asking.get_untracked() { close() } else { asking.set(true) }
                        >
                            {move || if asking.get() { tr("Cancel") } else { tr("Open again") }}
                        </button>
                    </Show>
                </div>
                <Show when=move || opened.get().is_some()>
                    <span node_ref=result role="status" tabindex="-1" style="margin-top: 10px; padding: 10px 14px; border-radius: 10px; background: #0E0F11; outline: 0">
                        {move || if opened.get() == Some(Opened::Here) {
                            tr("Opened. It reads this memory again, and its work is recorded from now on. What it did while closed was not added")
                        } else {
                            tr("Open again. It reads this memory, and its work is recorded")
                        }}
                    </span>
                </Show>
                <Show when=move || asking.get() && opened.get().is_none()>
                    <div role="group" aria-label=tr("Open this session again?") style="display: flex; flex-direction: column; gap: 10px; margin-top: 12px; padding: 14px; border-radius: 10px; background: #0E0F11">
                        <span>{tr("Open this session again?")}</span>
                        <span style="display: flex; flex-direction: column; gap: 4px">
                            {[tr("It can read this memory again"), recorded, tr("What it did while closed is not added")]
                                .into_iter()
                                .map(|line| view! {
                                    <span class="t2" style="display: grid; grid-template-columns: 16px minmax(0, 1fr); font-size: 12px">
                                        <span class="t3 mono" aria-hidden="true">"●"</span>
                                        <span>{line}</span>
                                    </span>
                                })
                                .collect_view()}
                        </span>
                        {move || failed.get().map(|why| view! { <span role="alert" style=format!("font-size: 12px; color: {RED}")>{why}</span> })}
                        <div style="display: flex; flex-wrap: wrap; gap: 8px">
                            // Not `disabled`, which would drop the focus from it.
                            <button type="button" class="btn" aria-disabled=move || busy.get().to_string() on:click=open style=move || format!("background: #F2F2F3; color: #0E0F11{}", if busy.get() { "; opacity: .5; cursor: default" } else { "" })>
                                {move || if busy.get() { tr("Opening…") } else { tr("Open again") }}
                            </button>
                            <button type="button" class="btn" disabled=move || busy.get() on:click=move |_| close()>{tr("Cancel")}</button>
                        </div>
                    </div>
                </Show>
            </div>
        </div>
    }
}

/// What the space refuses, as its config has it.
#[component]
fn Rules(info: RwSignal<ClosedSessions>) -> impl IntoView {
    let shared = ctx();
    let paths = Memo::new(move |_| info.with(|i| i.deny_paths.clone()));
    let remotes = Memo::new(move |_| info.with(|i| i.deny_remotes.clone()));
    // Only names the file to edit; without it the sentence is enough.
    let about = LocalResource::new(|| async { api::get::<api::About>("/api/about").await });
    let config = move || {
        about.get().and_then(Result::ok).map(|about| {
            let slash = if about.data_dir.contains('\\') {
                '\\'
            } else {
                '/'
            };
            format!("{}{slash}config", about.data_dir)
        })
    };
    view! {
        <section class="card" style="padding: 0 20px 20px; display: flex; flex-direction: column; gap: 20px">
            <div style="display: flex; flex-direction: column; gap: 2px; padding-top: 16px">
                <h2 class="t3 mono" style="margin: 0; font-size: 12px; line-height: 20px; font-weight: 400">{tr("[ WHAT IS CLOSED ]")}</h2>
                <span class="t2" style="font-size: 12px">{tr("Nothing from these folders and repositories gets into this memory. A session that touches one is closed")}</span>
            </div>
            <div style="display: flex; flex-direction: column; gap: 8px">
                <h3 style="margin: 0; font-size: 13px; line-height: 20px; font-weight: 500">{tr("Folders")}</h3>
                <RuleList rules=paths none="No folder is closed"/>
                <span class="t3" style="font-size: 12px; overflow-wrap: anywhere">
                    {tr("Folders are changed only by hand, in the deny_paths lines of this space’s config file")}
                    {move || config().map(|path| view! { <bdi class="mono t2" dir="ltr" style="display: block; width: fit-content; max-width: 100%">{path}</bdi> })}
                </span>
            </div>
            <div style="display: flex; flex-direction: column; gap: 8px">
                <div style="display: flex; flex-wrap: wrap; align-items: baseline; justify-content: space-between; gap: 0 12px">
                    <h3 style="margin: 0; font-size: 13px; line-height: 20px; font-weight: 500">{tr("Repositories")}</h3>
                    <button type="button" class="t2" on:click=move |_| shared.go(Screen::Settings) style="font-size: 12px">{tr("Change in Settings →")}</button>
                </div>
                <RuleList rules=remotes none="No repository is closed"/>
            </div>
        </section>
    }
}

#[component]
fn RuleList(rules: Memo<Vec<String>>, none: &'static str) -> impl IntoView {
    view! {
        <Show
            when=move || rules.with(|r| !r.is_empty())
            fallback=move || view! { <span class="t2" style="padding: 10px 14px; border-radius: 10px; background: #0E0F11">{tr(none)}</span> }
        >
            <ul style=format!("{RULE_LIST}; margin: 0; padding: 0; list-style: none")>
                {move || rules.get().into_iter().enumerate().map(|(at, rule)| view! {
                    <li style=format!("display: flex; align-items: flex-start; gap: 10px; padding: 10px 14px;{}", if at > 0 { " border-top: 1px solid #1E1F23" } else { "" })>
                        <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="#85868C" stroke-width="1.8" stroke-linecap="round" aria-hidden="true" style="flex: none; margin-top: 3px">
                            <circle cx="12" cy="12" r="9"/>
                            <path d="M5.6 5.6l12.8 12.8"/>
                        </svg>
                        <bdi class="mono" dir="ltr" style="min-width: 0; font-size: 12px; overflow-wrap: anywhere">{rule}</bdi>
                    </li>
                }).collect_view()}
            </ul>
        </Show>
    }
}
