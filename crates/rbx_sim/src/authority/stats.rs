//! What a Server Authority client's numbers are, for the editor's take on
//! Studio's Server Authority visualizer (creator-docs
//! `projects/server-authority/techniques`, Debugging).

use std::collections::VecDeque;

use rbx_dom::CFrameData;

/// The prediction rate looks back this many frames (8 s).
const WINDOW: u64 = 8 * 60;
/// Mispredictions the timeline keeps.
const KEPT: usize = 64;

/// A Server Authority client's numbers, as the visualizer's panels show
/// them.
#[derive(Clone, Debug, Default)]
pub struct AuthorityStats {
    /// The share of instances checked against the server's state over the
    /// last 8 seconds that it got right.
    pub prediction: f64,
    /// The share of its inputs the server took in time.
    pub input_accept: f64,
    /// Frames between its simulation and the server's.
    pub step_offset: i64,
    /// Frames its inputs take to reach the server.
    pub input_latency: u64,
    /// Instances it predicts.
    pub predicted: usize,
    /// Frames the last rollback replayed, and the most in the last 8
    /// seconds.
    pub resim_steps: u64,
    pub max_resim_steps: u64,
    /// Inputs the server dropped: too old, out of order, its buffer full.
    pub drops: [u64; 3],
    /// How far `Automatic` prediction reaches, in studs.
    pub radius: f64,
    /// Instances its bound functions made: the server's copy took their
    /// place, no copy came and they went, the server made one it didn't,
    /// still waiting.
    pub stitched: u64,
    pub expired: u64,
    pub server_only: u64,
    pub live: usize,
    /// Two instances made the same frame with one stitch id: on the
    /// server, here.
    pub collisions: [u64; 2],
    /// Mispredictions, oldest first.
    pub mispredictions: Vec<Misprediction>,
}

/// A misprediction the timeline keeps: the server's frame, the client's
/// when the server's state came, and each instance it got wrong.
#[derive(Clone, Debug)]
pub struct Misprediction {
    pub server_step: u64,
    pub client_step: u64,
    pub instances: Vec<Mispredicted>,
}

/// An instance a client got wrong: where it had it and where the server
/// did, and its size (parts; zero for the rest).
#[derive(Clone, Debug)]
pub struct Mispredicted {
    pub name: String,
    pub predicted: CFrameData,
    pub server: CFrameData,
    pub size: [f32; 3],
}

/// A client's running tallies behind [`AuthorityStats`].
#[derive(Default)]
pub(crate) struct Tally {
    /// Per check against the server's state: its frame, the instances
    /// checked and those wrong.
    checks: VecDeque<(u64, usize, usize)>,
    /// Per rollback: its frame and the frames replayed.
    resims: VecDeque<(u64, u64)>,
    pub mispredictions: VecDeque<Misprediction>,
    pub stitched: u64,
    pub expired: u64,
    pub server_only: u64,
    pub collisions: [u64; 2],
}

impl Tally {
    pub(crate) fn checked(&mut self, frame: u64, checked: usize, wrong: usize) {
        self.checks.push_back((frame, checked, wrong));
        while self.checks.front().is_some_and(|c| c.0 + WINDOW < frame) {
            self.checks.pop_front();
        }
    }

    pub(crate) fn resimulated(&mut self, frame: u64, steps: u64) {
        self.resims.push_back((frame, steps));
        while self.resims.front().is_some_and(|r| r.0 + WINDOW < frame) {
            self.resims.pop_front();
        }
    }

    pub(crate) fn mispredicted(&mut self, misprediction: Misprediction) {
        if self.mispredictions.len() == KEPT {
            self.mispredictions.pop_front();
        }
        self.mispredictions.push_back(misprediction);
    }

    /// The share right over the window: all of it with nothing checked.
    pub(crate) fn prediction(&self) -> f64 {
        let (checked, wrong) = self
            .checks
            .iter()
            .fold((0, 0), |(c, w), e| (c + e.1, w + e.2));
        if checked == 0 {
            1.0
        } else {
            1.0 - wrong as f64 / checked as f64
        }
    }

    /// The last rollback's frames replayed, and the most in the window.
    pub(crate) fn resims(&self) -> (u64, u64) {
        let last = self.resims.back().map_or(0, |r| r.1);
        (last, self.resims.iter().map(|r| r.1).max().unwrap_or(0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_prediction_rate_forgets_past_8_seconds() {
        let mut tally = Tally::default();
        assert_eq!(tally.prediction(), 1.0);
        tally.checked(10, 4, 4);
        tally.checked(11, 4, 0);
        assert_eq!(tally.prediction(), 0.5);
        tally.checked(10 + WINDOW + 1, 4, 0);
        assert_eq!(tally.prediction(), 1.0);
    }

    #[test]
    fn resims_keep_the_last_and_the_most() {
        let mut tally = Tally::default();
        tally.resimulated(5, 12);
        tally.resimulated(6, 3);
        assert_eq!(tally.resims(), (3, 12));
        tally.resimulated(6 + WINDOW, 2);
        assert_eq!(tally.resims(), (2, 3));
    }
}
