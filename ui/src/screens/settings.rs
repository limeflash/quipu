//! Settings: where capture is installed, how records are written, what is
//! kept out of this memory, how this page looks, the measurements, and what
//! this window is. A port of the design's Settings screen. Every change is
//! written at once; a failed one says why in the block that asked.

use std::time::Duration;

use leptos::prelude::*;
use serde_json::{Value, json};

use crate::api::{self, Failure};
use crate::app::{Failed, Screen, ctx};
use crate::fmt;
use crate::i18n::{self, tf, tn, tr};

const GREEN: &str = "#3DDC6E";
const RED: &str = "#FF6B6B";
const AMBER: &str = "#F5C518";

/// The design's `sel2`, `fld`, `seg` and `rm` classes. They are not in
/// style.css, so this screen carries them under its own names.
const STYLE: &str = ".st-sel{-webkit-appearance:none;appearance:none;height:32px;padding:0 30px 0 10px;border:1px solid #303136;border-radius:8px;background:#0E0F11;color:#F2F2F3;font:13px 'Geist',system-ui,sans-serif;cursor:pointer;outline:0}\
.st-fld{height:32px;padding:0 10px;border:1px solid #303136;border-radius:8px;background:#17181B;color:#F2F2F3;font:12px 'Geist Mono',ui-monospace,monospace;outline:0;min-width:0}\
.st-seg{display:flex;gap:2px;padding:2px;border-radius:8px;background:#0E0F11}\
.st-rm{height:26px;padding:0 10px;border-radius:6px;font-size:12px;color:#85868C;transition:color .15s,background .15s}\
.st-rm:hover{color:#FF6B6B;background:rgba(255,107,107,.1)}";

const SEG_ON: &str = "height:26px;padding:0 12px;border-radius:6px;transition:background .15s,color .15s;background:#26272C;color:#F2F2F3;font-weight:500";
const SEG_OFF: &str = "height:26px;padding:0 12px;border-radius:6px;transition:background .15s,color .15s;color:#9A9BA1";

const CHEVRON: &str = "position: absolute; right: 10px; top: 11px; pointer-events: none";

#[derive(Clone, PartialEq)]
enum Load {
    Waiting,
    Failed(Failure),
    Ready,
}

#[component]
pub fn Settings() -> impl IntoView {
    let info = RwSignal::new(api::SettingsInfo::default());
    let load = RwSignal::new(Load::Waiting);
    // Asks again for what the first block of the page shows. Only the first
    // answer changes `load`, so a later one never remounts the screen.
    let reload = Callback::new(move |()| {
        leptos::task::spawn_local(async move {
            match api::get::<api::SettingsInfo>("/api/settings").await {
                Ok(fresh) => {
                    info.set(fresh);
                    if load.get_untracked() != Load::Ready {
                        load.set(Load::Ready);
                    }
                }
                Err(failure) => {
                    if load.get_untracked() == Load::Ready {
                        web_sys::console::log_1(
                            &format!("settings: {}", failure.sentence()).into(),
                        );
                    } else {
                        load.set(Load::Failed(failure));
                    }
                }
            }
        });
    });
    reload.run(());
    let space = Memo::new(move |_| info.with(|i| i.space.clone()));
    let agents = AgentList::new();

    view! {
        <div style="flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 16px">
            <style>{STYLE}</style>
            <div style="display: flex; align-items: baseline; gap: 10px; padding: 4px 4px 0">
                <h1 style="margin: 0; font-size: 18px; line-height: 26px; font-weight: 600; letter-spacing: -0.01em">{tr("Settings")}</h1>
                <span class="t2">{move || tf("For the {space} space. Every change is written at once", &[("space", space.get())])}</span>
            </div>
            <Agents list=agents/>
            {move || match load.get() {
                Load::Waiting => ().into_any(),
                Load::Failed(failure) => view! { <Failed failure=failure/> }.into_any(),
                Load::Ready => view! {
                    <Memory info=info reload=reload/>
                    <crate::screens::writing::Writing info=info reload=reload agents=agents/>
                    <KeptOut info=info reload=reload/>
                }
                .into_any(),
            }}
            <ThisPage/>
            <QualityCard/>
            <AboutCard/>
        </div>
    }
}

/// The title of a block: its tag and the line under it.
pub(crate) fn head(tag: &'static str, line: &'static str) -> impl IntoView {
    view! {
        <div style="display: flex; flex-direction: column; gap: 2px; padding: 16px 0 12px">
            <span class="t3 mono" style="font-size: 12px">{tr(tag)}</span>
            <span class="t2" style="font-size: 12px">{tr(line)}</span>
        </div>
    }
}

fn chevron() -> impl IntoView {
    view! {
        <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true" style=CHEVRON>
            <path d="M2 4l3 3 3-3" stroke="#85868C" fill="none" stroke-width="1.4"/>
        </svg>
    }
}

// ---------------------------------------------------------------- Agents

/// The hooks an agent gets, by name, for the uninstall panel.
fn hook_names(agent: &str) -> &'static str {
    match agent {
        "claude-code" => {
            "PostToolUse, PostToolUseFailure, UserPromptSubmit, Stop, SessionEnd, SessionStart"
        }
        "codex" => "PostToolUse, UserPromptSubmit, Stop, SessionStart",
        _ => "",
    }
}

const CODEX_NOTE_KEY: &str = "quipu_codex_note";

/// `hidden` when the person hid the note in this browser, else `quiet`.
fn stored_codex_note() -> &'static str {
    let hidden = web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
        .and_then(|s| s.get_item(CODEX_NOTE_KEY).ok().flatten())
        .is_some_and(|v| v == "hidden");
    if hidden { "hidden" } else { "quiet" }
}

fn store_codex_note(state: &str) {
    if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = storage.set_item(CODEX_NOTE_KEY, state);
    }
}

/// The agents as the server sees them. Shared with the choice of the writer,
/// which can put an agent's instructions behind.
#[derive(Clone, Copy)]
pub(crate) struct AgentList {
    pub info: RwSignal<api::AgentsInfo>,
    /// What the last request said when it failed.
    pub note: RwSignal<Option<String>>,
    /// The agent a request is running for, and whether it removes.
    pub busy: RwSignal<Option<(String, bool)>>,
}

impl AgentList {
    fn new() -> Self {
        let list = AgentList {
            info: RwSignal::new(api::AgentsInfo::default()),
            note: RwSignal::new(None),
            busy: RwSignal::new(None),
        };
        list.load();
        list
    }

    /// Installs Quipu into an agent, or repairs what is behind there.
    pub fn install(self, id: &'static str) {
        if self.busy.with_untracked(Option::is_some) {
            return;
        }
        self.busy.set(Some((id.to_string(), false)));
        self.note.set(None);
        let token = self.info.with_untracked(|a| a.token.clone());
        leptos::task::spawn_local(async move {
            let body = json!({ "token": token, "agent": id });
            if let Err(failure) = api::post_json::<Value>("/api/agents/install", &body).await {
                self.note.set(Some(failure.sentence()));
            }
            self.busy.set(None);
            self.load();
        });
    }

    pub fn load(self) {
        leptos::task::spawn_local(async move {
            match api::get::<api::AgentsInfo>("/api/agents").await {
                Ok(fresh) => self.info.set(fresh),
                Err(failure) => self.note.set(Some(failure.sentence())),
            }
        });
    }
}

#[component]
fn Agents(list: AgentList) -> impl IntoView {
    let AgentList { info: agents, note, busy } = list;
    let status = ctx().status;
    let space = move || {
        status.with(|s| match s {
            Some(Ok(s)) => s.space.clone(),
            _ => String::new(),
        })
    };
    // The agent whose uninstall panel is open.
    let open = RwSignal::new(None::<String>);
    // What Codex's row says about approving the hooks: `strong` right after
    // an install here, `quiet` after that, `hidden` once the person hid it.
    // Only the last two are remembered in this browser; the page cannot see
    // whether Codex was told, so no state of this is ever shown as done.
    let codex_note = RwSignal::new(stored_codex_note());
    let set_codex_note = move |state: &'static str| {
        codex_note.set(state);
        store_codex_note(state);
    };

    let run = move |id: String, removing: bool| {
        if busy.with_untracked(Option::is_some) {
            return;
        }
        busy.set(Some((id.clone(), removing)));
        note.set(None);
        open.set(None);
        let token = agents.with_untracked(|a| a.token.clone());
        let path = if removing {
            "/api/agents/uninstall"
        } else {
            "/api/agents/install"
        };
        // A Monocode account's row is `monocode/<account>`.
        let body = match id.strip_prefix("monocode/") {
            Some(account) => json!({ "token": token, "agent": "monocode", "account": account }),
            None => json!({ "token": token, "agent": id }),
        };
        let id_for_note = id.clone();
        leptos::task::spawn_local(async move {
            match api::post_json::<Value>(path, &body).await {
                Err(failure) => note.set(Some(failure.sentence())),
                Ok(_) if !removing && id_for_note == "codex" => codex_note.set("strong"),
                Ok(_) => {}
            }
            busy.set(None);
            list.load();
        });
    };

    view! {
        <section class="card" style="padding: 0 20px">
            {head("[ AGENTS ]", "Where capture is installed. Uninstall removes only what Quipu added")}
            {move || {
                let any_busy = busy.with(Option::is_some);
                agents
                    .with(|a| a.agents.clone())
                    .into_iter()
                    .map(|agent| {
                        let working = busy.with(|b| {
                            b.as_ref().filter(|(id, _)| *id == agent.id).map(|(_, removing)| *removing)
                        });
                        let on = agent.installed;
                        let panel_open = open.with(|o| o.as_deref() == Some(agent.id.as_str()));
                        let swatch = if on {
                            square(GREEN)
                        } else if agent.any || agent.repair.is_some() {
                            square(AMBER)
                        } else {
                            OUTLINE.to_string()
                        };
                        let file = [("file", agent.file.clone())];
                        let repair = agent.repair.clone();
                        let elsewhere = agent.outdated_elsewhere(&space());
                        let detail = if let Some(command) = &repair {
                            tf(
                                "Needs an update: {outdated}. Run: {repair}",
                                &[
                                    ("outdated", agent.outdated.clone().unwrap_or_default()),
                                    ("repair", command.clone()),
                                ],
                            )
                        } else if on {
                            tf("Hooks, the MCP server and a block in {file}", &file)
                        } else if agent.any {
                            tf(
                                "Found {found} of {expected} hooks, {mcp}, {block}",
                                &[
                                    ("found", agent.hooks.found.to_string()),
                                    ("expected", agent.hooks.expected.to_string()),
                                    (
                                        "mcp",
                                        if agent.mcp { tr("the MCP server entry") } else { tr("no MCP server entry") }
                                            .to_string(),
                                    ),
                                    (
                                        "block",
                                        if agent.paragraph {
                                            tf("the block in {file}", &file)
                                        } else {
                                            tf("no block in {file}", &file)
                                        },
                                    ),
                                ],
                            )
                        } else {
                            tf("Install adds hooks, the MCP server and a block in {file}", &file)
                        };
                        let (state, state_color) = match working {
                            Some(true) => (tr("Removing…"), "#85868C"),
                            Some(false) => (tr("Installing…"), "#85868C"),
                            None if on => (tr("Installed for this space"), "#C9CACE"),
                            None if repair.is_some() => (tr("Outdated"), AMBER),
                            None if agent.any => (tr("Partly installed"), AMBER),
                            None => (tr("Not installed"), "#85868C"),
                        };
                        let button = if repair.is_some() {
                            tr("Update")
                        } else if !on {
                            tr("Install")
                        } else if panel_open {
                            tr("Cancel")
                        } else {
                            tr("Uninstall")
                        };
                        let button_style = format!(
                            "{}{}",
                            if on { "" } else { "background: #F2F2F3; color: #0E0F11;" },
                            if any_busy { "opacity: .45; cursor: default" } else { "" },
                        );
                        let id = agent.id.clone();
                        let go = move |_| {
                            if on {
                                open.update(|o| {
                                    *o = if o.as_deref() == Some(id.as_str()) { None } else { Some(id.clone()) }
                                });
                            } else {
                                run(id.clone(), false);
                            }
                        };
                        let panel = (on && panel_open).then(|| {
                            let hooks = if agent.hooks.expected == 0 {
                                format!("{}: {}", tr("the hooks"), hook_names(&agent.id))
                            } else {
                                format!(
                                    "{}: {}",
                                    tn("{n} hook|{n} hooks", agent.hooks.expected as u64),
                                    hook_names(&agent.id)
                                )
                            };
                            let parts = [
                                hooks,
                                tr("the quipu entry in the list of MCP servers").to_string(),
                                tf("the marked block in {file}", &file),
                            ];
                            let confirm_id = agent.id.clone();
                            let label = tf("Uninstall from {agent}", &[("agent", agent.name.clone())]);
                            uninstall_panel(parts, label, 24, move || run(confirm_id.clone(), true), open)
                        });
                        // Codex keeps its own trust for hooks: until it is given,
                        // nothing is captured. Shown while Codex is installed.
                        let shown = (agent.id == "codex" && on && working.is_none())
                            .then(|| codex_note.get());
                        let quiet = (shown == Some("quiet")).then(|| view! {
                            <span style="display: grid; grid-template-columns: 12px minmax(0, 1fr); gap: 6px; padding-top: 6px; font-size: 12px; line-height: 18px">
                                <span aria-hidden="true" style=format!("width: 6px; height: 6px; margin-top: 6px; border-radius: 1.5px; box-sizing: border-box; border: 1px solid {AMBER}")></span>
                                <span style="display: flex; flex-direction: column; gap: 2px">
                                    <span class="t2">{tr("Codex asks to approve the new hooks the first time you open it. Until you approve them nothing is captured from Codex.")}</span>
                                    <span class="t3">
                                        {tr("Approved already? Nothing to do.")}" "
                                        <button type="button" class="t2" on:click=move |_| set_codex_note("hidden") style="text-decoration: underline; text-decoration-color: #303136; text-underline-offset: 3px">{tr("Hide")}</button>
                                    </span>
                                </span>
                            </span>
                        });
                        let strong = (shown == Some("strong") && !panel_open).then(|| view! {
                            <div role="status" style=format!("display: flex; flex-direction: column; gap: 12px; margin: -2px 0 14px 24px; padding: 14px 16px; border-radius: 10px; background: rgba(245,197,24,.06); border: 1px solid rgba(245,197,24,.24)")>
                                <span style="display: flex; align-items: center; gap: 10px">
                                    <span class="mono" aria-hidden="true" style=format!("width: 20px; height: 20px; line-height: 20px; text-align: center; border-radius: 6px; font-size: 11px; background: {AMBER}; color: #0E0F11")>"!"</span>
                                    <span style="font-weight: 600">{tr("One more step, in Codex")}</span>
                                </span>
                                <span style="line-height: 20px">{tr("Codex asks to approve the new hooks the first time you open it. Until you approve them nothing is captured from Codex.")}</span>
                                <span style="display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 8px">
                                    {[("1", tr("Open Codex as you usually do")), ("2", tr("It lists the Quipu hooks and asks whether to trust them. Approve them"))]
                                        .into_iter()
                                        .map(|(n, text)| view! {
                                            <span style="display: grid; grid-template-columns: 22px minmax(0, 1fr); gap: 8px; align-items: baseline; padding: 10px 12px; border-radius: 8px; background: #0E0F11; font-size: 12px; line-height: 18px">
                                                <span class="mono t3">{n}</span>
                                                <span class="t2">{text}</span>
                                            </span>
                                        })
                                        .collect_view()}
                                </span>
                                <span class="t3" style="font-size: 12px">{tr("This page cannot see whether you approved them: Codex keeps that to itself. So no tick will ever appear here")}</span>
                                <span style="display: flex; gap: 8px">
                                    <button type="button" class="btn" on:click=move |_| set_codex_note("hidden") style="background: #F2F2F3; color: #0E0F11">{tr("I approved them")}</button>
                                    <button type="button" class="btn" on:click=move |_| set_codex_note("quiet")>{tr("Remind me later")}</button>
                                </span>
                            </div>
                        });
                        view! {
                            <div style="display: grid; grid-template-columns: 10px minmax(0, 1fr) auto auto; gap: 14px; align-items: center; padding: 14px 0; border-top: 1px solid #232428">
                                <span style=swatch></span>
                                <span style="display: flex; flex-direction: column; gap: 2px; min-width: 0">
                                    <span style="font-weight: 500">{agent.name.clone()}</span>
                                    <span class="t3" style="font-size: 12px">{detail}</span>
                                    {quiet}
                                </span>
                                <span style=format!("font-size: 12px; white-space: nowrap; color: {state_color}")>{state}</span>
                                {(!elsewhere).then(|| view! { <button type="button" class="btn" disabled=any_busy on:click=go style=button_style>{button}</button> })}
                            </div>
                            {strong}
                            {panel}
                        }
                    })
                    .collect_view()
            }}
            {move || monocode_rows(agents, busy, open, run)}
            {move || note.get().map(|text| view! {
                <div style=format!("padding: 0 0 14px; font-size: 12px; color: {RED}")>{text}</div>
            })}
        </section>
    }
}

/// The confirmation under a row before an uninstall: the three things that
/// go, and the button that removes them.
fn uninstall_panel(
    parts: [String; 3],
    label: String,
    indent: u32,
    confirm: impl Fn() + Send + Sync + 'static,
    open: RwSignal<Option<String>>,
) -> impl IntoView {
    view! {
        <div style=format!("display: flex; flex-direction: column; gap: 10px; margin: 0 0 14px {indent}px; padding: 14px; border-radius: 10px; background: #0E0F11")>
            <span>{tr("This removes exactly three things, and nothing else")}</span>
            <span style="display: flex; flex-direction: column; gap: 4px">
                {parts
                    .into_iter()
                    .map(|p| view! {
                        <span class="t2" style="display: grid; grid-template-columns: 16px minmax(0, 1fr); font-size: 12px">
                            <span class="t3 mono">"●"</span>
                            <span>{p}</span>
                        </span>
                    })
                    .collect_view()}
            </span>
            <span class="t3" style="font-size: 12px">{tr("Records, the queue and the settings stay on disk. Installing again brings capture back")}</span>
            <div style="display: flex; gap: 8px">
                <button type="button" class="btn" on:click=move |_| confirm() style=format!("background: {RED}; color: #0E0F11")>{label}</button>
                <button type="button" class="btn" on:click=move |_| open.set(None)>{tr("Cancel")}</button>
            </div>
        </div>
    }
}

fn square(fill: &str) -> String {
    format!("width: 10px; height: 10px; border-radius: 3px; box-sizing: border-box; background: {fill}")
}

const OUTLINE: &str =
    "width: 10px; height: 10px; border-radius: 3px; box-sizing: border-box; border: 1px solid #85868C";

/// Monocode's row: Monocode runs Claude with a config directory per
/// signed-in account, and each is installed on its own, into one space.
/// Nothing shows when Monocode has no account on this machine.
fn monocode_rows(
    agents: RwSignal<api::AgentsInfo>,
    busy: RwSignal<Option<(String, bool)>>,
    open: RwSignal<Option<String>>,
    run: impl Fn(String, bool) + Copy + Send + Sync + 'static,
) -> Option<impl IntoView> {
    let accounts = agents.with(|a| a.monocode.clone());
    if accounts.is_empty() {
        return None;
    }
    let any_busy = busy.with(Option::is_some);
    let here = accounts.iter().filter(|a| a.installed && a.elsewhere.is_none()).count();
    let head_swatch = if here == accounts.len() {
        square(GREEN)
    } else if here > 0 || accounts.iter().any(|a| a.any && a.elsewhere.is_none()) {
        square(AMBER)
    } else {
        OUTLINE.to_string()
    };
    let total = accounts.len();
    // The default account is `~/.claude`: its square is Claude Code's.
    let default_swatch = agents.with(|a| match a.agents.iter().find(|x| x.id == "claude-code") {
        Some(x) if x.installed => square(GREEN),
        Some(x) if x.any || x.repair.is_some() => square(AMBER),
        _ => OUTLINE.to_string(),
    });
    let rows = accounts
        .into_iter()
        .map(|account| {
            let key = format!("monocode/{}", account.id);
            let working = busy.with(|b| b.as_ref().filter(|(id, _)| *id == key).map(|(_, r)| *r));
            let on = account.installed && account.elsewhere.is_none();
            let panel_open = open.with(|o| o.as_deref() == Some(key.as_str()));
            let (swatch, state, color) = match (&account.elsewhere, working) {
                (_, Some(true)) => (square("#85868C"), tr("Removing…").to_string(), "#85868C"),
                (_, Some(false)) => (square("#85868C"), tr("Installing…").to_string(), "#85868C"),
                (Some(space), None) => (
                    square("#85868C"),
                    tf("Installed for space {space}", &[("space", space.clone())]),
                    "#85868C",
                ),
                (None, None) if on => (square(GREEN), tr("Installed for this space").to_string(), "#C9CACE"),
                (None, None) if account.outdated.is_some() => (square(AMBER), tr("Outdated").to_string(), AMBER),
                (None, None) if account.any => (square(AMBER), tr("Partly installed").to_string(), AMBER),
                (None, None) => (OUTLINE.to_string(), tr("Not installed").to_string(), "#85868C"),
            };
            // Another space's install is changed only from that space's page.
            let button = account.elsewhere.is_none().then(|| {
                let label = if !on {
                    tr("Install")
                } else if panel_open {
                    tr("Cancel")
                } else {
                    tr("Uninstall")
                };
                let style = format!(
                    "{}{}",
                    if on { "" } else { "background: #F2F2F3; color: #0E0F11;" },
                    if any_busy { "opacity: .45; cursor: default" } else { "" },
                );
                let key = key.clone();
                let go = move |_| {
                    if on {
                        open.update(|o| *o = if o.as_deref() == Some(key.as_str()) { None } else { Some(key.clone()) });
                    } else {
                        run(key.clone(), false);
                    }
                };
                view! { <button type="button" class="btn" disabled=any_busy on:click=go style=style>{label}</button> }
            });
            let panel = (on && panel_open).then(|| {
                let parts = [
                    format!("{}: {}", tn("{n} hook|{n} hooks", 5), hook_names("claude-code")),
                    tr("the quipu entry in the list of MCP servers").to_string(),
                    tf("the marked block in {file}", &[("file", "CLAUDE.md".to_string())]),
                ];
                let confirm = key.clone();
                let label = tf("Uninstall from {agent}", &[("agent", account.email.clone())]);
                uninstall_panel(parts, label, 48, move || run(confirm.clone(), true), open)
            });
            view! {
                <div style="display: grid; grid-template-columns: 10px minmax(0, 1fr) auto auto; gap: 14px; align-items: center; padding: 10px 0 10px 24px">
                    <span style=swatch></span>
                    <span style="display: flex; flex-direction: column; gap: 2px; min-width: 0">
                        <span style="overflow: hidden; text-overflow: ellipsis">{account.email.clone()}</span>
                        <span class="t3" style="font-size: 12px">{tf("Last used {when}", &[("when", fmt::ago(&account.used))])}</span>
                        {account.outdated.clone().filter(|_| account.elsewhere.is_none()).map(|outdated| view! { <span class="t3" style="font-size: 12px">{tf("Needs an update: {outdated}.", &[("outdated", outdated)])}</span> })}
                    </span>
                    <span style=format!("font-size: 12px; white-space: nowrap; color: {color}")>{state}</span>
                    {button}
                </div>
                {panel}
            }
        })
        .collect_view();
    Some(view! {
        <div style="display: grid; grid-template-columns: 10px minmax(0, 1fr) auto; gap: 14px; align-items: center; padding: 14px 0 4px; border-top: 1px solid #232428">
            <span style=head_swatch></span>
            <span style="display: flex; flex-direction: column; gap: 2px; min-width: 0">
                <span style="font-weight: 500">"Monocode"</span>
                <span class="t3" style="font-size: 12px">{tr("Monocode keeps a Claude config for each signed-in account. Each is installed on its own")}</span>
            </span>
            <span style="font-size: 12px; white-space: nowrap; color: #85868C">
                {tf("{here} of {total} accounts here", &[("here", here.to_string()), ("total", total.to_string())])}
            </span>
        </div>
        <div style="display: grid; grid-template-columns: 10px minmax(0, 1fr) auto; gap: 14px; align-items: center; padding: 10px 0 10px 24px">
            <span style=default_swatch></span>
            <span style="display: flex; flex-direction: column; gap: 2px; min-width: 0">
                <span>{tr("Default account")}</span>
                <span class="t3 mono" style="font-size: 12px">"~/.claude"</span>
            </span>
            <span style="font-size: 12px; white-space: nowrap; color: #85868C">{tr("Same as Claude Code above")}</span>
        </div>
        {rows}
        <div class="t3" style="padding: 2px 0 14px 24px; font-size: 12px">
            {tr("Monocode picks the hooks up on the next turn of a session. Accounts nobody is signed in to are not listed")}
        </div>
    })
}

// ---------------------------------------------------------------- Memory

#[component]
fn Memory(info: RwSignal<api::SettingsInfo>, reload: Callback<()>) -> impl IntoView {
    let shared = ctx();
    let status = shared.status;
    let work = Memo::new(move |_| info.with(|i| i.work));
    let on = Memo::new(move |_| info.with(|i| i.second_opinion.on));

    // The language of the records.
    let lang_note = RwSignal::new(None::<String>);
    let on_lang = move |ev| {
        let code = event_target_value(&ev);
        lang_note.set(None);
        let body = json!({ "token": info.with_untracked(|i| i.token.clone()), "code": code });
        leptos::task::spawn_local(async move {
            if let Err(failure) = api::post_json::<Value>("/api/settings/language", &body).await {
                lang_note.set(Some(failure.sentence()));
            }
            reload.run(());
        });
    };

    // The second opinion's form. It starts from what the config holds and
    // is the person's own after that: an answer never overwrites it.
    let first = info.get_untracked().second_opinion;
    let service = RwSignal::new(if first.service.is_empty() {
        first.services.first().cloned().unwrap_or_default()
    } else {
        first.service.clone()
    });
    let model = RwSignal::new(first.model.clone());
    let threshold = RwSignal::new(if first.threshold.is_empty() {
        "0.48".to_string()
    } else {
        first.threshold.clone()
    });
    let busy = RwSignal::new(false);
    let note = RwSignal::new(None::<String>);
    // The switch was pressed with no model typed.
    let hint = RwSignal::new(false);

    let write = move |on: bool| {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        note.set(None);
        let token = info.with_untracked(|i| i.token.clone());
        let body = if on {
            json!({
                "token": token,
                "on": true,
                "service": service.get_untracked(),
                "model": model.get_untracked().trim(),
                "threshold": threshold.get_untracked().trim(),
            })
        } else {
            json!({ "token": token, "on": false })
        };
        leptos::task::spawn_local(async move {
            if let Err(failure) =
                api::post_json::<Value>("/api/settings/second-opinion", &body).await
            {
                note.set(Some(failure.sentence()));
            }
            busy.set(false);
            reload.run(());
        });
    };
    let toggle = move |_| {
        if work.get_untracked() {
            return;
        }
        if on.get_untracked() {
            write(false);
        } else if model.with_untracked(|m| m.trim().is_empty()) {
            hint.set(true);
        } else {
            write(true);
        }
    };
    // A change in the form is written at once while the second opinion is on.
    let edited = move |_| {
        if on.get_untracked() {
            write(true);
        }
    };

    let switch_style = move || {
        let lit = on.get() && !work.get();
        format!(
            "width: 34px; height: 20px; border-radius: 10px; padding: 2px; display: flex; flex: none; justify-content: {}; background: {}; transition: background .2s",
            if lit { "flex-end" } else { "flex-start" },
            if lit { GREEN } else { "#303136" },
        )
    };
    let knob_style = move || {
        format!(
            "width: 16px; height: 16px; border-radius: 50%; background: {}",
            if on.get() && !work.get() {
                "#0E0F11"
            } else {
                "#85868C"
            }
        )
    };
    let show_form = move || !work.get() && (on.get() || hint.get());
    let missing_key = move || info.with(|i| i.second_opinion.on && !i.second_opinion.key_set);
    let read_line = move || {
        status.with(|s| {
            s.as_ref()
                .and_then(|s| s.as_ref().ok())
                .and_then(|s| s.compression.second_opinion.clone())
        })
    };

    view! {
        <section class="card" style="padding: 0 20px">
            {head("[ MEMORY ]", "How records are written in this space")}
            <div style="display: grid; grid-template-columns: minmax(0, 1fr) auto; gap: 24px; align-items: center; padding: 14px 0; border-top: 1px solid #232428">
                <span style="display: flex; flex-direction: column; gap: 2px">
                    <span style="font-weight: 500">{tr("Language of the records")}</span>
                    <span class="t3" style="font-size: 12px">{tr("One language per space. Records already written stay as they are")}</span>
                    {move || lang_note.get().map(|text| view! { <span style=format!("font-size: 12px; color: {RED}")>{text}</span> })}
                </span>
                <span style="position: relative; display: inline-flex">
                    <select class="st-sel" on:change=on_lang aria-label=tr("Language of the records")>
                        {move || info.with(|i| {
                            i.language
                                .options
                                .iter()
                                .map(|o| {
                                    let chosen = o.code == i.language.code;
                                    view! { <option value=o.code.clone() prop:selected=chosen>{o.native.clone()}</option> }
                                })
                                .collect_view()
                        })}
                    </select>
                    {chevron()}
                </span>
            </div>
            <div style="display: grid; grid-template-columns: minmax(0, 1fr) auto; gap: 24px; align-items: center; padding: 14px 0; border-top: 1px solid #232428">
                <span style="display: flex; flex-direction: column; gap: 2px">
                    <span style="font-weight: 500">{tr("Second opinion")}</span>
                    <span class="t3" style="font-size: 12px">{tr("Another model reads each new record and doubts the weak ones. A doubted record is kept, ranked lower, and left out of session start")}</span>
                    <Show when=move || work.get()>
                        <span class="t2" style="font-size: 12px">{tr("A work space never sends a record's text to a service: no second opinion here")}</span>
                    </Show>
                </span>
                <button
                    type="button"
                    role="switch"
                    aria-label=tr("Second opinion")
                    aria-checked=move || (on.get() && !work.get()).to_string()
                    disabled=move || work.get()
                    on:click=toggle
                    style=switch_style
                >
                    <span style=knob_style></span>
                </button>
            </div>
            <Show when=show_form>
                <div style="display: flex; flex-direction: column; gap: 12px; margin-bottom: 16px; padding: 14px; border-radius: 10px; background: #0E0F11">
                    <div style="display: grid; grid-template-columns: 132px minmax(0, 2fr) minmax(0, 1fr); gap: 10px">
                        <label class="t3" style="display: flex; flex-direction: column; gap: 6px; font-size: 12px">
                            {tr("Kind")}
                            <span style="position: relative; display: flex">
                                <select class="st-sel" style="width: 100%; background: #17181B" on:change=move |ev| {
                                    let picked = event_target_value(&ev);
                                    if model.get_untracked().trim().is_empty() {
                                        if let Some(best) = info.with_untracked(|i| i.second_opinion.models.iter().find(|m| m.service == picked).map(|m| m.model.clone())) {
                                            model.set(best);
                                        }
                                    }
                                    service.set(picked);
                                    edited(());
                                }>
                                    {move || info.with(|i| {
                                        i.second_opinion
                                            .services
                                            .iter()
                                            .map(|name| {
                                                let chosen = *name == service.get_untracked();
                                                view! { <option value=name.clone() prop:selected=chosen>{name.clone()}</option> }
                                            })
                                            .collect_view()
                                    })}
                                </select>
                                {chevron()}
                            </span>
                        </label>
                        <label class="t3" style="display: flex; flex-direction: column; gap: 6px; font-size: 12px">
                            {tr("Model")}
                            <input
                                class="st-fld"
                                spellcheck="false"
                                autocomplete="off"
                                prop:value=move || model.get()
                                list="quipu-decision-models"
                                on:input=move |ev| {
                                    model.set(event_target_value(&ev));
                                    hint.set(false);
                                }
                                on:change=move |_| edited(())
                            />
                            <datalist id="quipu-decision-models">
                                {move || info.with(|i| {
                                    let chosen = service.get();
                                    i.second_opinion
                                        .models
                                        .iter()
                                        .filter(|m| m.service == chosen)
                                        .map(|m| view! { <option value=m.model.clone() label=m.note.clone()></option> })
                                        .collect_view()
                                })}
                            </datalist>
                        </label>
                        <label class="t3" style="display: flex; flex-direction: column; gap: 6px; font-size: 12px">
                            {tr("Threshold")}
                            <input
                                class="st-fld"
                                spellcheck="false"
                                autocomplete="off"
                                title=tr("From 0 to 1. A record whose score is under it is doubted")
                                prop:value=move || threshold.get()
                                on:input=move |ev| threshold.set(event_target_value(&ev))
                                on:change=move |_| edited(())
                            />
                        </label>
                    </div>
                    <div style="display: flex; align-items: center; gap: 10px">
                        <span style=format!("width: 8px; height: 8px; border-radius: 2px; background: {GREEN}; flex: none")></span>
                        <span class="t2" style="flex: 1; font-size: 12px">
                            {move || match read_line() {
                                Some(so) => tf(
                                    "Read {judged} records in the last day and doubted {doubted}",
                                    &[("judged", so.judged.to_string()), ("doubted", so.doubted.to_string())],
                                ),
                                None => tr("No record read in the last day").to_string(),
                            }}
                        </span>
                        <button type="button" class="btn" disabled title=tr("not built yet") style="height: 28px; font-size: 12px; font-weight: 400">{tr("Probe")}</button>
                    </div>
                    <Show when=move || hint.get() && !on.get()>
                        <span class="t2" style="font-size: 12px">{tr("Type a model, then switch it on")}</span>
                    </Show>
                    <Show when=missing_key>
                        <span style=format!("display: flex; align-items: center; gap: 8px; font-size: 12px; color: {AMBER}")>
                            {move || tf("The key for {service} is missing. Add it on Models and cost", &[("service", info.with(|i| i.second_opinion.service.clone()))])}
                            <button type="button" class="t2" on:click=move |_| shared.go(Screen::Models) style="font-size: 12px; white-space: nowrap">{tr("Models and cost →")}</button>
                        </span>
                    </Show>
                    {move || info.with(|i| i.second_opinion.problem.clone()).map(|text| view! {
                        <span style=format!("font-size: 12px; color: {RED}")>{text}</span>
                    })}
                    {move || note.get().map(|text| view! {
                        <span style=format!("font-size: 12px; color: {RED}")>{text}</span>
                    })}
                </div>
            </Show>
            // A refusal of the switch itself, when the form is not drawn.
            <Show when=move || !show_form() && note.with(Option::is_some)>
                <div style=format!("padding: 0 0 14px; font-size: 12px; color: {RED}")>{move || note.get()}</div>
            </Show>
        </section>
    }
}

// -------------------------------------------------------------- Kept out

/// Why a pattern cannot be added, in the design's words; `None` when it can.
fn pattern_refusal(pattern: &str, list: &[String]) -> Option<&'static str> {
    if pattern.is_empty() {
        return Some(tr("Type a pattern first"));
    }
    if pattern.contains(char::is_whitespace) || pattern.contains("://") || pattern.contains('@') {
        return Some(tr(
            "Not added. A pattern is a host and a path, like github.com/acme/*. No https://, no user name, no spaces",
        ));
    }
    let shaped = pattern.split_once('/').is_some_and(|(host, path)| {
        !host.is_empty()
            && host
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '-')
            && !path.is_empty()
            && path.chars().all(|c| {
                c.is_ascii_lowercase()
                    || c.is_ascii_digit()
                    || matches!(c, '.' | '_' | '-' | '/' | '*')
            })
    });
    if !shaped {
        return Some(tr(
            "Not added. After the host comes a path, like github.com/acme/* for everything of one owner",
        ));
    }
    if list.iter().any(|p| p == pattern) {
        return Some(tr("Not added. This pattern is already in the list"));
    }
    None
}

#[component]
fn KeptOut(info: RwSignal<api::SettingsInfo>, reload: Callback<()>) -> impl IntoView {
    let new = RwSignal::new(String::new());
    // (is it a refusal, the sentence)
    let said = RwSignal::new(None::<(bool, String)>);
    let busy = RwSignal::new(false);
    let count = Memo::new(move |_| info.with(|i| i.deny.len()));

    // Every change sends the whole new list.
    let write = move |patterns: Vec<String>, done: String, clear: bool| {
        if busy.get_untracked() {
            return;
        }
        busy.set(true);
        let token = info.with_untracked(|i| i.token.clone());
        let body = json!({ "token": token, "patterns": patterns });
        leptos::task::spawn_local(async move {
            match api::post_json::<Value>("/api/settings/deny", &body).await {
                Ok(_) => {
                    said.set(Some((false, done)));
                    if clear {
                        new.set(String::new());
                    }
                }
                Err(failure) => said.set(Some((true, failure.sentence()))),
            }
            busy.set(false);
            reload.run(());
        });
    };
    let add = move || {
        let pattern = new.get_untracked().trim().to_lowercase();
        let list = info.with_untracked(|i| i.deny.clone());
        if let Some(why) = pattern_refusal(&pattern, &list) {
            said.set(Some((true, why.to_string())));
            return;
        }
        let done = tf(
            "Added. Sessions in {pattern} are no longer captured",
            &[("pattern", pattern.clone())],
        );
        let mut next = list;
        next.push(pattern);
        write(next, done, true);
    };

    // "Test an address": the server says whether a pattern of the list
    // refuses it.
    let testing = RwSignal::new(false);
    let address = RwSignal::new(String::new());
    let verdict = RwSignal::new(None::<Result<api::Refused, Failure>>);
    let on_address = move |ev| {
        let value = event_target_value(&ev);
        address.set(value.clone());
        verdict.set(None);
        set_timeout(
            move || {
                if address.get_untracked() != value || value.trim().is_empty() {
                    return;
                }
                leptos::task::spawn_local(async move {
                    let answer = api::get::<api::Refused>(&format!(
                        "/api/refused?address={}",
                        api::enc(&value)
                    ))
                    .await;
                    if address.get_untracked() == value {
                        verdict.set(Some(answer));
                    }
                });
            },
            Duration::from_millis(300),
        );
    };
    let verdict_line = move || {
        if address.with(|a| a.trim().is_empty()) {
            return Some(("#5C5D63", tr("Type an address").to_string()));
        }
        verdict.get().map(|answer| match answer {
            Err(failure) => (RED, failure.sentence()),
            Ok(r) => match r.key {
                None => ("#5C5D63", tr("Not a repository address").to_string()),
                Some(key) if r.refused => (
                    RED,
                    tf(
                        "{key} is refused, it matches {pattern}. Nothing from it is captured",
                        &[("key", key), ("pattern", r.pattern.unwrap_or_default())],
                    ),
                ),
                Some(key) => (GREEN, tf("{key} is allowed in this space", &[("key", key)])),
            },
        })
    };

    let ready = move || new.with(|n| !n.trim().is_empty());
    let message = move || match said.get() {
        Some((red, text)) => (if red { RED } else { GREEN }, text),
        None => {
            let n = count.get();
            let line = match n {
                0 => tr("Press Enter to add").to_string(),
                n => tn(
                    "{n} pattern. Press Enter to add|{n} patterns. Press Enter to add",
                    n as u64,
                ),
            };
            ("#85868C", line)
        }
    };
    let empty = move || count.get() == 0;

    view! {
        <section class="card" style="padding: 0 20px 16px">
            <div style="display: flex; align-items: flex-end; gap: 12px; padding: 16px 0 12px">
                <span style="flex: 1; display: flex; flex-direction: column; gap: 2px">
                    <span class="t3 mono" style="font-size: 12px">{tr("[ KEPT OUT OF THIS MEMORY ]")}</span>
                    <span class="t2" style="font-size: 12px">{tr("A session in one of these repositories is not captured at all. A star stands for anything")}</span>
                </span>
                <button type="button" class="t2" on:click=move |_| testing.update(|t| *t = !*t) style="font-size: 12px; white-space: nowrap">{tr("Test an address →")}</button>
            </div>
            <div style="border-radius: 10px; background: #0E0F11; overflow: hidden">
                <Show when=empty>
                    <div style="padding: 14px; display: flex; flex-direction: column; gap: 2px; border-bottom: 1px solid #1E1F23">
                        <span>{tr("Nothing is kept out")}</span>
                        <span class="t3" style="font-size: 12px">{tr("Every repository you open with an agent is remembered here. Add the ones that belong to another space, such as your employer’s")}</span>
                    </div>
                </Show>
                <div style="max-height: 252px; overflow: auto">
                    {move || {
                        info.with(|i| i.deny.clone())
                            .into_iter()
                            .enumerate()
                            .map(|(at, pattern)| {
                                let label = tf("Remove {pattern}", &[("pattern", pattern.clone())]);
                                let done = tf(
                                    "Removed. Sessions in {pattern} are captured again from now on",
                                    &[("pattern", pattern.clone())],
                                );
                                let remove = move |_| {
                                    let mut next = info.with_untracked(|i| i.deny.clone());
                                    if at < next.len() {
                                        next.remove(at);
                                        write(next, done.clone(), false);
                                    }
                                };
                                view! {
                                    <div class="row" style="display: flex; align-items: center; gap: 10px; height: 40px; padding: 0 8px 0 14px; border-bottom: 1px solid #1E1F23">
                                        <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="#85868C" stroke-width="1.8" stroke-linecap="round" aria-hidden="true" style="flex: none">
                                            <circle cx="12" cy="12" r="9"/>
                                            <path d="M5.6 5.6l12.8 12.8"/>
                                        </svg>
                                        <span class="mono" style="flex: 1; font-size: 12px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap">{pattern}</span>
                                        <button type="button" class="st-rm" aria-label=label on:click=remove>{tr("Remove")}</button>
                                    </div>
                                }
                            })
                            .collect_view()
                    }}
                </div>
                <div style="display: flex; align-items: center; gap: 10px; height: 44px; padding: 0 8px 0 14px">
                    <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="#85868C" stroke-width="1.8" stroke-linecap="round" aria-hidden="true" style="flex: none">
                        <path d="M12 5v14M5 12h14"/>
                    </svg>
                    <input
                        prop:value=move || new.get()
                        on:input=move |ev| {
                            new.set(event_target_value(&ev));
                            said.set(None);
                        }
                        on:keydown=move |ev: web_sys::KeyboardEvent| {
                            if ev.key() == "Enter" {
                                add();
                            }
                        }
                        placeholder=tr("Add a pattern, like github.com/acme/*")
                        aria-label=tr("A repository pattern to keep out")
                        spellcheck="false"
                        autocomplete="off"
                        style="flex: 1; min-width: 0; height: 32px; background: none; border: 0; outline: 0; color: #F2F2F3; font: 12px 'Geist Mono', ui-monospace, monospace"
                    />
                    <button
                        type="button"
                        class="btn"
                        disabled=move || busy.get()
                        on:click=move |_| add()
                        style=move || format!("height: 28px; font-size: 12px; {}", if ready() { "background: #F2F2F3; color: #0E0F11" } else { "opacity: .45" })
                    >
                        {tr("Keep out")}
                    </button>
                </div>
                <Show when=move || testing.get()>
                    <div style="display: flex; flex-direction: column; gap: 6px; padding: 8px 14px 12px; border-top: 1px solid #1E1F23">
                        <input
                            prop:value=move || address.get()
                            on:input=on_address
                            placeholder=tr("An address to test, like github.com/acme/api")
                            aria-label=tr("A repository address to test")
                            spellcheck="false"
                            autocomplete="off"
                            style="height: 32px; background: none; border: 0; outline: 0; color: #F2F2F3; font: 12px 'Geist Mono', ui-monospace, monospace"
                        />
                        {move || verdict_line().map(|(color, line)| view! {
                            <span style="display: flex; align-items: center; gap: 8px; font-size: 12px">
                                <span style=format!("width: 8px; height: 8px; border-radius: 2px; flex: none; background: {color}")></span>
                                <span>{line}</span>
                            </span>
                        })}
                    </div>
                </Show>
            </div>
            <span style=move || format!("display: block; padding-top: 10px; font-size: 12px; color: {}", message().0)>{move || message().1}</span>
        </section>
    }
}

// ------------------------------------------------------------- This page

#[component]
fn ThisPage() -> impl IntoView {
    let current = i18n::code();
    view! {
        <section class="card" style="padding: 0 20px">
            {head("[ THIS PAGE ]", "Only how this window looks. Nothing about memory changes")}
            <div style="display: grid; grid-template-columns: minmax(0, 1fr) auto; gap: 24px; align-items: center; padding: 14px 0; border-top: 1px solid #232428">
                <span style="display: flex; flex-direction: column; gap: 2px">
                    <span style="font-weight: 500">{tr("Interface language")}</span>
                    <span class="t3" style="font-size: 12px">{tr("Records keep the language they were written in")}</span>
                </span>
                <div role="group" aria-label=tr("Interface language") class="st-seg">
                    {i18n::LANGUAGES
                        .iter()
                        .map(|(code, name, _)| {
                            let (code, on) = (*code, *code == current);
                            view! {
                                <button type="button" aria-pressed=on.to_string() style=if on { SEG_ON } else { SEG_OFF } on:click=move |_| if !on { i18n::choose(code) }>{*name}</button>
                            }
                        })
                        .collect_view()}
                </div>
            </div>
            <div style="display: grid; grid-template-columns: minmax(0, 1fr) auto; gap: 24px; align-items: center; padding: 14px 0; border-top: 1px solid #232428">
                <span style="display: flex; flex-direction: column; gap: 2px">
                    <span style="font-weight: 500">{tr("Theme")}</span>
                    <span class="t3" style="font-size: 12px">{tr("System follows your computer")}</span>
                </span>
                <div role="group" aria-label=tr("Theme") class="st-seg" title=tr("not built yet")>
                    <button type="button" disabled title=tr("not built yet") aria-pressed="false" style=SEG_OFF>{tr("System")}</button>
                    <button type="button" disabled title=tr("not built yet") aria-pressed="true" style=SEG_ON>{tr("Dark")}</button>
                    <button type="button" disabled title=tr("not built yet") aria-pressed="false" style=SEG_OFF>{tr("Light")}</button>
                </div>
            </div>
        </section>
    }
}

// --------------------------------------------------------------- Quality

fn percent(part: u64, whole: u64) -> u64 {
    if whole == 0 { 0 } else { part * 100 / whole }
}

/// One coloured piece of a bar; its width is its count.
fn piece(count: u64, color: &'static str) -> impl IntoView {
    view! { <span style=format!("flex: {count}; border-radius: 2px; background: {color}")></span> }
}

#[component]
fn QualityCard() -> impl IntoView {
    let data = LocalResource::new(|| async { api::get::<api::Quality>("/api/quality").await });
    view! {
        <section class="card" style="padding: 0 20px 20px">
            {head("[ QUALITY ]", "The latest measurements on real sessions. Read only")}
            {move || data.get().map(|answer| match answer {
                Err(failure) => view! { <Failed failure=failure/> }.into_any(),
                Ok(q) => {
                    let (r, a) = (q.recall.clone(), q.audit.clone());
                    let audit_total = a.useful + a.noise + a.duplicate;
                    view! {
                        <div style="display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 12px">
                            <div style="padding: 14px; border-radius: 10px; background: #0E0F11; display: grid; grid-template-columns: minmax(0, 1fr) auto auto; gap: 6px 14px; align-content: start; font-variant-numeric: tabular-nums">
                                <span class="t3" style="font-size: 12px">{tr("Hook, ms")}</span>
                                <span class="t3" style="font-size: 12px">"p50"</span>
                                <span class="t3" style="font-size: 12px">"p95"</span>
                                {q.hook_ms
                                    .into_iter()
                                    .map(|h| view! {
                                        <span>{h.what}</span>
                                        <span>{format!("{:.1}", h.p50)}</span>
                                        <span>{format!("{:.1}", h.p95)}</span>
                                    })
                                    .collect_view()}
                            </div>
                            <div style="padding: 14px; border-radius: 10px; background: #0E0F11; display: flex; flex-direction: column; gap: 8px">
                                <span style="display: flex; justify-content: space-between">
                                    <span class="t3" style="font-size: 12px">{tn("Recall, {n} question|Recall, {n} questions", r.questions)}</span>
                                    <span style="font-weight: 600">{format!("{} %", percent(r.correct, r.questions))}</span>
                                </span>
                                <span aria-hidden="true" style="display: flex; gap: 2px; height: 8px">
                                    {piece(r.correct, GREEN)}
                                    {piece(r.partial, AMBER)}
                                    {piece(r.wrong, RED)}
                                    {piece(r.not_found, "#303136")}
                                </span>
                                <span style="display: grid; grid-template-columns: minmax(0, 1fr) auto; gap: 4px 12px; font-size: 12px">
                                    <span class="t2">{tr("Correct")}</span><span>{r.correct}</span>
                                    <span class="t2">{tr("Partial")}</span><span>{r.partial}</span>
                                    <span class="t2">{tr("Wrong")}</span><span>{r.wrong}</span>
                                    <span class="t2">{tr("Not found")}</span><span>{r.not_found}</span>
                                </span>
                            </div>
                            <div style="padding: 14px; border-radius: 10px; background: #0E0F11; display: flex; flex-direction: column; gap: 8px">
                                <span style="display: flex; justify-content: space-between">
                                    <span class="t3" style="font-size: 12px">{tn("Record audit, {n} record|Record audit, {n} records", a.records)}</span>
                                    <span style="font-weight: 600">{format!("{} %", percent(a.useful, audit_total))}</span>
                                </span>
                                <span aria-hidden="true" style="display: flex; gap: 2px; height: 8px">
                                    {piece(a.useful, GREEN)}
                                    {piece(a.noise, "#85868C")}
                                    {piece(a.duplicate, AMBER)}
                                </span>
                                <span style="display: grid; grid-template-columns: minmax(0, 1fr) auto; gap: 4px 12px; font-size: 12px">
                                    <span class="t2">{tr("Useful")}</span><span>{format!("{} %", percent(a.useful, audit_total))}</span>
                                    <span class="t2">{tr("Noise")}</span><span>{format!("{} %", percent(a.noise, audit_total))}</span>
                                    <span class="t2">{tr("Duplicate")}</span><span>{format!("{} %", percent(a.duplicate, audit_total))}</span>
                                </span>
                            </div>
                        </div>
                        <span class="t3" style="display: block; padding-top: 12px; font-size: 12px">{tf("Taken {taken}. {source}", &[("taken", q.taken), ("source", q.source)])}</span>
                    }
                    .into_any()
                }
            })}
        </section>
    }
}

// ----------------------------------------------------------------- About

#[component]
fn AboutCard() -> impl IntoView {
    let data = LocalResource::new(|| async { api::get::<api::About>("/api/about").await });
    view! {
        {move || data.get().map(|answer| match answer {
            Err(failure) => view! { <Failed failure=failure/> }.into_any(),
            Ok(a) => {
                let minutes = if a.idle_minutes == 0 { 30 } else { a.idle_minutes };
                view! {
                    <section class="card" style="padding: 16px 20px; display: flex; flex-wrap: wrap; align-items: center; gap: 8px 24px; font-size: 12px">
                        <span class="t3 mono">{tr("[ ABOUT ]")}</span>
                        <span><span class="t3">{tr("Version ")}</span><span class="mono">{format!("quipu {}", a.version)}</span></span>
                        <span><span class="t3">{tr("Data ")}</span><span class="mono">{a.data_dir}</span></span>
                        <span><span class="t3">{tr("This machine ")}</span><span class="mono">{a.machine}</span></span>
                        <span class="t3" style="margin-left: auto">{tn("This window closes itself after {n} minute unused|This window closes itself after {n} minutes unused", u64::from(minutes))}</span>
                    </section>
                }
                .into_any()
            }
        })}
    }
}
