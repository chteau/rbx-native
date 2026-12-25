//! The layers as bars over the effect's seconds: drag one to move it, its
//! right end to change how long it lasts, the ruler to scrub.

use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, v_flex, Icon};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rbx_vfx::Kind;

use super::view::tool;
use super::{kind_name, Gesture, Grab, Shell};
use crate::shell::chrome::{self, icon_button};
use crate::timeline::paint;
use crate::tokens;

const RULER: f32 = 24.0;
const ROW: f32 = 24.0;
const NAMES: f32 = 190.0;
/// The part of a bar's end that resizes it.
const END: f32 = 7.0;

pub(super) fn kind_icon(kind: Kind) -> IconName {
    match kind {
        Kind::Particles => IconName::Sparkles,
        Kind::Part => IconName::Box,
        Kind::Beam => IconName::Minus,
        Kind::Trail => IconName::Spline,
        Kind::Light => IconName::Lightbulb,
        Kind::Sound => IconName::Megaphone,
        Kind::Camera => IconName::Camera,
        Kind::Lighting => IconName::Sun,
        Kind::Figure => IconName::PersonStanding,
    }
}

impl Shell {
    pub(super) fn vfx_timeline(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let width = self
            .vfx
            .bars
            .get()
            .map_or(600.0, |b| f32::from(b.size.width));
        // Not while a bar is held: the scale would move under the pointer.
        if self.vfx.gesture.is_none() {
            self.vfx.timeline.fit(self.vfx.editor.effect.total(), width);
        }
        let names = self.vfx_names(cx);
        let bars = self.vfx_bars(cx);
        let tools = self.vfx_layer_tools(cx);
        let ruler = self.vfx_ruler(width, cx);
        let rows = self.vfx.editor.effect.layers.len();
        // Grows with the layers, but the picture keeps most of the window.
        let most = (f32::from(window.viewport_size().height) * 0.14).max(ROW * 4.0);
        let height = (rows as f32 * ROW).clamp(ROW * 4.0, most);
        v_flex()
            .w_full()
            .flex_none()
            .border_t(px(1.))
            .border_color(tokens::border())
            .child(h_flex().h(px(RULER)).child(tools).child(ruler))
            .child(
                div()
                    .id("vfx-rows")
                    .h(px(height))
                    .overflow_y_scroll()
                    .child(h_flex().items_start().child(names).child(bars)),
            )
            .into_any_element()
    }

    /// Every kind of layer by its name, a click away.
    pub(super) fn vfx_palette(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let kinds =
            Kind::ALL.into_iter().map(|kind| {
                chrome::button(kind.name(), "", false)
                    .debug_selector(move || format!("vfx-add-{}", kind.name()))
                    .gap(px(4.))
                    .child(Icon::new(kind_icon(kind)).size(px(13.)))
                    .child(kind_name(kind))
                    .on_click(cx.listener(move |shell, _, _, cx| {
                        shell.vfx_edit(cx, |editor| editor.add(kind))
                    }))
            });
        h_flex()
            .id("vfx-palette")
            .w_full()
            .flex_none()
            .flex_wrap()
            .items_center()
            .gap(px(4.))
            .px(px(8.))
            .py(px(5.))
            .bg(tokens::chrome())
            .border_t(px(1.))
            .border_color(tokens::border())
            .child(
                div()
                    .pr(px(4.))
                    .text_size(tokens::text_sm())
                    .text_color(tokens::text_label())
                    .child(t!("vfx-add")),
            )
            .children(kinds)
            .into_any_element()
    }

    fn vfx_layer_tools(&self, cx: &mut Context<Self>) -> AnyElement {
        let picked = self.vfx.editor.selected.is_some();
        h_flex()
            .w(px(NAMES))
            .h_full()
            .flex_none()
            .items_center()
            .px(px(4.))
            .gap(px(2.))
            .bg(tokens::chrome())
            .border_r(px(1.))
            .border_color(tokens::border())
            .child(
                tool("vfx-duplicate", IconName::Copy, t!("vfx-duplicate"), picked).on_click(
                    cx.listener(|shell, _, _, cx| shell.vfx_edit(cx, |editor| editor.duplicate())),
                ),
            )
            .child(
                tool("vfx-delete", IconName::Trash, t!("vfx-delete"), picked).on_click(
                    cx.listener(|shell, _, _, cx| shell.vfx_edit(cx, |editor| editor.delete())),
                ),
            )
            .into_any_element()
    }

    fn vfx_names(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let selected = self.vfx.editor.selected;
        let rows: Vec<_> = self
            .vfx
            .editor
            .effect
            .layers
            .iter()
            .enumerate()
            .map(|(at, layer)| {
                let eye = if layer.muted {
                    IconName::EyeOff
                } else {
                    IconName::Eye
                };
                h_flex()
                    .id(("vfx-layer", at))
                    .h(px(ROW))
                    .px(px(6.))
                    .gap(px(6.))
                    .items_center()
                    .text_size(tokens::text_sm())
                    .text_color(tokens::text_strong())
                    .cursor_pointer()
                    .when(layer.muted, |this| this.opacity(0.5))
                    .when(selected == Some(at), |this| this.bg(tokens::accent_soft()))
                    .hover(|this| this.bg(tokens::hover_subtle()))
                    .child(
                        Icon::new(kind_icon(layer.kind))
                            .size(px(12.))
                            .text_color(tokens::text_muted()),
                    )
                    .child(div().flex_1().truncate().child(layer.name.clone()))
                    .child(icon_button(("vfx-mute", at), eye, t!("vfx-mute")).on_click(
                        cx.listener(move |shell, _, _, cx| {
                            cx.stop_propagation();
                            shell.vfx.editor.mute(at);
                            shell.vfx.touched();
                            cx.notify();
                        }),
                    ))
                    .on_click(cx.listener(move |shell, _, window, cx| {
                        window.focus(&shell.vfx.focus, cx);
                        shell.vfx.editor.selected = Some(at);
                        cx.notify();
                    }))
            })
            .collect();
        v_flex()
            .w(px(NAMES))
            .flex_none()
            .border_r(px(1.))
            .border_color(tokens::border())
            .children(rows)
            .into_any_element()
    }

    fn vfx_ruler(&mut self, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let timeline = self.vfx.timeline;
        let time = self.vfx.time;
        let ticks = timeline.ticks(width);
        let labels: Vec<_> = ticks
            .iter()
            .filter(|t| t.major && t.frame >= 0)
            .map(|t| (t.x, timeline.time_of_frame(t.frame)))
            .collect();
        div()
            .id("vfx-ruler")
            .relative()
            .flex_1()
            .h_full()
            .overflow_hidden()
            .bg(tokens::chrome())
            .border_b(px(1.))
            .border_color(tokens::border())
            .child(
                canvas(
                    |_, _, _| {},
                    move |b, _, window, _| {
                        paint::ticks(window, b.origin, &ticks, RULER, 0.0);
                        paint::playhead(window, b.origin, &timeline, time, RULER);
                    },
                )
                .absolute()
                .size_full(),
            )
            .children(labels.into_iter().map(|(x, seconds)| {
                div()
                    .absolute()
                    .top(px(2.))
                    .left(px(x + 3.))
                    .text_size(tokens::text_xs())
                    .text_color(tokens::text_muted())
                    .child(format!("{}", (seconds * 100.0).round() / 100.0))
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|shell, event: &MouseDownEvent, window, cx| {
                    window.focus(&shell.vfx.focus, cx);
                    shell.vfx.gesture = Some(Gesture::Scrub);
                    shell.vfx_scrub(event.position);
                    cx.notify();
                }),
            )
            .into_any_element()
    }

    pub(super) fn vfx_scrub(&mut self, at: Point<Pixels>) {
        let Some(b) = self.vfx.bars.get() else {
            return;
        };
        let x = f32::from(at.x - b.origin.x);
        self.vfx.playing = false;
        let total = self.vfx.editor.effect.total();
        self.vfx.time = self.vfx.timeline.time_at(x).clamp(0.0, total);
    }

    fn vfx_bars(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let timeline = self.vfx.timeline;
        let time = self.vfx.time;
        let selected = self.vfx.editor.selected;
        let length = self.vfx.editor.effect.length;
        let report = self.vfx.bars.clone();
        let layers = &self.vfx.editor.effect.layers;
        let height = (layers.len().max(4)) as f32 * ROW;
        let bars: Vec<_> = layers
            .iter()
            .enumerate()
            .map(|(at, layer)| {
                let left = timeline.x_of(layer.start);
                let width = (layer.length * timeline.scale).max(4.0);
                let was = (layer.start, layer.length);
                let press = move |grab: Grab| {
                    move |shell: &mut Shell,
                          event: &MouseDownEvent,
                          window: &mut Window,
                          cx: &mut Context<Shell>| {
                        cx.stop_propagation();
                        window.focus(&shell.vfx.focus, cx);
                        shell.vfx.editor.selected = Some(at);
                        shell.vfx.gesture = Some(Gesture::Bar {
                            layer: at,
                            grab,
                            was,
                            x: f32::from(event.position.x),
                            moved: false,
                        });
                        cx.notify();
                    }
                };
                div()
                    .id(("vfx-bar", at))
                    .absolute()
                    .top(px(at as f32 * ROW + 3.))
                    .left(px(left))
                    .w(px(width))
                    .h(px(ROW - 6.))
                    .rounded(px(3.))
                    .cursor_grab()
                    .when(layer.muted, |this| this.opacity(0.4))
                    .bg(if selected == Some(at) {
                        tokens::check_on()
                    } else {
                        tokens::accent_soft()
                    })
                    .hover(|this| this.opacity(0.85))
                    .on_mouse_down(MouseButton::Left, cx.listener(press(Grab::Move)))
                    .child(
                        div()
                            .id(("vfx-bar-end", at))
                            .absolute()
                            .top_0()
                            .right_0()
                            .h_full()
                            // A bar too short for both is moved, not resized.
                            .w(px(END.min(width / 3.0)))
                            .rounded(px(3.))
                            .bg(tokens::hover())
                            .cursor_col_resize()
                            .on_mouse_down(MouseButton::Left, cx.listener(press(Grab::End))),
                    )
            })
            .collect();
        div()
            .id("vfx-bars")
            .relative()
            .flex_1()
            .h(px(height))
            .overflow_hidden()
            .child(
                canvas(
                    move |b, _, _| report.set(Some(b)),
                    move |b, _, window, _| {
                        // Past the effect's own end only leftovers fade.
                        let end = timeline.x_of(length);
                        let (x, y) = (f32::from(b.origin.x), f32::from(b.origin.y));
                        let rest = f32::from(b.size.width) - end;
                        paint::rect(window, x + end, y, rest, height, tokens::wash_faint());
                    },
                )
                .absolute()
                .size_full(),
            )
            .children(bars)
            .child(
                canvas(
                    |_, _, _| {},
                    move |b, _, window, _| {
                        paint::playhead(window, b.origin, &timeline, time, height);
                    },
                )
                .absolute()
                .size_full(),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|shell, _: &MouseDownEvent, window, cx| {
                    window.focus(&shell.vfx.focus, cx);
                    shell.vfx.editor.selected = None;
                    cx.notify();
                }),
            )
            .into_any_element()
    }
}
