//! What can be done to the chain of models from the page: try a model, switch
//! one off, make one main, add, change, remove and reorder. Each change is written
//! at once and the page asks again for what it shows.

use leptos::prelude::*;
use serde_json::json;

use crate::api;
use crate::app::{Screen, ctx};
use crate::i18n::{tf, tn, tr};
use crate::screens::bits::{AMBER, RED, command, focus, square};
use crate::screens::slider::{Scale, Slider, Zero};

/// The shared state of the Models screen. All of it is `Copy`: signals.
#[derive(Clone, Copy)]
pub struct Ops {
    pub chain: RwSignal<api::ChainInfo>,
    /// What the last try or change said, per model name: (ok, text).
    pub said: RwSignal<Vec<(String, bool, String)>>,
    /// A request is on its way.
    pub busy: RwSignal<bool>,
    /// The models a probe is asking now, by name.
    pub trying: RwSignal<Vec<String>>,
    /// The probe on its way is the one for every model.
    pub probing_all: RwSignal<bool>,
    /// A sentence about the last change that is not about one model.
    pub note: RwSignal<Option<(bool, String)>>,
    /// Counts up when the models changed: the keys card asks again.
    pub version: RwSignal<u32>,
    /// The model whose line is open for a change, by name.
    pub editing: RwSignal<Option<String>>,
    /// What the open form would make of its row: the name, the effort, and
    /// whether the name is a new one.
    pub draft: RwSignal<Option<(String, String, bool)>>,
    /// The model whose line was changed last and has not been tried since.
    pub saved: RwSignal<Option<String>>,
    /// Takes the keyboard when the list of models is drawn anew: an id.
    pub hold: RwSignal<Option<String>>,
    /// The models whose provider's answer is shown, by name.
    pub raw_open: RwSignal<Vec<String>>,
    /// The names to pick from, asked once when the screen appears.
    available: LocalResource<Result<api::Available, api::Failure>>,
    /// The page's status, asked for again after a change. Taken from the
    /// context here, where there is one: a task that has waited has none.
    status: RwSignal<Option<Result<api::Status, api::Failure>>>,
}

impl Ops {
    pub fn new() -> Ops {
        let ops = Ops {
            chain: RwSignal::new(api::ChainInfo::default()),
            said: RwSignal::new(Vec::new()),
            busy: RwSignal::new(false),
            trying: RwSignal::new(Vec::new()),
            probing_all: RwSignal::new(false),
            note: RwSignal::new(None),
            version: RwSignal::new(0),
            editing: RwSignal::new(None),
            draft: RwSignal::new(None),
            saved: RwSignal::new(None),
            hold: RwSignal::new(None),
            raw_open: RwSignal::new(Vec::new()),
            available: LocalResource::new(|| async {
                api::get::<api::Available>("/api/models/available").await
            }),
            status: ctx().status,
        };
        ops.reload();
        ops
    }

    async fn load_chain(self) {
        match api::get::<api::ChainInfo>("/api/models/chain").await {
            Ok(chain) => self.chain.set(chain),
            Err(failure) => {
                web_sys::console::log_1(&format!("chain: {}", failure.sentence()).into())
            }
        }
    }

    pub fn reload(self) {
        leptos::task::spawn_local(self.load_chain());
    }

    /// Asks for the status now instead of at its next turn.
    fn refresh(self) {
        crate::app::ask_status(self.status);
        self.reload();
        self.version.update(|v| *v += 1);
    }

    /// Tries one model (`Some(name)`) or all of them.
    pub fn probe(self, model: Option<String>) {
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.note.set(None);
        self.saved.set(None);
        let chain = self.chain.get_untracked();
        self.probing_all.set(model.is_none());
        self.trying.set(match &model {
            Some(name) => vec![name.clone()],
            None => chain.lines.iter().map(|l| l.name.clone()).collect(),
        });
        let body = json!({ "token": chain.token, "model": model });
        leptos::task::spawn_local(async move {
            match api::post_json::<api::ProbeAnswer>("/api/models/probe", &body).await {
                Ok(answer) => self.said.update(|said| {
                    for r in answer.results {
                        said.retain(|(name, ..)| *name != r.model);
                        let text = if r.ok {
                            tf(
                                "Answered in {ms} ms ({input} tokens in, {output} out)",
                                &[
                                    ("ms", r.ms.unwrap_or(0).to_string()),
                                    ("input", r.input.unwrap_or(0).to_string()),
                                    ("output", r.output.unwrap_or(0).to_string()),
                                ],
                            )
                        } else {
                            crate::i18n::tr_dyn(
                                &r.said.unwrap_or_else(|| tr("did not answer").to_string()),
                            )
                        };
                        said.push((r.model, r.ok, text));
                    }
                }),
                Err(failure) => self.note.set(Some((false, failure.sentence()))),
            }
            self.trying.set(Vec::new());
            self.probing_all.set(false);
            self.busy.set(false);
            // Ollama may have been started for this try.
            self.available.refetch();
            self.refresh();
        });
    }

    pub fn switch(self, model: String, on: bool) {
        if self.busy.get_untracked() {
            return;
        }
        self.busy.set(true);
        self.note.set(None);
        let token = self.chain.get_untracked().token;
        let body = json!({ "token": token, "model": model, "on": on });
        leptos::task::spawn_local(async move {
            match api::post_json::<serde_json::Value>("/api/models/switch", &body).await {
                Ok(_) => self.note.set(Some((
                    true,
                    if on {
                        tr("Switched on").to_string()
                    } else {
                        tr("Switched off. It stays off until you switch it on").to_string()
                    },
                ))),
                Err(failure) => self.note.set(Some((false, failure.sentence()))),
            }
            self.busy.set(false);
            self.refresh();
        });
    }

    /// Writes the whole list: `items` in order, each `{"keep": n}` or a new model.
    /// `done` is what the line under the form says when it worked.
    pub fn set_items(self, items: Vec<serde_json::Value>, done: String) {
        if self.busy.get_untracked() {
            return;
        }
        leptos::task::spawn_local(async move {
            let answer = self.write(items).await;
            if answer.is_err() {
                self.hold.set(None);
            }
            self.note.set(Some(match answer {
                Ok(()) => (true, done),
                Err(failure) => (false, failure.sentence()),
            }));
        });
    }

    /// Writes the list and reads it back.
    async fn write(self, items: Vec<serde_json::Value>) -> Result<(), api::Failure> {
        self.busy.set(true);
        self.note.set(None);
        let token = self.chain.get_untracked().token;
        let body = json!({ "token": token, "items": items });
        let answer = api::post_json::<serde_json::Value>("/api/models/chain", &body).await;
        self.load_chain().await;
        self.busy.set(false);
        self.refresh();
        answer.map(|_| ())
    }

    /// Closes the form of a row; the keyboard goes back to its pencil.
    pub fn close(self) {
        if let Some(name) = self.editing.get_untracked() {
            self.editing.set(None);
            focus(format!("md-pen-{name}"));
        }
    }

    /// The line of `own` was written as `new`: its form closes.
    fn kept(self, own: &str, new: String) {
        self.said.update(|said| said.retain(|(n, ..)| n != own && *n != new));
        if self.editing.with_untracked(|e| e.as_deref() == Some(own)) {
            if own == new {
                self.close();
            } else {
                self.editing.set(None);
                self.hold.set(Some(format!("md-pen-{new}")));
            }
        }
        self.saved.set(Some(new));
    }

    /// The line numbers of the chain as they are now.
    fn keeps(self) -> Vec<usize> {
        self.chain
            .get_untracked()
            .lines
            .iter()
            .map(|l| l.index)
            .collect()
    }

    pub fn make_main(self, name: String) {
        let lines = self.chain.get_untracked().lines;
        let Some(first) = lines.iter().find(|l| l.name == name) else {
            return;
        };
        let mut items = vec![json!({ "keep": first.index })];
        items.extend(
            lines
                .iter()
                .filter(|l| l.name != name)
                .map(|l| json!({ "keep": l.index })),
        );
        self.set_items(
            items,
            tf(
                "Order changed. {model} is the main model now",
                &[("model", first.model.clone())],
            ),
        );
    }

    /// Moves the line at place `at` of the chain one place up or down.
    pub fn move_by(self, at: usize, up: bool) {
        let mut order = self.keeps();
        let to = if up { at.checked_sub(1) } else { Some(at + 1) };
        let Some(to) = to.filter(|t| *t < order.len()) else {
            return;
        };
        order.swap(at, to);
        self.set_items(
            order.into_iter().map(|n| json!({ "keep": n })).collect(),
            tr("Order changed").to_string(),
        );
    }

    pub fn remove(self, at: usize) {
        let mut order = self.keeps();
        if at >= order.len() {
            return;
        }
        order.remove(at);
        self.set_items(
            order.into_iter().map(|n| json!({ "keep": n })).collect(),
            tr("Removed").to_string(),
        );
    }

    /// A model on this computer: Ollama may have been started since the page
    /// asked for its list.
    fn look_again(self, kind: &str) {
        if kind == LOCAL {
            self.available.refetch();
        }
    }

    /// What the provider of `kind` offers: model names, or effort words.
    fn offered(self, kind: &str, efforts: bool) -> Vec<String> {
        self.available
            .get()
            .and_then(Result::ok)
            .map(|a| match (kind, efforts) {
                ("claude", false) => a.claude.models,
                ("codex", false) => a.codex.models,
                ("opencode", false) => a.opencode.models,
                (LOCAL, false) => a.ollama_local.models,
                (_, false) => a.ollama.models,
                ("claude", true) => a.efforts.claude,
                ("codex", true) => a.efforts.codex,
                ("opencode", true) => a.efforts.opencode,
                (LOCAL, true) => a.efforts.ollama_local,
                (_, true) => a.efforts.ollama,
            })
            .unwrap_or_default()
    }

    fn add(self, item: serde_json::Value) {
        let mut items: Vec<serde_json::Value> = self
            .keeps()
            .into_iter()
            .map(|n| json!({ "keep": n }))
            .collect();
        items.push(item);
        self.set_items(
            items,
            tr("Added at the end of the chain. Try it with Probe").to_string(),
        );
    }
}

const FIELD: &str = "box-sizing:border-box;height:32px;padding:0 10px;border:1px solid #303136;border-radius:8px;background:#0E0F11;color:#F2F2F3;font:12px 'Geist Mono',ui-monospace,monospace;outline:0;min-width:0";

/// The kinds of model, as a `backend` line names them.
const KINDS: [&str; 5] = ["ollama", LOCAL, "opencode", "claude", "codex"];
/// Ollama running on this computer.
const LOCAL: &str = "ollama-local";

/// The kinds to pick from. The one on this computer is told in words.
fn kind_options(chosen: Signal<String>) -> impl IntoView {
    KINDS
        .into_iter()
        .map(|k| {
            let shown = if k == LOCAL {
                tr("Ollama on this computer")
            } else {
                k
            };
            view! { <option value=k selected=move || chosen.get() == k>{shown}</option> }
        })
        .collect_view()
}

/// What a line of the chain says besides its kind and model, as typed.
#[derive(Clone, Default)]
struct Options {
    effort: String,
    hourly: String,
    daily: String,
    /// Seconds, for a model on this computer.
    timeout: String,
}

impl Options {
    fn of(line: &str) -> Options {
        let mut options = Options::default();
        for word in line.split_whitespace().skip(2) {
            match word.split_once('=') {
                Some(("hourly", n)) => options.hourly = n.to_string(),
                Some(("daily", n)) => options.daily = n.to_string(),
                Some(("timeout", n)) => options.timeout = n.to_string(),
                Some(_) => {}
                None => options.effort = word.to_string(),
            }
        }
        options
    }

    /// The model as the server takes it. The numbers were checked before.
    fn item(&self, kind: &str, model: &str) -> serde_json::Value {
        let number = |text: &str| text.parse::<u64>().unwrap_or(0);
        let mut item = json!({
            "kind": kind,
            "model": model,
            "effort": self.effort,
            "hourly": number(&self.hourly),
            "daily": number(&self.daily),
        });
        if kind == LOCAL && !self.timeout.is_empty() {
            item["timeout"] = number(&self.timeout).into();
        }
        item
    }
}

/// What is wrong with a model to add or, with `own` (the name of the line
/// being changed), to save; `None` when it may go to the server (which checks
/// it again).
fn refusal(
    chain: &api::ChainInfo,
    kind: &str,
    model: &str,
    options: &Options,
    own: Option<&str>,
) -> Option<&'static str> {
    let name_ok = model
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b':' | b'/'));
    let name = format!("{kind}:{model}");
    let effort = &options.effort;
    let digits = |text: &str| text.bytes().all(|b| b.is_ascii_digit());
    let seconds = options.timeout.parse().unwrap_or(0);
    Some(if model.is_empty() {
        tr("Type a model name first")
    } else if !name_ok {
        if own.is_some() {
            tr("Not saved. A model name is letters, digits and . _ - : /")
        } else {
            tr("Not added. A model name is letters, digits and . _ - : /")
        }
    } else if !effort.is_empty() && !effort.bytes().all(|b| b.is_ascii_lowercase()) {
        if own.is_some() {
            tr("Not saved. Effort is one short word, like think or high")
        } else {
            tr("Not added. Effort is one short word, like think or high")
        }
    } else if !digits(&options.hourly) || !digits(&options.daily) {
        tr("Not saved. A limit is a number, or empty for no limit")
    } else if kind == LOCAL && !options.timeout.is_empty() && !(1..=600).contains(&seconds) {
        tr("Not saved. The longest time is 1 to 600 seconds, or empty for 180")
    } else if chain
        .lines
        .iter()
        .any(|l| l.name == name && Some(l.name.as_str()) != own)
    {
        if own.is_some() {
            tr("Not saved. This model is already in the chain")
        } else {
            tr("Not added. This model is already in the chain")
        }
    } else {
        return None;
    })
}

/// The effort that a line of the chain names, or nothing.
pub(crate) fn effort_of(line: &str) -> String {
    Options::of(line).effort
}

/// What to know of a model on this computer, while that kind is picked: what
/// is missing and the command for it, or that nothing leaves the machine.
fn local_notes(ops: Ops, kind: Signal<String>) -> impl IntoView {
    let shared = ctx();
    move || {
        if kind.get() != LOCAL {
            return None;
        }
        let here = ops.available.get().and_then(Result::ok).map(|a| a.ollama_local);
        let (color, text, then, todo) = match here.map(|here| (here.live, here.models.is_empty())) {
            Some((false, _)) => (RED, tr("Ollama does not answer on this computer"), tr("Start it, then press Probe"), Some("ollama serve")),
            Some((true, true)) => (AMBER, tr("Ollama has no models yet"), tr("Download one, and it appears here"), Some("ollama pull qwen3:8b")),
            _ => ("#3DDC6E", tr("Nothing leaves this machine"), tr("Your sessions are read here, without the internet. Models that Ollama runs in its cloud are not accepted"), None),
        };
        let full = ops
            .status
            .with(|s| matches!(s, Some(Ok(s)) if s.writer == "model"));
        Some(view! {
            <div class="q-line md-ln">
                {square(color, false)}
                <div>
                    <span>{text}</span>
                    <p class="t2">{then}</p>
                    {todo.map(|text| command(text.to_string()))}
                    {full.then(|| view! {
                        <p class="t3">
                            {tr("Full records from local models were found less exact than those of larger ones.")}" "
                            {tr("On this computer a local model is better used for search words only.")}" "
                            <button type="button" class="q-link" on:click=move |_| shared.go(Screen::Settings)>{tr("Settings, Who writes the records →")}</button>
                        </p>
                    })}
                    <p class="t3">{tr("What does not finish in time is tried again, then in smaller parts, and set aside after the third time in a row.")}</p>
                </div>
            </div>
        })
    }
}

/// The chain while the space records without a model: it is kept, and nothing
/// of it is asked.
#[component]
pub fn Unused(ops: Ops) -> impl IntoView {
    let shared = ctx();
    view! {
        <div class="md-calm">
            <div><b>{tr("Records are written without a model now")}</b><p class="t2">{tr("Nothing here is called or paid for. The list is kept in case you go back")}</p></div>
            <button type="button" class="q-link" on:click=move |_| shared.go(Screen::Settings)>{tr("Who writes the records")}</button>
        </div>
        <ol class="md-kept">
            {move || ops.chain.with(|c| c.lines.iter().enumerate().map(|(at, l)| {
                let effort = effort_of(&l.text);
                view! {
                    <li class="md-row md-off">
                        <div class="md-r">
                            <span class="md-n mono">{at + 1}</span>
                            <div class="md-w">
                                <div class="md-name"><span class="md-nm mono">{crate::screens::models::title(&l.kind, &l.model)}</span>{(!effort.is_empty()).then(|| view! { <span class="md-ef mono">{effort}</span> })}</div>
                                <div class="md-st t2">{square("#9A9BA1", true)}<span>{tr("Not used now")}</span></div>
                            </div>
                        </div>
                    </li>
                }
            }).collect_view())}
        </ol>
    }
}

/// One field of the form that adds a model: its name above it.
fn field(
    label: &'static str,
    grow: &'static str,
    value: RwSignal<String>,
    placeholder: Signal<String>,
    list: &'static str,
    edited: impl Fn() + Copy + Send + Sync + 'static,
) -> impl IntoView {
    view! {
        <label class="t3" style=format!("flex: {grow}; display: flex; flex-direction: column; gap: 4px; font-size: 12px; min-width: 0")>
            {tr(label)}
            <input prop:value=move || value.get() on:input=move |ev| { value.set(event_target_value(&ev)); edited() } list=(!list.is_empty()).then_some(list) placeholder=move || placeholder.get() spellcheck="false" autocomplete="off" style=FIELD/>
        </label>
    }
}

fn no_limit() -> String {
    tr("no limit").to_string()
}

fn short_limit(n: u64) -> String {
    if n == 0 { no_limit() } else { crate::fmt::count(n) }
}

const HOURLY: Scale = Scale {
    min: 1,
    top: 500,
    max: 10_000,
    default: 0,
    zero: Zero::Last,
    empty: no_limit,
    step: None,
    ticks: &[(1, false), (10, false), (100, true), (0, false)],
    short: short_limit,
    under: None,
    say: |n| match n {
        0 => tr("No limit").to_string(),
        n => tn("{n} call an hour|{n} calls an hour", n),
    },
    unit: "calls",
};
const DAILY: Scale = Scale {
    min: 1,
    top: 5000,
    max: 100_000,
    default: 0,
    zero: Zero::Last,
    empty: no_limit,
    step: None,
    ticks: &[(1, false), (50, false), (500, true), (0, false)],
    short: short_limit,
    under: None,
    say: |n| match n {
        0 => tr("No limit").to_string(),
        n => tn("{n} call in 24 hours|{n} calls in 24 hours", n),
    },
    unit: "calls",
};

/// The form that adds a model at the end of the chain, and the line that says
/// what the last change did. It sits at the foot of the chain's card.
#[component]
pub fn AddForm(ops: Ops) -> impl IntoView {
    let kind = RwSignal::new("ollama".to_string());
    let model = RwSignal::new(String::new());
    let effort = RwSignal::new(String::new());
    let hourly = RwSignal::new(String::new());
    let daily = RwSignal::new(String::new());
    let timeout = RwSignal::new(String::new());
    let edited = move || ops.note.set(None);
    let options = move |efforts: bool| {
        ops.offered(&kind.get(), efforts)
            .into_iter()
            .map(|name| view! { <option value=name></option> })
            .collect_view()
    };
    let example = Signal::derive(move || {
        match kind.get().as_str() {
            "claude" => "claude-sonnet-5-5",
            "codex" => "gpt-6.1-terra",
            LOCAL => "qwen3:8b",
            _ => "deepseek-v4.1-flash",
        }
        .to_string()
    });
    let no_limit = Signal::derive(|| tr("no limit").to_string());
    let add = move |_| {
        let text = |field: RwSignal<String>| field.get_untracked().trim().to_string();
        let (k, m) = (kind.get_untracked(), text(model));
        let typed = Options {
            effort: text(effort),
            hourly: text(hourly),
            daily: text(daily),
            timeout: text(timeout),
        };
        if let Some(why) = refusal(&ops.chain.get_untracked(), &k, &m, &typed, None) {
            ops.note.set(Some((false, why.to_string())));
            return;
        }
        ops.add(typed.item(&k, &m));
        for field in [model, effort, hourly, daily, timeout] {
            field.set(String::new());
        }
    };
    // The color and the words of the line under the form.
    let message = move || {
        if ops.busy.get() && ops.trying.with(|t| t.is_empty()) {
            ("#85868C", tr("Writing").to_string())
        } else if let Some((ok, text)) = ops.note.get() {
            (if ok { "#3DDC6E" } else { "#FF6B6B" }, text)
        } else if ops.chain.with(|c| c.lines.is_empty()) {
            (
                "#85868C",
                tr("The first model you add becomes the main one").to_string(),
            )
        } else {
            (
                "#85868C",
                tr("A new model goes to the end of the chain").to_string(),
            )
        }
    };
    view! {
        <div style="display: flex; flex-direction: column; gap: 8px; margin: 0 -20px -20px; padding: 16px 20px; border-top: 1px solid #232428; background: #131417; border-radius: 0 0 14px 14px">
            <div style="display: flex; flex-wrap: wrap; align-items: flex-end; gap: 8px">
                <label class="t3" style="display: flex; flex-direction: column; gap: 4px; font-size: 12px">
                    {tr("Kind")}
                    <select class="sel" style="height: 32px; background: #0E0F11; border: 1px solid #303136; border-radius: 8px" on:change=move |ev| { kind.set(event_target_value(&ev)); ops.look_again(&kind.get_untracked()); edited() }>
                        {kind_options(kind.into())}
                    </select>
                </label>
                {field("Model", "2 1 150px", model, example, "quipu-models", edited)}
                <datalist id="quipu-models">{move || options(false)}</datalist>
                {field("Effort", "1 1 90px", effort, Signal::derive(|| "think, low, high".to_string()), "quipu-efforts", edited)}
                <datalist id="quipu-efforts">{move || options(true)}</datalist>
                {field("Most calls an hour", "1 1 110px", hourly, no_limit, "", edited)}
                {field("Most calls in 24 hours", "1 1 130px", daily, no_limit, "", edited)}
                {move || (kind.get() == LOCAL).then(|| field("Longest time for one request, in seconds (up to 600)", "0 1 340px", timeout, Signal::derive(|| "180".to_string()), "", edited))}
                <button type="button" class="btn" disabled=move || ops.busy.get() on:click=add style="background: #F2F2F3; color: #0E0F11">{tr("Add a model")}</button>
            </div>
            <div class="q">{local_notes(ops, kind.into())}</div>
            <span style=move || format!("font-size:12px;min-height:18px;color:{}", message().0)>{move || message().1}</span>
        </div>
    }
}

const SECONDS: Scale = Scale {
    min: 1,
    top: 600,
    max: 600,
    default: 180,
    zero: Zero::None,
    empty: || "180".to_string(),
    step: None,
    ticks: &[(1, false), (10, false), (180, false)],
    short: lasting,
    under: None,
    say: lasting,
    unit: "seconds",
};

/// `40 s`, `3 min`, `1 min 30 s`.
fn lasting(seconds: u64) -> String {
    let part = |form, n: u64| tf(form, &[("n", n.to_string())]);
    match (seconds / 60, seconds % 60) {
        (0, s) => part("{n} s", s),
        (m, 0) => part("{n} min", m),
        (m, s) => format!("{} {}", part("{n} min", m), part("{n} s", s)),
    }
}

/// A model as its form holds it. Nothing of it is written before Save.
#[derive(Clone, Default, PartialEq)]
struct Draft {
    kind: String,
    model: String,
    effort: String,
    /// 0 is no limit.
    hourly: u64,
    daily: u64,
    seconds: u64,
}

impl Draft {
    fn of(line: &api::ChainLine) -> Draft {
        let options = Options::of(&line.text);
        let number = |text: &str| text.parse().unwrap_or(0);
        Draft {
            kind: line.kind.clone(),
            model: line.model.clone(),
            hourly: number(&options.hourly),
            daily: number(&options.daily),
            seconds: options.timeout.parse().unwrap_or(SECONDS.default),
            effort: options.effort,
        }
    }

    fn options(&self) -> Options {
        let number = |n: u64| if n == 0 { String::new() } else { n.to_string() };
        Options {
            effort: self.effort.clone(),
            hourly: number(self.hourly),
            daily: number(self.daily),
            timeout: if self.seconds == SECONDS.default { String::new() } else { self.seconds.to_string() },
        }
    }

    /// What differs from the line as it stands, by name.
    fn changed(&self, line: &Draft) -> Vec<&'static str> {
        [
            (self.kind != line.kind, "kind"),
            (self.model.trim() != line.model, "model"),
            (self.effort != line.effort, "effort"),
            (self.hourly != line.hourly, "calls an hour"),
            (self.daily != line.daily, "calls in 24 hours"),
            (self.kind == LOCAL && self.seconds != line.seconds, "longest request"),
        ]
        .into_iter()
        .filter_map(|(differs, what)| differs.then_some(what))
        .collect()
    }
}

/// The names to show of those a provider offers: the ones that hold what is
/// typed, else the first few. The chosen one is always among them.
fn few(names: &[String], chosen: &str, typed: bool, all: bool) -> Vec<String> {
    if typed {
        let part = chosen.to_lowercase();
        return names.iter().filter(|n| n.to_lowercase().contains(&part)).cloned().collect();
    }
    let mut shown: Vec<String> = names.iter().take(if all { names.len() } else { FEW }).cloned().collect();
    if names.iter().any(|n| n == chosen) && !shown.iter().any(|n| n == chosen) {
        shown.pop();
        shown.push(chosen.to_string());
    }
    shown
}
const FEW: usize = 5;

/// The form in a model's row that changes it where it stands. The row shows
/// the name as it will be; one Save writes all of it. Enter saves, Esc
/// cancels.
#[component]
pub fn EditForm(ops: Ops) -> impl IntoView {
    let name = ops.editing.get_untracked().unwrap_or_default();
    let line = ops
        .chain
        .with_untracked(|c| c.lines.iter().find(|l| l.name == name).cloned())
        .unwrap_or_default();
    let name = StoredValue::new(name);
    let base = StoredValue::new(Draft::of(&line));
    let draft = RwSignal::new(base.get_value());
    let kind = Memo::new(move |_| draft.with(|d| d.kind.clone()));
    let model = Memo::new(move |_| draft.with(|d| d.model.trim().to_string()));
    let effort = Memo::new(move |_| draft.with(|d| d.effort.clone()));
    let what = Memo::new(move |_| base.with_value(|base| draft.with(|d| d.changed(base))));
    let wrong = RwSignal::new(None::<String>);
    // A number in the field of a slider that it does not take.
    let bad = [RwSignal::new(false), RwSignal::new(false), RwSignal::new(false)];
    let set = move |change: &dyn Fn(&mut Draft)| {
        draft.update(change);
        wrong.set(None);
    };
    // The row above shows the name as it will be.
    Effect::new(move |_| {
        let named = what.with(|w| w.iter().any(|w| matches!(*w, "kind" | "model")));
        draft.with(|d| {
            let model = if d.model.trim().is_empty() { "…" } else { d.model.trim() };
            ops.draft.set(Some((crate::screens::models::title(&d.kind, model), d.effort.clone(), named)));
        });
    });
    on_cleanup(move || ops.draft.set(None));

    let still = move || {
        what.with(Vec::is_empty)
            || model.with(String::is_empty)
            || bad.iter().any(|b| b.get())
            || ops.busy.get()
    };
    let save = move || {
        if untrack(still) {
            return;
        }
        let own = name.get_value();
        let chain = ops.chain.get_untracked();
        let Some(at) = chain.lines.iter().position(|l| l.name == own) else {
            return;
        };
        let (d, m) = (draft.get_untracked(), model.get_untracked());
        let options = d.options();
        if let Some(why) = refusal(&chain, &d.kind, &m, &options, Some(&own)) {
            wrong.set(Some(why.to_string()));
            return;
        }
        let mut items: Vec<serde_json::Value> = chain.lines.iter().map(|l| json!({ "keep": l.index })).collect();
        items[at] = options.item(&d.kind, &m);
        wrong.set(None);
        leptos::task::spawn_local(async move {
            match ops.write(items).await {
                Ok(()) => ops.kept(&own, format!("{}:{m}", d.kind)),
                // The form stays as it is, to be tried again.
                Err(failure) => {
                    wrong.try_set(Some(tf("Not saved: {why}", &[("why", failure.sentence())])));
                }
            }
        });
    };
    let pick_kind = move |ev: web_sys::Event| {
        let k = event_target_value(&ev);
        ops.look_again(&k);
        bad[2].set(false);
        // The model and the effort stay where the other kind has them too.
        let (names, words) = untrack(|| (ops.offered(&k, false), ops.offered(&k, true)));
        set(&|d| {
            if base.with_value(|b| b.kind == k) {
                d.model = base.with_value(|b| b.model.clone());
            } else if !names.contains(&d.model) {
                d.model = names.first().cloned().unwrap_or_default();
            }
            if !words.contains(&d.effort) {
                d.effort = String::new();
            }
            d.kind = k.clone();
        });
    };

    let all = RwSignal::new(false);
    let names = Memo::new(move |_| ops.offered(&kind.get(), false));
    let typed = Memo::new(move |_| {
        let own = base.with_value(|b| b.model.clone());
        model.with(|m| !m.is_empty() && *m != own && names.with(|n| !n.contains(m)))
    });
    let shown = Memo::new(move |_| names.with(|n| model.with(|m| few(n, m, typed.get(), all.get()))));
    let more = move || names.with(Vec::len).saturating_sub(FEW);
    let words = Memo::new(move |_| {
        let mut words = vec![String::new()];
        words.extend(ops.offered(&kind.get(), true));
        let own = effort.get();
        if !words.contains(&own) {
            words.push(own);
        }
        words
    });
    let number = move |of: fn(&Draft) -> u64| Signal::derive(move || draft.with(of));
    let idle = Signal::derive(|| false);
    let foot = move || {
        if ops.busy.get() && ops.trying.with(Vec::is_empty) {
            return tr("Saving…").to_string();
        }
        what.with(|w| match w.as_slice() {
            [] => tr("Nothing is saved until you press Save").to_string(),
            w => tf("Changed: {what}", &[("what", w.iter().map(|w| tr(w)).collect::<Vec<_>>().join(", "))]),
        })
    };
    view! {
        <form class="md-f q-in" on:submit=move |ev| { ev.prevent_default(); save() } on:keydown=move |ev| if ev.key() == "Escape" { ev.prevent_default(); ops.close() }>
            <div class="md-g" class:md-long=move || words.with(|w| w.len() > 4)>
                <label class="md-l">
                    {tr("Kind")}
                    <span class="md-sel">
                        <select on:change=pick_kind>
                            {kind_options(kind.into())}
                        </select>
                        {crate::screens::bits::chevron()}
                    </span>
                </label>
                <label class="md-l">
                    {tr("Model")}
                    <input id="md-model" class="mono" prop:value=move || draft.with(|d| d.model.clone()) on:input=move |ev| { let text = event_target_value(&ev); set(&|d| d.model = text.clone()) } spellcheck="false" autocomplete="off" aria-invalid=move || wrong.with(Option::is_some).to_string()/>
                </label>
                <div class="md-l">
                    <span id="md-effort">{tr("Effort")}</span>
                    <div class="md-seg" role="group" aria-labelledby="md-effort">
                        <For each=move || words.get() key=|w| w.clone() children=move |word: String| {
                            let (own, pick) = (word.clone(), word.clone());
                            view! { <button type="button" aria-pressed=move || effort.with(|e| *e == own).to_string() on:click=move |_| set(&|d| d.effort = pick.clone())>{if word.is_empty() { tr("default").to_string() } else { word }}</button> }
                        }/>
                    </div>
                </div>
            </div>
            <Show when=move || !shown.with(Vec::is_empty)>
                <div class="md-sug">
                    <span class="t3">{move || crate::screens::models::provider(&kind.get())}</span>
                    <For each=move || shown.get() key=|n| n.clone() children=move |own: String| {
                        let (is, pick) = (own.clone(), own.clone());
                        view! { <button type="button" class="mono" aria-pressed=move || model.with(|m| *m == is).to_string() on:click=move |_| set(&|d| d.model = pick.clone())>{own}</button> }
                    }/>
                    {move || (!typed.get() && more() > 0).then(|| view! { <button type="button" class="md-mr" aria-expanded=move || all.get().to_string() on:click=move |_| all.update(|a| *a = !*a)>{move || if all.get() { tr("Show fewer").to_string() } else { tf("{n} more", &[("n", more().to_string())]) }}</button> })}
                </div>
            </Show>
            {move || (typed.get() && shown.with(Vec::is_empty) && !names.with(Vec::is_empty)).then(|| view! { <p class="t2 md-no">{tr("No offered model has this name. It is saved as you typed it")}</p> })}
            {local_notes(ops, kind.into())}
            <div class="md-lim">
                {move || (kind.get() == LOCAL).then(|| view! { <Slider label="Longest request" help="" scale=SECONDS saved=number(|d| d.seconds) busy=idle bad=bad[2] save=Callback::new(move |n| set(&|d| d.seconds = n))/> })}
                <Slider label="Most calls an hour" help="" scale=HOURLY saved=number(|d| d.hourly) busy=idle bad=bad[0] save=Callback::new(move |n| set(&|d| d.hourly = n))/>
                <Slider label="Most calls in 24 hours" help="" scale=DAILY saved=number(|d| d.daily) busy=idle bad=bad[1] save=Callback::new(move |n| set(&|d| d.daily = n))/>
            </div>
            {move || wrong.get().map(|why| view! { <p class="q-line q-bad" role="alert">{square(RED, false)}<span>{why}</span></p> })}
            <div class="md-ft">
                <span role="status" class:md-ch=move || !what.with(Vec::is_empty)>{foot}</span>
                <button type="button" class="btn" on:click=move |_| ops.close()>{tr("Cancel")}</button>
                <button type="submit" class="btn q-pri" disabled=still>{tr("Save")}</button>
            </div>
        </form>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(kind: &str, model: &str, rest: &str) -> api::ChainLine {
        api::ChainLine {
            text: format!("{kind} {model} {rest}"),
            kind: kind.into(),
            model: model.into(),
            name: format!("{kind}:{model}"),
            ..api::ChainLine::default()
        }
    }

    #[test]
    fn a_line_goes_through_its_form_unchanged() {
        let own = Draft::of(&line("codex", "gpt-x", "low hourly=20 daily=100"));
        assert_eq!((own.effort.as_str(), own.hourly, own.daily), ("low", 20, 100));
        assert!(own.changed(&own).is_empty());
        assert_eq!(
            own.options().item("codex", "gpt-x"),
            json!({ "kind": "codex", "model": "gpt-x", "effort": "low", "hourly": 20, "daily": 100 })
        );
        let local = Draft::of(&line(LOCAL, "small:8b", "timeout=300"));
        assert_eq!(local.options().item(LOCAL, "small:8b")["timeout"], 300);
        let mut other = local.clone();
        (other.model, other.seconds) = ("small:4b ".into(), 180);
        assert_eq!(other.changed(&local), ["model", "longest request"]);
        assert!(other.options().item(LOCAL, "small:4b").get("timeout").is_none());
    }

    #[test]
    fn a_few_names_are_offered_and_the_chosen_one_is_among_them() {
        let names: Vec<String> = (1..=8).map(|n| format!("m{n}")).collect();
        assert_eq!(few(&names, "m2", false, false), ["m1", "m2", "m3", "m4", "m5"]);
        assert_eq!(few(&names, "m7", false, false), ["m1", "m2", "m3", "m4", "m7"]);
        assert_eq!(few(&names, "m7", false, true).len(), 8);
        assert_eq!(few(&names, "M", true, false).len(), 8);
        assert_eq!(few(&names, "m8", true, false), ["m8"]);
        assert!(few(&names, "other", true, false).is_empty());
    }
}
