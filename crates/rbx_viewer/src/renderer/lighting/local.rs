//! The local light storage buffer: [`crate::lighting::LocalLight`] packed the
//! way `lighting.wgsl` reads it.
//!
//! Written at `Renderer::new`, then again when an edit changes a light, or
//! when a level that cannot show every light has a different set of them
//! nearest the camera (see [`nearest`]).

use bytemuck::{Pod, Zeroable};
use glam::Vec3;

use crate::camera::Frustum;
use crate::gpu::BufferInit;
use crate::lighting::LocalLight;

/// One light, as four `vec4`s.
///
/// All-`vec4` for the same reason the lighting uniform is (see [`super`]): the
/// layout is then the same whatever alignment rules the backend applies, and the
/// two declarations cannot drift apart unnoticed.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, Pod, Zeroable)]
pub(super) struct LocalLightRaw {
    /// xyz: world position. w: `Range`, where the falloff reaches zero.
    position_range: [f32; 4],
    /// rgb: linear radiance. w: half the emitting face along its second axis.
    color_face: [f32; 4],
    /// xyz: unit cone axis, zero for a light that shines everywhere.
    /// w: cosine of the cone's half-angle.
    direction_cone: [f32; 4],
    /// x: cosine of the inner half-angle the edge is smoothed from, strictly
    /// greater than `direction_cone.w`. yzw: half the emitting face along its
    /// first axis, as a vector, its length is the extent, its direction the
    /// axis, which is what fits the face in four `vec4`s. Zero for a point
    /// source, which the shader then treats exactly as one.
    cone_face: [f32; 4],
}

impl LocalLightRaw {
    fn new(light: &LocalLight) -> Self {
        LocalLightRaw {
            position_range: [
                light.position.x,
                light.position.y,
                light.position.z,
                light.range,
            ],
            color_face: [light.color.x, light.color.y, light.color.z, light.face_v],
            direction_cone: [
                light.direction.x,
                light.direction.y,
                light.direction.z,
                light.cos_outer,
            ],
            cone_face: [
                light.cos_inner,
                light.face_u.x,
                light.face_u.y,
                light.face_u.z,
            ],
        }
    }
}

/// Never empty: wgpu refuses a zero-sized binding, and the shader reads the
/// light count off the lighting uniform rather than the buffer's length, so a
/// scene with no lights uploads one zeroed entry nothing ever looks at.
fn pack(lights: &[LocalLight]) -> Vec<LocalLightRaw> {
    let mut packed: Vec<LocalLightRaw> = lights.iter().map(LocalLightRaw::new).collect();
    if packed.is_empty() {
        packed.push(LocalLightRaw::default());
    }
    packed
}

/// Packs every light into one storage buffer.
pub(in crate::renderer) fn buffer(device: &wgpu::Device, lights: &[LocalLight]) -> wgpu::Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("rbxview local lights"),
        contents: bytemuck::cast_slice(&pack(lights)),
        // COPY_DST: written afterwards by `write`, for a `Light` property
        // edit's fast path (see `Renderer::set_lights`).
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
    })
}

/// Rewrites an existing buffer in place, for a `Light` edit that changed
/// neither the count nor which lights the level allows (see
/// `Renderer::set_lights`): same byte length in, so no bind group that
/// already points at `buffer` goes stale.
pub(in crate::renderer) fn write(
    queue: &wgpu::Queue,
    buffer: &wgpu::Buffer,
    lights: &[LocalLight],
) {
    queue.write_buffer(buffer, 0, bytemuck::cast_slice(&pack(lights)));
}

/// The `cap` lights whose reach comes nearest `eye`, in the order `all`
/// holds them: what a level that cannot afford every light shows, the way
/// Roblox's own grid keeps the lights around the camera.
pub(in crate::renderer) fn nearest(all: &[LocalLight], eye: Vec3, cap: usize) -> Vec<LocalLight> {
    if all.len() <= cap {
        return all.to_vec();
    }
    let gap = |light: &LocalLight| (light.position.distance(eye) - light.range).max(0.0);
    let mut order: Vec<usize> = (0..all.len()).collect();
    if cap > 0 {
        order.select_nth_unstable_by(cap - 1, |&a, &b| gap(&all[a]).total_cmp(&gap(&all[b])));
    }
    order.truncate(cap);
    order.sort_unstable();
    order.into_iter().map(|index| all[index]).collect()
}

/// Where in `lights` the ones that can reach anything `frustum` shows are. A
/// voxel-lit one goes the furthest, under Future it stops at its `Range`.
pub(in crate::renderer) fn reaching(lights: &[LocalLight], frustum: &Frustum) -> Vec<usize> {
    let reach = |light: &LocalLight| light.voxel_reach().max(light.range);
    (0..lights.len())
        .filter(|&index| frustum.visible(lights[index].position, reach(&lights[index])))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::{Camera, Pose, Viewpoint};
    use crate::scene::tests_support::bounds_from;

    /// What `LocalLight` in lighting.wgsl declares, and the alignment WGSL gives
    /// a struct of `vec4`s in a storage array.
    #[test]
    fn the_packed_light_is_four_vec4s_aligned_to_one() {
        assert_eq!(std::mem::size_of::<LocalLightRaw>(), 4 * 16);
        assert_eq!(std::mem::align_of::<LocalLightRaw>() % 4, 0);
        // A stride that is not a multiple of 16 would make the shader read the
        // second light straddling two entries.
        assert_eq!(std::mem::size_of::<LocalLightRaw>() % 16, 0);
    }

    #[test]
    fn every_field_lands_in_the_slot_the_shader_reads_it_from() {
        let light = LocalLight {
            position: Vec3::new(1.0, 2.0, 3.0),
            color: Vec3::new(0.1, 0.2, 0.3),
            range: 12.0,
            face_u: Vec3::new(0.0, 0.0, 2.5),
            face_v: 1.5,
            direction: -Vec3::Y,
            cos_outer: 0.25,
            cos_inner: 0.5,
            shadows: true,
            holder: Vec3::ZERO,
        };

        let raw = LocalLightRaw::new(&light);

        assert_eq!(raw.position_range, [1.0, 2.0, 3.0, 12.0]);
        assert_eq!(raw.color_face, [0.1, 0.2, 0.3, 1.5]);
        assert_eq!(raw.direction_cone, [0.0, -1.0, 0.0, 0.25]);
        assert_eq!(raw.cone_face, [0.5, 0.0, 0.0, 2.5]);
    }

    fn at(x: f32, range: f32) -> LocalLight {
        LocalLight {
            position: Vec3::new(x, 0.0, 0.0),
            color: Vec3::ONE,
            range,
            face_u: Vec3::ZERO,
            face_v: 0.0,
            direction: Vec3::ZERO,
            cos_outer: -2.0,
            cos_inner: -1.0,
            shadows: false,
            holder: Vec3::ZERO,
        }
    }

    #[test]
    fn a_capped_level_keeps_the_lights_reaching_nearest_the_camera() {
        let all = [
            at(500.0, 10.0),
            at(-120.0, 60.0),
            at(20.0, 5.0),
            at(100.0, 8.0),
        ];
        let kept = nearest(&all, Vec3::ZERO, 2);
        // The far wide light reaches closer than the one at 100 does.
        assert_eq!(kept, vec![all[1], all[2]]);
        assert_eq!(nearest(&all, Vec3::ZERO, 8).len(), 4);
        assert!(nearest(&all, Vec3::ZERO, 0).is_empty());
    }

    #[test]
    fn only_the_lights_reaching_into_the_view_are_looped_over() {
        let camera = Camera::framing(&bounds_from(Vec3::splat(-10.0), Vec3::splat(10.0)));
        // Looking down -X, so `at`'s axis runs from ahead to behind.
        let pose = Pose {
            position: Vec3::ZERO,
            yaw: std::f32::consts::FRAC_PI_2,
            pitch: 0.0,
            fov_degrees: 70.0,
            ortho_scale: 20.0,
        };
        let frustum = Frustum::new(&camera, Viewpoint::Free(pose), 1.0);
        let (ahead, behind, just_behind) = (at(-40.0, 8.0), at(40.0, 8.0), at(10.0, 8.0));
        let kept = reaching(&[ahead, behind, just_behind], &frustum);
        // 10 studs back is past its Range of 8, but not past the grid's blur.
        assert_eq!(kept, vec![0, 2]);

        // A wide face reaches further than its centre does.
        let mut panel = behind;
        panel.face_u = Vec3::X * 35.0;
        assert_eq!(reaching(&[panel], &frustum), vec![0]);
    }

    #[test]
    fn the_reach_is_the_shader_s_own() {
        let shader = include_str!("../lights.wgsl");
        assert!(shader.contains("select(14.7 + 0.805 * range, 6.4 + 0.84 * range, pointed)"));
        assert!(shader.contains("18.3 + 0.583 * range"));
        let mut lamp = at(0.0, 10.0);
        assert!((lamp.voxel_reach() - 22.75).abs() < 1e-3);
        lamp.direction = Vec3::X;
        assert!((lamp.voxel_reach() - 14.8).abs() < 1e-3);
        lamp.face_u = Vec3::Y * 2.0;
        assert!((lamp.voxel_reach() - 26.13).abs() < 1e-3);
    }
}
