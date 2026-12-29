//! The lighting uniform: [`crate::lighting::Lighting`] plus the moving camera,
//! packed the way `lighting.wgsl` reads it.

mod lean;
mod local;

pub(super) use local::{
    buffer as local_lights_buffer, nearest, reaching, write as local_lights_write,
};

use bytemuck::{Pod, Zeroable};
use glam::Vec3;

use super::envmap::Probe;
use super::shadow::{Fit, Lamp};
use crate::lighting::{Calibration, Clouds, Fog, Lighting};
use crate::quality::QualityProfile;

/// How much of the sky's own irradiance `EnvironmentDiffuseScale = 1` is worth.
///
/// Calibrated against real Studio renders: the integral unscaled lands grey
/// surfaces on blue-grey values matching the sky's daylight irradiance.
/// Below 1 turns shadows back to neutral grey, which signals this term is wrong.
const ENV_DIFFUSE_WEIGHT: f32 = 1.0;

/// PCF kernel radius, in shadow-map texels, at `ShadowSoftness = 1`.
///
/// Fitted on the `shadows_hard`, `shadows_half` and `shadows_soft` fidelity
/// scenes: the real client's penumbra at 1 is under a stud wide on the slab's
/// shadow, and a wider kernel showed its taps as ghost copies of the shadow
/// and striped the floor where the taps reached past the receiver's slope.
const SOFTNESS_TEXELS: f32 = 2.0;

/// The narrowest kernel a soft shadow (`ShadowSoftness` above 0) gets, in
/// texels, at every quality level. Below it the map's texels show as stairs
/// along the edge; the real client at its lower levels blurs them instead
/// (the Local Run side-by-sides: a rig's shadow on the baseplate has a
/// penumbra about a stud wide where ours stepped in half-stud blocks).
const SOFT_MIN_TEXELS: f32 = 2.0;

/// Constant slice off the receiver's own depth, in studs, on top of the
/// caster-side slope bias. Small enough that no shadow visibly leaves the foot
/// of what casts it, large enough to swallow the last of the depth rounding.
const DEPTH_BIAS_STUDS: f32 = 0.12;

/// The PCF radius in texels for `softness` at a level worth `scale` of it:
/// 0 stays the single tap of a hard edge, anything softer at least
/// [`SOFT_MIN_TEXELS`].
fn kernel_radius(softness: f32, scale: f32) -> f32 {
    let softness = softness.clamp(0.0, 1.0);
    if softness <= 0.0 {
        return 0.0;
    }
    (softness * SOFTNESS_TEXELS * scale).max(SOFT_MIN_TEXELS)
}

/// The `vec4`s of `LightingUniform`, in the order it declares them. All-`vec4` on
/// purpose: a uniform buffer pads every `vec3` up to 16 bytes anyway, so
/// spelling the padding out is what keeps the two declarations impossible to
/// drift apart.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(super) struct LightingRaw {
    sun_direction: [f32; 4],
    sun_color: [f32; 4],
    fill_color: [f32; 4],
    ambient: [f32; 4],
    fog_color: [f32; 4],
    fog_range: [f32; 4],
    atmosphere_color: [f32; 4],
    atmosphere_decay: [f32; 4],
    camera: [f32; 4],
    tuning: [f32; 4],
    /// xyz: what the sky and the light it bounces are multiplied by at this
    /// time of day. w: how much of the star field shows.
    sky_tint: [f32; 4],
    /// The two `Atmosphere` dials that are neither colour nor density.
    atmosphere_extra: [f32; 4],
    /// Sky irradiance at the six cardinal normals, in cube map layer order.
    sky_irradiance: [[f32; 4]; 6],
    /// World to shadow-map clip space, for whichever lamp is above the horizon.
    light_view_projection: [[f32; 4]; 4],
    shadow_params: [f32; 4],
    shadow_lamp: [f32; 4],
    /// x: how many entries of the local light buffer the shader has to loop
    /// over. The buffer itself is never empty (see [`local`]), so the count is
    /// the only thing that tells an unlit scene apart from a lit one.
    locals: [f32; 4],
    /// The quality knobs the shading itself reads. x: 1 at the lean levels,
    /// one projection a material and no normal map. y: 1 where the environment terms sample the probe, 0 where they fall back
    /// to one flat sky colour. z: 1 where terrain water ripples, w: 1 where it
    /// reflects the scene (see `water.wgsl`).
    quality: [f32; 4],
    /// `Clouds.Color`, as written and not linear; w is unused.
    clouds_color: [f32; 4],
    /// x: `Clouds.Cover`, 0 drawing nothing, which is also what no enabled
    /// `Clouds` instance collapses to (see `crate::lighting::clouds`).
    /// y: `Clouds.Density`.
    clouds_extra: [f32; 4],
    /// The user's renderer calibration (see [`Calibration`]). x: atmosphere
    /// density scale, y: Plastic's specular strength. The sun's own base is
    /// already in `sun_color` and `fill_color`.
    calibration: [f32; 4],
    /// x: the quality level's share of the environment's specular on a
    /// surface (`QualityProfile::env_specular`). yzw unused.
    env_specular: [f32; 4],
    /// `Lighting.Ambient`, what a closed-in surface gets instead of `ambient`.
    indoor_ambient: [f32; 4],
    /// The sky grid (see `renderer::skylight`): its corner with w 1 while it
    /// is in use, 0 where every surface counts as open to the sky; then one
    /// over its extent.
    sky_grid: [[f32; 4]; 2],
    /// What is the same for a whole frame, for the lean levels' shaders.
    lean: lean::LeanRaw,
}

/// `frame.wgsl`'s: the light a white part nothing darkens gives the frame.
pub(super) const FRAME_WHITE: f32 = 0.72;

/// The light on what faces no way in particular, a `Beam`, a `Trail` or a
/// particle, as the square of what it writes to the frame (see `frame.wgsl`):
/// the ambient, the sky's from all round, and nearly the whole lamp whatever its
/// direction. No shadow or roof takes any of it. Filmed on the real client under
/// eighteen lightings.
pub(super) fn all_round(lighting: &Lighting, probe: &Probe, calibration: &Calibration) -> Vec3 {
    const LAMP: f32 = 0.93;
    let sky = probe
        .irradiance
        .iter()
        .map(|face| Vec3::from_slice(face))
        .sum::<Vec3>()
        / 6.0;
    let lamps = (lighting.sun_color + lighting.fill_color) * calibration.lamp_scale();
    let sky = sky * lighting.sky_tint * lighting.environment_diffuse * ENV_DIFFUSE_WEIGHT;
    (lighting.ambient + lamps * LAMP + sky) * lighting.exposure / FRAME_WHITE
}

impl LightingRaw {
    pub(super) const SIZE: wgpu::BufferAddress = std::mem::size_of::<Self>() as _;

    pub(super) fn new(
        lighting: &Lighting,
        camera: Vec3,
        probe: &Probe,
        shadow: (Lamp, &Fit),
        lights: usize,
        quality: &QualityProfile,
        calibration: &Calibration,
    ) -> Self {
        let (fog_color, fog_range, atmosphere_color, atmosphere_decay) = fog(&lighting.fog);
        let (clouds_color, clouds_extra) = clouds(lighting.clouds);
        let (lamp, fit) = shadow;
        let (glare, haze) = match lighting.fog {
            Fog::Atmosphere { glare, haze, .. } => (glare, haze),
            Fog::Linear { .. } | Fog::Water { .. } => (0.0, 0.0),
        };

        LightingRaw {
            sun_direction: vec4(lighting.sun_direction, 0.0),
            sun_color: vec4(lighting.sun_color * calibration.lamp_scale(), 0.0),
            fill_color: vec4(lighting.fill_color * calibration.lamp_scale(), 0.0),
            ambient: vec4(lighting.ambient, 0.0),
            fog_color,
            fog_range,
            atmosphere_color,
            atmosphere_decay,
            camera: vec4(camera, 0.0),
            tuning: [
                lighting.exposure,
                lighting.environment_specular,
                lighting.environment_diffuse * ENV_DIFFUSE_WEIGHT,
                probe.top_mip,
            ],
            sky_tint: vec4(lighting.sky_tint, lighting.star_fade),
            atmosphere_extra: [glare, haze, 0.0, 0.0],
            sky_irradiance: probe.irradiance,
            light_view_projection: fit.view_projection.to_cols_array_2d(),
            shadow_params: [
                kernel_radius(lighting.shadow_softness, quality.shadow_pcf_radius_scale),
                fit.texel_uv,
                fit.texel_studs,
                DEPTH_BIAS_STUDS / fit.depth_studs.max(1.0),
            ],
            shadow_lamp: [lamp.marker(), 0.0, 0.0, 0.0],
            locals: [
                lights as f32,
                f32::from(u8::from(lighting.voxel_locals)),
                0.0,
                0.0,
            ],
            quality: [
                f32::from(u8::from(quality.lean)),
                f32::from(u8::from(quality.env_reflections)),
                f32::from(u8::from(quality.water_waves)),
                f32::from(u8::from(quality.water_reflections)),
            ],
            clouds_color: vec4(clouds_color, 0.0),
            clouds_extra,
            calibration: [
                calibration.atmosphere_density_scale,
                calibration.plastic_spec_strength,
                0.0,
                0.0,
            ],
            env_specular: [quality.env_specular, 0.0, 0.0, 0.0],
            indoor_ambient: vec4(lighting.indoor_ambient, 0.0),
            sky_grid: [[0.0; 4]; 2],
            lean: lean::LeanRaw::zeroed(),
        }
        .with_lean(lighting)
    }

    /// The same uniform, reading the sky grid `SkyGrid::update` placed.
    pub(super) fn with_sky_grid(self, sky_grid: [[f32; 4]; 2]) -> Self {
        LightingRaw { sky_grid, ..self }
    }
}

/// Both fog flavours share the same four slots; the marker in `fog_color.w`
/// picks which of them the shader reads.
fn fog(fog: &Fog) -> ([f32; 4], [f32; 4], [f32; 4], [f32; 4]) {
    match *fog {
        Fog::Linear { color, start, end } => {
            (vec4(color, 0.0), [start, end, 0.0, 0.0], [0.0; 4], [0.0; 4])
        }
        // The classic layout, `fog_range.w` marking the gamma-space blend.
        Fog::Water { color, start, end } => {
            (vec4(color, 0.0), [start, end, 0.0, 1.0], [0.0; 4], [0.0; 4])
        }
        Fog::Atmosphere {
            color,
            decay,
            density,
            start,
            ..
        } => (
            [0.0, 0.0, 0.0, 1.0],
            [start, 0.0, density, 0.0],
            vec4(color, 0.0),
            vec4(glare_falloff(decay), 0.0),
        ),
    }
}

/// How fast `Glare` falls off round the sun for a (linear) `Decay`, as the
/// power of `(1 + cos) / 2` it follows: fitted in Studio 0.751 to nine greys
/// at every angle to the sun.
fn glare_falloff(decay: Vec3) -> Vec3 {
    let falloff = |channel: f32| {
        let encoded = crate::scene::linear_to_srgb(channel.clamp(0.0, 1.0));
        0.633 * (50.0_f32.powf(1.0 - encoded) - 1.0)
    };
    Vec3::new(falloff(decay.x), falloff(decay.y), falloff(decay.z))
}

fn vec4(value: Vec3, w: f32) -> [f32; 4] {
    [value.x, value.y, value.z, w]
}

/// No enabled `Clouds` layer packs to `Cover = 0`, which the sky shader already
/// has to treat as "draw nothing" for the property itself, so there is no
/// separate presence marker here, unlike `fog_color.w` above.
fn clouds(clouds: Option<Clouds>) -> (Vec3, [f32; 4]) {
    let Some(clouds) = clouds else {
        return (Vec3::ZERO, [0.0; 4]);
    };
    (clouds.color, [clouds.cover, clouds.density, 0.0, 0.0])
}

#[cfg(test)]
#[path = "lighting/tests.rs"]
mod tests;
