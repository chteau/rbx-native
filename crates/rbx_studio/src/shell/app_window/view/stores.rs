//! What the game sells and shows, and what the stores want of the app.

use std::path::Path;

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rbx_player::export::Target;
use rbx_player::together::Mode;

use super::super::AppWindow;
use super::{card, choice, field, note};
use crate::app_export::stores::{is_phone, AdsFrom};
use crate::launcher::ui;
use crate::tokens;

/// What a click on something in the card does.
type Act = fn(&mut AppWindow, &mut Context<AppWindow>);

fn label(text: &'static str) -> Div {
    ui::text(12., 16.).text_color(tokens::text2()).child(text)
}

/// A choice as tall as a button, with a glyph and a word.
fn chip(
    id: &'static str,
    glyph: &'static str,
    text: impl Into<SharedString>,
    on: bool,
    busy: bool,
) -> Stateful<Div> {
    choice(id, on, busy)
        .h(px(32.))
        .px(px(12.))
        .min_w_0()
        .flex()
        .items_center()
        .gap(px(7.))
        .child(ui::icon(glyph, 13.).flex_none())
        .child(ui::text(12.5, 17.).min_w_0().truncate().child(text.into()))
}

fn file_name(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

impl AppWindow {
    /// A [`chip`] that does `act`.
    fn does(&self, chip: Stateful<Div>, act: Act, cx: &mut Context<Self>) -> Stateful<Div> {
        match self.busy() {
            true => chip,
            false => chip.on_click(cx.listener(move |this, _, _, cx| {
                act(this, cx);
                cx.notify();
            })),
        }
    }

    pub(super) fn stores_card(&self, cx: &mut Context<Self>) -> Div {
        let phone = is_phone(self.target);
        card(
            t!("appexport-card-stores"),
            t!("appexport-card-stores-hint"),
            v_flex()
                .gap(px(14.))
                .child(self.version_row(cx))
                .child(self.products_row(cx))
                .when(phone, |el| el.child(self.ads_row(cx))),
        )
    }

    fn version_row(&self, cx: &mut Context<Self>) -> Div {
        let busy = self.busy();
        let numbers = h_flex()
            .gap(px(10.))
            .child(field(t!("appexport-version"), "tag", &self.version, busy).w(px(170.)))
            .child(field(t!("appexport-code"), "cloud-upload", &self.code, busy).w(px(170.)));
        if self.target != Target::Android {
            return v_flex().child(numbers);
        }
        let bundle = self.stores.bundle;
        let apk = chip("app-export-apk", "package", "APK", !bundle, busy);
        let aab = chip(
            "app-export-aab",
            "store",
            t!("appexport-bundle"),
            bundle,
            busy,
        );
        let kinds = h_flex()
            .gap(px(8.))
            .child(self.does(apk, |this, _| this.stores.bundle = false, cx))
            .child(self.does(aab, |this, _| this.stores.bundle = true, cx))
            .when(bundle, |el| {
                let name = match &self.stores.key {
                    Some(key) => file_name(key),
                    None => t!("appexport-upload-key").to_owned(),
                };
                let on = self.stores.key.is_some();
                let key = chip("app-export-upload-key", "file", name, on, busy);
                el.child(self.does(key, |this, cx| this.choose_key(cx), cx))
            });
        v_flex()
            .gap(px(12.))
            .child(numbers)
            .child(kinds)
            .when(bundle, |el| {
                el.child(note("info", tokens::text3(), t!("appexport-bundle-about")))
            })
    }

    fn products_row(&self, cx: &mut Context<Self>) -> Div {
        let busy = self.busy();
        let products = self.stores.products.as_deref();
        let name = products.map_or_else(|| t!("appexport-products-choose").to_owned(), file_name);
        let list = chip(
            "app-export-products",
            "file-text",
            name,
            products.is_some(),
            busy,
        );
        let row = h_flex()
            .gap(px(8.))
            .child(self.does(list, |this, cx| this.choose_products(cx), cx))
            .when(products.is_some(), |el| {
                let test = chip(
                    "app-export-test-store",
                    "flask-conical",
                    t!("appexport-test-store"),
                    self.stores.test_store,
                    busy,
                );
                let none = chip(
                    "app-export-no-products",
                    "x",
                    t!("appexport-nothing"),
                    false,
                    busy,
                );
                el.child(self.does(
                    test,
                    |this, _| this.stores.test_store = !this.stores.test_store,
                    cx,
                ))
                .child(self.does(none, |this, _| this.stores.products = None, cx))
            });
        let about = match products {
            None => None,
            Some(_) if self.play == Mode::Friends => Some((
                "triangle-alert",
                ui::accent(),
                t!("appexport-products-friends"),
            )),
            Some(_) if self.stores.test_store => {
                Some(("triangle-alert", ui::accent(), t!("appexport-test-about")))
            }
            Some(_) if !is_phone(self.target) => {
                Some(("info", tokens::text3(), t!("appexport-products-computer")))
            }
            Some(_) => None,
        };
        v_flex()
            .gap(px(6.))
            .child(label(t!("appexport-products")))
            .child(row)
            .children(about.map(|(glyph, color, text)| note(glyph, color, text)))
    }

    fn ads_row(&self, cx: &mut Context<Self>) -> Div {
        let busy = self.busy();
        let kids = self.stores.kids;
        // A game for children has none, whatever was chosen before.
        let ads = match kids {
            true => &AdsFrom::Nowhere,
            false => &self.stores.ads,
        };
        let none = chip(
            "app-export-no-ads",
            "x",
            t!("appexport-ads-none"),
            *ads == AdsFrom::Nowhere,
            busy,
        );
        let test = chip(
            "app-export-test-ads",
            "flask-conical",
            t!("appexport-ads-test"),
            *ads == AdsFrom::Test,
            busy || kids,
        );
        let (name, own) = match ads {
            AdsFrom::File(file) => (file_name(file), true),
            _ => (t!("appexport-ads-choose").to_owned(), false),
        };
        let file = chip("app-export-ads", "file-text", name, own, busy || kids);
        let children = chip("app-export-kids", "users", t!("appexport-kids"), kids, busy);
        let mut row = h_flex().gap(px(8.)).child(self.does(
            none,
            |this, _| this.stores.ads = AdsFrom::Nowhere,
            cx,
        ));
        row = match kids {
            true => row.child(test.opacity(0.5)).child(file.opacity(0.5)),
            false => row
                .child(self.does(test, |this, _| this.stores.ads = AdsFrom::Test, cx))
                .child(self.does(file, |this, cx| this.choose_ads(cx), cx)),
        };
        v_flex()
            .gap(px(6.))
            .child(label(t!("appexport-ads")))
            .child(row)
            .child(h_flex().child(self.does(
                children,
                |this, _| this.stores.kids = !this.stores.kids,
                cx,
            )))
            .child(note("info", tokens::text3(), t!("appexport-ads-about")))
    }
}
