//! Erasing a record for good, in two steps. First what goes, what holds the
//! same text and stays, and what stays of the same session. Then what no
//! program can reach, and the title is typed. A phrase may be a password: it
//! is sent in a body and kept nowhere.

use leptos::prelude::*;
use serde_json::{Value, json};

use crate::api;
use crate::app::ctx;
use crate::fmt;
use crate::i18n::{tf, tn, tr, tr_dyn};
use crate::screens::bits::{AMBER, RED, focus, square};

/// What the server says when the plan it was shown is no longer the plan.
const CHANGED: &str = "the memory changed since this was shown; nothing was erased, look at it again";
/// The shortest phrase the server looks for.
const MIN_PHRASE: usize = 4;
const PHRASE: &str = "erase-phrase";
const TITLE: &str = "erase-title";
const DONE: &str = "erase-done";

/// What a plan was asked with: the phrase, and the records that stay.
type Asked = (String, Vec<String>);

#[derive(Clone, Copy, PartialEq)]
enum Step {
    What,
    Confirm,
    Done,
}

fn row_id(id: &str) -> String {
    format!("erase-{id}")
}

/// The answer of the server as a sentence of its own.
fn said(failure: &api::Failure) -> String {
    let text = tr_dyn(&failure.sentence());
    let mut chars = text.chars();
    chars.next().map_or(String::new(), |c| c.to_uppercase().chain(chars).collect())
}

/// How many characters of the title are typed right from its start.
fn typed_right(title: &str, typed: &str) -> usize {
    title.chars().zip(typed.chars()).take_while(|(a, b)| a == b).count()
}

fn text(found: &api::EraseItem) -> impl IntoView + use<> {
    let mut place = format!("{} · {}", fmt::kind_name(&found.kind), fmt::project(&found.project));
    if found.versions > 1 {
        let versions = tn("{n} version|{n} versions", found.versions);
        place = format!("{place} · {versions}");
    }
    view! { <span class="er-tx"><span class="pre">{found.title.clone()}</span><span class="t3 er-s">{place}</span></span> }
}

fn dash() -> impl IntoView {
    view! { <span class="er-dash" aria-hidden="true"><svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round"><path d="M6 12h12"></path></svg></span> }
}

fn amounts(plan: &api::ErasePlan) -> [(&'static str, String); 2] {
    [
        ("records", tn("{n} record|{n} records", plan.records.len() as u64)),
        ("events", tn("{n} stored event|{n} stored events", plan.events)),
    ]
}

fn password() -> impl IntoView {
    view! { <p class="q-line er-pw">{square(AMBER, false)}<span><b>{tr("If there was a password in it, change it")}"."</b>" "<span class="t2">{tr("Erasing does not make it safe again")}</span></span></p> }
}

/// The dialog. `close` is told whether the record is gone.
#[component]
pub fn EraseDialog(id: String, close: Callback<bool>) -> impl IntoView {
    let shared = ctx();
    let id = StoredValue::new(id);
    let step = RwSignal::new(Step::What);
    // The plan on screen, with what it was asked with.
    let plan = RwSignal::new(None::<(Asked, api::ErasePlan)>);
    let done = RwSignal::new(None::<api::ErasePlan>);
    let busy = RwSignal::new(false);
    let wrong = RwSignal::new(None::<String>);
    // The list was not the one shown: how many records came to it.
    let grown = RwSignal::new(None::<usize>);
    let phrase = RwSignal::new(String::new());
    let title = RwSignal::new(String::new());
    let send = move |path: &'static str, body: Value| async move {
        let info = api::get::<api::StoreInfo>("/api/store").await?;
        let mut body = body;
        body["token"] = info.token.into();
        body["id"] = id.get_value().into();
        api::post_json::<api::ErasePlan>(path, &body).await
    };
    // `to` takes the keyboard once the answer is drawn. `was` are the records
    // of the plan that did not hold any more.
    let look = move |keep: Vec<String>, to: String, was: Option<Vec<String>>| {
        if busy.get_untracked() {
            return;
        }
        let asked = (phrase.get_untracked(), keep);
        let long = asked.0.trim().chars().count();
        if (1..MIN_PHRASE).contains(&long) {
            wrong.set(Some(tr("A phrase has at least 4 characters").to_string()));
            return;
        }
        busy.set(true);
        wrong.set(None);
        grown.set(None);
        leptos::task::spawn_local(async move {
            let body = json!({ "phrase": asked.0, "keep": asked.1 });
            let answer = send("/api/records/erase-plan", body).await;
            // The dialog may have been closed meanwhile.
            busy.try_set(false);
            match answer {
                Ok(fresh) => {
                    if let Some(was) = was {
                        let new = fresh.records.iter().filter(|r| !was.contains(&r.id)).count();
                        grown.try_set(Some(new));
                    }
                    plan.try_set(Some((asked, fresh)));
                }
                Err(failure) => {
                    // An old plan must not be carried out after a refusal.
                    plan.try_set(None);
                    wrong.try_set(Some(said(&failure)));
                }
            }
            focus(to);
        });
    };
    look(Vec::new(), PHRASE.into(), None);
    let kept = move || plan.with_untracked(|p| p.as_ref().map(|(a, _)| a.1.clone()).unwrap_or_default());
    let turn = move |of: String, goes: bool| {
        let mut keep = kept();
        keep.retain(|k| *k != of);
        if !goes {
            keep.push(of.clone());
        }
        look(keep, row_id(&of), None);
    };
    // The phrase was changed after the plan was made.
    let stale = Memo::new(move |_| plan.with(|p| p.as_ref().is_none_or(|(a, _)| phrase.with(|now| *now != a.0))));
    let first_title = Memo::new(move |_| {
        plan.with(|p| {
            let first = p.as_ref().and_then(|(_, p)| p.records.first());
            first.map(|r| r.title.trim().to_string()).unwrap_or_default()
        })
    });
    let named = move || first_title.with(|t| !t.is_empty() && title.with(|typed| typed.trim() == t));
    let ready = move || named() && !stale.get() && !busy.get();
    let next = move |_| {
        title.set(String::new());
        wrong.set(None);
        grown.set(None);
        step.set(Step::Confirm);
        focus(TITLE.into());
    };
    let back = move || {
        title.set(String::new());
        wrong.set(None);
        step.set(Step::What);
        focus(PHRASE.into());
    };
    let erase = move |_| {
        if !untrack(ready) {
            return;
        }
        let Some(((phrase, keep), shown)) = plan.get_untracked() else {
            return;
        };
        busy.set(true);
        wrong.set(None);
        let body = json!({ "phrase": phrase, "keep": keep, "seen": shown.seen, "title": title.get_untracked() });
        leptos::task::spawn_local(async move {
            let answer = send("/api/records/erase", body).await;
            busy.try_set(false);
            match answer {
                Ok(gone) => {
                    done.try_set(Some(gone));
                    step.try_set(Step::Done);
                    focus(DONE.into());
                }
                Err(api::Failure::Said(why)) if why == CHANGED => {
                    let was = shown.records.iter().map(|r| r.id.clone()).collect();
                    back();
                    look(keep, PHRASE.into(), Some(was));
                }
                // The server takes the same plan again only if it still holds.
                Err(failure) => {
                    wrong.try_set(Some(match failure {
                        api::Failure::NotAnswering => tr("Quipu did not answer, so it is not known what was erased. Try again, or go back and look again").to_string(),
                        failure => said(&failure),
                    }));
                    focus(TITLE.into());
                }
            }
        });
    };
    let leave = move || {
        if !busy.get_untracked() {
            close.run(done.with_untracked(Option::is_some));
        }
    };

    let goes = move |r: &api::EraseItem, on: bool, lock: bool| {
        let id = r.id.clone();
        let flip = move |_| {
            if !lock && !busy.get_untracked() && !stale.get_untracked() {
                turn(id.clone(), !on);
            }
        };
        let off = move || (lock || busy.get() || stale.get()).then_some("true");
        view! {
            <li class="er-li">
                <button type="button" role="checkbox" class="q-tick er-tick" class:er-lock=lock id=row_id(&r.id) aria-checked=on.to_string() aria-disabled=off on:click=flip>
                    <span class="q-box" aria-hidden="true"><svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round" stroke-linejoin="round"><path d="M5 12.5l4.5 4.5L19 7"></path></svg></span>{text(r)}
                </button>
            </li>
        }
    };
    let stays = move |r: &api::EraseItem| {
        let id = r.id.clone();
        let label = format!("{}: {}", tr("Open"), r.title);
        let open = move |_| {
            close.run(false);
            shared.record.set(Some(id.clone()));
        };
        view! { <li class="er-li">{dash()}{text(r)}<button type="button" class="q-link er-s" aria-label=label disabled=move || busy.get() on:click=open>{tr("Open")}</button></li> }
    };
    let lists = move || {
        plan.get().map(|((_, keep), p)| {
            let [_, (_, events)] = amounts(&p);
            let files = match p.files.len() {
                0 => String::new(),
                n => format!(", {}", tn("{n} other file|{n} other files", n as u64)),
            };
            let records = p.records.iter().enumerate().map(|(at, r)| goes(r, true, at == 0)).collect_view();
            // One the person took out stays in reach: its box brings it back.
            // Another holds a part of the text and is a matter of its own.
            let mine = p.beside.iter().any(|r| keep.contains(&r.id));
            let own = p.beside.iter().any(|r| !keep.contains(&r.id));
            let beside = p.beside.iter().map(|r| match keep.contains(&r.id) {
                true => goes(r, false, false).into_any(),
                false => stays(r).into_any(),
            }).collect_view();
            view! {
                <div class="er-lists" class:er-stale=move || stale.get() || busy.get()>
                    <section class="er-goes">
                        <div class="er-sh"><h2>{tr("Goes for good")}</h2><span>{p.records.len()}</span></div>
                        <ul>{records}</ul>
                        <p class="er-also">{tr("Also:")}" "{events}{files}". "{tr("Old transcripts of these sessions will not be imported again")}</p>
                        {(!p.files.is_empty()).then(|| view! { <p class="er-files mono" dir="ltr">{p.files.join(", ")}</p> })}
                    </section>
                    {(mine || own).then(|| view! {
                        <section>
                            <div class="er-sh"><h2>{square(AMBER, false)}{tr("Has the same text and stays")}</h2><span>{p.beside.len()}</span></div>
                            {mine.then(|| view! { <p class="t2 er-s">{tr("Tick a record to erase it too")}</p> })}
                            {own.then(|| view! { <p class="t2 er-s">{tr("Open a record and erase it separately if it must go too")}</p> })}
                            <ul>{beside}</ul>
                        </section>
                    })}
                    {(!p.session.is_empty()).then(|| view! {
                        <section>
                            <div class="er-sh"><h2>{tr("From the same session, stays")}</h2><span>{p.session.len()}</span></div>
                            <p class="t2 er-s">{tr("May say the same in other words. Open and erase separately if it does")}</p>
                            <ul>{p.session.iter().map(stays).collect_view()}</ul>
                        </section>
                    })}
                </div>
            }
        })
    };
    // A whole new search, not one box turned.
    let searching = Memo::new(move |_| busy.get() && stale.get());
    let what = move || {
        view! {
            <div class="er-b">
                <label class="er-lab" for=PHRASE>{tr("A word or phrase that must go everywhere")}</label>
                <p class="t2 er-s" id="erase-phrase-note">{tr("For example a leaked password. It is seen only in this field and is not kept")}</p>
                <div class="er-find">
                    <input id=PHRASE class="er-in" spellcheck="false" autocomplete="off" aria-describedby="erase-phrase-note" placeholder=tr("Leave empty to erase only this record and its copies") prop:value=move || phrase.get() on:input=move |ev| { phrase.set(event_target_value(&ev)); wrong.set(None); grown.set(None) } on:keydown=move |ev| if ev.key() == "Enter" && stale.get_untracked() { look(kept(), PHRASE.into(), None) }/>
                    <button type="button" class="btn" class:q-pri=move || stale.get() disabled=move || busy.get() || !stale.get() on:click=move |_| look(kept(), PHRASE.into(), None)>{move || if plan.with(|p| p.as_ref().is_some_and(|(a, _)| !a.0.is_empty())) { tr("Look again") } else { tr("Look for it") }}</button>
                </div>
                {move || wrong.get().map(|why| view! { <p class="q-line q-bad er-note" role="alert">{square(RED, false)}<span>{why}</span></p> })}
                {move || (stale.get() && !busy.get() && wrong.with(Option::is_none) && plan.with(Option::is_some)).then(|| view! { <p class="q-line er-note q-in" role="alert">{square(AMBER, false)}<span>{tr("The phrase changed, the list below is for the old one")}". "<span class="t2">{tr("Look again to go on")}</span></span></p> })}
                {move || grown.get().map(|n| view! { <p class="q-line er-note q-in" role="alert">{square(AMBER, false)}<span>{tr("The list changed while you were looking, nothing was erased")}". "<span class="t2">{(n > 0).then(|| format!("{}. ", tn("{n} record was added|{n} records were added", n as u64)))}{tr("Check the new list")}</span></span></p> })}
                {move || if searching.get() {
                    view! { <div class="er-wait" role="status"><span class="sx-ring" aria-hidden="true"></span>{tr("Looking through records, events and files")}</div> }.into_any()
                } else {
                    view! { {lists} }.into_any()
                }}
            </div>
            <div class="er-foot">
                <span class="t2">{move || (!searching.get()).then(|| plan.with(|p| p.as_ref().map(|(_, p)| amounts(p).map(|(_, n)| n).join(", "))))}</span>
                <button type="button" class="btn" disabled=move || busy.get() on:click=move |_| leave()>{tr("Cancel")}</button>
                <button type="button" class="btn q-pri" disabled=move || stale.get() || busy.get() on:click=next>{tr("Next")}</button>
            </div>
        }
    };
    let confirm = move || {
        let shown = plan.get_untracked().map(|(_, p)| p).unwrap_or_default();
        let right = move || first_title.with(|t| title.with(|typed| typed_right(t, typed.trim_start())));
        let halves = move |first: bool| {
            let n = right();
            first_title.with(|t| if first { t.chars().take(n).collect::<String>() } else { t.chars().skip(n).collect() })
        };
        let off = Memo::new(move |_| !named() && title.with(|typed| typed.trim_start().chars().count() > right()));
        view! {
            <div class="er-b">
                <p class="er-big">{tf("{records} and {events} will be erased for good", &amounts(&shown))}</p>
                <ul class="er-min">{shown.records.iter().map(|r| view! { <li class="pre">{r.title.clone()}</li> }).collect_view()}</ul>
                <div class="er-out">
                    <h2>{tr("Out of reach")}</h2>
                    <ul>
                        <li>{dash()}{tr("Backups, such as Time Machine, and old versions your disk or store keeps")}</li>
                        <li>{dash()}{tr("The agents’ own transcripts")}</li>
                        <li>{dash()}{tr("What was already sent to a model")}</li>
                        <li>{dash()}{tr("Files you made yourself")}</li>
                        <li>{dash()}{tr("A machine that never syncs again")}</li>
                    </ul>
                </div>
                {password()}
                <div class="er-type" hidden=move || busy.get()>
                    <label class="er-lab" for=TITLE>{tr("This cannot be undone. Type the title of the record")}</label>
                    <p class="er-ghost pre" id="erase-title-is"><span class="er-ok">{move || halves(true)}</span><span>{move || halves(false)}</span></p>
                    <input id=TITLE class="er-in" spellcheck="false" autocomplete="off" aria-describedby="erase-title-is" aria-invalid=move || off.get().to_string() prop:value=move || title.get() on:input=move |ev| title.set(event_target_value(&ev))/>
                    {move || off.get().then(|| view! { <p class="q-bad er-no" role="alert">{tr("This is not the title. Compare the letter after the underlined part")}</p> })}
                </div>
                {move || wrong.get().map(|why| view! { <p class="q-line q-bad er-note" role="alert">{square(RED, false)}<span>{why}</span></p> })}
            </div>
            <div class="er-foot">
                <button type="button" class="btn er-back" disabled=move || busy.get() on:click=move |_| back()>{tr("Back")}</button>
                {move || if busy.get() {
                    view! { <span class="q-line t2" role="status"><span class="sx-ring" aria-hidden="true"></span>{tr("Erasing. Keep this window open")}</span> }.into_any()
                } else {
                    view! {
                        <button type="button" class="btn" on:click=move |_| leave()>{tr("Cancel")}</button>
                        <button type="button" class="btn q-red" disabled=move || !ready() on:click=erase>{move || if wrong.get().is_some() { tr("Try again") } else { tr("Erase for good") }}</button>
                    }.into_any()
                }}
            </div>
        }
    };
    let gone = move || {
        let gone = done.get_untracked().unwrap_or_default();
        let synced = shared.status.with_untracked(|s| matches!(s, Some(Ok(s)) if s.sync.is_some()));
        view! {
            <div class="er-b er-done">
                <span class="er-check" aria-hidden="true"><svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M5 12.5l4.5 4.5L19 7"></path></svg></span>
                <h1 id=DONE tabindex="-1">{tf("{records} and {events} are gone", &amounts(&gone))}</h1>
                {synced.then(|| view! { <p class="t2">{tr("Your other machines erase it after their next sync")}</p> })}
                {password()}
            </div>
            <div class="er-foot"><button type="button" class="btn q-pri" on:click=move |_| leave()>{tr("Done")}</button></div>
        }
    };
    let state = move |of: Step| match step.get() {
        now if now == of => "er-on",
        Step::Confirm if of == Step::What => "er-past",
        _ => "",
    };
    let here = move |of: Step| (step.get() == of).then_some("step");
    view! {
        <div class="er-over">
            <button type="button" class="fade er-veil" aria-label=tr("Close") tabindex="-1" on:click=move |_| leave()></button>
            <div class="card modal q er-win" role="dialog" aria-modal="true" aria-label=tr("Erase for good") on:keydown=move |ev| if ev.key() == "Escape" { ev.stop_propagation(); leave() }>
                {move || (step.get() != Step::Done).then(|| view! {
                    <div class="er-h">
                        <h1>{tr("Erase for good")}</h1>
                        <ol class="er-st"><li class=move || state(Step::What) aria-current=move || here(Step::What)><b>"1"</b>{tr("What to erase")}</li><li class=move || state(Step::Confirm) aria-current=move || here(Step::Confirm)><b>"2"</b>{tr("Confirm")}</li></ol>
                    </div>
                })}
                {move || match step.get() {
                    Step::What => what().into_any(),
                    Step::Confirm => confirm().into_any(),
                    Step::Done => gone().into_any(),
                }}
            </div>
        </div>
    }
}

/// The dialog of an opened record. Once the record is gone its card closes
/// too, and the screen under it asks again for what it lists.
#[component]
pub fn Erasing(open: RwSignal<Option<String>>) -> impl IntoView {
    let shared = ctx();
    let close = Callback::new(move |gone: bool| {
        open.set(None);
        if gone {
            shared.go(shared.screen.get_untracked());
        }
    });
    move || open.get().map(|id| view! { <EraseDialog id=id close=close/> })
}

#[cfg(test)]
mod tests {
    use super::typed_right;

    #[test]
    fn the_part_typed_right_ends_at_the_first_other_letter() {
        assert_eq!(typed_right("Порт 6432", ""), 0);
        assert_eq!(typed_right("Порт 6432", "Порт 64"), 7);
        assert_eq!(typed_right("Порт 6432", "Порта"), 4);
        assert_eq!(typed_right("Порт 6432", "Порт 6432 "), 9);
    }
}
