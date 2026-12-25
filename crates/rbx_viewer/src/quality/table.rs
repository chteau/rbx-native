//! The per-level bands, the only place to retune what a quality level does.
//!
//! This table is an approximation based on community observation, not official
//! documentation: Roblox publishes no per-level breakdown. The bands are
//! deliberately coarse and in one place to keep parameter changes coordinated.
//!
//! Terrain water follows the same rule. Roblox only says some water
//! properties need the highest Editor Quality Level to preview while editing
//! (`parts/terrain.md` in its creator docs); where the ripples (level 7 up)
//! and the scene reflections (level 10 up) start is this renderer's own
//! choice, putting both well clear of the lowest bands.

use super::{NeonGlow, QualityLevel, QualityProfile};

/// Bands, each paired with the highest level it covers, in ascending order.
///
/// Eight rows rather than twenty-one: every knob below changes at one of these
/// boundaries, and a row per level would only invite them to drift apart.
///
/// `grass_distance` and `grass_density` are this renderer's own guess:
/// Roblox publishes nothing on how its grass scales with the level, so the
/// two bottom bands (no shadows either, the cheapest tier) draw none and the
/// reach grows with the rest of the table from there.
const BANDS: [(u8, QualityProfile); 8] = [
    // 1-2: roughly Compatibility, no shadows, no post effects at all.
    (
        2,
        QualityProfile {
            shadows: false,
            shadow_map_size: 1024,
            shadow_pcf_radius_scale: HARD_SHADOW_EDGE,
            shadow_distance: NEAR_SHADOWS_STUDS,
            bloom: false,
            screen_effects: false,
            color_correction: false,
            // Roblox keeps local lights at every level, level 1 included (its
            // voxel grid costs the same whatever it holds), so this is only a
            // cap on the per-fragment loop, filled nearest the camera first.
            local_lights_max: 32,
            local_shadow_lights_max: 0,
            texture_max_size: 256,
            anisotropy: 1,
            env_reflections: false,
            render_distance: NEAR_RENDER_STUDS,
            decals: true,
            particles: true,
            beams: true,
            trails: true,
            gui: true,
            msaa_samples: 1,
            grass_distance: 0.0,
            grass_density: 0.0,
            force_field_intersections: false,
            water_waves: false,
            water_reflections: false,
            neon_glow: NeonGlow::Off,
            future_lights: false,
            low_end: false,
            lean: false,
            render_scale: 1.0,
            env_specular: 1.0,
        },
    ),
    // 3-4: the grade comes back.
    (
        4,
        QualityProfile {
            shadows: false,
            shadow_map_size: 1024,
            shadow_pcf_radius_scale: HARD_SHADOW_EDGE,
            shadow_distance: NEAR_SHADOWS_STUDS,
            bloom: false,
            screen_effects: false,
            color_correction: true,
            local_lights_max: 32,
            local_shadow_lights_max: 0,
            texture_max_size: 512,
            anisotropy: 1,
            env_reflections: false,
            render_distance: MID_RENDER_STUDS,
            decals: true,
            particles: true,
            beams: true,
            trails: true,
            gui: true,
            msaa_samples: 1,
            grass_distance: 0.0,
            grass_density: 0.0,
            force_field_intersections: false,
            water_waves: false,
            water_reflections: false,
            neon_glow: NeonGlow::Off,
            future_lights: false,
            low_end: false,
            lean: false,
            render_scale: 1.0,
            env_specular: 1.0,
        },
    ),
    // 5-6: shadows and Neon's glow appear, the level users notice.
    (
        6,
        QualityProfile {
            shadows: true,
            shadow_map_size: 1024,
            shadow_pcf_radius_scale: HARD_SHADOW_EDGE,
            shadow_distance: NEAR_SHADOWS_STUDS,
            bloom: true,
            screen_effects: true,
            color_correction: true,
            local_lights_max: 64,
            local_shadow_lights_max: 0,
            texture_max_size: 512,
            anisotropy: 4,
            env_reflections: false,
            render_distance: MID_RENDER_STUDS,
            decals: true,
            particles: true,
            beams: true,
            trails: true,
            gui: true,
            msaa_samples: 1,
            grass_distance: 60.0,
            grass_density: 0.4,
            force_field_intersections: false,
            water_waves: false,
            water_reflections: false,
            neon_glow: NeonGlow::Off,
            future_lights: false,
            low_end: false,
            lean: false,
            render_scale: 1.0,
            env_specular: 1.0,
        },
    ),
    (
        7,
        QualityProfile {
            shadows: true,
            shadow_map_size: 2048,
            shadow_pcf_radius_scale: PLACE_SHADOW_SOFTNESS,
            shadow_distance: NEAR_SHADOWS_STUDS,
            bloom: true,
            screen_effects: true,
            color_correction: true,
            local_lights_max: 256,
            local_shadow_lights_max: 4,
            texture_max_size: 1024,
            anisotropy: 4,
            env_reflections: false,
            render_distance: FAR_RENDER_STUDS,
            decals: true,
            particles: true,
            beams: true,
            trails: true,
            gui: true,
            msaa_samples: 1,
            grass_distance: 80.0,
            grass_density: 0.55,
            force_field_intersections: false,
            water_waves: true,
            water_reflections: false,
            neon_glow: NeonGlow::Off,
            future_lights: false,
            low_end: false,
            lean: false,
            render_scale: 1.0,
            env_specular: 1.0,
        },
    ),
    (
        8,
        QualityProfile {
            shadows: true,
            shadow_map_size: 2048,
            shadow_pcf_radius_scale: PLACE_SHADOW_SOFTNESS,
            shadow_distance: NEAR_SHADOWS_STUDS,
            bloom: true,
            screen_effects: true,
            color_correction: true,
            local_lights_max: 256,
            local_shadow_lights_max: 4,
            texture_max_size: 1024,
            anisotropy: 4,
            env_reflections: true,
            render_distance: FAR_RENDER_STUDS,
            decals: true,
            particles: true,
            beams: true,
            trails: true,
            gui: true,
            msaa_samples: 1,
            grass_distance: 100.0,
            grass_density: 0.7,
            force_field_intersections: false,
            water_waves: true,
            water_reflections: false,
            neon_glow: NeonGlow::Off,
            future_lights: false,
            low_end: false,
            lean: false,
            render_scale: 1.0,
            env_specular: 1.0,
        },
    ),
    (
        9,
        QualityProfile {
            shadows: true,
            shadow_map_size: 2048,
            shadow_pcf_radius_scale: PLACE_SHADOW_SOFTNESS,
            shadow_distance: MID_SHADOWS_STUDS,
            bloom: true,
            screen_effects: true,
            color_correction: true,
            local_lights_max: 256,
            local_shadow_lights_max: 4,
            texture_max_size: 1024,
            anisotropy: 4,
            env_reflections: true,
            render_distance: FAR_RENDER_STUDS,
            decals: true,
            particles: true,
            beams: true,
            trails: true,
            gui: true,
            msaa_samples: 1,
            grass_distance: 120.0,
            grass_density: 0.8,
            force_field_intersections: false,
            water_waves: true,
            water_reflections: false,
            neon_glow: NeonGlow::Off,
            future_lights: false,
            low_end: false,
            lean: false,
            render_scale: 1.0,
            env_specular: 1.0,
        },
    ),
    // 10-15: nothing is capped any more; only the distances still grow.
    (
        15,
        QualityProfile {
            shadows: true,
            shadow_map_size: 4096,
            shadow_pcf_radius_scale: PLACE_SHADOW_SOFTNESS,
            shadow_distance: MID_SHADOWS_STUDS,
            bloom: true,
            screen_effects: true,
            color_correction: true,
            local_lights_max: usize::MAX,
            local_shadow_lights_max: 8,
            texture_max_size: 1024,
            anisotropy: 16,
            env_reflections: true,
            render_distance: DISTANT_RENDER_STUDS,
            decals: true,
            particles: true,
            beams: true,
            trails: true,
            gui: true,
            msaa_samples: 1,
            grass_distance: 160.0,
            grass_density: 1.0,
            force_field_intersections: false,
            water_waves: true,
            water_reflections: true,
            neon_glow: NeonGlow::Off,
            future_lights: false,
            low_end: false,
            lean: false,
            render_scale: 1.0,
            env_specular: 1.0,
        },
    ),
    // 16-21: the levels a desktop client actually runs at, and where
    // `FAR_SHADOWS_STUDS` (see its own doc comment) lands, so the map
    // doubles again here too, for the same reason `7-8` doubles it over
    // `5-6`: leaving the resolution flat while the reach doubles would make
    // `Q21` no sharper than `Q9`'s already-coarser-than-`Q7-8` map.
    (
        QualityLevel::MAX,
        QualityProfile {
            shadows: true,
            shadow_map_size: 8192,
            shadow_pcf_radius_scale: PLACE_SHADOW_SOFTNESS,
            shadow_distance: FAR_SHADOWS_STUDS,
            bloom: true,
            screen_effects: true,
            color_correction: true,
            local_lights_max: usize::MAX,
            local_shadow_lights_max: 16,
            texture_max_size: 1024,
            anisotropy: 16,
            env_reflections: true,
            render_distance: f32::INFINITY,
            decals: true,
            particles: true,
            beams: true,
            trails: true,
            gui: true,
            msaa_samples: 4,
            grass_distance: 220.0,
            grass_density: 1.0,
            force_field_intersections: true,
            water_waves: true,
            water_reflections: true,
            neon_glow: NeonGlow::Off,
            future_lights: false,
            low_end: false,
            lean: false,
            render_scale: 1.0,
            env_specular: 1.0,
        },
    ),
];

/// The highest `texture_max_size` any band above asks for.
///
/// `renderer::texture` uploads every image capped to this, since a level's own
/// cap (`QualityProfile::texture_max_size`) only ever moves the *view* down the
/// mip chain (see `texture::skipped`), uploading a texel no band can ever view
/// would just be VRAM nothing reads. Bump this if a band above ever needs more.
pub(crate) const MAX_TEXTURE_SIZE: u32 = 1024;

/// View distances, in studs: past one, whole parts are culled (see
/// `MainCull`), as Roblox drops them. The top band culls nothing.
pub(super) const NEAR_RENDER_STUDS: f32 = 500.0;
pub(super) const MID_RENDER_STUDS: f32 = 1000.0;
pub(super) const FAR_RENDER_STUDS: f32 = 2000.0;
pub(super) const DISTANT_RENDER_STUDS: f32 = 5000.0;

/// A single PCF tap: the hard shadow edge the lower levels show, whatever the
/// place's own `ShadowSoftness` asks for.
pub(super) const HARD_SHADOW_EDGE: f32 = 0.0;
/// The place's own `ShadowSoftness`, unscaled.
pub(super) const PLACE_SHADOW_SOFTNESS: f32 = 1.0;

/// Shadow reach at the level they first appear at. Half of [`MID_SHADOWS_STUDS`]
/// buys twice the texel density out of the same map, which is the only lever a
/// cascade-free shadow map has.
pub(super) const NEAR_SHADOWS_STUDS: f32 = 150.0;
/// What this renderer used before the table existed: 300 studs still reaches
/// the far end of typical test scenes' shadow maps.
pub(super) const MID_SHADOWS_STUDS: f32 = 300.0;
/// Twice that again. A single non-cascaded shadow map (see `renderer::shadow`)
/// has exactly one lever to trade against reach: its own resolution, the map
/// covers the camera frustum out to this distance no matter how far that is,
/// so doubling the distance alone would halve the texel density every surface
/// in view actually gets, however square the map's own texels are. (The
/// "studs per texel" figure itself isn't `2 * distance / shadow_map_size`
/// either: the frustum sphere `fit()` sizes the map to is wider than it is
/// tall at anything but a 1:1 aspect ratio and a square FOV, so the real
/// figure depends on both.) The top band's `shadow_map_size` is doubled
/// alongside this distance for exactly that reason, see its own comment.
pub(super) const FAR_SHADOWS_STUDS: f32 = 600.0;

/// Where the first seven bands end as tuned; the eighth always runs to
/// `QualityLevel::MAX`, so only these are a setting.
pub const TUNED_BAND_ENDS: [u8; 7] = [2, 4, 6, 7, 8, 9, 15];

/// The band `level` falls in when the first seven bands end at `ends`. Levels
/// past the last of them get the top band, which is what makes the table total
/// without a catch-all row.
pub(super) fn profile(level: u8, ends: &[u8; 7]) -> QualityProfile {
    let band = BANDS[ends.iter().position(|end| level <= *end).unwrap_or(7)].1;
    let low_end = level <= LOW_END;
    // The lean shaders sample no shadow map: a band that asks for one, moved
    // down here by the user's own band ends, keeps the full ones.
    let lean = level <= LEAN && !band.shadows;
    QualityProfile {
        neon_glow: neon_glow(level),
        future_lights: level >= FUTURE_LIGHTS_FROM,
        env_reflections: level >= ENV_SPECULAR_FROM,
        env_specular: env_specular(level),
        low_end,
        lean,
        render_scale: render_scale(level),
        local_lights_max: match low_end {
            true => band.local_lights_max.min(LOW_END_LIGHTS),
            false => band.local_lights_max,
        },
        ..band
    }
}

/// Whether two levels cost the GPU the same, as far as the frame rate can
/// tell: the same profile once the environment's specular share, a uniform
/// that ramps level by level inside a band for free, is set aside.
pub(super) fn same_cost(a: u8, b: u8) -> bool {
    let costed = |level| QualityProfile {
        env_specular: 0.0,
        ..profile(level, &TUNED_BAND_ENDS)
    };
    costed(a) == costed(b)
}

/// The level that is `QualityProfile::low_end`. Roblox documents nothing of
/// what its level 1 drops; these cuts are this renderer's own, for a GPU
/// that misses the frame rate even at level 2.
pub(super) const LOW_END: u8 = 1;
/// The last level drawn with the lean shaders (see `renderer::lean`), and
/// where the picture is still drawn below the viewport's size: three quarters
/// of its width and height at level 2, between level 1's half and the whole
/// from level 3. Fill is what an old GPU has least of, and one jump from a
/// quarter of the pixels to all of them left nothing for a machine that can
/// draw half.
pub(crate) const LEAN: u8 = 3;
const LOW_SCALES: [f32; 2] = [0.5, 0.75];

/// The share of the viewport's width and height `level` draws the scene at.
pub(super) fn render_scale(level: u8) -> f32 {
    LOW_SCALES
        .get(usize::from(level.max(1)) - 1)
        .copied()
        .unwrap_or(1.0)
}

/// The local lights the low-end level still uploads, nearest the camera
/// first: each is a term in every lit fragment's loop.
const LOW_END_LIGHTS: usize = 8;

/// How much of the environment's specular each level draws on a surface,
/// from level 6, the first with any: none at all up to 5, then a ramp to
/// the full reflection at 16. Measured in Studio 0.748 (Future, sky
/// reflected in black and grey SmoothPlastic walls, `EditQualityLevel`
/// stepped 1 to 21, the same at every level after a long settle and stepping
/// down as up), as the reflection's share of level 21's in linear light.
/// A part's `Reflectance` is not in it: Studio's reads the same at level 4
/// as at 21. Like the glow, this goes by the level and not the band, and so
/// does where the probe starts being sampled (`env_reflections`); what the
/// bands carry for either is never read.
pub(super) const ENV_SPECULAR_FROM: u8 = 6;
const ENV_SPECULAR: [f32; 10] = [0.29, 0.63, 0.77, 0.82, 0.87, 0.92, 0.94, 0.94, 0.97, 0.97];

fn env_specular(level: u8) -> f32 {
    match level.checked_sub(ENV_SPECULAR_FROM) {
        None => 0.0,
        Some(step) => ENV_SPECULAR.get(usize::from(step)).copied().unwrap_or(1.0),
    }
}

/// The first levels Neon glows at, reduced and then in full. Measured in
/// Studio 0.748 (Future, `EditQualityLevel` stepped 1 to 21 over the same
/// Neon parts): no glow at all up to 5, a fainter, softer one from 6 to 11,
/// the full one from 12. Both steps fall inside bands, so they go by the
/// level itself and stay put whatever the band ends are set to; the
/// `neon_glow` the bands carry is never read.
pub(super) const NEON_GLOW_REDUCED_FROM: u8 = 6;
pub(super) const NEON_GLOW_FULL_FROM: u8 = 12;

/// The first level a `Future` place's local lights are Future's own. Measured
/// in Studio 0.751 (a white box beside a PointLight in a closed room,
/// `EditQualityLevel` stepped 1 to 21): up to 12 its faces turned away from
/// the lamp are lit from the voxel grid, exactly as under `ShadowMap`; from 13
/// they go dark and the box casts the lamp's shadow. Goes by the level, like
/// the glow; what the bands carry is never read.
pub(super) const FUTURE_LIGHTS_FROM: u8 = 13;

fn neon_glow(level: u8) -> NeonGlow {
    if level >= NEON_GLOW_FULL_FROM {
        NeonGlow::Full
    } else if level >= NEON_GLOW_REDUCED_FROM {
        NeonGlow::Reduced
    } else {
        NeonGlow::Off
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tuned_band_ends_are_the_first_seven_table_ends() {
        let table: Vec<u8> = BANDS[..7].iter().map(|(upto, _)| *upto).collect();
        assert_eq!(table, TUNED_BAND_ENDS);
    }
}
