//! The assets as tiles: a picture (or the kind's drawing, with a play
//! button for a sound), the name, and what it is.

use std::ops::Range;

use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, v_flex, Icon};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rbx_assets::{beside, AssetRef};

use super::collect::{Asset, Kind};
use super::drag::DraggedAssets;
use super::facts::Rights;
use super::filter::uses;
use super::grid::GAP;
use super::{Shell, Shown};
use crate::shell::sound_preview::SoundState;
use crate::shell::tooltip;
use crate::tokens;

/// A mark for what is wrong with an asset, worst first, and what it means.
fn mark(shell: &Shell, key: &AssetRef) -> Option<(IconName, Rgba, &'static str)> {
    let facts = &shell.asset_manager.facts;
    if facts.is_missing(key) {
        return Some((
            IconName::TriangleAlert,
            tokens::text_error(),
            match beside::name_of(key) {
                Some(_) => t!("assetmanager-local-gone"),
                None => t!("assetmanager-gone"),
            },
        ));
    }
    if beside::name_of(key).is_some() {
        let only = t!("assetmanager-local-maker");
        return Some((IconName::HardDrive, tokens::text2(), only));
    }
    if facts.is_refused(key) {
        return Some((
            IconName::TriangleAlert,
            tokens::warning(),
            t!("assetmanager-refused"),
        ));
    }
    let left_out = match facts.rights(key) {
        Rights::Somebody => t!("assetmanager-rights-somebody"),
        Rights::Roblox => t!("assetmanager-rights-roblox"),
        Rights::Goes | Rights::Unknown => return None,
    };
    Some((IconName::UserX, tokens::text2(), left_out))
}

/// `text` on one line, cut short with dots.
pub(super) fn line(text: impl Into<SharedString>) -> Div {
    div()
        .min_w_0()
        .overflow_hidden()
        .text_ellipsis()
        .whitespace_nowrap()
        .child(text.into())
}

impl Shell {
    /// What a tile and a row of the list both do: select, open, drag, and
    /// give their menu.
    pub(super) fn asset_handles(
        &self,
        element: Stateful<Div>,
        asset: &Asset,
        many: Option<&DraggedAssets>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let manager = &self.asset_manager;
        let key = asset.key.clone();
        let menu_key = key.clone();
        let dragged = match many {
            Some(many) if manager.selection.has(&key) => many.clone(),
            _ => DraggedAssets {
                label: manager.facts.name(asset).into(),
                assets: [(key.clone(), manager.facts.kind(asset))].into(),
            },
        };
        element
            .on_click(cx.listener(move |shell, event: &ClickEvent, _, cx| {
                let modifiers = event.modifiers();
                if modifiers.shift {
                    let shown = shell.shown_assets(cx);
                    let selection = &mut shell.asset_manager.selection;
                    selection.range(shown.keys(), &key);
                } else if modifiers.secondary() {
                    shell.asset_manager.selection.toggle(key.clone());
                } else {
                    shell.asset_manager.selection.only(key.clone());
                    if event.click_count() == 2 {
                        shell.act_on_assets(cx);
                    }
                }
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |shell, event: &MouseDownEvent, window, cx| {
                    let selection = &mut shell.asset_manager.selection;
                    if !selection.has(&menu_key) {
                        selection.only(menu_key.clone());
                    }
                    shell.open_asset_menu(event.position, window, cx);
                    cx.stop_propagation();
                }),
            )
            .on_drag(dragged, |dragged, _, _, cx| dragged.preview(cx))
    }

    /// One row of tiles.
    pub(super) fn asset_tiles(
        &mut self,
        shown: &Shown,
        items: Range<usize>,
        side: f32,
        many: Option<&DraggedAssets>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tiles: Vec<AnyElement> = items
            .filter_map(|at| shown.get(at))
            .map(|asset| self.asset_tile(asset, side, many, cx))
            .collect();
        h_flex()
            .items_start()
            .pl(px(GAP))
            .pb(px(GAP))
            .gap(px(GAP))
            .children(tiles)
            .into_any_element()
    }

    fn asset_tile(
        &mut self,
        asset: &Asset,
        side: f32,
        many: Option<&DraggedAssets>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let kind = self.asset_manager.facts.kind(asset);
        let picked = self.asset_manager.selection.has(&asset.key);
        let name = self.asset_manager.facts.name(asset);
        let about = match uses(asset) {
            0 => kind.label().to_owned(),
            uses => format!("{} \u{00b7} {uses}\u{00d7}", kind.label()),
        };
        let mark = mark(self, &asset.key).map(|(icon, color, why)| {
            div()
                .id("mark")
                .absolute()
                .top(px(5.))
                .right(px(5.))
                .size(px(18.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(tokens::radius_badge())
                .bg(tokens::dock())
                .child(Icon::new(icon).size(px(11.)).text_color(color))
                .tooltip(move |window, cx| tooltip::text(why, window, cx))
        });
        let play = (kind == Kind::Sound).then(|| self.asset_play_button(&asset.key, 30., cx));
        let well = div()
            .relative()
            .flex_none()
            .size(px(side))
            .flex()
            .items_center()
            .justify_center()
            .overflow_hidden()
            .rounded(tokens::radius_tile())
            .border_1()
            .border_color(match picked {
                true => tokens::accent_line(),
                false => tokens::border(),
            })
            .bg(tokens::tile())
            .child(self.asset_picture(asset, kind, side - 2.))
            .children(play)
            .children(mark);
        let tile = v_flex()
            .id(SharedString::from(format!("asset-{}", asset.key.uri())))
            .flex_none()
            .w(px(side))
            .rounded(tokens::radius_tile())
            .cursor_pointer()
            .map(|this| match picked {
                true => this.bg(tokens::accent_soft()),
                false => this.hover(|this| tokens::hover_fx(this).bg(tokens::hover())),
            })
            .child(well)
            .child(
                v_flex()
                    .px(px(4.))
                    .pt(px(3.))
                    .h(tokens::scaled(36.))
                    .child(
                        line(name)
                            .text_size(tokens::text_sm())
                            .line_height(tokens::line_sm())
                            .text_color(match picked {
                                true => tokens::check_on(),
                                false => tokens::text(),
                            }),
                    )
                    .child(
                        line(about)
                            .text_size(tokens::text_xs())
                            .line_height(tokens::line_xs())
                            .text_color(tokens::text3()),
                    ),
            );
        self.asset_handles(tile, asset, many, cx).into_any_element()
    }

    /// The asset's picture, fitted in a square of `side`, or its kind's
    /// drawing until there is one.
    pub(super) fn asset_picture(&mut self, asset: &Asset, kind: Kind, side: f32) -> AnyElement {
        let previews = &mut self.asset_manager.previews;
        if let Some(picture) = previews.picture(&asset.key, kind) {
            return img(picture)
                .size(px(side))
                .object_fit(ObjectFit::Contain)
                .into_any_element();
        }
        let faint = previews.is_loading(&asset.key);
        // A sound's play button sits where its drawing would.
        if kind == Kind::Sound && side >= 48. {
            return div().into_any_element();
        }
        Icon::new(kind.icon())
            .size(px((side * 0.32).clamp(13., 40.)))
            .text_color(tokens::text3())
            .when(faint, |this| this.opacity(0.5))
            .into_any_element()
    }

    /// Plays or pauses the sound `key`.
    pub(super) fn asset_play_button(
        &self,
        key: &AssetRef,
        size: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let state = self.sound_preview.state_of(&key.uri());
        let (icon, label) = match state {
            SoundState::Stopped => (IconName::Play, t!("misc9-sound-play")),
            SoundState::Loading => (IconName::LoaderCircle, t!("misc9-sound-loading")),
            SoundState::Playing => (IconName::Pause, t!("misc9-sound-pause")),
        };
        let on = state != SoundState::Stopped;
        let key = key.clone();
        div()
            .id("play")
            .absolute()
            .size(px(size))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .border_1()
            .border_color(match on {
                true => tokens::accent_line(),
                false => tokens::border2(),
            })
            .bg(match on {
                true => tokens::accent_soft(),
                false => tokens::dock(),
            })
            .text_color(match on {
                true => tokens::check_on(),
                false => tokens::text(),
            })
            .cursor_pointer()
            .hover(|this| tokens::hover_fx(this).border_color(tokens::accent_line()))
            .tooltip(move |window, cx| tooltip::text(label, window, cx))
            // Its double-click is two plays, not the tile's.
            .on_click(cx.listener(move |shell, _, _, cx| {
                shell.play_asset_sound(&key, cx);
                cx.stop_propagation();
            }))
            .child(Icon::new(icon).size(px(size * 0.45)))
            .into_any_element()
    }
}
