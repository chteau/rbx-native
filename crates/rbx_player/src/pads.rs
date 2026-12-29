//! The gamepads of a computer or a phone, as the game hears them.

use std::collections::HashMap;

use rbx_sim::Input;

#[cfg(target_os = "linux")]
mod evdev;
#[cfg(target_os = "linux")]
use evdev::System;
#[cfg(any(windows, target_os = "macos"))]
mod gilrs;
#[cfg(any(windows, target_os = "macos"))]
use gilrs::System;
#[cfg(any(test, target_os = "android"))]
mod android;
#[cfg(target_os = "android")]
pub(crate) use android::{Motion, System};
#[cfg(target_os = "ios")]
mod ios;
#[cfg(target_os = "ios")]
use ios::System;

/// The most a game can tell apart (`Gamepad1` to `Gamepad8`).
const MOST: u8 = 8;
/// How far a stick can lean without a thumb on it.
const REST: f32 = 0.08;

/// Something a pad did; which pad is a number of the system's.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Did {
    Came,
    Went,
    /// A button by its `Enum.KeyCode` name, down or up.
    Button(&'static str, bool),
    /// The left (0) or right (1) trigger, 0 to 1.
    Trigger(usize, f32),
    /// The left (0) or right (1) stick's x (0) or y (1), up positive.
    Stick(usize, usize, f32),
}

/// The pads there are, in the game's words.
#[derive(Default)]
pub struct Pads {
    system: System,
    hands: Hands,
}

impl Pads {
    /// Where what a phone's pads do is put in.
    #[cfg(target_os = "android")]
    pub(crate) fn system(&mut self) -> &mut System {
        &mut self.system
    }

    /// What the pads did since the last call. While the window is behind
    /// another, `listening` is false: only plugging in and out counts then.
    pub fn take(&mut self, listening: bool) -> Vec<Input> {
        let mut inputs = Vec::new();
        while let Some((id, did)) = self.system.next() {
            self.hands.heard(id, did, listening, &mut inputs);
        }
        if !listening {
            self.hands.let_go(&mut inputs);
        }
        inputs
    }
}

/// Which pad is whose, and what each is doing.
#[derive(Default)]
struct Hands(HashMap<usize, Hand>);

#[derive(Default)]
struct Hand {
    number: u8,
    down: Vec<&'static str>,
    /// Where each stick is, and where the game was told it is.
    sticks: [[f32; 2]; 2],
    told: [[f32; 2]; 2],
    triggers: [f32; 2],
}

impl Hands {
    fn heard(&mut self, id: usize, did: Did, listening: bool, inputs: &mut Vec<Input>) {
        match did {
            Did::Came => self.came(id, inputs),
            Did::Went => {
                if let Some(mut hand) = self.0.remove(&id) {
                    hand.let_go(inputs);
                    inputs.push(Input::Gamepad {
                        pad: hand.number,
                        connected: false,
                    });
                }
            }
            did => {
                if let Some(hand) = self.0.get_mut(&id).filter(|_| listening) {
                    hand.did(did, inputs);
                }
            }
        }
    }

    fn came(&mut self, id: usize, inputs: &mut Vec<Input>) {
        if self.0.contains_key(&id) {
            return;
        }
        let free = |n: &u8| !self.0.values().any(|hand| hand.number == *n);
        let Some(number) = (1..=MOST).find(free) else {
            return;
        };
        let hand = Hand {
            number,
            ..Hand::default()
        };
        self.0.insert(id, hand);
        inputs.push(Input::Gamepad {
            pad: number,
            connected: true,
        });
    }

    fn let_go(&mut self, inputs: &mut Vec<Input>) {
        for hand in self.0.values_mut() {
            hand.let_go(inputs);
        }
    }
}

impl Hand {
    fn did(&mut self, did: Did, inputs: &mut Vec<Input>) {
        match did {
            Did::Came | Did::Went => {}
            Did::Button(code, down) => self.press(code, down, inputs),
            Did::Trigger(side, pulled) => self.pull(side, pulled, inputs),
            Did::Stick(side, axis, at) => {
                self.sticks[side][axis] = at.clamp(-1., 1.);
                self.tilt(side, inputs);
            }
        }
    }

    fn press(&mut self, code: &'static str, down: bool, inputs: &mut Vec<Input>) {
        if self.down.contains(&code) == down {
            return;
        }
        match down {
            true => self.down.push(code),
            false => self.down.retain(|held| *held != code),
        }
        inputs.push(Input::GamepadButton {
            pad: self.number,
            code: code.to_owned(),
            down,
        });
    }

    fn pull(&mut self, side: usize, pulled: f32, inputs: &mut Vec<Input>) {
        let pulled = pulled.clamp(0., 1.);
        if self.triggers[side] == pulled {
            return;
        }
        self.triggers[side] = pulled;
        inputs.push(Input::GamepadAxis {
            pad: self.number,
            code: ["ButtonL2", "ButtonR2"][side].to_owned(),
            position: [0., 0., pulled],
        });
    }

    fn tilt(&mut self, side: usize, inputs: &mut Vec<Input>) {
        let mut at = self.sticks[side];
        if at[0].hypot(at[1]) < REST {
            at = [0.; 2];
        }
        if self.told[side] == at {
            return;
        }
        self.told[side] = at;
        inputs.push(Input::GamepadAxis {
            pad: self.number,
            code: ["Thumbstick1", "Thumbstick2"][side].to_owned(),
            position: [at[0], at[1], 0.],
        });
    }

    /// Lets go of everything, so nothing stays held with nobody there.
    fn let_go(&mut self, inputs: &mut Vec<Input>) {
        for code in std::mem::take(&mut self.down) {
            inputs.push(Input::GamepadButton {
                pad: self.number,
                code: code.to_owned(),
                down: false,
            });
        }
        self.sticks = [[0.; 2]; 2];
        for side in [0, 1] {
            self.tilt(side, inputs);
            self.pull(side, 0., inputs);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heard(hands: &mut Hands, id: usize, did: Did) -> Vec<Input> {
        let mut inputs = Vec::new();
        hands.heard(id, did, true, &mut inputs);
        inputs
    }

    fn button(down: bool) -> Input {
        Input::GamepadButton {
            pad: 1,
            code: "ButtonA".to_owned(),
            down,
        }
    }

    fn stick(x: f32, y: f32) -> Input {
        Input::GamepadAxis {
            pad: 1,
            code: "Thumbstick1".to_owned(),
            position: [x, y, 0.],
        }
    }

    #[test]
    fn pads_keep_their_number_until_they_go() {
        let mut hands = Hands::default();
        for id in [7, 3, 7] {
            heard(&mut hands, id, Did::Came);
        }
        assert_eq!((hands.0[&7].number, hands.0[&3].number), (1, 2));
        // The next one gets the number that is free again.
        heard(&mut hands, 7, Did::Went);
        heard(&mut hands, 9, Did::Came);
        assert_eq!((hands.0[&9].number, hands.0[&3].number), (1, 2));
    }

    #[test]
    fn a_thumb_off_the_stick_is_a_stick_at_rest() {
        let mut hands = Hands::default();
        heard(&mut hands, 0, Did::Came);
        assert!(heard(&mut hands, 0, Did::Stick(0, 0, 0.03)).is_empty());
        assert_eq!(
            heard(&mut hands, 0, Did::Stick(0, 1, 1.)),
            [stick(0.03, 1.)]
        );
        assert_eq!(
            heard(&mut hands, 0, Did::Stick(0, 1, 0.01)),
            [stick(0., 0.)]
        );
    }

    #[test]
    fn a_window_left_behind_lets_go_of_the_pad() {
        let mut hands = Hands::default();
        heard(&mut hands, 0, Did::Came);
        assert_eq!(
            heard(&mut hands, 0, Did::Button("ButtonA", true)),
            [button(true)]
        );
        // Said twice, it is still one press.
        assert!(heard(&mut hands, 0, Did::Button("ButtonA", true)).is_empty());
        heard(&mut hands, 0, Did::Stick(0, 0, -1.));

        let mut inputs = Vec::new();
        hands.let_go(&mut inputs);
        assert_eq!(inputs, [button(false), stick(0., 0.)]);
        inputs.clear();
        hands.let_go(&mut inputs);
        hands.heard(0, Did::Button("ButtonA", true), false, &mut inputs);
        assert!(inputs.is_empty());
    }
}
