//! The one-line note about an Open Cloud key an older build stored. Signing
//! in replaces it everywhere but the few routes no sign-in reaches yet
//! (data stores, memory stores, publishing live), so it is kept for those
//! until the user removes it here.

use gpui_kit::component::h_flex;
use gpui_kit::*;

use super::ui::{self, Weight};
use crate::tokens;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum OldKey {
    Stored,
    Removing,
    Removed,
    Failed(SharedString),
}

/// Whether an older build's key is still stored.
pub(crate) async fn find(cx: &mut AsyncApp) -> Option<OldKey> {
    crate::key_store::has_old_key(cx)
        .await
        .then_some(OldKey::Stored)
}

/// Removes it everywhere; the state to show after.
pub(crate) async fn remove(cx: &mut AsyncApp) -> OldKey {
    match crate::key_store::forget_old_key(cx).await {
        Ok(()) => OldKey::Removed,
        Err(err) => OldKey::Failed(t!("signin-old-key-failed", err = err).into()),
    }
}

pub(crate) fn note(
    state: &OldKey,
    on_remove: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let (glyph, line, color): (&'static str, SharedString, Rgba) = match state {
        OldKey::Stored | OldKey::Removing => {
            ("key-round", t!("signin-old-key").into(), tokens::text2())
        }
        OldKey::Removed => ("check", t!("signin-old-key-removed").into(), ui::green()),
        OldKey::Failed(why) => ("triangle-alert", why.clone(), tokens::text_error()),
    };
    h_flex()
        .gap(px(8.))
        .items_center()
        .text_color(color)
        .child(ui::icon(glyph, 13.).flex_none())
        .child(ui::text(11.5, 16.).flex_1().min_w_0().child(line))
        .children(match state {
            OldKey::Stored => Some(
                ui::button(
                    "old-key-remove",
                    t!("signin-old-key-remove"),
                    Weight::Ghost,
                    true,
                )
                .on_click(on_remove)
                .into_any_element(),
            ),
            OldKey::Removing => Some(
                ui::disabled_button("old-key-remove", t!("signin-old-key-remove"))
                    .into_any_element(),
            ),
            _ => None,
        })
        .into_any_element()
}
