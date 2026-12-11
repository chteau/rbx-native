//! Studio's "ParticleEmitter Detail & Warp Effects" beta: a second, scrolling
//! detail image over each particle, a warp image bending both images' UVs,
//! and `AlphaErosion` dissolving the particle over its life. Shared by
//! `ParticleEmitter` and `ParticleEmitter2D`, read only while the host has
//! the beta on (see [`set_particle_layers`]).

use std::sync::atomic::{AtomicBool, Ordering};

use rbx_assets::AssetRef;
use rbx_dom::NumberSequence;

use super::rng::Rng;
use super::sequence::{eval_number, eval_number_spread};
use crate::scene::props::{bool_or, number_range_or, number_sequence_or, Properties};
use crate::textures::asset_uri;

static PARTICLE_LAYERS: AtomicBool = AtomicBool::new(false);

/// Whether emitters draw their detail, warp and alpha erosion layers, as
/// with Studio's "ParticleEmitter Detail & Warp Effects" beta on. Off, they
/// draw as Studio draws them with the beta off, as if the properties were
/// never set. Read when a scene is built.
pub fn set_particle_layers(on: bool) {
    PARTICLE_LAYERS.store(on, Ordering::Relaxed);
}

pub(crate) fn particle_layers() -> bool {
    PARTICLE_LAYERS.load(Ordering::Relaxed)
}

/// What `DetailContent` (a cloud) and `WarpContent` (simplex noise) hold on
/// a new emitter in Studio 0.750.
pub(crate) const DEFAULT_DETAIL: &str = "rbxassetid://114817445425875";
pub(crate) const DEFAULT_WARP: &str = "rbxassetid://136564188360271";

/// One scrolling image: the detail layer or the warp field.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Layer {
    pub(crate) texture: AssetRef,
    pub(crate) size: NumberSequence,
    pub(crate) squash: NumberSequence,
    pub(crate) scroll_x: NumberSequence,
    pub(crate) scroll_y: NumberSequence,
    pub(crate) rotation_degrees: (f32, f32),
    pub(crate) rot_speed_degrees: (f32, f32),
}

/// An emitter's layers; `None` on the emitter when none of them does
/// anything, so the plain path stays as it was.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Layers {
    pub(crate) detail: Option<Layer>,
    pub(crate) warp: Option<Layer>,
    pub(crate) base_warp: NumberSequence,
    pub(crate) detail_warp: NumberSequence,
    pub(crate) erosion: NumberSequence,
}

impl Layers {
    /// The layers `properties` turn on, or `None` with the beta off or
    /// nothing on.
    pub(crate) fn read(properties: &Properties) -> Option<Box<Layers>> {
        if !particle_layers() {
            return None;
        }
        let layer = |prefix: &str, default: &str| -> Option<Layer> {
            bool_or(properties, &format!("{prefix}Enabled"), false).then(|| Layer {
                texture: content(properties, &format!("{prefix}Content"), default),
                size: number_sequence_or(
                    properties,
                    &format!("{prefix}Size"),
                    &[(0.0, 1.0), (1.0, 1.0)],
                ),
                squash: number_sequence_or(
                    properties,
                    &format!("{prefix}Squash"),
                    &[(0.0, 0.0), (1.0, 0.0)],
                ),
                scroll_x: number_sequence_or(
                    properties,
                    &format!("{prefix}ScrollSpeedX"),
                    &[(0.0, 0.0), (1.0, 0.0)],
                ),
                scroll_y: number_sequence_or(
                    properties,
                    &format!("{prefix}ScrollSpeedY"),
                    &[(0.0, 0.0), (1.0, 0.0)],
                ),
                rotation_degrees: number_range_or(
                    properties,
                    &format!("{prefix}Rotation"),
                    (0.0, 0.0),
                ),
                rot_speed_degrees: number_range_or(
                    properties,
                    &format!("{prefix}RotSpeed"),
                    (0.0, 0.0),
                ),
            })
        };
        let layers = Layers {
            detail: layer("Detail", DEFAULT_DETAIL),
            warp: layer("Warp", DEFAULT_WARP),
            base_warp: number_sequence_or(
                properties,
                "BaseWarpStrength",
                &[(0.0, 1.0), (1.0, 1.0)],
            ),
            detail_warp: number_sequence_or(
                properties,
                "DetailWarpStrength",
                &[(0.0, 1.0), (1.0, 1.0)],
            ),
            erosion: number_sequence_or(properties, "AlphaErosion", &[(0.0, 0.0), (1.0, 0.0)]),
        };
        let erodes = layers
            .erosion
            .keypoints
            .iter()
            .any(|k| k.value != 0.0 || k.envelope != 0.0);
        (layers.detail.is_some() || layers.warp.is_some() || erodes).then(|| Box::new(layers))
    }

    /// The images these layers need, for the loader.
    pub(crate) fn textures(&self) -> impl Iterator<Item = &AssetRef> {
        self.detail
            .iter()
            .chain(&self.warp)
            .map(|layer| &layer.texture)
    }
}

fn content(properties: &Properties, key: &str, default: &str) -> AssetRef {
    properties
        .get(key)
        .and_then(asset_uri)
        .and_then(|uri| AssetRef::parse(uri).ok())
        .filter(|reference| *reference != AssetRef::Empty)
        .unwrap_or_else(|| AssetRef::parse(default).expect("default layer URI is valid"))
}

/// One layer's own clock on one particle: where it was turned at birth, how
/// fast it turns, and how far it has scrolled. Scrolling integrates the
/// speed sequence step by step, as a speed that changes over the life moves
/// the image by its running sum, not by speed times age.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct LayerClock {
    rotation: f32,
    rot_speed: f32,
    scroll: [f32; 2],
}

/// Every layer clock of one particle.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Clocks {
    detail: LayerClock,
    warp: LayerClock,
}

impl Clocks {
    pub(crate) fn spawn(layers: &Layers, rng: &mut Rng) -> Clocks {
        let mut clock = |layer: &Option<Layer>| {
            layer
                .as_ref()
                .map_or_else(LayerClock::default, |layer| LayerClock {
                    rotation: rng
                        .range(layer.rotation_degrees.0, layer.rotation_degrees.1)
                        .to_radians(),
                    rot_speed: rng
                        .range(layer.rot_speed_degrees.0, layer.rot_speed_degrees.1)
                        .to_radians(),
                    scroll: [0.0; 2],
                })
        };
        Clocks {
            detail: clock(&layers.detail),
            warp: clock(&layers.warp),
        }
    }

    /// Advances by `dt` at life fraction `t`.
    pub(crate) fn step(&mut self, layers: &Layers, t: f32, dt: f32) {
        for (clock, layer) in [
            (&mut self.detail, &layers.detail),
            (&mut self.warp, &layers.warp),
        ] {
            if let Some(layer) = layer {
                clock.rotation += clock.rot_speed * dt;
                clock.scroll[0] += eval_number(&layer.scroll_x, t) * dt;
                clock.scroll[1] += eval_number(&layer.scroll_y, t) * dt;
            }
        }
    }
}

/// One layer as the GPU reads it: UV scale (size and squash folded in),
/// scroll offset and turn. A zero scale is a layer that is off.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct LayerFrame {
    pub(crate) scale: [f32; 2],
    pub(crate) offset: [f32; 2],
    pub(crate) rotation: f32,
}

/// One particle's layers this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct LayerState {
    pub(crate) detail: LayerFrame,
    pub(crate) warp: LayerFrame,
    /// UV shift at a full warp sample, for the base image and the detail.
    pub(crate) base_warp: f32,
    pub(crate) detail_warp: f32,
    pub(crate) erosion: f32,
}

/// How far one full warp sample moves the UVs at a strength of 1.
const WARP_UV: f32 = 0.1;

impl LayerState {
    pub(crate) fn at(layers: &Layers, clocks: &Clocks, t: f32, spread: f32) -> LayerState {
        let frame = |layer: &Option<Layer>, clock: &LayerClock| {
            layer.as_ref().map_or_else(LayerFrame::default, |layer| {
                let size = eval_number_spread(&layer.size, t, spread).max(1e-3);
                let squash = eval_number_spread(&layer.squash, t, spread);
                LayerFrame {
                    scale: [2f32.powf(squash) / size, 2f32.powf(-squash) / size],
                    offset: clock.scroll,
                    rotation: clock.rotation,
                }
            })
        };
        let warps = layers.warp.is_some();
        LayerState {
            detail: frame(&layers.detail, &clocks.detail),
            warp: frame(&layers.warp, &clocks.warp),
            base_warp: if warps {
                eval_number_spread(&layers.base_warp, t, spread) * WARP_UV
            } else {
                0.0
            },
            detail_warp: if warps && layers.detail.is_some() {
                eval_number_spread(&layers.detail_warp, t, spread) * WARP_UV
            } else {
                0.0
            },
            erosion: eval_number_spread(&layers.erosion, t, spread).clamp(0.0, 1.0),
        }
    }
}

#[cfg(test)]
#[path = "layers/tests.rs"]
mod tests;
