//! Linux's gamepads, read from the kernel (`/dev/input`), which has every
//! pad say the same things. Nothing to install: whoever sits at the computer
//! may read its pads.

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use ::evdev::{AbsoluteAxisCode as Abs, Device, EventSummary, KeyCode as Key};

use super::Did;

/// How often to look for a pad just plugged in.
const LOOK: Duration = Duration::from_secs(2);
/// The makers whose buttons are named by where they are. Everyone else's are
/// by the letter on them, which has X and Y the other way round.
const BY_PLACE: [u16; 2] = [0x054c, 0x057e];

#[derive(Default)]
pub(super) struct System {
    pads: HashMap<PathBuf, Pad>,
    /// What is plugged in and isn't a pad.
    others: HashSet<PathBuf>,
    looked: Option<Instant>,
    /// The next pad's number.
    count: usize,
    said: VecDeque<(usize, Did)>,
    /// Read since `next` last ran dry.
    read: bool,
}

struct Pad {
    id: usize,
    device: Device,
    /// Each axis's lowest and highest.
    ranges: HashMap<Abs, (i32, i32)>,
    layout: Layout,
}

/// How a pad says things.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Layout {
    by_place: bool,
    /// Bluetooth Xbox pads: the right stick is on `Z` and `RZ`, the triggers
    /// are a car's pedals.
    pedals: bool,
    /// The triggers say how far they're pulled, not only that they are.
    pulled: bool,
}

impl System {
    pub(super) fn next(&mut self) -> Option<(usize, Did)> {
        if self.said.is_empty() && !self.read {
            self.look();
            self.listen();
            self.read = true;
        }
        let next = self.said.pop_front();
        self.read = next.is_some();
        next
    }

    fn look(&mut self) {
        if self.looked.is_some_and(|at| at.elapsed() < LOOK) {
            return;
        }
        self.looked = Some(Instant::now());
        let entries = std::fs::read_dir("/dev/input").into_iter().flatten();
        let there: HashSet<PathBuf> = entries
            .flatten()
            .filter(|entry| entry.file_name().as_encoded_bytes().starts_with(b"event"))
            .map(|entry| entry.path())
            .collect();
        self.others.retain(|path| there.contains(path));
        for path in there {
            if self.others.contains(&path) || self.pads.contains_key(&path) {
                continue;
            }
            match open(&path, self.count) {
                // Not ours to read, or not yet: a pad just plugged in takes
                // a moment to be handed over.
                None => {}
                Some(None) => {
                    self.others.insert(path);
                }
                Some(Some(pad)) => {
                    self.count += 1;
                    self.said.push_back((pad.id, Did::Came));
                    self.pads.insert(path, pad);
                }
            }
        }
    }

    fn listen(&mut self) {
        let said = &mut self.said;
        self.pads.retain(|_, pad| {
            loop {
                match pad.device.fetch_events() {
                    Ok(events) => {
                        for event in events {
                            let (first, second) = match event.destructure() {
                                EventSummary::Key(_, key, value) => {
                                    (pad.layout.key(key, value != 0), None)
                                }
                                EventSummary::AbsoluteAxis(_, axis, value) => {
                                    let range = pad.ranges.get(&axis).copied();
                                    pad.layout.axis(axis, value, range.unwrap_or_default())
                                }
                                _ => (None, None),
                            };
                            said.extend(first.into_iter().chain(second).map(|did| (pad.id, did)));
                        }
                    }
                    Err(err) if err.kind() == ErrorKind::WouldBlock => return true,
                    Err(err) if err.kind() == ErrorKind::Interrupted => {}
                    Err(_) => {
                        said.push_back((pad.id, Did::Went));
                        return false;
                    }
                }
            }
        });
    }
}

/// The pad at `path`; `Some(None)` is something else, `None` can't be read.
fn open(path: &Path, id: usize) -> Option<Option<Pad>> {
    let device = Device::open(path).ok()?;
    let is_pad = device
        .supported_keys()
        .is_some_and(|keys| keys.contains(Key::BTN_SOUTH));
    if !is_pad {
        return Some(None);
    }
    device.set_nonblocking(true).ok()?;
    let ranges: HashMap<Abs, (i32, i32)> = device
        .get_absinfo()
        .ok()?
        .map(|(axis, info)| (axis, (info.minimum(), info.maximum())))
        .collect();
    let has = |axis| ranges.contains_key(&axis);
    let pedals = has(Abs::ABS_GAS) && has(Abs::ABS_BRAKE);
    let layout = Layout {
        by_place: BY_PLACE.contains(&device.input_id().vendor()),
        pedals,
        pulled: pedals || (has(Abs::ABS_RX) && has(Abs::ABS_Z) && has(Abs::ABS_RZ)),
    };
    Some(Some(Pad {
        id,
        device,
        ranges,
        layout,
    }))
}

impl Layout {
    fn key(self, key: Key, down: bool) -> Option<Did> {
        let code = match key {
            Key::BTN_SOUTH => "ButtonA",
            Key::BTN_EAST => "ButtonB",
            Key::BTN_NORTH if self.by_place => "ButtonY",
            Key::BTN_NORTH => "ButtonX",
            Key::BTN_WEST if self.by_place => "ButtonX",
            Key::BTN_WEST => "ButtonY",
            Key::BTN_TL => "ButtonL1",
            Key::BTN_TR => "ButtonR1",
            Key::BTN_TL2 if !self.pulled => return Some(Did::Trigger(0, f32::from(down))),
            Key::BTN_TR2 if !self.pulled => return Some(Did::Trigger(1, f32::from(down))),
            Key::BTN_SELECT => "ButtonSelect",
            Key::BTN_START => "ButtonStart",
            Key::BTN_THUMBL => "ButtonL3",
            Key::BTN_THUMBR => "ButtonR3",
            Key::BTN_DPAD_UP => "DPadUp",
            Key::BTN_DPAD_DOWN => "DPadDown",
            Key::BTN_DPAD_LEFT => "DPadLeft",
            Key::BTN_DPAD_RIGHT => "DPadRight",
            _ => return None,
        };
        Some(Did::Button(code, down))
    }

    /// Two things for the D-pad, which is one axis for each way and its
    /// opposite.
    fn axis(self, axis: Abs, value: i32, (low, high): (i32, i32)) -> (Option<Did>, Option<Did>) {
        let along = match high > low {
            true => (value - low) as f32 / (high - low) as f32,
            false => 0.,
        };
        let stick = |side, way| {
            // The kernel's down is positive.
            let at = along * 2. - 1.;
            Did::Stick(side, way, if way == 1 { -at } else { at })
        };
        let did = match axis {
            Abs::ABS_X => stick(0, 0),
            Abs::ABS_Y => stick(0, 1),
            Abs::ABS_RX => stick(1, 0),
            Abs::ABS_RY => stick(1, 1),
            Abs::ABS_Z if self.pedals => stick(1, 0),
            Abs::ABS_RZ if self.pedals => stick(1, 1),
            Abs::ABS_BRAKE if self.pedals => Did::Trigger(0, along),
            Abs::ABS_GAS if self.pedals => Did::Trigger(1, along),
            Abs::ABS_Z if self.pulled => Did::Trigger(0, along),
            Abs::ABS_RZ if self.pulled => Did::Trigger(1, along),
            Abs::ABS_HAT0X => {
                return (
                    Some(Did::Button("DPadLeft", value < 0)),
                    Some(Did::Button("DPadRight", value > 0)),
                )
            }
            Abs::ABS_HAT0Y => {
                return (
                    Some(Did::Button("DPadUp", value < 0)),
                    Some(Did::Button("DPadDown", value > 0)),
                )
            }
            _ => return (None, None),
        };
        (Some(did), None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const XBOX: Layout = Layout {
        by_place: false,
        pedals: false,
        pulled: true,
    };

    #[test]
    fn x_and_y_are_where_the_maker_put_them() {
        let sony = Layout {
            by_place: true,
            ..XBOX
        };
        let left = Some(Did::Button("ButtonX", true));
        assert_eq!(XBOX.key(Key::BTN_NORTH, true), left);
        assert_eq!(sony.key(Key::BTN_WEST, true), left);
    }

    #[test]
    fn sticks_go_up_and_triggers_go_in() {
        let sticks = (-32768, 32767);
        let (up, _) = XBOX.axis(Abs::ABS_Y, -32768, sticks);
        assert_eq!(up, Some(Did::Stick(0, 1, 1.)));
        let (pulled, _) = XBOX.axis(Abs::ABS_RZ, 255, (0, 255));
        assert_eq!(pulled, Some(Did::Trigger(1, 1.)));
        // The same axis is a stick on a Bluetooth one.
        let bluetooth = Layout {
            pedals: true,
            ..XBOX
        };
        let (right, _) = bluetooth.axis(Abs::ABS_Z, 65535, (0, 65535));
        assert_eq!(right, Some(Did::Stick(1, 0, 1.)));
    }

    #[test]
    fn a_trigger_that_only_clicks_is_all_the_way_in() {
        let clicks = Layout {
            pulled: false,
            ..XBOX
        };
        assert_eq!(clicks.key(Key::BTN_TL2, true), Some(Did::Trigger(0, 1.)));
        assert_eq!(XBOX.key(Key::BTN_TL2, true), None);
    }

    #[test]
    fn the_d_pad_let_go_of_lets_go_both_ways() {
        let (left, right) = XBOX.axis(Abs::ABS_HAT0X, 0, (-1, 1));
        assert_eq!(left, Some(Did::Button("DPadLeft", false)));
        assert_eq!(right, Some(Did::Button("DPadRight", false)));
    }
}
