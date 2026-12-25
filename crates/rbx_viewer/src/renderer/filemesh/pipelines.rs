//! The three ways a file mesh can be skinned, and the pipeline set that draws
//! them. Each blend mode owns one such set, so a translucent mesh differs from
//! an opaque one only by its blend state.

use super::super::instance::InstanceRaw;
use super::super::lean::{self, Lean};
use super::super::mesh::Vertex as BoxVertex;
use super::super::pipeline::{
    self, Surface, Target, APPEARANCE_SHADER, BOX_SHADER, FILEMESH_SHADER,
};
use super::vertex::{AppearanceVertex, TexturedVertex};

/// What a batch samples, and therefore which pipeline and bind group 2 it needs.
///
/// Compared by a scene rebuild deciding whether a batch's converted vertex
/// buffers can be kept (see `FileMeshes::rebuild`): each skin reads its own
/// vertex format, so the same mesh under another skin is other bytes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Skin {
    /// The part's colour alone, shaded by its `BasePart.Material`.
    Plain,
    /// The mesh's own `TextureID`, as an index into the uploaded images.
    Image(usize),
    /// A `SurfaceAppearance` map set, as an index into the uploaded sets.
    Appearance(usize),
}

#[derive(Clone)]
pub(in crate::renderer) struct Pipelines {
    plain: wgpu::RenderPipeline,
    textured: wgpu::RenderPipeline,
    appearance: wgpu::RenderPipeline,
}

impl Pipelines {
    pub(super) fn get(&self, skin: Skin) -> &wgpu::RenderPipeline {
        match skin {
            Skin::Plain => &self.plain,
            Skin::Image(_) => &self.textured,
            Skin::Appearance(_) => &self.appearance,
        }
    }
}

/// Builds one set. `layouts` is the whole bind group table, frame, the
/// textured pass's image, materials, then the appearance set, from which each
/// variant keeps the groups it actually binds. `scene_depth`: whether a
/// translucent set reads the opaque scene's depth at group 3.
pub(super) fn build(
    device: &wgpu::Device,
    target: Target,
    layouts: &Layouts<'_>,
    translucent: bool,
    scene_depth: bool,
) -> Pipelines {
    // Each variant's own image is the *last* group, above the frame and
    // materials every surface shader shares: the plain layout is then a prefix
    // of the other two, so a batch drawn right after one of a different skin
    // never has a stale, incompatible set sitting under a group it reads,
    // see `pipeline::shape_pipelines`.
    let plain_layouts = [Some(layouts.frame), Some(layouts.materials)];
    let textured_layouts = [
        Some(layouts.frame),
        Some(layouts.materials),
        Some(layouts.image),
    ];
    let appearance_layouts = [
        Some(layouts.frame),
        Some(layouts.materials),
        Some(layouts.appearance),
    ];

    let plain_buffers = [Some(BoxVertex::layout()), Some(InstanceRaw::layout())];
    let textured_buffers = [
        Some(TexturedVertex::layout()),
        Some(InstanceRaw::layout_after_uv()),
    ];
    let appearance_buffers = [
        Some(AppearanceVertex::layout()),
        Some(InstanceRaw::layout_after_tangent()),
    ];

    let variant = |label,
                   shader,
                   lean: Option<Lean>,
                   layouts: &[Option<&wgpu::BindGroupLayout>],
                   buffers: &[_]| {
        pipeline::surface(
            device,
            target,
            &Surface {
                // No culling: see the module doc for why downloaded meshes keep
                // both faces.
                cull: None,
                translucent,
                scene_depth: translucent && scene_depth,
                // A blended mesh may be a ForceField, water or bent glass,
                // which only the full entry points know how to draw.
                lean: lean.filter(|_| !translucent),
                ..Surface::new(label, shader, layouts, buffers)
            },
        )
    };

    Pipelines {
        plain: variant(
            "rbxview filemesh (untextured)",
            BOX_SHADER,
            Some(lean::PARTS),
            &plain_layouts,
            &plain_buffers,
        ),
        textured: variant(
            "rbxview filemesh (textured)",
            FILEMESH_SHADER,
            Some(lean::FILEMESH),
            &textured_layouts,
            &textured_buffers,
        ),
        appearance: variant(
            "rbxview filemesh (surface appearance)",
            APPEARANCE_SHADER,
            None,
            &appearance_layouts,
            &appearance_buffers,
        ),
    }
}

/// The bind group layouts the three variants draw from.
pub(super) struct Layouts<'a> {
    pub(super) frame: &'a wgpu::BindGroupLayout,
    pub(super) image: &'a wgpu::BindGroupLayout,
    pub(super) materials: &'a wgpu::BindGroupLayout,
    pub(super) appearance: &'a wgpu::BindGroupLayout,
}
