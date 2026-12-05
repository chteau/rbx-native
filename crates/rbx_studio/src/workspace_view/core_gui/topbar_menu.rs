//! The top bar's menu button dropdown, which is where the client keeps
//! its Emotes entry. Measured in Studio's Play at actual resolution
//! (desktop, 2026-12-05): a 192 px panel 8 px under the logo, in line with
//! it, rows of 56 px with the icon centred 30 px in and the label at 60 px,
//! a faint white wash on the hovered row. Picking an entry closes it.
//!
//! The client lists Shop, Self View, Switch avatar, Music, Captures,
//! Report, Leaderboard, Emotes, Inventory and Respawn. Shop, Self View,
//! Switch avatar, Music and Inventory are Roblox's own services with
//! nothing behind them here, so we list the other five, in its order.
//!
//! A gamepad gets there the client's way: Select lights the menu button,
//! A opens the dropdown, the D-pad walks it, A picks and B backs out.

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::super::WorkspaceView;
use super::icons::{icon, Glyph};
use super::{solid, Confirm, CoreGuiView, Tab, FONT, WHITE};

const TOP: f32 = 64.;
const WIDTH: f32 = 192.;
const ROW: f32 = 56.;
const ICON_LEFT: f32 = 18.;
const LABEL_GAP: f32 = 18.;
/// Measured over sky and over grey baseplate: a near-black at 90%.
const PANEL: u32 = 0x100f10e6;
const HOVER: u32 = 0xffffff0d;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Entry {
    Captures,
    Report,
    Leaderboard,
    Emotes,
    Respawn,
}

/// Where the gamepad's focus sits on the top bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PadAt {
    Button,
    Row(usize),
}

#[derive(Default)]
pub(super) struct TopMenu {
    pub(super) open: bool,
    pub(super) pad: Option<PadAt>,
}

impl CoreGuiView {
    /// The entries the current game has on.
    pub(super) fn top_entries(&self) -> Vec<Entry> {
        let Some(state) = &self.state else {
            return Vec::new();
        };
        [
            (Entry::Captures, true),
            (Entry::Report, true),
            (Entry::Leaderboard, state.players.is_some()),
            (Entry::Emotes, state.emotes.is_some()),
            (Entry::Respawn, true),
        ]
        .into_iter()
        .filter_map(|(entry, on)| on.then_some(entry))
        .collect()
    }

    pub(super) fn top_pad_on_button(&self) -> bool {
        self.top.pad == Some(PadAt::Button)
    }

    pub(super) fn toggle_top_menu(&mut self) {
        self.top.open = !self.top.open;
        if self.top.open {
            self.set_wheel(false);
        }
    }

    pub(super) fn close_top_menu(&mut self) {
        self.top = TopMenu::default();
    }

    pub(super) fn pick_entry(&mut self, entry: Entry) {
        self.close_top_menu();
        match entry {
            Entry::Captures | Entry::Report => {
                self.open_menu();
                self.set_tab(if entry == Entry::Captures {
                    Tab::Gallery
                } else {
                    Tab::Report
                });
            }
            Entry::Leaderboard => self.list_hidden = !self.list_hidden,
            Entry::Emotes => self.set_wheel(true),
            Entry::Respawn => {
                self.open_menu();
                self.ask(Confirm::Respawn);
            }
        }
    }

    /// A gamepad button for the top bar: Select takes and drops its
    /// focus; while it has it, the D-pad, A and B. `None` when it isn't
    /// the top bar's.
    pub(super) fn top_pad(&mut self, code: &str) -> Option<bool> {
        if code == "ButtonSelect" {
            self.top = TopMenu {
                open: false,
                pad: self.top.pad.is_none().then_some(PadAt::Button),
            };
            return Some(true);
        }
        let at = self.top.pad?;
        let rows = self.top_entries().len();
        self.top.pad = match (at, code) {
            (PadAt::Button, "ButtonA") if rows > 0 => {
                self.top.open = true;
                self.set_wheel(false);
                Some(PadAt::Row(0))
            }
            (PadAt::Button, "ButtonB") => None,
            (PadAt::Row(_), "ButtonB") => {
                self.top.open = false;
                Some(PadAt::Button)
            }
            (PadAt::Row(i), "DPadDown") => Some(PadAt::Row((i + 1).min(rows - 1))),
            (PadAt::Row(i), "DPadUp") => Some(PadAt::Row(i.saturating_sub(1))),
            (PadAt::Row(i), "ButtonA") => {
                if let Some(entry) = self.top_entries().get(i).copied() {
                    self.pick_entry(entry);
                }
                None
            }
            _ => Some(at),
        };
        Some(true)
    }

    /// The dropdown and, under it, a layer that closes it on a click
    /// anywhere else.
    pub(super) fn topbar_menu(&self, cx: &mut Context<WorkspaceView>) -> Option<Stateful<Div>> {
        if !self.top.open {
            return None;
        }
        let lit = match self.top.pad {
            Some(PadAt::Row(i)) => Some(i),
            _ => None,
        };
        let rows = self
            .top_entries()
            .into_iter()
            .enumerate()
            .map(|(i, entry)| {
                let (glyph, label) = match entry {
                    Entry::Captures => (Glyph::Gallery, t!("coregui-topbar-captures")),
                    Entry::Report => (Glyph::Report, t!("coregui-tab-report")),
                    Entry::Leaderboard => (Glyph::Trophy, t!("coregui-topbar-leaderboard")),
                    Entry::Emotes => (Glyph::Emote, t!("coregui-topbar-emotes")),
                    Entry::Respawn => (Glyph::Respawn, t!("coregui-respawn")),
                };
                div()
                    .id(("core-topbar-entry", i))
                    .h(px(ROW))
                    .pl(px(ICON_LEFT))
                    .flex()
                    .items_center()
                    .gap(px(LABEL_GAP))
                    .cursor_pointer()
                    .when(lit == Some(i), |row| row.bg(rgba(HOVER)))
                    .hover(|row| row.bg(rgba(HOVER)))
                    .child(icon(glyph, 24.))
                    .child(
                        div()
                            .font_family(FONT)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(18.))
                            .text_color(solid(WHITE << 8 | 0xff))
                            .child(label),
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |view, _: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            view.core_gui.pick_entry(entry);
                            cx.notify();
                        }),
                    )
            });
        Some(
            div()
                .id("core-topbar-dismiss")
                .absolute()
                .inset_0()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|view, _: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        view.core_gui.close_top_menu();
                        cx.notify();
                    }),
                )
                .child(
                    div()
                        .id("core-topbar-menu")
                        .absolute()
                        .top(px(TOP))
                        .left(px(super::BAR_LEFT))
                        .w(px(WIDTH))
                        .rounded(px(8.))
                        .overflow_hidden()
                        .bg(rgba(PANEL))
                        .children(rows),
                ),
        )
    }
}

#[cfg(test)]
mod tests {
    use rbx_sim::emotes::EmotesMenu;
    use rbx_sim::gui::CoreGui;

    use super::{Entry, PadAt};
    use crate::workspace_view::core_gui::CoreGuiView;

    fn playing(emotes: bool) -> CoreGuiView {
        CoreGuiView {
            state: Some(CoreGui {
                topbar: true,
                emotes: emotes.then(EmotesMenu::default),
                ..CoreGui::default()
            }),
            ..CoreGuiView::default()
        }
    }

    #[test]
    fn the_emotes_entry_follows_the_core_gui_switch() {
        assert!(playing(true).top_entries().contains(&Entry::Emotes));
        assert!(!playing(false).top_entries().contains(&Entry::Emotes));
    }

    #[test]
    fn select_then_a_walks_to_an_entry() {
        let mut view = playing(true);
        assert_eq!(view.top_pad("ButtonA"), None);
        view.top_pad("ButtonSelect");
        assert_eq!(view.top.pad, Some(PadAt::Button));
        view.top_pad("ButtonA");
        assert!(view.top.open);
        view.top_pad("DPadDown");
        view.top_pad("DPadDown");
        assert_eq!(view.top.pad, Some(PadAt::Row(2)));
        view.top_pad("ButtonB");
        assert!(!view.top.open);
        assert_eq!(view.top.pad, Some(PadAt::Button));
        view.top_pad("ButtonSelect");
        assert_eq!(view.top.pad, None);
    }

    #[test]
    fn picking_emotes_opens_the_wheel() {
        let mut view = playing(true);
        view.pick_entry(Entry::Emotes);
        assert!(view.wheel_open());
        assert!(!view.top.open);
    }
}
