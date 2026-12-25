//! The part of the lighting that is the same for every fragment of a frame,
//! worked out here for the shaders of the lowest quality levels
//! (`lean/shade.wgsl`), which would otherwise spend half their time on it.
//!
//! Each is the shader function named beside it with the frame's own values
//! put in, so the picture keeps its colours across the switch.

use bytemuck::{Pod, Zeroable};
use glam::{Vec3, Vec4, Vec4Swizzles};

use super::{vec4, LightingRaw};
use crate::lighting::Lighting;

/// lighting.wgsl's, as are the ones below it atmosphere.wgsl's.
const SKY_UP_GAIN: f32 = 1.4;
const DENSITY_POWER: f32 = 4.25;
const DENSITY_FADE: f32 = 84.6;
const FADE_TINT: Vec3 = Vec3::new(0.9, 1.0, 1.0);
const HAZE_THIN: f32 = 0.016;
const HAZE_DENSE: f32 = 1.42;
const HAZE_LEAST: f32 = 0.1;
const GLARE_STRENGTH: f32 = 0.88;

/// The tail of `LightingUniform`, in the order it declares it.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(super) struct LeanRaw {
    /// Unit vectors at the sun and at the fill lamp.
    sun: [f32; 4],
    fill: [f32; 4],
    /// `sky_ambient` at the six cardinal normals.
    sky: [[f32; 4]; 6],
    /// `env_sample` with no probe to sample.
    env: [f32; 4],
    /// `distance_color` across the view from the sun, and how far out the
    /// fog begins.
    far: [f32; 4],
    /// What `distance_color` gains looking straight at the sun.
    far_sun: [f32; 4],
    /// `transmittance`'s exponent a stud, and in w what classic fog adds a
    /// stud.
    fade: [f32; 4],
}

impl LightingRaw {
    pub(super) fn with_lean(self, lighting: &Lighting) -> Self {
        let sun = lighting.sun_direction.normalize_or(Vec3::Y);
        let tint = Vec4::from(self.sky_tint).xyz();
        let flat = self
            .sky_irradiance
            .iter()
            .map(|face| Vec4::from(*face).xyz())
            .sum::<Vec3>()
            / 6.0;
        let high = ((sun.y - 0.05) / 0.2).clamp(0.0, 1.0);
        let up = 1.0 + (SKY_UP_GAIN - 1.0) * high;
        let mut sky = self.sky_irradiance;
        for (face, value) in sky.iter_mut().enumerate() {
            let gain = if face == 2 { up } else { 1.0 };
            *value = vec4(
                Vec4::from(*value).xyz() * tint * (self.tuning[2] * gain),
                0.0,
            );
        }

        let atmosphere = self.fog_color[3] > 0.5;
        let [start, end, density, _] = self.fog_range;
        let (far, far_sun) = if atmosphere {
            self.haze(flat, tint)
        } else {
            (Vec3::ZERO, Vec3::ZERO)
        };
        let span = (end - start).max(1.0);
        let begins = if atmosphere { start } else { end - span };
        let rate = -density.powf(DENSITY_POWER) * DENSITY_FADE * self.calibration[0];

        LightingRaw {
            lean: LeanRaw {
                sun: vec4(sun, 0.0),
                fill: vec4(lighting.fill_direction(), 0.0),
                sky,
                env: vec4(flat * tint, 0.0),
                far: vec4(far, begins),
                far_sun: vec4(far_sun, 0.0),
                fade: vec4(FADE_TINT * rate, 1.0 / span),
            },
            ..self
        }
    }

    /// `distance_color`, split into what it is at right angles to the sun
    /// and what each unit of facing it adds.
    fn haze(&self, sky: Vec3, tint: Vec3) -> (Vec3, Vec3) {
        let [glare, haze, ..] = self.atmosphere_extra;
        if haze <= 0.0 {
            return (sky * tint, Vec3::ZERO);
        }
        let falloff = Vec4::from(self.atmosphere_decay).xyz();
        let bare = 0.5 * sky_transmittance(haze, 0.14);
        let glow = Vec3::splat(glare * GLARE_STRENGTH) / (falloff + 1.0);
        let lit = Vec4::from(self.atmosphere_color).xyz() * sky + glow;
        (
            lit.lerp(sky, bare) * tint,
            glow * falloff / (falloff + 2.0) * (1.0 - bare) * tint,
        )
    }
}

fn sky_transmittance(haze: f32, up: f32) -> f32 {
    let power = (0.65 + 0.53 * haze).min(2.0);
    let depth =
        HAZE_THIN * (haze / HAZE_LEAST).clamp(0.0, 1.0) + HAZE_DENSE * (haze - 2.0).clamp(0.0, 1.0);
    (-depth / up.max(1.0e-3).powf(power)).exp()
}

#[cfg(test)]
mod tests {
    use super::*;

    // The same numbers live in the shaders the higher levels run: one
    // retuned alone would make the picture jump when the level changes.
    #[test]
    fn the_constants_are_the_shaders_own() {
        let shaders = concat!(
            include_str!("../lighting.wgsl"),
            include_str!("../atmosphere.wgsl")
        );
        for (name, value) in [
            ("SKY_UP_GAIN", SKY_UP_GAIN),
            ("DENSITY_POWER", DENSITY_POWER),
            ("DENSITY_FADE", DENSITY_FADE),
            ("HAZE_THIN", HAZE_THIN),
            ("HAZE_DENSE", HAZE_DENSE),
            ("HAZE_LEAST", HAZE_LEAST),
            ("GLARE_STRENGTH", GLARE_STRENGTH),
        ] {
            let declared = format!("const {name}: f32 = {value:?};");
            assert!(shaders.contains(&declared), "{declared}");
        }
        assert!(shaders.contains("FADE_TINT: vec3<f32> = vec3<f32>(0.9, 1.0, 1.0);"));
    }

    fn raw(fog_color: [f32; 4], fog_range: [f32; 4]) -> LightingRaw {
        LightingRaw {
            sky_irradiance: [[0.6, 0.6, 0.6, 0.0]; 6],
            sky_tint: [0.5, 1.0, 1.0, 0.0],
            tuning: [1.0, 1.0, 2.0, 0.0],
            calibration: [0.0013, 0.28, 0.0, 0.0],
            fog_color,
            fog_range,
            ..LightingRaw::zeroed()
        }
    }

    #[test]
    fn the_sky_is_tinted_and_lifted_from_above_by_day() {
        let day = Lighting {
            sun_direction: Vec3::Y,
            ..Lighting::default()
        };
        let lean = raw([0.0; 4], [0.0; 4]).with_lean(&day).lean;
        assert!((lean.sky[2][1] - 0.6 * 2.0 * SKY_UP_GAIN).abs() < 1e-5);
        assert!((lean.sky[3][1] - 0.6 * 2.0).abs() < 1e-5);
        assert!((lean.env[0] - 0.3).abs() < 1e-5);
        assert_eq!(lean.sun, [0.0, 1.0, 0.0, 0.0]);
    }

    #[test]
    fn classic_fog_runs_from_its_start_to_its_end() {
        let fogged = |start, end| {
            raw([0.1, 0.1, 0.1, 0.0], [start, end, 0.0, 0.0])
                .with_lean(&Lighting::default())
                .lean
        };
        let fog = fogged(100.0, 300.0);
        assert_eq!((fog.far[3], fog.fade[3]), (100.0, 1.0 / 200.0));
        // An end short of its start is a wall at the end, a stud deep.
        let wall = fogged(300.0, 100.0);
        assert_eq!((wall.far[3], wall.fade[3]), (99.0, 1.0));
    }

    #[test]
    fn an_atmosphere_without_haze_fades_to_the_bare_sky() {
        let lean = raw([0.0, 0.0, 0.0, 1.0], [20.0, 0.0, 0.3, 0.0])
            .with_lean(&Lighting::default())
            .lean;
        assert!((lean.far[1] - 0.6).abs() < 1e-5);
        assert_eq!(lean.far[3], 20.0);
        assert_eq!(lean.far_sun, [0.0; 4]);
        assert!(lean.fade[1] < 0.0 && lean.fade[0] > lean.fade[1]);
    }
}
