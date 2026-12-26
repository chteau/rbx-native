//! The Network tile and its "Network simulation" popover: Preset, then
//! Inbound and Outbound with Latency, Jitter and Packet loss each, then
//! Reset (Delete for a saved preset), Save and Apply, Studio's layout.

use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{h_flex, v_flex, Icon};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::{Choice, Field, Way};
use crate::launcher::ui::{self, Weight};
use crate::shell::Shell;
use crate::tokens;

const WIDTH: f32 = 340.;

/// What shaping touches, and what this OS needs for it (Windows used to be
/// told it needed Sober or Roséline, the Linux clients). [`footnote`] adds
/// the elevation the next shaped Play still asks for.
const FOOTNOTE: &str = key!("play2-net-footnote");
#[cfg(windows)]
const NEEDS: Option<&str> = Some(key!("play2-net-footnote-windivert"));
#[cfg(target_os = "macos")]
const NEEDS: Option<&str> = None;
#[cfg(not(any(windows, target_os = "macos")))]
const NEEDS: Option<&str> = Some(key!("play2-net-footnote-sober"));

/// `local`: the next Play is a Local Run.
fn footnote(local: bool, helper_running: bool) -> String {
    if local {
        return crate::i18n::text(key!("play2-net-footnote-local")).to_owned();
    }
    let first = super::elevation(helper_running).map(|(sentence, _)| sentence);
    let shapes = Some(crate::i18n::text(FOOTNOTE));
    [shapes, NEEDS.map(crate::i18n::text), first]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" ")
}
const ROWS: [(Field, &str, &str); 3] = [
    (Field::Latency, key!("play2-net-latency"), "ms"),
    (Field::Jitter, key!("play2-net-jitter"), "ms"),
    // Studio's own cap (`netsim::MAX_LOSS_PERCENT`): typing 2 silently
    // came back as 0.50, so the label says where it stops.
    (Field::Loss, key!("play2-net-loss"), "%"),
];

/// The open popover's widgets; the values themselves live in `staged`.
pub(in crate::shell) struct Popover {
    pub(super) inputs: Vec<(Way, Field, Entity<InputState>)>,
    pub(super) menu_open: bool,
    /// The Save row's name field, while it shows.
    pub(super) saving: Option<Entity<InputState>>,
    pub(super) save_error: Option<&'static str>,
    /// The last Apply's outcome when it needs saying.
    pub(in crate::shell) status: Option<String>,
    /// Held by the popover itself, so Esc reaches it with no field focused.
    pub(super) focus: FocusHandle,
    /// [`FOOTNOTE`] as it stood when the popover opened (macOS reads a
    /// file to know).
    footnote: String,
    pub(super) _subscriptions: Vec<Subscription>,
}

fn format(field: Field, value: f64) -> String {
    match field {
        Field::Loss => format!("{value:.2}"),
        _ => {
            let text = format!("{value:.1}");
            text.strip_suffix(".0").map(str::to_owned).unwrap_or(text)
        }
    }
}

impl Shell {
    pub(super) fn network_open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let shown = self.play.network.shown().conditions;
        let mut inputs = Vec::new();
        let mut subscriptions = Vec::new();
        for way in [Way::Inbound, Way::Outbound] {
            let values = match way {
                Way::Inbound => shown.inbound,
                Way::Outbound => shown.outbound,
            };
            for (field, ..) in ROWS {
                let text = format(field, field.get(values));
                let input = cx.new(|cx| InputState::new(window, cx).default_value(text));
                subscriptions.push(cx.subscribe_in(
                    &input,
                    window,
                    move |shell, input, event: &InputEvent, window, cx| match event {
                        InputEvent::Change => {
                            let typed = input.read(cx).value().trim().to_owned();
                            if let Ok(value) = typed.parse::<f64>() {
                                if shell.play.network.edit(way, field, value) {
                                    cx.notify();
                                }
                            }
                        }
                        InputEvent::Blur | InputEvent::PressEnter { .. } => {
                            shell.network_sync_inputs(window, cx);
                        }
                        _ => {}
                    },
                ));
                inputs.push((way, field, input));
            }
        }
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        self.play.network.popover = Some(Popover {
            focus,
            inputs,
            menu_open: false,
            saving: None,
            save_error: None,
            status: None,
            footnote: footnote(
                self.play_starts() != super::super::Starts::Real,
                self.play.network.helper_running(),
            ),
            _subscriptions: subscriptions,
        });
        cx.notify();
    }

    /// Dismissal (click outside, the tile, Esc) applies a staged change.
    /// Studio drops it, which made it easy to pick a preset, close the
    /// popover and Play unshaped thinking the preset was set.
    fn network_close(&mut self, cx: &mut Context<Self>) {
        let network = &self.play.network;
        if network
            .staged
            .as_ref()
            .is_some_and(|staged| *staged != network.applied)
        {
            self.network_apply(cx);
        }
        if self.play.network.popover.take().is_some() {
            self.play.network.closed_at = Some(std::time::Instant::now());
        }
        self.play.network.staged = None;
        cx.notify();
    }

    /// Re-shows the staged values (after a preset pick, Reset, or a typed
    /// value that was clamped). An unchanged value is not an edit, so this
    /// does not turn the preset into Custom.
    pub(super) fn network_sync_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let shown = self.play.network.shown().conditions;
        let Some(popover) = &self.play.network.popover else {
            return;
        };
        for (way, field, input) in popover.inputs.clone() {
            let values = match way {
                Way::Inbound => shown.inbound,
                Way::Outbound => shown.outbound,
            };
            let text = format(field, field.get(values));
            if input.read(cx).value().trim() != text {
                input.update(cx, |state, cx| state.set_value(text, window, cx));
            }
        }
        cx.notify();
    }

    /// The viewport strip's network pill, with the popover under it when
    /// open.
    pub(in crate::shell) fn network_pill(&self, cx: &mut Context<Self>) -> AnyElement {
        if let Some(reason) = super::unsupported() {
            let label = t!("play2-net-tile");
            return crate::shell::viewport_strip::pill(
                "viewport-network",
                IconName::Wifi,
                label,
                false,
            )
            .cursor_not_allowed()
            .text_color(tokens::text_disabled())
            .tooltip(move |window, cx| {
                let text = t!("ribbon-unavailable", label = label, reason = reason);
                crate::shell::tooltip::text(text, window, cx)
            })
            .into_any_element();
        }
        let network = &self.play.network;
        let shown = network.shown();
        crate::shell::viewport_strip::pill(
            "viewport-network",
            IconName::Wifi,
            shown.pill(),
            shown.choice != Choice::Off,
        )
        .track_focus(&self.tab_order.claim(cx))
        .tooltip({
            let name = network.shown().name();
            let running = network.helper_running();
            move |window, cx| {
                let text = match super::prerequisite(running) {
                    Some(needs) => t!("play2-net-tooltip-needs", name = name, needs = needs),
                    None => t!("play2-net-tooltip", name = name),
                };
                crate::shell::tooltip::text(text, window, cx)
            }
        })
        .on_click(cx.listener(|shell, _, window, cx| {
            // A click on the pill while open first reaches the popover's
            // click-outside, which has just closed it; that click means
            // "close", not "open again".
            let just_closed = shell
                .play
                .network
                .closed_at
                .is_some_and(|at| at.elapsed() < std::time::Duration::from_millis(300));
            if shell.play.network.popover.is_some() {
                shell.network_close(cx);
            } else if !just_closed {
                shell.network_open(window, cx);
            }
        }))
        .when_some(network.popover.as_ref(), |this, popover| {
            this.child(
                div().absolute().right_0().top_full().child(deferred(
                    anchored()
                        .anchor(Anchor::TopRight)
                        .child(self.network_popover(popover, cx)),
                )),
            )
        })
        .into_any_element()
    }

    fn network_popover(&self, popover: &Popover, cx: &mut Context<Self>) -> impl IntoElement {
        let network = &self.play.network;
        let shown = network.shown();
        let section = |title: &'static str, hint: &'static str| {
            h_flex()
                .gap(px(6.))
                .items_baseline()
                .child(
                    ui::text(12., 16.)
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title),
                )
                .child(ui::text(10.5, 14.).text_color(tokens::text3()).child(hint))
        };
        let group = |way: Way| {
            v_flex().gap(px(4.)).children(
                popover
                    .inputs
                    .iter()
                    .filter(move |(w, ..)| *w == way)
                    .map(|(_, field, input)| {
                        let (label, unit) = ROWS
                            .iter()
                            .find(|(f, ..)| f == field)
                            .map(|(_, l, u)| (*l, *u))
                            .unwrap_or_default();
                        h_flex()
                            .h(px(28.))
                            .gap(px(8.))
                            .items_center()
                            .child(
                                ui::text(12., 16.)
                                    .flex_1()
                                    .text_color(tokens::text2())
                                    .child(crate::i18n::text(label)),
                            )
                            .child(
                                h_flex()
                                    .w(px(96.))
                                    .h(px(26.))
                                    .px(px(8.))
                                    .items_center()
                                    .rounded(px(5.))
                                    .border_1()
                                    .border_color(tokens::border())
                                    .bg(ui::panel())
                                    .child(
                                        div().flex_1().min_w_0().child(
                                            Input::new(input)
                                                .appearance(false)
                                                .px_0()
                                                .text_size(px(12.)),
                                        ),
                                    )
                                    .child(
                                        ui::text(11., 14.).text_color(tokens::text3()).child(unit),
                                    ),
                            )
                    }),
            )
        };
        let preset_button = h_flex()
            .id("network-preset")
            .h(px(28.))
            .px(px(10.))
            .gap(px(8.))
            .items_center()
            .rounded(px(5.))
            .border_1()
            .border_color(tokens::border())
            .bg(ui::panel())
            .cursor_pointer()
            .child(ui::text(12., 16.).flex_1().truncate().child(shown.name()))
            .child(Icon::new(IconName::ChevronDown).size(px(12.)))
            .on_click(cx.listener(|shell, _, _, cx| {
                if let Some(popover) = &mut shell.play.network.popover {
                    popover.menu_open = !popover.menu_open;
                }
                cx.notify();
            }));
        let menu = popover.menu_open.then(|| self.network_menu(cx));
        let is_saved = matches!(shown.choice, Choice::Saved(_));
        let reset = if is_saved {
            ui::button(
                "network-delete",
                t!("play2-net-delete"),
                Weight::Danger,
                true,
            )
            .on_click(cx.listener(|shell, _, window, cx| {
                if shell.play.network.delete() {
                    shell.save_settings();
                    shell.network_apply(cx);
                    shell.network_sync_inputs(window, cx);
                }
            }))
        } else {
            ui::button("network-reset", t!("play2-net-reset"), Weight::Ghost, true).on_click(
                cx.listener(|shell, _, window, cx| {
                    shell.play.network.reset();
                    if let Some(popover) = &mut shell.play.network.popover {
                        popover.saving = None;
                        popover.save_error = None;
                    }
                    shell.network_sync_inputs(window, cx);
                }),
            )
        };
        let buttons = h_flex()
            .gap(px(8.))
            .child(reset)
            .child(div().flex_1())
            .child(
                ui::button(
                    "network-save",
                    t!("play2-net-save"),
                    Weight::Secondary,
                    true,
                )
                .on_click(cx.listener(|shell, _, window, cx| shell.network_start_save(window, cx))),
            )
            .child(
                ui::button(
                    "network-apply",
                    t!("play2-net-apply"),
                    Weight::Primary,
                    true,
                )
                .on_click(cx.listener(|shell, _, window, cx| {
                    shell.network_apply(cx);
                    shell.network_sync_inputs(window, cx);
                })),
            );
        let save_row = popover.saving.as_ref().map(|input| {
            let replaces = network.check_name(&input.read(cx).value()) == Ok(true);
            v_flex()
                .gap(px(4.))
                .child(
                    h_flex()
                        .gap(px(8.))
                        .child(
                            div()
                                .flex_1()
                                .h(px(28.))
                                .px(px(8.))
                                .flex()
                                .items_center()
                                .rounded(px(5.))
                                .border_1()
                                .border_color(if popover.save_error.is_some() {
                                    ui::red()
                                } else {
                                    tokens::accent_line()
                                })
                                .bg(ui::panel())
                                .child(
                                    Input::new(input)
                                        .appearance(false)
                                        .px_0()
                                        .text_size(px(12.)),
                                ),
                        )
                        .child(
                            ui::button(
                                "network-save-apply",
                                if replaces {
                                    t!("play2-net-replace-apply")
                                } else {
                                    t!("play2-net-save-apply")
                                },
                                Weight::Primary,
                                true,
                            )
                            .on_click(cx.listener(
                                |shell, _, window, cx| shell.network_finish_save(window, cx),
                            )),
                        ),
                )
                .when_some(popover.save_error, |this, error| {
                    this.child(ui::text(11., 14.).text_color(ui::red()).child(error))
                })
        });
        v_flex()
            .id("network-popover")
            .occlude()
            .mt(px(6.))
            .w(px(WIDTH))
            .gap(px(10.))
            .p(px(14.))
            .border_1()
            .border_color(tokens::border2())
            .rounded(px(10.))
            .bg(tokens::field_select())
            .shadow(vec![BoxShadow {
                color: hsla(0., 0., 0., 0.35),
                offset: point(px(0.), px(8.)),
                blur_radius: px(24.),
                spread_radius: px(0.),
                inset: false,
            }])
            .text_color(tokens::text())
            .track_focus(&popover.focus)
            .on_mouse_down_out(cx.listener(|shell, _, _, cx| shell.network_close(cx)))
            .on_key_down(cx.listener(|shell, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    shell.network_close(cx);
                    cx.stop_propagation();
                }
            }))
            .child(
                h_flex()
                    .gap(px(8.))
                    .child(
                        ui::text(13., 18.)
                            .flex_1()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(t!("play2-net-title")),
                    )
                    .child(ui::pill(shown.pill(), None, shown.choice != Choice::Off)),
            )
            .child(section(t!("play2-net-preset"), ""))
            .child(preset_button)
            .children(menu)
            .child(section(
                t!("play2-net-inbound"),
                t!("play2-net-inbound-hint"),
            ))
            .child(group(Way::Inbound))
            .child(section(
                t!("play2-net-outbound"),
                t!("play2-net-outbound-hint"),
            ))
            .child(group(Way::Outbound))
            .child(
                ui::text(10.5, 14.)
                    .text_color(tokens::text3())
                    .child(popover.footnote.clone()),
            )
            .when_some(popover.status.clone(), |this, status| {
                this.child(ui::text(11., 14.).text_color(tokens::text2()).child(status))
            })
            .children(save_row)
            .child(buttons)
            .child(gpui_base::occlusion::probe())
    }
}
