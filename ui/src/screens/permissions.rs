//! What agents may do without asking: what the person said that reads like a
//! lasting permission waits here for an answer. A refusal is one press. To
//! allow, the person first ticks whom and where it is for. The words are
//! recalled data and shown as plain text.

use std::collections::{HashMap, HashSet};

use leptos::prelude::*;
use serde_json::json;

use crate::api;
use crate::app::{Ctx, Failed, Text, ctx};
use crate::fmt;
use crate::i18n::{tf, tn, tr};
use crate::screens::bits::{AMBER, chevron, focus, square};
use crate::screens::projects;

/// More than this many are shown as rows, with one of them opened.
const CARDS: usize = 3;
/// The first colors of the map: all four stand for every project.
const EVERY: [&str; 4] = ["#4C8DFF", "#3DDC6E", "#F2468E", "#9B6BFF"];

/// Counts what waits, for the mark in the list of sections.
pub fn count(shared: Ctx) {
    leptos::task::spawn_local(async move {
        if let Ok(all) = api::get::<api::Permissions>("/api/permissions").await {
            shared.asks.set(all.waiting());
        }
    });
}

fn heading(id: &str) -> String {
    format!("pm-{id}")
}

fn everywhere(p: &api::Permission) -> bool {
    p.project == "@user"
}

/// What the cards and the rows share.
#[derive(Clone, Copy)]
struct Desk {
    list: RwSignal<api::Permissions>,
    /// Refused ones that the person has taken up again.
    again: RwSignal<HashSet<String>>,
    /// Whose scope is ticked.
    ticks: RwSignal<HashSet<String>>,
    open: RwSignal<Option<String>>,
    /// The id whose answer is on its way.
    busy: RwSignal<Option<String>>,
    /// The id whose answer was not taken, and why.
    failed: RwSignal<Option<(String, String)>>,
    /// The last answer, for a screen reader.
    said: RwSignal<String>,
    /// The square of each project, as the map draws it.
    looks: RwSignal<HashMap<String, String>>,
    changed: Callback<()>,
}

impl Desk {
    fn load(self, shared: Ctx, failed: RwSignal<Option<api::Failure>>) {
        leptos::task::spawn_local(async move {
            match api::get::<api::Permissions>("/api/permissions").await {
                Ok(all) => {
                    shared.asks.set(all.waiting());
                    let one = all.permissions.iter().any(|p| !everywhere(p));
                    self.list.set(all);
                    if one {
                        self.look(shared).await;
                    }
                }
                Err(failure) => failed.set(Some(failure)),
            }
        });
    }

    async fn look(self, shared: Ctx) {
        let Ok(all) = api::get::<api::Projects>("/api/projects").await else {
            return;
        };
        let space = shared.status.with_untracked(|s| match s {
            Some(Ok(s)) => s.space.clone(),
            _ => String::new(),
        });
        let rows = projects::rows(&all.projects, &space);
        let looks = rows.into_iter().map(|r| (r.p.key, r.swatch)).collect();
        self.looks.try_set(looks);
    }

    /// Those that stand for an answer, in the order the server gives.
    fn asked(self) -> Vec<api::Permission> {
        let again = self.again.get();
        let mut all = self.list.get().permissions;
        all.retain(|p| p.state != "refused" || again.contains(&p.id));
        all
    }

    fn answer(self, shared: Ctx, p: &api::Permission, yes: bool) {
        if self.busy.get_untracked().is_some() {
            return;
        }
        let id = p.id.clone();
        // Refused already: it goes back to where it was.
        if p.state == "refused" && !yes {
            self.leave(&id);
            return;
        }
        let title = [("title", p.title.clone())];
        let done = match yes {
            true => tf("Allowed: {title}", &title),
            false => tf("Not allowed: {title}", &title),
        };
        self.busy.set(Some(id.clone()));
        self.failed.set(None);
        leptos::task::spawn_local(async move {
            let answer = match api::get::<api::StoreInfo>("/api/store").await {
                Ok(info) => {
                    let body = json!({ "token": info.token, "id": id, "yes": yes });
                    api::post_json::<api::Permissions>("/api/permissions/answer", &body).await
                }
                Err(failure) => Err(failure),
            };
            self.busy.try_set(None);
            match answer {
                Ok(all) => {
                    shared.asks.set(all.waiting());
                    self.said.try_set(done);
                    self.leave(&id);
                    self.list.try_set(all);
                    self.changed.run(());
                }
                Err(failure) => {
                    self.failed.try_set(Some((id, failure.sentence())));
                }
            }
        });
    }

    /// Takes one out of those asked about, and the keyboard to the next.
    fn leave(self, id: &str) {
        let all = untrack(|| self.asked());
        if let Some(at) = all.iter().position(|p| p.id == id) {
            let next = all.get(at + 1).or_else(|| all.get(at.wrapping_sub(1)));
            self.open.set(next.map(|p| p.id.clone()));
            focus(next.map_or("pm-title".to_string(), |p| heading(&p.id)));
        }
        self.ticks.update(|t| _ = t.remove(id));
        self.again.update(|a| _ = a.remove(id));
    }

    fn show(self, id: &str) {
        self.open.set(Some(id.to_string()));
        focus(heading(id));
    }

    /// The squares of the projects it holds in, with their name.
    fn place(self, p: &api::Permission) -> impl IntoView + use<> {
        let all = everywhere(p);
        let key = p.project.clone();
        let look = move || {
            let own = self.looks.with(|l| l.get(&key).cloned());
            own.unwrap_or_else(|| "background:#7A7C84".into())
        };
        let dots = match all {
            true => EVERY.map(|c| view! { <i style=format!("background:{c}")></i> }).collect_view().into_any(),
            false => view! { <i style=look></i> }.into_any(),
        };
        let name = if all { tr("Every project").to_string() } else { fmt::project(&p.project) };
        view! { <span class="pm-dots" aria-hidden="true">{dots}</span><span class="pm-pl">{name}</span> }
    }
}

/// One permission in full.
fn card(desk: Desk, p: api::Permission) -> impl IntoView {
    let shared = ctx();
    let in_force = p.state == "in_force";
    let status = match in_force {
        true => tr("In force already, you were never asked"),
        false => tr("Not in force, waits for your answer"),
    };
    let from = match p.origin.as_str() {
        "imported" => tr("An import"),
        "agent-note" => tr("Noted by the agent while it worked"),
        "agent" => tr("Your export, written by hand"),
        _ => tr("Your conversation"),
    };
    let scope = match everywhere(&p) {
        true => tr("Every agent, in every project").to_string(),
        false => tf("Every agent, only in {project}", &[("project", fmt::project(&p.project))]),
    };
    let (no, yes) = match in_force {
        true => (tr("Stop it"), tr("Keep it")),
        false => (tr("Don’t allow"), tr("Allow")),
    };
    let hid = heading(&p.id);
    let own = StoredValue::new(p.clone());
    let id = StoredValue::new(p.id.clone());
    let ticked = move || desk.ticks.with(|t| id.with_value(|id| t.contains(id)));
    let flip = move |_| {
        let id = id.get_value();
        desk.ticks.update(|t| {
            if !t.remove(&id) {
                t.insert(id);
            }
        });
    };
    let saving = Memo::new(move |_| desk.busy.with(|b| id.with_value(|id| b.as_ref() == Some(id))));
    let act = move |yes: bool| own.with_value(|p| desk.answer(shared, p, yes));
    let why = move || {
        let failed = desk.failed.get()?;
        (failed.0 == id.get_value()).then_some(failed.1)
    };
    let holds = match in_force {
        true => tr("The permission is still in force"),
        false => tr("The permission is still not in force"),
    };
    let session = p.session.clone();
    let place = desk.place(&p);
    let replaces = (!p.replaces.is_empty()).then(|| {
        let titles = p.replaces.iter().map(|t| view! { <li class="pre"><Text text=t.clone()/></li> });
        view! { <div class="pm-rep"><dt>{tr("Allowing it replaces these rules")}</dt><dd><ul>{titles.collect_view()}</ul></dd></div> }
    });
    view! {
        <article class="pm-c q-in" aria-labelledby=hid.clone()>
            <div class="pm-top">{square(AMBER, !in_force)}<span style=format!("color:{AMBER}")>{status}</span><time class="t3" datetime=p.at.clone()>{fmt::date_time(&p.at)}</time></div>
            <h3 id=hid.clone() tabindex="-1" class="pre"><Text text=p.title/></h3>
            <p class="pm-text pre"><Text text=p.what/></p>
            <dl class="pm-dl">
                <div><dt>{tr("Where")}</dt><dd>{place}</dd></div>
                <div><dt>{tr("From")}</dt><dd>{from}{(!session.is_empty()).then(|| view! { <button type="button" class="q-link" on:click=move |_| shared.session.set(Some(session.clone()))>{tr("Open the session")}</button> })}</dd></div>
                {replaces}
            </dl>
            {move || if saving.get() {
                view! { <div class="pm-act"><span class="q-line t2" role="status"><span class="sx-ring" aria-hidden="true"></span>{tr("Saving…")}</span></div> }.into_any()
            } else {
                view! {
                    <div class="pm-act">
                        <button type="button" class="btn q-pri" disabled=move || desk.busy.get().is_some() on:click=move |_| act(false)>{no}</button>
                        <div class="pm-yes">
                            <button type="button" role="checkbox" class="q-tick" aria-checked=move || ticked().to_string() on:click=flip on:keydown=move |e| if e.key() == "Enter" { e.prevent_default() }>
                                <span class="q-box" aria-hidden="true"><svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round" stroke-linejoin="round"><path d="M5 12.5l4.5 4.5L19 7"></path></svg></span>
                                <span>{scope.clone()}</span>
                            </button>
                            <button type="button" class="btn" disabled=move || !ticked() || desk.busy.get().is_some() on:click=move |_| if untrack(ticked) { act(true) }>{yes}</button>
                        </div>
                    </div>
                }.into_any()
            }}
            {move || why().map(|why| view! { <p class="q-line q-bad" role="alert">{square("currentColor", false)}<span>{tf("Not saved: {why}", &[("why", why)])}<br/>{holds}</span></p> })}
        </article>
    }
}

/// One permission in a line, when there are many.
fn row(desk: Desk, p: api::Permission) -> impl IntoView {
    let shared = ctx();
    let no = if p.state == "in_force" { tr("Stop it") } else { tr("Don’t allow") };
    let label = format!("{no}: {}", p.title);
    let id = p.id.clone();
    let place = desk.place(&p);
    let (title, hollow) = (p.title.clone(), p.state != "in_force");
    view! {
        <div class="pm-row">
            <button type="button" class="pm-rb" aria-expanded="false" on:click=move |_| desk.show(&id)>
                {square(AMBER, hollow)}<span class="pm-rt pre"><Text text=title/></span><span class="pm-rw">{place}</span>{chevron()}
            </button>
            <button type="button" class="btn" aria-label=label disabled=move || desk.busy.get().is_some() on:click=move |_| desk.answer(shared, &p, false)>{no}</button>
        </div>
    }
}

/// `changed` runs after an answer: the rules below may be others then.
#[component]
pub fn Permissions(changed: Callback<()>) -> impl IntoView {
    let desk = Desk {
        list: RwSignal::default(),
        again: RwSignal::default(),
        ticks: RwSignal::default(),
        open: RwSignal::new(None),
        busy: RwSignal::new(None),
        failed: RwSignal::new(None),
        said: RwSignal::default(),
        looks: RwSignal::default(),
        changed,
    };
    let failed = RwSignal::new(None::<api::Failure>);
    let refused_open = RwSignal::new(false);
    desk.load(ctx(), failed);
    let asked = Memo::new(move |_| desk.asked());
    let refused = Memo::new(move |_| {
        let again = desk.again.get();
        let mut all = desk.list.get().permissions;
        all.retain(|p| p.state == "refused" && !again.contains(&p.id));
        all
    });
    let damaged = Memo::new(move |_| desk.list.with(|l| l.damaged));
    // The one that is opened when they are shown as rows.
    let opened = Memo::new(move |_| {
        asked.with(|all| {
            let open = desk.open.get();
            let there = open.filter(|id| all.iter().any(|p| p.id == *id));
            (all.len() > CARDS).then(|| there.or_else(|| all.first().map(|p| p.id.clone())))
        })
    });
    let entry = move |p: api::Permission| {
        let id = p.id.clone();
        let full = Memo::new(move |_| opened.with(|o| o.as_ref().is_none_or(|o| o.as_ref() == Some(&id))));
        move || match full.get() {
            true => card(desk, p.clone()).into_any(),
            false => row(desk, p.clone()).into_any(),
        }
    };
    let past = move |p: api::Permission| {
        let id = p.id.clone();
        let place = if everywhere(&p) { tr("Every project").to_string() } else { fmt::project(&p.project) };
        let back = move |_| {
            desk.again.update(|a| _ = a.insert(id.clone()));
            desk.show(&id);
        };
        view! {
            <li><span class="pm-rt pre"><Text text=p.title/></span><span class="t3 pm-s">{format!("{place} · {}", fmt::date(&p.at))}</span><button type="button" class="q-link pm-s" on:click=back>{tr("Allow after all")}</button></li>
        }
    };
    let sub = move || {
        asked.with(|all| match all.is_empty() {
            true => tr("Nothing waits for your answer"),
            false if all.iter().all(|p| p.state == "in_force") => tr("These were recorded without asking you. Say whether they stay"),
            false => tr("Something you said reads like a lasting permission. Agents get it only if you allow it"),
        })
    };
    let any = Memo::new(move |_| desk.list.with(|l| !l.permissions.is_empty() || l.damaged > 0));
    view! {
        {move || failed.get().map(|failure| view! { <Failed failure=failure/> })}
        {move || any.get().then(|| view! {
            <section class="card q pm" aria-labelledby="pm-title">
                <div>
                    <h2 id="pm-title" tabindex="-1">{tr("Permissions")}</h2>
                    <p class="t2">{sub}</p>
                </div>
                <p class="q-sr" role="status">{move || desk.said.get()}</p>
                {move || (!asked.with(Vec::is_empty)).then(|| view! { <div class="pm-list"><For each=move || asked.get() key=|p| (p.id.clone(), p.state.clone()) children=entry/></div> })}
                {move || (damaged.get() > 0).then(|| view! {
                    <p class="q-line">{square(AMBER, false)}<span>{tn("{n} proposal cannot be read and is not shown|{n} proposals cannot be read and are not shown", damaged.get())}". "<span class="t2">{tr("Nothing in it is in force")}</span></span></p>
                })}
                {move || (!refused.with(Vec::is_empty)).then(|| view! {
                    <div class="pm-ref">
                        <button type="button" class="pm-refb" aria-expanded=move || refused_open.get().to_string() on:click=move |_| refused_open.update(|o| *o = !*o)>
                            {move || tf("Refused ({n})", &[("n", refused.with(Vec::len).to_string())])}{chevron()}
                        </button>
                        {move || refused_open.get().then(|| view! { <ul class="q-in"><For each=move || refused.get() key=|p| p.id.clone() children=past/></ul> })}
                    </div>
                })}
            </section>
        })}
    }
}
