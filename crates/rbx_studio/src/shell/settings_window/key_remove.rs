//! Settings › Account's Remove key: the key card's own way to forget the
//! stored key, asked once first. Afterwards the app is keyless, and Home
//! offers "Set up a key" again.

use gpui_kit::component::h_flex;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::key_store;
use crate::launcher::ui::{self, Weight};
use crate::tokens;

use super::kit::text;
use super::SettingsWindow;

/// Where Remove key stands.
#[derive(Default, Clone, PartialEq, Eq, Debug)]
pub(super) enum KeyRemoval {
    #[default]
    Idle,
    /// The confirmation is showing.
    Asking,
    /// Confirmed; the keychain is being written.
    Removing,
    Failed(SharedString),
}

/// Whether there is a stored key to remove. One `RBX_API_KEY` holds is the
/// environment's, which only the environment can take away.
fn removable() -> bool {
    std::env::var_os("RBX_API_KEY").is_none_or(|value| value.is_empty())
        && rbx_cloud::ApiKey::from_env_or_config().is_some()
}

impl SettingsWindow {
    /// The card's Remove key button, while there is a key and no question
    /// is showing.
    pub(super) fn remove_key_button(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let idle = matches!(
            self.recovery.key_removal,
            KeyRemoval::Idle | KeyRemoval::Failed(_)
        );
        (idle && removable()).then(|| {
            ui::button("remove-key", "Remove key", Weight::Ghost, true)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.recovery.key_removal = KeyRemoval::Asking;
                    crate::activity::info("dialog opened: Remove this key?");
                    cx.notify();
                }))
                .into_any_element()
        })
    }

    /// The question under the card, or why removing failed.
    pub(super) fn remove_key_strip(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let busy = match &self.recovery.key_removal {
            KeyRemoval::Idle => return None,
            KeyRemoval::Failed(error) => {
                return Some(
                    text(11.5, 16.)
                        .px(px(16.))
                        .pb(px(12.))
                        .text_color(tokens::text_error())
                        .child(error.clone())
                        .into_any_element(),
                )
            }
            KeyRemoval::Asking => false,
            KeyRemoval::Removing => true,
        };
        Some(
            h_flex()
                .mx(px(16.))
                .mb(px(14.))
                .p(px(12.))
                .gap(px(12.))
                .items_center()
                .rounded(px(6.))
                .border_1()
                .border_color(tokens::border2())
                .child(
                    text(11.5, 16.)
                        .flex_1()
                        .min_w_0()
                        .text_color(tokens::text2())
                        .child(
                            "Remove this key from RbxNative? It\u{2019}s deleted from your system \
                             keychain, and Home asks for a key again. It keeps working on Roblox \
                             until you revoke it on the Creator Dashboard.",
                        ),
                )
                .child(
                    ui::button("remove-key-cancel", "Cancel", Weight::Secondary, true)
                        .when(busy, |this| this.opacity(0.5))
                        .on_click(cx.listener(|this, _, _, cx| {
                            if this.recovery.key_removal == KeyRemoval::Asking {
                                this.recovery.key_removal = KeyRemoval::Idle;
                                crate::activity::info("dialog closed: Remove this key? (Cancel)");
                                cx.notify();
                            }
                        })),
                )
                .child(
                    ui::button("remove-key-confirm", "Remove key", Weight::Danger, true)
                        .when(busy, |this| this.opacity(0.5))
                        .on_click(cx.listener(|this, _, _, cx| this.remove_key(cx))),
                )
                .into_any_element(),
        )
    }

    fn remove_key(&mut self, cx: &mut Context<Self>) {
        if self.recovery.key_removal != KeyRemoval::Asking {
            return;
        }
        crate::activity::info("dialog closed: Remove this key? (Remove key)");
        self.recovery.key_removal = KeyRemoval::Removing;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = key_store::forget(cx).await;
            let _ = this.update(cx, |this, cx| {
                this.recovery.key_removal = match result {
                    Ok(()) => {
                        crate::activity::info("API key removed");
                        this.key = None;
                        crate::launcher::reload_home(cx);
                        KeyRemoval::Idle
                    }
                    Err(err) => KeyRemoval::Failed(
                        format!(
                            "The key couldn\u{2019}t be removed from your system keychain: {err}"
                        )
                        .into(),
                    ),
                };
                cx.notify();
            });
        })
        .detach();
    }
}
