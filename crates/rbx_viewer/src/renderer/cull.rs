//! The main pass's own visibility test, and turning any per-instance
//! visibility test into the contiguous index ranges a draw call can skip.
//!
//! An instance buffer's order never changes just because the camera moved,
//! `shaped::Shaped` and `shadow::casters` both keep a fixed offset per
//! instance so a single Properties edit can patch straight into the buffer
//! (see their own `patch`), so culling has to omit whole runs of the
//! *existing* order rather than reorder it.

use std::ops::Range;

use glam::Vec3;
use rbx_assets::AssetRef;

use crate::camera::Frustum;
use crate::hash::FastMap;
use crate::scene::{of_box, Resolved, ResolvedInstance};

/// One world-space bounding sphere (center, radius), what every cull test
/// here checks a drawable against.
pub(super) type Sphere = (Vec3, f32);

/// A sphere no test ever culls: for what may be anywhere at all.
pub(super) const EVERYWHERE: Sphere = (Vec3::ZERO, f32::INFINITY);

/// Each mesh asset's own box, in its own units, worked out once per mesh
/// rather than once per instance drawing it.
#[derive(Default)]
pub(super) struct Extents(FastMap<AssetRef, Option<(Vec3, Vec3)>>);

impl Extents {
    pub(super) fn forget(&mut self, meshes: &[AssetRef]) {
        for mesh in meshes {
            self.0.remove(mesh);
        }
    }

    fn measure(resolved: &Resolved, mesh: &AssetRef) -> Option<(Vec3, Vec3)> {
        let mesh = resolved.meshes.get(mesh)?;
        let mut points = mesh
            .vertices
            .iter()
            .map(|vertex| Vec3::from(vertex.position));
        let first = points.next()?;
        Some(points.fold((first, first), |(min, max), point| {
            (min.min(point), max.max(point))
        }))
    }

    /// Where `instance` can draw, in world space.
    ///
    /// A rig's part is posed every frame, by bones that can carry its
    /// vertices anywhere, and its mesh keeps its rest pose's box (see
    /// `pick::Meshes::drawn`): never culled. Nor is an instance whose
    /// matrix is not finite, which no box could be trusted to hold.
    pub(super) fn sphere(&mut self, resolved: &Resolved, instance: &ResolvedInstance) -> Sphere {
        if resolved.rigs.contains_key(&instance.referent) {
            return EVERYWHERE;
        }
        let extent = match self.0.get(&instance.mesh) {
            Some(extent) => *extent,
            None => {
                let extent = Self::measure(resolved, &instance.mesh);
                self.0.insert(instance.mesh.clone(), extent);
                extent
            }
        };
        let Some((min, max)) = extent else {
            return EVERYWHERE;
        };
        let bounds = of_box(instance.model, min, max);
        let (center, radius) = (bounds.center(), bounds.radius());
        if center.is_finite() && radius.is_finite() {
            (center, radius)
        } else {
            EVERYWHERE
        }
    }
}

/// The main pass's own visibility test: the camera's tight view frustum plus
/// its quality level's own render distance.
///
/// Deliberately not what the shadow pass culls its casters against (see
/// `super::shadow::fit::Fit::visible`), a caster just outside this test can
/// still need to land a shadow inside it, which is exactly the regression
/// this split exists to avoid.
pub(super) struct MainCull<'a> {
    frustum: &'a Frustum,
    eye: Vec3,
    max_distance: f32,
}

impl<'a> MainCull<'a> {
    pub(super) fn new(frustum: &'a Frustum, eye: Vec3, max_distance: f32) -> Self {
        MainCull {
            frustum,
            eye,
            max_distance,
        }
    }

    pub(super) fn eye(&self) -> Vec3 {
        self.eye
    }

    /// Whether a bounding sphere is worth drawing this frame: within the
    /// frustum, and not entirely past the render distance, the way Roblox
    /// drops whole parts there.
    pub(super) fn visible(&self, center: Vec3, radius: f32) -> bool {
        self.near_enough(center, radius) && self.frustum.visible(center, radius)
    }

    /// The other half of [`MainCull::visible`], for what draws at any
    /// distance.
    pub(super) fn in_view(&self, center: Vec3, radius: f32) -> bool {
        self.frustum.visible(center, radius)
    }

    /// The distance half of [`MainCull::visible`], which an infinite
    /// `max_distance` (the top quality band) skips.
    pub(super) fn near_enough(&self, center: Vec3, radius: f32) -> bool {
        !self.max_distance.is_finite() || self.eye.distance(center) - radius < self.max_distance
    }
}

/// How many triangles off the view are worth drawing to save a draw call.
/// The GPU clips a hundred in no time at all, while the call is checked,
/// tracked and encoded on the CPU, for every map as well as for the view.
const SPARE_TRIANGLES: u32 = 128;

/// `runs` with those a few instances apart joined over the gap, for a mesh
/// of `indices` indices. `clipped` says whether an instance that was culled
/// may be drawn all the same: one off the view lands on no pixel, one past
/// the render distance would.
pub(super) fn bridged(
    mut runs: Vec<Range<u32>>,
    indices: u32,
    clipped: impl Fn(u32) -> bool,
) -> Vec<Range<u32>> {
    let spare = SPARE_TRIANGLES / (indices / 3).max(1);
    runs.dedup_by(|run, last| {
        let gap = last.end..run.start;
        let join = gap.len() as u32 <= spare && gap.clone().all(&clipped);
        if join {
            last.end = run.end;
        }
        join
    });
    runs
}

/// The maximal runs of `visible` over `0..len`, in the order they already sit
/// in. Empty when nothing is visible; one range spanning everything when it
/// all is. A run of any length costs one draw call; the worst case
/// (visibility alternating every instance) costs as many draw calls as there
/// are visible instances, exactly like drawing them one at a time would, but
/// never more than that.
pub(super) fn visible_runs(len: u32, mut visible: impl FnMut(u32) -> bool) -> Vec<Range<u32>> {
    let mut runs = Vec::new();
    let mut start: Option<u32> = None;
    for index in 0..len {
        if visible(index) {
            start.get_or_insert(index);
        } else if let Some(from) = start.take() {
            runs.push(from..index);
        }
    }
    if let Some(from) = start {
        runs.push(from..len);
    }
    runs
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;
    use crate::scene::tests_support::bounds_from;

    #[test]
    fn nothing_visible_is_no_runs_at_all() {
        assert_eq!(visible_runs(4, |_| false), Vec::<Range<u32>>::new());
    }

    #[test]
    fn everything_visible_is_one_run() {
        assert_eq!(visible_runs(4, |_| true), vec![0..4]);
    }

    #[test]
    fn alternating_visibility_splits_into_single_instance_runs() {
        assert_eq!(visible_runs(4, |i| i % 2 == 0), vec![0..1, 2..3]);
    }

    #[test]
    fn a_visible_stretch_in_the_middle_is_one_run() {
        assert_eq!(visible_runs(5, |i| (1..4).contains(&i)), vec![1..4]);
    }

    #[test]
    fn runs_are_joined_over_a_gap_too_small_to_matter() {
        let runs = || vec![0..2, 5..6, 7..9, 40..41];
        // Twelve triangles each: ten of them may be drawn for nothing.
        assert_eq!(bridged(runs(), 36, |_| true), vec![0..9, 40..41]);
        assert_eq!(bridged(runs(), 36, |at| at != 3), vec![0..2, 5..9, 40..41]);
        assert_eq!(bridged(runs(), 6000, |_| true), runs());
        assert_eq!(bridged(Vec::new(), 36, |_| true), Vec::new());
    }

    #[test]
    fn a_part_past_the_render_distance_is_no_gap_to_draw_over() {
        let camera = crate::camera::Camera::framing(&bounds_from(Vec3::ZERO, Vec3::ONE));
        let pose = crate::camera::Pose {
            position: Vec3::ZERO,
            yaw: 0.0,
            pitch: 0.0,
            fov_degrees: 70.0,
            ortho_scale: 20.0,
        };
        let frustum = Frustum::new(&camera, crate::camera::Viewpoint::Free(pose), 1.0);
        let cull = MainCull::new(&frustum, Vec3::ZERO, 100.0);
        let far = Vec3::new(0.0, 0.0, -200.0);
        assert!(!cull.visible(far, 1.0) && !cull.near_enough(far, 1.0));
        let behind = Vec3::new(0.0, 0.0, 50.0);
        assert!(!cull.visible(behind, 1.0) && cull.near_enough(behind, 1.0));
        assert!(cull.in_view(far, 1.0) && !cull.in_view(behind, 1.0));
    }

    fn resolved(mesh: Vec<[f32; 3]>, model: glam::Mat4) -> (Resolved, ResolvedInstance) {
        let asset = AssetRef::Id(1);
        let vertex = |position| rbx_mesh::Vertex {
            position,
            normal: [0.0; 3],
            uv: [0.0; 2],
            color: [255; 4],
        };
        let mesh = rbx_mesh::Mesh {
            version: (2, 0),
            vertices: mesh.into_iter().map(vertex).collect(),
            indices: Vec::new(),
            lods: Vec::new(),
            bounds: rbx_mesh::Aabb {
                min: [0.0; 3],
                max: [0.0; 3],
            },
        };
        let instance = ResolvedInstance {
            referent: rbx_dom::Ref::new(1),
            mesh: asset.clone(),
            material: crate::scene::Slot::plastic(),
            texture: None,
            appearance: None,
            model,
            color: [1.0; 3],
            alpha: 1.0,
            reflectance: 0.0,
            casts_shadow: true,
            isolated_out: false,
        };
        let mut resolved = Resolved::default();
        resolved.meshes = HashMap::from([(asset, std::sync::Arc::new(mesh.into()))]);
        (resolved, instance)
    }

    #[test]
    fn a_mesh_instance_s_sphere_holds_every_vertex_where_it_is_drawn() {
        let model = glam::Mat4::from_scale_rotation_translation(
            Vec3::new(2.0, 0.5, 3.0),
            glam::Quat::from_rotation_y(0.7),
            Vec3::new(40.0, -3.0, 9.0),
        );
        let vertices = vec![[1.0, 2.0, 3.0], [-4.0, 0.5, 1.0], [0.0, -1.0, -2.0]];
        let (resolved, instance) = resolved(vertices.clone(), model);
        let (center, radius) = Extents::default().sphere(&resolved, &instance);
        for vertex in vertices {
            let world = model.transform_point3(Vec3::from(vertex));
            assert!(world.distance(center) <= radius + 1e-4, "{world} outside");
        }
        assert!(radius < 20.0, "and stays tight enough to cull: {radius}");
    }

    #[test]
    fn a_mesh_without_vertices_or_a_broken_matrix_is_never_culled() {
        let (empty, instance) = resolved(Vec::new(), glam::Mat4::IDENTITY);
        assert_eq!(Extents::default().sphere(&empty, &instance), EVERYWHERE);
        let (resolved, instance) =
            resolved(vec![[0.0; 3]], glam::Mat4::from_cols_array(&[f32::NAN; 16]));
        assert_eq!(Extents::default().sphere(&resolved, &instance), EVERYWHERE);
    }

    #[test]
    fn zero_length_has_no_runs() {
        assert_eq!(visible_runs(0, |_| true), Vec::<Range<u32>>::new());
    }
}
