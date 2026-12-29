//! The second pass: `Decal` and `Texture` images projected back onto the very
//! surfaces they are pinned to, one instanced draw per (image, shape) pair.

mod meshes;

use crate::hash::FastSet;
use std::collections::HashMap;
use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use rbx_assets::AssetRef;

use super::cull::{bridged, MainCull, Sphere, EVERYWHERE};
use super::geometry::Meshes;
use super::lean;
use super::mesh::Vertex;
use super::pipeline::{self, Surface, Target, DECAL_SHADER};
use super::slots::keyed::Keyed;
use super::slots::Roster;
use super::texture::{self, Pending};
use crate::assets::Image;
use crate::quality::QualityProfile;
use crate::scene::{of_transform, Resolved, ShapeKind};
use crate::textures::{FaceId, FaceInstance, Group};
use meshes::DecalMeshes;

/// A single opaque white texel, uploaded synchronously for every slot before
/// [`Textured::new`] returns, so a batch always has something valid to bind
/// even before its real image's turn in [`Textured::upload_pending`] comes
/// up. 1x1, with no mip chain beyond itself, so seeding every slot with one
/// costs nothing like the burst this module spreads out.
fn placeholder_image() -> Image {
    Image {
        width: 1,
        height: 1,
        pixels: vec![255, 255, 255, 255],
    }
}

/// Which of the previous scene's uploads each of `groups` can take over, by
/// slot: `Some(old)` where slot `old` held the very same asset's real image,
/// `None` where the group needs a placeholder and a deferred upload of its
/// own. `still_pending` names the old slots whose real image never got its
/// turn in [`Textured::upload_pending`], what they hold is the placeholder,
/// not the asset, so they are not worth taking over.
fn reuse_plan(
    previous: &[ImageKey],
    still_pending: &[usize],
    groups: &[Group],
) -> Vec<Option<usize>> {
    let still_pending: FastSet<usize> = still_pending.iter().copied().collect();
    // `or_insert`: a key never sits in two slots (see `Decor::assemble`),
    // but were it to, the first is the one a linear search would have found.
    let mut slot_of: HashMap<&ImageKey, usize> = HashMap::new();
    for (slot, key) in previous.iter().enumerate() {
        slot_of.entry(key).or_insert(slot);
    }
    groups
        .iter()
        .map(|group| {
            slot_of
                .get(&key_of(group))
                .copied()
                .filter(|slot| !still_pending.contains(slot))
        })
        .collect()
}

/// What a slot holds: an image, and whether it is sampled
/// `ResampleMode.Pixelated` (the sampler is part of the bind group).
type ImageKey = (AssetRef, bool);

fn key_of(group: &Group) -> ImageKey {
    (group.reference.clone(), group.pixelated)
}

/// The filtered sampler and the pixelated one, in that order, indexed by a
/// slot's [`ImageKey`] flag.
fn samplers(device: &wgpu::Device, quality: &QualityProfile) -> [wgpu::Sampler; 2] {
    // Repeat, because a Texture's whole point is tiling past its own edges.
    let address = wgpu::AddressMode::Repeat;
    [
        texture::sampler(device, address, quality.anisotropy),
        texture::pixelated_sampler(device, address),
    ]
}

const INSTANCES_LABEL: &str = "rbxview decal instances";

const INSTANCE_ATTRIBUTES: [wgpu::VertexAttribute; 14] = wgpu::vertex_attr_array![
    2 => Float32x4,
    3 => Float32x4,
    4 => Float32x4,
    5 => Float32x4,
    6 => Float32x3,
    7 => Float32x3,
    8 => Float32x3,
    9 => Float32x4,
    10 => Float32x4,
    11 => Uint32,
    12 => Float32x4,
    13 => Float32x4,
    14 => Float32x4,
    15 => Float32x4,
];

/// Depth bias to eliminate z-fighting between a decal and the surface it is
/// projected on, which are the same geometry drawn twice: the constant bias moves
/// the decal closer by a fixed depth-buffer step count, and the slope bias scales
/// with surface angle so small parts and huge baseplates behave alike.
///
/// Positive, not negative: reversed-Z (see camera.rs) makes closer mean a *bigger*
/// depth value, so pushing a decal toward the camera means adding to its depth
/// instead of subtracting from it.
const DEPTH_BIAS: wgpu::DepthBiasState = wgpu::DepthBiasState {
    constant: 16,
    slope_scale: 2.0,
    clamp: 0.0,
};

/// One face instance on the GPU: where the part stands, and how the image is
/// projected onto it, see `textured.wgsl` for how a fragment turns this into a
/// UV, and [`crate::textures::Projection`] for the projection itself.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct DecalRaw {
    model: [[f32; 4]; 4],
    face_normal: [f32; 3],
    u_axis: [f32; 3],
    v_axis: [f32; 3],
    uv_transform: [f32; 4],
    tint: [f32; 4],
    /// 1 on a wedge, whose slope belongs to the Front face however its normal
    /// classifies, the shader has no other way to tell one mesh from another.
    wedge: u32,
    /// From the drawn mesh's coordinates into the part's unit box: the
    /// identity on a unit shape, [`crate::textures::MeshFace::to_unit`] on a
    /// real mesh.
    to_unit: [[f32; 4]; 4],
}

impl DecalRaw {
    fn new(face: &FaceInstance) -> Self {
        let projection = &face.projection;
        DecalRaw {
            model: face.model.to_cols_array_2d(),
            face_normal: projection.normal.to_array(),
            u_axis: projection.u.to_array(),
            v_axis: projection.v.to_array(),
            uv_transform: [
                projection.uv_scale[0],
                projection.uv_scale[1],
                projection.uv_offset[0],
                projection.uv_offset[1],
            ],
            tint: [face.tint[0], face.tint[1], face.tint[2], face.alpha],
            wedge: u32::from(face.mesh.is_none() && face.kind == ShapeKind::Wedge),
            to_unit: face
                .mesh
                .map_or(glam::Mat4::IDENTITY, |mesh| mesh.to_unit)
                .to_cols_array_2d(),
        }
    }

    const fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<DecalRaw>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &INSTANCE_ATTRIBUTES,
        }
    }
}

/// What a face is drawn on: a unit shape, or a real mesh by
/// [`crate::textures::MeshFace::key`].
#[derive(Debug, Clone, Copy, PartialEq)]
enum Shape {
    Unit(ShapeKind),
    Mesh(u64),
}

impl Shape {
    fn of(face: &FaceInstance) -> Self {
        face.mesh
            .map_or(Shape::Unit(face.kind), |mesh| Shape::Mesh(mesh.key))
    }
}

/// One pass's batches, keyed by (image slot, shape), the same key a
/// [`DecalRaw`] instance is grouped by in [`add_batches`], with the
/// referent index [`Textured::sync`] moves a single edited instance through.
type Batches = Keyed<(usize, Shape), (), DecalRaw, Sphere, FaceId>;

/// Where `face` can draw. A unit shape fills no more than its part's box; a
/// real mesh is only known by its key here, so it is never culled.
fn sphere(face: &FaceInstance) -> Sphere {
    if face.mesh.is_some() {
        return EVERYWHERE;
    }
    let extent = of_transform(face.model);
    let (center, radius) = (extent.center(), extent.radius());
    if center.is_finite() && radius.is_finite() {
        (center, radius)
    } else {
        EVERYWHERE
    }
}

/// Both textured passes and the GPU state they draw from.
pub(super) struct Textured {
    opaque_pipeline: wgpu::RenderPipeline,
    blended_pipeline: wgpu::RenderPipeline,
    /// The images themselves, kept beside the bind groups that view them so a
    /// quality level can re-view them without re-uploading (see
    /// [`Textured::set_quality`]).
    uploads: Vec<texture::Uploaded>,
    image_layout: wgpu::BindGroupLayout,
    images: Vec<wgpu::BindGroup>,
    /// Whether each image (by the same slot as `images`) carries any
    /// transparent pixels at all, [`Textured::sync`]'s own copy of the test
    /// [`Group`]'s own image answered once at load time, so a patched
    /// instance sorts into the same pass a full reload would put it in
    /// without needing the decoded image kept around just to ask again.
    image_alpha: Vec<bool>,
    /// Real images [`Textured::rebuild`] hasn't uploaded to their slot yet,
    /// each tagged with which one it belongs to, see
    /// [`Textured::upload_pending`].
    pending: Pending<(usize, Arc<Image>)>,
    /// Which asset each slot's image is and how it is sampled, so a scene
    /// rebuild can take an upload over from the slot the previous scene held
    /// it in (see [`Textured::rebuild`]) rather than decode and upload it
    /// again.
    references: Vec<ImageKey>,
    opaque: Batches,
    blended: Batches,
    meshes: DecalMeshes,
}

impl Textured {
    pub(super) fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: Target,
        view_projection: &wgpu::BindGroupLayout,
        groups: &[Group],
        quality: &QualityProfile,
        resolved: &Resolved,
    ) -> Self {
        let image_layout = texture::layout(device);
        let layouts = [Some(view_projection), Some(&image_layout)];
        let mut textured = Textured {
            opaque_pipeline: create(device, target, &layouts, false),
            blended_pipeline: create(device, target, &layouts, true),
            uploads: Vec::new(),
            image_layout,
            images: Vec::new(),
            image_alpha: Vec::new(),
            pending: Pending::new([]),
            references: Vec::new(),
            opaque: Keyed::new(INSTANCES_LABEL),
            blended: Keyed::new(INSTANCES_LABEL),
            meshes: DecalMeshes::default(),
        };
        textured.rebuild(device, queue, groups, quality, resolved);
        textured
    }

    /// Replaces every batch with `groups`' face instances, keeping the
    /// pipelines and, wherever a group's asset was already uploaded for the
    /// previous scene, that upload, slot by slot, so `images[i]` is still
    /// `groups[i]`'s image afterwards, whatever slot it sat in before.
    ///
    /// A group whose asset is new (or whose upload was still queued, and so
    /// only ever held the placeholder) gets a cheap placeholder up front
    /// rather than its real image: the real ones are decoded, full-size
    /// textures that can number in the dozens for one place, and uploading
    /// all of them here is exactly the load-time burst this module exists to
    /// spread across frames instead (see [`Textured::upload_pending`]).
    pub(super) fn rebuild(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        groups: &[Group],
        quality: &QualityProfile,
        resolved: &Resolved,
    ) {
        let keys = groups
            .iter()
            .flat_map(|group| group.opaque.iter().chain(&group.blended))
            .filter_map(|face| Some(face.mesh?.key))
            .collect();
        self.meshes.rebuild(device, &keys, resolved);
        let samplers = samplers(device, quality);
        let previous = std::mem::take(&mut self.references);
        let still_pending: Vec<usize> = self
            .pending
            .take(usize::MAX, |_| 1)
            .into_iter()
            .map(|(slot, _)| slot)
            .collect();
        let plan = reuse_plan(&previous, &still_pending, groups);
        let mut held: Vec<Option<(texture::Uploaded, wgpu::BindGroup, bool)>> =
            std::mem::take(&mut self.uploads)
                .into_iter()
                .zip(std::mem::take(&mut self.images))
                .zip(std::mem::take(&mut self.image_alpha))
                .map(|((upload, image), alpha)| Some((upload, image, alpha)))
                .collect();

        let placeholder = placeholder_image();
        let mut pending = Vec::new();
        let mut opaque = Keyed::new(INSTANCES_LABEL);
        let mut blended = Keyed::new(INSTANCES_LABEL);
        for (slot, (group, reuse)) in groups.iter().zip(plan).enumerate() {
            match reuse.and_then(|old| held[old].take()) {
                Some((upload, image, alpha)) => {
                    self.uploads.push(upload);
                    self.images.push(image);
                    self.image_alpha.push(alpha);
                }
                None => {
                    let upload = texture::Uploaded::color(device, queue, &placeholder);
                    self.images.push(upload.bind(
                        device,
                        &self.image_layout,
                        &samplers[usize::from(group.pixelated)],
                        quality.texture_max_size,
                    ));
                    self.image_alpha.push(group.image.has_alpha());
                    self.uploads.push(upload);
                    pending.push((slot, group.image.clone()));
                }
            }
            self.references.push(key_of(group));
            add_batches(device, &mut opaque, slot, &group.opaque);
            add_batches(device, &mut blended, slot, &group.blended);
        }

        self.pending = Pending::new(pending);
        self.opaque = opaque;
        self.blended = blended;
    }

    /// Whether images are still queued for [`Textured::upload_pending`],
    /// which only uploads a few per frame.
    pub(super) fn has_pending(&self) -> bool {
        !self.pending.is_empty()
    }

    /// Uploads up to `budget` of the real images [`Textured::rebuild`] deferred,
    /// replacing that slot's placeholder bind group with the real one,
    /// called once per drawn frame (see `Renderer::draw`) with a bounded
    /// budget so a place with many textures spreads their GPU upload cost
    /// across the frames after load instead of paying for all of them before
    /// the first one. Pass [`usize::MAX`] to finish every remaining upload
    /// at once, for a caller with no next frame to spread the rest across
    /// (the single-shot `--screenshot` path, see `Renderer::finish_loading`).
    pub(super) fn upload_pending(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        quality: &QualityProfile,
        budget: usize,
    ) {
        if self.pending.is_empty() {
            return;
        }
        let samplers = samplers(device, quality);
        let texels = |(_, image): &(usize, Arc<Image>)| (image.width * image.height) as usize;
        for (slot, image) in self.pending.take(budget, texels) {
            let upload = texture::Uploaded::color(device, queue, &image);
            self.images[slot] = upload.bind(
                device,
                &self.image_layout,
                &samplers[usize::from(self.references[slot].1)],
                quality.texture_max_size,
            );
            self.uploads[slot] = upload;
        }
    }

    /// Brings both passes in line with one `Decal`/`Texture` instance: its
    /// projection rewritten in place if its (image, shape) batch is
    /// unchanged, moved to the batch it belongs in now, or added if this
    /// renderer never drew the instance, a decal just inserted, or one
    /// whose part just moved into `Workspace`. The image slot is looked up
    /// by `reference`, the asset the face names *now*, so a `Texture`
    /// property pointed at another image the place already uses lands in
    /// that image's batch rather than staying in the old one.
    ///
    /// `false` when `reference` is an image this renderer never uploaded,
    /// which only a full reload fetches and decodes. A slot whose real
    /// image is still queued (see [`Textured::upload_pending`]) is fine:
    /// the face draws the placeholder until that upload's turn, the same
    /// as it would after a rebuild.
    pub(super) fn sync(
        &mut self,
        device: &wgpu::Device,
        reference: &AssetRef,
        face: &FaceInstance,
        resolved: &Resolved,
    ) -> bool {
        let Some(image) = self
            .references
            .iter()
            .position(|(held, pixelated)| held == reference && *pixelated == face.pixelated)
        else {
            return false;
        };
        if let Some(mesh) = face.mesh {
            if !self.meshes.ensure(device, mesh.key, resolved) {
                return false;
            }
        }

        let key = (image, Shape::of(face));
        let wanted = Some((key, DecalRaw::new(face), sphere(face)));
        if face.alpha >= 1.0 && !self.image_alpha[image] {
            self.blended.remove(face.id());
            self.opaque.sync(device, face.id(), wanted, |_| Some(()))
        } else {
            self.opaque.remove(face.id());
            self.blended.sync(device, face.id(), wanted, |_| Some(()))
        }
    }

    #[cfg(test)]
    pub(super) fn records(&self) -> Vec<String> {
        [self.opaque.records(), self.blended.records()].concat()
    }

    /// [`Textured::sync`] for a face that only went along with its part,
    /// which leaves it in the batch it is in. `false` where it is in none:
    /// its image never came, or was not asked for yet.
    pub(super) fn moved(&mut self, face: &FaceInstance) -> bool {
        let (raw, sphere) = (DecalRaw::new(face), sphere(face));
        self.opaque.rewrite(face.id(), raw, sphere) || self.blended.rewrite(face.id(), raw, sphere)
    }

    /// Makes room for an image no face was drawn with yet, so
    /// [`Textured::sync`] finds it. Its texels wait their turn like a
    /// rebuild's.
    pub(super) fn hold(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        (reference, pixelated): (&AssetRef, bool),
        image: &Arc<Image>,
        quality: &QualityProfile,
    ) {
        let key = (reference.clone(), pixelated);
        if self.references.contains(&key) {
            return;
        }
        let upload = texture::Uploaded::color(device, queue, &placeholder_image());
        self.images.push(upload.bind(
            device,
            &self.image_layout,
            &samplers(device, quality)[usize::from(pixelated)],
            quality.texture_max_size,
        ));
        self.uploads.push(upload);
        self.image_alpha.push(image.has_alpha());
        self.references.push(key);
        self.pending
            .push((self.references.len() - 1, image.clone()));
    }

    /// The decals' own copies of `meshes` no longer hold their shape.
    pub(super) fn forget_meshes(&mut self, meshes: &[AssetRef]) {
        self.meshes.forget(meshes);
    }

    /// Takes one `Decal`/`Texture` out of whichever pass holds it; a no-op
    /// for a referent neither does.
    pub(super) fn remove(&mut self, face: FaceId) {
        self.opaque.remove(face);
        self.blended.remove(face);
    }

    #[cfg(test)]
    pub(super) fn holds(&self, face: FaceId) -> bool {
        self.opaque.holds(face) || self.blended.holds(face)
    }

    /// Uploads what the edits since the last frame owe both passes' buffers
    /// see `slots::Slots::flush`.
    pub(super) fn flush(&mut self, owed: &mut super::slots::Gather) {
        self.opaque.flush(owed);
        self.blended.flush(owed);
    }

    /// Re-views every decal at the new texture cap and anisotropy: one bind
    /// group per image, with nothing decoded or uploaded again.
    pub(super) fn set_quality(&mut self, device: &wgpu::Device, quality: &QualityProfile) {
        let samplers = samplers(device, quality);
        self.images = self
            .uploads
            .iter()
            .zip(&self.references)
            .map(|(upload, (_, pixelated))| {
                upload.bind(
                    device,
                    &self.image_layout,
                    &samplers[usize::from(*pixelated)],
                    quality.texture_max_size,
                )
            })
            .collect();
    }

    /// Rebuilds both pipelines for a new sample count, which is the one quality
    /// knob baked into them.
    pub(super) fn set_target(
        &mut self,
        device: &wgpu::Device,
        target: Target,
        view_projection: &wgpu::BindGroupLayout,
    ) {
        let layouts = [Some(view_projection), Some(&self.image_layout)];
        self.opaque_pipeline = create(device, target, &layouts, false);
        self.blended_pipeline = create(device, target, &layouts, true);
    }

    /// The opaque one and the blended one, for [`Textured::use_pipelines`].
    pub(super) fn pipelines(&self) -> [wgpu::RenderPipeline; 2] {
        [&self.opaque_pipeline, &self.blended_pipeline].map(Clone::clone)
    }

    pub(super) fn use_pipelines(&mut self, pipelines: [wgpu::RenderPipeline; 2]) {
        [self.opaque_pipeline, self.blended_pipeline] = pipelines;
    }

    pub(super) fn is_empty(&self) -> bool {
        !has_instances(&self.opaque) && !has_instances(&self.blended)
    }

    /// Draws the opaque face instances; call before anything translucent in the
    /// frame.
    pub(super) fn draw_opaque(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        meshes: &Meshes,
        cull: &MainCull<'_>,
    ) {
        self.draw(pass, meshes, cull, &self.opaque_pipeline, &self.opaque);
    }

    /// Whether [`Textured::draw_blended`] would draw anything.
    pub(super) fn blends_in_view(&self, cull: &MainCull<'_>) -> bool {
        self.blended.groups().iter().any(|group| {
            let runs = group
                .slots
                .visible_runs(|at, radius| cull.in_view(at, radius));
            !runs.is_empty()
        })
    }

    /// Draws the translucent face instances with the depth buffer read-only, so
    /// they blend over whatever is already there in whichever order they come.
    pub(super) fn draw_blended(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        meshes: &Meshes,
        cull: &MainCull<'_>,
    ) {
        self.draw(pass, meshes, cull, &self.blended_pipeline, &self.blended);
    }

    /// Only what is in view: a place has a batch for every image on every
    /// shape it is on, and each is a bind group and a draw. Not by the render
    /// distance, which decals have never kept to.
    fn draw(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        meshes: &Meshes,
        cull: &MainCull<'_>,
        pipeline: &wgpu::RenderPipeline,
        batches: &Batches,
    ) {
        if !has_instances(batches) {
            return;
        }

        pass.set_pipeline(pipeline);
        for group in batches.groups() {
            let runs = group
                .slots
                .visible_runs(|at, radius| cull.in_view(at, radius));
            if runs.is_empty() {
                continue;
            }
            let (image, shape) = group.key;
            pass.set_bind_group(1, &self.images[image], &[]);
            pass.set_vertex_buffer(1, group.slots.buffer().slice(..));
            match shape {
                Shape::Unit(kind) => {
                    if let Some(mesh) = meshes.get(kind) {
                        mesh.draw_runs(pass, bridged(runs, mesh.index_count(), |_| true));
                    }
                }
                Shape::Mesh(key) => {
                    if let Some(mesh) = self.meshes.get(key) {
                        mesh.draw(pass, group.slots.count());
                    }
                }
            }
        }
    }
}

/// A batch an edit emptied is kept rather than dropped (see [`Keyed`]'s own
/// doc comment), so whether a pass has anything to draw at all needs a real
/// scan rather than `groups().is_empty()`.
fn has_instances(batches: &Batches) -> bool {
    batches.groups().iter().any(|group| group.slots.count() > 0)
}

/// A face as its batch takes it, with where it can draw.
type Placed = (FaceId, DecalRaw, Sphere);

/// Splits the face instances sharing one image into one batch per shape kind,
/// since each kind is a different mesh to instance.
fn add_batches(device: &wgpu::Device, batches: &mut Batches, image: usize, faces: &[FaceInstance]) {
    let mut grouped: Vec<(Shape, Vec<Placed>)> = Vec::new();
    for face in faces {
        let entry = (face.id(), DecalRaw::new(face), sphere(face));
        let shape = Shape::of(face);
        match grouped.iter_mut().find(|(known, _)| *known == shape) {
            Some((_, instances)) => instances.push(entry),
            None => grouped.push((shape, vec![entry])),
        }
    }

    for (kind, instances) in grouped {
        batches.add_group(device, (image, kind), (), Roster::from_iter(instances));
    }
}

const PREMULTIPLIED: wgpu::BlendState = wgpu::BlendState {
    color: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
        operation: wgpu::BlendOperation::Add,
    },
    alpha: wgpu::BlendComponent::OVER,
};

fn create(
    device: &wgpu::Device,
    target: Target,
    bind_group_layouts: &[Option<&wgpu::BindGroupLayout>],
    blended: bool,
) -> wgpu::RenderPipeline {
    let buffers = [
        Some(Vertex::layout_without_color()),
        Some(DecalRaw::layout()),
    ];

    pipeline::surface(
        device,
        target,
        &Surface {
            translucent: blended,
            // `textured.wgsl` hands back the mixed colour less what of the
            // part it keeps, so the target only scales by the coverage.
            blend: Some(PREMULTIPLIED),
            bias: DEPTH_BIAS,
            compare: wgpu::CompareFunction::GreaterEqual,
            lean: Some(lean::DECALS),
            ..Surface::new("rbxview decals", DECAL_SHADER, bind_group_layouts, &buffers)
        },
    )
}

#[cfg(test)]
#[path = "textured/tests.rs"]
mod tests;
