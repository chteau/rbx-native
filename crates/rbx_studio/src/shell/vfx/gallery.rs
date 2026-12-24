//! The effects to start from, as cards with a picture each: what the tab
//! opens on, and what its Effects button brings back.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rbx_vfx::Effect;

use super::labels::{card, Card, Shelf};
use super::Shell;
use crate::shell::chrome;
use crate::tokens;

const CARD: f32 = 208.0;
const PICTURE: f32 = 117.0;

impl Shell {
    pub(super) fn vfx_gallery(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let cards: Vec<Card> = rbx_vfx::starters::names().filter_map(card).collect();
        let mut shelves = Vec::new();
        for shelf in Shelf::ALL {
            let mut row: Vec<AnyElement> = Vec::new();
            for card in cards.iter().filter(|card| card.shelf == shelf) {
                row.push(self.vfx_card(*card, cx));
            }
            shelves.push(
                v_flex()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_size(tokens::text_md())
                            .text_color(tokens::text_strong())
                            .child(shelf.title()),
                    )
                    .child(
                        h_flex()
                            .flex_wrap()
                            .gap(px(10.))
                            .items_start()
                            .children(row),
                    ),
            );
        }
        let held = &self.vfx.editor.effect;
        let back = (!held.layers.is_empty()).then(|| {
            let label = t!("vfx-gallery-back", name = held.name);
            chrome::button("vfx-gallery-back", label, false).on_click(cx.listener(
                |shell, _, _, cx| {
                    shell.vfx.gallery = false;
                    cx.notify();
                },
            ))
        });
        let empty = chrome::button("vfx-new-empty", t!("vfx-new-empty"), false)
            .tooltip(|window, cx| {
                crate::shell::tooltip::text(t!("vfx-new-empty-about"), window, cx)
            })
            .on_click(cx.listener(|shell, _, _, cx| {
                shell.vfx.open(Effect::new("Effect"), None);
                cx.notify();
            }));
        v_flex()
            .id("vfx-gallery")
            .size_full()
            .overflow_y_scroll()
            .p(px(20.))
            .gap(px(18.))
            .bg(tokens::dock())
            .child(
                h_flex()
                    .w_full()
                    .flex_none()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(4.))
                            .child(
                                div()
                                    .text_size(px(18.))
                                    .text_color(tokens::text_strong())
                                    .child(t!("vfx-gallery-title")),
                            )
                            .child(
                                div()
                                    .text_size(tokens::text_sm())
                                    .text_color(tokens::text_label())
                                    .child(t!("vfx-gallery-about")),
                            ),
                    )
                    .children(back)
                    .child(empty),
            )
            .children(shelves)
            .into_any_element()
    }

    fn vfx_card(&mut self, card: Card, cx: &mut Context<Self>) -> AnyElement {
        let picture = self
            .vfx
            .pictures
            .entry(card.starter)
            .or_insert_with(|| super::preview::decode(card.picture))
            .clone();
        v_flex()
            .id(card.starter)
            .debug_selector(move || format!("vfx-card-{}", card.starter))
            .w(px(CARD))
            .flex_none()
            .rounded(tokens::radius_container())
            .overflow_hidden()
            .cursor_pointer()
            .bg(tokens::tile())
            .hover(|this| this.bg(tokens::hover()))
            .active(|this| this.opacity(0.8))
            .child(
                div().w_full().h(px(PICTURE)).bg(tokens::black()).when_some(
                    picture,
                    |this, picture| {
                        this.child(img(picture).size_full().object_fit(ObjectFit::Cover))
                    },
                ),
            )
            .child(
                v_flex()
                    .p(px(8.))
                    .gap(px(2.))
                    .child(
                        div()
                            .text_size(tokens::text_md())
                            .text_color(tokens::text_strong())
                            .child(card.title),
                    )
                    .child(
                        div()
                            .h(px(30.))
                            .text_size(tokens::text_sm())
                            .text_color(tokens::text_label())
                            .child(card.about),
                    ),
            )
            .on_click(cx.listener(move |shell, _, _, cx| {
                if let Some(effect) = rbx_vfx::starters::get(card.starter) {
                    shell.vfx.open(effect, None);
                }
                cx.notify();
            }))
            .into_any_element()
    }
}
