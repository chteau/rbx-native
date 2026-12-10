//! "Updated to vX.Y.Z": the first launch of an update says so once, in the
//! bottom-right corner of whichever window opens first (Home or the editor),
//! with a link to the release notes. It goes away by itself.
//!
//! On Android the same corner offers the APK the updater downloaded and
//! checked, with an Install button that hands it to the system installer.

use std::time::Duration;

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{Installed, Status};
use crate::launcher::ui::icon_exists;
use crate::tokens;

/// Long enough to notice and click "What's new".
const SHOWN: Duration = Duration::from_secs(12);

pub(crate) struct UpdateToast {
    notice: Option<Installed>,
}

struct Shared(Entity<UpdateToast>);

impl Global for Shared {}

/// The toast, for a window's root to add; `None` when there was no update or
/// it has gone.
pub(crate) fn toast(cx: &mut App) -> Option<AnyView> {
    if let Some(prompt) = apk_prompt(cx) {
        return Some(prompt);
    }
    if !cx.has_global::<Shared>() {
        let notice = super::take_notice()?;
        let toast = cx.new(|cx| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(SHOWN).await;
                let _ = this.update(cx, |toast: &mut UpdateToast, cx| toast.dismiss(cx));
            })
            .detach();
            UpdateToast {
                notice: Some(notice),
            }
        });
        cx.set_global(Shared(toast));
    }
    let toast = cx.global::<Shared>().0.clone();
    toast.read(cx).notice.is_some().then(|| toast.into())
}

impl UpdateToast {
    fn dismiss(&mut self, cx: &mut Context<Self>) {
        self.notice = None;
        cx.notify();
    }
}

fn glyph(name: &'static str, size: f32) -> component::Icon {
    debug_assert!(icon_exists(name), "no icon named {name}");
    component::Icon::empty()
        .path(SharedString::from(format!("icons/{name}.svg")))
        .size(px(size))
}

impl Render for UpdateToast {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(notice) = &self.notice else {
            return div().into_any_element();
        };
        let notes = notice.notes.clone();
        div()
            .absolute()
            // Clear of the editor's Command Bar.
            .bottom(px(52.))
            .right(px(16.))
            .child(
                h_flex()
                    .id("update-toast")
                    .debug_selector(|| "update-toast".into())
                    .gap(px(10.))
                    .py(px(10.))
                    .pl(px(12.))
                    .pr(px(8.))
                    .items_center()
                    .rounded(tokens::radius_container())
                    .bg(tokens::field_select())
                    .shadow(tokens::elevation())
                    .font_family(tokens::font_ui())
                    .text_size(px(12.5))
                    .line_height(px(17.))
                    .text_color(tokens::text())
                    .child(
                        div()
                            .text_color(tokens::diff_add())
                            .child(glyph("circle-check", 16.)),
                    )
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(t!("updater-toast-title", version = notice.version)),
                    )
                    .child(
                        div()
                            .id("update-toast-notes")
                            .px(px(6.))
                            .rounded(px(4.))
                            .cursor_pointer()
                            .text_color(tokens::check_on())
                            .hover(|this| this.bg(tokens::hover()))
                            .child(t!("updater-toast-notes"))
                            .on_click(move |_, _, cx| cx.open_url(&notes)),
                    )
                    .child(
                        div()
                            .id("update-toast-close")
                            .p(px(4.))
                            .rounded(px(4.))
                            .cursor_pointer()
                            .text_color(tokens::text2())
                            .hover(|this| this.bg(tokens::hover()).text_color(tokens::text()))
                            .child(glyph("x", 13.))
                            .tooltip(|window, cx| {
                                crate::shell::tooltip::text(t!("updater-toast-dismiss"), window, cx)
                            })
                            .on_click(cx.listener(|toast, _, _, cx| toast.dismiss(cx))),
                    ),
            )
            .into_any_element()
    }
}

/// Android: "vX is downloaded and checked" with an Install button, while
/// the updater holds a checked APK. Keeps what the last Install said (the
/// "install unknown apps" screen opening, the first time).
/// Android's update banner ("vX is out · N MB [Update]") and the sheet it
/// opens: the release notes, the download's progress, the checksum's
/// verdict, then Install, which saves the open place and hands the APK to
/// the system's installer. Never in the way: the banner can be dismissed,
/// and nothing happens until Update is tapped.
struct ApkPrompt {
    sheet: bool,
    dismissed: bool,
    said: Option<String>,
}

struct SharedPrompt(Entity<ApkPrompt>);

impl Global for SharedPrompt {}

fn apk_prompt(cx: &mut App) -> Option<AnyView> {
    let offered = matches!(
        super::status(),
        Status::Available(_) | Status::Downloaded(..)
    ) || (super::running() && super::progress().is_some());
    if !offered {
        return None;
    }
    if !cx.has_global::<SharedPrompt>() {
        let prompt = cx.new(|_| ApkPrompt {
            sheet: false,
            dismissed: false,
            said: None,
        });
        cx.set_global(SharedPrompt(prompt));
    }
    let prompt = cx.global::<SharedPrompt>().0.clone();
    let shown = !prompt.read(cx).dismissed || prompt.read(cx).sheet;
    shown.then(|| prompt.into())
}

fn megabytes(bytes: u64) -> String {
    format!("{:.0}", bytes as f64 / (1 << 20) as f64)
}

impl ApkPrompt {
    fn banner(&self, cx: &mut Context<Self>) -> AnyElement {
        let (version, bytes) = match super::status() {
            Status::Available(offer) => (offer.version.to_string(), offer.bytes),
            Status::Downloaded(version, _) => (version.to_string(), 0),
            _ => (String::new(), super::progress().map_or(0, |(_, all)| all)),
        };
        let line = match bytes {
            0 => t!("mobileui-update-out", version = version),
            _ => t!(
                "mobileui-update-out-size",
                version = version,
                size = megabytes(bytes)
            ),
        };
        h_flex()
            .id("update-banner")
            .occlude()
            .absolute()
            .top(px(8.))
            .left(px(8.))
            .right(px(8.))
            .h(px(56.))
            .pl(px(14.))
            .pr(px(6.))
            .gap(px(10.))
            .items_center()
            .rounded(tokens::radius_container())
            .bg(tokens::field_select())
            .shadow(tokens::elevation())
            .font_family(tokens::font_ui())
            .text_size(px(14.))
            .text_color(tokens::text())
            .child(
                div()
                    .text_color(tokens::check_on())
                    .child(glyph("circle-arrow-up", 20.)),
            )
            .child(div().flex_1().truncate().child(line))
            .child(
                div()
                    .id("update-open")
                    .h(px(44.))
                    .px(px(16.))
                    .flex()
                    .items_center()
                    .rounded(tokens::radius_container())
                    .bg(tokens::check_on())
                    .text_color(rgb(0xffffff))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(t!("mobileui-update"))
                    .on_click(cx.listener(|prompt, _, _, cx| {
                        prompt.sheet = true;
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .id("update-dismiss")
                    .size(px(44.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(tokens::radius_container())
                    .text_color(tokens::text2())
                    .child(glyph("x", 16.))
                    .on_click(cx.listener(|prompt, _, _, cx| {
                        prompt.dismissed = true;
                        cx.notify();
                    })),
            )
            .with_animation(
                "update-banner-in",
                Animation::new(Duration::from_millis(220)).with_easing(tokens::easing_soft),
                |this, delta| this.opacity(delta).mt(px(-12. * (1. - delta))),
            )
            .into_any_element()
    }

    fn sheet(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let status = super::status();
        let downloading = super::running();
        if downloading {
            // The download runs on its own thread: look again shortly.
            cx.spawn(async |prompt, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(250))
                    .await;
                let _ = prompt.update(cx, |_, cx| cx.notify());
            })
            .detach();
        }
        let (title, notes) = match &status {
            Status::Available(offer) => (
                t!(
                    "mobileui-update-whats-new",
                    version = offer.version.to_string()
                ),
                offer.notes.clone(),
            ),
            Status::Downloaded(version, _) => (
                t!("mobileui-update-whats-new", version = version.to_string()),
                String::new(),
            ),
            _ => (t!("mobileui-update").to_owned(), String::new()),
        };
        let progress = super::progress().map(|(got, all)| {
            let fraction = if all > 0 { got as f32 / all as f32 } else { 0. };
            v_flex()
                .gap(px(6.))
                .child(
                    div()
                        .h(px(6.))
                        .w_full()
                        .rounded_full()
                        .bg(tokens::track())
                        .child(
                            div()
                                .h_full()
                                .w(relative(fraction.min(1.)))
                                .rounded_full()
                                .bg(tokens::check_on()),
                        ),
                )
                .child(
                    div()
                        .text_size(px(12.5))
                        .text_color(tokens::text2())
                        .child(t!(
                            "mobileperf-update-downloading",
                            received = got >> 20,
                            expected = all >> 20
                        )),
                )
        });
        let action = match &status {
            Status::Available(_) if !downloading => Some(
                big_button("update-download", t!("mobileui-update-download")).on_click(
                    cx.listener(|_, _, _, cx| {
                        super::download_offer();
                        cx.notify();
                    }),
                ),
            ),
            Status::Downloaded(_, apk) => {
                let apk = apk.clone();
                Some(
                    big_button("update-install", t!("mobileperf-update-install")).on_click(
                        cx.listener(move |prompt, _, _, cx| {
                            // The open place first: the install restarts the app.
                            crate::shell::autosave_before_update(cx);
                            prompt.said = crate::mobile::install_apk(&apk).err();
                            cx.notify();
                        }),
                    ),
                )
            }
            _ => None,
        };
        let failed = match &status {
            Status::Failed(error) => Some(error.clone()),
            _ => None,
        };
        div()
            .absolute()
            .inset_0()
            .child(
                div()
                    .id("update-scrim")
                    .absolute()
                    .inset_0()
                    .bg(tokens::veil())
                    .on_click(cx.listener(|prompt, _, _, cx| {
                        prompt.sheet = false;
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(
                        v_flex()
                            .id("update-sheet")
                            .occlude()
                            .w_full()
                            .max_w(px(560.))
                            .max_h(window.viewport_size().height * 0.8)
                            .p(px(20.))
                            .gap(px(12.))
                            .rounded_t(tokens::radius_container())
                            .bg(tokens::field_select())
                            .shadow(tokens::elevation())
                            .font_family(tokens::font_ui())
                            .text_color(tokens::text())
                            .child(
                                div()
                                    .text_size(px(18.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(tokens::text_strong())
                                    .child(title),
                            )
                            .when(!notes.trim().is_empty(), |this| {
                                this.child(
                                    div()
                                        .id("update-notes")
                                        .flex_1()
                                        .min_h(px(80.))
                                        .overflow_y_scroll()
                                        .text_size(px(14.))
                                        .line_height(px(20.))
                                        .text_color(tokens::text2())
                                        .child(notes.replace("**", "").replace("## ", "")),
                                )
                            })
                            .children(progress)
                            .when(matches!(status, Status::Downloaded(..)), |this| {
                                this.child(
                                    h_flex()
                                        .gap(px(8.))
                                        .items_center()
                                        .text_size(px(14.))
                                        .text_color(tokens::diff_add())
                                        .child(glyph("circle-check", 16.))
                                        .child(t!("mobileui-update-verified")),
                                )
                            })
                            .children(failed.map(|error| {
                                div()
                                    .text_size(px(13.))
                                    .text_color(tokens::text_error())
                                    .child(t!("settingswindow3-updates-failed", error = error))
                            }))
                            .children(action)
                            .children(self.said.clone().map(|said| {
                                div()
                                    .text_size(px(13.))
                                    .text_color(tokens::text2())
                                    .child(said)
                            })),
                    ),
            )
            .into_any_element()
    }
}

fn big_button(id: &'static str, label: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(52.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(tokens::radius_container())
        .bg(tokens::check_on())
        .text_color(rgb(0xffffff))
        .text_size(px(15.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(label)
}

impl Render for ApkPrompt {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .absolute()
            .inset_0()
            .when(!self.dismissed && !self.sheet, |this| {
                this.child(self.banner(cx))
            })
            .when(self.sheet, |this| this.child(self.sheet(window, cx)))
    }
}
