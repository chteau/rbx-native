//! Localization's languages and Monetization's passes and products.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rbx_cloud::{Language, SaleItem, SaleKind};

use crate::launcher::ui::{self, Weight};

use super::super::super::settings_window::kit;
use super::super::lists::{ItemPart, Picker};
use super::super::{tokens, GameSettingsWindow, InputKey, Loading};
use super::id;
use super::rows::{plain_row, row};

impl GameSettingsWindow {
    /// The rows that say why there is nothing to show yet; `None` once the
    /// lists are in.
    fn lists_state(&self, cx: &mut Context<Self>) -> Option<Vec<AnyElement>> {
        let line = |content: AnyElement| Some(vec![plain_row().child(content).into_any_element()]);
        if self.link.is_none() {
            return line(
                kit::text(12.5, 18.)
                    .child(t!("gamesettings3-not-linked"))
                    .into_any_element(),
            );
        }
        if self.team_create.web.is_none() {
            return line(
                kit::text(12.5, 18.)
                    .text_color(tokens::text2())
                    .child(t!("gamesettings5-sign-in-for-lists"))
                    .into_any_element(),
            );
        }
        match &self.lists.loading {
            Loading::Failed(message) => line(
                h_flex()
                    .w_full()
                    .gap(px(12.))
                    .items_center()
                    .child(
                        kit::text(12.5, 18.)
                            .flex_1()
                            .text_color(ui::red())
                            .child(message.clone()),
                    )
                    .child(
                        ui::button(
                            "gs-lists-retry",
                            t!("gamesettings3-try-again"),
                            Weight::Secondary,
                            true,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.load_lists(cx))),
                    )
                    .into_any_element(),
            ),
            _ if self.lists.remote.is_none() => line(
                h_flex()
                    .gap(px(10.))
                    .items_center()
                    .child(ui::spinner("gs-lists-loading", 16.))
                    .child(kit::text(12.5, 18.).child(t!("gamesettings3-loading")))
                    .into_any_element(),
            ),
            _ => None,
        }
    }

    pub(super) fn language_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if let Some(rows) = self.lists_state(cx) {
            return rows;
        }
        let lists = &self.lists;
        let source = lists.source().map(str::to_owned);
        let source_name = source.as_deref().map_or_else(
            || t!("gamesettings3-choose").to_owned(),
            |c| lists.language(c).name,
        );
        let mut rows = vec![row(
            t!("gamesettings5-source-language"),
            t!("gamesettings5-source-language-describe"),
            lists.source_edited(),
            ui::button("gs-source", source_name, Weight::Secondary, true)
                .on_click(cx.listener(|this, _, _, cx| this.toggle_picker(Picker::Source, cx)))
                .into_any_element(),
            None,
        )];
        let languages = lists.languages();
        if lists.picker == Some(Picker::Source) {
            let choices = languages.iter().map(|(l, _)| l.clone()).collect();
            rows.push(self.language_chips(Picker::Source, choices, cx));
        }
        for (n, (language, added)) in languages.iter().enumerate() {
            let code = language.code.clone();
            let is_source = source.as_deref() == Some(code.as_str());
            let translated = lists.translation(&code);
            let describe = if *added {
                t!("gamesettings5-language-added", code = code)
            } else if is_source {
                t!("gamesettings5-language-source", code = code)
            } else {
                code.clone()
            };
            let toggle_code = code.clone();
            let control = h_flex()
                .gap(px(10.))
                .items_center()
                .when(!is_source && !added, |d| {
                    d.child(
                        kit::text(11.5, 16.)
                            .text_color(tokens::text2())
                            .child(t!("gamesettings5-auto-translate")),
                    )
                    .child(kit::toggle(
                        id("gs-translate", n),
                        translated,
                        cx.listener(move |this, _, _, cx| {
                            this.lists.set_translation(&toggle_code, !translated);
                            this.notice = None;
                            cx.notify();
                        }),
                    ))
                })
                .when(!is_source, |d| {
                    d.child(
                        kit::ghost_icon(
                            id("gs-language-remove", n),
                            "x",
                            t!("gamesettings5-remove-language"),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.lists.remove_language(&code);
                            this.notice = None;
                            cx.notify();
                        })),
                    )
                })
                .into_any_element();
            let edited = *added || lists.translation_edited(&language.code);
            rows.push(row(language.name.clone(), describe, edited, control, None));
        }
        let supported: Vec<String> = languages.iter().map(|(l, _)| l.code.clone()).collect();
        rows.push(
            plain_row()
                .child(
                    ui::button(
                        "gs-add-language",
                        t!("gamesettings5-add-language"),
                        Weight::Secondary,
                        true,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_picker(Picker::Add, cx))),
                )
                .into_any_element(),
        );
        if lists.picker == Some(Picker::Add) {
            let choices = lists
                .choices
                .iter()
                .filter(|l| !supported.contains(&l.code))
                .cloned()
                .collect();
            rows.push(self.language_chips(Picker::Add, choices, cx));
        }
        rows
    }

    fn toggle_picker(&mut self, picker: Picker, cx: &mut Context<Self>) {
        self.lists.picker = (self.lists.picker != Some(picker)).then_some(picker);
        cx.notify();
    }

    /// The languages to pick from, wrapped like tags under the row that
    /// opened them.
    fn language_chips(
        &self,
        picker: Picker,
        choices: Vec<Language>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let chips = choices.into_iter().enumerate().map(|(n, language)| {
            let code = language.code.clone();
            h_flex()
                .id(id(&format!("gs-chip-{picker:?}"), n))
                .h(px(24.))
                .px(px(9.))
                .items_center()
                .rounded(px(5.))
                .border_1()
                .border_color(tokens::border2())
                .cursor_pointer()
                .hover(|d| d.bg(tokens::hover()))
                .child(kit::text(12., 16.).child(language.name))
                .on_click(cx.listener(move |this, _, _, cx| {
                    match picker {
                        Picker::Source => this.lists.set_source(&code),
                        Picker::Add => this.lists.add_language(&code),
                    }
                    this.lists.picker = None;
                    this.notice = None;
                    cx.notify();
                }))
        });
        plain_row()
            .child(h_flex().flex_wrap().gap(px(6.)).children(chips))
            .into_any_element()
    }

    /// Passes, then developer products, each its own section.
    pub(super) fn sale_sections(
        &self,
        cx: &mut Context<Self>,
    ) -> Vec<(&'static str, Vec<AnyElement>)> {
        if let Some(rows) = self.lists_state(cx) {
            return vec![(t!("gamesettings5-passes"), rows)];
        }
        [
            (
                SaleKind::Pass,
                t!("gamesettings5-passes"),
                t!("gamesettings5-no-passes"),
            ),
            (
                SaleKind::Product,
                t!("gamesettings5-products"),
                t!("gamesettings5-no-products"),
            ),
        ]
        .into_iter()
        .map(|(kind, title, none)| {
            let items: Vec<&SaleItem> = self
                .lists
                .items()
                .iter()
                .filter(|i| i.kind == kind)
                .collect();
            let rows = if items.is_empty() {
                vec![plain_row()
                    .child(kit::text(12., 16.).text_color(tokens::text2()).child(none))
                    .into_any_element()]
            } else {
                items
                    .into_iter()
                    .map(|item| self.sale_row(item, cx))
                    .collect()
            };
            (title, rows)
        })
        .collect()
    }

    fn sale_row(&self, item: &SaleItem, cx: &mut Context<Self>) -> AnyElement {
        let value = self.lists.item_value(item);
        let key = |part| InputKey::Item(item.kind, item.id, part);
        let edited = self.lists.item_edits(item.kind, item.id).is_some();
        let mut errors: Vec<String> = [ItemPart::Name, ItemPart::Description, ItemPart::Price]
            .into_iter()
            .filter_map(|part| self.invalid.get(&key(part)).cloned())
            .collect();
        if value.for_sale && value.price_robux.is_none() && errors.is_empty() {
            errors.push(t!("gamesettings5-item-price-invalid").to_string());
        }
        if item.locked {
            return row(
                value.name,
                t!("gamesettings5-item-locked"),
                false,
                kit::text(12., 16.)
                    .text_color(tokens::text2())
                    .child(price_words(value.price_robux))
                    .into_any_element(),
                None,
            );
        }
        let (kind, id_) = (item.kind, item.id);
        let for_sale = value.for_sale;
        v_flex()
            .px(px(14.))
            .py(px(10.))
            .gap(px(6.))
            .border_b_1()
            .border_color(tokens::border())
            .child(
                h_flex()
                    .gap(px(10.))
                    .items_center()
                    .child(self.field_box(key(ItemPart::Name), 240.))
                    .when(edited, |d| {
                        d.child(div().size(px(6.)).rounded_full().bg(tokens::accent_line()))
                    })
                    .child(div().flex_1())
                    .child(self.field_box(key(ItemPart::Price), 90.))
                    .child(
                        kit::text(11.5, 16.)
                            .text_color(tokens::text2())
                            .child("Robux"),
                    )
                    .child(
                        kit::text(11.5, 16.)
                            .text_color(tokens::text2())
                            .child(t!("gamesettings5-for-sale")),
                    )
                    .child(kit::toggle(
                        id("gs-for-sale", format!("{kind:?}{id_}")),
                        for_sale,
                        cx.listener(move |this, _, _, cx| {
                            this.lists
                                .edit_item(kind, id_, |u| u.for_sale = Some(!for_sale));
                            this.notice = None;
                            cx.notify();
                        }),
                    )),
            )
            .child(self.field_box(key(ItemPart::Description), 520.))
            .children(
                errors
                    .into_iter()
                    .map(|e| kit::text(11.5, 16.).text_color(ui::red()).child(e)),
            )
            .into_any_element()
    }
}

fn price_words(price: Option<u32>) -> String {
    price.map_or_else(
        || t!("gamesettings5-no-price").to_owned(),
        |p| format!("{p} Robux"),
    )
}
