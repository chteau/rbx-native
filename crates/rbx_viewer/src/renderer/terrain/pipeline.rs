//! The terrain's own pipeline (`terrain.wgsl`): its vertex format, which
//! carries each vertex's material blend, and the per-material table the
//! shader looks the blend's materials up in.

use bytemuck::{Pod, Zeroable};
use rbx_terrain::mesh::Blend;
use rbx_terrain::Material;

use super::super::lean;
use super::super::pipeline::{self, Surface, Target, TERRAIN_SHADER};
use crate::scene::Slot;

/// One entry per terrain material slot.
pub(super) const MATERIALS: usize = Material::SLOTS;

#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub(super) struct TerrainVertex {
    position: [f32; 3],
    normal: [f32; 3],
    /// Material slots, indices into the table, then 1 for a vertex lit by the
    /// flat triangles around it and not by its normal.
    materials: [u8; 4],
    weights: [f32; 3],
}

impl TerrainVertex {
    pub(super) fn new(position: [f32; 3], normal: [f32; 3], blend: &Blend) -> Self {
        let [a, b, c] = blend.materials.map(Material::slot);
        TerrainVertex {
            position,
            normal,
            materials: [a, b, c, blend.faceted.into()],
            weights: blend.weights,
        }
    }
}

const ATTRIBUTES: [wgpu::VertexAttribute; 4] = wgpu::vertex_attr_array![
    0 => Float32x3,
    1 => Float32x3,
    2 => Uint8x4,
    3 => Float32x3,
];

/// `TERRAIN_GRASSY` in `terrain.wgsl`: grass grows on it.
const GRASSY: u32 = 1 << 31;

/// `TerrainMaterial` in `terrain.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Pod, Zeroable)]
pub(super) struct MaterialRaw {
    tint: [f32; 4],
    slot: [u32; 4],
}

impl MaterialRaw {
    /// `faces` are the top's, the sides' and the underside's. The shading
    /// kind and the size of a tile are the top's for all three, as no pack
    /// has them differ.
    pub(super) fn new(tint: [f32; 3], faces: [Slot; 3], grassy: bool) -> Self {
        let [top, side, bottom] = faces;
        let grassy = if grassy { GRASSY } else { 0 };
        MaterialRaw {
            tint: [tint[0], tint[1], tint[2], top.studs_per_tile],
            slot: [top.layer, top.shading(), side.layer, bottom.layer | grassy],
        }
    }
}

pub(super) fn table_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("rbxview terrain materials"),
        // The materials' table, and the look of the grass on them.
        entries: &[0, 1].map(|binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }),
    })
}

pub(super) fn build(
    device: &wgpu::Device,
    target: Target,
    (frame, materials, table): (
        &wgpu::BindGroupLayout,
        &wgpu::BindGroupLayout,
        &wgpu::BindGroupLayout,
    ),
) -> wgpu::RenderPipeline {
    let layouts = [Some(frame), Some(materials), Some(table)];
    let buffers = [Some(wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<TerrainVertex>() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &ATTRIBUTES,
    })];
    // Culled: the mesher winds every triangle out of the solid side.
    pipeline::surface(
        device,
        target,
        &Surface {
            lean: Some(lean::TERRAIN),
            ..Surface::new("rbxview terrain", TERRAIN_SHADER, &layouts, &buffers)
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    // Nothing ties the WGSL structs to these, so their sizes are pinned here:
    // a uniform array's stride and the vertex stride must match byte for byte.
    #[test]
    fn the_gpu_records_have_the_sizes_the_shader_reads() {
        assert_eq!(std::mem::size_of::<MaterialRaw>(), 32);
        assert_eq!(std::mem::size_of::<TerrainVertex>(), 40);
        assert!(TERRAIN_SHADER.contains("array<TerrainMaterial, 64>"));
        assert_eq!(MATERIALS, 64);
    }
}
