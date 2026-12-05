//! The emotes menu: the wheel `.` opens over the game, its eight slots, and
//! the notice a pick that can't play gets. Drawn from the real client as
//! measured on Sober and the macOS client (2026-12-05, 1600x1000 and
//! 800x600 windows): a fixed size wheel centred on the view, nothing
//! animated (opening, closing and hover all change at once).

use std::cell::Cell;
use std::f32::consts::TAU;
use std::rc::Rc;
use std::time::Instant;

use gpui_kit::*;
use rbx_sim::emotes::{EmoteFailure, EmotesMenu, SLOTS};

mod paint;

use self::paint::{paint_alert, paint_wheel, white};
use super::super::WorkspaceView;
use super::{CoreAction, CoreGuiView, FONT, TOAST, WHITE};

/// The wheel's rim, and the dark disc in its middle.
const OUTER: f32 = 200.;
const INNER: f32 = 93.;
/// Where the slot numbers and the pictures sit, from the centre.
const NUMBER_AT: f32 = 110.5;
const PICTURE_AT: f32 = 155.;
const PICTURE: f32 = 60.;
/// The centre text's box and lines.
const TEXT_WIDTH: f32 = 170.;
const TEXT_SIZE: f32 = 23.;
const TEXT_LINE: f32 = 28.;
const SECTOR: f32 = TAU / SLOTS as f32;
/// The notice: its panel, the room its text has, and that text's size at
/// most.
const NOTICE_WIDTH: f32 = 432.;
const NOTICE_ROOM: f32 = 338.;
const NOTICE_TEXT: f32 = 24.;

/// How far the left stick tilts before it points at a slot: past 80% of
/// full tilt on the real client (0.8 doesn't, 0.82 does).
const STICK_PICK: f32 = 0.8;

/// The keys that move or jump the character: they close the wheel and go
/// on to the game.
const MOVE_KEYS: [&str; 9] = ["w", "a", "s", "d", "up", "down", "left", "right", "space"];

/// What the wheel keeps between frames.
#[derive(Default)]
pub(super) struct Wheel {
    /// Opened or closed here, until the sim's `EmotesMenuOpen` says so too.
    pending: Option<bool>,
    hover: Option<u8>,
    /// The notice up, since when.
    notice: Option<(EmoteFailure, Instant)>,
    /// Just opened: the game's held keys are let go.
    release: bool,
    /// Where the wheel was drawn, for the pointer.
    bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// The game last heard a tilted left stick, so it walks until told
    /// otherwise.
    stick_to_game: bool,
}

/// The slot under a point `(dx, dy)` from the centre, within the ring.
fn slot_at(dx: f32, dy: f32) -> Option<u8> {
    let r = (dx * dx + dy * dy).sqrt();
    if r <= INNER || r >= OUTER {
        return None;
    }
    // Clockwise from the top, slot 1 centred there.
    let angle = dx.atan2(-dy).rem_euclid(TAU);
    Some(((angle / SECTOR).round() as u8 % SLOTS) + 1)
}

impl CoreGuiView {
    /// The menu while `EmotesMenu` (and the top bar) is on.
    fn emotes_menu(&self) -> Option<&EmotesMenu> {
        self.state.as_ref()?.emotes.as_ref()
    }

    /// Whether the wheel is up.
    pub(super) fn wheel_open(&self) -> bool {
        !self.menu
            && self
                .emotes_menu()
                .is_some_and(|m| self.wheel.pending.unwrap_or(m.open))
    }

    pub(super) fn set_wheel(&mut self, open: bool) {
        if self.wheel_open() == open && self.wheel.pending.is_none() {
            return;
        }
        self.wheel.pending = Some(open);
        self.wheel.hover = None;
        self.wheel.release |= open;
        self.actions.push(CoreAction::EmotesMenu(open));
    }

    fn filled(&self, slot: u8) -> bool {
        self.emotes_menu()
            .is_some_and(|m| m.slots.iter().any(|s| s.slot == slot))
    }

    /// The wheel's pick: the emote in `slot` plays (an empty one does
    /// nothing), and the wheel closes.
    fn pick(&mut self, slot: u8) {
        if self.filled(slot) {
            self.actions.push(CoreAction::PlayEmote(slot));
        }
        self.set_wheel(false);
    }

    /// Whether the wheel just opened, so the game lets go of held keys.
    pub(crate) fn take_release(&mut self) -> bool {
        std::mem::take(&mut self.wheel.release)
    }

    /// The sim's menu state, and the notice for a pick that failed.
    pub(super) fn update_wheel(&mut self) {
        let state = self.state.as_mut();
        let failure = state.and_then(|s| std::mem::take(&mut s.emote_failures).pop());
        if let Some(failure) = failure {
            self.wheel.notice = Some((failure, Instant::now()));
        }
        if self
            .wheel
            .notice
            .is_some_and(|(_, at)| at.elapsed() >= TOAST)
        {
            self.wheel.notice = None;
        }
        let sim = self.emotes_menu().map(|m| m.open);
        if sim.is_none() || sim == self.wheel.pending {
            self.wheel.pending = None;
        }
        if !self.wheel_open() {
            self.wheel.hover = None;
        }
    }

    /// A key for the wheel: `.` opens and closes it; while it's up, 1 to 8
    /// pick, Escape swaps it for the menu, and moving or jumping closes it
    /// on the way to the game. `Some(taken)` when the wheel answered.
    pub(super) fn wheel_key(&mut self, keystroke: &Keystroke, pressed: bool) -> Option<bool> {
        let key = keystroke.key.as_str();
        let period = key == "." || keystroke.key_char.as_deref() == Some(".");
        if !self.wheel_open() {
            if period && self.emotes_menu().is_some() {
                if pressed {
                    self.set_wheel(true);
                }
                return Some(true);
            }
            return None;
        }
        if !pressed {
            return None;
        }
        if period {
            self.set_wheel(false);
            return Some(true);
        }
        if let Some(slot) = key.parse::<u8>().ok().filter(|n| (1..=SLOTS).contains(n)) {
            self.pick(slot);
            return Some(true);
        }
        if key == "escape" {
            self.set_wheel(false);
            self.open_menu();
            return Some(true);
        }
        if MOVE_KEYS.contains(&key) {
            self.set_wheel(false);
        }
        Some(false)
    }

    /// A gamepad button while the wheel is up, as on the real client: A
    /// plays the slot the left stick points at (with none, nothing
    /// happens) and B closes it. `None` for the buttons the wheel leaves
    /// to the game; the D-pad does nothing to it.
    pub(super) fn wheel_pad(&mut self, code: &str) -> Option<bool> {
        match code {
            "ButtonA" => {
                if let Some(slot) = self.wheel.hover {
                    self.pick(slot);
                }
                Some(true)
            }
            "ButtonB" => {
                self.set_wheel(false);
                Some(true)
            }
            _ => None,
        }
    }

    /// The left stick (`Thumbstick1`, y up). While the wheel is up it
    /// points at a slot, kept when the stick comes back to the middle, and
    /// the character stands still; the right stick still turns the camera.
    /// The Escape menu takes it too. Whether the game doesn't hear it.
    pub(crate) fn left_stick(&mut self, x: f32, y: f32) -> bool {
        if self.wheel_open() {
            let tilt = x.hypot(y);
            if tilt > STICK_PICK {
                let r = PICTURE_AT / tilt;
                self.wheel.hover = slot_at(x * r, -y * r).filter(|s| self.filled(*s));
            }
            return true;
        }
        if self.menu {
            return true;
        }
        self.wheel.stick_to_game = x != 0. || y != 0.;
        false
    }

    /// Once, when the wheel is up over a character the game still has
    /// walking: the game's left stick goes back to the middle.
    pub(crate) fn take_stick_release(&mut self) -> bool {
        self.wheel_open() && std::mem::take(&mut self.wheel.stick_to_game)
    }

    fn wheel_pointer(&self, at: Point<Pixels>) -> Option<(f32, f32)> {
        let c = self.wheel.bounds.get()?.center();
        Some((f32::from(at.x - c.x), f32::from(at.y - c.y)))
    }

    /// Clicks on a filled slot pick it; anywhere else closes the wheel.
    fn wheel_click(&mut self, at: Point<Pixels>) {
        match self.wheel_pointer(at).and_then(|(dx, dy)| slot_at(dx, dy)) {
            Some(slot) => self.pick(slot),
            None => self.set_wheel(false),
        }
    }

    fn wheel_hover(&mut self, at: Point<Pixels>) -> bool {
        let hover = self
            .wheel_pointer(at)
            .and_then(|(dx, dy)| slot_at(dx, dy))
            .filter(|slot| self.filled(*slot));
        std::mem::replace(&mut self.wheel.hover, hover) != hover
    }

    /// The emotes' pictures, loading.
    pub(super) fn load_wheel_pictures(&mut self) {
        let uris: Vec<String> = self
            .emotes_menu()
            .map(|m| m.slots.iter().map(|s| picture(s.asset_id)).collect())
            .unwrap_or_default();
        for uri in uris {
            self.load_image(&uri);
        }
    }

    /// The wheel, when up, over everything but the menu.
    pub(super) fn emote_wheel(&self, cx: &mut Context<WorkspaceView>) -> Option<Stateful<Div>> {
        if !self.wheel_open() {
            return None;
        }
        let menu = self.emotes_menu()?;
        let hover = self.wheel.hover;
        let report = self.wheel.bounds.clone();
        let middle = middle_text(menu, hover);
        let at = |r: f32, slot: u8, w: f32| {
            let angle = f32::from(slot - 1) * SECTOR;
            (
                px(OUTER + r * angle.sin() - w / 2.),
                px(OUTER - r * angle.cos() - w / 2.),
            )
        };
        let mut wheel = div()
            .relative()
            .size(px(OUTER * 2.))
            .rounded_full()
            .bg(rgba(0x00000099))
            .cursor_pointer()
            .child(
                canvas(
                    move |bounds, _, _| report.set(Some(bounds)),
                    move |bounds, _, window, _| paint_wheel(window, bounds, hover),
                )
                .absolute()
                .inset_0(),
            );
        for slot in 1..=SLOTS {
            let (left, top) = at(NUMBER_AT, slot, 30.);
            wheel = wheel.child(
                div()
                    .absolute()
                    .left(left)
                    .top(top)
                    .size(px(30.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(20.))
                    .text_color(rgb(WHITE))
                    .child(slot.to_string()),
            );
        }
        for slot in &menu.slots {
            let Some(Some(image)) = self.icons.get(&picture(slot.asset_id)) else {
                continue;
            };
            let (left, top) = at(PICTURE_AT, slot.slot, PICTURE);
            wheel = wheel.child(
                img(image.clone())
                    .absolute()
                    .left(left)
                    .top(top)
                    .size(px(PICTURE)),
            );
        }
        wheel = wheel.child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .w(px(TEXT_WIDTH))
                        .text_center()
                        .text_size(px(TEXT_SIZE))
                        .line_height(px(TEXT_LINE))
                        .text_color(rgb(WHITE))
                        .child(middle),
                ),
        );
        Some(
            div()
                .id("core-emotes")
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|view: &mut WorkspaceView, e: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        view.core_gui.wheel_click(e.position);
                        cx.notify();
                    }),
                )
                .on_mouse_move(cx.listener(
                    |view: &mut WorkspaceView, e: &MouseMoveEvent, _, cx| {
                        if view.core_gui.wheel_hover(e.position) {
                            cx.notify();
                        }
                    },
                ))
                .child(wheel),
        )
    }

    /// The notice for a pick that didn't play, flush left under the top
    /// bar: a fixed width panel, its text shrunk to fit (the R15 one is
    /// smaller than the other on the real client).
    pub(super) fn emote_notice(&self, window: &Window) -> Option<Div> {
        let (failure, _) = self.wheel.notice?;
        let text = match failure {
            EmoteFailure::NotR15 => t!("coregui-emotes-r15"),
            EmoteFailure::Unavailable => t!("coregui-emotes-unavailable"),
        };
        let run = TextRun {
            len: text.len(),
            font: font(FONT),
            color: white(1.).into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let wide = window
            .text_system()
            .shape_line(text.into(), px(NOTICE_TEXT), &[run], None)
            .width;
        let size = (NOTICE_TEXT * NOTICE_ROOM / f32::from(wide).max(1.)).min(NOTICE_TEXT);
        Some(
            div()
                .absolute()
                .left_0()
                .top(px(100.))
                .w(px(NOTICE_WIDTH))
                .h(px(72.))
                .flex()
                .items_center()
                .bg(rgba(0x000000b3))
                .child(
                    canvas(
                        |_, _, _| {},
                        |bounds, _, window, _| paint_alert(window, bounds),
                    )
                    .ml(px(19.))
                    .size(px(33.)),
                )
                .child(
                    div()
                        .ml(px(25.))
                        .whitespace_nowrap()
                        .text_size(px(size))
                        .text_color(rgb(WHITE))
                        .child(text),
                ),
        )
    }
}

/// An emote's picture: its catalog thumbnail (already a grey figure).
fn picture(asset_id: u64) -> String {
    format!("rbxthumb://type=Asset&id={asset_id}&w=150&h=150")
}

/// The wheel's middle: the pointed-at emote's name, else what to do, or,
/// with nothing equipped (signed out too), that there's nothing to pick.
fn middle_text(menu: &EmotesMenu, hover: Option<u8>) -> String {
    match hover.and_then(|h| menu.slots.iter().find(|s| s.slot == h)) {
        Some(slot) => slot.name.clone(),
        None if menu.slots.is_empty() => t!("coregui-emotes-none").to_owned(),
        None => t!("coregui-emotes-select").to_owned(),
    }
}

#[cfg(test)]
mod tests;
