//! Security: the sessions that lost this memory because they touched a closed
//! folder or repository, each with a button that gives the memory back, and
//! below them what is closed. Folders and repositories are only shown here:
//! repositories are changed in Settings, folders in the space's config file.
//! Under both is the bot that opens a session from the phone (`telegram.rs`).

use std::time::Duration;

use leptos::prelude::*;
use serde_json::{Value, json};

use super::telegram::Telegram;
use crate::api::{self, ClosedSession, ClosedSessions, Failure};
use crate::app::{Screen, ctx};
use crate::fmt;
use crate::i18n::{tf, tn, tr};

/// How often the list is asked for again while a session is being checked,
/// or while the last answer was a failure.
const EVERY_MS: u64 = 5_000;
/// Of those, how many pass between two questions while no check is running.
const SLOWER: u32 = 6;
/// Rows of one group shown before "Show more".
const FIRST: usize = 8;
/// A longer path is cut in the middle until it is asked for.
const LONG_PLACE: usize = 40;
/// Squares drawn for the sessions the answer only counts.
const MAX_UNLISTED: u64 = 200;

pub(super) const RED: &str = "#FF6B6B";
pub(super) const ORANGE: &str = "#FF8A3D";
pub(super) const GREY: &str = "#85868C";
pub(super) const GREEN: &str = "#3DDC6E";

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

    /// A program's own session, whatever closed it: there is nothing to
    /// decide about it.
    fn program(&self) -> bool {
        self.session.automatic && self.session.why != "checking"
    }

    /// A row is drawn anew only when what it says changes.
    fn key(&self) -> (String, String, Option<String>) {
        (
            self.session.id.clone(),
            self.session.why.clone(),
            self.session.closed_at.clone(),
        )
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
    /// The row under the pointer: its square in the summary stands out.
    over: RwSignal<Option<String>>,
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

/// What a session is closed for, as the summary groups them.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Reason {
    Checking,
    Refused,
    Unfinished,
    Unknown,
}

const REASONS: [Reason; 4] = [
    Reason::Checking,
    Reason::Refused,
    Reason::Unfinished,
    Reason::Unknown,
];

pub(super) const CHECK_MARK: &str = "M5 12.5l4.5 4.5L19 7";
pub(super) const ALERT_MARK: &str = "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM12 7.5v5.5M12 16.4v.1";
pub(super) const WARN_MARK: &str = "M12 4L2.8 20h18.4zM12 10v4.5M12 17.4v.1";
const MORE_MARK: &str = "M5 5h14v14H5z";

impl Reason {
    fn of(session: &ClosedSession) -> Reason {
        match session.why.as_str() {
            "checking" => Reason::Checking,
            "refused" => Reason::Refused,
            "unfinished" => Reason::Unfinished,
            _ => Reason::Unknown,
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Reason::Checking => "M12 3a9 9 0 1 0 9 9",
            Reason::Refused => "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM5.7 5.7l12.6 12.6",
            Reason::Unfinished => WARN_MARK,
            Reason::Unknown => {
                "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM9.4 9.4a2.7 2.7 0 1 1 3.9 2.4c-.9.5-1.3 1-1.3 1.9M12 16.8v.1"
            }
        }
    }

    fn color(self) -> &'static str {
        match self {
            Reason::Checking => "#9A9BA1",
            Reason::Refused => ORANGE,
            Reason::Unfinished => "#C9CACE",
            Reason::Unknown => GREY,
        }
    }

    /// The look of its squares in the summary.
    fn square(self) -> &'static str {
        match self {
            Reason::Checking => "box-shadow: inset 0 0 0 1px #C9CACE",
            Reason::Refused => "background: #FF8A3D",
            Reason::Unfinished => "background: #C9CACE",
            Reason::Unknown => "background: #3A3B41",
        }
    }

    /// The words after its number in the summary.
    fn words(self, n: u64) -> String {
        match self {
            Reason::Checking => tn("being checked|being checked", n),
            Reason::Refused => tn("touched something closed|touched something closed", n),
            Reason::Unfinished => tn("not checked|not checked", n),
            Reason::Unknown => tn("reason unknown|reason unknown", n),
        }
    }
}

pub(super) fn mark(path: &'static str, size: u32, color: &'static str) -> impl IntoView {
    view! {
        <svg width=size height=size viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" style=format!("flex: none; color: {color}")>
            <path d=path/>
        </svg>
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
        over: RwSignal::new(None),
    };
    let heading = NodeRef::<leptos::html::H1>::new();
    page.ask();
    let ticks = StoredValue::new(0_u32);
    let poll = set_interval_with_handle(
        move || {
            ticks.update_value(|t| *t = t.wrapping_add(1));
            let loaded = page.load.with_untracked(|l| matches!(l, Some(Ok(()))));
            if page.waiting() || (loaded && ticks.get_value() % SLOWER == 0) {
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

    let answered = Memo::new(move |before: Option<&bool>| {
        before == Some(&true) || page.load.with(Option::is_some)
    });

    view! {
        <div class="sx">
            <section class="card sx-card" aria-busy=move || page.load.with(Option::is_none).to_string()>
                <div class="sx-hd">
                    <h1 node_ref=heading tabindex="-1" style="outline: 0; margin: 0; font-size: 18px; line-height: 26px; font-weight: 600; letter-spacing: -0.01em">{tr("Security")}</h1>
                    <p class="t2" style="margin: 0; max-width: 72ch; text-wrap: pretty">{tr("A closed session does not read the memory and is not recorded. A new session works as usual")}</p>
                </div>
                {move || match page.load.get() {
                    None => view! { <Skeleton/> }.into_any(),
                    Some(Err(failure)) => view! { <NotLoaded page=page failure=failure heading=heading/> }.into_any(),
                    Some(Ok(())) => view! { <Closed page=page/> }.into_any(),
                }}
            </section>
            <Show when=move || matches!(page.load.get(), Some(Ok(())))>
                <Rules info=page.info/>
            </Show>
            // Its own requests and failures. It waits for the first answer only
            // to not be pushed down by the blocks above it.
            <Show when=move || answered.get()>
                <Telegram decided=move |()| page.ask()/>
            </Show>
        </div>
    }
}

/// Three rows in outline, while the first answer is on its way.
#[component]
fn Skeleton() -> impl IntoView {
    view! {
        <p role="status" class="sx-unseen">{tr("Loading")}</p>
        <ul class="sx-list" aria-hidden="true">
            {["72%", "58%", "66%"].map(|width| view! {
                <li class="sx-row">
                    <span class="sx-what" style="gap: 10px">
                        <span class="sx-sk" style=format!("width: {width}")></span>
                        <span class="sx-sk" style="width: 40%"></span>
                    </span>
                    <span class="sx-what" style="gap: 10px">
                        <span class="sx-sk" style="width: 50%"></span>
                        <span class="sx-sk" style="width: 70%"></span>
                    </span>
                    <span class="sx-sk" style="width: 112px; height: 32px; border-radius: 8px"></span>
                </li>
            })
            .collect_view()}
        </ul>
    }
}

#[component]
fn NotLoaded(page: Page, failure: Failure, heading: NodeRef<leptos::html::H1>) -> impl IntoView {
    let stopped = failure == Failure::NotAnswering;
    let why = if stopped {
        tr("Quipu did not answer. Closed sessions stay closed").to_string()
    } else {
        failure.sentence()
    };
    let space = move || {
        page.status.with(|s| match s {
            Some(Ok(s)) => s.space.clone(),
            _ => "NAME".to_string(),
        })
    };
    view! {
        <div class="sx-empty" role="alert">
            <span style="padding-top: 2px">{mark(ALERT_MARK, 16, RED)}</span>
            <div>
                <h2>{tr("The page did not load")}</h2>
                <span class="t2">{why}</span>
                {stopped.then(|| view! {
                    <span class="t3" style="font-size: 12px">
                        {tr("The window closes itself after 30 minutes without use. Capture and search keep working without it. Start it again with ")}
                        <code dir="ltr">"quipu ui --space " {space}</code>
                    </span>
                })}
                <span style="padding-top: 8px">
                    <button type="button" class="btn" on:click=move |_| {
                        if let Some(heading) = heading.get_untracked() {
                            let _ = heading.focus();
                        }
                        page.load.set(None);
                        page.ask();
                    }>{tr("Try again")}</button>
                </span>
            </div>
        </div>
    }
}

/// The closed sessions: their number and what they are closed for, the ones
/// with a reason, and the ones an older version closed without one under a
/// line of their own.
#[component]
fn Closed(page: Page) -> impl IntoView {
    let rows = page.rows;
    let fresh = Memo::new(move |_| {
        rows.with(|rows| {
            rows.iter()
                .filter(|r| r.known() && !r.program())
                .cloned()
                .collect::<Vec<_>>()
        })
    });
    let some = move |wanted: fn(&Row) -> bool| {
        Memo::new(move |_| {
            rows.with(|rows| {
                rows.iter()
                    .filter(|r| wanted(r))
                    .cloned()
                    .collect::<Vec<_>>()
            })
        })
    };
    let old = some(|r| !r.known() && !r.program());
    // Apart, so that a person's few are not lost among a program's many.
    let programs = some(Row::program);
    let alone = Memo::new(move |_| fresh.with(Vec::is_empty));
    let unlisted = Memo::new(move |_| page.info.with(unlisted));
    let all = RwSignal::new(false);
    let shown = move || {
        let mut list = fresh.get();
        if !all.get() {
            list.truncate(FIRST);
        }
        list
    };
    let bare = move || {
        page.info
            .with(|i| i.deny_paths.is_empty() && i.deny_remotes.is_empty())
    };

    view! {
        <Show
            when=move || rows.with(|rows| !rows.is_empty())
            fallback=move || view! {
                <div class="sx-empty">
                    <span style="padding-top: 2px">{mark(CHECK_MARK, 16, GREEN)}</span>
                    <div>
                        <h2>{tr("No closed sessions")}</h2>
                        <span class="t2">
                            {move || if bare() {
                                tr("Nothing is closed off from the memory, so there is nothing to touch by accident")
                            } else {
                                tr("If a session touches something closed, it appears here with the reason")
                            }}
                        </span>
                    </div>
                </div>
            }
        >
            <Summary page=page unlisted=unlisted/>
            <ul class="sx-list" aria-label=tr("Closed sessions")>
                <For each=shown key=Row::key let:row>
                    <ClosedRow page=page session=row.session/>
                </For>
            </ul>
            <Show when=move || !all.get() && fresh.with(|rows| rows.len() > FIRST)>
                <div class="sx-rest">
                    <button type="button" class="btn" on:click=move |_| all.set(true)>
                        {tr("Show more")}" · "{move || fresh.with(Vec::len).saturating_sub(FIRST)}
                    </button>
                </div>
            </Show>
            <Folded page=page rows=old alone=alone
                line="{n} session closed by an older version|{n} sessions closed by an older version"
                note="Reason unknown"/>
            <Folded page=page rows=programs alone=alone
                line="{n} session started by a program|{n} sessions started by programs"
                note="Nobody asked anything in them, so they can stay closed"/>
            <Show when=move || { unlisted.get() > 0 }>
                <p class="sx-rest">
                    {move || tn(
                        "The {shown} newest are shown. {n} more is older|The {shown} newest are shown. {n} more are older",
                        unlisted.get(),
                    )
                    .replace("{shown}", &page.info.with(|i| i.sessions.len()).to_string())}
                </p>
            </Show>
        </Show>
    }
}

/// Sessions there is little to say of, under one line. Folded, unless a few
/// of them are all there is.
#[component]
fn Folded(
    page: Page,
    rows: Memo<Vec<Row>>,
    /// No session with a reason is above.
    alone: Memo<bool>,
    line: &'static str,
    note: &'static str,
) -> impl IntoView {
    let left = move || rows.with(|rows| rows.iter().filter(|r| r.opened.is_none()).count() as u64);
    let chosen = RwSignal::new(None::<bool>);
    let unfolded = Memo::new(move |_| {
        chosen
            .get()
            .unwrap_or_else(|| alone.get() && rows.with(Vec::len) <= FIRST)
    });
    view! {
        <Show when=move || rows.with(|rows| !rows.is_empty())>
            <button
                type="button"
                class="sx-old"
                aria-expanded=move || unfolded.get().to_string()
                on:click=move |_| chosen.set(Some(!unfolded.get_untracked()))
            >
                {mark(Reason::Unknown.icon(), 16, GREY)}
                <span class="sx-oldt">
                    <span style="color: #C9CACE">{move || tn(line, left())}</span>
                    <span class="t3">{tr(note)}</span>
                </span>
                <span>{move || if unfolded.get() { tr("Hide") } else { tr("Show") }}</span>
                <span class="sx-chev" style=move || if unfolded.get() { "transform: rotate(180deg)" } else { "" }>
                    {mark("M6 9l6 6 6-6", 14, "currentColor")}
                </span>
            </button>
            <Show when=move || unfolded.get()>
                <ul class="sx-list">
                    <For each=move || rows.get() key=Row::key let:row>
                        <ClosedRow page=page session=row.session/>
                    </For>
                </ul>
            </Show>
        </Show>
    }
}

/// Closed sessions the answer only counts: it names the newest ones.
fn unlisted(info: &ClosedSessions) -> u64 {
    info.count.saturating_sub(info.sessions.len() as u64)
}

/// How many sessions are closed, a square for each, and the reasons. Those
/// the answer does not name have a reason nobody here knows, so they are
/// counted apart.
#[component]
fn Summary(page: Page, unlisted: Memo<u64>) -> impl IntoView {
    let count = Memo::new(move |_| page.info.with(|i| i.count));
    let legend = move || {
        let mut out = page.rows.with(|rows| {
            REASONS
                .into_iter()
                .filter_map(|reason| {
                    let n = rows
                        .iter()
                        .filter(|r| r.opened.is_none() && Reason::of(&r.session) == reason)
                        .count() as u64;
                    (n > 0).then(|| (reason.icon(), reason.color(), n, reason.words(n)))
                })
                .collect::<Vec<_>>()
        });
        if unlisted.get() > 0 {
            out.push((
                MORE_MARK,
                GREY,
                unlisted.get(),
                tn("older, not shown|older, not shown", unlisted.get()),
            ));
        }
        out.into_iter()
            .map(|(icon, color, n, words)| {
                view! {
                    <span class="sx-lg">
                        {mark(icon, 14, color)}
                        <span class="sx-ln">{fmt::count(n)}</span>
                        {words}
                    </span>
                }
            })
            .collect_view()
    };
    let squares = move || {
        let mut out = Vec::new();
        page.rows.with(|rows| {
            for reason in REASONS {
                let group = rows.iter().filter(|r| Reason::of(&r.session) == reason);
                for (at, row) in group.enumerate() {
                    let look = if row.opened.is_some() {
                        "background: #3DDC6E"
                    } else {
                        reason.square()
                    };
                    let gap = if at == 0 && !out.is_empty() {
                        "; margin-inline-start: 8px"
                    } else {
                        ""
                    };
                    let id = row.session.id.clone();
                    let over =
                        move || page.over.with(|o| o.as_ref() == Some(&id));
                    out.push(
                        view! { <span class="sx-sq" class:sx-on=over style=format!("{look}{gap}")></span> }
                            .into_any(),
                    );
                }
            }
        });
        for at in 0..unlisted.get().min(MAX_UNLISTED) {
            let gap = if at == 0 {
                "; margin-inline-start: 8px"
            } else {
                ""
            };
            out.push(
                view! { <span class="sx-sq" style=format!("box-shadow: inset 0 0 0 1px #3A3B41{gap}")></span> }
                    .into_any(),
            );
        }
        out
    };
    view! {
        <div class="sx-sum">
            <div class="sx-sumt">
                <span class="sx-big">{move || fmt::count(count.get())}</span>
                <h2 class="t2" style="font-weight: 400">{move || tn("closed session|closed sessions", count.get())}</h2>
                <span class="sx-leg">{legend}</span>
            </div>
            <div class="sx-strip" aria-hidden="true">{squares}</div>
        </div>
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

/// A path or a pattern. A long one keeps its last part in sight, with a
/// button that shows all of it.
#[component]
fn Place(text: String) -> impl IntoView {
    let long = text.chars().count() > LONG_PLACE;
    let end = text.trim_end_matches(['*', '/', '\\']).len();
    let at = text[..end]
        .rfind(['/', '\\'])
        .filter(|_| long)
        .unwrap_or(text.len());
    let (head, tail) = (text[..at].to_string(), text[at..].to_string());
    let whole = RwSignal::new(!long);
    view! {
        <span class="sx-rule" class:sx-full=move || whole.get()>
            <bdi dir="ltr" class="sx-path" title=text>
                <span class="sx-head">{head}</span>
                <span class="sx-tail">{tail}</span>
            </bdi>
            {long.then(|| view! {
                <button type="button" class="sx-link" aria-expanded=move || whole.get().to_string() on:click=move |_| whole.update(|w| *w = !*w)>
                    {move || if whole.get() { tr("Shorten") } else { tr("Show all") }}
                </button>
            })}
        </span>
    }
}

/// `closed today at 13:24`, `closed yesterday at 18:07`, `closed on 21 Nov`,
/// in the viewer's zone.
fn closed_when(iso: &str) -> String {
    match fmt::day_of(iso) {
        _ if fmt::millis(iso).is_none() => String::new(),
        fmt::Day::Today => tf("closed today at {time}", &[("time", fmt::clock(iso))]),
        fmt::Day::Yesterday => tf("closed yesterday at {time}", &[("time", fmt::clock(iso))]),
        fmt::Day::Other => tf(
            "closed on {date}",
            &[("date", fmt::date(iso).replace(' ', "\u{a0}"))],
        ),
    }
}

/// The start of an id, as the messages of the bot have it.
fn short(id: &str) -> &str {
    match id.split_once('-') {
        Some((first, _)) if id.len() == 36 => first,
        _ => id,
    }
}

/// What a session is told by: the name its agent shows, what the memory has
/// of it, the first prompt, and only then its number.
fn told_by(session: &ClosedSession) -> String {
    [&session.name, &session.title, &session.prompt]
        .into_iter()
        .flatten()
        .find(|t| !t.trim().is_empty())
        .cloned()
        .unwrap_or_else(|| {
            if session.automatic {
                tr("Started by a program").to_string()
            } else {
                tf("Session {id}", &[("id", short(&session.id).to_string())])
            }
        })
}

/// One session. The button gives way to a panel that says what opening
/// means; only the button in there opens the session.
#[component]
fn ClosedRow(page: Page, session: ClosedSession) -> impl IntoView {
    let shared = ctx();
    let asking = RwSignal::new(false);
    let busy = RwSignal::new(false);
    let failed = RwSignal::new(None::<String>);
    let trigger = NodeRef::<leptos::html::Button>::new();
    let panel = NodeRef::<leptos::html::Div>::new();
    let told = NodeRef::<leptos::html::Div>::new();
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

    // The focus goes to a thing that is only drawn after this event.
    let to_trigger = move || {
        set_timeout(
            move || {
                if let Some(Some(button)) = trigger.try_get_untracked() {
                    let _ = button.focus();
                }
            },
            Duration::ZERO,
        );
    };
    let ask = move |_| {
        failed.set(None);
        asking.set(true);
        // The question itself, not its button: it is read out, and a held
        // Enter does not answer it.
        set_timeout(
            move || {
                if let Some(Some(panel)) = panel.try_get_untracked() {
                    let _ = panel.focus();
                }
            },
            Duration::ZERO,
        );
    };
    let close = move || {
        asking.set(false);
        to_trigger();
    };
    let open = move |_| {
        if busy.get_untracked() {
            return;
        }
        let id = id.get_value();
        busy.set(true);
        asking.set(false);
        // The panel goes; the reason stays and will say how it went.
        if let Some(told) = told.get_untracked() {
            let _ = told.focus();
        }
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
            if let Err(failure) = done {
                failed.set(Some(match failure {
                    Failure::NotAnswering => tr(
                        "Could not open it. Quipu did not answer, and the session is still closed",
                    )
                    .to_string(),
                    other => tf("Could not open it: {why}", &[("why", other.sentence())]),
                }));
                to_trigger();
                // It may be open already.
                page.ask();
            }
        });
    };

    let reason = Reason::of(&session);
    let rule = session.rule.as_deref().map(rule);
    let label = match (reason, &rule) {
        (Reason::Refused, Some(Rule::Folder(_))) => tr("Touched a closed folder"),
        (Reason::Refused, Some(Rule::Repository(_))) => tr("Touched a closed repository"),
        (Reason::Refused, _) => tr("Touched something closed"),
        (Reason::Checking, _) => tr("Still being checked"),
        (Reason::Unfinished, _) => tr("Could not be checked"),
        (Reason::Unknown, _) => tr("Reason unknown"),
    };
    let detail = match reason {
        Reason::Refused => None,
        Reason::Checking => Some(tr("It opens by itself if it touched nothing closed")),
        Reason::Unfinished => Some(tr(
            "The check of one of its commands did not finish, so it stays closed until you open it",
        )),
        Reason::Unknown => Some(tr("Closed by an older version")),
    };
    let meaning = match &rule {
        Some(Rule::Folder(_)) => tr(
            "The session will read the memory again, and its further work will be recorded, including what it remembers from the closed folder",
        ),
        Some(Rule::Repository(_)) => tr(
            "The session will read the memory again, and its further work will be recorded, including what it remembers from the closed repository",
        ),
        _ => tr(
            "The session will read the memory again, and its further work will be recorded, including anything it remembers from a closed place",
        ),
    };
    let place = StoredValue::new(rule.map(|r| match r {
        Rule::Folder(text) | Rule::Repository(text) | Rule::Other(text) => text,
    }));
    let said = move |how: Opened| match (how, reason) {
        (Opened::Here, _) => tr("What was done while it was closed will not reach the memory"),
        (Opened::Elsewhere, Reason::Checking) => tr("The check is done"),
        (Opened::Elsewhere, _) => tr("It reads the memory again, and its work is recorded"),
    };
    let label_color = if reason == Reason::Unknown {
        "color: #9A9BA1"
    } else {
        "color: #C9CACE"
    };

    let when = session.closed_at.as_deref().map(closed_when);
    let exact = session.closed_at.as_deref().map(fmt::date_time);
    let name = StoredValue::new(told_by(&session));
    let number = short(&session.id).to_string();
    // Its number is not said twice.
    let number = (!name.with_value(|n| n.contains(&number))).then_some(number);
    let agent = match session.agent.as_deref() {
        Some("claude") => Some("Claude Code"),
        Some("codex") => Some("Codex"),
        _ => None,
    };
    let folder = session.folder.clone().unwrap_or_default();
    let project = session
        .project
        .filter(|p| !p.is_empty())
        .map(|p| fmt::project(&p))
        .or_else(|| {
            let last = folder
                .trim_end_matches(['/', '\\'])
                .rsplit(['/', '\\'])
                .next();
            last.filter(|l| !l.is_empty()).map(str::to_string)
        });
    // The memory has something of it to show.
    let recorded = session.title.is_some_and(|t| !t.trim().is_empty());
    let can_open = move || opened.get().is_none() && !asking.get() && !busy.get();
    let enter = move |_| page.over.set(Some(id.get_value()));

    view! {
        <li class="sx-row" on:mouseenter=enter on:mouseleave=move |_| page.over.set(None)>
            <div class="sx-what">
                {if recorded {
                    view! {
                        <button type="button" class="nm sx-title" title=name.get_value() on:click=move |_| shared.session.set(Some(id.get_value()))>
                            <span dir="auto">{name.get_value()}</span>
                        </button>
                    }.into_any()
                } else {
                    view! { <span class="sx-title" title=name.get_value()><bdi>{name.get_value()}</bdi></span> }.into_any()
                }}
                <span class="sx-meta">
                    {agent.map(|a| view! { <bdi>{a}</bdi><span aria-hidden="true">"·"</span> })}
                    {project.map(|p| view! { <bdi title=folder>{p}</bdi><span aria-hidden="true">"·"</span> })}
                    {when.map(|when| view! { <span title=exact>{when}</span> })}
                    {number.map(|n| view! { <span aria-hidden="true">"·"</span><bdi class="mono" title=session.id.clone()>{n}</bdi> })}
                </span>
            </div>
            <div class="sx-why">
                <span class:sx-spin=move || reason == Reason::Checking && opened.get().is_none() style="display: flex; padding: 2px 0">
                    {move || if opened.get().is_some() { mark(CHECK_MARK, 16, GREEN) } else { mark(reason.icon(), 16, reason.color()) }}
                </span>
                <div class="sx-whyt" node_ref=told tabindex="-1" aria-live="polite">
                    {move || match opened.get() {
                        Some(how) => view! {
                            <span>{tr("Open again")}</span>
                            <span class="sx-note">{said(how)}</span>
                        }.into_any(),
                        None => view! {
                            <span style=label_color>{label}</span>
                            {place.get_value().map(|text| view! { <Place text=text/> })}
                            {detail.map(|detail| view! { <span class="sx-note">{detail}</span> })}
                        }.into_any(),
                    }}
                </div>
            </div>
            {(reason != Reason::Checking).then(|| view! {
                <div class="sx-act" hidden=move || !can_open() && !busy.get()>
                    <button
                        type="button"
                        class="btn"
                        node_ref=trigger
                        hidden=move || !can_open()
                        aria-label=move || {
                            let what = if failed.with(Option::is_some) { tr("Try again") } else { tr("Open session") };
                            format!("{what}: {}", name.get_value())
                        }
                        on:click=ask
                    >
                        {move || if failed.with(Option::is_some) { tr("Try again") } else { tr("Open session") }}
                    </button>
                    <Show when=move || busy.get()>
                        <span class="sx-busy" role="status"><span class="sx-ring" aria-hidden="true"></span>{tr("Opening…")}</span>
                    </Show>
                </div>
            })}
            <Show when=move || asking.get() && opened.get().is_none()>
                <div
                    class="sx-panel"
                    role="group"
                    aria-label=tr("Open session")
                    tabindex="-1"
                    node_ref=panel
                    on:keydown=move |ev| {
                        if ev.key() == "Escape" {
                            ev.stop_propagation();
                            close();
                        }
                    }
                >
                    <p class="sx-ptext">
                        <b>{tr("Open it?")}</b>" "{meaning}
                        <span class="sx-note" style="display: block">{tr("What was done while it was closed will not reach the memory")}</span>
                    </p>
                    <span class="sx-pbtns">
                        <button type="button" class="btn sx-main" on:click=open>{tr("Open")}</button>
                        <button type="button" class="btn" on:click=move |_| close()>{tr("Cancel")}</button>
                    </span>
                </div>
            </Show>
            {move || failed.get().filter(|_| opened.get().is_none()).map(|why| view! { <p class="sx-fail" role="alert">{why}</p> })}
        </li>
    }
}

/// What the space refuses, as its config has it.
#[component]
fn Rules(info: RwSignal<ClosedSessions>) -> impl IntoView {
    let shared = ctx();
    let paths = Memo::new(move |_| info.with(|i| i.deny_paths.clone()));
    let remotes = Memo::new(move |_| info.with(|i| i.deny_remotes.clone()));
    // Which file that is, for the one who asks.
    let named = RwSignal::new(false);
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
        <section class="card sx-card">
            <h2 class="sx-h2">{tr("Closed off from the memory")}</h2>
            <div class="sx-two">
                <div class="sx-col">
                    <div class="sx-chd">
                        <h3 class="t2">{tr("Folders")}</h3>
                        <button type="button" class="sx-where" aria-expanded=move || named.get().to_string() on:click=move |_| named.update(|n| *n = !*n)>
                            {tr("Edited in the settings file")}
                        </button>
                    </div>
                    {move || named.get().then(config).flatten().map(|path| view! {
                        <bdi dir="ltr" class="sx-file mono">{path}</bdi>
                    })}
                    <RuleList info=info rules=paths key="deny_paths" none="No folder is closed"/>
                </div>
                <div class="sx-col">
                    <div class="sx-chd">
                        <h3 class="t2">{tr("Repositories")}</h3>
                        <button type="button" class="sx-link" on:click=move |_| shared.go(Screen::Settings)>{tr("Change in Settings →")}</button>
                    </div>
                    <RuleList info=info rules=remotes key="deny_remotes" none="No repository is closed"/>
                </div>
            </div>
        </section>
    }
}

/// The rules of one kind, each with the number of sessions it closed.
#[component]
fn RuleList(
    info: RwSignal<ClosedSessions>,
    rules: Memo<Vec<String>>,
    key: &'static str,
    none: &'static str,
) -> impl IntoView {
    let count = move |rule: &str| {
        info.with(|i| {
            let mark = format!("{key} = {rule}");
            let n = i
                .sessions
                .iter()
                .filter(|s| s.rule.as_deref() == Some(mark.as_str()))
                .count() as u64;
            if n == 0 {
                None
            } else if unlisted(i) > 0 {
                Some(tf("{n} of those shown", &[("n", n.to_string())]))
            } else {
                Some(tn("{n} session|{n} sessions", n))
            }
        })
    };
    view! {
        <Show
            when=move || rules.with(|r| !r.is_empty())
            fallback=move || view! { <span class="t3">{tr(none)}</span> }
        >
            <ul>
                {move || rules.get().into_iter().map(|rule| {
                    let text = rule.clone();
                    view! {
                        <li class="sx-k">
                            <Place text=text/>
                            <span class="sx-kn">{move || count(&rule)}</span>
                        </li>
                    }
                }).collect_view()}
            </ul>
        </Show>
    }
}
