//! The Asset Manager dock: source tabs, search, refresh and the asset list.

use gpui_kit::assets::IconName;
use gpui_kit::component::input::Input;
use gpui_kit::component::{h_flex, v_flex, Icon};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::places::matching_places;
use super::{kind_label, matching, AssetRow, Load, Source};
use crate::launcher::ui;
use crate::shell::toolbox::view::{segment, segments};
use crate::shell::{chrome, menu, tooltip, Panel, Shell};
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
    pub(in crate::shell) fn asset_manager_dock(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Option<AnyElement>, Option<AnyElement>) {
        self.ensure_asset_query(window, cx);
        let overflow = menu::dropdown(
            self,
            menu::MenuId::AssetManagerOverflow,
            chrome::dock_options_trigger(
                "assets-overflow",
                IconName::Ellipsis,
                16.,
                t!("assetmanager-options"),
            ),
            self.move_items(Panel::AssetManager),
            cx,
        );
        let manager = &self.asset_manager;
        let source = manager.source;
        let tabs = segments(Source::ALL.map(|option| {
            segment(
                format!("assets-source-{option:?}"),
                option.label(),
                option == source,
            )
            .on_click(cx.listener(move |shell, _, _, cx| shell.set_asset_source(option, cx)))
        }));
        let field = manager.query.clone().map(|query| {
            h_flex()
                .flex_1()
                .h(px(28.))
                .px(px(10.))
                .gap(px(8.))
                .items_center()
                .rounded(tokens::radius())
                .bg(tokens::field_select())
                .border_1()
                .border_color(tokens::border())
                .text_color(tokens::text3())
                .child(ui::icon("search", 13.).flex_none())
                .child(
                    div().flex_1().min_w_0().h_full().child(
                        Input::new(&query)
                            .appearance(false)
                            .h_full()
                            .px(px(0.))
                            .text_size(tokens::text_sm())
                            .text_color(tokens::text()),
                    ),
                )
        });
        let refresh = div()
            .id("assets-refresh")
            .flex_none()
            .size(px(28.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(tokens::radius())
            .cursor_pointer()
            .text_color(tokens::text2())
            .hover(|this| tokens::hover_fx(this).bg(tokens::hover()))
            .tooltip(|window, cx| tooltip::text(t!("assetmanager-refresh"), window, cx))
            .on_click(cx.listener(|shell, _, _, cx| shell.refresh_assets(cx)))
            .child(Icon::new(IconName::RefreshCw).size(px(14.)));
        let query = self.asset_query_text(cx);
        let mut place_items = Vec::new();
        if source == Source::Places {
            place_items = self.place_items(&query, cx);
        }
        let manager = &self.asset_manager;
        let (rows, status): (Vec<&AssetRow>, Option<(String, bool)>) = match source {
            Source::Place => {
                let rows = matching(&manager.place, &query);
                let status = rows.is_empty().then(|| {
                    if manager.place.is_empty() {
                        (t!("assetmanager-place-empty").to_owned(), false)
                    } else {
                        (t!("assetmanager-no-match", query = query.trim()), false)
                    }
                });
                (rows, status)
            }
            Source::Inventory => match &manager.load {
                Load::Idle | Load::Loading => (
                    Vec::new(),
                    Some((t!("assetmanager-inventory-loading").to_owned(), false)),
                ),
                Load::Failed(err) => (Vec::new(), Some((err.clone(), true))),
                Load::Ready => {
                    let rows = matching(&manager.inventory, &query);
                    let status = rows
                        .is_empty()
                        .then(|| (t!("assetmanager-inventory-no-match").to_owned(), false));
                    (rows, status)
                }
            },
            Source::Places => (
                Vec::new(),
                match &manager.places_load {
                    Load::Idle => Some((t!("assetmanager-places-unlinked").to_owned(), false)),
                    Load::Loading => Some((t!("assetmanager-places-loading").to_owned(), false)),
                    Load::Failed(err) => Some((err.clone(), true)),
                    Load::Ready => place_items.is_empty().then(|| {
                        (
                            t!("assetmanager-places-no-match", query = query.trim()),
                            false,
                        )
                    }),
                },
            ),
        };
        let list: Vec<AnyElement> = rows
            .into_iter()
            .map(|row| {
                let id = row.id;
                let place = source == Source::Place;
                let last = if place {
                    tn!(row.users.len(), "assetmanager-instances")
                } else {
                    row.added.clone()
                };
                let insert = (!place && !crate::offline::blocked()).then(|| {
                    div()
                        .id(SharedString::from(format!("assets-insert-{id}")))
                        .flex_none()
                        .px(px(6.))
                        .text_size(tokens::text_sm())
                        .rounded(tokens::radius_tiny())
                        .cursor_pointer()
                        .text_color(tokens::accent_line())
                        .hover(|this| tokens::hover_fx(this).bg(tokens::hover()))
                        .on_click(cx.listener(move |shell, _, _, cx| shell.toolbox_insert(id, cx)))
                        .child(t!("assetmanager-insert"))
                });
                // Two lines, name over its id, kind and use, so the list
                // reads the same in a narrow side dock as in a wide one.
                h_flex()
                    .id(SharedString::from(format!("assets-row-{id}")))
                    .px(px(8.))
                    .py(px(4.))
                    .gap(px(8.))
                    .items_center()
                    .rounded(tokens::radius_tiny())
                    .hover(|this| tokens::hover_fx(this).bg(tokens::hover()))
                    .when(place, |this| {
                        this.cursor_pointer()
                            .tooltip(|window, cx| {
                                tooltip::text(t!("assetmanager-select-users"), window, cx)
                            })
                            .on_click(
                                cx.listener(move |shell, _, _, cx| {
                                    shell.select_asset_users(id, cx)
                                }),
                            )
                    })
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(cell(row.name.clone(), true).text_size(tokens::text_sm()))
                            .child(
                                cell(
                                    format!(
                                        "{id} \u{00b7} {} \u{00b7} {last}",
                                        kind_label(&row.kind)
                                    ),
                                    false,
                                )
                                .text_size(tokens::text_xs()),
                            ),
                    )
                    .children(insert)
                    .into_any_element()
            })
            .chain(place_items)
            .collect();
        let body = v_flex()
            .size_full()
            .p(px(10.))
            .gap(px(8.))
            .child(tabs)
            .child(h_flex().gap(px(6.)).children(field).child(refresh))
            .map(|this| match status {
                Some((text, error)) => this.child(
                    div()
                        .px(px(8.))
                        .whitespace_normal()
                        .text_size(tokens::text_sm())
                        .text_color(if error {
                            tokens::text_error()
                        } else {
                            tokens::text2()
                        })
                        .child(text),
                ),
                None => this.child(
                    v_flex()
                        .id("assets-list")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .children(list),
                ),
            })
            .when_some(
                self.toolbox
                    .error
                    .clone()
                    .filter(|_| source == Source::Inventory),
                |this, err| {
                    this.child(
                        div()
                            .whitespace_normal()
                            .text_size(tokens::text_xs())
                            .text_color(tokens::text_error())
                            .child(err),
                    )
                },
            )
            .into_any_element();
        (Some(overflow.into_any_element()), Some(body))
    }

    /// The Places folder's rows: name over id, the start place and this
    /// file's place marked, Open on the others; a double-click opens too.
    fn place_items(&self, query: &str, cx: &mut Context<Self>) -> Vec<AnyElement> {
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
