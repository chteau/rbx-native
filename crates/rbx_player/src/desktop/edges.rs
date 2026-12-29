//! How far in from a screen's edges everything can be seen and touched.

use std::f32::consts::FRAC_1_SQRT_2;

/// The space to leave on the left, top, right and bottom, in pixels.
/// `cutout` is what the camera's hole or notch asks for on those sides,
/// `corners` how round the screen's corners are: top left, top right, bottom
/// right, bottom left.
pub(crate) fn clear(cutout: [f32; 4], corners: [f32; 4]) -> [f32; 4] {
    const LEFT: usize = 0;
    const TOP: usize = 1;
    const RIGHT: usize = 2;
    const BOTTOM: usize = 3;
    let sides = [(LEFT, TOP), (RIGHT, TOP), (RIGHT, BOTTOM), (LEFT, BOTTOM)];
    let mut out = cutout.map(|side| side.max(0.));
    for ((across, down), radius) in sides.into_iter().zip(corners) {
        // From the middle of the corner's circle to the corner of what is
        // left of the screen.
        let (x, y) = (radius - out[across], radius - out[down]);
        let seen = x <= 0. || y <= 0. || x.hypot(y) <= radius;
        if !seen {
            // As far in as the circle is where it's halfway around.
            let inside = radius * (1. - FRAC_1_SQRT_2);
            out[across] = out[across].max(inside);
            out[down] = out[down].max(inside);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_square_screen_is_all_there() {
        assert_eq!(clear([0.; 4], [0.; 4]), [0.; 4]);
        assert_eq!(clear([80., 0., 0., 0.], [0.; 4]), [80., 0., 0., 0.]);
    }

    #[test]
    fn what_is_left_ends_on_the_round_corners() {
        let out = clear([0.; 4], [100.; 4]);
        for side in out {
            assert!((side - 29.289).abs() < 0.01, "{side}");
        }
        let from_the_middle = (100. - out[0]).hypot(100. - out[1]);
        assert!((from_the_middle - 100.).abs() < 0.01);
    }

    #[test]
    fn a_wide_cutout_clears_the_corners_beside_it() {
        // The right side has no cutout, so its corners still count.
        let out = clear([120., 0., 0., 0.], [100.; 4]);
        assert_eq!(out[0], 120.);
        assert!(out[1] > 29. && out[2] > 29. && out[3] > 29.);
        let left_only = [100., 0., 0., 100.];
        assert_eq!(clear([120., 0., 0., 0.], left_only), [120., 0., 0., 0.]);
    }
}
