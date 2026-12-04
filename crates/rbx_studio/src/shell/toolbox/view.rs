//! The Toolbox dock's search field, category chips, result cards and scripts notice.

use gpui_kit::assets::IconName;
use gpui_kit::component::input::Input;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{Category, Load, Source};
use crate::launcher::ui::{self, Weight};
use crate::shell::{chrome, menu, Panel, Shell};
use crate::tokens;

impl Shell {
    pub(in crate::shell) fn toolbox_dock(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (Option<AnyElement>, Option<AnyElement>) {
        self.ensure_toolbox_query(window, cx);
        if crate::i18n::changed(&mut self.toolbox.lang) {
            if let Some(query) = &self.toolbox.query {
                let placeholder = self.toolbox.source.placeholder();
                query.update(cx, |state, cx| {
                    state.set_placeholder(placeholder, window, cx)
                });
            }
        }
        let overflow = menu::dropdown(
            self,
            menu::MenuId::ToolboxOverflow,
            chrome::dock_options_trigger(
                "toolbox-overflow",
                IconName::Ellipsis,
                16.,
                t!("toolbox-options"),
            ),
            self.move_items(Panel::Toolbox),
            cx,
        );

        let toolbox = &self.toolbox;
        let (caption, warn) = match &toolbox.load {
            Load::Loading => (t!("toolbox-searching-store").to_owned(), false),
            Load::Ready if toolbox.text.is_empty() => {
                let popular = match toolbox.category {
                    Category::Models => t!("toolbox-popular-models"),
                    Category::Meshes => t!("toolbox-popular-meshes"),
                    Category::Images => t!("toolbox-popular-images"),
                    Category::Audio => t!("toolbox-popular-audio"),
                    Category::Videos => t!("toolbox-popular-videos"),
                };
                (popular.to_owned(), false)
            }
            Load::Ready => {
                let (count, text) = (toolbox.ids.len(), &toolbox.text);
                let found = match toolbox.category {
                    Category::Models => tn!(count, "toolbox-found-models", text = text),
                    Category::Meshes => tn!(count, "toolbox-found-meshes", text = text),
                    Category::Images => tn!(count, "toolbox-found-images", text = text),
                    Category::Audio => tn!(count, "toolbox-found-audio", text = text),
                    Category::Videos => tn!(count, "toolbox-found-videos", text = text),
                };
                (found, false)
            }
            Load::Failed(_) => (t!("toolbox-search-failed").to_owned(), true),
            Load::Idle => (String::new(), false),
        };

        let field = toolbox.query.clone().map(|query| {
            h_flex()
                .h(px(32.))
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
                            .text_size(tokens::text_md())
                            .text_color(tokens::text()),
                    ),
                )
        });

        let selected = toolbox.category;
        let chips = Category::ALL.map(|category| {
            segment(
                format!("toolbox-category-{category:?}"),
                category.label(),
                category == selected,
            )
            .on_click(cx.listener(move |shell, _, _, cx| {
                shell.toolbox_set_category(category, cx);
            }))
        });
        let source = toolbox.source;
        let sources = segments(Source::ALL.map(|option| {
            segment(
                format!("toolbox-source-{option:?}"),
                option.label(),
                option == source,
            )
            .on_click(cx.listener(move |shell, _, window, cx| {
                shell.toolbox_set_source(option, window, cx);
            }))
        }));
        if source == Source::Kits {
            let body = self.kits_body(sources, field, cx);
            return (Some(overflow.into_any_element()), Some(body));
        }

        let results = match &toolbox.load {
            Load::Loading => h_flex()
                .flex_1()
                .min_h_0()
                .items_center()
                .justify_center()
                .gap(px(8.))
                .text_color(tokens::text2())
                .text_size(tokens::text_sm())
                .child(ui::spinner("toolbox-searching", 14.))
                .child(t!("toolbox-searching-store"))
                .into_any_element(),
            Load::Failed(err) => h_flex()
                .flex_1()
                .min_h_0()
                .items_center()
                .justify_center()
                .text_size(tokens::text_sm())
                .line_height(tokens::line_sm())
                .text_color(tokens::text_error())
                .child(
                    div()
                        .w_full()
                        .px(px(12.))
                        .text_center()
                        .child(unreachable(t!("toolbox-the-store"), err)),
                )
                .into_any_element(),
            Load::Ready if toolbox.ids.is_empty() => h_flex()
                .flex_1()
                .min_h_0()
                .items_center()
                .justify_center()
                .text_size(tokens::text_sm())
                .line_height(tokens::line_sm())
                .text_color(tokens::text2())
                .child(t!("toolbox-no-match", text = toolbox.text))
                .into_any_element(),
            _ => {
                let cards: Vec<AnyElement> = toolbox
                    .ids
                    .iter()
                    .filter_map(|&id| self.toolbox_card(id, cx))
                    .collect();
                v_flex()
                    .id("toolbox-results")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(div().grid().grid_cols(2).gap(px(8.)).children(cards))
                    .into_any_element()
            }
        };

        let body = v_flex()
            .size_full()
            .p(px(10.))
            .gap(px(10.))
            .child(sources)
            .children(field)
            .child(segments(chips))
            .child(
                div()
                    .text_size(tokens::text_xs())
                    .line_height(tokens::line_xs())
                    .text_color(if warn {
                        tokens::warning()
                    } else {
                        tokens::text2()
                    })
                    .child(caption),
            )
            .when_some(toolbox.error.clone(), |this, error| {
                this.child(
                    div()
                        .whitespace_normal()
                        .text_size(tokens::text_xs())
                        .line_height(tokens::line_xs())
                        .text_color(tokens::text_error())
                        .child(error),
                )
            })
            .child(results)
            .into_any_element();

        (Some(overflow.into_any_element()), Some(body))
    }

    fn toolbox_card(&self, id: u64, cx: &mut Context<Self>) -> Option<AnyElement> {
        let item = self.toolbox.items.get(&id)?;
        let thumbnail = match self.toolbox.icons.get(&id) {
            Some(Some(icon)) => img(icon.clone())
                .size_full()
                .object_fit(ObjectFit::Contain)
                .into_any_element(),
            _ => div()
                .text_color(tokens::text3())
                .child(ui::icon("package", 20.))
                .into_any_element(),
        };
        let thumbnail = div()
            .relative()
            .w_full()
            .h(px(96.))
            .rounded(tokens::radius_tiny())
            .overflow_hidden()
            .bg(tokens::tile())
            .flex()
            .items_center()
            .justify_center()
            .child(thumbnail)
            .when(self.toolbox.busy == Some(id), |this| {
                this.child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(tokens::field_select())
                        .opacity(0.85)
                        .child(ui::spinner(format!("toolbox-busy-{id}"), 16.)),
                )
            });
        Some(
            v_flex()
                .id(SharedString::from(format!("toolbox-card-{id}")))
                .p(px(6.))
                .gap(px(6.))
                .rounded(tokens::radius_tile())
                .bg(tokens::field_select())
                .border_1()
                .border_color(tokens::border())
                .cursor_pointer()
                .hover(|this| tokens::hover_fx(this).bg(tokens::hover()))
                .on_click(cx.listener(move |shell, _, _, cx| shell.toolbox_insert(id, cx)))
                .child(thumbnail)
                .child(
                    div()
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .text_size(tokens::text_sm())
                        .line_height(tokens::line_sm())
                        .text_color(tokens::text())
                        .font_weight(tokens::WEIGHT_SEMIBOLD)
                        .child(item.name.clone()),
                )
                .child(
                    div()
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .text_size(tokens::text_xs())
                        .line_height(tokens::line_xs())
                        .text_color(tokens::text3())
                        .child(t!("toolbox-card-creator", name = item.creator_name)),
                )
                .into_any_element(),
        )
    }

    pub(in crate::shell) fn toolbox_notice_dialog(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let notice = self.toolbox.notice.as_ref()?;
        let title = tn!(notice.scripts, "toolbox-notice-title", name = notice.name);
        Some(
            div()
                .absolute()
                .inset_0()
                .child(ui::dialog(
                    440.,
                    ui::dialog_glyph("triangle-alert", ui::accent(), ui::wash()),
                    title,
                    t!("toolbox-notice-body").to_string(),
                    None,
                    vec![
                        ui::button(
                            "toolbox-notice-cancel",
                            t!("toolbox-cancel"),
                            Weight::Secondary,
                            false,
                        )
                        .on_click(cx.listener(|shell, _, _, cx| shell.toolbox_take_back(cx)))
                        .into_any_element(),
                        ui::button(
                            "toolbox-notice-ok",
                            t!("toolbox-ok"),
                            Weight::Primary,
                            false,
                        )
                        .on_click(cx.listener(|shell, _, _, cx| shell.toolbox_keep(cx)))
                        .into_any_element(),
                    ],
                ))
                .into_any_element(),
        )
    }
}

/// A row of [`segment`]s on the field colour, as the category chips sit.
pub(in crate::shell) fn segments(items: impl IntoIterator<Item = Stateful<Div>>) -> Div {
    h_flex()
        .w_full()
        .p(px(2.))
        .gap(px(2.))
        .rounded(tokens::radius_segment())
        .bg(tokens::field_select())
        .children(items)
}

/// One chip of a segmented row, accent-washed when `on`.
pub(in crate::shell) fn segment(id: String, label: &'static str, on: bool) -> Stateful<Div> {
    div()
        .id(SharedString::from(id))
        .flex_1()
        .h(px(26.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(tokens::radius_tiny())
        .cursor_pointer()
        .text_size(tokens::text_sm())
        .line_height(tokens::line_sm())
        .text_color(if on { tokens::text() } else { tokens::text2() })
        .when(on, |this| this.bg(tokens::accent_soft()))
        .hover(|this| tokens::hover_fx(this).bg(tokens::hover()))
        .child(label)
}

/// Why `what` didn't answer: offline gets one plain line instead of the
/// request's error chain.
pub(crate) fn unreachable(what: &str, err: &str) -> String {
    if rbx_net::is_offline_message(err) {
        t!("toolbox-offline", what = what)
    } else {
        t!("toolbox-unreachable", what = what, err = err)
    }
}
