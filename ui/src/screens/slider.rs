//! A number a person sets by hand: a slider with the values it passes under
//! its track, and a field for the exact number.
//!
//! The thumb rests on round values only; the field takes any number of the
//! range. A value is saved when the thumb or the key is let go, not on each
//! step.

use leptos::prelude::*;

use crate::i18n::{rtl, tf, tr};

/// Where 0, which has a meaning of its own (off, no limit), lies on the track.
#[derive(Clone, Copy, PartialEq)]
pub enum Zero {
    /// 0 is no value; an empty field is the default.
    None,
    First,
    Last,
}

/// The room on the track that 0 has for itself.
const APART: f64 = 0.14;
/// The steps of the input under the track.
const FINE: f64 = 1000.0;

#[derive(Clone, Copy)]
pub struct Scale {
    pub min: u64,
    /// The end of the track.
    pub top: u64,
    /// The most that the field takes.
    pub max: u64,
    pub default: u64,
    pub zero: Zero,
    /// What the empty field shows.
    pub empty: fn() -> String,
    /// Steps of the same size; else they grow with the value.
    pub step: Option<u64>,
    /// The values named under the track, and whether a narrow one leaves the
    /// name out.
    pub ticks: &'static [(u64, bool)],
    /// The value in words, as read out.
    pub say: fn(u64) -> String,
    /// The value in short, for the names under the track and over the thumb.
    pub short: fn(u64) -> String,
    /// The line under the name, where the field does not say it all.
    pub under: Option<fn(u64) -> String>,
    /// What the field counts: "characters".
    pub unit: &'static str,
}

/// The step around a value, where steps grow.
fn grown(value: u64) -> u64 {
    match value {
        0..20 => 1,
        20..100 => 5,
        100..400 => 10,
        400..1000 => 30,
        _ => 60,
    }
}

impl Scale {
    /// How far along the track a value lies, 0 to 1.
    fn place(&self, value: u64) -> f64 {
        if value == 0 && self.zero != Zero::None {
            return if self.zero == Zero::Last { 1.0 } else { 0.0 };
        }
        let value = value.clamp(self.min, self.top) as f64;
        let (min, top) = (self.min as f64, self.top as f64);
        let along = if self.step.is_some() {
            (value - min) / (top - min)
        } else {
            (value / min).ln() / (top / min).ln()
        };
        match self.zero {
            Zero::None => along,
            Zero::First => APART + along * (1.0 - APART),
            Zero::Last => along * (1.0 - APART),
        }
    }

    /// The round value at a place of the track.
    fn at(&self, place: f64) -> u64 {
        let half = APART / 2.0;
        let along = match self.zero {
            Zero::First if place < half => return 0,
            Zero::Last if place > 1.0 - half => return 0,
            Zero::First => (place - APART) / (1.0 - APART),
            Zero::Last => place / (1.0 - APART),
            Zero::None => place,
        }
        .clamp(0.0, 1.0);
        let (min, top) = (self.min as f64, self.top as f64);
        let value = if self.step.is_some() {
            min + along * (top - min)
        } else {
            min * (top / min).powf(along)
        };
        let step = self.step.unwrap_or_else(|| grown(value.round() as u64)) as f64;
        (((value / step).round() * step) as u64).clamp(self.min, self.top)
    }

    /// The next value up or down.
    fn next(&self, value: u64, up: bool) -> u64 {
        if value == 0 && self.zero != Zero::None {
            return match (self.zero, up) {
                (Zero::First, true) => self.min,
                (Zero::Last, false) => self.top,
                _ => 0,
            };
        }
        if up && value >= self.top {
            return if self.zero == Zero::Last { 0 } else { self.top };
        }
        if !up && value <= self.min {
            return if self.zero == Zero::First { 0 } else { self.min };
        }
        let from = if up { value } else { value - 1 };
        let step = self.step.unwrap_or_else(|| grown(from));
        let next = (from / step + u64::from(up)) * step;
        next.clamp(self.min, self.top)
    }

    /// Where a key takes a value; `None` for a key that moves nothing.
    fn moved(&self, value: u64, key: &str, rtl: bool) -> Option<u64> {
        let many = |up| (0..5).fold(value, |v, _| self.next(v, up));
        Some(match key {
            "ArrowUp" => self.next(value, true),
            "ArrowDown" => self.next(value, false),
            "ArrowRight" => self.next(value, !rtl),
            "ArrowLeft" => self.next(value, rtl),
            "PageUp" => many(true),
            "PageDown" => many(false),
            "Home" if self.zero == Zero::First => 0,
            "Home" => self.min,
            "End" if self.zero == Zero::Last => 0,
            "End" => self.top,
            _ => return None,
        })
    }

    /// What was typed, as a value; `None` when it is not one of the range.
    fn typed(&self, text: &str) -> Option<u64> {
        let text: String = text.chars().filter(|c| !c.is_whitespace() && *c != ',').collect();
        if text.is_empty() {
            return Some(self.default);
        }
        let value = text.parse().ok()?;
        if value == 0 && self.zero != Zero::None {
            return Some(0);
        }
        (self.min..=self.max).contains(&value).then_some(value)
    }

    fn field(&self, value: u64) -> String {
        if value == 0 && self.zero != Zero::None {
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
    /// Empty for none.
    help: &'static str,
    scale: Scale,
    #[prop(into)] saved: Signal<u64>,
    #[prop(into)] busy: Signal<bool>,
    save: Callback<u64>,
    /// Set while the field holds what is not saved, for a form around it.
    #[prop(optional)]
    bad: Option<RwSignal<bool>>,
) -> impl IntoView {
    let draft = RwSignal::new(saved.get_untracked());
    let text = RwSignal::new(scale.field(saved.get_untracked()));
    let wrong = bad.unwrap_or_else(|| RwSignal::new(false));
    // Moved and not saved yet: an answer that arrives leaves it alone. The
    // slider is never disabled for a save, or the keyboard would lose it.
    let moving = RwSignal::new(false);
    // Let go while another save was on its way.
    let later = RwSignal::new(false);
    // A key that moves the thumb is down: it is saved when it comes up.
    let holding = RwSignal::new(false);
    // The pointer holds the thumb: its value stands over it.
    let dragged = RwSignal::new(false);
    // The save on its way is this slider's own.
    let mine = RwSignal::new(false);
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
            mine.set(true);
            save.run(value);
        }
    };
    Effect::new(move |_| {
        let value = saved.get();
        if busy.get() {
            return;
        }
        mine.set(false);
        if later.get_untracked() {
            later.set(false);
            commit();
        } else if !moving.get_untracked() && draft.get_untracked() != value {
            show(value);
        }
    });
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
    let field_key = move |ev: web_sys::KeyboardEvent| match ev.key().as_str() {
        "Enter" => take_text(),
        "Escape" if text.get_untracked() != scale.field(saved.get_untracked()) => {
            ev.stop_propagation();
            show(saved.get_untracked());
        }
        _ => {}
    };
    let key = move |ev: web_sys::KeyboardEvent| {
        if let Some(value) = scale.moved(draft.get_untracked(), &ev.key(), rtl()) {
            ev.prevent_default();
            holding.set(true);
            moving.set(true);
            show(value);
        }
    };
    let fine = move || (scale.place(draft.get()) * FINE).round();
    // The browser moves the thumb where the pointer is: put it back on the
    // round value, also when that value stays the same.
    let drag = move |ev: web_sys::Event| {
        moving.set(true);
        let place = event_target_value(&ev).parse().unwrap_or(0.0) / FINE;
        show(scale.at(place));
        event_target::<web_sys::HtmlInputElement>(&ev).set_value(&untrack(fine).to_string());
    };
    let share = move || format!("{:.2}%", scale.place(draft.get()) * 100.0);
    let name = tr(label);
    let last = scale.ticks.len() - 1;
    let ticks = scale
        .ticks
        .iter()
        .enumerate()
        .map(|(k, &(value, spare))| {
            let default = value == scale.default;
            let end = k == last && scale.place(value) >= 1.0;
            let mut words = (scale.short)(value);
            if default {
                words = format!("{words} · {}", tr("default"));
            }
            view! {
                <span class="sl-k" class:sl-a=k == 0 class:sl-z=end class:sl-d=default class:sl-m=spare style=format!("inset-inline-start: {:.2}%", scale.place(value) * 100.0)><i></i><em>{words}</em></span>
            }
        })
        .collect_view();
    view! {
        <div class="sl" class:sl-drag=move || dragged.get()>
            <div class="sl-h">
                <span class="sl-n">{name}</span>
                {scale.under.map(|under| view! {
                    <span class="sl-w">{move || if busy.get() && mine.get() { tr("Saving…").to_string() } else { under(draft.get()) }}</span>
                })}
            </div>
            <div class="sl-t">
                <span class="sl-line"></span>
                <span class="sl-fill" style=move || format!("width: {}", share())></span>
                <span aria-hidden="true">{ticks}</span>
                <input
                    type="range"
                    min="0"
                    max=FINE
                    step="1"
                    aria-label=name
                    aria-valuetext=move || (scale.say)(draft.get())
                    prop:value=move || fine().to_string()
                    on:pointerdown=move |_| dragged.set(true)
                    on:pointerup=move |_| dragged.set(false)
                    on:pointercancel=move |_| dragged.set(false)
                    on:input=drag
                    on:change=move |_| { dragged.set(false); commit() }
                    on:keydown=key
                    on:keyup=move |_| if holding.get_untracked() { holding.set(false); commit() }
                    on:blur=move |_| { holding.set(false); dragged.set(false); commit() }
                />
                {move || dragged.get().then(|| view! { <b class="sl-b" aria-hidden="true" style=format!("inset-inline-start: {}", share())><span>{(scale.short)(draft.get())}</span></b> })}
            </div>
            <label class="sl-f">
                <input
                    class="mono"
                    inputmode="numeric"
                    autocomplete="off"
                    aria-label=format!("{name}, {}", tr(scale.unit))
                    aria-invalid=move || wrong.get().to_string()
                    placeholder=(scale.empty)()
                    prop:value=move || text.get()
                    on:input=move |ev| { text.set(event_target_value(&ev)); wrong.set(false) }
                    on:keydown=field_key
                    on:blur=move |_| take_text()
                />
                <span class="t2">{tr(scale.unit)}</span>
            </label>
            {(!help.is_empty()).then(|| view! { <p class="sl-note">{tr(help)}</p> })}
            {move || wrong.get().then(|| view! {
                <p class="sl-bad" role="alert">
                    {tf(
                        "From {min} to {max}. Not saved, it stays at: {value}",
                        &[
                            ("min", crate::fmt::count(scale.min)),
                            ("max", crate::fmt::count(scale.max)),
                            ("value", (scale.say)(saved.get()).to_lowercase()),
                        ],
                    )}
                </p>
            })}
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OFTEN: Scale = Scale {
        min: 1,
        top: 1440,
        max: 1440,
        default: 0,
        zero: Zero::First,
        empty: String::new,
        step: None,
        ticks: &[],
        say: |n| n.to_string(),
        short: |n| n.to_string(),
        under: None,
        unit: "",
    };
    const CALLS: Scale = Scale {
        top: 500,
        max: 10_000,
        zero: Zero::Last,
        ..OFTEN
    };

    #[test]
    fn a_value_comes_back_from_its_place_on_the_track() {
        let block = Scale { min: 3200, top: 9000, max: 9000, default: 3200, zero: Zero::None, step: Some(100), ..OFTEN };
        for (scale, values) in [
            (OFTEN, [0, 1, 10, 60, 1440]),
            (CALLS, [0, 1, 20, 100, 500]),
            (block, [3200, 5000, 7000, 8900, 9000]),
        ] {
            for value in values {
                assert_eq!(scale.at(scale.place(value)), value);
            }
        }
        // More than the track reaches stands at its end, not at "no limit".
        assert_eq!(CALLS.at(CALLS.place(2000)), 500);
    }

    #[test]
    fn keys_reach_every_end_and_stay_there() {
        let key = |scale: Scale, value, key| scale.moved(value, key, false).unwrap();
        assert_eq!(key(OFTEN, 0, "ArrowLeft"), 0);
        assert_eq!(key(OFTEN, 0, "ArrowRight"), 1);
        assert_eq!(key(OFTEN, 1, "ArrowLeft"), 0);
        assert_eq!(key(OFTEN, 1440, "ArrowRight"), 1440);
        assert_eq!(key(OFTEN, 17, "ArrowUp"), 18);
        assert_eq!(key(OFTEN, 25, "ArrowDown"), 20);
        assert_eq!(key(OFTEN, 20, "ArrowDown"), 19);
        assert_eq!(key(CALLS, 500, "ArrowRight"), 0);
        assert_eq!(key(CALLS, 0, "ArrowRight"), 0);
        assert_eq!(key(CALLS, 0, "ArrowLeft"), 500);
        assert_eq!((key(CALLS, 9, "Home"), key(CALLS, 9, "End")), (1, 0));
        assert_eq!(OFTEN.moved(5, "ArrowRight", true), Some(4));
        assert_eq!(OFTEN.moved(5, "a", false), None);
    }

    #[test]
    fn the_field_takes_only_numbers_of_the_range() {
        assert_eq!(OFTEN.typed(" 1,440 "), Some(1440));
        assert_eq!((OFTEN.typed(""), OFTEN.typed("0")), (Some(0), Some(0)));
        assert_eq!((OFTEN.typed("1441"), OFTEN.typed("ten")), (None, None));
        let seconds = Scale { max: 600, default: 180, zero: Zero::None, ..OFTEN };
        assert_eq!((seconds.typed(""), seconds.typed("0")), (Some(180), None));
    }
}
