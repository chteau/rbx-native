//! The Device Simulator: the Test ribbon's Device menu, and what a picked
//! device does to the 3D view and to the next Play.
//!
//! A game script cannot change what the client reports (`ViewportSize`,
//! `TouchEnabled`, `IsTenFootInterface` are read-only, and the emulation
//! members are plugin-only), so nothing here fakes a value. In Edit the view
//! is our own renderer: its `ScreenGui`s are laid out at the device's
//! logical size and safe area. In Play the real client is sized to the
//! device's logical resolution (see `workspace_view::device`), and Sober is
//! launched in the device's input mode (`device_sim::sober_keys`), so the
//! client reports genuine values, which the client probe sends back
//! (`Uplink::Device`): the badge shows them during Play, and the first
//! report of each Play goes to Output as a record of the live test.
//!
//! Pixel density reaches no script (Roblox exposes no DPI, and Sober's
//! `enable_hidpi` scales the window without reporting one), so its only
//! observable effect is how big the screen looks: Display scaling draws the
//! Edit screen at fit, 1:1 or physical size. Play stays 1:1, a foreign
//! window can be sized, never scaled, so a device larger than the 3D view
//! is refused there.
//!
//! The on-screen keyboard is a cover we draw over the bottom of the screen:
//! in Edit when the menu's toggle asks for it, in Play only while the client
//! reports a focused TextBox (cut out of the client window). The real
//! `OnScreenKeyboard*` properties are read-only, so the cover's rect goes to
//! the client (`keyboard` command) and game scripts read it through the
//! touch stand-in's `UserInputService`. The Android back
//! button sends Escape to the embedded client (Linux only, `client`).
//!
//! `RBX_STUDIO_DEVICE=<device name>[,rotate][,keyboard][,fit|actual|physical]`
//! picks a device at startup, with the keyboard cover shown and a display
//! scaling for this run only, and shows the Test ribbon, a screenshot aid,
//! since nothing else can open the Device menu on the editor's behalf.

mod client;
mod options;

use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rbx_viewer::SafeInsets;

use super::menu::{self, MenuId};
use super::play::session::PLAY_SOURCE;
use super::play::Phase;
use super::Shell;
use crate::command_bar::Feedback;
use crate::device_sim::{
    self, CustomDevice, Device, DisplayScaling, KeyboardLayout, Orientation, Os, Platform, Tier,
};
use crate::tokens;
use crate::workspace_view::device::{KeyboardStyle, Simulated};

/// Which device the menu has picked: one of `device_sim::devices`, or the
/// custom one from settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Choice {
    Builtin(usize),
    Custom,
}

pub(super) struct DeviceSim {
    choice: Option<Choice>,
    orientation: Orientation,
    /// Persisted in settings as `device_custom`.
    pub(super) custom: CustomDevice,
    /// The platform the running Play client was launched for (`None` inside:
    /// launched without simulation), `None` while no client runs. Sober reads
    /// its input mode at launch only, so a change of class needs a restart.
    launched: Option<Option<Platform>>,
    /// The on-screen keyboard cover is shown (the menu's toggle).
    keyboard: bool,
    /// Persisted in settings as `device_scaling`.
    pub(super) scaling: DisplayScaling,
    /// The keyboard cover's layout; persisted as `device_keyboard_layout`.
    pub(super) layout: KeyboardLayout,
    /// The running Play client's latest self-report.
    client: Option<rbx_play::protocol::DeviceReport>,
    /// The keyboard cover last told to the running client
    /// (`report::keyboard_rect`).
    keyboard_sent: Option<[u32; 4]>,
    /// The device was on the view when the Animation Editor took its
    /// screen away, and comes back when it is left.
    suspended: bool,
}

impl DeviceSim {
    pub(super) fn new(
        custom: CustomDevice,
        scaling: DisplayScaling,
        layout: KeyboardLayout,
    ) -> Self {
        DeviceSim {
            choice: None,
            orientation: Orientation::Landscape,
            custom,
            launched: None,
            keyboard: false,
            scaling,
            layout,
            client: None,
            keyboard_sent: None,
            suspended: false,
        }
    }

    pub(super) fn device(&self) -> Option<Device> {
        match self.choice? {
            Choice::Builtin(index) => device_sim::devices().get(index).copied(),
            Choice::Custom => Some(self.custom.device()),
        }
    }
}

/// Read once at startup by `Shell::new`; documented in this module's doc.
pub(crate) const DEVICE_VARIABLE: &str = "RBX_STUDIO_DEVICE";

impl Shell {
    /// [`DEVICE_VARIABLE`]'s startup pick.
    pub(super) fn apply_debug_device(&mut self, spec: &str, cx: &mut Context<Self>) {
        let mut parts = spec.split(',').map(str::trim);
        let name = parts.next().unwrap_or_default();
        if let Some(index) = device_sim::devices()
            .iter()
            .position(|device| device.name.eq_ignore_ascii_case(name))
        {
            self.pick_device(Some(Choice::Builtin(index)), cx);
            for part in parts {
                match part {
                    "rotate" => self.rotate_device(cx),
                    "keyboard" => self.device_sim.keyboard = true,
                    _ => {
                        if let Some(scaling) = DisplayScaling::from_key(part) {
                            self.device_sim.scaling = scaling;
                        }
                    }
                }
            }
            self.refresh_device_view(cx);
        }
        self.ribbon_tab = super::ribbon::Tab::Test;
    }

    /// The picked device, while the 3D view still shows its screen: a size
    /// typed into the Screen row or the UI Editor replaces it.
    fn simulated_device(&self, cx: &App) -> Option<Device> {
        let device = self.device_sim.device()?;
        let screen = device.screen(self.device_sim.orientation);
        (self.viewport.read(cx).emulated_screen() == Some(screen)).then_some(device)
    }

    /// The Animation Editor clears the view's screen for its stage; a
    /// simulated device is remembered rather than lost.
    pub(super) fn suspend_device(&mut self, cx: &App) {
        self.device_sim.suspended = self.simulated_device(cx).is_some();
    }

    /// Back from the Animation Editor: the device it set aside, if any.
    pub(super) fn resume_device(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.device_sim.suspended) {
            self.apply_device(cx);
        }
    }

    pub(super) fn pick_device(&mut self, choice: Option<Choice>, cx: &mut Context<Self>) {
        self.device_sim.choice = choice;
        if let Some(device) = self.device_sim.device() {
            self.device_sim.orientation = device.default_orientation();
        }
        self.apply_device(cx);
    }

    fn rotate_device(&mut self, cx: &mut Context<Self>) {
        self.device_sim.orientation = self.device_sim.orientation.rotated();
        self.apply_device(cx);
    }

    /// Puts the device's screen on the view: the same resolution the UI
    /// Editor lays out at, so the canvas and the 3D view agree.
    fn apply_device(&mut self, cx: &mut Context<Self>) {
        let Some(device) = self.device_sim.device() else {
            self.clear_viewport_screen(cx);
            self.device_restart_note(None);
            return;
        };
        self.set_resolution(device.screen(self.device_sim.orientation), cx);
        let simulated = self.simulated(&device);
        self.viewport
            .update(cx, |view, cx| view.set_device(Some(simulated), cx));
        self.device_restart_note(Some(device.platform));
    }

    /// Re-tells the view about the device after a change that keeps its
    /// screen: the keyboard, the scaling, a client report.
    /// The keyboard cover's globe key, or the Device menu, picked `layout`.
    pub(super) fn set_keyboard_layout(&mut self, layout: KeyboardLayout, cx: &mut Context<Self>) {
        self.device_sim.layout = layout;
        self.save_settings();
        self.refresh_device_view(cx);
    }

    fn refresh_device_view(&mut self, cx: &mut Context<Self>) {
        if let Some(device) = self.simulated_device(cx) {
            let simulated = self.simulated(&device);
            let screen = device.screen(self.device_sim.orientation);
            self.device_keyboard_to_client(screen, simulated.keyboard);
            self.viewport
                .update(cx, |view, cx| view.set_device(Some(simulated), cx));
        }
    }

    fn simulated(&self, device: &Device) -> Simulated {
        let orientation = self.device_sim.orientation;
        let insets = device.insets(orientation);
        let client = self.device_sim.client.as_ref();
        // In Play it follows the client, as the real keyboard does: up while
        // a TextBox (the chat bar included) has focus, down otherwise. The
        // menu's toggle previews it in Edit, where nothing takes input.
        let keyboard_shown = match self.device_sim.launched {
            Some(_) => client.is_some_and(|report| report.text_focus),
            None => self.device_sim.keyboard,
        };
        Simulated {
            label: device.label(orientation).into(),
            insets: SafeInsets {
                left: insets.left as f32,
                top: insets.top as f32,
                right: insets.right as f32,
                bottom: insets.bottom as f32,
            },
            plays: device.platform.plays(),
            logical_per_point: self.device_sim.scaling.logical_per_point(device),
            keyboard: match keyboard_shown {
                true => device.keyboard_height(orientation),
                false => 0,
            },
            keyboard_layout: self.device_sim.layout,
            keyboard_style: match (device.os, device.platform) {
                (Os::Android, _) => KeyboardStyle::Android,
                (_, Platform::Tablet) => KeyboardStyle::Ipad,
                _ => KeyboardStyle::Iphone,
            },
            client: client.map(|report| {
                let screen = device.screen(orientation);
                (
                    device_sim::report::summary(report).into(),
                    device_sim::report::mismatch(report, screen),
                )
            }),
        }
    }

    /// Size and orientation follow live; the input mode does not.
    fn device_restart_note(&mut self, now: Option<Platform>) {
        let Some(launched) = self.device_sim.launched else {
            return;
        };
        if cfg!(target_os = "linux") && device_sim::needs_restart(launched, now) {
            self.output.push(
                PLAY_SOURCE,
                Feedback::Warning(t!("devicesim-restart-note").to_owned()),
            );
        }
    }

    /// The probe's `DEVICE` for the next Play (`device_sim::probe_device`),
    /// empty when no device is simulated.
    pub(super) fn device_probe(&self, cx: &App) -> String {
        self.simulated_device(cx)
            .map(|device| device_sim::probe_device(device.platform).to_owned())
            .unwrap_or_default()
    }

    /// The Sober config keys for the next Play's client: the simulated
    /// device's input mode, or none (the user's own config) without one.
    pub(super) fn device_sober_config(&mut self, cx: &App) -> Vec<(String, serde_json::Value)> {
        let platform = self.simulated_device(cx).map(|device| device.platform);
        self.device_sim.launched = Some(platform);
        platform.map(device_sim::sober_keys).unwrap_or_default()
    }

    /// Tells the view whether the client is embedded over it, and forgets
    /// the launch's input mode once it stops.
    pub(super) fn device_play_changed(&mut self, cx: &mut Context<Self>) {
        let playing = self.play.phase == Phase::Running;
        if self.play.phase == Phase::Idle {
            self.device_sim.launched = None;
            self.device_sim.client = None;
            self.device_sim.keyboard_sent = None;
        }
        self.viewport
            .update(cx, |view, cx| view.set_playing(playing, cx));
        self.refresh_device_view(cx);
    }

    fn set_custom_device(&mut self, custom: CustomDevice, cx: &mut Context<Self>) {
        self.device_sim.custom = custom;
        self.save_settings();
        self.pick_device(Some(Choice::Custom), cx);
    }

    /// The viewport strip's device picker: "Current device" or the one
    /// simulated, and its menu.
    pub(super) fn device_pill(&self, cx: &mut Context<Self>) -> AnyElement {
        let device = self.simulated_device(cx);
        let value = match device {
            Some(device) => device.display_name(),
            None => t!("devicesim-current"),
        };
        let pill = super::viewport_strip::pill(
            "viewport-device",
            IconName::Smartphone,
            value,
            device.is_some(),
        );
        menu::dropdown(
            self,
            MenuId::Device,
            super::chrome::Trigger::new(pill).tooltip(t!("devicesim-tile")),
            self.device_items(cx),
            cx,
        )
        .into_any_element()
    }

    /// Turns the simulated device, beside its picker, when it rotates.
    pub(super) fn rotate_glyph(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let device = self.simulated_device(cx)?;
        if !device.platform.rotates() {
            return None;
        }
        let label = match self.device_sim.orientation.rotated() {
            Orientation::Portrait => t!("devicesim-rotate-portrait"),
            Orientation::Landscape => t!("devicesim-rotate-landscape"),
        };
        Some(
            div()
                .id("viewport-rotate")
                .flex_none()
                .size(px(24.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(tokens::radius())
                .cursor_pointer()
                .text_color(tokens::text_label())
                .hover(|this| {
                    tokens::hover_fx(this)
                        .bg(tokens::hover())
                        .text_color(tokens::text_full())
                })
                .tooltip(move |window, cx| super::tooltip::text(label, window, cx))
                .on_click(cx.listener(|shell, _, _, cx| shell.rotate_device(cx)))
                .child(Icon::new(IconName::RotateCw).size(px(14.)))
                .into_any_element(),
        )
    }

    fn device_items(&self, cx: &App) -> Vec<menu::Item> {
        let current = self.simulated_device(cx).and(self.device_sim.choice);
        let mut items = vec![menu::item(t!("devicesim-current"))
            .hint(t!("devicesim-current-hint"))
            .checked(current.is_none())
            .on_click(|shell, cx| shell.pick_device(None, cx))];
        // Near the top, where it is reached for most, not below a long list.
        let rotates = current.is_some()
            && self
                .device_sim
                .device()
                .is_some_and(|device| device.platform.rotates());
        let rotate = menu::item(match self.device_sim.orientation.rotated() {
            Orientation::Portrait => t!("devicesim-rotate-portrait"),
            Orientation::Landscape => t!("devicesim-rotate-landscape"),
        })
        .icon(IconName::RotateCw);
        items.push(match rotates {
            true => rotate.on_click(|shell, cx| shell.rotate_device(cx)),
            false => rotate.disabled(),
        });
        items.extend(self.device_option_items(cx));
        let mut group = None;
        for (index, device) in device_sim::devices().iter().enumerate() {
            let heading = (device.platform, device.tier);
            if group != Some(heading) {
                group = Some(heading);
                items.push(menu::separator());
                items.push(menu::item(group_label(device.platform, device.tier)).disabled());
            }
            let (w, h) = device.screen(device.default_orientation());
            let mut item = menu::item(format!("{}  {w}\u{d7}{h}", device.display_name()))
                .checked(current == Some(Choice::Builtin(index)))
                .on_click(move |shell, cx| shell.pick_device(Some(Choice::Builtin(index)), cx));
            if !device.platform.plays() {
                item = item.hint(t!("devicesim-no-play-hint"));
            }
            items.push(item);
        }
        items.extend(self.custom_items(current, cx));
        items
    }

    /// The custom device: picked as is, its size taken from the screen the
    /// view shows (typed into the Viewport dock's Screen row), and its
    /// platform cycled through the five.
    fn custom_items(&self, current: Option<Choice>, cx: &App) -> Vec<menu::Item> {
        let custom = self.device_sim.custom;
        let mut items = vec![
            menu::separator(),
            menu::item(t!("devicesim-custom")).disabled(),
            menu::item(format!(
                "{}\u{d7}{} {}",
                custom.width,
                custom.height,
                custom.platform.label()
            ))
            .checked(current == Some(Choice::Custom))
            .on_click(|shell, cx| shell.pick_device(Some(Choice::Custom), cx)),
        ];
        let screen = self.viewport.read(cx).emulated_screen();
        let take = menu::item(t!("devicesim-take-screen")).hint(t!("devicesim-take-screen-hint"));
        items.push(match screen {
            Some((width, height)) => take.on_click(move |shell, cx| {
                let custom = shell.device_sim.custom;
                shell.set_custom_device(CustomDevice::new(width, height, custom.platform), cx);
            }),
            None => take.disabled(),
        });
        // One row cycling the platform keeps the menu within a window's
        // height.
        let at = Platform::ALL.iter().position(|&p| p == custom.platform);
        let next = Platform::ALL[at.map_or(0, |at| (at + 1) % Platform::ALL.len())];
        items.push(
            menu::item(t!(
                "devicesim-custom-platform",
                from = custom.platform.label(),
                to = next.label()
            ))
            .on_click(move |shell, cx| {
                let custom = shell.device_sim.custom;
                shell.set_custom_device(CustomDevice::new(custom.width, custom.height, next), cx);
            }),
        );
        items
    }
}

fn group_label(platform: Platform, tier: Option<Tier>) -> String {
    match tier {
        Some(tier) => format!("{} \u{b7} {}", platform.label(), tier.label()),
        None => platform.label().to_owned(),
    }
}
