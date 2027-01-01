//! The steps of a space that holds no record yet. Each one opens the screen
//! that does it and says by itself when it is done.

use leptos::prelude::*;

use crate::api;
use crate::app::{Screen, ctx};
use crate::fmt;
use crate::i18n::{tf, tn, tr};
use crate::screens::bits::{command, square};

const GREEN: &str = "#3DDC6E";
const GREY: &str = "#5C5D63";
const ROW: &str = "display: flex; align-items: center; gap: 12px; padding: 14px 20px; border-bottom: 1px solid #232428";

/// What the steps are judged by, and nothing else of the status: they are
/// drawn again only when one of these changes.
#[derive(Debug, Clone, Default, PartialEq)]
struct Now {
    space: String,
    /// Why the model's step is done, or what is in its way.
    model: (bool, String),
    /// So for the store's.
    store: (bool, &'static str),
    old_sessions: u64,
}

impl Now {
    fn of(s: &api::Status) -> Self {
        let model = if s.modelless() {
            (true, tr("This space records without a model").to_string())
        } else if let Some(m) = s.models.iter().find(|m| m.usable()) {
            (true, tf("Connected: {model}", &[("model", m.name.clone())]))
        } else if s.models.is_empty() {
            (false, tr("It turns captured sessions into records. You can do this later, capture works without it").to_string())
        } else {
            (false, tr("A model is connected, but none can answer now. Its screen says why").to_string())
        };
        // Local only is a complete setup, so that step is done as it is.
        let store = match &s.sync {
            None => (true, tr("Only needed for a second machine. Local only is a complete setup")),
            Some(sync) if sync.paired => (true, tr("A store is connected, and this machine has its key")),
            Some(_) => (false, tr("Not paired yet. Run quipu pair show, or quipu pair join")),
        };
        Now { space: s.space.clone(), model, store, old_sessions: s.queue.old_sessions }
    }
}

/// The number of a step, or a tick once it is done.
fn mark(n: &'static str, done: bool) -> AnyView {
    if done {
        view! { <span class="mono" role="img" aria-label=tr("Done") title=tr("Done") style=format!("flex: none; color: {GREEN}")>"✓"</span> }.into_any()
    } else {
        view! { <span class="mono t3" style="flex: none">{n}</span> }.into_any()
    }
}

struct Step {
    n: &'static str,
    title: &'static str,
    line: String,
    done: bool,
    button: &'static str,
    to: Screen,
}

/// `sessions` is the overview's own list: a session in it means that an
/// event has arrived.
#[component]
pub fn FirstRun(sessions: LocalResource<Result<api::Sessions, api::Failure>>) -> impl IntoView {
    let status = ctx().status;
    let agents = LocalResource::new(|| async { api::get::<api::AgentsInfo>("/api/agents").await });
    let now = Memo::new(move |_| {
        status.with(|s| match s {
            Some(Ok(s)) => Now::of(s),
            _ => Now::default(),
        })
    });
    // Once seen it stays so: an event that was worked off no longer waits.
    let arrived = Memo::new(move |before: Option<&bool>| {
        let waits = status.with(|s| matches!(s, Some(Ok(s)) if s.capture.waiting + s.capture.parked > 0));
        let listed = sessions.with(|s| matches!(s, Some(Ok(s)) if !s.sessions.is_empty()));
        before == Some(&true) || waits || listed
    });
    move || {
        let now = now.get();
        let arrived = arrived.get();
        let (capturing, codex, failed) = match agents.get() {
            Some(Ok(a)) => (a.capturing(), a.agents.iter().any(|a| a.id == "codex" && a.captures), None),
            Some(Err(failure)) => (Vec::new(), false, Some(failure.sentence())),
            None => Default::default(),
        };
        let hooked = !capturing.is_empty();
        let steps = [
            Step {
                n: "1",
                title: tr("Install the hooks into an agent"),
                line: if hooked {
                    tf("Sessions are captured here from: {agents}", &[("agents", capturing.join(", "))])
                } else {
                    failed.unwrap_or_else(|| tr("Claude Code or Codex. This is what captures a session").to_string())
                },
                done: hooked,
                button: tr("Install hooks"),
                to: Screen::Settings,
            },
            Step {
                n: "2",
                title: tr("Choose a model"),
                line: now.model.1,
                done: now.model.0,
                button: tr("Choose a model"),
                to: Screen::Models,
            },
            Step {
                n: "3",
                title: tr("Connect a store"),
                line: now.store.1.to_string(),
                done: now.store.0,
                button: tr("Connect a store"),
                to: Screen::Storage,
            },
        ];
        // The first step that is left has the bright button.
        let next = steps.iter().position(|s| !s.done);
        let rows = steps.into_iter().enumerate().map(|(i, step)| {
            let bright = if next == Some(i) { "; background: #F2F2F3; color: #0E0F11" } else { "" };
            let to = step.to;
            view! {
                <div style=ROW>
                    {mark(step.n, step.done)}
                    <div style="flex: 1; min-width: 0; display: flex; flex-direction: column"><span style="font-weight: 500">{step.title}</span><span class="t2" style="overflow-wrap: anywhere">{step.line}</span></div>
                    <button type="button" class="btn" on:click=move |_| ctx().go(to) style=format!("flex: none{bright}")>{step.button}</button>
                </div>
            }
        }).collect_view();
        let old = now.old_sessions;
        let import = if old > 0 {
            let what = tn("old session from the import|old sessions from the import", old);
            view! { <span class="t2">{format!("{} {what}", fmt::count(old))}</span> }.into_any()
        } else {
            view! {
                <span class="t2">{tr("So that the memory is not empty on the first day. This command only counts them. Without --dry-run it takes them in, and turning them into records spends model calls")}</span>
                <div style="margin-top: 8px">{command(format!("quipu import sessions claude --space {} --dry-run", now.space))}</div>
            }.into_any()
        };
        // Codex captures nothing until its hooks are approved there, and
        // nobody but Codex knows whether they are.
        let codex = (codex && !arrived).then(|| view! { <span class="t3">{tr("Codex asks to approve the new hooks the first time you open it. Until you approve them nothing is captured from Codex.")}</span> });
        let (color, event) = if arrived {
            (GREEN, tr("The first event has arrived"))
        } else {
            (GREY, tr("No event yet. Start a session in an agent that has the hooks"))
        };
        let signs = [(color, !arrived, event), (GREY, true, tr("No record yet. This list goes away when the first one is written"))]
            .into_iter()
            .map(|(color, hollow, text)| view! { <span class="t2" style="display: flex; align-items: baseline; gap: 12px">{square(color, hollow)}<span>{text}</span></span> })
            .collect_view();
        view! {
            <section class="card">
                <div style="display: flex; flex-direction: column">
                    {rows}
                    <div style=format!("{ROW}; align-items: flex-start")>
                        {mark("4", old > 0)}
                        <div style="flex: 1; min-width: 0; display: flex; flex-direction: column"><span style="font-weight: 500">{tr("Bring in past Claude Code sessions")}" "<span class="t3" style="font-weight: 400">{tr("optional")}</span></span>{import}</div>
                    </div>
                    <div role="status" style="display: flex; flex-direction: column; gap: 4px; padding: 14px 20px">{signs}{codex}</div>
                </div>
            </section>
        }
    }
}
