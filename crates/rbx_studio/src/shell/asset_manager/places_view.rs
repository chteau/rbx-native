//! The Places folder's rows.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::places::matching_places;
use super::Shell;
use crate::shell::tooltip;
use crate::tokens;

fn cell(text: impl Into<SharedString>, strong: bool) -> Div {
    div()
        .w_full()
        .overflow_hidden()
        .text_ellipsis()
        .whitespace_nowrap()
        .text_color(if strong {
            tokens::text()
        } else {
            tokens::text2()
        })
        .child(text.into())
}

impl Shell {
    /// The Places folder's rows: name over id, the start place and this
    /// file's place marked, Open on the others; a double-click opens too.
    pub(super) fn place_items(&self, query: &str, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let manager = &self.asset_manager;
        let Some(listing) = &manager.places else {
            return Vec::new();
        };
        let offline = crate::offline::blocked();
        matching_places(&listing.rows, query)
            .into_iter()
            .map(|row| {
                let id = row.id;
                let here = manager.places_here == Some(id);
                let mut detail = id.to_string();
                if row.start {
                    detail.push_str(&format!(" \u{00b7} {}", t!("assetmanager-places-start")));
                }
                if here {
                    detail.push_str(&format!(" \u{00b7} {}", t!("assetmanager-places-here")));
                }
                let action = if manager.opening == Some(id) {
                    Some(
                        div()
                            .flex_none()
                            .px(px(6.))
                            .text_size(tokens::text_sm())
                            .text_color(tokens::text2())
                            .child(t!("assetmanager-places-opening"))
                            .into_any_element(),
                    )
                } else {
                    (!here && !offline && manager.opening.is_none()).then(|| {
                        div()
                            .id(SharedString::from(format!("places-open-{id}")))
                            .flex_none()
                            .px(px(6.))
                            .text_size(tokens::text_sm())
                            .rounded(tokens::radius_tiny())
                            .cursor_pointer()
                            .text_color(tokens::accent_line())
                            .hover(|this| tokens::hover_fx(this).bg(tokens::hover()))
                            .on_click(cx.listener(move |shell, _, _, cx| {
                                shell.open_experience_place(id, cx)
                            }))
                            .child(t!("assetmanager-places-open"))
                            .into_any_element()
                    })
                };
                h_flex()
                    .id(SharedString::from(format!("places-row-{id}")))
                    .px(px(8.))
                    .py(px(4.))
                    .gap(px(8.))
                    .items_center()
                    .rounded(tokens::radius_tiny())
                    .hover(|this| tokens::hover_fx(this).bg(tokens::hover()))
                    .when(!here && !offline, |this| {
                        this.tooltip(|window, cx| {
                            tooltip::text(t!("assetmanager-places-open-tip"), window, cx)
                        })
                        .on_click(cx.listener(
                            move |shell, event: &ClickEvent, _, cx| {
                                if event.click_count() >= 2 {
                                    shell.open_experience_place(id, cx);
                                }
                            },
                        ))
                    })
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(cell(row.name.clone(), true).text_size(tokens::text_sm()))
                            .child(cell(detail, false).text_size(tokens::text_xs())),
                    )
                    .children(action)
                    .into_any_element()
            })
            .collect()
    }
}
