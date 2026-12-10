//! The touch editor: what the Android app shows instead of the desktop
//! shell (or any build with `RBXN_MOBILE_UI` set, to try it on a desktop).
//!
//! It wears the desktop's own design (`kit`): the ribbon's tiles, the
//! docks' headers and hairlines on the black ground, the Properties
//! controls, the theme's colours, only drawn for a finger. A phone on its
//! side, the layout the app starts in, gets the tiles down the left edge
//! and one dock beside the 3D view; a tablet gets a dock either side; a
//! phone held upright gets the tiles along the bottom and one full-height
//! pane at a time (`mobile::layout`). The 3D view carries its tools, Undo,
//! Redo and Play on floating ribbon groups. Which layout is picked from the
//! window's size on every frame, so a rotation switches live.

mod explorer;
mod gestures;
mod kit;
mod panel;
mod portrait;
mod properties;
mod scene;
mod script;
mod sheets;
mod walkthrough;
mod wide;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui_kit::assets::IconName;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::mobile::layout::{self, Form, Pane, Prefs, Tab};
use crate::mobile::touch::Gesture;
use crate::tokens;

use super::layout::Panel;
use super::settings_window::SettingsWindow;
use super::Shell;

use sheets::Sheet;
pub(super) use walkthrough::Event as WalkEvent;

/// The rail's width: a tile and the longest label it carries.
const RAIL: f32 = 84.;
/// A dock beside the view: a phone's on its side, and a tablet's.
const DOCK_LANDSCAPE: f32 = 300.;
const DOCK_TABLET: f32 = 340.;
/// An edge swipe starts this close to the side of the screen and travels
/// at least `SWIPE` to switch tabs.
const EDGE: f32 = 24.;
const SWIPE: f32 = 64.;
const TOAST: Duration = Duration::from_millis(1600);
/// Motion: docks and panels slide in this fast.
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

/// A pane's icon and name: the desktop dock toggle's, where it has one.
fn pane_face(pane: Pane) -> (IconName, &'static str) {
    use super::ribbon::dock_face;
    match pane {
        Pane::Explorer => dock_face(Panel::Explorer),
        Pane::Properties => dock_face(Panel::Properties),
        Pane::Scripts => (IconName::FileCode, t!("mobileui-tab-scripts")),
        Pane::Output => dock_face(Panel::Output),
    }
}

fn tab_face(tab: Tab) -> (IconName, &'static str) {
    match tab.pane() {
        Some(pane) => pane_face(pane),
        None => (IconName::Box, t!("mobileui-tab-scene")),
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
            Form::Portrait => self.m_portrait(window, cx),
            Form::Landscape | Form::Tablet => self.m_wide(form, window, cx),
        };
        let swipe = self.m_edge_swipe(form, cx);
        div()
            .relative()
            .size_full()
            .bg(tokens::black())
            .text_color(tokens::text())
            .text_size(kit::text())
            .line_height(kit::text() * 1.35)
            .child(body)
            .child(swipe)
            .children(self.mobile_toast(form))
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

    pub(super) fn mobile_playing(&self) -> bool {
        self.play.phase != super::play::Phase::Idle || self.local_run_active()
    }

    pub(super) fn mobile_show_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        let prefs = self.mobile.prefs();
        if prefs.tab == tab {
            return;
        }
        match tab.pane() {
            Some(pane) => prefs.show(pane),
            None => prefs.tab = tab,
        }
        self.mobile.save();
        cx.notify();
    }

    /// Opens `pane` wherever the layout shows panes: its tab on a phone
    /// upright, a dock otherwise.
    pub(super) fn mobile_show_pane(&mut self, pane: Pane, cx: &mut Context<Self>) {
        self.mobile.prefs().show(pane);
        self.mobile.save();
        cx.notify();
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
            Pane::Output => {
                let (_, output) = self.panel_parts(Panel::Output, false, window, cx);
                v_flex().size_full().children(output).into_any_element()
            }
        }
    }

    /// A short note, the desktop's notice in the corner.
    pub(super) fn mobile_say(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.mobile.toast = Some((text.into(), Instant::now()));
        cx.spawn(async move |shell, cx| {
            cx.background_executor().timer(TOAST).await;
            let _ = shell.update(cx, |_, cx| cx.notify());
        })
        .detach();
        cx.notify();
    }

    /// The note, drawn as the desktop's update notice is (its surface,
    /// radius and hairline), in the 3D view's corner clear of the tools.
    fn mobile_toast(&mut self, form: Form) -> Option<AnyElement> {
        let (text, at) = self.mobile.toast.clone()?;
        if at.elapsed() >= TOAST {
            self.mobile.toast = None;
            return None;
        }
        Some(
            div()
                .absolute()
                .right(px(12.))
                .map(|this| match form {
                    Form::Portrait => this.top(kit::target() + px(12.)),
                    _ => this.top(px(8.)),
                })
                .child(
                    h_flex()
                        .gap(px(8.))
                        .py(px(10.))
                        .px(px(12.))
                        .items_center()
                        .rounded(tokens::radius_container())
                        .bg(tokens::field_select())
                        .shadow(tokens::elevation())
                        .text_size(kit::text_small())
                        .text_color(tokens::text())
                        .child(
                            div()
                                .text_color(tokens::check_on())
                                .child(kit::icon(IconName::Info, kit::glyph())),
                        )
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

    /// Settings, inside this window.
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

    /// Settings › Layout › Orientation: turns the screen now and keeps it.
    pub(super) fn mobile_set_orientation(
        &mut self,
        orientation: crate::mobile::Orientation,
        cx: &mut Context<Self>,
    ) {
        self.mobile.prefs().orientation = orientation;
        self.mobile.save();
        crate::mobile::request_orientation(orientation);
        cx.notify();
    }

    pub(super) fn mobile_orientation(&self) -> crate::mobile::Orientation {
        match &self.mobile.prefs {
            Some(prefs) => prefs.orientation,
            None => Prefs::load().orientation,
        }
    }

    /// Whether panels open along the bottom (an upright phone) rather than
    /// down the right edge.
    pub(super) fn mobile_upright(&self) -> bool {
        self.mobile.form == Some(Form::Portrait)
    }
}

/// Measures where an element is laid out, for whoever needs its bounds
/// after the frame (a row under a dragged finger, a spotlight target).
pub(super) fn measure_into(cell: Rc<std::cell::Cell<Option<Bounds<Pixels>>>>) -> impl IntoElement {
    canvas(move |bounds, _, _| cell.set(Some(bounds)), |_, _, _, _| {})
        .absolute()
        .inset_0()
}
