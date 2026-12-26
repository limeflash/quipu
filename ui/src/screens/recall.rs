//! How agents used the memory over the last seven days: a column of bricks for
//! each day, one brick for a search that found something. Those from the
//! ground up led to the agent opening a record.

use leptos::prelude::*;

use crate::api::AgentRecall;
use crate::app::ctx;
use crate::i18n::{tf, tn, tr};
use crate::screens::sessions::day_name;

/// Bricks that fit in a column.
const MOST: u64 = 10;
const EMPTY: &str = "#303136";
const EMPTY_LIT: &str = "#3A3B41";

/// How many searches one brick stands for, so that the busiest day fits: 1,
/// 2, 5, 10, 20, 50 and so on. The same for every day, or the columns could
/// not be compared.
fn per_brick(busiest: u64) -> u64 {
    let mut ten = 1;
    loop {
        for step in [1, 2, 5] {
            if busiest.div_ceil(step * ten) <= MOST {
                return step * ten;
            }
        }
        ten *= 10;
    }
}

/// The bricks of a day, and how many of them stand for opened ones. Rounding
/// neither hides the only opened search nor makes a day look all opened.
fn bricks(found: u64, opened: u64, per: u64) -> (u64, u64) {
    let all = found.div_ceil(per);
    let opened = opened.min(found);
    let lit = match opened {
        0 => 0,
        _ if opened == found => all,
        _ if all == 1 => u64::from(opened * 2 >= found),
        _ => ((opened + per / 2) / per).clamp(1, all - 1),
    };
    (all, lit)
}

/// The date of a day, with today at the end of `len` days.
fn date(k: usize, len: usize) -> js_sys::Date {
    let back = (len - 1 - k) as f64 * 86_400_000.0;
    js_sys::Date::new(&(js_sys::Date::now() - back).into())
}

/// The card. It is drawn again only when its own numbers change, so the day
/// under the pointer or the keyboard outlives the page's refreshes.
#[component]
pub fn Recall() -> impl IntoView {
    let shared = ctx();
    let recall = Memo::new(move |_| {
        shared.status.with(|s| match s {
            // A space without records has nothing to be searched yet.
            Some(Ok(s)) if s.store.as_ref().is_none_or(|store| store.records > 0) => {
                Some(s.recall.clone())
            }
            _ => None,
        })
    });
    let day = RwSignal::new(None::<usize>);
    // The columns grow once, not at every change of a number.
    let grown = StoredValue::new(false);
    move || {
        recall.get().map(|r| {
            let found: u64 = r.days.iter().map(|d| d.0).sum();
            let body = if found == 0 {
                nothing(r.reminders).into_any()
            } else {
                let grow = !grown.get_value();
                grown.set_value(true);
                week(r, day, shared.accent(), grow).into_any()
            };
            view! {
                <section class="card" aria-label=tr("Agents used the memory") style="padding: 20px; display: flex; flex-direction: column; gap: 16px">
                    <span class="t3 mono" style="font-size: 12px">{tr("[ USED BY AGENTS · LAST 7 DAYS ]")}</span>
                    {body}
                </section>
            }
        })
    }
}

fn nothing(reminders: u64) -> impl IntoView {
    let sub = if reminders > 0 {
        tn(
            "Agents were reminded {n} time. A search shows here once it finds something|Agents were reminded {n} times. A search shows here once it finds something",
            reminders,
        )
    } else {
        tr("Searches are counted once agents start asking the memory").to_string()
    };
    view! {
        <div style="display: flex; flex-direction: column; gap: 4px">
            <span style="font-size: 15px; line-height: 24px">{tr("No agent has searched the memory this week")}</span>
            <span class="t3" style="font-size: 12px">{sub}</span>
        </div>
    }
}

fn week(r: AgentRecall, day: RwSignal<Option<usize>>, accent: &'static str, grow: bool) -> impl IntoView {
    let len = r.days.len();
    let per = per_brick(r.days.iter().map(|d| d.0).max().unwrap_or(0));
    let total = r
        .days
        .iter()
        .fold((0, 0), |(f, o), d| (f + d.0, o + d.1));
    let days = StoredValue::new(r.days.clone());
    // The numbers of the chosen day, else of the week.
    let shown = move || {
        day.get()
            .and_then(|k| days.with_value(|d| d.get(k).copied()))
            .unwrap_or(total)
    };
    let line = move || match day.get() {
        None => tn(
            "search that found something led to the agent opening a record|searches that found something led to the agent opening a record",
            total.0,
        ),
        Some(k) if k + 1 == len => tn(
            "search today led to the agent opening a record|searches today led to the agent opening a record",
            shown().0,
        ),
        Some(k) => tn(
            "search on {day} led to the agent opening a record|searches on {day} led to the agent opening a record",
            shown().0,
        )
        .replace("{day}", &day_name(&date(k, len), false)),
    };
    let leave = move |k: usize| {
        if day.get_untracked() == Some(k) {
            day.set(None);
        }
    };
    let columns = r.days.into_iter().enumerate().map(|(k, (found, opened))| {
        let today = k + 1 == len;
        let when = date(k, len);
        let tip = tf(
            "{day} · {found} found, {opened} opened",
            &[
                ("day", day_name(&when, false)),
                ("found", found.to_string()),
                ("opened", opened.to_string()),
            ],
        );
        let on = move || day.get() == Some(k);
        let (all, lit) = bricks(found, opened, per);
        let stack = (0..all)
            .rev()
            .map(|up| {
                let anim = if grow {
                    format!("animation-delay:{}ms", k as u64 * 40 + up * 30)
                } else {
                    "animation:none".to_string()
                };
                view! {
                    <span class="rc-brick" style=move || format!(
                        "background:{};{anim}",
                        if up < lit { accent } else if on() { EMPTY_LIT } else { EMPTY },
                    )></span>
                }
            })
            .collect_view();
        view! {
            <div class="rc-day" role="img" tabindex="0" aria-label=tip
                class:rc-dim=move || day.get().is_some_and(|d| d != k)
                on:mouseenter=move |_| day.set(Some(k))
                on:mouseleave=move |_| leave(k)
                on:focus=move |_| day.set(Some(k))
                on:blur=move |_| leave(k)
            >
                <span class="mono rc-n" class:rc-on=on>{(found > 0).then(|| found.to_string())}</span>
                {stack}
                <span class="rc-l" class:rc-on=move || on() || (today && day.get().is_none())>{day_name(&when, today)}</span>
            </div>
        }
    }).collect_view();
    view! {
        <div class="rc">
            <div style="display: flex; flex-direction: column; min-width: 0">
                <div style="display: flex; align-items: baseline; gap: 8px; font-variant-numeric: tabular-nums">
                    <span style=format!("font-size: 44px; line-height: 48px; font-weight: 500; letter-spacing: -.03em; color: {accent}")>{move || shown().1.to_string()}</span>
                    <span class="t2" style="font-size: 18px; line-height: 24px">{move || tf("of {limit}", &[("limit", shown().0.to_string())])}</span>
                </div>
                <p class="t2 rc-line">{line}</p>
                <div class="rc-key">
                    <span><i style=format!("background: {accent}")></i>{tr("opened by the agent")}</span>
                    <span><i style=format!("background: {EMPTY}")></i>{tr("found, not opened")}</span>
                    {(per > 1).then(|| view! { <span class="t3">{tf("One brick is {n} searches", &[("n", per.to_string())])}</span> })}
                    {(r.reminders > 0).then(|| view! { <span class="t3" style="padding-top: 8px">{tn("Agents were reminded to search {n} time|Agents were reminded to search {n} times", r.reminders)}</span> })}
                </div>
            </div>
            <div class="rc-days">{columns}</div>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_busiest_day_fits_and_every_day_has_the_same_scale() {
        for (busiest, per) in [(0, 1), (9, 1), (10, 1), (11, 2), (20, 2), (21, 5), (60, 10), (101, 20), (4000, 500)] {
            assert_eq!(per_brick(busiest), per, "{busiest}");
            assert!(busiest.div_ceil(per) <= MOST);
        }
    }

    #[test]
    fn rounding_hides_nothing() {
        for (found, opened, per, want) in [
            (9, 3, 1, (9, 3)),
            (0, 0, 1, (0, 0)),
            (60, 1, 10, (6, 1)),
            (60, 59, 10, (6, 5)),
            (60, 60, 10, (6, 6)),
            (60, 0, 10, (6, 0)),
            (3, 1, 10, (1, 0)),
            (3, 2, 10, (1, 1)),
        ] {
            assert_eq!(bricks(found, opened, per), want, "{opened} of {found}, {per} a brick");
        }
    }
}
