//! The dock's toolbar: the folders when the tree doesn't fit, the search,
//! sort, tile size, import and refresh, and the line about signing in.

use gpui_kit::assets::IconName;
use gpui_kit::component::input::Input;
use gpui_kit::component::slider::{SliderEvent, SliderState, SliderValue};
use gpui_kit::component::{h_flex, v_flex, Icon};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::facts::Account;
use super::filter::Folder;
use super::Shell;
use crate::launcher::ui::{self, Weight};
use crate::settings::AssetBrowser;
use crate::shell::chrome;
use crate::shell::menu::{self, MenuId};
use crate::shell::ribbon::model_tiles::import_items;
use crate::shell::rows::rail_slider;
use crate::tokens;

impl Shell {
    /// The folders when they don't fit beside, search, sort, size, import
    /// and refresh.
    pub(super) fn asset_toolbar(
        &mut self,
        side: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let folders = (!side).then(|| self.asset_folder_menu(cx));
        let search = self.asset_search(cx);
        let zoom = self.asset_zoom(cx);
        let size = self.asset_manager.prefs.size();
        if zoom.read(cx).value().end() != size {
            zoom.update(cx, |zoom, cx| zoom.set_value(size, window, cx));
        }
        let assets = self.asset_manager.folder != Folder::Places;
        let sort = menu::dropdown(
            self,
            MenuId::AssetSort,
            chrome::icon_trigger(
                "assets-sort",
                IconName::ArrowUpDown,
                t!("assetmanager-sort"),
            ),
            self.asset_sort_items(),
            cx,
        );
        let import = menu::dropdown(
            self,
            MenuId::AssetImport,
            chrome::icon_trigger("assets-import", IconName::Upload, t!("assetmanager-import")),
            import_items(),
            cx,
        );
        let refresh = chrome::icon_button(
            "assets-refresh",
            IconName::RefreshCw,
            t!("assetmanager-refresh"),
        )
        .on_click(cx.listener(|shell, _, _, cx| shell.refresh_assets(cx)));
        let tools = h_flex()
            .flex_none()
            .gap(px(6.))
            .items_center()
            .when(assets, |this| {
                let zoom = div()
                    .w(tokens::scaled(if side { 84. } else { 56. }))
                    .flex_none()
                    .child(rail_slider(&zoom, cx));
                this.child(sort).child(zoom)
            })
            .when(!crate::offline::blocked(), |this| this.child(import))
            .child(refresh);
        let row = |first: Option<AnyElement>| {
            h_flex()
                .flex_none()
                .w_full()
                .gap(px(6.))
                .items_center()
                .children(first)
        };
        let Some(folders) = folders else {
            return row(search).child(tools).into_any_element();
        };
        v_flex()
            .flex_none()
            .w_full()
            .gap(px(6.))
            .child(row(Some(folders)).child(tools))
            .child(row(search))
            .into_any_element()
    }

    fn asset_search(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let query = self.asset_manager.query.clone()?;
        let typed = !query.read(cx).value().is_empty();
        let focus = query.read(cx).focus_handle(cx);
        self.tab_order.register(&focus);
        let clear = typed.then(|| {
            let query = query.clone();
            div()
                .id("assets-search-clear")
                .flex_none()
                .size(px(18.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(tokens::radius_tiny())
                .cursor_pointer()
                .hover(|this| tokens::hover_fx(this).bg(tokens::hover()))
                .on_click(move |_, window, cx| {
                    query.update(cx, |query, cx| query.set_value("", window, cx));
                })
                .child(Icon::new(IconName::X).size(px(12.)))
        });
        Some(
            h_flex()
                .track_focus(&focus)
                .focus(|this| this.border_color(tokens::accent_line()))
                .flex_1()
                .min_w_0()
                .h(px(28.))
                .pl(px(10.))
                .pr(px(5.))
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
                .children(clear)
                .into_any_element(),
        )
    }

    /// The open folder, and a menu of the rest.
    fn asset_folder_menu(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let open = self.asset_manager.folder;
        let row = self
            .asset_folders()
            .into_iter()
            .flatten()
            .find(|row| row.folder == open);
        let (label, icon) = match row {
            Some(row) => (row.label, row.icon),
            None => (t!("assetmanager-source-place").into(), IconName::Images),
        };
        let trigger = h_flex()
            .id("assets-folder")
            .w_full()
            .min_w_0()
            .h(px(28.))
            .px(px(9.))
            .gap(px(7.))
            .items_center()
            .rounded(tokens::radius())
            .bg(tokens::field_select())
            .border_1()
            .border_color(tokens::border())
            .text_size(tokens::text_sm())
            .text_color(tokens::text())
            .cursor_pointer()
            .child(Icon::new(icon).size(px(13.)).flex_none())
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .child(label),
            )
            .child(
                Icon::new(IconName::ChevronDown)
                    .size(px(12.))
                    .flex_none()
                    .text_color(tokens::text3()),
            );
        let items = self.asset_folder_items();
        let dropdown = menu::dropdown(
            self,
            MenuId::AssetFolder,
            chrome::Trigger::new(trigger),
            items,
            cx,
        );
        div().flex_1().min_w_0().child(dropdown).into_any_element()
    }

    fn asset_zoom(&mut self, cx: &mut Context<Self>) -> Entity<SliderState> {
        if let Some(zoom) = &self.asset_manager.zoom {
            return zoom.clone();
        }
        let (small, large) = AssetBrowser::SIZES;
        let zoom = cx.new(|_| SliderState::new().min(small).max(large).step(1.));
        cx.subscribe(&zoom, |shell, _, event: &SliderEvent, cx| match event {
            SliderEvent::Change(SliderValue::Single(size)) => {
                shell.asset_manager.prefs.set_size(*size);
                cx.notify();
            }
            SliderEvent::Release(_) => shell.save_settings(),
            SliderEvent::Change(_) => {}
        })
        .detach();
        self.asset_manager.zoom = Some(zoom.clone());
        zoom
    }

    /// One line on why makers aren't known, and what to do about it.
    pub(super) fn asset_account(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (text, button): (SharedString, _) = match &self.asset_manager.facts.account {
            Account::Unasked | Account::Ready => return None,
            Account::SignedOut => {
                let sign_in = ui::button(
                    "assets-sign-in",
                    t!("assetmanager-sign-in"),
                    Weight::Secondary,
                    true,
                )
                .on_click(cx.listener(|shell, _, _, cx| {
                    shell.open_settings_on("account", cx);
                }));
                (t!("assetmanager-makers-signed-out").into(), Some(sign_in))
            }
            Account::Offline => (t!("assetmanager-makers-offline").into(), None),
            Account::NotTheirs => (t!("assetmanager-not-your-game").into(), None),
            Account::Failed(why) => (t!("assetmanager-makers-failed", error = why).into(), None),
        };
        Some(
            h_flex()
                .flex_none()
                .w_full()
                .min_h(px(30.))
                .pl(px(10.))
                .pr(px(4.))
                .py(px(3.))
                .gap(px(8.))
                .items_center()
                .rounded(tokens::radius())
                .bg(tokens::field_select())
                .text_size(tokens::text_sm())
                .line_height(tokens::line_sm())
                .text_color(tokens::text2())
                .child(ui::icon("user-x", 13.).flex_none())
                .child(div().flex_1().min_w_0().whitespace_normal().child(text))
                .children(button)
                .into_any_element(),
        )
    }
}
