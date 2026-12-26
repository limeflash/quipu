//! Simplified Chinese, in parts: one file for the sidebar and shared words and one for
//! each screen, each a table of `(English text, Simplified Chinese text)`. A text that
//! is in none of them shows in English. Keep the `{name}` parts of a text as
//! they are.

mod choices;
mod core;
mod memory;
mod models;
mod settings;
mod shell;
mod storage;

pub const PARTS: &[&[(&str, &str)]] = &[
    choices::TABLE,
    core::TABLE,
    memory::TABLE,
    models::TABLE,
    settings::TABLE,
    shell::TABLE,
    storage::TABLE,
];
