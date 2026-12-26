//! The work that waits by plan, on the overview: captured events until a
//! limit or the next round, old sessions behind them, and imported records until they are translated.
//! None of it is a fault, so nothing here is red.

use leptos::prelude::*;

use crate::api;
use crate::app::{Failed, ctx};
use crate::fmt;
use crate::i18n::{tf, tn, tr};

/// A time as a clock today, with its day otherwise.
fn when(iso: &str) -> String {
    let now = String::from(js_sys::Date::new_0().to_iso_string());
    if fmt::date(iso) == fmt::date(&now) {
        fmt::clock(iso)
    } else {
        fmt::date_time(iso)
    }
}

fn row(lines: Vec<AnyView>) -> impl IntoView {
    view! {
        <div style="display: grid; grid-template-columns: 8px minmax(0, 1fr); gap: 12px; padding: 10px 0; border-top: 1px solid #232428">
            <span style="width: 8px; height: 8px; margin-top: 6px; border-radius: 2px; box-sizing: border-box; border: 1px solid #85868C"></span>
            <span style="display: flex; flex-direction: column; gap: 2px; min-width: 0; overflow-wrap: anywhere">{lines}</span>
        </div>
    }
}

fn queue_row(queue: &api::Queue) -> Option<impl IntoView + use<>> {
    let goes_on = queue.goes_on.as_ref()?;
    let text = if queue.limited {
        tn(
            "{n} captured event waits for the limit of your models. It goes on at {time}, while an agent is open.|{n} captured events wait for the limit of your models. It goes on at {time}, while an agent is open.",
            queue.events,
        )
    } else {
        tn(
            "{n} captured event waits for the next round at {time}.|{n} captured events wait for the next round at {time}.",
            queue.events,
        )
    }
    .replace("{time}", &when(goes_on));
    let since = queue
        .since
        .as_ref()
        .map(|t| tf("The oldest waits since {time}.", &[("time", when(t))]));
    Some(row(vec![
        view! { <span>{text}</span> }.into_any(),
        view! { <span class="t3" style="font-size: 12px">{tr("What was asked and answered is recorded already.")}" "{since}</span> }.into_any(),
    ]))
}

fn command(text: String) -> AnyView {
    view! { <code style="justify-self: start; align-self: flex-start; max-width: 100%; box-sizing: border-box; height: auto; white-space: normal; overflow-wrap: anywhere">{text}</code> }.into_any()
}

fn old_row(queue: &api::Queue) -> Option<impl IntoView + use<>> {
    (queue.old_sessions > 0).then(|| {
        let text = tn(
            "{n} old session waits behind live work.|{n} old sessions wait behind live work.",
            queue.old_sessions,
        );
        row(vec![
            view! { <span>{text}</span> }.into_any(),
            view! { <span class="t3" style="font-size: 12px">{tr("To stop:")}</span> }.into_any(),
            command(queue.old_sessions_stop.clone()),
        ])
    })
}

fn import_row(waiting: api::ImportWaiting) -> Option<impl IntoView> {
    (waiting.count > 0).then(|| {
        let text = tn(
            "{n} imported record is not in this space's language and waits for a translation. Search does not find it yet.|{n} imported records are not in this space's language and wait for a translation. Search does not find them yet.",
            waiting.count,
        );
        row(vec![
            view! { <span>{text}</span> }.into_any(),
            view! { <span class="t3" style="font-size: 12px">{tr("Ask your agent to translate the waiting imported records. It uses this command:")}</span> }.into_any(),
            command(waiting.command),
        ])
    })
}

/// Shown only while something waits.
#[component]
pub fn Waiting() -> impl IntoView {
    let status = ctx().status;
    let imports = LocalResource::new(|| async {
        api::get::<api::ImportWaiting>("/api/import/waiting").await
    });
    let queue = Memo::new(move |_| {
        status.with(|s| match s {
            Some(Ok(s)) => s.queue.clone(),
            _ => api::Queue::default(),
        })
    });
    move || {
        let (imported, failed) = match imports.get() {
            Some(Ok(waiting)) => (waiting, None),
            Some(Err(failure)) => (api::ImportWaiting::default(), Some(failure)),
            None => Default::default(),
        };
        let queue = queue.get();
        let any = queue.goes_on.is_some() || queue.old_sessions > 0 || imported.count > 0;
        view! {
            {failed.map(|failure| view! { <Failed failure=failure/> })}
            {any.then(|| view! {
                <section class="card" aria-label=tr("Waiting") style="padding: 16px 20px 6px; display: flex; flex-direction: column">
                    <span class="t3 mono" style="font-size: 12px; padding-bottom: 6px">{tr("[ WAITING ]")}</span>
                    {queue_row(&queue)}
                    {old_row(&queue)}
                    {import_row(imported)}
                </section>
            })}
        }
    }
}
