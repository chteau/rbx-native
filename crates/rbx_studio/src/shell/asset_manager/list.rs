//! The assets as a list, one to a row, with columns that sort.

use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, Icon};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::collect::Kind;
use super::drag::DraggedAssets;
use super::facts::{bytes_label, Rights};
use super::filter::{uses, SortBy};
use super::tiles::line;
use super::{Shell, Shown};
use crate::tokens;

/// The columns that drop out as the dock narrows, and the width each needs.
const COLUMNS: [(SortBy, f32); 4] = [
    (SortBy::Kind, 86.),
    (SortBy::Uses, 52.),
    (SortBy::Maker, 104.),
    (SortBy::Size, 64.),
];
/// What the name keeps, whatever is dropped.
const NAME: f32 = 150.;

/// The columns that fit beside the name in `width`: first come, first kept.
fn columns(width: f32) -> Vec<(SortBy, f32)> {
    let mut left = width - NAME;
    COLUMNS
        .into_iter()
        .take_while(|(_, column)| {
            left -= column;
            left >= 0.
        })
        .collect()
}

impl Shell {
    fn asset_columns(&self) -> Vec<(SortBy, f32)> {
        let width = f32::from(self.asset_manager.grid_size.get().width);
        columns(width / f32::from(tokens::scaled(1.)))
    }

    /// The column names, each a button that sorts by it.
    pub(super) fn asset_list_head(&self, cx: &mut Context<Self>) -> AnyElement {
        let sort = self.asset_manager.sort;
        let head = |by: SortBy, cx: &mut Context<Self>| {
            let arrow = (sort.by == by).then(|| {
                let icon = match sort.descending {
                    true => IconName::ChevronDown,
                    false => IconName::ChevronUp,
                };
                Icon::new(icon).size(px(11.)).flex_none()
            });
            h_flex()
                .id(SharedString::from(format!("assets-column-{by:?}")))
                .h_full()
                .gap(px(3.))
                .items_center()
                .cursor_pointer()
                .hover(|this| tokens::hover_fx(this).text_color(tokens::text()))
                .when(sort.by == by, |this| this.text_color(tokens::text()))
                .on_click(cx.listener(move |shell, _, _, cx| shell.sort_assets(by, cx)))
                .child(line(by.label()))
                .children(arrow)
        };
        let columns: Vec<AnyElement> = self
            .asset_columns()
            .into_iter()
            .map(|(by, width)| {
                head(by, cx)
                    .w(tokens::scaled(width))
                    .flex_none()
                    .into_any_element()
            })
            .collect();
        h_flex()
            .flex_none()
            .w_full()
            .h(tokens::scaled(24.))
            .px(px(8.))
            .items_center()
            .border_b_1()
            .border_color(tokens::border())
            .text_size(tokens::text_xs())
            .text_color(tokens::text3())
            .child(head(SortBy::Name, cx).flex_1().min_w_0())
            .children(columns)
            .into_any_element()
    }

    pub(super) fn asset_list_row(
        &mut self,
        shown: &Shown,
        row: usize,
        many: Option<&DraggedAssets>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(asset) = shown.get(row) else {
            return div().into_any_element();
        };
        let kind = self.asset_manager.facts.kind(asset);
        let picture = self.asset_picture(asset, kind, 20.);
        let facts = &self.asset_manager.facts;
        let picked = self.asset_manager.selection.has(&asset.key);
        let left_out = matches!(facts.rights(&asset.key), Rights::Somebody | Rights::Roblox);
        let cells: Vec<Div> = self
            .asset_columns()
            .into_iter()
            .map(|(by, width)| {
                let text = match by {
                    SortBy::Name => String::new(),
                    SortBy::Kind => kind.label().to_owned(),
                    SortBy::Uses => uses(asset).to_string(),
                    SortBy::Maker => facts.maker(&asset.key).unwrap_or("\u{2013}").to_owned(),
                    SortBy::Size => facts
                        .size(&asset.key)
                        .map_or("\u{2013}".to_owned(), |size| bytes_label(size.bytes)),
                };
                line(text)
                    .w(tokens::scaled(width))
                    .pr(px(8.))
                    .flex_none()
                    .when(by == SortBy::Maker && left_out, |this| {
                        this.text_color(tokens::warning())
                    })
            })
            .collect();
        let missing = facts.is_missing(&asset.key) || facts.is_refused(&asset.key);
        let element = h_flex()
            .id(SharedString::from(format!("asset-{}", asset.key.uri())))
            .w_full()
            .h(tokens::scaled(30.))
            .px(px(8.))
            .items_center()
            .rounded(tokens::radius_tiny())
            .cursor_pointer()
            .text_size(tokens::text_sm())
            .line_height(tokens::line_sm())
            .text_color(tokens::text2())
            .map(|this| match picked {
                true => this.bg(tokens::accent_soft()),
                false => this.hover(|this| tokens::hover_fx(this).bg(tokens::hover())),
            })
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(8.))
                    .pr(px(8.))
                    .items_center()
                    .child(
                        div()
                            .flex_none()
                            .size(px(22.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .overflow_hidden()
                            .rounded(tokens::radius_tiny())
                            .when(kind != Kind::Sound, |this| this.bg(tokens::tile()))
                            .child(picture),
                    )
                    .child(line(facts.name(asset)).text_color(match picked {
                        true => tokens::check_on(),
                        false => tokens::text(),
                    }))
                    .children(missing.then(|| {
                        Icon::new(IconName::TriangleAlert)
                            .size(px(12.))
                            .flex_none()
                            .text_color(tokens::warning())
                    })),
            )
            .children(cells);
        self.asset_handles(element, asset, many, cx)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[::core::prelude::v1::test]
    fn a_narrow_list_keeps_the_name_and_drops_from_the_right() {
        assert_eq!(columns(600.).len(), 4);
        let middle: Vec<SortBy> = columns(300.).into_iter().map(|(by, _)| by).collect();
        assert_eq!(middle, [SortBy::Kind, SortBy::Uses]);
        assert!(columns(160.).is_empty());
    }
}
