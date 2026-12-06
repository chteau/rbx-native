//! The eye under terrain water: Roblox swaps the place's fog for a linear
//! one in `WaterColor`, which reaches further the clearer the water is.
//!
//! Fitted to the real client's frames (the `underwater_*` fidelity scenes at
//! `WaterTransparency` 0, 0.1, 0.3, 0.45, 0.6 and 1, WaterWaveSize 0): every
//! surface, the water's own from below included, fades from
//! `UNDERWATER_START` × `WaterTransparency` studs to `UNDERWATER_END` ×
//! `WaterTransparency`, straight in distance once colours are compared
//! gamma-encoded (in linear light the same fade bends), and at transparency
//! 0 the whole frame is `WaterColor`. Roblox publishes none of this.

use glam::Vec3;

use crate::lighting::Fog;
use crate::scene::terrain::Water;

const UNDERWATER_START: f32 = 250.0;
const UNDERWATER_END: f32 = 2000.0;

/// The fog that stands in for the place's own while the eye is in `water`.
pub(super) fn fog(water: &Water) -> Fog {
    Fog::Water {
        color: Vec3::from(water.color),
        start: UNDERWATER_START * water.transparency,
        end: UNDERWATER_END * water.transparency,
    }
}

impl super::Renderer {
    /// The water the eye is in this frame, `None` above it.
    pub(crate) fn set_underwater(&mut self, water: Option<Water>) {
        self.underwater = water;
    }

    pub(crate) fn eye_position(&self, from: crate::camera::Viewpoint) -> Vec3 {
        self.camera.eye_position(from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn water(transparency: f32) -> Water {
        Water {
            color: [0.0037, 0.0887, 0.107],
            transparency,
            reflectance: 1.0,
            wave_size: 0.15,
            wave_speed: 10.0,
        }
    }

    #[test]
    fn clearer_water_lets_the_eye_see_further_and_none_sees_nothing() {
        let Fog::Water { color, start, end } = fog(&water(0.3)) else {
            panic!("water fog");
        };
        assert_eq!(color, Vec3::new(0.0037, 0.0887, 0.107));
        assert!((start - 75.0).abs() < 0.1 && (end - 600.0).abs() < 0.1);
        let Fog::Water { start, end, .. } = fog(&water(0.0)) else {
            panic!("water fog");
        };
        assert_eq!((start, end), (0.0, 0.0));
    }
}
