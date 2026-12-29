//! What is touched, pressed and pushed on an Android phone. winit takes
//! every motion for a finger and drops all of a gamepad's but its left
//! stick, so the game reads the system's input first and leaves it none.

use rbx_sim::Phase;
use winit::platform::android::activity::input::{
    Axis, InputEvent, KeyAction, KeyEvent, KeyMapChar, MotionAction, MotionEvent, Pointer,
};
use winit::platform::android::activity::{AndroidApp, InputStatus};

use super::android_keys::code;
use super::Open;
use crate::pads::Motion;

impl Open {
    pub(super) fn take_input(&mut self) {
        let Some(app) = crate::android::app() else {
            return;
        };
        let Ok(mut events) = app.input_events_iter() else {
            return;
        };
        while events.next(|event| match event {
            InputEvent::MotionEvent(event) => self.motion(event),
            InputEvent::KeyEvent(event) => self.key(app, event),
            _ => InputStatus::Unhandled,
        }) {}
    }

    fn motion(&mut self, event: &MotionEvent) -> InputStatus {
        if event.source().is_joystick_class() {
            let to = pad_motion(&event.pointer_at_index(0));
            return taken(self.pads.system().moved(event.device_id(), to));
        }
        let phase = match event.action() {
            MotionAction::Down | MotionAction::PointerDown => Phase::Began,
            MotionAction::Move => Phase::Moved,
            MotionAction::Up | MotionAction::PointerUp | MotionAction::Cancel => Phase::Ended,
            _ => return InputStatus::Unhandled,
        };
        // Down and up are one finger's, the rest is all of theirs.
        let one = !matches!(event.action(), MotionAction::Move | MotionAction::Cancel);
        for pointer in event.pointers() {
            if !one || pointer.pointer_index() == event.pointer_index() {
                let at = [pointer.x().into(), pointer.y().into()];
                self.touched(pointer.pointer_id() as u64, at, phase);
            }
        }
        InputStatus::Handled
    }

    fn key(&mut self, app: &AndroidApp, event: &KeyEvent) -> InputStatus {
        let down = event.action() == KeyAction::Down;
        let key = event.key_code().into();
        if self.pads.system().key(event.device_id(), key, down) {
            return InputStatus::Handled;
        }
        // The volume keys and the like stay the phone's.
        let Some(code) = code(key) else {
            return InputStatus::Unhandled;
        };
        let typed = if down { self.typed(app, event) } else { None };
        let text = typed.map(String::from).unwrap_or_default();
        self.pressed(code, down, &text);
        InputStatus::Handled
    }

    /// The character a key pressed now writes, with the accent of the one
    /// before it.
    fn typed(&mut self, app: &AndroidApp, event: &KeyEvent) -> Option<char> {
        let map = app.device_key_character_map(event.device_id()).ok()?;
        match map.get(event.key_code(), event.meta_state()).ok()? {
            KeyMapChar::Unicode(typed) => match self.accent.take() {
                Some(accent) => map.get_dead_char(accent, typed).ok()?,
                None => Some(typed),
            },
            KeyMapChar::CombiningAccent(accent) => {
                self.accent = Some(accent);
                None
            }
            KeyMapChar::None => None,
        }
    }
}

fn taken(taken: bool) -> InputStatus {
    match taken {
        true => InputStatus::Handled,
        false => InputStatus::Unhandled,
    }
}

/// Where Android's guide for controllers says everything is.
fn pad_motion(pointer: &Pointer) -> Motion {
    let at = |axis| pointer.axis_value(axis);
    Motion {
        sticks: [[at(Axis::X), at(Axis::Y)], [at(Axis::Z), at(Axis::Rz)]],
        hat: [at(Axis::HatX), at(Axis::HatY)],
        // A pad has one or the other, or says the same with both.
        triggers: [
            at(Axis::Ltrigger).max(at(Axis::Brake)),
            at(Axis::Rtrigger).max(at(Axis::Gas)),
        ],
    }
}
