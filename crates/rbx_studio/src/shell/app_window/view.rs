//! How Export as App looks: the app itself, the systems, the style of its
//! interface, the assets, and a footer that says what is going on.

use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rbx_player::body::Body;
use rbx_player::export::Target;
use rbx_player::policy::{Reason, Verdict};
use rbx_player::report::Entry;
use rbx_player::together::Mode;
use rbx_sim::own::Style;

use super::{AppWindow, Phase};
use crate::app_export::job::{Doing, Made};
use crate::app_export::players::{server_system, TARGETS};
use crate::app_export::Step;
use crate::launcher::ui::{self, Weight};
use crate::tokens;

mod stores;

/// Assets listed one by one; the rest are counted.
const LISTED: usize = 60;

pub(super) fn card(title: &'static str, hint: &'static str, body: impl IntoElement) -> Div {
    v_flex()
        .flex_none()
        .gap(px(14.))
        .p(px(16.))
        .rounded(px(8.))
        .bg(ui::panel())
        .border_1()
        .border_color(tokens::border())
        .child(
            v_flex()
                .gap(px(2.))
                .child(
                    ui::text(14., 20.)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(tokens::text_strong())
                        .child(title),
                )
                .child(ui::text(12., 17.).text_color(tokens::text2()).child(hint)),
        )
        .child(body)
}

fn field(label: &'static str, glyph: &'static str, state: &Entity<InputState>, busy: bool) -> Div {
    v_flex()
        .gap(px(5.))
        .child(ui::text(12., 16.).text_color(tokens::text2()).child(label))
        .child(
            ui::field_frame(None, ui::panel2(), tokens::border(), glyph).child(
                div().flex_1().min_w_0().h_full().child(
                    Input::new(state)
                        .appearance(false)
                        .h_full()
                        .px(px(0.))
                        .text_size(px(12.5))
                        .text_color(tokens::text())
                        .disabled(busy),
                ),
            ),
        )
}

/// One of a few things to choose from, lit when chosen.
pub(super) fn choice(id: impl Into<ElementId>, on: bool, busy: bool) -> Stateful<Div> {
    div()
        .id(id.into())
        .rounded(px(6.))
        .border_1()
        .when(!busy, |el| el.cursor_pointer())
        .map(|el| match on {
            true => el
                .bg(tokens::accent_soft())
                .border_color(tokens::accent_line())
                .text_color(tokens::text_strong()),
            false => el
                .bg(ui::panel2())
                .border_color(tokens::border())
                .text_color(tokens::text())
                .when(!busy, |el| el.hover(|s| s.bg(tokens::hover()))),
        })
}

pub(super) fn note(glyph: &'static str, color: Rgba, text: impl Into<SharedString>) -> Div {
    h_flex()
        .items_start()
        .gap(px(8.))
        .child(
            div()
                .pt(px(2.))
                .flex_none()
                .text_color(color)
                .child(ui::icon(glyph, 14.)),
        )
        .child(
            ui::text(12., 18.)
                .flex_1()
                .min_w_0()
                .text_color(tokens::text2())
                .child(text.into()),
        )
}

fn why(entry: &Entry) -> String {
    let Verdict::Blocked(reason) = entry.verdict else {
        return String::new();
    };
    match (reason, &entry.maker) {
        (Reason::Others, Some(maker)) => t!("appexport-why-by", maker = maker),
        (Reason::Others, None) => t!("appexport-why-others").to_owned(),
        (Reason::Roblox | Reason::RobloxWeb, _) => t!("appexport-why-roblox").to_owned(),
        (Reason::Unconfirmed | Reason::Unanswered, _) => t!("appexport-why-unknown").to_owned(),
        (Reason::NotLoaded, _) => t!("appexport-why-not-loaded").to_owned(),
        (Reason::Gone, _) => t!("assetmanager-local-gone").to_owned(),
    }
}

fn left_out(entry: &Entry) -> Div {
    let (glyph, color) = match entry.replacement {
        Some(_) => ("check", ui::green()),
        None => ("x", tokens::text3()),
    };
    h_flex()
        .h(px(44.))
        .flex_none()
        .gap(px(10.))
        .px(px(10.))
        .border_t_1()
        .border_color(tokens::border())
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(
                    ui::mono(11.5, 16.)
                        .truncate()
                        .text_color(tokens::text())
                        .child(entry.name.clone()),
                )
                .child(
                    ui::text(11., 15.)
                        .truncate()
                        .text_color(tokens::text3())
                        .child(entry.users.first.first().cloned().unwrap_or_default()),
                ),
        )
        .child(
            ui::text(11.5, 16.)
                .w(px(170.))
                .flex_none()
                .truncate()
                .text_color(tokens::text2())
                .child(why(entry)),
        )
        .child(
            h_flex()
                .w(px(120.))
                .flex_none()
                .gap(px(5.))
                .text_color(color)
                .child(ui::icon(glyph, 12.))
                .child(ui::text(11.5, 16.).child(match entry.replacement {
                    Some(_) => t!("appexport-replaced"),
                    None => t!("appexport-missing"),
                })),
        )
}

impl AppWindow {
    fn app_card(&self, cx: &mut Context<Self>) -> Div {
        let busy = self.busy();
        let picture = choice("app-export-icon", false, busy)
            .size(px(84.))
            .flex_none()
            .overflow_hidden()
            .flex()
            .items_center()
            .justify_center()
            .text_color(tokens::text3())
            .map(|el| match self.icon_image() {
                Some(path) => el.child(img(path).size_full().object_fit(ObjectFit::Cover)),
                None => el.child(
                    v_flex()
                        .items_center()
                        .gap(px(6.))
                        .child(ui::icon("image", 20.))
                        .child(ui::text(11., 14.).child(t!("appexport-icon"))),
                ),
            })
            .when(!busy, |el| {
                el.on_click(cx.listener(|this, _, _, cx| this.choose_icon(cx)))
            });
        let fields = v_flex()
            .flex_1()
            .min_w_0()
            .gap(px(10.))
            .child(field(t!("appexport-title"), "tag", &self.title, busy))
            .child(field(t!("appexport-id"), "package", &self.id, busy));
        card(
            t!("appexport-card-app"),
            t!("appexport-card-app-hint"),
            h_flex()
                .items_start()
                .gap(px(16.))
                .child(picture)
                .child(fields),
        )
    }

    fn system_card(&self, cx: &mut Context<Self>) -> Div {
        let busy = self.busy();
        let systems = TARGETS.map(|target| {
            choice(target.name(), self.target == target, busy)
                .flex_1()
                .h(px(34.))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    ui::text(12.5, 17.)
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(target.name()),
                )
                .when(!busy, |el| {
                    el.on_click(cx.listener(move |this, _, _, cx| {
                        this.target = target;
                        cx.notify();
                    }))
                })
        });
        let about = match self.target {
            Target::Windows => t!("appexport-about-windows"),
            Target::Linux => t!("appexport-about-linux"),
            Target::MacOs => t!("appexport-about-macos"),
            Target::Android => t!("appexport-about-android"),
            Target::Ios => t!("appexport-about-ios"),
        };
        card(
            t!("appexport-card-system"),
            t!("appexport-card-system-hint"),
            v_flex()
                .gap(px(12.))
                .child(h_flex().gap(px(8.)).children(systems))
                .child(note("info", tokens::text3(), about)),
        )
    }

    fn style_card(&self, cx: &mut Context<Self>) -> Div {
        let busy = self.busy();
        let styles = [
            (Style::RbxNative, t!("appexport-style-own")),
            (Style::Classic, t!("appexport-style-classic")),
        ]
        .map(|(style, about)| {
            choice(style.name(), self.style == style, busy)
                .flex_1()
                .min_w_0()
                .p(px(12.))
                .child(
                    v_flex()
                        .gap(px(3.))
                        .child(
                            ui::text(12.5, 17.)
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(style.name()),
                        )
                        .child(ui::text(11.5, 16.).text_color(tokens::text2()).child(about)),
                )
                .when(!busy, |el| {
                    el.on_click(cx.listener(move |this, _, _, cx| {
                        this.style = style;
                        cx.notify();
                    }))
                })
        });
        card(
            t!("appexport-card-style"),
            t!("appexport-card-style-hint"),
            h_flex().items_stretch().gap(px(8.)).children(styles),
        )
    }

    fn body_card(&self, cx: &mut Context<Self>) -> Div {
        let busy = self.busy();
        let bodies = [
            (Body::R15, "R15", t!("appexport-body-r15")),
            (
                Body::Classic,
                t!("appexport-body-classic-name"),
                t!("appexport-body-classic"),
            ),
            (Body::R6, "R6", t!("appexport-body-r6")),
        ]
        .map(|(body, name, about)| {
            choice(body.name(), self.body == body, busy)
                .flex_1()
                .min_w_0()
                .p(px(12.))
                .child(
                    v_flex()
                        .gap(px(3.))
                        .child(
                            ui::text(12.5, 17.)
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(name),
                        )
                        .child(ui::text(11.5, 16.).text_color(tokens::text2()).child(about)),
                )
                .when(!busy, |el| {
                    el.on_click(cx.listener(move |this, _, _, cx| {
                        this.body = body;
                        cx.notify();
                    }))
                })
        });
        card(
            t!("appexport-card-body"),
            t!("appexport-card-body-hint"),
            h_flex().items_stretch().gap(px(8.)).children(bodies),
        )
    }

    fn players_card(&self, cx: &mut Context<Self>) -> Div {
        let busy = self.busy();
        let ways = [
            (
                Mode::Solo,
                t!("appexport-play-solo"),
                t!("appexport-play-solo-hint"),
            ),
            (
                Mode::Friends,
                t!("appexport-play-friends"),
                t!("appexport-play-friends-hint"),
            ),
            (
                Mode::Server,
                t!("appexport-play-server"),
                t!("appexport-play-server-hint"),
            ),
        ]
        .map(|(mode, name, about)| {
            choice(mode.name(), self.play == mode, busy)
                .flex_1()
                .min_w_0()
                .p(px(12.))
                .child(
                    v_flex()
                        .gap(px(3.))
                        .child(
                            ui::text(12.5, 17.)
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(name),
                        )
                        .child(ui::text(11.5, 16.).text_color(tokens::text2()).child(about)),
                )
                .when(!busy, |el| {
                    el.on_click(cx.listener(move |this, _, _, cx| {
                        this.play = mode;
                        cx.notify();
                    }))
                })
        });
        let seats = || field(t!("appexport-seats"), "users", &self.seats, busy);
        let more = match self.play {
            Mode::Solo => None,
            Mode::Friends => Some(h_flex().child(seats().w(px(170.)))),
            Mode::Server => Some(
                h_flex()
                    .gap(px(10.))
                    .child(seats().w(px(170.)).flex_none())
                    .child(
                        field(t!("appexport-servers"), "server", &self.servers, busy)
                            .flex_1()
                            .min_w_0(),
                    ),
            ),
        };
        let about = (self.play == Mode::Server).then(|| {
            let system = server_system(self.target).name();
            note(
                "info",
                tokens::text3(),
                t!("appexport-server-about", system = system),
            )
        });
        card(
            t!("appexport-card-players"),
            t!("appexport-card-players-hint"),
            v_flex()
                .gap(px(12.))
                .child(h_flex().items_stretch().gap(px(8.)).children(ways))
                .children(more)
                .children((self.play == Mode::Server).then(|| self.logins_row(cx)))
                .children(about),
        )
    }

    fn assets_card(&self, cx: &mut Context<Self>) -> Div {
        let body = match &self.found {
            None if self.busy() => note("search", tokens::text3(), t!("appexport-assets-looking")),
            None => note("circle-alert", ui::red(), t!("appexport-assets-failed")),
            Some(found) => {
                let report = &found.report;
                let packed = (report.entries.iter())
                    .filter(|e| e.verdict == Verdict::Yours)
                    .count();
                let mut out: Vec<&Entry> =
                    report.blocked().filter(|e| e.users.from_place).collect();
                // What somebody would miss comes first.
                out.sort_by_key(|e| e.replacement.is_some());
                let more = out.len().saturating_sub(LISTED);
                let rows = out.iter().take(LISTED).map(|entry| left_out(entry));
                v_flex()
                    .gap(px(10.))
                    .child(note(
                        "circle-check",
                        ui::green(),
                        t!("appexport-packed", count = packed),
                    ))
                    .when(!found.asked, |el| {
                        el.child(note(
                            "triangle-alert",
                            ui::accent(),
                            t!("appexport-signed-out"),
                        ))
                    })
                    .children(found.failed.iter().take(LISTED).map(|failed| {
                        let text = t!("appexport-not-loaded", id = failed.id, why = failed.why);
                        note("circle-alert", ui::red(), text)
                    }))
                    .when(!out.is_empty(), |el| {
                        el.child(note(
                            "info",
                            tokens::text3(),
                            t!("appexport-left-out", count = out.len()),
                        ))
                        .child(
                            v_flex()
                                .id("app-export-left-out")
                                .max_h(px(264.))
                                .overflow_y_scroll()
                                .rounded(px(6.))
                                .border_1()
                                .border_color(tokens::border())
                                .bg(ui::panel2())
                                .children(rows)
                                .when(more > 0, |el| {
                                    el.child(
                                        ui::text(11.5, 16.)
                                            .p(px(10.))
                                            .border_t_1()
                                            .border_color(tokens::border())
                                            .text_color(tokens::text3())
                                            .child(t!("appexport-more", count = more)),
                                    )
                                }),
                        )
                    })
            }
        };
        let again = match self.busy() {
            true => ui::disabled_button("app-export-look", t!("appexport-look-again")),
            false => ui::icon_button(
                "app-export-look",
                "rotate-cw",
                t!("appexport-look-again"),
                Weight::Secondary,
                false,
            )
            .on_click(cx.listener(|this, _, _, cx| this.look(cx))),
        };
        card(
            t!("appexport-card-assets"),
            t!("appexport-card-assets-hint"),
            v_flex()
                .gap(px(14.))
                .child(body)
                .child(h_flex().child(again)),
        )
    }

    fn status(&self) -> Div {
        let line = |glyph: Option<&'static str>, color: Rgba, text: String| {
            h_flex()
                .gap(px(8.))
                .min_w_0()
                .text_color(color)
                .map(|el| match glyph {
                    Some(glyph) => el.child(ui::icon(glyph, 14.).flex_none()),
                    None => el.child(ui::spinner("app-export-spin", 14.)),
                })
                .child(ui::text(12.5, 17.).min_w_0().line_clamp(2).child(text))
        };
        match &self.phase {
            Phase::Working(doing) => {
                let text = match *doing {
                    Doing::Assets(Step::Asking(_)) => t!("appexport-doing-asking").to_owned(),
                    Doing::Assets(Step::Loading(done, total)) => {
                        t!("appexport-doing-loading", done = done, total = total)
                    }
                    Doing::Player => t!("appexport-doing-player", system = self.target.name()),
                    Doing::Writing => t!("appexport-doing-writing").to_owned(),
                };
                line(None, tokens::text2(), text)
            }
            Phase::Exists(path) => line(
                Some("triangle-alert"),
                ui::accent(),
                t!("appexport-exists", path = path.display()),
            ),
            Phase::Failed(why) => line(Some("circle-alert"), ui::red(), why.clone()),
            Phase::Done(Made { path, tries_ads }) if *tries_ads => line(
                Some("triangle-alert"),
                ui::accent(),
                t!("appexport-done-test-ads", path = path.display()),
            ),
            Phase::Done(Made { path, .. }) => line(
                Some("circle-check"),
                ui::green(),
                t!("appexport-done", path = path.display()),
            ),
            Phase::Idle => match &self.out {
                Some(out) => line(Some("folder"), tokens::text2(), out.display().to_string()),
                None => line(
                    Some("folder"),
                    tokens::text3(),
                    t!("appexport-no-folder").to_owned(),
                ),
            },
        }
    }

    fn footer(&self, cx: &mut Context<Self>) -> Div {
        let busy = self.busy();
        let folder = match busy {
            true => ui::disabled_button("app-export-folder", t!("appexport-folder")),
            false => ui::icon_button(
                "app-export-folder",
                "folder-open",
                t!("appexport-folder"),
                Weight::Secondary,
                false,
            )
            .on_click(cx.listener(|this, _, _, cx| this.choose_out(cx))),
        };
        let replace = matches!(self.phase, Phase::Exists(_));
        let label = match replace {
            true => t!("appexport-replace"),
            false => t!("appexport-go"),
        };
        let go = match busy || self.out.is_none() {
            true => ui::disabled_button("app-export-go", label),
            false => ui::button("app-export-go", label, Weight::Primary, false)
                .on_click(cx.listener(move |this, _, _, cx| this.export(replace, cx))),
        };
        let show = match &self.phase {
            Phase::Done(made) => {
                let path = made.path.clone();
                let show = ui::button(
                    "app-export-show",
                    t!("appexport-show"),
                    Weight::Secondary,
                    false,
                );
                Some(show.on_click(move |_, _, cx| cx.reveal_path(&path)))
            }
            _ => None,
        };
        h_flex()
            .flex_none()
            .justify_between()
            .gap(px(12.))
            .px(px(20.))
            .py(px(12.))
            .border_t_1()
            .border_color(tokens::border())
            .bg(ui::panel())
            .child(div().flex_1().min_w_0().child(self.status()))
            .child(
                h_flex()
                    .flex_none()
                    .gap(px(8.))
                    .child(folder)
                    .children(show)
                    .child(go),
            )
    }
}

impl Render for AppWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if crate::i18n::changed(&mut self.lang) {
            window.set_window_title(t!("appexport-window-title"));
            self.title.update(cx, |s, cx| {
                s.set_placeholder(t!("appexport-title-placeholder"), window, cx)
            });
        }
        v_flex()
            .size_full()
            .bg(tokens::dock())
            .font_family(tokens::font_ui())
            .child(crate::shell::chrome::window_topbar(
                t!("appexport-window-title").into(),
                true,
                |window, cx| window.defer(cx, |window, _| window.remove_window()),
            ))
            .child(
                div()
                    .id("app-export-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .child(
                        v_flex()
                            .gap(px(14.))
                            .p(px(20.))
                            .children(self.keys_card(cx))
                            .child(self.app_card(cx))
                            .child(self.system_card(cx))
                            .child(self.players_card(cx))
                            .child(self.stores_card(cx))
                            .child(self.style_card(cx))
                            .child(self.body_card(cx))
                            .child(self.assets_card(cx)),
                    ),
            )
            .child(self.footer(cx))
    }
}
