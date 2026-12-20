//! Roblox's graphics quality levels, as one table of renderer knobs.
//!
//! `Enum.QualityLevel` is `Automatic` plus `Level01` to `Level21`, and Roblox
//! documents only what rises with it, "rendering distance, shading quality,
//! apparent geometry and texture resolution, limits on particles, fidelity of
//! trail effects, post-effect quality and more", never which level turns what
//! on. Entry point: [`QualityLevel::profile`], whose bands live in `table`;
//! `Automatic` is [`FrameRateManager`], in `auto`.

mod auto;
mod paced;
mod table;

use std::str::FromStr;

pub use auto::FrameRateManager;
pub(crate) use paced::Automatic;
pub(crate) use table::MAX_TEXTURE_SIZE;
pub use table::TUNED_BAND_ENDS;

/// A graphics quality setting: Roblox's own `Automatic`, or one of its 21
/// discrete levels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QualityLevel {
    Automatic,
    /// A level from [`QualityLevel::MIN`] to [`QualityLevel::MAX`]; anything
    /// outside that is clamped rather than refused, since the enum is public and
    /// nothing downstream can do better with an out-of-range level.
    Level(u8),
}

impl QualityLevel {
    pub const MIN: u8 = 1;
    pub const MAX: u8 = 21;

    /// The level a frame is actually drawn at, what a host showing the level on
    /// screen displays.
    ///
    /// `Automatic` answers [`QualityLevel::MAX`]: choosing a level from the
    /// measured frame rate needs a frame clock, which a screenshot has none of,
    /// and a fixture that rendered differently from one run to the next would be
    /// useless as a reference. A host with a clock drives [`FrameRateManager`]
    /// instead and sets the [`QualityLevel::Level`] it reports, so it never
    /// resolves `Automatic` at all.
    pub fn resolved(self) -> u8 {
        match self {
            QualityLevel::Automatic => QualityLevel::MAX,
            QualityLevel::Level(level) => level.clamp(QualityLevel::MIN, QualityLevel::MAX),
        }
    }

    pub(crate) fn profile(self) -> QualityProfile {
        self.profile_in(&TUNED_BAND_ENDS)
    }

    /// [`QualityLevel::profile`] with the first seven bands ending at `ends`
    /// instead of where they were tuned to.
    pub(crate) fn profile_in(self, ends: &[u8; 7]) -> QualityProfile {
        table::profile(self.resolved(), ends)
    }
}

/// Whether `ends` can bound the first seven bands: strictly ascending, each
/// inside `QualityLevel::MIN..QualityLevel::MAX` so the eighth band is never
/// empty and none starts below level 1.
pub fn valid_band_ends(ends: &[u8; 7]) -> bool {
    ends.iter()
        .all(|end| (QualityLevel::MIN..QualityLevel::MAX).contains(end))
        && ends.windows(2).all(|pair| pair[0] < pair[1])
}

impl Default for QualityLevel {
    /// The top level, not `Automatic`: every caller that has a frame clock says
    /// so explicitly, and the ones that do not (screenshots, fixtures) must not
    /// drift.
    fn default() -> Self {
        QualityLevel::Level(QualityLevel::MAX)
    }
}

impl FromStr for QualityLevel {
    type Err = String;

    /// `auto`/`automatic`, a bare `1` to `21`, or Roblox's own `Level07`
    /// spelling, case-insensitively, since the enum item is `Level07` while a
    /// command line is habitually lowercase.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let trimmed = text.trim();
        let lowercase = trimmed.to_ascii_lowercase();
        if lowercase == "auto" || lowercase == "automatic" {
            return Ok(QualityLevel::Automatic);
        }

        let level: u8 = lowercase
            .strip_prefix("level")
            .unwrap_or(&lowercase)
            .parse()
            .map_err(|_| format!("'{trimmed}' is not a quality level"))?;
        if !(QualityLevel::MIN..=QualityLevel::MAX).contains(&level) {
            return Err(format!(
                "quality level {level} is outside {}-{}",
                QualityLevel::MIN,
                QualityLevel::MAX
            ));
        }
        Ok(QualityLevel::Level(level))
    }
}

/// What one level costs the renderer, as the dials it already has.
///
/// Read straight by the renderer; every value in it comes from `table`, which is
/// the only place to retune.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct QualityProfile {
    /// False draws no shadow map at all and samples none, which is the single
    /// biggest visual step in the whole range.
    pub(crate) shadows: bool,
    /// Side of the sun's shadow map, in texels.
    pub(crate) shadow_map_size: u32,
    /// What the place's `ShadowSoftness` is worth here: 0 collapses the PCF
    /// kernel to a single tap, which is the hard-edged shadow of the lower
    /// levels, and 1 is the place's own penumbra.
    pub(crate) shadow_pcf_radius_scale: f32,
    /// How far from the eye the sun's shadow map still reaches, in studs. One
    /// map, no cascades, so this trades directly against its sharpness.
    pub(crate) shadow_distance: f32,
    /// False keeps the post chain but skips the bloom passes, and with them
    /// any Neon glow whatever `neon_glow` says.
    pub(crate) bloom: bool,
    /// False ignores the place's `SunRaysEffect` and `DepthOfFieldEffect`,
    /// the screen-space passes Roblox drops on its low levels along with
    /// bloom (its docs only say they "may render differently" there; they
    /// step with `bloom` here). `BlurEffect` stays: games use it for menus.
    pub(crate) screen_effects: bool,
    /// False ignores the place's `ColorCorrectionEffect`.
    pub(crate) color_correction: bool,
    /// How many of the place's `PointLight`s, `SpotLight`s and `SurfaceLight`s
    /// are uploaded at all; `usize::MAX` is every one of them.
    pub(crate) local_lights_max: usize,
    /// How many `SpotLight`/`SurfaceLight`s with `Shadows = true` get their own
    /// depth map, at most, one map per light, so this is also the shadow
    /// texture array's own layer count. `PointLight`s never cast one (see
    /// `renderer::shadow::local`), whatever this allows.
    pub(crate) local_shadow_lights_max: usize,
    /// Longest side any decal, `Texture`, sky panel or material pack is uploaded
    /// at, in texels; bigger images are uploaded from a lower mip level.
    pub(crate) texture_max_size: u32,
    /// Anisotropic sample count, 1 being plain trilinear filtering. What keeps a
    /// heavily tiled baseplate readable at a grazing angle.
    pub(crate) anisotropy: u16,
    /// False stops the environment terms sampling the sky probe: a `Reflectance`
    /// part or a metal falls back to one flat sky colour instead of a reflection.
    pub(crate) env_reflections: bool,
    /// The share of the environment's specular a surface's material shows, 0
    /// to 1 (see `table::env_specular`). `Reflectance` keeps its whole sky.
    pub(crate) env_specular: f32,
    /// How far geometry is still drawn at full strength, in studs; beyond it the
    /// last stretch fades into the sky. `f32::INFINITY` never fades.
    pub(crate) render_distance: f32,
    /// Always true in the table, and a knob anyway: Roblox never drops decals,
    /// but the pass they are drawn in is the obvious one to cut if it ever has
    /// to be.
    pub(crate) decals: bool,
    /// Always true in the table; `--no-particles` is the only thing that turns
    /// it off, by overriding the field after `QualityLevel::profile()` builds
    /// it (see `lib::run`), no level in Roblox's own table drops particles.
    pub(crate) particles: bool,
    /// Always true in the table; `--no-beams` is the only thing that turns it
    /// off, the same way `--no-particles` overrides `particles` above.
    pub(crate) beams: bool,
    /// Always true in the table; `--no-trails` is the only thing that turns
    /// it off, the same way `--no-beams` overrides `beams` above.
    pub(crate) trails: bool,
    /// Always true in the table; `--no-gui` is the only thing that turns it
    /// off, the same way `--no-trails` overrides `trails` above.
    pub(crate) gui: bool,
    /// Samples every scene pass is drawn at, 1 being no multisampling: what takes
    /// the stair-stepping off a part's silhouette.
    ///
    /// The one knob baked into the pipelines rather than into a uniform or a bind
    /// group, so crossing the level it changes at is the single expensive switch
    /// in the table, see `renderer::switch`. Clamped down where the adapter
    /// cannot multisample the HDR format (`renderer::post`).
    pub(crate) msaa_samples: u32,
    /// How far from the eye `Terrain.Decoration`'s grass still grows, in
    /// studs; 0 draws none. Blades thin out towards it rather than stop.
    pub(crate) grass_distance: f32,
    /// The share of the full blade count drawn near the eye, 0 to 1.
    pub(crate) grass_density: f32,
    /// Whether a `ForceField` glows where it cuts through other geometry.
    /// Roblox turns that part of the material's transparency "off for
    /// performance on quality level 15 and below" (a staff reply on the
    /// DevForum's "Visual inconsistency in ForceField material" report), so
    /// only the top band has it.
    pub(crate) force_field_intersections: bool,
    /// Whether terrain water ripples. False draws a calm, flat surface, and
    /// water alone no longer keeps the frame redrawing (see
    /// `Renderer::animating`).
    pub(crate) water_waves: bool,
    /// Whether terrain water reflects the scene around it (screen-space, see
    /// `renderer/water.wgsl`) rather than only the sky, which is itself the
    /// flat sky colour where `env_reflections` is off.
    pub(crate) water_reflections: bool,
    /// How much of Studio's Neon glow is drawn, which steps at levels of its
    /// own rather than with `bloom` (see `table::neon_glow`).
    pub(crate) neon_glow: NeonGlow,
    /// Whether a `Future` place gets Future's per-pixel local lights. Below
    /// that level Studio lights it from the voxel grid like `ShadowMap` (see
    /// `table::future_lights`).
    pub(crate) future_lights: bool,
    /// The lowest level alone, drawn as cheaply as this renderer can for a
    /// GPU that cannot hold the frame rate at any other: the scene at
    /// [`LOW_END_SCALE`] of the viewport's width and height, stretched to
    /// fill it, with the screen GUI drawn over it at full size; a
    /// sky-occlusion grid that edits no longer refill; no copy of the scene
    /// behind glass and water to refract; materials from one projection,
    /// without their normal map. See `table::LOW_END`.
    pub(crate) low_end: bool,
}

/// The share of the viewport's width and height the low-end level draws the
/// scene at: a quarter of the pixels to shade.
pub(crate) const LOW_END_SCALE: f32 = 0.5;

impl QualityProfile {
    /// The share of the viewport's width and height the scene is drawn at.
    pub(crate) fn render_scale(&self) -> f32 {
        if self.low_end {
            LOW_END_SCALE
        } else {
            1.0
        }
    }
}

/// Studio's three looks for an opaque Neon part's glow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NeonGlow {
    /// None at all, and none of it on the face either.
    Off,
    /// Fainter near the part, with more of the weaker channels in it.
    Reduced,
    Full,
}

impl std::fmt::Display for NeonGlow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            NeonGlow::Off => "none",
            NeonGlow::Reduced => "reduced",
            NeonGlow::Full => "full",
        })
    }
}

#[cfg(test)]
#[path = "quality/tests.rs"]
mod tests;
