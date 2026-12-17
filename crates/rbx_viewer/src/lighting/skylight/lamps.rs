//! How much of the place's own lights reaches each voxel of the sky grid's
//! block, for the `Technology` values that keep local light in Roblox's voxel
//! grid (every one but `Future`).
//!
//! The engine splats its lights into that grid and spreads them from voxel to
//! voxel, which is why a face turned away from a lamp still takes its light
//! (it reads the air in front of it, which the lamp reaches), and why a lamp
//! inside a closed room leaves the ground outside dark. Its numbers are not
//! published; this is the renderer's own take on what Studio shows:
//!
//! - each light is followed outward from its voxel, a voxel taking the light
//!   of its neighbours one step back toward the lamp, weighted by how far the
//!   lamp lies along each axis, which bends light a little round a corner the
//!   way the engine's coarse grid does;
//! - light crosses a voxel unless one of its halves is closed right across
//!   the way it travels, so a one-stud wall stops it while a post does not;
//! - the lamp's own voxel is shut only by a wall in the half the lamp is
//!   not in, so the part a light hangs in never shuts it off.
//!
//! The shader keeps working out each light's strength itself (its falloff is
//! fitted to the real client, see `renderer/lights.wgsl`); the grid holds
//! only the share of it that gets through, weighted by every light's
//! strength at the voxel's centre. Where no light reaches it reads 1.

use glam::{IVec3, Vec3};

use super::{index, Occupancy, DIMS, VOXEL};
use crate::lighting::LocalLight;

/// How far past `Range` a voxel-lit light still reaches, as a multiple of it:
/// `VOXEL_REACH` in `renderer/lights.wgsl`.
const REACH: f32 = 1.3;

/// How far past its reach a light is still followed, in studs: a surface
/// reads the grid a voxel out in front of it, filtered over the next, so the
/// air a lit fragment reads can lie that far past where its light ends.
const PAD: f32 = 3.0 * VOXEL;

/// How far in front of its face a `SurfaceLight` is followed from: half a
/// voxel, clear of the part it is on.
const FACE_LIFT: f32 = VOXEL * 0.5;

/// For every octant mask, bit `2 * axis + side` set where that half of the
/// voxel (`side` 1 the upper one) is closed right across `axis`: all four of
/// its octants are taken.
const CLOSED: [u8; 256] = {
    let mut table = [0u8; 256];
    let mut mask = 0;
    while mask < 256 {
        let mut half = 0;
        while half < 6 {
            let (axis, side) = (half / 2, half % 2);
            let mut all = true;
            let mut octant = 0;
            while octant < 8 {
                if (octant >> axis) & 1 == side && mask & (1 << octant) == 0 {
                    all = false;
                }
                octant += 1;
            }
            if all {
                table[mask] |= 1 << half;
            }
            half += 1;
        }
        mask += 1;
    }
    table
};

/// The share of the lights reaching every voxel, one byte each, in the sky
/// grid's own order, for a grid with its corner at `origin`.
pub(crate) fn texels(occupancy: &Occupancy, origin: Vec3, lights: &[LocalLight]) -> Vec<u8> {
    let count = occupancy.masks.len();
    let mut seen = vec![0.0f32; count];
    let mut total = vec![0.0f32; count];
    for light in lights {
        follow(occupancy, origin, light, &mut seen, &mut total);
    }
    seen.iter()
        .zip(&total)
        .map(|(&seen, &total)| {
            if total <= f32::EPSILON {
                255
            } else {
                ((seen / total).clamp(0.0, 1.0) * 255.0).round() as u8
            }
        })
        .collect()
}

/// Adds one light's strength at every voxel it reaches to `total`, and the
/// part of it that gets there to `seen`.
fn follow(
    occupancy: &Occupancy,
    origin: Vec3,
    light: &LocalLight,
    seen: &mut [f32],
    total: &mut [f32],
) {
    let strength = light.color.dot(Vec3::splat(1.0 / 3.0));
    let reach = light.range * REACH + PAD;
    if strength <= 0.0 || light.range <= 0.0 {
        return;
    }
    let lamp = if light.face_u == Vec3::ZERO {
        light.position
    } else {
        light.position + light.direction * FACE_LIFT
    };
    let dims = IVec3::new(DIMS[0] as i32, DIMS[1] as i32, DIMS[2] as i32);
    let cell = (lamp - origin) / VOXEL;
    let start = cell.floor().as_ivec3();
    // Which half of its voxel the lamp is in along each axis.
    let within = (cell - cell.floor())
        .to_array()
        .map(|f| usize::from(f >= 0.5));
    if start.cmplt(IVec3::ZERO).any() || start.cmpge(dims).any() {
        return;
    }
    // A surface light's glow stands half its Range out in front of its face
    // and reaches 0.8 of it past that, as far as a point light's.
    let radius = (reach / VOXEL).ceil() as i32;
    let low = (start - radius).max(IVec3::ZERO) - start;
    let high = (start + radius).min(dims - 1) - start;
    let side = 2 * radius + 1;
    let slot = |d: IVec3| {
        ((d.z + radius) * side + d.y + radius) as usize * side as usize + (d.x + radius) as usize
    };
    let mut share = vec![0.0f32; (side * side * side) as usize];
    share[slot(IVec3::ZERO)] = 1.0;

    // Outward in every octant at once: each voxel's neighbours back toward
    // the lamp sit one step nearer it on some axis, so they come first.
    for octant in 0..8 {
        let signs = IVec3::new(
            if octant & 1 == 0 { 1 } else { -1 },
            if octant & 2 == 0 { 1 } else { -1 },
            if octant & 4 == 0 { 1 } else { -1 },
        );
        let span = |axis: usize| {
            if signs[axis] > 0 {
                high[axis]
            } else {
                -low[axis]
            }
        };
        for dz in 0..=span(2) {
            for dy in 0..=span(1) {
                for dx in 0..=span(0) {
                    let d = IVec3::new(dx, dy, dz) * signs;
                    let at = start + d;
                    let centre = origin + (at.as_vec3() + 0.5) * VOXEL;
                    let u = centre.distance(lamp) / reach;
                    // Out of reach, and so is everything further out along
                    // this octant, which is all that reads this voxel.
                    if u >= 1.0 {
                        continue;
                    }
                    let steps = dx + dy + dz;
                    if steps > 0 {
                        let mut sum = 0.0;
                        for axis in 0..3 {
                            let along = d[axis].abs();
                            if along == 0 {
                                continue;
                            }
                            let mut back = d;
                            back[axis] -= signs[axis];
                            let near = start + back;
                            let mask =
                                occupancy.mask(near.x as usize, near.y as usize, near.z as usize);
                            let closed = CLOSED[usize::from(mask)] >> (2 * axis);
                            // The lamp's own voxel is shut only by the half
                            // ahead, and only while the lamp's own half is
                            // open: the part a light hangs in never shuts it
                            // off, a wall beside it does.
                            let shut = if back == IVec3::ZERO {
                                let ahead = usize::from(signs[axis] > 0);
                                within[axis] != ahead
                                    && closed >> ahead & 1 != 0
                                    && closed >> within[axis] & 1 == 0
                            } else {
                                closed & 0b11 != 0
                            };
                            if shut {
                                continue;
                            }
                            sum += along as f32 * share[slot(back)];
                        }
                        share[slot(d)] = sum / steps as f32;
                    }
                    // A voxel on an octant's boundary plane is counted once,
                    // by the octant on its positive side.
                    if (0..3).any(|axis| d[axis] == 0 && signs[axis] < 0) {
                        continue;
                    }
                    let falloff = (1.0 - u * u).powi(2);
                    let i = index(at.x as usize, at.y as usize, at.z as usize);
                    total[i] += strength * falloff;
                    seen[i] += strength * falloff * share[slot(d)];
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "lamps/tests.rs"]
mod tests;
