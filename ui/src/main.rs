//! The window onto a Quipu space (docs/UI.md). `quipu ui` serves this
//! page and answers its requests; the page itself only reads.

mod api;
mod app;
mod fmt;
mod i18n;
mod pins;
mod screens;

fn main() {
    i18n::mark_document();
    leptos::mount::mount_to_body(app::App);
}
