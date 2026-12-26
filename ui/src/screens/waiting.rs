//! What waits on the overview. The work that waits by plan stands in the
//! Capture card: how much, until when and why. None of it is a fault and none
//! asks for anything, so nothing there is red. Only what waits for the
//! person has a strip above the map.

use leptos::prelude::*;

use crate::api;
use crate::app::{Failed, Screen, Text, ctx};
use crate::fmt;
use crate::i18n::{tf, tn, tr};
use crate::screens::bits::{AMBER, command, square};

/// A time as a clock today, with its day otherwise.
fn when(iso: &str) -> String {
    let now = String::from(js_sys::Date::new_0().to_iso_string());
    if fmt::date(iso) == fmt::date(&now) {
        fmt::clock(iso)
    } else {
        fmt::date_time(iso)
    }
}

/// One kind of work that waits: how much of it, a line on it, and the
/// command that belongs to it.
struct Wait {
    n: u64,
    what: String,
    why: &'static str,
    command: Option<String>,
}

fn waits(queue: &api::Queue, imported: &api::ImportWaiting) -> Vec<Wait> {
    let mut all = Vec::new();
    if let Some(until) = &queue.goes_on {
        all.push(Wait {
            n: queue.events,
            what: tn("new event, until {time}|new events, until {time}", queue.events)
                .replace("{time}", &when(until)),
            why: match queue.limited {
                true => tr("The model rests until then, by your own limit"),
                false => tr("The next round of writing starts then"),
            },
            command: None,
        });
    }
    if queue.old_sessions > 0 {
        all.push(Wait {
            n: queue.old_sessions,
            what: tn(
                "old session from the import|old sessions from the import",
                queue.old_sessions,
            ),
            why: tr("They are read after live work, a part at a time. To stop it:"),
            command: Some(queue.old_sessions_stop.clone()),
        });
    }
    if imported.count > 0 {
        all.push(Wait {
            n: imported.count,
            what: tn(
                "imported record in another language|imported records in another language",
                imported.count,
            ),
            why: tr("Search does not find them yet. Ask your agent to translate them with"),
            command: Some(imported.command.clone()),
        });
    }
    all
}

/// The Capture card. It is drawn again only when its own numbers change.
#[component]
pub fn Capture() -> impl IntoView {
    let status = ctx().status;
    let imports = LocalResource::new(|| async {
        api::get::<api::ImportWaiting>("/api/import/waiting").await
    });
    let own = Memo::new(move |_| {
        status.with(|s| match s {
            Some(Ok(s)) => (s.queue.clone(), s.capture.clone(), s.problems.is_empty()),
            _ => Default::default(),
        })
    });
    let imported = Memo::new(move |_| imports.get());
    move || {
        let (queue, capture, sound) = own.get();
        let (imported, failed) = match imported.get() {
            Some(Ok(waiting)) => (waiting, None),
            Some(Err(failure)) => (api::ImportWaiting::default(), Some(failure)),
            None => Default::default(),
        };
        let waits = waits(&queue, &imported);
        // Said only when it is true: no problem is listed above, and no
        // session was set aside.
        let calm = !waits.is_empty() && sound && capture.parked == 0;
        let (big, line) = if calm {
            (
                tr("Waiting, as planned").to_string(),
                Some(tr("Nothing is broken and nothing is lost").to_string()),
            )
        } else if capture.waiting == 0 {
            (tr("Nothing waiting").to_string(), None)
        } else {
            (
                fmt::counted("{n} event waiting|{n} events waiting", capture.waiting as u64),
                capture.oldest_waiting_at.map(|t| tf("oldest {when}", &[("when", fmt::ago(&t))])),
            )
        };
        let list = waits.iter().map(|w| view! {
            <li><span class="ov-n">{fmt::count(w.n)}</span><div><p>{w.what.clone()}</p><p class="t2">{w.why}</p>{w.command.clone().map(command)}</div></li>
        });
        view! {
            <div class="card q ov-cap" class:ov-tall={waits.len() > 1}>
                <span class="t3 mono" style="font-size: 12px">{tr("[ CAPTURE ]")}</span>
                <span class="ov-b">{big}</span>
                {line.map(|line| view! { <span class="t2">{line}</span> })}
                {(capture.parked > 0).then(|| view! { <span class="t3">{fmt::counted("{n} session set aside|{n} sessions set aside", capture.parked as u64)}</span> })}
                {(!waits.is_empty()).then(|| view! { <ul class="ov-w">{list.collect_view()}</ul> })}
                {failed.map(|failure| view! { <Failed failure=failure/> })}
            </div>
        }
    }
}

/// The permissions that wait for an answer, shown while there are any.
#[component]
pub fn Asks() -> impl IntoView {
    let shared = ctx();
    let first = RwSignal::new(String::new());
    let asks = Memo::new(move |_| shared.asks.get());
    Effect::new(move |_| {
        if asks.get() == 0 {
            return;
        }
        leptos::task::spawn_local(async move {
            if let Ok(all) = api::get::<api::Permissions>("/api/permissions").await {
                let title = all.permissions.into_iter().find(|p| p.state == "waiting");
                first.try_set(title.map(|p| p.title).unwrap_or_default());
            }
        });
    });
    move || {
        let n = asks.get();
        (n > 0).then(|| {
            let title = first.get();
            let more = (n > 1).then(|| tn(", and {n} more|, and {n} more", n - 1));
            let named = (!title.is_empty()).then(|| view! { <Text text=title/>{more}". " });
            view! {
                <section class="card q ov-ask" aria-label=tr("Permissions")>
                    {square(AMBER, false)}
                    <div><b>{tn("{n} permission waits for your answer|{n} permissions wait for your answer", n)}</b><p class="t2">{named}{tr("Not in force until you allow it")}</p></div>
                    <button type="button" class="btn q-pri" on:click=move |_| shared.go(Screen::User)>{tr("Answer")}</button>
                </section>
            }
        })
    }
}
