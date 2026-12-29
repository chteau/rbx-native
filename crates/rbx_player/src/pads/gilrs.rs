//! Windows' and macOS's gamepads.

use std::collections::VecDeque;

use ::gilrs::{Axis, Button, EventType, Gilrs};

use super::Did;

pub(super) struct System {
    /// `None` where they can't be read: there's still a game to play.
    pads: Option<Gilrs>,
    /// The pads there were from the start.
    first: VecDeque<usize>,
}

impl Default for System {
    fn default() -> System {
        let pads = Gilrs::new()
            .map_err(|err| eprintln!("gamepads can't be read: {err}"))
            .ok();
        let first = pads.iter().flat_map(Gilrs::gamepads);
        System {
            first: first.map(|(id, _)| id.into()).collect(),
            pads,
        }
    }
}

impl System {
    pub(super) fn next(&mut self) -> Option<(usize, Did)> {
        if let Some(id) = self.first.pop_front() {
            return Some((id, Did::Came));
        }
        let pads = self.pads.as_mut()?;
        loop {
            let event = pads.next_event()?;
            if let Some(did) = did(event.event) {
                return Some((event.id.into(), did));
            }
        }
    }
}

fn did(event: EventType) -> Option<Did> {
    Some(match event {
        EventType::Connected => Did::Came,
        EventType::Disconnected => Did::Went,
        EventType::ButtonPressed(button, _) => Did::Button(code(button)?, true),
        EventType::ButtonReleased(button, _) => Did::Button(code(button)?, false),
        EventType::ButtonChanged(Button::LeftTrigger2, pulled, _) => Did::Trigger(0, pulled),
        EventType::ButtonChanged(Button::RightTrigger2, pulled, _) => Did::Trigger(1, pulled),
        EventType::AxisChanged(axis, at, _) => match axis {
            Axis::LeftStickX => Did::Stick(0, 0, at),
            Axis::LeftStickY => Did::Stick(0, 1, at),
            Axis::RightStickX => Did::Stick(1, 0, at),
            Axis::RightStickY => Did::Stick(1, 1, at),
            _ => return None,
        },
        _ => return None,
    })
}

/// `button` as `Enum.KeyCode` has it. The triggers are read by how far they
/// are pulled instead.
fn code(button: Button) -> Option<&'static str> {
    Some(match button {
        Button::South => "ButtonA",
        Button::East => "ButtonB",
        Button::West => "ButtonX",
        Button::North => "ButtonY",
        Button::LeftTrigger => "ButtonL1",
        Button::RightTrigger => "ButtonR1",
        Button::Select => "ButtonSelect",
        Button::Start => "ButtonStart",
        Button::LeftThumb => "ButtonL3",
        Button::RightThumb => "ButtonR3",
        Button::DPadUp => "DPadUp",
        Button::DPadDown => "DPadDown",
        Button::DPadLeft => "DPadLeft",
        Button::DPadRight => "DPadRight",
        _ => return None,
    })
}
