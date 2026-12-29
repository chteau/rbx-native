//! An Android phone's gamepads. The system sends a pad's buttons as keys and
//! its sticks as motions, among the screen's own: `desktop/android.rs` tells
//! them apart and brings what is a pad's here.

use std::collections::{HashMap, VecDeque};

use super::Did;

/// How far a D-pad that comes as an axis leans before it counts as pressed.
/// It only ever says -1, 0 or 1.
const PRESSED: f32 = 0.5;

/// Where everything on a pad that moves is, as Android has it.
#[derive(Clone, Copy, Default)]
pub(crate) struct Motion {
    /// The left and the right stick, x and y, down positive.
    pub sticks: [[f32; 2]; 2],
    /// The D-pad, x and y, down positive.
    pub hat: [f32; 2],
    /// The left and the right trigger, 0 to 1.
    pub triggers: [f32; 2],
}

/// What a pad's D-pad and triggers were last said to be. Some pads have them
/// as axes, some as keys and some as both, and one that has them as keys
/// says 0 with every motion of a stick: only a change of the axis counts.
#[derive(Default)]
struct Pad {
    hat: [f32; 2],
    triggers: [f32; 2],
}

#[derive(Default)]
pub(crate) struct System {
    pads: HashMap<i32, Pad>,
    said: VecDeque<(usize, Did)>,
}

impl System {
    pub(super) fn next(&mut self) -> Option<(usize, Did)> {
        self.said.pop_front()
    }

    /// The pads connected now, by the ids the system gives its devices.
    pub(crate) fn there(&mut self, ids: &[i32]) {
        let gone: Vec<i32> = (self.pads.keys().copied())
            .filter(|id| !ids.contains(id))
            .collect();
        for id in gone {
            self.pads.remove(&id);
            self.say(id, Did::Went);
        }
        for id in ids {
            if !self.pads.contains_key(id) {
                self.pads.insert(*id, Pad::default());
                self.say(*id, Did::Came);
            }
        }
    }

    /// A key of device `id`, by its `KeyEvent.KEYCODE_` number. Whether it
    /// was a pad's to press.
    pub(crate) fn key(&mut self, id: i32, key: u32, down: bool) -> bool {
        let Some(pad) = self.pads.get(&id) else {
            return false;
        };
        let trigger = match key {
            BUTTON_L2 => Some(0),
            BUTTON_R2 => Some(1),
            _ => None,
        };
        if let Some(side) = trigger {
            // How far it's pulled says more than that it is.
            if pad.triggers[side] == 0. {
                let pulled = if down { 1. } else { 0. };
                self.say(id, Did::Trigger(side, pulled));
            }
            return true;
        }
        let Some(code) = code(key) else {
            return false;
        };
        self.say(id, Did::Button(code, down));
        true
    }

    /// Something on device `id` moved. Whether it was a pad's to move.
    pub(crate) fn moved(&mut self, id: i32, to: Motion) -> bool {
        let Some(pad) = self.pads.get_mut(&id) else {
            return false;
        };
        let before = std::mem::replace(
            pad,
            Pad {
                hat: to.hat,
                triggers: to.triggers,
            },
        );
        for side in [0, 1] {
            let [x, y] = to.sticks[side];
            self.say(id, Did::Stick(side, 0, x));
            self.say(id, Did::Stick(side, 1, -y));
            if before.triggers[side] != to.triggers[side] {
                self.say(id, Did::Trigger(side, to.triggers[side]));
            }
        }
        for (axis, [less, more]) in HAT.into_iter().enumerate() {
            if before.hat[axis] != to.hat[axis] {
                self.say(id, Did::Button(less, to.hat[axis] < -PRESSED));
                self.say(id, Did::Button(more, to.hat[axis] > PRESSED));
            }
        }
        true
    }

    fn say(&mut self, id: i32, did: Did) {
        self.said.push_back((id as usize, did));
    }
}

/// What the D-pad's x and y press, leaning to the negative side and to the
/// positive one.
const HAT: [[&str; 2]; 2] = [["DPadLeft", "DPadRight"], ["DPadUp", "DPadDown"]];

const BUTTON_L2: u32 = 104;
const BUTTON_R2: u32 = 105;

/// A `KeyEvent.KEYCODE_` as `Enum.KeyCode` has it.
fn code(key: u32) -> Option<&'static str> {
    Some(match key {
        19 => "DPadUp",
        20 => "DPadDown",
        21 => "DPadLeft",
        22 => "DPadRight",
        96 => "ButtonA",
        97 => "ButtonB",
        99 => "ButtonX",
        100 => "ButtonY",
        102 => "ButtonL1",
        103 => "ButtonR1",
        106 => "ButtonL3",
        107 => "ButtonR3",
        108 => "ButtonStart",
        109 => "ButtonSelect",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(system: &mut System) -> Vec<Did> {
        std::iter::from_fn(|| system.next())
            .map(|(_, did)| did)
            .collect()
    }

    fn with_pad() -> System {
        let mut system = System::default();
        system.there(&[5]);
        assert_eq!(said(&mut system), [Did::Came]);
        system
    }

    #[test]
    fn pads_come_and_go_once() {
        let mut system = with_pad();
        system.there(&[5, 8]);
        system.there(&[5, 8]);
        assert_eq!(system.next(), Some((8, Did::Came)));
        assert_eq!(system.next(), None);
        system.there(&[8]);
        assert_eq!(system.next(), Some((5, Did::Went)));
        assert_eq!(system.next(), None);
    }

    #[test]
    fn only_a_pads_keys_are_taken() {
        let mut system = with_pad();
        assert!(system.key(5, 96, true));
        assert_eq!(said(&mut system), [Did::Button("ButtonA", true)]);
        // A keyboard's arrow is an arrow, and a pad's back key is the
        // phone's.
        assert!(!system.key(6, 19, true));
        assert!(!system.key(5, 4, true));
        assert!(!system.moved(6, Motion::default()));
        assert!(said(&mut system).is_empty());
    }

    #[test]
    fn a_stick_pushed_up_is_up() {
        let mut system = with_pad();
        let up = Motion {
            sticks: [[0., -1.], [0.5, 0.]],
            ..Motion::default()
        };
        assert!(system.moved(5, up));
        let said = said(&mut system);
        assert!(said.contains(&Did::Stick(0, 1, 1.)), "{said:?}");
        assert!(said.contains(&Did::Stick(1, 0, 0.5)), "{said:?}");
        assert_eq!(said.len(), 4, "nothing else moved: {said:?}");
    }

    #[test]
    fn a_d_pad_works_as_an_axis_and_as_keys() {
        let mut system = with_pad();
        let left = Motion {
            hat: [-1., 0.],
            ..Motion::default()
        };
        let buttons = |system: &mut System| -> Vec<Did> {
            let mut all = said(system);
            all.retain(|did| matches!(did, Did::Button(..)));
            all
        };
        system.moved(5, left);
        assert_eq!(
            buttons(&mut system),
            [
                Did::Button("DPadLeft", true),
                Did::Button("DPadRight", false)
            ]
        );
        system.moved(5, Motion::default());
        assert!(buttons(&mut system).contains(&Did::Button("DPadLeft", false)));
        // Held as a key, a stick moving doesn't let go of it.
        system.key(5, 19, true);
        system.moved(5, Motion::default());
        assert_eq!(buttons(&mut system), [Did::Button("DPadUp", true)]);
    }

    #[test]
    fn a_trigger_with_an_axis_goes_by_how_far_it_is_pulled() {
        let mut system = with_pad();
        let pulled = Motion {
            triggers: [0.4, 0.],
            ..Motion::default()
        };
        system.moved(5, pulled);
        assert!(said(&mut system).contains(&Did::Trigger(0, 0.4)));
        assert!(system.key(5, BUTTON_L2, true));
        assert!(said(&mut system).is_empty());
        // One without only has its key.
        assert!(system.key(5, BUTTON_R2, true));
        assert_eq!(said(&mut system), [Did::Trigger(1, 1.)]);
    }
}
