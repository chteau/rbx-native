//! What the frame's parts are lit with, and the stand-ins bind group 0
//! needs for everything the frame's docs deny it.

use glam::Vec3;

use crate::lighting::{Fog, Lighting};
use crate::quality::QualityProfile;
use crate::renderer::envmap::{EnvMap, Probe};
use crate::renderer::lighting::local_lights_buffer;
use crate::renderer::pipeline::DEPTH_FORMAT;
use crate::renderer::post::HDR_FORMAT;
use crate::renderer::shadow;
use crate::scene::GuiViewport;

/// Where classic fog would start and end: far enough that nothing in a frame
/// is ever faded, since its docs give it no fog at all.
pub(super) const NO_FOG: f32 = 1.0e9;
/// A probe of no sky: zero irradiance on every axis, one mip.
pub(super) const NO_SKY: Probe = Probe {
    top_mip: 0.0,
    irradiance: [[0.0; 4]; 6],
};

/// The parts of bind group 0 this pass declares but never reads.
pub(super) struct StandIns {
    pub(super) env: EnvMap,
    pub(super) shadow: wgpu::Texture,
    pub(super) local_shadow: wgpu::Texture,
    /// A `ViewportFrame`'s parts are drawn with no shadows at all, so this
    /// is a single unread texel like `local_shadow` above, the frame bind
    /// group still has to point somewhere.
    pub(super) point_shadow: wgpu::Texture,
    pub(super) point_faces: wgpu::Buffer,
    /// One colour texel where the scene pass would bind its refraction
    /// copy: a `ViewportFrame` draws no glass through it, but the frame
    /// group still needs a view of the right format.
    pub(super) refraction: wgpu::Texture,
    /// One texel where the scene binds its sky grid: a frame's lighting
    /// uniform leaves the grid off, so it is never read.
    pub(super) sky_grid: wgpu::Texture,
    pub(super) shadow_sampler: wgpu::Sampler,
    pub(super) lights: wgpu::Buffer,
    pub(super) light_shadows: wgpu::Buffer,
}

impl StandIns {
    pub(super) fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        quality: &QualityProfile,
    ) -> Self {
        let depth = |label, layers| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: layers,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: DEPTH_FORMAT,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
        };
        StandIns {
            // No sky: the one grey texel a scene without a `Sky` gets, never
            // sampled here anyway with both environment scales at 0.
            env: EnvMap::new(device, queue, None, quality),
            shadow: depth("rbxview viewport frame shadow stand-in", 1),
            local_shadow: depth(
                "rbxview viewport frame local shadow stand-in",
                crate::gpu::array_layers(device, 1),
            ),
            point_shadow: depth(
                "rbxview viewport frame point shadow stand-in",
                crate::gpu::array_layers(device, 1),
            ),
            point_faces: shadow::point::faces_stand_in(device),
            refraction: device.create_texture(&wgpu::TextureDescriptor {
                label: Some("rbxview viewport frame refraction stand-in"),
                size: wgpu::Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: HDR_FORMAT,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            }),
            sky_grid: device.create_texture(&wgpu::TextureDescriptor {
                label: Some("rbxview viewport frame sky grid stand-in"),
                size: wgpu::Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D3,
                format: wgpu::TextureFormat::Rg8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            }),
            shadow_sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("rbxview viewport frame shadow stand-in"),
                compare: Some(wgpu::CompareFunction::LessEqual),
                ..Default::default()
            }),
            lights: local_lights_buffer(device, &[]),
            light_shadows: shadow::local::buffer(device, 0),
        }
    }
}

/// The frame's three lighting properties as the shading model reads them,
/// with everything else it could do switched off: one lamp at `light` and
/// no fill, no shadow, no sky, no fog, unit exposure.
pub(super) fn lighting_of(viewport: &GuiViewport) -> Lighting {
    Lighting {
        sun_direction: viewport.light,
        sun_color: Vec3::from(viewport.light_color),
        fill_color: Vec3::ZERO,
        ambient: Vec3::from(viewport.ambient),
        indoor_ambient: Vec3::from(viewport.ambient),
        exposure: 1.0,
        environment_diffuse: 0.0,
        environment_specular: 0.0,
        global_shadows: false,
        voxel_locals: false,
        shadow_softness: 0.0,
        fog: Fog::Linear {
            color: Vec3::ZERO,
            start: NO_FOG,
            end: NO_FOG,
        },
        sky_tint: Vec3::ONE,
        star_fade: 0.0,
        ..Lighting::default()
    }
}
