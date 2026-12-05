//! Test › Controller: Studio's Controller Emulator. A drawn pad you click,
//! drag and drive from the keyboard, and behind it a virtual gamepad
//! (`rbx_play::gamepad`) the Play client sees as real hardware.
//!
//! As in Studio, the pad is plugged in only while this window is open
//! during a Play session: opening it mid-session connects the device,
//! closing it unplugs it. The client must be allowed to see it, so a Play
//! started while the window is open (or with "Prepare every Play" on) adds
//! Sober's gamepad permission and the sandbox's `/dev/input` access, see
//! [`Shell::controller_client_options`].

mod drawing;
mod editor;
mod mapping;

use std::collections::HashSet;

use gpui_kit::component::{h_flex, v_flex, Root};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rbx_play::gamepad::{Button, Device, PadError, PadState, Side, VirtualPad};
use rbx_play::launch::ClientOptions;

use crate::launcher::ui;
use crate::tokens;

use super::play::Phase;
use super::settings_window::kit;
use super::Shell;
use editor::Editing;
use mapping::{Bindings, Saved};

const WIDTH: f32 = 640.;
const HEIGHT: f32 = 680.;

/// Opens the window with the editor, for a capture.
pub(crate) const OPEN_VARIABLE: &str = "RBX_STUDIO_CONTROLLER_EMULATOR";

/// Sober's own switch for reading gamepads; off by default.
const SOBER_GAMEPAD_KEY: &str = "allow_gamepad_permission";
/// Sober's flatpak grants only the GPU; the pad's event node lives under
/// `/dev/input`, which this opens to the sandbox.
const FLATPAK_INPUT: &str = "--device=input";

pub(crate) struct ControllerEmulator {
    shell: Entity<Shell>,
    /// The pad as Play (local) reads it (`Shell::controller_pad`).
    local_pad: std::rc::Rc<std::cell::Cell<Option<PadState>>>,
    saved: Saved,
    bindings: Bindings,
    /// Keys held down in this window that a binding uses.
    held: HashSet<String>,
    /// What clicks and drags on the drawing hold.
    pointer: PadState,
    pad: Option<VirtualPad>,
    /// Why the pad isn't connected, when it should be.
    problem: Option<String>,
    /// A Play (local) runs: its client reads `local_pad`, no device needed.
    local_run: bool,
    editing: Option<Editing>,
    /// A stick or trigger being dragged on the drawing.
    drag: Option<drawing::Drag>,
    /// Where the drawing's sticks and triggers were last laid out.
    geometry: drawing::Geometry,
    focus: FocusHandle,
    /// The language the window title was set in.
    lang: usize,
    _subscriptions: Vec<Subscription>,
}

impl Shell {
    /// Brings the Controller Emulator forward, opening it if it isn't.
    pub(in crate::shell) fn open_controller_emulator(&mut self, cx: &mut Context<Self>) {
        if let Some(existing) = &self.controller_window {
            if existing
                .update(cx, |_, window, _| window.activate_window())
                .is_ok()
            {
                return;
            }
        }
        // Deferred: the window's first render reads this `Shell`.
        let shell = cx.entity();
        cx.defer(move |cx| {
            let opened = ControllerEmulator::open(shell.clone(), cx);
            shell.update(cx, |shell, _| shell.controller_window = opened);
        });
    }

    /// Adds what the client needs to see the pad: when the window is open
    /// now (it will connect once Play starts) or the saved switch is on.
    pub(in crate::shell) fn controller_client_options(
        &mut self,
        options: &mut ClientOptions,
        cx: &mut Context<Self>,
    ) {
        let open = self
            .controller_window
            .is_some_and(|window| window.update(cx, |_, _, _| ()).is_ok());
        if open || Saved::load().enabled {
            options
                .sober_config
                .push((SOBER_GAMEPAD_KEY.into(), serde_json::Value::Bool(true)));
            options.flatpak_args.push(FLATPAK_INPUT.into());
        }
    }
}

/// Closing the window unplugs the pad from Play (local) too.
impl Drop for ControllerEmulator {
    fn drop(&mut self) {
        self.local_pad.set(None);
    }
}

impl ControllerEmulator {
    fn open(shell: Entity<Shell>, cx: &mut App) -> Option<WindowHandle<Root>> {
        let options = WindowOptions {
            app_id: Some(crate::APP_ID.to_owned()),
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(tokens::scaled_width(WIDTH), tokens::scaled_width(HEIGHT)),
                cx,
            ))),
            is_resizable: false,
            app_owns_titlebar_drag: true,
            titlebar: Some(TitlebarOptions {
                title: Some(t!("misc5-controller-title").into()),
                appears_transparent: true,
                ..Default::default()
            }),
            window_decorations: Some(WindowDecorations::Client),
            window_background: crate::theme::active().effects.window,
            ..Default::default()
        };
        cx.open_window(options, move |window, cx| {
            let view = cx.new(|cx| ControllerEmulator::new(shell, window, cx));
            cx.new(|cx| Root::new(crate::window_blur::wrap(view, cx), window, cx))
        })
        .ok()
    }

    fn new(shell: Entity<Shell>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let saved = Saved::load();
        let bindings = saved.bindings(saved.device);
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        // Play starting and stopping is what plugs the pad in and out. Keys
        // let go in another window never come back here, so nothing held
        // outlives the focus, or a stick would stay pushed for good.
        let subscriptions = vec![
            cx.observe(&shell, |this, _, cx| this.sync_connection(cx)),
            cx.observe_window_activation(window, |this, window, cx| {
                if !window.is_window_active() {
                    this.release_keys(cx);
                }
            }),
        ];
        let local_pad = shell.read(cx).controller_pad.clone();
        let mut this = ControllerEmulator {
            shell,
            local_pad,
            saved,
            bindings,
            held: HashSet::new(),
            pointer: PadState::default(),
            pad: None,
            problem: None,
            local_run: false,
            editing: None,
            drag: None,
            geometry: drawing::Geometry::default(),
            focus,
            lang: crate::i18n::generation(),
            _subscriptions: subscriptions,
        };
        this.sync_connection(cx);
        this.local_pad.set(Some(this.output()));
        this
    }

    fn device(&self) -> Device {
        self.saved.device
    }

    fn playing(&self, cx: &App) -> bool {
        self.shell.read(cx).play.phase != Phase::Idle
    }

    /// Connects the pad while Play runs, disconnects it otherwise, and
    /// swaps it when the device changed. The Flatpak build tries at once,
    /// so the window says straight away why it can't.
    fn sync_connection(&mut self, cx: &mut Context<Self>) {
        let before = (self.pad.is_some(), self.problem.clone(), self.local_run);
        self.local_run = self.shell.read(cx).local_run_active();
        let want = (self.playing(cx) || rbx_play::sandbox::is_flatpak())
            && self.device().unavailable().is_none();
        if self
            .pad
            .as_ref()
            .is_some_and(|pad| pad.device() != self.device())
            || !want
        {
            self.pad = None;
        }
        if want && self.pad.is_none() && self.problem.is_none() {
            match VirtualPad::create(self.device()) {
                Ok(pad) => {
                    self.pad = Some(pad);
                    self.push(cx);
                }
                Err(error) => self.problem = Some(error.to_string()),
            }
        }
        if !want {
            self.problem = None;
        }
        // The Shell notifies on every change of its own; redraw only when
        // the connection did change.
        if before != (self.pad.is_some(), self.problem.clone(), self.local_run) {
            cx.notify();
        }
    }

    /// What the pad reports now: the drawing's state and the keyboard's.
    fn output(&self) -> PadState {
        mapping::merge(
            &self.pointer,
            &mapping::state_for(&self.held, &self.bindings),
        )
    }

    #[cfg_attr(not(target_os = "linux"), allow(unused_variables))]
    fn push(&mut self, cx: &App) {
        let output = self.output();
        self.local_pad.set(Some(output));
        if let Some(pad) = &mut self.pad {
            // This window holds the keyboard while it is used, and the client
            // ignores a pad while it lacks the focus (`Embedded::lend_focus`).
            #[cfg(target_os = "linux")]
            if let Some(client) = self.shell.read(cx).play_embedded() {
                let _ = client.lend_focus();
            }
            if let Err(error) = pad.send(output) {
                self.problem = Some(PadError::Io(error).to_string());
                self.pad = None;
            }
        }
    }

    fn select_device(&mut self, device: Device, cx: &mut Context<Self>) {
        self.saved.device = device;
        self.saved.save();
        self.bindings = self.saved.bindings(device);
        self.held.clear();
        self.pointer = PadState::default();
        self.editing = None;
        self.problem = None;
        self.sync_connection(cx);
    }

    fn toggle_enabled(&mut self, cx: &mut Context<Self>) {
        self.saved.enabled = !self.saved.enabled;
        self.saved.save();
        cx.notify();
    }

    pub(super) fn pointer_button(&mut self, button: Button, down: bool, cx: &mut Context<Self>) {
        self.pointer.set(button, down);
        self.push(cx);
        cx.notify();
    }

    pub(super) fn pointer_stick(&mut self, side: Side, x: f32, y: f32, cx: &mut Context<Self>) {
        self.pointer.set_stick(side, x, y);
        self.push(cx);
        cx.notify();
    }

    pub(super) fn pointer_trigger(&mut self, side: Side, value: f32, cx: &mut Context<Self>) {
        self.pointer.set_trigger(side, value);
        self.push(cx);
        cx.notify();
    }

    /// Commits the mapping editor's draft for the current device.
    fn save_bindings(&mut self, bindings: Bindings, cx: &mut Context<Self>) {
        self.saved.set_bindings(self.device(), bindings.clone());
        self.saved.save();
        self.bindings = bindings;
        self.editing = None;
        cx.notify();
    }

    fn key_down(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        if let Some(editing) = &mut self.editing {
            let handled = editing.record_key(key, self.saved.device);
            cx.notify();
            return handled;
        }
        if !self.bindings.values().any(|bound| bound == key) {
            return false;
        }
        if self.held.insert(key.to_owned()) {
            self.push(cx);
            cx.notify();
        }
        true
    }

    fn release_keys(&mut self, cx: &mut Context<Self>) {
        if !self.held.is_empty() {
            self.held.clear();
            self.push(cx);
            cx.notify();
        }
    }

    fn key_up(&mut self, key: &str, cx: &mut Context<Self>) {
        if self.held.remove(key) {
            self.push(cx);
            cx.notify();
        }
    }

    fn status(&self, cx: &App) -> (SharedString, Rgba) {
        if let Some(reason) = self.device().unavailable() {
            return (
                t!("misc5-controller-unavailable", reason = reason).into(),
                tokens::text3(),
            );
        }
        if let Some(problem) = &self.problem {
            return (problem.clone().into(), tokens::text_error());
        }
        match &self.pad {
            None if self.local_run => (t!("misc5-controller-connected").into(), tokens::text2()),
            Some(pad) => {
                let text: SharedString = match pad.event_node() {
                    Some(node) => t!("misc5-controller-connected-as", node = node.display()).into(),
                    None => t!("misc5-controller-connected").into(),
                };
                (text, tokens::text2())
            }
            None if self.playing(cx) => (t!("misc5-controller-connecting").into(), tokens::text2()),
            None => (t!("misc5-controller-not-connected").into(), tokens::text3()),
        }
    }

    fn device_picker(&self, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .flex_wrap()
            .gap(px(6.))
            .children(Device::ALL.into_iter().map(|device| {
                let selected = device == self.device();
                let pill = ui::pill(device.label(), None, selected);
                let id = SharedString::from(format!("controller-device-{}", device.key()));
                let item = div().id(ElementId::Name(id)).child(pill);
                match device.unavailable() {
                    Some(reason) => item.opacity(0.5).tooltip(move |window, cx| {
                        super::tooltip::text(format!("{} — {reason}", device.label()), window, cx)
                    }),
                    None => item.cursor_pointer().on_click(cx.listener(
                        move |this, _: &ClickEvent, _, cx| this.select_device(device, cx),
                    )),
                }
            }))
    }

    fn footer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let enabled = self.saved.enabled;
        h_flex()
            .flex_none()
            .gap_3()
            .px_4()
            .py_3()
            .items_center()
            .border_t_1()
            .border_color(tokens::border())
            .child(kit::toggle(
                "controller-prepare-every-play",
                enabled,
                cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_enabled(cx)),
            ))
            .child(div().flex_1().child(t!("misc5-controller-prepare")))
            .when(self.device().unavailable().is_none(), |this| {
                this.child(
                    ui::button(
                        "controller-edit-mappings",
                        t!("misc5-controller-edit-mappings"),
                        ui::Weight::Secondary,
                        true,
                    )
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                        this.editing = Some(Editing::new(this.bindings.clone()));
                        cx.notify();
                    })),
                )
            })
    }
}

impl Render for ControllerEmulator {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if crate::i18n::changed(&mut self.lang) {
            window.set_window_title(t!("misc5-controller-title"));
        }
        let (status, status_color) = self.status(cx);
        let device = self.device();
        let output = self.output();
        let body = match &self.editing {
            Some(editing) => editor::editor(device, editing, &self.geometry, cx).into_any_element(),
            None if device.unavailable().is_some() => div().flex_1().into_any_element(),
            None => drawing::controller(device, &output, None, None, &self.geometry, cx)
                .into_any_element(),
        };
        v_flex()
            .id("controller-emulator")
            .track_focus(&self.focus)
            .size_full()
            .bg(tokens::dock())
            .font_family(tokens::font_ui())
            .text_size(px(13.))
            .text_color(tokens::text())
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if this.key_down(&event.keystroke.key, cx) {
                    cx.stop_propagation();
                }
            }))
            .on_key_up(
                cx.listener(|this, event: &KeyUpEvent, _, cx| {
                    this.key_up(&event.keystroke.key, cx)
                }),
            )
            // Drags are followed window-wide, so a stick keeps moving when
            // the pointer leaves its circle.
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                drawing::drag_move(this, event.position, cx)
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, cx| drawing::drag_end(this, cx)),
            )
            .child(super::chrome::window_topbar(
                t!("misc5-controller-title").into(),
                false,
                |window, cx| window.defer(cx, |window, _| window.remove_window()),
            ))
            .child(
                v_flex()
                    .flex_none()
                    .gap_2()
                    .px_4()
                    .py_3()
                    .border_b_1()
                    .border_color(tokens::border())
                    .child(self.device_picker(cx))
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(status_color)
                            .child(status),
                    ),
            )
            .child(v_flex().flex_1().min_h_0().child(body))
            .child(self.footer(cx))
    }
}
