//! What can be done to the chain of models from the page: try a model, switch
//! one off, make one main, add, remove and reorder. Each change is written
//! at once and the page asks again for what it shows.

use leptos::prelude::*;
use serde_json::json;

use crate::api;
use crate::app::ctx;
use crate::i18n::{tf, tr};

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
            status: ctx().status,
        };
        ops.reload();
        ops
    }

    pub fn reload(self) {
        leptos::task::spawn_local(async move {
            match api::get::<api::ChainInfo>("/api/models/chain").await {
                Ok(chain) => self.chain.set(chain),
                Err(failure) => {
                    web_sys::console::log_1(&format!("chain: {}", failure.sentence()).into())
                }
            }
        });
    }

    /// Asks for the status now instead of at its next turn.
    fn refresh(self) {
        leptos::task::spawn_local(async move {
            let answer = api::get::<api::Status>("/api/status").await;
            self.status.set(Some(answer));
        });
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
                Ok(_) => self.note.set(Some((true, done))),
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

    fn add(self, kind: String, model: String, effort: String, hourly: u64) {
        let mut items: Vec<serde_json::Value> = self
            .keeps()
            .into_iter()
            .map(|n| json!({ "keep": n }))
            .collect();
        items.push(json!({ "kind": kind, "model": model, "effort": effort, "hourly": hourly }));
        self.set_items(
            items,
            tr("Added at the end of the chain. Try it with Probe").to_string(),
        );
    }
}

const FIELD: &str = "height:32px;padding:0 10px;border:1px solid #303136;border-radius:8px;background:#0E0F11;color:#F2F2F3;font:12px 'Geist Mono',ui-monospace,monospace;outline:0;min-width:0";

/// What is wrong with a model to add, in the design's words; `None` when it
/// may go to the server (which checks it again).
fn refusal(
    chain: &api::ChainInfo,
    kind: &str,
    model: &str,
    effort: &str,
    hourly: &str,
) -> Option<&'static str> {
    let name_ok = model
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b':' | b'/'));
    let name = format!("{kind}:{model}");
    Some(if model.is_empty() {
        tr("Type a model name first")
    } else if !name_ok {
        tr("Not added. A model name is letters, digits and . _ - : /")
    } else if !effort.is_empty() && !effort.bytes().all(|b| b.is_ascii_lowercase()) {
        tr("Not added. Effort is one short word, like think or high")
    } else if !hourly.is_empty() && !hourly.bytes().all(|b| b.is_ascii_digit()) {
        tr("Not added. Calls per hour is a number, or empty for no limit")
    } else if chain.lines.iter().any(|l| l.name == name) {
        tr("Not added. This model is already in the chain")
    } else {
        return None;
    })
}

/// The form that adds a model at the end of the chain, and the line that says
/// what the last change did. It sits at the foot of the chain's card.
#[component]
pub fn AddForm(ops: Ops) -> impl IntoView {
    let kind = RwSignal::new("ollama".to_string());
    let model = RwSignal::new(String::new());
    let effort = RwSignal::new(String::new());
    let hourly = RwSignal::new(String::new());
    let edited = move || ops.note.set(None);
    // The names to pick from, asked once when the form appears.
    let available =
        LocalResource::new(|| async { api::get::<api::Available>("/api/models/available").await });
    let options = move |efforts: bool| {
        let k = kind.get();
        available
            .get()
            .and_then(Result::ok)
            .map(|a| match (k.as_str(), efforts) {
                ("claude", false) => a.claude.models,
                ("codex", false) => a.codex.models,
                ("opencode", false) => a.opencode.models,
                (_, false) => a.ollama.models,
                ("claude", true) => a.efforts.claude,
                ("codex", true) => a.efforts.codex,
                ("opencode", true) => a.efforts.opencode,
                (_, true) => a.efforts.ollama,
            })
            .unwrap_or_default()
            .into_iter()
            .map(|name| view! { <option value=name></option> })
            .collect_view()
    };
    let example = move || match kind.get().as_str() {
        "claude" => "claude-sonnet-5-5",
        "codex" => "gpt-6.1-terra",
        _ => "deepseek-v4.1-flash",
    };
    let add = move |_| {
        let k = kind.get_untracked();
        let m = model.get_untracked().trim().to_string();
        let e = effort.get_untracked().trim().to_string();
        let l = hourly.get_untracked().trim().to_string();
        if let Some(why) = refusal(&ops.chain.get_untracked(), &k, &m, &e, &l) {
            ops.note.set(Some((false, why.to_string())));
            return;
        }
        ops.add(k, m, e, l.parse().unwrap_or(0));
        model.set(String::new());
        effort.set(String::new());
        hourly.set(String::new());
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
            <div class="wrap-narrow" style="display: flex; align-items: flex-end; gap: 8px">
                <label class="t3" style="display: flex; flex-direction: column; gap: 4px; font-size: 12px">
                    {tr("Kind")}
                    <select class="sel" style="height: 32px; background: #0E0F11; border: 1px solid #303136; border-radius: 8px" on:change=move |ev| { kind.set(event_target_value(&ev)); edited() }>
                        <option value="ollama">"ollama"</option>
                        <option value="opencode">"opencode"</option>
                        <option value="claude">"claude"</option>
                        <option value="codex">"codex"</option>
                    </select>
                </label>
                <label class="t3" style="flex: 2; display: flex; flex-direction: column; gap: 4px; font-size: 12px">
                    {tr("Model")}
                    <input prop:value=move || model.get() on:input=move |ev| { model.set(event_target_value(&ev)); edited() } list="quipu-models" placeholder=example spellcheck="false" autocomplete="off" style=FIELD/>
                    <datalist id="quipu-models">{move || options(false)}</datalist>
                </label>
                <label class="t3" style="flex: 1; display: flex; flex-direction: column; gap: 4px; font-size: 12px">
                    {tr("Effort")}
                    <input prop:value=move || effort.get() on:input=move |ev| { effort.set(event_target_value(&ev)); edited() } list="quipu-efforts" placeholder="think, low, high" spellcheck="false" autocomplete="off" style=FIELD/>
                    <datalist id="quipu-efforts">{move || options(true)}</datalist>
                </label>
                <label class="t3" style="flex: 1; display: flex; flex-direction: column; gap: 4px; font-size: 12px">
                    {tr("Calls per hour")}
                    <input prop:value=move || hourly.get() on:input=move |ev| { hourly.set(event_target_value(&ev)); edited() } placeholder=tr("no limit") spellcheck="false" autocomplete="off" style=FIELD/>
                </label>
                <button type="button" class="btn" disabled=move || ops.busy.get() on:click=add style="background: #F2F2F3; color: #0E0F11">{tr("Add a model")}</button>
            </div>
            <span style=move || format!("font-size:12px;min-height:18px;color:{}", message().0)>{move || message().1}</span>
        </div>
    }
}
