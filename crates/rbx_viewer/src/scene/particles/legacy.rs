//! The three preconfigured particle classes, `Fire`, `Smoke` and `Sparkles`
//! read into the same [`Emitter`] definition a `ParticleEmitter` produces,
//! so everything downstream (the budget, the simulation, the billboards, the
//! Properties-panel re-plan) treats them identically.
//!
//! Each is documented as "a preconfigured particle emitter": the class
//! exposes a handful of knobs and the engine supplies the rest. Roblox
//! publishes the knobs and the *shape* of each effect, a `Fire` is two
//! emitters, its inner one longer-lived, faster-rising and at
//! `LightEmission` 1; a `Smoke`'s particles are "more than twice" their
//! `Size` in studs; a `Sparkles`' colour "very faintly animate[s] between a
//! subtle green and red", but not the underlying emitter parameters. Those
//! are fitted here to fifteen of these effects filmed in the real client, at
//! several sizes, heats, speeds and colours: how much light each adds at each
//! height, how wide it is there and how far up it goes.
//!
//! `Explosion` is the fourth class of this family and is deliberately not
//! among them: it is a one-shot that plays when it is parented into the
//! world and destroys itself afterwards (its `BlastRadius` and
//! `BlastPressure` are a physics impulse, not a standing effect), so an
//! `Explosion` sitting in a place file has nothing to draw, the same
//! reading this project already takes of `VideoFrame` playback.

use glam::Vec3;
use rbx_assets::AssetRef;
use rbx_dom::Ref;

use super::emitter::{seed_of, spend, time_scale, Emitter, Origin};
use super::manner::Manner;
use crate::scene::props::{
    bool_or, color3_of_any, color_sequence, flat_color, float_of_any, number_sequence, Properties,
};

const FIRE: &str = "Fire";
const SMOKE: &str = "Smoke";
const SPARKLES: &str = "Sparkles";

/// Roblox's own images for these three effects, from the Studio content
/// package that already backs every other `rbxasset://` texture here. Which
/// file the engine itself draws each class with is not published; these are
/// the package's own, named for the effect they belong to.
const FIRE_TEXTURE: &str = "rbxasset://textures/particles/fire_main.dds";
const SMOKE_TEXTURE: &str = "rbxasset://textures/particles/smoke_main.dds";
const SPARKLES_TEXTURE: &str = "rbxasset://textures/particles/sparkles_main.dds";

/// `Fire.Heat` and `Smoke.RiseVelocity` are both documented as limited to
/// [-25, 25]; the engine clamps, so a file carrying more does not emit faster
/// than one carrying the limit.
const MAX_RISE: f32 = 25.0;
/// `Fire.Size`'s documented range.
const FIRE_SIZE_RANGE: (f32, f32) = (2.0, 30.0);
/// `Smoke.Size`'s documented range.
const SMOKE_SIZE_RANGE: (f32, f32) = (0.1, 100.0);

/// How wide a flame starts out, in studs: this much per unit of `Fire.Size`,
/// on top of this.
const FIRE_STUDS: (f32, f32) = (0.36, 0.25);
/// How wide the inner flame, which the docs describe as the "smaller,
/// secondary" emitter, is next to the outer one.
const FIRE_INNER_SCALE: f32 = 0.55;
/// How much brighter than `Color` the outer and the inner flame draw, see
/// [`Emitter::gain`].
const FIRE_GAIN: (f32, f32) = (1.1, 1.6);

/// How wide a puff of smoke is before `Smoke.Size` starts to show, and how
/// much of `Size` it has from there on: 1 looks a lot like 5.
const SMOKE_STUDS: (f32, f32) = (5.2, 1.04);

/// How wide a sparkle is drawn. Nothing in `Sparkles` sizes its particles at
/// all.
const SPARKLE_STUDS: f32 = 0.75;

/// Whether a class is one of the three this module reads. An exact match
/// rather than a subclass test: all three are documented as `Instance`
/// subclasses with no descendants of their own.
pub(super) fn is_legacy(class: &str) -> bool {
    matches!(class, FIRE | SMOKE | SPARKLES)
}

/// Appends whatever emitters `class` is documented as being, two for a
/// `Fire`, one each for a `Smoke` and a `Sparkles`, none for any of them
/// while `Enabled` is false, to `into`.
pub(super) fn build(
    class: &str,
    properties: &Properties,
    origin: Origin,
    referent: Ref,
    budget: &mut u32,
    into: &mut Vec<Emitter>,
) {
    if !bool_or(properties, "Enabled", true) {
        return;
    }
    match class {
        FIRE => {
            into.push(fire(properties, origin, referent, budget, Flame::Outer));
            into.push(fire(properties, origin, referent, budget, Flame::Inner));
        }
        SMOKE => into.push(smoke(properties, origin, referent, budget)),
        SPARKLES => into.push(sparkles(properties, origin, referent, budget)),
        _ => {}
    }
}

/// Which of a `Fire`'s two documented emitters is being built: the primary
/// (outer) one, or the smaller secondary (inner) one whose particles have "a
/// significantly longer lifetime (and rise farther)".
#[derive(Clone, Copy, PartialEq, Eq)]
enum Flame {
    Outer,
    Inner,
}

fn fire(
    properties: &Properties,
    origin: Origin,
    referent: Ref,
    budget: &mut u32,
    flame: Flame,
) -> Emitter {
    // Every spelling a file may hold them under, the one Roblox saves first
    // (`SerializesAs` in `assets/reflection-defaults.json`): a real `Fire`
    // stores `size_xml` and `heat_xml`, never `Size` or `Heat`, and an edit
    // to one keeps writing where the value already is.
    let size = float_of_any(properties, &["size_xml", "Size", "size"], 5.0)
        .clamp(FIRE_SIZE_RANGE.0, FIRE_SIZE_RANGE.1);
    let heat = float_of_any(properties, &["heat_xml", "Heat"], 9.0).clamp(-MAX_RISE, MAX_RISE);
    // Positive `Heat` is up, negative is down, documented. How far a flame
    // gets goes with its `Size` more than with `Heat`, which only tells well
    // over its default: one of 0 still burns upward.
    let hot = (heat / 20.0).powi(2);
    let speed = size.mul_add(0.4, 0.8) + hot * size.mul_add(0.12, 2.4);

    let inner = flame == Flame::Inner;
    let outer = size.mul_add(FIRE_STUDS.0, FIRE_STUDS.1);
    let lifetime = if inner { (1.2, 1.6) } else { (1.0, 1.0) };
    let rate = if inner { 40.0 } else { 65.0 };

    Emitter {
        rate,
        lifetime,
        // The inner flame is the one that "rise[s] farther".
        speed: if inner {
            (speed, speed * 1.15)
        } else {
            (speed * 0.95, speed * 1.05)
        },
        spread_degrees: if inner { (2.0, 2.0) } else { (3.0, 3.0) },
        acceleration: Vec3::ZERO,
        drag: 0.0,
        // A flame narrows as it burns out, which is what makes it a drop.
        size: if inner {
            let studs = outer * FIRE_INNER_SCALE;
            number_sequence(&[(0.0, studs), (1.0, studs * 0.1)])
        } else {
            number_sequence(&[(0.0, outer * 1.05), (0.45, outer * 0.62), (1.0, 0.0)])
        },
        transparency: number_sequence(&[(0.0, 0.0), (1.0, if inner { 0.5 } else { 0.0 })]),
        color: flat_color(color3_of_any(
            properties,
            &[if inner { "SecondaryColor" } else { "Color" }],
            if inner {
                [0.545, 0.314, 0.216]
            } else {
                [0.925, 0.545, 0.275]
            },
        )),
        texture: texture(FIRE_TEXTURE),
        // Documented for the inner particles: "the inner particles use a
        // `ParticleEmitter.LightEmission` of 1, so darker colors will instead
        // cause the particles to appear transparent". Over grey the outer
        // ones add up just the same.
        light_emission: 1.0,
        rotation_degrees: (-180.0, 180.0),
        rot_speed_degrees: (-25.0, 25.0),
        z_offset: 0.0,
        gain: if inner { FIRE_GAIN.1 } else { FIRE_GAIN.0 },
        time_scale: time_scale(properties),
        cap: spend(rate, lifetime.1, budget),
        seed: seed_of(referent.value(), inner as u8),
        referent,
        slot: inner as u8,
        volume: origin.centre(),
        pose: origin.pose(),
        manner: Manner::plain(if heat < 0.0 { Vec3::NEG_Y } else { Vec3::Y }),
        layers: None,
    }
}

fn smoke(properties: &Properties, origin: Origin, referent: Ref, budget: &mut u32) -> Emitter {
    // Stored spellings first, the same as `fire`'s.
    let size = float_of_any(properties, &["size_xml", "Size"], 1.0)
        .clamp(SMOKE_SIZE_RANGE.0, SMOKE_SIZE_RANGE.1);
    let studs = SMOKE_STUDS.0.hypot(size * SMOKE_STUDS.1);
    // Documented as behaving like `ParticleEmitter.Speed`, so it is read as
    // studs per second directly; negative emits downward.
    let rise = float_of_any(properties, &["riseVelocity_xml", "RiseVelocity"], 1.0)
        .clamp(-MAX_RISE, MAX_RISE);
    // Documented as the inverse of `Transparency`: 0 invisible, 1 visible.
    // The plume comes in and thins out over that.
    let opacity = float_of_any(properties, &["opacity_xml", "Opacity"], 0.5).clamp(0.0, 1.0);
    let rate = 20.0;
    let lifetime = (4.0, 5.0);

    Emitter {
        rate,
        lifetime,
        speed: (rise.abs() * 0.9, rise.abs() * 1.1),
        spread_degrees: (28.0, 28.0),
        acceleration: Vec3::ZERO,
        drag: 0.0,
        // Smoke spreads as it rises.
        size: number_sequence(&[(0.0, studs * 0.6), (1.0, studs * 1.7)]),
        transparency: number_sequence(&[(0.0, 1.0), (0.3, 1.0 - opacity * 0.5), (1.0, 1.0)]),
        color: flat_color(color3_of_any(properties, &["Color"], [1.0, 1.0, 1.0])),
        texture: texture(SMOKE_TEXTURE),
        light_emission: 0.0,
        rotation_degrees: (-180.0, 180.0),
        rot_speed_degrees: (-12.0, 12.0),
        z_offset: 0.0,
        // Roblox's own smoke image is already white, so its colour needs no
        // help to come through.
        gain: 1.0,
        time_scale: time_scale(properties),
        cap: spend(rate, lifetime.1, budget),
        seed: seed_of(referent.value(), 0),
        referent,
        slot: 0,
        volume: origin.centre(),
        pose: origin.pose(),
        // Smoke takes the place's light, unlike the other two.
        manner: Manner {
            light_influence: 1.0,
            ..Manner::plain(if rise < 0.0 { Vec3::NEG_Y } else { Vec3::Y })
        },
        layers: None,
    }
}

fn sparkles(properties: &Properties, origin: Origin, referent: Ref, budget: &mut u32) -> Emitter {
    // `SparkleColor` is the live name; `Color` is its deprecated twin, which
    // the docs say "functions identically", and older files carry that one.
    let tint = color3_of_any(properties, &["SparkleColor", "Color"], [0.565, 0.098, 1.0]);
    let rate = 40.0;
    let lifetime = (0.8, 1.6);

    Emitter {
        rate,
        lifetime,
        speed: (2.0, 6.0),
        // A fountain: all around, but none below.
        spread_degrees: (85.0, 85.0),
        acceleration: Vec3::Y * 1.5,
        drag: 0.0,
        size: number_sequence(&[
            (0.0, SPARKLE_STUDS * 0.5),
            (0.2, SPARKLE_STUDS),
            (1.0, SPARKLE_STUDS * 0.8),
        ]),
        transparency: number_sequence(&[(0.0, 0.0), (0.6, 0.3), (1.0, 1.0)]),
        color: twinkle(tint),
        texture: texture(SPARKLES_TEXTURE),
        // Documented as "partial"; the real ones add up over grey as over
        // black.
        light_emission: 1.0,
        rotation_degrees: (-180.0, 180.0),
        rot_speed_degrees: (-60.0, 60.0),
        z_offset: 0.0,
        gain: 1.5,
        time_scale: time_scale(properties),
        cap: spend(rate, lifetime.1, budget),
        seed: seed_of(referent.value(), 0),
        referent,
        slot: 0,
        volume: origin.centre(),
        pose: origin.pose(),
        manner: Manner::plain(Vec3::Y),
        layers: None,
    }
}

/// The documented "natural color sequence" a `Sparkles` applies on top of its
/// own colour: "sparkles very faintly animate between a subtle green and
/// red". Faint is the whole of what is published, so the shift is a small
/// one, the two off-channels dip rather than the named one rising, which
/// keeps a white `SparkleColor` from clipping.
fn twinkle(tint: [f32; 3]) -> rbx_dom::ColorSequence {
    const DIP: f32 = 0.85;
    color_sequence(&[
        (0.0, [tint[0] * DIP, tint[1], tint[2] * DIP]),
        (0.5, tint),
        (1.0, [tint[0], tint[1] * DIP, tint[2] * DIP]),
    ])
}

fn texture(uri: &str) -> AssetRef {
    AssetRef::parse(uri).expect("built-in particle texture URI is valid")
}

#[cfg(test)]
#[path = "legacy/tests.rs"]
mod tests;
