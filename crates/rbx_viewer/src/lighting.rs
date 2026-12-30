//! Roblox's `Lighting` service reduced to what the shaders need: two lamp
//! colours, an ambient term, the sun's direction and whatever fades the
//! distance (classic fog, or an `Atmosphere` child if the place has one).
//!
//! Entry point: [`Lighting::from_dom`]. Everything here is CPU-side; the GPU
//! packing lives in `renderer::lighting`.

mod clouds;
mod effects;
mod local;
mod sky;
pub(crate) mod skylight;
pub mod sun;

pub(crate) use clouds::Clouds;
pub(crate) use effects::{Effects, Tonemap};
pub use local::light_guides;
#[cfg(test)]
pub(crate) use local::WHOLE_READS as WHOLE_LIGHT_READS;
pub(crate) use local::{holds_lights, local_lights_and_holders, local_lights_on, LocalLight};
use sun::sun_direction;

use glam::Vec3;
use rbx_dom::{Variant, WeakDom};
use rbx_reflection::ReflectionDatabase;

use crate::scene::{descendants, srgb_to_linear};

const LIGHTING_CLASS: &str = "Lighting";
const ATMOSPHERE_CLASS: &str = "Atmosphere";

// Defaults are the values Studio writes into a fresh baseplate, so a place that
// omits one lands where Studio would have put it rather than at zero.
const DEFAULT_AMBIENT: f32 = 70.0 / 255.0;
const DEFAULT_BRIGHTNESS: f32 = 3.0;
const DEFAULT_CLOCK_HOURS: f32 = 14.5;
const DEFAULT_FOG_GREY: f32 = 192.0 / 255.0;
const DEFAULT_FOG_END: f32 = 100_000.0;
const DEFAULT_ENVIRONMENT_SCALE: f32 = 1.0;
// `Lighting.ShadowSoftness` as Studio writes it into a fresh place; `GlobalShadows`
// is on by default there too, and a place that predates the property still gets
// shadows under `Technology = ShadowMap`.
const DEFAULT_SHADOW_SOFTNESS: f32 = 0.2;

/// The reference a [`Calibration::sun_base`] is a ratio of: at this value
/// the lamps are exactly the measured ones below.
const SUN_BASE: f32 = 0.45;

/// Radiance of the sun lamp at `Brightness = 1`, before `ColorShift_Top`, and
/// what the ambient terms are scaled by, for each of Roblox's two looks.
///
/// Both are fitted to the real client (the `tone_*` fidelity scenes: a grey
/// ramp from 0 to 255 under an overhead sun at Brightness 1, 2, 4 and 8,
/// under white and half-grey ambient alone, and the same in a place that
/// leaves `Technology` at its default). `ShadowMap` and `Future` run the
/// light through a filmic curve (`renderer/post.wgsl`'s `filmic`, fitted in
/// the same pass to within 3 sRGB steps over all six ramps), with the sun at
/// 0.385 a unit of Brightness and ambient at three quarters, colours squared. `Voxel` and
/// `Compatibility` show no curve at all, a plain clamp, with the sun at
/// 0.528 and ambient at face value.
const FILMIC_SUN: f32 = 0.385;
const FILMIC_AMBIENT: f32 = 0.75;
/// The sky picture under the same look.
const FILMIC_SKY: f32 = 0.757;
const VOXEL_SUN: f32 = 0.528;
/// The moon under Voxel, of what the filmic look gives it. Measured on a room
/// at midnight (`game_voxel_night`, `_bright`, `_dark`): a floor outside reads
/// sRGB 11 at Brightness 0.607 and 20 at 3.
///
/// The same room shows the light runs through the filmic curve at night, with
/// that look's own [`FILMIC_AMBIENT`]: it sets a dark floor, a grey wall and a
/// white block (8, 24 and 51) further apart than any clamp can. By day it
/// clamps, with ambient at face value (`tone_ambient_voxel`).
const VOXEL_MOON: f32 = 0.227;
/// `Ambient` and `OutdoorAmbient` at night under Retro, which always clamps.
const RETRO_NIGHT_AMBIENT: f32 = 0.3;
/// `Enum.Technology.ShadowMap`, the first value lit the filmic way, and
/// `Future`, the only one whose local lights are drawn per pixel rather than
/// kept in the voxel grid (`renderer/lights.wgsl`).
const TECHNOLOGY_SHADOW_MAP: i32 = 3;
const TECHNOLOGY_FUTURE: i32 = 4;
/// `Enum.Technology.Voxel`, `Lighting`'s class default.
const TECHNOLOGY_VOXEL: i32 = 1;

/// The renderer's three empirically tuned constants, as values a user can
/// nudge for a place lit unlike the captures they were tuned against.
/// [`Calibration::default`] is the tuned set, so a viewer nobody calibrates
/// draws exactly as before.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Calibration {
    /// [`SUN_BASE`]: the sun lamp's radiance at `Brightness = 1`.
    pub sun_base: f32,
    /// `ATMOSPHERE_DENSITY_SCALE` in `renderer/atmosphere.wgsl`'s terms:
    /// optical depth per stud per unit `Atmosphere.Density`.
    pub atmosphere_density_scale: f32,
    /// Plastic's highlight strength at full `EnvironmentSpecularScale`, which
    /// every textured material is scaled from (`renderer/lighting.wgsl`).
    pub plastic_spec_strength: f32,
    /// The highest quality level each of the first seven bands covers (the
    /// eighth runs to the top); see [`crate::valid_band_ends`]. Read by the
    /// host that picks the quality profile, not by the shaders.
    pub quality_bands: [u8; 7],
}

impl Default for Calibration {
    fn default() -> Self {
        Calibration {
            sun_base: SUN_BASE,
            atmosphere_density_scale: 0.0013,
            plastic_spec_strength: 0.28,
            quality_bands: crate::quality::TUNED_BAND_ENDS,
        }
    }
}

impl Calibration {
    /// What a custom `sun_base` multiplies both lamps by. `Lighting` is read
    /// at [`SUN_BASE`], which scales the sun and the fill (moon) lamp and
    /// nothing else, so another base is this ratio of the same colours.
    pub(crate) fn lamp_scale(&self) -> f32 {
        self.sun_base / SUN_BASE
    }
}
/// The second lamp, opposite the sun: what keeps a shaded face from reading as a
/// flat silhouette. Roblox feeds it from its own constant buffer; a tenth of the
/// sun, tinted cool, is what lands the shaded side of that same 163-grey part
/// between Studio's (94, 110, 137) and (108, 122, 147) once the sky irradiance
/// is in, under `Voxel` (the `game_retro_room` scene). The filmic look has
/// no such lamp: with no ambient or environment light a face turned from the
/// sun is black in Studio 0.751.
const FILL_FRACTION: f32 = 0.10;
const FILL_TINT: Vec3 = Vec3::new(0.82, 0.9, 1.0);
/// Voxel's moonlight, once the sun is below the horizon: same lamp, 0.21 as
/// bright and as white as the sun, times [`VOXEL_MOON`]. The filmic look's is
/// [`sun::light_at`]'s.
const MOON_FRACTION: f32 = 0.21;
const MOON_TINT: Vec3 = Vec3::ONE;
/// Half-width, in `sun_direction.y`, of the band the sun hands the fill lamp
/// over to the moon across. Without it dawn and dusk would pop in one frame.
const TWILIGHT_BAND: f32 = 0.1;

/// Where an isolated view's key light comes from (see [`Lighting::neutral`]),
/// as the unit vector pointing *at* it: high, in front of and a little to the
/// side of a rig facing Roblox's forward (−Z), so a face, a chest and the top
/// of each limb all catch it and the shading still says which way is up.
const NEUTRAL_KEY: Vec3 = Vec3::new(0.35, 0.8, -0.5);
/// Far enough that no fog an isolated view uses ever reaches anything in it.
const NO_FOG: f32 = 1.0e9;
/// The Fullbright view's flat light (see [`Lighting::fullbright`]): what every
/// surface gets from everywhere, and what a face turned straight at the sun
/// or the moon gets on top, so the two add up to the surface's own colour and
/// a side still reads apart from a top.
const FULLBRIGHT_AMBIENT: f32 = 0.7;
const FULLBRIGHT_KEY: f32 = 0.3;

/// How the distance is faded out.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Fog {
    /// Classic Roblox fog: linear in view distance between `start` and `end`.
    Linear { color: Vec3, start: f32, end: f32 },
    /// An `Atmosphere` child, which replaces the fog entirely.
    Atmosphere {
        color: Vec3,
        decay: Vec3,
        density: f32,
        /// `Atmosphere.StartDistance`: studs of clear air before the haze
        /// starts to build.
        start: f32,
        /// `Atmosphere.Glare`: how much `Decay` and the sun light the haze.
        glare: f32,
        /// `Atmosphere.Haze`: how thick the band along the horizon gets.
        haze: f32,
    },
    /// The eye under terrain water: linear in view distance like the classic
    /// fog, but blended in gamma-encoded colour (see `renderer::underwater`).
    Water { color: Vec3, start: f32, end: f32 },
}

/// Everything the surface shaders read, with the place's sRGB colours already
/// linearized and its two lamps already mixed for the time of day.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Lighting {
    /// Unit vector pointing *at* the sun, i.e. `L` in `dot(N, L)`. Stays the
    /// sun's own direction at night, where the fill lamp is the moon (see
    /// [`Lighting::fill_direction`]).
    pub(crate) sun_direction: Vec3,
    pub(crate) sun_color: Vec3,
    pub(crate) fill_color: Vec3,
    /// The effective `OutdoorAmbient`, never below `Ambient`: what a surface
    /// open to the sky gets.
    pub(crate) ambient: Vec3,
    /// `Lighting.Ambient`: what a surface the sky grid finds closed in gets
    /// instead (see `skylight`).
    pub(crate) indoor_ambient: Vec3,
    pub(crate) exposure: f32,
    pub(crate) environment_diffuse: f32,
    pub(crate) environment_specular: f32,
    /// `Lighting.GlobalShadows`. False skips the shadow map entirely, which is
    /// how a place asks for the flat, everything-lit look.
    pub(crate) global_shadows: bool,
    /// Local lights are kept in Roblox's voxel grid, which is every
    /// `Technology` but `Future` (see `renderer/lights.wgsl`).
    pub(crate) voxel_locals: bool,
    /// Whether the fill lamp, as the moon, is the one that casts shadows.
    pub(crate) moonlit: bool,
    /// `Lighting.ShadowSoftness`, 0 (hard edge) to 1 (very soft). Drives the
    /// PCF kernel radius, nothing else.
    pub(crate) shadow_softness: f32,
    pub(crate) fog: Fog,
    /// What the sky, the light it bounces and its haze are all multiplied by at
    /// this time of day: white by day, a dim blue at night (see [`sky`]).
    pub(crate) sky_tint: Vec3,
    /// How much of the star field shows, 0 by day to 1 at night.
    pub(crate) star_fade: f32,
    pub(crate) effects: Effects,
    /// The place's `Clouds` layer, if `Terrain` carries an enabled one.
    pub(crate) clouds: Option<Clouds>,
}

impl Lighting {
    /// Unit vector pointing at the fill lamp: opposite the sun by day, the
    /// moon by night, swung across as the sun crosses the horizon. The moon
    /// is not opposite the sun: the real client's `GetMoonDirection` is the
    /// sun's direction with X and Y turned round and Z kept (at midnight on
    /// the equator (0, 0.917, -0.399) where the sun is (0, -0.917, -0.399)),
    /// so its light falls on what faces -Z, not on what faces the sun's
    /// opposite. `renderer/lighting.wgsl`'s `fill_direction` is the same.
    pub(crate) fn fill_direction(&self) -> Vec3 {
        let sun = self.sun_direction;
        let day = ((sun.y + TWILIGHT_BAND) / (2.0 * TWILIGHT_BAND)).clamp(0.0, 1.0);
        moon_direction(sun).lerp(-sun, day).normalize_or(-sun)
    }
}

/// Where the moon stands for a sun at `sun`, as the real client places it
/// (see [`Lighting::fill_direction`]).
pub(crate) fn moon_direction(sun: Vec3) -> Vec3 {
    Vec3::new(-sun.x, -sun.y, sun.z)
}

impl Default for Lighting {
    fn default() -> Self {
        Lighting::assemble(&Defaults::default(), None, Effects::default(), None)
    }
}

/// The raw properties, before the lamps are mixed, kept apart so the mixing is
/// one function with one set of inputs whether they came from a file or not.
struct Defaults {
    ambient: Vec3,
    indoor_ambient: Vec3,
    brightness: f32,
    shift_top: Vec3,
    shift_bottom: Vec3,
    clock: f32,
    latitude: f32,
    exposure: f32,
    environment_diffuse: f32,
    environment_specular: f32,
    global_shadows: bool,
    shadow_softness: f32,
    fog_color: Vec3,
    fog_start: f32,
    fog_end: f32,
    /// `Enum.Technology`'s value.
    technology: i32,
}

impl Default for Defaults {
    fn default() -> Self {
        Defaults {
            ambient: Vec3::splat(DEFAULT_AMBIENT * DEFAULT_AMBIENT),
            indoor_ambient: Vec3::splat(DEFAULT_AMBIENT * DEFAULT_AMBIENT),
            brightness: DEFAULT_BRIGHTNESS,
            shift_top: Vec3::ZERO,
            shift_bottom: Vec3::ZERO,
            clock: DEFAULT_CLOCK_HOURS,
            latitude: 0.0,
            exposure: 0.0,
            environment_diffuse: DEFAULT_ENVIRONMENT_SCALE,
            environment_specular: DEFAULT_ENVIRONMENT_SCALE,
            global_shadows: true,
            shadow_softness: DEFAULT_SHADOW_SOFTNESS,
            fog_color: Vec3::splat(srgb_to_linear(DEFAULT_FOG_GREY)),
            fog_start: 0.0,
            fog_end: DEFAULT_FOG_END,
            technology: TECHNOLOGY_SHADOW_MAP,
        }
    }
}

impl Defaults {
    /// What a `Lighting` that leaves a property out has, as Roblox loads it:
    /// the class default (Ambient and OutdoorAmbient 127 grey, Brightness
    /// about 2, no shadows, no environment light, latitude 41.7, 14:00),
    /// measured against the real client in the `default_lighting` fidelity
    /// scene. Studio's template values stand in for any the database lacks.
    fn class(database: &ReflectionDatabase) -> Self {
        let studio = Defaults::default();
        let get = |key| database.stored_default(LIGHTING_CLASS, key);
        Defaults {
            ambient: squared(get("OutdoorAmbient")).unwrap_or(studio.ambient),
            indoor_ambient: squared(get("Ambient")).unwrap_or(studio.indoor_ambient),
            brightness: number(get("Brightness")).unwrap_or(studio.brightness),
            shift_top: color(get("ColorShift_Top")).unwrap_or(studio.shift_top),
            shift_bottom: color(get("ColorShift_Bottom")).unwrap_or(studio.shift_bottom),
            clock: get("TimeOfDay")
                .and_then(text)
                .and_then(parse_clock)
                .unwrap_or(studio.clock),
            latitude: number(get("GeographicLatitude")).unwrap_or(studio.latitude),
            exposure: number(get("ExposureCompensation")).unwrap_or(studio.exposure),
            environment_diffuse: number(get("EnvironmentDiffuseScale"))
                .unwrap_or(studio.environment_diffuse),
            environment_specular: number(get("EnvironmentSpecularScale"))
                .unwrap_or(studio.environment_specular),
            global_shadows: boolean(get("GlobalShadows")).unwrap_or(studio.global_shadows),
            shadow_softness: number(get("ShadowSoftness")).unwrap_or(studio.shadow_softness),
            fog_color: color(get("FogColor")).unwrap_or(studio.fog_color),
            fog_start: number(get("FogStart")).unwrap_or(studio.fog_start),
            fog_end: number(get("FogEnd")).unwrap_or(studio.fog_end),
            technology: technology(get("Technology")).unwrap_or(studio.technology),
        }
    }
}

impl Lighting {
    /// Reads the `Lighting` service, falling back to the class defaults for
    /// anything the file leaves out (see [`Defaults::class`]). With no
    /// `Lighting` at all, which a bare `.rbxm` model never has, it lights the
    /// way Studio's Baseplate template does.
    ///
    /// `clock_override` is `--clock-time`, which beats both `ClockTime` and
    /// `TimeOfDay` so a screenshot can pick its own hour.
    pub(crate) fn from_dom(
        dom: &WeakDom,
        database: &ReflectionDatabase,
        clock_override: Option<f32>,
    ) -> Self {
        // Independent of whether a `Lighting` service is even found below:
        // `Clouds` renders off `Terrain`, not off `Lighting` (see `clouds`).
        let clouds = clouds::read(dom, database);

        let Some(referent) = descendants(dom).find(|&referent| {
            dom.get(referent)
                .is_some_and(|instance| database.is_subclass_of(instance.class(), LIGHTING_CLASS))
        }) else {
            return Lighting::from_clock(clock_override, clouds);
        };
        let Some(instance) = dom.get(referent) else {
            return Lighting::from_clock(clock_override, clouds);
        };

        let properties = instance.properties();
        let fallback = Defaults::class(database);
        let read = Defaults {
            // "The effective OutdoorAmbient value is clamped to be greater
            // than or equal to Ambient in all channels", Lighting.OutdoorAmbient
            // docs. A place that lifts Ambient above it lifts the outdoors too.
            ambient: ["OutdoorAmbient", "Ambient"]
                .map(|key| {
                    squared(properties.get(key))
                        .or_else(|| squared(database.stored_default(LIGHTING_CLASS, key)))
                        .unwrap_or(fallback.ambient)
                })
                .into_iter()
                .fold(Vec3::ZERO, Vec3::max),
            indoor_ambient: squared(properties.get("Ambient")).unwrap_or(fallback.indoor_ambient),
            brightness: number(properties.get("Brightness")).unwrap_or(fallback.brightness),
            shift_top: color(properties.get("ColorShift_Top")).unwrap_or(fallback.shift_top),
            shift_bottom: color(properties.get("ColorShift_Bottom"))
                .unwrap_or(fallback.shift_bottom),
            clock: clock_override
                .or_else(|| clock_of(properties))
                .unwrap_or(fallback.clock),
            latitude: number(properties.get("GeographicLatitude")).unwrap_or(fallback.latitude),
            exposure: number(properties.get("ExposureCompensation")).unwrap_or(fallback.exposure),
            environment_diffuse: number(properties.get("EnvironmentDiffuseScale"))
                .unwrap_or(fallback.environment_diffuse),
            environment_specular: number(properties.get("EnvironmentSpecularScale"))
                .unwrap_or(fallback.environment_specular),
            global_shadows: boolean(properties.get("GlobalShadows"))
                .unwrap_or(fallback.global_shadows),
            shadow_softness: number(properties.get("ShadowSoftness"))
                .unwrap_or(fallback.shadow_softness),
            fog_color: color(properties.get("FogColor")).unwrap_or(fallback.fog_color),
            fog_start: number(properties.get("FogStart")).unwrap_or(fallback.fog_start),
            fog_end: number(properties.get("FogEnd")).unwrap_or(fallback.fog_end),
            technology: technology(properties.get("Technology")).unwrap_or(fallback.technology),
        };

        Lighting::assemble(
            &read,
            atmosphere(dom, database, referent),
            effects::read(dom, database, referent),
            clouds,
        )
    }

    /// The light an isolated view is drawn under, whatever the place's own
    /// `Lighting` says: one fixed white key from above-front, its usual dim
    /// fill opposite, Studio's default ambient, no fog, no atmosphere, no
    /// clouds, no post effects and an exposure of one. An animator judging a
    /// pose wants to see the same rig the same way in a night-time horror
    /// place as on a sunny baseplate, Blender's viewport lighting, not the
    /// game's.
    ///
    /// Shadows stay on: a rig's own limbs shading its torso is part of
    /// reading a pose. The sky's share of the ambient is the renderer's to
    /// neutralise, since it is sampled from the probe rather than from here
    /// (see `renderer::Renderer::draw`).
    pub(crate) fn neutral() -> Self {
        let defaults = Defaults {
            global_shadows: true,
            technology: TECHNOLOGY_VOXEL,
            ..Defaults::default()
        };
        let mut lighting = Lighting::assemble(&defaults, None, Effects::default(), None);
        let lamp = SUN_BASE * DEFAULT_BRIGHTNESS;
        lighting.sun_direction = NEUTRAL_KEY.normalize();
        lighting.moonlit = false;
        // Untinted, unlike a real afternoon's cool bounce: neutral is the
        // whole point.
        lighting.sun_color = Vec3::splat(lamp);
        lighting.fill_color = Vec3::splat(lamp * FILL_FRACTION);
        lighting.exposure = 1.0;
        lighting.fog = Fog::Linear {
            color: Vec3::ZERO,
            start: NO_FOG,
            end: 2.0 * NO_FOG,
        };
        lighting.sky_tint = Vec3::ONE;
        lighting.star_fade = 0.0;
        lighting
    }

    /// The editor's Fullbright view of a place lit as `self`: flat ambient
    /// light with a soft, shadowless key along the sun's line from both
    /// ends, no fog, no environment light or highlights, so a night place or
    /// a pitch-black interior shows every part in its own colour. The sky,
    /// stars, clouds and post effects stay the place's, so the backdrop
    /// still says what time it is. Nothing here touches `Lighting` itself.
    pub(crate) fn fullbright(&self) -> Self {
        Lighting {
            sun_color: Vec3::splat(FULLBRIGHT_KEY),
            fill_color: Vec3::splat(FULLBRIGHT_KEY),
            ambient: Vec3::splat(FULLBRIGHT_AMBIENT),
            indoor_ambient: Vec3::splat(FULLBRIGHT_AMBIENT),
            exposure: 1.0,
            environment_diffuse: 0.0,
            environment_specular: 0.0,
            global_shadows: false,
            fog: Fog::Linear {
                color: Vec3::ZERO,
                start: NO_FOG,
                end: 2.0 * NO_FOG,
            },
            ..*self
        }
    }

    fn from_clock(clock_override: Option<f32>, clouds: Option<Clouds>) -> Self {
        let mut defaults = Defaults::default();
        if let Some(clock) = clock_override {
            defaults.clock = clock;
        }
        Lighting::assemble(&defaults, None, Effects::default(), clouds)
    }

    /// Mixes the two lamps for the time of day, handing the fill lamp over from
    /// a cool bounce to moonlight as the sun crosses the horizon.
    fn assemble(
        read: &Defaults,
        atmosphere: Option<Fog>,
        mut effects: Effects,
        clouds: Option<Clouds>,
    ) -> Self {
        // Retro is the Voxel look whatever the Technology: its ramps read
        // the same as Voxel's to the step, under ShadowMap too
        // (`tone_sun_2_retro`, `tone_sun_2_voxel_retro`).
        let filmic = read.technology >= TECHNOLOGY_SHADOW_MAP && effects.tonemap != Tonemap::Retro;
        let sun_direction = sun_direction(read.clock, read.latitude);
        if let Some(rays) = &mut effects.sun_rays {
            rays.color = sun::rays_at(read.clock);
        }
        // 1 in full daylight, 0 once the sun is a hair below the horizon.
        let day = ((sun_direction.y + TWILIGHT_BAND) / (2.0 * TWILIGHT_BAND)).clamp(0.0, 1.0);
        let (sun_base, ambient_scale, sky_scale) = if filmic {
            if effects.tonemap == Tonemap::Default {
                effects.tonemap = Tonemap::Filmic;
            }
            (FILMIC_SUN, FILMIC_AMBIENT, FILMIC_SKY)
        } else {
            let night = if effects.tonemap == Tonemap::Default {
                if day < 1.0 {
                    effects.tonemap = Tonemap::Night(1.0 - day);
                }
                FILMIC_AMBIENT
            } else {
                RETRO_NIGHT_AMBIENT
            };
            let ambient = night + (1.0 - night) * day;
            (VOXEL_SUN, ambient, ambient)
        };
        let lamp = sun_base * read.brightness.max(0.0);
        let light = lamp * sun::light_at(read.clock, read.environment_diffuse);
        // Voxel's fill lamp does two jobs: a bounce opposite the sun by day,
        // the moon by night (see `Lighting::fill_direction`). The filmic look
        // has one light at a time, the sun's until the moon takes it over,
        // and `ColorShift_Bottom` does nothing to it.
        let (moonlit, sun_color, fill_color) = if filmic {
            let moonlit = sun_direction.y < sun::MOONRISE;
            match moonlit {
                true => (moonlit, Vec3::ZERO, light),
                false => (moonlit, light, Vec3::ZERO),
            }
        } else {
            let moon = VOXEL_MOON * MOON_FRACTION * MOON_TINT * (1.0 - day);
            let fill =
                lamp * (FILL_FRACTION * FILL_TINT * day + moon) * (Vec3::ONE + read.shift_bottom);
            (sun_direction.y < 0.0, light * day, fill)
        };

        Lighting {
            sun_direction,
            moonlit,
            sun_color: sun_color * hue_shift(read.shift_top),
            fill_color,
            ambient: read.ambient * ambient_scale,
            indoor_ambient: read.indoor_ambient.min(read.ambient) * ambient_scale,
            exposure: read.exposure.exp2(),
            environment_diffuse: read.environment_diffuse.max(0.0),
            environment_specular: read.environment_specular.max(0.0),
            global_shadows: read.global_shadows,
            voxel_locals: read.technology < TECHNOLOGY_FUTURE,
            shadow_softness: read.shadow_softness.clamp(0.0, 1.0),
            fog: atmosphere.unwrap_or(Fog::Linear {
                color: read.fog_color,
                start: read.fog_start,
                end: read.fog_end.max(read.fog_start + 1.0),
            }),
            // The sky itself, its bounce and its reflection are ambient light
            // too: scaled with it, they land where the real sky does.
            sky_tint: sky::tint(read.clock, read.environment_diffuse) * sky_scale,
            star_fade: sky::star_fade(sun_direction.y),
            effects,
            clouds,
        }
    }
}

/// `ClockTime` when the file carries it, otherwise the `TimeOfDay` string
/// Studio actually serializes ("14:30:00").
fn clock_of(properties: &rbx_dom::Properties) -> Option<f32> {
    number(properties.get("ClockTime")).or_else(|| {
        properties
            .get("TimeOfDay")
            .and_then(text)
            .and_then(parse_clock)
    })
}

/// "HH", "HH:MM" or "HH:MM:SS" as fractional hours. Anything else is refused
/// rather than half-parsed: a garbled time is better replaced by Studio's
/// default than by an hour nobody wrote.
fn parse_clock(text: &str) -> Option<f32> {
    let mut hours = 0.0;
    let mut scale = 1.0;
    let mut fields = 0;

    for field in text.split(':') {
        let value: f32 = field.trim().parse().ok()?;
        if !value.is_finite() {
            return None;
        }
        hours += value * scale;
        scale /= 60.0;
        fields += 1;
    }

    (1..=3).contains(&fields).then_some(hours)
}

/// An `Atmosphere` child replaces the classic fog outright, which is what
/// Roblox does too, the two never composite.
fn atmosphere(dom: &WeakDom, database: &ReflectionDatabase, lighting: rbx_dom::Ref) -> Option<Fog> {
    let children = dom.get(lighting)?.children();
    let child = |class: &str| {
        children.iter().copied().find(|&child| {
            dom.get(child)
                .is_some_and(|instance| database.is_subclass_of(instance.class(), class))
        })
    };
    // Without a `Sky` beside it an Atmosphere does nothing at all: neither
    // Studio's sky nor its far parts change by one level.
    child("Sky")?;
    let referent = child(ATMOSPHERE_CLASS)?;
    let properties = dom.get(referent)?.properties();

    Some(Fog::Atmosphere {
        color: color(properties.get("Color")).unwrap_or(Vec3::splat(srgb_to_linear(0.78))),
        decay: color(properties.get("Decay")).unwrap_or(Vec3::splat(srgb_to_linear(0.45))),
        density: number(properties.get("Density")).unwrap_or(0.3).max(0.0),
        start: number(properties.get("StartDistance"))
            .unwrap_or(0.0)
            .max(0.0),
        // `Offset` is left out: moving it from 0 to 1 changes no pixel in
        // Studio 0.751. The rest is applied in `atmosphere.wgsl`.
        glare: number(properties.get("Glare")).unwrap_or(0.0).max(0.0),
        haze: number(properties.get("Haze")).unwrap_or(0.0).max(0.0),
    })
}

/// `ColorShift_Top` as the real client applies it: only its hue tints the
/// sun, never its brightness. Measured in Studio on the grey ramp under an
/// overhead sun: a mid grey shift (128) leaves every face as it was, and
/// 255, 200, 150 scales the sun by 1.52, 0.95, 0.53 in linear light, which is
/// that colour over its own luminance (1.54, 0.89, 0.47). Black, the
/// default, is no shift.
fn hue_shift(color: Vec3) -> Vec3 {
    let luma = color.dot(Vec3::new(0.2126, 0.7152, 0.0722));
    if luma > 1e-4 {
        color / luma
    } else {
        Vec3::ONE
    }
}

// Colours in a place file are sRGB, and every one of them is multiplied into
// linear radiance here, so they are linearized on the way in.
pub(super) fn color(value: Option<&Variant>) -> Option<Vec3> {
    match value? {
        Variant::Color3(color) => Some(Vec3::from([color.r, color.g, color.b].map(srgb_to_linear))),
        &Variant::Color3uint8 { r, g, b } => Some(Vec3::from(
            [r, g, b].map(|channel| srgb_to_linear(f32::from(channel) / 255.0)),
        )),
        _ => None,
    }
}

/// The same for a colour that lights a surface, which the client squares.
pub(super) fn squared(value: Option<&Variant>) -> Option<Vec3> {
    let color = color(value)?;
    Some(Vec3::from(
        color
            .to_array()
            .map(|c| crate::scene::linear_to_srgb(c).powi(2)),
    ))
}

pub(super) fn boolean(value: Option<&Variant>) -> Option<bool> {
    match value? {
        Variant::Bool(flag) => Some(*flag),
        _ => None,
    }
}

pub(super) fn number(value: Option<&Variant>) -> Option<f32> {
    let value = match value? {
        Variant::Float32(value) => *value,
        Variant::Float64(value) => *value as f32,
        Variant::Int32(value) => *value as f32,
        _ => return None,
    };
    value.is_finite().then_some(value)
}

fn technology(value: Option<&Variant>) -> Option<i32> {
    match value? {
        &Variant::Enum(value) => Some(value as i32),
        _ => None,
    }
}

fn text(value: &Variant) -> Option<&str> {
    match value {
        Variant::String(text) => Some(text),
        _ => None,
    }
}

#[cfg(test)]
#[path = "lighting/tests.rs"]
mod tests;
