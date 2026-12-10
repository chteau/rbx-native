//! The touch editor: what the Android app shows instead of the desktop
//! shell (or any build with `RBXN_MOBILE_UI` set, to try it on a desktop).
//!
//! A phone in portrait gets bottom tabs (Scene, Explorer, Properties,
//! Scripts, Play), each a full-height pane, and an edge swipe steps between
//! them. Anything wider gets a rail with one pane a side around the 3D view;
//! the panes fold away and come back with one button, and the rail itself
//! can go. Which of the two is picked from the window's size on every frame,
//! so a rotation switches live (`mobile::layout`).
//!
//! The panes are touch-first rebuilds over the same model the desktop docks
//! read: rows 48 px tall, editors that don't need a keyboard, sheets for
//! choices. Settings is a sheet here too, inside the one window.

mod explorer;
mod properties;
mod scene;
mod script;
mod sheets;
mod walkthrough;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, v_flex, Icon};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::mobile::layout::{self, Form, Pane, Prefs, Side, Tab};
use crate::mobile::touch::{Gesture, TapAction};
use crate::tokens;

use super::settings_window::SettingsWindow;
use super::Shell;

use sheets::switch as sheets_switch;
use sheets::Sheet;
pub(super) use walkthrough::Event as WalkEvent;
use walkthrough::Spot;

/// The touch target every control meets.
const TARGET: f32 = 48.;
const HEADER: f32 = 52.;
const TAB_BAR: f32 = 64.;
const RAIL: f32 = 72.;
const PANE: f32 = 340.;
/// An edge swipe starts this close to the side of the screen and travels
/// at least `SWIPE` to switch tabs.
const EDGE: f32 = 24.;
const SWIPE: f32 = 64.;
const TOAST: Duration = Duration::from_millis(1600);
/// Motion: panes and sheets slide in this fast.
const SLIDE: Duration = Duration::from_millis(180);

/// The touch editor's own state, kept on the `Shell`.
#[derive(Default)]
pub(super) struct MobileUi {
    prefs: Option<Prefs>,
    form: Option<Form>,
    explorer: explorer::ExplorerPane,
    properties: properties::PropertiesPane,
    script: script::ScriptBar,
    sheet: Option<Sheet>,
    settings: Option<Entity<SettingsWindow>>,
    walk: walkthrough::Walk,
    toast: Option<(SharedString, Instant)>,
    /// An edge swipe in progress: where it started.
    swipe: Option<Point<Pixels>>,
    /// The thermal status last seen, to say so when the view steps down.
    thermal: crate::settings::Thermal,
    /// The wide layout has room for one pane only (a phone on its side).
    narrow: bool,
}

impl MobileUi {
    fn prefs(&mut self) -> &mut Prefs {
        self.prefs.get_or_insert_with(Prefs::load)
    }

    fn save(&mut self) {
        self.prefs().save();
    }
}

thread_local! {
    /// The editor taking the host's gestures (Android has one window).
    static ACTIVE: RefCell<Option<WeakEntity<Shell>>> = const { RefCell::new(None) };
}

/// The host's multi-finger gestures, to the touch editor showing.
pub(crate) fn deliver_gesture(gesture: Gesture, cx: &mut App) {
    let Some(shell) = ACTIVE.with(|active| active.borrow().clone()) else {
        return;
    };
    let _ = shell.update(cx, |shell, cx| shell.mobile_gesture(gesture, cx));
}

/// Saves the open place before an update installs (the system restarts
/// the app). A place never saved lands in the places folder, as Save does.
pub(crate) fn autosave_before_update(cx: &mut App) {
    if let Some(shell) = ACTIVE.with(|active| active.borrow().clone()) {
        let _ = shell.update(cx, |shell, cx| shell.save(cx));
    }
}

fn icon(name: IconName, size: f32, color: Rgba) -> Icon {
    Icon::new(name).size(px(size)).text_color(color)
}

/// A square touch button with an icon, lit when `on`.
fn touch_button(id: impl Into<ElementId>, name: IconName, on: bool) -> Stateful<Div> {
    div()
        .id(id.into())
        .size(px(TARGET))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(tokens::radius_container())
        .when(on, |this| this.bg(tokens::accent_soft()))
        .active(|this| this.bg(tokens::hover()))
        .child(icon(
            name,
            20.,
            if on {
                tokens::check_on()
            } else {
                tokens::text()
            },
        ))
}

fn tab_icon(tab: Tab) -> IconName {
    match tab {
        Tab::Scene => IconName::Box,
        Tab::Explorer => IconName::ListTree,
        Tab::Properties => IconName::SlidersHorizontal,
        Tab::Scripts => IconName::Code,
        Tab::Play => IconName::Play,
    }
}

fn tab_label(tab: Tab) -> &'static str {
    match tab {
        Tab::Scene => t!("mobileui-tab-scene"),
        Tab::Explorer => t!("mobileui-tab-explorer"),
        Tab::Properties => t!("mobileui-tab-properties"),
        Tab::Scripts => t!("mobileui-tab-scripts"),
        Tab::Play => t!("mobileui-tab-play"),
    }
}

impl Shell {
    /// The touch editor, when this build shows it: `None` keeps the desktop
    /// shell.
    pub(super) fn mobile_form(&self, window: &Window) -> Option<Form> {
        layout::enabled().then(|| {
            let size = window.viewport_size();
            layout::form(f32::from(size.width), f32::from(size.height))
        })
    }

    /// The whole touch editor, in place of the desktop's title bar, ribbon,
    /// docks and status bar.
    pub(super) fn mobile_shell(
        &mut self,
        form: Form,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        ACTIVE.with(|active| *active.borrow_mut() = Some(cx.entity().downgrade()));
        self.editor_window = Some(window.window_handle());
        self.sync_stats(cx);
        if self.mobile.form != Some(form) {
            self.mobile.form = Some(form);
            // What the gizmo and context bar measure from moved.
            cx.notify();
        }
        self.mobile_watch_thermal(cx);
        self.mobile_walk_tick(cx);
        let body = match form {
            Form::Phone => self.m_phone(window, cx),
            Form::Wide => self.m_wide(window, cx),
        };
        let swipe = self.m_edge_swipe(form, cx);
        div()
            .relative()
            .size_full()
            .bg(tokens::dock())
            .text_color(tokens::text())
            .text_size(px(15.))
            .child(body)
            .child(swipe)
            .children(self.mobile_toast())
            .children(self.walkthrough_overlay(window, cx))
            .children(self.sheet_overlay(window, cx))
            .children(self.mobile.settings.clone().map(|settings| {
                div()
                    .absolute()
                    .inset_0()
                    .occlude()
                    .child(settings)
                    .with_animation(
                        "settings-in",
                        Animation::new(SLIDE).with_easing(tokens::easing_soft),
                        |this, delta| this.opacity(delta).top(px(24. * (1. - delta))),
                    )
            }))
            .into_any_element()
    }

    fn m_phone(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let tab = self.mobile.prefs().tab;
        let content = match tab.pane() {
            None => self.mobile_scene(window, cx),
            Some(pane) => self.m_pane_body(pane, window, cx),
        };
        v_flex()
            .size_full()
            .child(self.m_phone_header(tab, cx))
            .child(
                div()
                    .id(("phone-pane", tab as usize))
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .child(content)
                    .with_animation(
                        ("pane-in", tab as usize),
                        Animation::new(SLIDE).with_easing(tokens::easing_soft),
                        |this, delta| this.opacity(0.4 + 0.6 * delta),
                    ),
            )
            .child(self.m_tab_bar(tab, cx))
            .into_any_element()
    }

    fn m_phone_header(&mut self, tab: Tab, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .h(px(HEADER))
            .flex_none()
            .pl(px(16.))
            .pr(px(4.))
            .items_center()
            .border_b_1()
            .border_color(tokens::border())
            .bg(tokens::chrome())
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(17.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(tokens::text_strong())
                            .child(tab_label(tab)),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(tokens::text3())
                            .truncate()
                            .child(self.title.clone()),
                    ),
            )
            .child(self.m_header_actions(cx))
    }

    /// Undo, redo and Settings: every layout's top right.
    fn m_header_actions(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .child(
                touch_button("m-undo", IconName::Undo2, false)
                    .on_click(cx.listener(|shell, _, _, cx| shell.undo(cx))),
            )
            .child(
                touch_button("m-redo", IconName::Redo2, false)
                    .on_click(cx.listener(|shell, _, _, cx| shell.redo(cx))),
            )
            .child(
                touch_button("m-settings", IconName::Settings, false)
                    .on_click(cx.listener(|shell, _, _, cx| shell.open_settings(cx))),
            )
    }

    fn m_tab_bar(&mut self, current: Tab, cx: &mut Context<Self>) -> impl IntoElement {
        let spots = self.mobile.walk.spots();
        h_flex()
            .h(px(TAB_BAR))
            .flex_none()
            .px(px(4.))
            .border_t_1()
            .border_color(tokens::border())
            .bg(tokens::chrome())
            .children(Tab::ALL.into_iter().map(|tab| {
                let on = tab == current;
                let color = if on {
                    tokens::check_on()
                } else {
                    tokens::text2()
                };
                v_flex()
                    .id(("m-tab", tab as usize))
                    .flex_1()
                    .h_full()
                    .items_center()
                    .justify_center()
                    .gap(px(2.))
                    .relative()
                    .child(
                        div()
                            .px(px(16.))
                            .py(px(4.))
                            .rounded(tokens::radius_container())
                            .when(on, |this| this.bg(tokens::accent_soft()))
                            .child(icon(tab_icon(tab), 20., color)),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .when(on, |this| this.font_weight(FontWeight::SEMIBOLD))
                            .text_color(color)
                            .child(tab_label(tab)),
                    )
                    .child(walkthrough::measure(&spots, Spot::Tab(tab)))
                    .on_click(cx.listener(move |shell, _, _, cx| shell.mobile_show_tab(tab, cx)))
            }))
    }

    pub(super) fn mobile_show_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        let prefs = self.mobile.prefs();
        if prefs.tab == tab {
            return;
        }
        prefs.tab = tab;
        if let Some(pane) = tab.pane() {
            prefs.show(pane);
        }
        self.mobile.save();
        cx.notify();
    }

    /// Opens `pane` wherever the layout shows panes: its tab on a phone,
    /// its side on a wide screen.
    pub(super) fn mobile_show_pane(&mut self, pane: Pane, cx: &mut Context<Self>) {
        let prefs = self.mobile.prefs();
        prefs.show(pane);
        prefs.tab = pane.tab();
        self.mobile.save();
        cx.notify();
    }

    fn m_wide(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let prefs = self.mobile.prefs().clone();
        let size = window.viewport_size();
        self.mobile.narrow = f32::from(size.width) < RAIL + 2. * PANE + 360.;
        let short = f32::from(size.height) < 560.;
        let side = |side: Side| (!prefs.is_folded()).then(|| prefs.open_on(side)).flatten();
        let right = side(Side::Right);
        let left = side(Side::Left).filter(|_| !(self.mobile.narrow && right.is_some()));
        let left = left.map(|pane| self.m_side_pane(pane, Side::Left, window, cx));
        let right = right.map(|pane| self.m_side_pane(pane, Side::Right, window, cx));
        let scene = self.mobile_scene(window, cx);
        h_flex()
            .size_full()
            .when(!prefs.rail_hidden, |this| {
                this.child(self.m_rail(&prefs, short, cx))
            })
            .children(left)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .relative()
                    .child(scene)
                    .when(prefs.rail_hidden, |this| {
                        this.child(
                            div()
                                .absolute()
                                .top(px(8.))
                                .left(px(8.))
                                .rounded(tokens::radius_container())
                                .bg(tokens::chrome())
                                .shadow(tokens::elevation())
                                .child(
                                    touch_button("m-rail-show", IconName::PanelLeftOpen, false)
                                        .on_click(cx.listener(|shell, _, _, cx| {
                                            shell.mobile.prefs().rail_hidden = false;
                                            shell.mobile.save();
                                            cx.notify();
                                        })),
                                ),
                        )
                    }),
            )
            .children(right)
            .into_any_element()
    }

    /// `short` on a phone turned sideways: icons only, so it all fits.
    fn m_rail(&mut self, prefs: &Prefs, short: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let spots = self.mobile.walk.spots();
        let open = |pane: Pane| !prefs.is_folded() && prefs.open_on(pane.side()) == Some(pane);
        v_flex()
            .w(px(RAIL))
            .flex_none()
            .h_full()
            .py(px(if short { 4. } else { 8. }))
            .gap(px(if short { 0. } else { 4. }))
            .items_center()
            .bg(tokens::chrome())
            .border_r_1()
            .border_color(tokens::border())
            .children(Pane::ALL.into_iter().map(|pane| {
                let on = open(pane);
                v_flex()
                    .items_center()
                    .relative()
                    .child(
                        touch_button(("m-rail", pane as usize), tab_icon(pane.tab()), on).on_click(
                            cx.listener(move |shell, _, _, cx| {
                                let narrow = shell.mobile.narrow;
                                let prefs = shell.mobile.prefs();
                                prefs.toggle(pane);
                                // One pane at a time when there's room for one.
                                if narrow && prefs.open_on(pane.side()) == Some(pane) {
                                    match pane.side() {
                                        Side::Left => prefs.right = None,
                                        Side::Right => prefs.left = None,
                                    }
                                }
                                shell.mobile.save();
                                cx.notify();
                            }),
                        ),
                    )
                    .when(!short, |this| {
                        this.child(
                            div()
                                .text_size(px(10.5))
                                .text_color(if on {
                                    tokens::check_on()
                                } else {
                                    tokens::text3()
                                })
                                .child(tab_label(pane.tab())),
                        )
                    })
                    .child(walkthrough::measure(&spots, Spot::Tab(pane.tab())))
            }))
            .child(div().flex_1())
            .child(
                touch_button(
                    "m-fold",
                    if prefs.is_folded() {
                        IconName::PanelLeftOpen
                    } else {
                        IconName::PanelLeftClose
                    },
                    prefs.is_folded(),
                )
                .on_click(cx.listener(|shell, _, _, cx| {
                    shell.mobile.prefs().toggle_fold();
                    shell.mobile.save();
                    cx.notify();
                })),
            )
            .child(
                touch_button("m-rail-hide", IconName::ChevronFirst, false).on_click(cx.listener(
                    |shell, _, _, cx| {
                        shell.mobile.prefs().rail_hidden = true;
                        shell.mobile.save();
                        cx.notify();
                    },
                )),
            )
            .child(
                touch_button("m-rail-settings", IconName::Settings, false)
                    .on_click(cx.listener(|shell, _, _, cx| shell.open_settings(cx))),
            )
    }

    fn m_side_pane(
        &mut self,
        pane: Pane,
        side: Side,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let body = self.m_pane_body(pane, window, cx);
        v_flex()
            .id(("side-pane", pane as usize))
            .w(px(PANE))
            .flex_none()
            .h_full()
            .bg(tokens::dock())
            .map(|this| match side {
                Side::Left => this.border_r_1(),
                Side::Right => this.border_l_1(),
            })
            .border_color(tokens::border())
            .child(
                h_flex()
                    .h(px(HEADER))
                    .flex_none()
                    .pl(px(16.))
                    .items_center()
                    .border_b_1()
                    .border_color(tokens::border())
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(tokens::text_strong())
                            .child(tab_label(pane.tab())),
                    )
                    .when(side == Side::Right, |this| {
                        this.child(self.m_header_actions(cx))
                    })
                    .child(
                        touch_button(("m-pane-close", pane as usize), IconName::Close, false)
                            .on_click(cx.listener(move |shell, _, _, cx| {
                                shell.mobile.prefs().toggle(pane);
                                shell.mobile.save();
                                cx.notify();
                            })),
                    ),
            )
            .child(div().flex_1().min_h_0().relative().child(body))
            .with_animation(
                ("side-pane-in", pane as usize),
                Animation::new(SLIDE).with_easing(tokens::easing_soft),
                move |this, delta| {
                    let shift = px(24. * (1. - delta));
                    match side {
                        Side::Left => this.opacity(delta).ml(-shift),
                        Side::Right => this.opacity(delta).mr(-shift),
                    }
                },
            )
            .into_any_element()
    }

    fn m_pane_body(
        &mut self,
        pane: Pane,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match pane {
            Pane::Explorer => self.mobile_explorer(window, cx),
            Pane::Properties => self.mobile_properties(window, cx),
            Pane::Scripts => self.mobile_scripts(window, cx),
            Pane::Play => self.mobile_play(window, cx),
        }
    }

    /// Play/Stop and the Output under it.
    fn mobile_play(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let playing = self.play.phase != super::play::Phase::Idle || self.local_run_active();
        let spots = self.mobile.walk.spots();
        let (_, output) = self.panel_parts(super::layout::Panel::Output, false, window, cx);
        v_flex()
            .size_full()
            .child(
                v_flex()
                    .p(px(16.))
                    .gap(px(8.))
                    .child(
                        h_flex()
                            .id("m-play")
                            .relative()
                            .h(px(56.))
                            .justify_center()
                            .items_center()
                            .gap(px(10.))
                            .rounded(tokens::radius_container())
                            .bg(if playing {
                                tokens::text_error()
                            } else {
                                tokens::check_on()
                            })
                            .text_color(rgb(0xffffff))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(16.))
                            .active(|this| this.opacity(0.85))
                            .child(
                                Icon::new(if playing {
                                    IconName::Square
                                } else {
                                    IconName::Play
                                })
                                .size(px(20.)),
                            )
                            .child(if playing {
                                t!("mobileui-stop")
                            } else {
                                t!("mobileui-play")
                            })
                            .child(walkthrough::measure(&spots, Spot::PlayButton))
                            .on_click(cx.listener(move |shell, _, _, cx| {
                                if playing {
                                    shell.menu_stop(cx);
                                } else {
                                    shell.menu_play(cx);
                                    shell.mobile_walk_event(walkthrough::Event::Played, cx);
                                }
                            })),
                    )
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(tokens::text3())
                            .child(t!("mobileui-play-hint")),
                    ),
            )
            .child(
                div()
                    .px(px(16.))
                    .pb(px(6.))
                    .text_size(px(12.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(tokens::text3())
                    .child(t!("mobileui-output")),
            )
            .child(div().flex_1().min_h_0().children(output))
            .into_any_element()
    }

    /// The host's gestures: two fingers pan the camera, a two- or
    /// three-finger tap undoes or redoes, three fingers held toggle the
    /// performance HUD.
    fn mobile_gesture(&mut self, gesture: Gesture, cx: &mut Context<Self>) {
        match gesture {
            Gesture::Pan {
                x,
                y,
                dx,
                dy,
                phase,
            } => {
                let viewport = self.viewport.clone();
                self.with_window(cx, move |_, window, cx| {
                    viewport.update(cx, |view, cx| {
                        view.touch_pan(point(px(x), px(y)), (dx, dy), phase, window, cx)
                    });
                });
            }
            Gesture::Tap { fingers } => match crate::mobile::touch::tap_action(fingers) {
                Some(TapAction::Undo) => {
                    self.undo(cx);
                    self.mobile_say(t!("mobileui-undone"), cx);
                }
                Some(TapAction::Redo) => {
                    self.redo(cx);
                    self.mobile_say(t!("mobileui-redone"), cx);
                }
                None => {}
            },
            Gesture::LongPress { fingers: 3 } => {
                let mut performance = self.performance();
                performance.overlay = !performance.overlay;
                self.set_performance(performance, cx);
            }
            Gesture::LongPress { .. } => {}
        }
    }

    /// A short note at the top of the screen.
    pub(super) fn mobile_say(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.mobile.toast = Some((text.into(), Instant::now()));
        cx.spawn(async move |shell, cx| {
            cx.background_executor().timer(TOAST).await;
            let _ = shell.update(cx, |_, cx| cx.notify());
        })
        .detach();
        cx.notify();
    }

    fn mobile_toast(&mut self) -> Option<AnyElement> {
        let (text, at) = self.mobile.toast.clone()?;
        if at.elapsed() >= TOAST {
            self.mobile.toast = None;
            return None;
        }
        Some(
            div()
                .absolute()
                .top(px(HEADER + 12.))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(
                    div()
                        .px(px(16.))
                        .py(px(10.))
                        .rounded(tokens::radius_container())
                        .bg(tokens::field_select())
                        .shadow(tokens::elevation())
                        .text_size(px(14.))
                        .text_color(tokens::text_strong())
                        .child(text),
                )
                .with_animation(
                    "m-toast",
                    Animation::new(SLIDE).with_easing(tokens::easing_soft),
                    |this, delta| this.opacity(delta),
                )
                .into_any_element(),
        )
    }

    /// The view steps down when the phone runs hot (`Performance::thermal`):
    /// says so once each time it starts.
    fn mobile_watch_thermal(&mut self, cx: &mut Context<Self>) {
        let now = crate::mobile::thermal_status();
        let was = std::mem::replace(&mut self.mobile.thermal, now);
        let hot = |status| status >= crate::settings::THERMAL_MODERATE;
        if self.performance().thermal && hot(now) && !hot(was) {
            self.mobile_say(t!("mobileui-hot"), cx);
        }
    }

    /// A swipe in from the side of a phone's screen steps to the next or
    /// previous tab.
    fn m_edge_swipe(&self, form: Form, cx: &mut Context<Self>) -> impl IntoElement {
        let shell = cx.entity().downgrade();
        canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                if form != Form::Phone {
                    return;
                }
                window.on_mouse_event(move |event: &TouchDragEvent, phase, window, cx| {
                    if phase != DispatchPhase::Capture {
                        return;
                    }
                    let _ = shell.update(cx, |shell, cx| {
                        let handled = shell.m_edge_swipe_step(event, bounds, cx);
                        if handled {
                            window.prevent_default();
                            cx.stop_propagation();
                        }
                    });
                });
            },
        )
        .absolute()
        .inset_0()
    }

    fn m_edge_swipe_step(
        &mut self,
        event: &TouchDragEvent,
        bounds: Bounds<Pixels>,
        cx: &mut Context<Self>,
    ) -> bool {
        match event.phase {
            TouchPhase::Started => {
                let x = event.start_position.x;
                let near = x - bounds.left() < px(EDGE) || bounds.right() - x < px(EDGE);
                if near && self.mobile.settings.is_none() && self.mobile.sheet.is_none() {
                    self.mobile.swipe = Some(event.start_position);
                }
                // Not claimed yet: a tap by the edge (a chevron, a back
                // arrow) still has to click.
                false
            }
            TouchPhase::Moved => self
                .mobile
                .swipe
                .is_some_and(|start| (event.position.x - start.x).abs() > px(EDGE / 2.)),
            TouchPhase::Ended | TouchPhase::Cancelled => {
                let Some(start) = self.mobile.swipe.take() else {
                    return false;
                };
                let dx = f32::from(event.position.x - start.x);
                let swiped = event.phase == TouchPhase::Ended && dx.abs() >= SWIPE;
                if swiped {
                    // A swipe to the left brings the tab on the right in.
                    let tab = self.mobile.prefs().tab;
                    if let Some(next) = tab.step(dx < 0.) {
                        self.mobile_show_tab(next, cx);
                    }
                }
                swiped
            }
        }
    }

    /// Settings, as a sheet in this window.
    pub(super) fn open_inline_settings(&mut self, cx: &mut Context<Self>) {
        if self.mobile.settings.is_some() {
            return;
        }
        // Built outside this update: Settings reads the shell as it starts.
        let handle = self.window_handle;
        let shell = cx.entity();
        cx.defer(move |cx| {
            let _ = handle.update(cx, |_, window, cx| {
                let weak = shell.downgrade();
                let close = move |_: &mut Window, cx: &mut App| {
                    let _ = weak.update(cx, |shell, cx| {
                        shell.mobile.settings = None;
                        cx.notify();
                    });
                };
                let view = SettingsWindow::inline(shell.clone(), close, window, cx);
                shell.update(cx, |shell, cx| {
                    shell.mobile.settings = Some(view);
                    cx.notify();
                });
            });
        });
    }
}

/// Measures where an element is laid out, for whoever needs its bounds
/// after the frame (a row under a dragged finger, a spotlight target).
pub(super) fn measure_into(cell: Rc<std::cell::Cell<Option<Bounds<Pixels>>>>) -> impl IntoElement {
    canvas(move |bounds, _, _| cell.set(Some(bounds)), |_, _, _, _| {})
        .absolute()
        .inset_0()
}
