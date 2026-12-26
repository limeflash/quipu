//! Small pieces that more than one screen draws.

use std::time::Duration;

use leptos::prelude::*;

pub const RED: &str = "#FF6B6B";
pub const AMBER: &str = "#F5C518";

/// Puts the keyboard on the element of this id, once it is drawn.
pub fn focus(id: String) {
    set_timeout(
        move || {
            let el = document().get_element_by_id(&id);
            if let Some(el) = el.as_ref().and_then(|e| wasm_bindgen::JsCast::dyn_ref::<web_sys::HtmlElement>(e)) {
                let _ = el.focus();
            }
        },
        Duration::from_millis(30),
    );
}

/// The arrow of something that opens; it turns with `aria-expanded`.
pub fn chevron() -> impl IntoView {
    view! {
        <svg class="q-chev" width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="#85868C" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 9l6 6 6-6"></path></svg>
    }
}

/// A square of a color, filled or hollow, that stands before a line.
pub fn square(color: &'static str, hollow: bool) -> impl IntoView {
    let look = if hollow { "border: 1.5px solid" } else { "background:" };
    view! { <span class="q-sq" aria-hidden="true" style=format!("{look} {color}")></span> }
}
