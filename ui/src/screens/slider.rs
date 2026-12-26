//! A number a person sets by hand: a slider, the value beside it in words,
//! and a field for the exact number. The default is marked under the track.
//!
//! The thumb rests on `stops` only; the field takes any number of the range.
//! A value is saved when the thumb or the key is let go, not on each step.

use leptos::prelude::*;

use crate::i18n::{tf, tr};

/// The keys that move a slider.
const MOVES: [&str; 8] = [
    "ArrowLeft",
    "ArrowRight",
    "ArrowUp",
    "ArrowDown",
    "PageUp",
    "PageDown",
    "Home",
    "End",
];

/// Where 0 has a meaning of its own (off, no limit) the empty field is 0 and
/// `empty` is what it shows.
#[derive(Clone, Copy)]
pub struct Scale {
    pub stops: &'static [u64],
    pub min: u64,
    pub max: u64,
    pub default: u64,
    pub empty: Option<&'static str>,
    /// The value in words, as shown and as read out.
    pub say: fn(u64) -> String,
    /// What the field counts: "characters".
    pub unit: &'static str,
}

impl Scale {
    /// The stop next to a value. 0 is a stop only where the list has it.
    fn at(&self, value: u64) -> usize {
        let exact = self.stops.iter().position(|s| *s == value);
        exact.unwrap_or_else(|| {
            let near = self.stops.iter().enumerate().filter(|(_, s)| **s != 0);
            near.min_by_key(|(_, s)| s.abs_diff(value))
                .map_or(0, |(at, _)| at)
        })
    }

    /// What was typed, as a value; `None` when it is not one of the range.
    fn typed(&self, text: &str) -> Option<u64> {
        let text = text.trim();
        if self.empty.is_some() && (text.is_empty() || text == "0") {
            return Some(0);
        }
        let value = text.parse().ok()?;
        (self.min..=self.max).contains(&value).then_some(value)
    }

    fn field(&self, value: u64) -> String {
        if value == 0 && self.empty.is_some() {
            String::new()
        } else {
            value.to_string()
        }
    }
}

/// `saved` is the value in force. While `busy` a save is on its way; when it
/// ends the slider shows what is in force, so a refused value never stays.
#[component]
pub fn Slider(
    label: &'static str,
    help: &'static str,
    scale: Scale,
    #[prop(into)] saved: Signal<u64>,
    #[prop(into)] busy: Signal<bool>,
    save: Callback<u64>,
) -> impl IntoView {
    let draft = RwSignal::new(saved.get_untracked());
    let text = RwSignal::new(scale.field(saved.get_untracked()));
    let wrong = RwSignal::new(false);
    // Moved and not saved yet: an answer that arrives leaves it alone. The
    // slider is never disabled for a save, or the keyboard would lose it.
    let moving = RwSignal::new(false);
    // Let go while another save was on its way.
    let later = RwSignal::new(false);
    // A key that moves the thumb is down: it is saved when it comes up.
    let holding = RwSignal::new(false);
    let show = move |value: u64| {
        draft.set(value);
        text.set(scale.field(value));
        wrong.set(false);
    };
    let commit = move || {
        if !moving.get_untracked() {
            return;
        }
        if busy.get_untracked() {
            later.set(true);
            return;
        }
        moving.set(false);
        let value = draft.get_untracked();
        if value != saved.get_untracked() {
            save.run(value);
        }
    };
    Effect::new(move |_| {
        let value = saved.get();
        if busy.get() {
            return;
        }
        if later.get_untracked() {
            later.set(false);
            commit();
        } else if !moving.get_untracked() {
            show(value);
        }
    });
    let stop_of = move |ev: &web_sys::Event| {
        let at = event_target_value(ev).parse().unwrap_or(0usize);
        scale.stops[at.min(scale.stops.len() - 1)]
    };
    let take_text = move || {
        // Leaving the field as it was is no change, also where the value in
        // force lies outside of what may be typed.
        if text.get_untracked() == scale.field(saved.get_untracked()) {
            wrong.set(false);
            return;
        }
        match scale.typed(&text.get_untracked()) {
            Some(value) => {
                show(value);
                moving.set(true);
                commit();
            }
            None => wrong.set(true),
        }
    };
    let last = scale.stops.len() - 1;
    let share = scale.at(scale.default) as f64 / last as f64;
    let name = tr(label);
    view! {
        <div class="sl">
            <div class="sl-head">
                <span class="sl-name">{name}</span>
                <span class="sl-value">{move || (scale.say)(draft.get())}</span>
            </div>
            <span class="t3" style="font-size: 12px">{tr(help)}</span>
            <div class="sl-row">
                <span class="sl-track">
                    <input
                        type="range"
                        min="0"
                        max=last
                        step="1"
                        aria-label=name
                        aria-valuetext=move || (scale.say)(draft.get())
                        prop:value=move || scale.at(draft.get()).to_string()
                        on:input=move |ev| { moving.set(true); show(stop_of(&ev)) }
                        on:change=move |_| if !holding.get_untracked() { commit() }
                        on:keydown=move |ev| if MOVES.contains(&ev.key().as_str()) { holding.set(true) }
                        on:keyup=move |_| if holding.get_untracked() { holding.set(false); commit() }
                        on:blur=move |_| { holding.set(false); commit() }
                    />
                    <span class="sl-mark" aria-hidden="true" style=format!("inset-inline-start: calc(5px + (100% - 10px) * {share:.4})")></span>
                    <span class="sl-word" aria-hidden="true" style=format!("inset-inline-start: calc(5px + (100% - 10px) * {share:.4}); {}", if share > 0.5 { "transform: translateX(calc(var(--sl-end) * -1))" } else { "" })>{tr("default")}</span>
                </span>
                <label class="sl-num">
                    <input
                        class="mono"
                        inputmode="numeric"
                        autocomplete="off"
                        aria-label=format!("{name}, {}", tr(scale.unit))
                        aria-invalid=move || wrong.get().to_string()
                        placeholder=scale.empty.map(tr)
                        prop:value=move || text.get()
                        on:input=move |ev| { text.set(event_target_value(&ev)); wrong.set(false) }
                        on:keydown=move |ev| if ev.key() == "Enter" { take_text() }
                        on:blur=move |_| take_text()
                    />
                    <span class="t3">{tr(scale.unit)}</span>
                </label>
            </div>
            {move || wrong.get().then(|| view! {
                <span role="alert" style="font-size: 12px; color: #FF6B6B">
                    {tf("Not saved. A number from {min} to {max}", &[("min", scale.min.to_string()), ("max", scale.max.to_string())])}
                </span>
            })}
        </div>
    }
}
