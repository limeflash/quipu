//! What can be done to the chain of models from the page: try a model, switch
//! one off, make one main, add, change, remove and reorder. Each change is written
//! at once and the page asks again for what it shows.

use leptos::prelude::*;
use serde_json::json;

use crate::api;
use crate::app::{Screen, ctx};
use crate::i18n::{tf, tn, tr};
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
        self.busy.set(true);
        self.note.set(None);
        let token = self.chain.get_untracked().token;
        let body = json!({ "token": token, "items": items });
        leptos::task::spawn_local(async move {
            match api::post_json::<serde_json::Value>("/api/models/chain", &body).await {
                Ok(_) => {
                    // Read back first: the sliders go to what is in force
                    // when the page is free again.
                    self.load_chain().await;
                    self.note.set(Some((true, done)));
                }
                Err(failure) => self.note.set(Some((false, failure.sentence()))),
            }
            self.busy.set(false);
            self.refresh();
        });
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

    /// Writes another model at place `at`; the lines around it stay.
    fn replace(self, at: usize, item: serde_json::Value, done: String) {
        let mut items: Vec<serde_json::Value> = self
            .keeps()
            .into_iter()
            .map(|n| json!({ "keep": n }))
            .collect();
        if at >= items.len() {
            return;
        }
        items[at] = item;
        self.set_items(items, done);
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
fn kind_options(chosen: RwSignal<String>) -> impl IntoView {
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

const NOTE: &str = "display: flex; flex-direction: column; gap: 2px; font-size: 12px; line-height: 18px";

/// What to know of a model on this computer, while that kind is picked.
fn local_notes(ops: Ops, kind: RwSignal<String>) -> impl IntoView {
    let shared = ctx();
    move || {
        if kind.get() != LOCAL {
            return None;
        }
        let here = ops
            .available
            .get()
            .and_then(Result::ok)
            .map(|a| a.ollama_local);
        let missing = here.and_then(|here| match (here.live, here.models.is_empty()) {
            (false, _) => Some(tr(
                "Ollama does not answer on this computer (127.0.0.1:11434). Start it, or type a model's name.",
            )),
            (true, true) => Some(tr(
                "Ollama has no model on this computer yet. Get one with: ollama pull <model>",
            )),
            _ => None,
        });
        let full = ops
            .status
            .with(|s| matches!(s, Some(Ok(s)) if s.writer == "model"));
        Some(view! {
            <div style=NOTE>
                {missing.map(|text| view! { <span style="color: #F5C518">{text}</span> })}
                <span class="t2">{tr("Full records from local models were found less exact than those of larger ones.")}</span>
                {full.then(|| view! {
                    <span class="t2">
                        {tr("On this computer a local model is better used for search words only.")}" "
                        <button type="button" on:click=move |_| shared.go(Screen::Settings) style="color: #4C8DFF">{tr("Settings, Who writes the records →")}</button>
                    </span>
                })}
                <span class="t3">{tr("Nothing leaves this machine. Models that Ollama runs in its cloud are not accepted.")}</span>
                <span class="t3">{tr("What does not finish in time is tried again, then in smaller parts, and set aside after the third time in a row.")}</span>
            </div>
        })
    }
}

/// The chain while the space records without a model.
#[component]
pub fn Unused(ops: Ops) -> impl IntoView {
    let shared = ctx();
    view! {
        <div style="padding: 14px 16px; border-radius: 10px; background: #0E0F11; display: flex; flex-direction: column; gap: 6px">
            <span>{tr("Not used now: this space records without a model.")}" "<button type="button" class="t2" on:click=move |_| shared.go(Screen::Settings)>{tr("Settings, Who writes the records →")}</button></span>
            {move || ops.chain.with(|c| c.lines.iter().map(|l| view! { <span class="mono t3" style="font-size: 12px; overflow-wrap: anywhere">{l.text.clone()}</span> }).collect_view())}
        </div>
    }
}

/// One field of the forms: its name above it.
fn field(
    label: &'static str,
    grow: &'static str,
    style: &'static str,
    value: RwSignal<String>,
    placeholder: Signal<String>,
    list: &'static str,
    edited: impl Fn() + Copy + Send + Sync + 'static,
    key: impl Fn(web_sys::KeyboardEvent) + Copy + Send + Sync + 'static,
) -> impl IntoView {
    view! {
        <label class="t3" style=format!("flex: {grow}; display: flex; flex-direction: column; gap: 4px; font-size: 12px; min-width: 0")>
            {tr(label)}
            <input prop:value=move || value.get() on:input=move |ev| { value.set(event_target_value(&ev)); edited() } on:keydown=key list=(!list.is_empty()).then_some(list) placeholder=move || placeholder.get() spellcheck="false" autocomplete="off" style=style/>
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
const LIMIT_HELP: &str = "Empty for no limit. What is over it waits and is worked off later.";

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
                        {kind_options(kind)}
                    </select>
                </label>
                {field("Model", "2 1 150px", FIELD, model, example, "quipu-models", edited, |_| ())}
                <datalist id="quipu-models">{move || options(false)}</datalist>
                {field("Effort", "1 1 90px", FIELD, effort, Signal::derive(|| "think, low, high".to_string()), "quipu-efforts", edited, |_| ())}
                <datalist id="quipu-efforts">{move || options(true)}</datalist>
                {field("Most calls an hour", "1 1 110px", FIELD, hourly, no_limit, "", edited, |_| ())}
                {field("Most calls in 24 hours", "1 1 130px", FIELD, daily, no_limit, "", edited, |_| ())}
                {move || (kind.get() == LOCAL).then(|| field("Longest time for one request, in seconds (up to 600)", "0 1 340px", FIELD, timeout, Signal::derive(|| "180".to_string()), "", edited, |_| ()))}
                <button type="button" class="btn" disabled=move || ops.busy.get() on:click=add style="background: #F2F2F3; color: #0E0F11">{tr("Add a model")}</button>
            </div>
            {local_notes(ops, kind)}
            <span style=move || format!("font-size:12px;min-height:18px;color:{}", message().0)>{move || message().1}</span>
        </div>
    }
}

const EDIT_FIELD: &str = "box-sizing:border-box;height:32px;padding:0 10px;border:1px solid #303136;border-radius:8px;background:#17181B;color:#F2F2F3;font:12px 'Geist Mono',ui-monospace,monospace;outline:0;min-width:0";

/// The form under a model's row that changes it where it stands: the fields of
/// the form that adds one, filled with what the line holds, and the names its
/// provider offers as buttons. Enter saves, Esc cancels.
#[component]
pub fn EditForm(ops: Ops) -> impl IntoView {
    let name = ops.editing.get_untracked().unwrap_or_default();
    let line = ops
        .chain
        .with_untracked(|c| c.lines.iter().find(|l| l.name == name).cloned())
        .unwrap_or_default();
    let options = Options::of(&line.text);
    let kind = RwSignal::new(line.kind);
    let model = RwSignal::new(line.model);
    let effort = RwSignal::new(options.effort);
    let timeout = RwSignal::new(options.timeout);
    let wrong = RwSignal::new(None::<&'static str>);
    let save = move || {
        let Some(name) = ops.editing.get_untracked() else {
            return;
        };
        if ops.busy.get_untracked() {
            return;
        }
        let chain = ops.chain.get_untracked();
        let Some(at) = chain.lines.iter().position(|l| l.name == name) else {
            return;
        };
        let k = kind.get_untracked();
        let m = model.get_untracked().trim().to_string();
        // The limits are saved by their sliders and stay as they are here.
        let typed = Options {
            effort: effort.get_untracked().trim().to_string(),
            timeout: timeout.get_untracked().trim().to_string(),
            ..Options::of(&chain.lines[at].text)
        };
        if let Some(why) = refusal(&chain, &k, &m, &typed, Some(&name)) {
            wrong.set(Some(why));
            return;
        }
        ops.editing.set(None);
        ops.said.update(|said| said.retain(|(n, ..)| *n != name));
        let done = tf(
            "Changed to {model}. Try it with Probe",
            &[("model", format!("{k} {m}"))],
        );
        ops.replace(at, typed.item(&k, &m), done);
    };
    // The line as it is in the config now.
    let own = move || {
        let name = ops.editing.get()?;
        ops.chain
            .with(|c| c.lines.iter().find(|l| l.name == name).cloned())
    };
    let limit = move |daily: bool| {
        Signal::derive(move || {
            let options = own().map(|l| Options::of(&l.text)).unwrap_or_default();
            let text = if daily { options.daily } else { options.hourly };
            text.parse().unwrap_or(0)
        })
    };
    // A limit alone: the other words of the line stay, whatever is typed in
    // the fields above and not saved yet.
    let set_limit = move |daily: bool| {
        Callback::new(move |most: u64| {
            let Some(line) = untrack(own) else { return };
            let at = ops
                .chain
                .with_untracked(|c| c.lines.iter().position(|l| l.name == line.name));
            let mut options = Options::of(&line.text);
            *if daily { &mut options.daily } else { &mut options.hourly } = most.to_string();
            if let Some(at) = at {
                ops.replace(
                    at,
                    options.item(&line.kind, &line.model),
                    tr("Limit saved").to_string(),
                );
            }
        })
    };
    let key = move |ev: web_sys::KeyboardEvent| match ev.key().as_str() {
        "Enter" => save(),
        "Escape" => ops.editing.set(None),
        _ => {}
    };
    let edited = move || wrong.set(None);
    let offers = move || {
        let k = kind.get();
        let names = ops.offered(&k, false);
        (!names.is_empty()).then(|| {
            view! {
                <div style="display: flex; flex-wrap: wrap; align-items: center; gap: 6px">
                    <span class="t3" style="font-size: 12px">{tf("{provider} offers", &[("provider", crate::screens::models::provider(&k))])}</span>
                    {names.into_iter().map(|t| {
                        let (pick, shown) = (t.clone(), t.clone());
                        view! {
                            <button type="button" on:click=move |_| { model.set(pick.clone()); wrong.set(None) } style=move || format!("height:24px;padding:0 8px;border-radius:6px;font:12px 'Geist Mono',ui-monospace,monospace;transition:background .15s;{}", if model.get() == shown { "background:#F2F2F3;color:#0E0F11" } else { "background:#26272C;color:#C9CACE" })>{t}</button>
                        }
                    }).collect_view()}
                </div>
            }
        })
    };
    view! {
        <div class="fade edit-form" style="display: flex; flex-direction: column; gap: 10px; margin-top: -10px; padding: 6px 14px 14px 54px; border-radius: 0 0 10px 10px; background: #0E0F11">
            <div style="display: flex; flex-wrap: wrap; align-items: flex-end; gap: 8px; padding-top: 12px; border-top: 1px solid #232428">
                <label class="t3" style="display: flex; flex-direction: column; gap: 4px; font-size: 12px">
                    {tr("Kind")}
                    <select class="sel" style="height: 32px; background: #17181B; border: 1px solid #303136; border-radius: 8px" on:change=move |ev| { kind.set(event_target_value(&ev)); ops.look_again(&kind.get_untracked()); wrong.set(None) }>
                        {kind_options(kind)}
                    </select>
                </label>
                {field("Model", "2 1 150px", EDIT_FIELD, model, Signal::derive(String::new), "", edited, key)}
                {field("Effort", "1 1 90px", EDIT_FIELD, effort, Signal::derive(move || ops.offered(&kind.get(), true).join(", ")), "", edited, key)}
                {move || (kind.get() == LOCAL).then(|| field("Longest time for one request, in seconds (up to 600)", "0 1 340px", EDIT_FIELD, timeout, Signal::derive(|| "180".to_string()), "", edited, key))}
                <button type="button" class="btn" disabled=move || ops.busy.get() on:click=move |_| save() style="background: #F2F2F3; color: #0E0F11">{tr("Save")}</button>
                <button type="button" class="btn" on:click=move |_| ops.editing.set(None)>{tr("Cancel")}</button>
            </div>
            {offers}
            {local_notes(ops, kind)}
            <span style=move || format!("font-size:12px;color:{}", if wrong.get().is_some() { "#FF6B6B" } else { "#85868C" })>
                {move || wrong.get().unwrap_or_else(|| tr("Enter saves, Esc cancels. The change is written at once and the model keeps its place in the chain"))}
            </span>
            <Slider label="Most calls an hour" help=LIMIT_HELP scale=HOURLY saved=limit(false) busy=ops.busy save=set_limit(false)/>
            <Slider label="Most calls in 24 hours" help=LIMIT_HELP scale=DAILY saved=limit(true) busy=ops.busy save=set_limit(true)/>
            {move || ops.note.get().filter(|(ok, _)| !ok).map(|(_, text)| view! { <span role="alert" style="font-size: 12px; color: #FF6B6B">{text}</span> })}
        </div>
    }
}
