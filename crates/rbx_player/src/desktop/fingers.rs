//! The fingers on the screen, by the small numbers the game knows them by:
//! a system's own ids are any size and may never come back.

use rbx_sim::Phase;

#[derive(Default)]
pub(super) struct Fingers {
    /// The system's id of the finger in each place, while it is down.
    down: Vec<Option<u64>>,
}

impl Fingers {
    /// The game's number for the system's finger `id`, or `None` for one
    /// that was never put down.
    pub(super) fn id(&mut self, id: u64, phase: Phase) -> Option<u32> {
        let known = self.down.iter().position(|finger| *finger == Some(id));
        let place = match (known, phase) {
            (Some(place), _) => place,
            (None, Phase::Began) => {
                let free = self.down.iter().position(Option::is_none);
                free.unwrap_or_else(|| {
                    self.down.push(None);
                    self.down.len() - 1
                })
            }
            (None, _) => return None,
        };
        self.down[place] = (phase != Phase::Ended).then_some(id);
        Some(place as u32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_finger_keeps_its_number_until_it_lifts() {
        let mut fingers = Fingers::default();
        assert_eq!(fingers.id(900, Phase::Began), Some(0));
        assert_eq!(fingers.id(901, Phase::Began), Some(1));
        assert_eq!(fingers.id(900, Phase::Moved), Some(0));
        assert_eq!(fingers.id(900, Phase::Ended), Some(0));
        assert_eq!(fingers.id(901, Phase::Moved), Some(1));
        // The place left free goes to the next one down.
        assert_eq!(fingers.id(902, Phase::Began), Some(0));
    }

    #[test]
    fn a_finger_never_put_down_is_nobodys() {
        let mut fingers = Fingers::default();
        assert_eq!(fingers.id(7, Phase::Moved), None);
        assert_eq!(fingers.id(7, Phase::Ended), None);
    }
}
