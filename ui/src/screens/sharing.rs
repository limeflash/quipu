//! Sharing: nothing is shared yet, and nothing ever is from a work space.
//! The markup follows the design (docs/UI.md); the server has no
//! sharing, so the two actions are drawn and cannot be pressed.

use leptos::prelude::*;

use crate::api::{self, StoreInfo};
use crate::app::Failed;
use crate::i18n::tr;

#[component]
pub fn Sharing() -> impl IntoView {
    // Whether the space is a work one, and whether it has a store.
    let info = LocalResource::new(|| async { api::get::<StoreInfo>("/api/store").await });
    let body = move || {
        info.get().map(|answer| match answer {
            Err(failure) => view! { <Failed failure=failure/> }.into_any(),
            Ok(info) if info.work => view! {
                <span class="t2">{tr("Sharing is off for this space. Nothing from a work space is ever shared")}</span>
            }
            .into_any(),
            Ok(info) => {
                let need = if info.store.is_some() {
                    tr("Sharing uses the connected store. Each friend gets a token of their own")
                } else {
                    tr("Both need a store every member can reach. This space is local only")
                };
                view! {
                    <span class="t2" style="max-width: 560px">{tr("Your memory stays yours. A share is a separate box with its own key that you and the people you invite both put chosen projects into")}</span>
                    <span class="t3" style="max-width: 560px">{tr("A share shows the other person records and session summaries, so they see what you worked on and when. What they already received cannot be taken back. Your rules, prompts and raw events are never shared")}</span>
                    <div style="display: flex; gap: 8px; padding-top: 4px">
                        <button type="button" class="btn" disabled title=tr("not built yet") style="opacity:.45;cursor:not-allowed">{tr("Share a project")}</button>
                        <button type="button" class="btn" disabled title=tr("not built yet") style="opacity:.45;cursor:not-allowed">{tr("Join a share")}</button>
                    </div>
                    <span class="t3">{need}</span>
                }
                .into_any()
            }
        })
    };
    view! {
        <div style="flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 16px">
            <section class="card" style="padding: 20px; display: flex; flex-direction: column; gap: 12px">
                <h1 style="margin: 0; font-size: 18px; line-height: 26px; font-weight: 600; letter-spacing: -0.01em">{tr("Sharing")}</h1>
                {body}
            </section>
        </div>
    }
}
