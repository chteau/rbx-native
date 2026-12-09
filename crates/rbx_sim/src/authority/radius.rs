//! How far a Server Authority client predicts around its character.

use crate::FRAME_HZ;

/// The radius `Automatic` prediction reaches, in studs from the
/// character's root (a sphere: the PredictionRadius golden's raised row
/// fits one). As creator-docs `projects/server-authority/techniques`
/// (Simulation radius) says, it "grows and shrinks based on the
/// performance characteristics of the device": once a second, by what the
/// client's simulation steps (bound functions and physics, replays
/// included) cost on average (this thread's CPU time) over that second, over our
/// own floor. The golden's numbers: from
/// nothing it grows 4 studs a second, past 32 by 5% a second up to about
/// 988; a busy wait of 5 ms in a binding holds it, one of 8 ms or more
/// shrinks it by 30% a second.
#[derive(Debug)]
pub(crate) struct Radius {
    studs: f64,
    spent: f64,
    frames: u32,
    /// The cheapest second so far: our own floor.
    floor: f64,
}

/// Where the radius starts, on joining: nothing (the golden's first pass, a
/// few seconds in, was at 16 to 20 studs and growing 4 a second).
const RADIUS_START: f64 = 0.0;
/// Studs a second the radius grows by while it is small.
const RADIUS_STEP: f64 = 4.0;
/// Past this, it grows by [`RADIUS_GROW`] a second instead.
const RADIUS_LINEAR: f64 = 32.0;
const RADIUS_GROW: f64 = 1.05;
/// Where growing stops: the golden's row was predicted to 984 studs but
/// not 992, from 904 a second before (949 by 5%, then 997 cut).
const RADIUS_MAX: f64 = 988.0;
const RADIUS_SHRINK: f64 = 0.7;
/// What the real client's idle step costs (the golden's `_phase_ms`, 0.4
/// to 0.7 ms). Our steps cost what they cost on this engine, so the
/// thresholds judge the cost over our cheapest second, plus this: a
/// busy wait in a binding moves the radius as it does in Roblox, and a
/// debug build doesn't shrink it on its own.
const RADIUS_IDLE: f64 = 0.0005;
/// A step's average cost (seconds) past which the radius holds, and past
/// which it shrinks.
const RADIUS_HOLD: f64 = 0.0035;
const RADIUS_DROP: f64 = 0.0065;

impl Default for Radius {
    fn default() -> Self {
        Radius {
            studs: RADIUS_START,
            spent: 0.0,
            frames: 0,
            floor: f64::INFINITY,
        }
    }
}

impl Radius {
    pub(crate) fn studs(&self) -> f64 {
        self.studs
    }

    /// A simulation step that took `seconds`.
    pub(crate) fn step(&mut self, seconds: f64) {
        self.spent += seconds;
        self.frames += 1;
        if f64::from(self.frames) >= FRAME_HZ {
            self.adapt(self.spent / f64::from(self.frames));
            self.spent = 0.0;
            self.frames = 0;
        }
    }

    /// Time spent simulating outside a step (replaying frames).
    pub(crate) fn spend(&mut self, seconds: f64) {
        self.spent += seconds;
    }

    fn adapt(&mut self, cost: f64) {
        self.floor = self.floor.min(cost);
        let cost = cost - self.floor + RADIUS_IDLE;
        if cost > RADIUS_DROP {
            self.studs *= RADIUS_SHRINK;
        } else if cost <= RADIUS_HOLD {
            self.studs = if self.studs < RADIUS_LINEAR {
                (self.studs + RADIUS_STEP).min(RADIUS_LINEAR)
            } else {
                (self.studs * RADIUS_GROW).min(RADIUS_MAX)
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn second(radius: &mut Radius, cost: f64) {
        for _ in 0..FRAME_HZ as u32 {
            radius.step(cost);
        }
    }

    #[test]
    fn it_grows_4_studs_a_second_then_5_percent() {
        let mut radius = Radius::default();
        // A slow engine's floor alone doesn't stop it.
        second(&mut radius, 0.020);
        assert_eq!(radius.studs(), 4.0);
        radius.studs = 0.0;
        for _ in 0..8 {
            second(&mut radius, 0.001);
        }
        assert_eq!(radius.studs(), 32.0, "floor {}", radius.floor);
        second(&mut radius, 0.001);
        assert!((radius.studs() - 33.6).abs() < 1e-9);
        for _ in 0..200 {
            second(&mut radius, 0.001);
        }
        assert_eq!(radius.studs(), RADIUS_MAX);
    }

    #[test]
    fn a_costly_simulation_holds_then_shrinks_it() {
        let mut radius = Radius {
            studs: 100.0,
            floor: 0.0,
            ..Default::default()
        };
        // The golden's 5 ms busy wait in a binding: held.
        second(&mut radius, 0.005);
        assert_eq!(radius.studs(), 100.0);
        // Its 8 ms one: 30% less each second.
        second(&mut radius, 0.008);
        second(&mut radius, 0.008);
        assert!((radius.studs() - 49.0).abs() < 1e-9);
    }

    #[test]
    fn replays_count_against_the_second_they_ran_in() {
        let mut radius = Radius {
            studs: 100.0,
            floor: 0.0,
            ..Default::default()
        };
        radius.spend(0.6);
        second(&mut radius, 0.001);
        assert!((radius.studs() - 70.0).abs() < 1e-9);
    }
}
