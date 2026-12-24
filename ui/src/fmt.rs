//! How values are worded on a page.

use crate::i18n::{tf, tn, tr};

/// Milliseconds since 1970 of `2026-11-24T09:12:40Z`; `None` if unreadable.
pub fn millis(iso: &str) -> Option<f64> {
    let ms = js_sys::Date::parse(iso);
    (!ms.is_nan()).then_some(ms)
}

/// `1,284`.
pub fn count(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// A count and its noun like [`tn`], the number written as [`count`] does.
pub fn counted(forms: &'static str, n: u64) -> String {
    let text = tn(forms, n);
    if n < 1_000 {
        text
    } else {
        text.replacen(&n.to_string(), &count(n), 1)
    }
}

/// `11.2 MB`, `640 kB`, `3.4 GB`: a size on disk.
pub fn bytes(n: f64) -> String {
    const KB: f64 = 1024.0;
    match n {
        n if n < KB => format!("{} B", n.max(0.0) as u64),
        n if n < KB * KB => format!("{} kB", (n / KB).round() as u64),
        n if n < KB * KB * KB => format!("{:.1} MB", n / (KB * KB)),
        _ => format!("{:.1} GB", n / (KB * KB * KB)),
    }
}

/// `4.9 M`, `168 k`, `940`.
pub fn tokens(n: u64) -> String {
    match n {
        0..1_000 => n.to_string(),
        1_000..1_000_000 => format!("{} k", n / 1_000),
        _ => format!("{:.1} M", n as f64 / 1_000_000.0),
    }
}

/// How long ago a time was: `just now`, `12 min ago`, `3 h ago`,
/// `yesterday`, `4 days ago`, `2 weeks ago`, then the date.
pub fn ago(iso: &str) -> String {
    let Some(then) = millis(iso) else {
        return String::new();
    };
    let secs = ((js_sys::Date::now() - then) / 1000.0).max(0.0) as u64;
    match secs {
        0..60 => tr("just now").to_string(),
        60..3_600 => tf("{n} min ago", &[("n", (secs / 60).to_string())]),
        3_600..86_400 => tf("{n} h ago", &[("n", (secs / 3_600).to_string())]),
        86_400..172_800 => tr("yesterday").to_string(),
        172_800..1_209_600 => tn("{n} day ago|{n} days ago", secs / 86_400),
        1_209_600..5_184_000 => tn("{n} week ago|{n} weeks ago", secs / 604_800),
        _ => date(iso),
    }
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// `24 Nov`, in the viewer's zone.
pub fn date(iso: &str) -> String {
    let Some(ms) = millis(iso) else {
        return String::new();
    };
    let d = js_sys::Date::new(&ms.into());
    format!(
        "{} {}",
        d.get_date(),
        tr(MONTHS[d.get_month() as usize % 12])
    )
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Day {
    Today,
    Yesterday,
    Other,
}

/// Which day a time is on, in the viewer's zone.
pub fn day_of(iso: &str) -> Day {
    let Some(ms) = millis(iso) else {
        return Day::Other;
    };
    let day = |d: &js_sys::Date| (d.get_full_year(), d.get_month(), d.get_date());
    let then = day(&js_sys::Date::new(&ms.into()));
    // From noon, so that a day of 23 or 25 hours is still one day.
    let noon = js_sys::Date::new_0();
    noon.set_hours(12);
    let before = js_sys::Date::new(&(noon.get_time() - 86_400_000.0).into());
    if then == day(&noon) {
        Day::Today
    } else if then == day(&before) {
        Day::Yesterday
    } else {
        Day::Other
    }
}

/// Whether a record's last day (`YYYY-MM-DD`) is before the viewer's today.
pub fn ended(until: &str) -> bool {
    let d = js_sys::Date::new_0();
    let today = format!("{:04}-{:02}-{:02}", d.get_full_year(), d.get_month() + 1, d.get_date());
    !until.is_empty() && until < today.as_str()
}

/// `09:40`, in the viewer's zone.
pub fn clock(iso: &str) -> String {
    let Some(ms) = millis(iso) else {
        return String::new();
    };
    let d = js_sys::Date::new(&ms.into());
    format!("{:02}:{:02}", d.get_hours(), d.get_minutes())
}

/// `24 Nov, 09:40`.
pub fn date_time(iso: &str) -> String {
    format!("{}, {}", date(iso), clock(iso))
}

/// `41 min`, `2 h 05 min` between two times; empty if either is unreadable.
pub fn span(from: &str, to: &str) -> String {
    let (Some(a), Some(b)) = (millis(from), millis(to)) else {
        return String::new();
    };
    let mins = ((b - a) / 60_000.0).max(0.0) as u64;
    match mins {
        0 => tr("under a minute").to_string(),
        1..60 => tf("{n} min", &[("n", mins.to_string())]),
        _ => tf(
            "{h} h {m} min",
            &[
                ("h", (mins / 60).to_string()),
                ("m", format!("{:02}", mins % 60)),
            ],
        ),
    }
}

/// The last part of `host/owner/repo`; `no project` for an empty key;
/// `about you` for the user scope.
pub fn project(key: &str) -> String {
    match key {
        "" => tr("no project").to_string(),
        "@user" => tr("about you").to_string(),
        _ => key.rsplit('/').next().unwrap_or(key).to_string(),
    }
}

/// `this machine`, or `machine 5a17` for another one. Names for machines
/// come with sync.
pub fn machine(id: &str, this: &str) -> String {
    if id == this && !id.is_empty() {
        tr("this machine").to_string()
    } else {
        tf(
            "machine {id}",
            &[("id", id.get(..4).unwrap_or(id).to_string())],
        )
    }
}

/// The name of a machine with the mark of its platform before it, when
/// the platform is known: the Apple mark for a Mac, the four panes for
/// Windows.
#[leptos::component]
pub fn MachineName(id: String) -> impl leptos::IntoView {
    use leptos::prelude::*;
    let shared = crate::app::ctx();
    let mark_id = id.clone();
    let mark = move || {
        let os = shared.platform(&mark_id)?;
        let (path, label) = match os.as_str() {
            "macos" => (
                "M16.4 12.7c0-2.5 2-3.7 2.1-3.8-1.2-1.7-2.9-1.9-3.5-1.9-1.5-.2-2.9.9-3.7.9-.8 0-1.9-.9-3.2-.8-1.6 0-3.1 1-4 2.4-1.7 3-.4 7.4 1.2 9.8.8 1.2 1.8 2.5 3 2.4 1.2 0 1.7-.8 3.1-.8 1.5 0 1.9.8 3.2.8 1.3 0 2.2-1.2 3-2.4.9-1.4 1.3-2.7 1.3-2.8 0 0-2.5-1-2.5-3.8zM14 5.4c.7-.8 1.1-1.9 1-3-1 0-2.1.7-2.8 1.5-.6.7-1.2 1.8-1 2.9 1.1.1 2.1-.6 2.8-1.4z",
                "macOS",
            ),
            "windows" => ("M3 5.5l7.5-1v7H3zM11.5 4.3L21 3v8.5h-9.5zM3 12.5h7.5v7L3 18.5zM11.5 12.5H21V21l-9.5-1.3z", "Windows"),
            _ => return None,
        };
        Some(view! {
            <svg role="img" aria-label=label width="11" height="11" viewBox="0 0 24 24" fill="currentColor" style="flex: none; opacity: .8"><title>{label}</title><path d=path/></svg>
        })
    };
    view! {
        <span style="display: inline-flex; align-items: center; gap: 4px; white-space: nowrap">{mark}{move || machine(&id, &shared.machine())}</span>
    }
}

/// The color a kind of record is drawn in.
pub fn kind_color(kind: &str) -> &'static str {
    match kind {
        "decision" => "#4C8DFF",
        "architecture" => "#9B6BFF",
        "bugfix" => "#FF4D5E",
        "feature" => "#3DDC6E",
        "refactor" => "#A1A1AA",
        "config" => "#F5C518",
        "pattern" => "#F2468E",
        "discovery" => "#22C7D9",
        "learning" => "#FF8A3D",
        "preference" | "user_fact" => "#E2A85A",
        _ => "#85868C",
    }
}

/// A kind as a person reads it: `user_fact` → `fact about you`.
pub fn kind_name(kind: &str) -> String {
    match kind {
        "preference" => tr("rule").to_string(),
        "user_fact" => tr("fact about you").to_string(),
        "decision" => tr("decision").to_string(),
        "architecture" => tr("architecture").to_string(),
        "bugfix" => tr("bugfix").to_string(),
        "feature" => tr("feature").to_string(),
        "refactor" => tr("refactor").to_string(),
        "config" => tr("config").to_string(),
        "pattern" => tr("pattern").to_string(),
        "discovery" => tr("discovery").to_string(),
        "learning" => tr("learning").to_string(),
        _ => kind.replace('_', " "),
    }
}

/// A session's line of title: its goal, else `Session of 24 Nov, 09:40`.
pub fn session_title(session: &crate::api::Session) -> String {
    session
        .summary
        .as_ref()
        .and_then(|s| s.goal.first().cloned())
        .unwrap_or_else(|| {
            tf(
                "Session of {when}",
                &[("when", date_time(session.first_at.as_deref().unwrap_or("")))],
            )
        })
}

/// The mark, the word and the color of a session's state.
pub fn session_state(state: &str) -> (&'static str, &'static str, &'static str) {
    match state {
        "running" => ("●", tr("live"), "#3DDC6E"),
        "waiting" => ("○", tr("waiting"), "#F5C518"),
        "unfinished" => ("○", tr("turn not ended"), "#85868C"),
        "parked" => ("×", tr("set aside"), "#FF6B6B"),
        _ => ("●", tr("done"), "#85868C"),
    }
}

/// A piece of a record's text.
#[derive(Debug, Clone, PartialEq)]
pub enum Piece {
    Plain(String),
    /// Between backquotes.
    Code(String),
    /// `[SECRET:kind]`: where a secret was removed.
    Secret(String),
    /// A word of the search, to highlight.
    Hit(String),
}

/// Splits text into plain runs, backquoted spans, removed secrets and, when
/// `words` is not empty, the places those words occur (case ignored).
/// Record text is data: it is only ever shown through these pieces, as text.
pub fn pieces(text: &str, words: &[String]) -> Vec<Piece> {
    let mut out = Vec::new();
    let plain = |run: &str, out: &mut Vec<Piece>| {
        let lower = run.to_lowercase();
        let mut at = 0;
        while at < run.len() {
            let next = words
                .iter()
                .filter(|w| !w.is_empty())
                .filter_map(|w| lower[at..].find(w.as_str()).map(|i| (at + i, w.len())))
                .min();
            match next {
                Some((start, len))
                    if run.is_char_boundary(start) && run.is_char_boundary(start + len) =>
                {
                    if start > at {
                        out.push(Piece::Plain(run[at..start].to_string()));
                    }
                    out.push(Piece::Hit(run[start..start + len].to_string()));
                    at = start + len;
                }
                _ => {
                    out.push(Piece::Plain(run[at..].to_string()));
                    break;
                }
            }
        }
    };
    let mut rest = text;
    while !rest.is_empty() {
        let tick = rest.find('`');
        let secret = rest.find("[SECRET:");
        match (tick, secret) {
            (Some(t), s) if s.is_none_or(|s| t < s) => match rest[t + 1..].find('`') {
                Some(len) => {
                    plain(&rest[..t], &mut out);
                    out.push(Piece::Code(rest[t + 1..t + 1 + len].to_string()));
                    rest = &rest[t + len + 2..];
                }
                None => {
                    plain(rest, &mut out);
                    break;
                }
            },
            (_, Some(s)) => match rest[s..].find(']') {
                Some(len) => {
                    plain(&rest[..s], &mut out);
                    out.push(Piece::Secret(rest[s + 8..s + len].to_string()));
                    rest = &rest[s + len + 1..];
                }
                None => {
                    plain(rest, &mut out);
                    break;
                }
            },
            _ => {
                plain(rest, &mut out);
                break;
            }
        }
    }
    out
}

/// A model's place in the chain, as the server words it (`main`, `backup 2`),
/// in the page's language.
pub fn role(role: &str) -> String {
    if role == "main" {
        crate::i18n::tr("main").to_string()
    } else if let Some(n) = role.strip_prefix("backup ") {
        crate::i18n::tf("backup {n}", &[("n", n.to_string())])
    } else {
        role.to_string()
    }
}

/// What the server says about why a model is out, in the page's language
/// where the words are its own.
pub fn model_detail(detail: &str) -> String {
    if detail == "switched off by hand" {
        crate::i18n::tr("switched off by hand").to_string()
    } else {
        detail.to_string()
    }
}
