//! An iPhone's and an iPad's gamepads, through Apple's GameController. Never
//! run on one yet.

use std::collections::VecDeque;

use objc2::rc::autoreleasepool;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};

use super::Did;

#[link(name = "GameController", kind = "framework")]
extern "C" {}

/// The system keeps where everything on a pad is, so all of it is read each
/// time; [`super::Hands`] tells the game what is new.
#[derive(Default)]
pub(super) struct System {
    /// The pads there were at the last look.
    there: Vec<usize>,
    said: VecDeque<(usize, Did)>,
    /// Whether this round's look is done: `next` is called until it has
    /// nothing more to say.
    looked: bool,
}

impl System {
    pub(super) fn next(&mut self) -> Option<(usize, Did)> {
        if !self.looked {
            autoreleasepool(|_| self.look());
        }
        let said = self.said.pop_front();
        self.looked = said.is_some();
        said
    }

    fn look(&mut self) {
        let mut there = Vec::new();
        // SAFETY: the classes and methods are GameController's and
        // Foundation's, with the types their headers say, on the main
        // thread, where winit calls this.
        unsafe {
            let pads: *mut AnyObject = msg_send![class!(GCController), controllers];
            let count: usize = msg_send![pads, count];
            for at in 0..count {
                let pad: *mut AnyObject = msg_send![pads, objectAtIndex: at];
                // A remote has none, and nothing to play with.
                let held: *mut AnyObject = msg_send![pad, extendedGamepad];
                if held.is_null() {
                    continue;
                }
                let id = pad as usize;
                there.push(id);
                if !self.there.contains(&id) {
                    self.said.push_back((id, Did::Came));
                }
                self.read(id, held);
            }
        }
        for id in &self.there {
            if !there.contains(id) {
                self.said.push_back((*id, Did::Went));
            }
        }
        self.there = there;
    }

    /// # Safety
    /// `pad` is a `GCExtendedGamepad`.
    unsafe fn read(&mut self, id: usize, pad: *mut AnyObject) {
        let hat: *mut AnyObject = msg_send![pad, dpad];
        let buttons: [(&'static str, *mut AnyObject); 14] = [
            ("ButtonA", msg_send![pad, buttonA]),
            ("ButtonB", msg_send![pad, buttonB]),
            ("ButtonX", msg_send![pad, buttonX]),
            ("ButtonY", msg_send![pad, buttonY]),
            ("ButtonL1", msg_send![pad, leftShoulder]),
            ("ButtonR1", msg_send![pad, rightShoulder]),
            ("ButtonL3", msg_send![pad, leftThumbstickButton]),
            ("ButtonR3", msg_send![pad, rightThumbstickButton]),
            ("ButtonStart", msg_send![pad, buttonMenu]),
            ("ButtonSelect", msg_send![pad, buttonOptions]),
            ("DPadUp", msg_send![hat, up]),
            ("DPadDown", msg_send![hat, down]),
            ("DPadLeft", msg_send![hat, left]),
            ("DPadRight", msg_send![hat, right]),
        ];
        for (code, button) in buttons {
            // Not every pad has the ones under the sticks, nor Options.
            if !button.is_null() {
                let down: bool = msg_send![button, isPressed];
                self.said.push_back((id, Did::Button(code, down)));
            }
        }
        let triggers: [*mut AnyObject; 2] =
            [msg_send![pad, leftTrigger], msg_send![pad, rightTrigger]];
        let sticks: [*mut AnyObject; 2] = [
            msg_send![pad, leftThumbstick],
            msg_send![pad, rightThumbstick],
        ];
        for side in [0, 1] {
            let pulled: f32 = msg_send![triggers[side], value];
            self.said.push_back((id, Did::Trigger(side, pulled)));
            let axes: [*mut AnyObject; 2] = [
                msg_send![sticks[side], xAxis],
                msg_send![sticks[side], yAxis],
            ];
            for (axis, input) in axes.into_iter().enumerate() {
                let at: f32 = msg_send![input, value];
                self.said.push_back((id, Did::Stick(side, axis, at)));
            }
        }
    }
}
