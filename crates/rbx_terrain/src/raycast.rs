//! Rays against the voxel grid: where the Terrain Editor's brush lands
//! under the cursor.

use crate::grid::Voxels;
use crate::VOXEL_STUDS;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// Studs along the (normalized) ray.
    pub distance: f32,
    pub position: [f32; 3],
    /// The surface normal, from the occupancy gradient around the hit so it
    /// follows the smoothed surface rather than voxel faces.
    pub normal: [f32; 3],
    pub voxel: [i32; 3],
}

/// How finely a ray is walked, in studs, before a hit is narrowed down.
const STEP: f32 = 0.5;

/// The solid voxel whose ground `at` (in studs) is in, if any: its own, or a
/// neighbour whose fill carries the surface out this far (see [`crate::mesh`]).
fn ground_at<V: Voxels + ?Sized>(grid: &V, at: [f32; 3]) -> Option<[i32; 3]> {
    let home = at.map(|v| (v / VOXEL_STUDS).floor() as i32);
    let fill = |voxel| grid.voxel(voxel).solid_fraction();
    // How far `at` is from the middle of `home` along each axis, in voxels.
    let off: [f32; 3] = std::array::from_fn(|a| at[a] / VOXEL_STUDS - home[a] as f32 - 0.5);
    let beside = |axis: usize, step: i32| {
        let mut voxel = home;
        voxel[axis] += step;
        voxel
    };
    let own = fill(home);
    for (axis, off) in off.into_iter().enumerate() {
        for step in [-1, 1] {
            let out = off * step as f32;
            if own > 0.0 {
                // Past its own surface, toward an empty voxel.
                if out > own && fill(beside(axis, step)) == 0.0 {
                    return None;
                }
            } else if 1.0 - out < fill(beside(axis, step)) {
                return Some(beside(axis, step));
            }
        }
    }
    (own > 0.0).then_some(home)
}

/// The first ground or, unless `ignore_water` is set, water along the ray.
pub fn raycast<V: Voxels + ?Sized>(
    grid: &V,
    origin: [f32; 3],
    direction: [f32; 3],
    max_distance: f32,
    ignore_water: bool,
) -> Option<Hit> {
    let length = (direction[0].powi(2) + direction[1].powi(2) + direction[2].powi(2)).sqrt();
    if length < f32::EPSILON {
        return None;
    }
    let dir = direction.map(|d| d / length);
    // Start where the ray enters the grid's bounds, so a camera far away
    // does not walk thousands of empty voxels.
    let (min, max) = grid.extent()?;
    let (enter, exit) = slab(
        origin,
        dir,
        // The ground reaches half a voxel out of its own.
        min.map(|v| (v as f32 - 0.5) * VOXEL_STUDS),
        max.map(|v| (v as f32 + 0.5) * VOXEL_STUDS),
    )?;
    let start = enter.max(0.0);
    let stop = exit.min(max_distance);
    if start > stop {
        return None;
    }
    let point = |t: f32| std::array::from_fn(|a| origin[a] + dir[a] * t);
    let hit = |t: f32| {
        let at = point(t);
        let wet = || {
            let voxel = at.map(|v: f32| (v / VOXEL_STUDS).floor() as i32);
            (!ignore_water && grid.voxel(voxel).water_fraction() >= 0.5).then_some(voxel)
        };
        ground_at(grid, at).or_else(wet)
    };
    // A ray that starts inside terrain or water (a camera under the sea)
    // looks out of it, not at it: hits only count once it has crossed some
    // air.
    let mut outside = start > 0.0;
    let mut t = start;
    while t <= stop {
        match hit(t) {
            None => outside = true,
            Some(_) if !outside => {}
            Some(mut voxel) => {
                let (mut near, mut far) = ((t - STEP).max(start), t);
                for _ in 0..12 {
                    let middle = (near + far) * 0.5;
                    match hit(middle) {
                        Some(found) => (far, voxel) = (middle, found),
                        None => near = middle,
                    }
                }
                return Some(Hit {
                    distance: far,
                    position: point(far),
                    normal: gradient_normal(grid, voxel, dir),
                    voxel,
                });
            }
        }
        t += STEP;
    }
    None
}

fn slab(origin: [f32; 3], dir: [f32; 3], min: [f32; 3], max: [f32; 3]) -> Option<(f32, f32)> {
    let mut enter = f32::NEG_INFINITY;
    let mut exit = f32::INFINITY;
    for a in 0..3 {
        if dir[a] == 0.0 {
            if origin[a] < min[a] || origin[a] > max[a] {
                return None;
            }
            continue;
        }
        let t0 = (min[a] - origin[a]) / dir[a];
        let t1 = (max[a] - origin[a]) / dir[a];
        enter = enter.max(t0.min(t1));
        exit = exit.min(t0.max(t1));
    }
    (enter <= exit && exit >= 0.0).then_some((enter, exit))
}

/// Points from full toward empty, so it faces out of the terrain. Falls back
/// to facing the ray when the neighbourhood is uniform.
fn gradient_normal<V: Voxels + ?Sized>(grid: &V, v: [i32; 3], dir: [f32; 3]) -> [f32; 3] {
    let fill = |dx: i32, dy: i32, dz: i32| {
        let cell = grid.voxel([v[0] + dx, v[1] + dy, v[2] + dz]);
        cell.solid_fraction() + cell.water_fraction()
    };
    let g = [
        fill(-1, 0, 0) - fill(1, 0, 0),
        fill(0, -1, 0) - fill(0, 1, 0),
        fill(0, 0, -1) - fill(0, 0, 1),
    ];
    let len = (g[0] * g[0] + g[1] * g[1] + g[2] * g[2]).sqrt();
    if len < 1e-4 {
        return dir.map(|d| -d);
    }
    g.map(|c| c / len)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Cell, Material, VoxelGrid};

    fn floor() -> VoxelGrid {
        let mut grid = VoxelGrid::new();
        for x in -4..4 {
            for z in -4..4 {
                grid.set([x, -1, z], Cell::full(Material::Grass));
            }
        }
        grid
    }

    #[test]
    fn a_ray_down_hits_the_floor_top_facing_up() {
        let hit = raycast(&floor(), [1.0, 50.0, 1.0], [0.0, -1.0, 0.0], 1000.0, false).unwrap();
        assert!((hit.position[1] - 2.0).abs() < 1e-3);
        assert!((hit.distance - 48.0).abs() < 1e-3);
        assert_eq!(hit.voxel, [0, -1, 0]);
        assert!(hit.normal[1] > 0.9);
    }

    #[test]
    fn slanted_rays_and_misses() {
        let grid = floor();
        let hit = raycast(&grid, [-10.0, 12.0, 2.0], [1.0, -1.0, 0.0], 1000.0, false).unwrap();
        assert_eq!(hit.voxel, [0, -1, 0]);
        assert!(raycast(&grid, [0.0, 10.0, 0.0], [0.0, 1.0, 0.0], 1000.0, false).is_none());
        assert!(raycast(&grid, [0.0, 50.0, 0.0], [0.0, -1.0, 0.0], 10.0, false).is_none());
        assert!(raycast(&VoxelGrid::new(), [0.0; 3], [0.0, -1.0, 0.0], 10.0, false).is_none());
    }

    #[test]
    fn a_ray_starting_inside_looks_out_to_the_next_surface() {
        let mut grid = floor();
        for y in 0..4 {
            grid.set([0, y, 0], Cell::full(Material::Water));
        }
        // From inside the water column, looking down: through the water,
        // out of it is never reached, so the floor below is not hit either
        // until air was crossed, here it never is.
        assert!(raycast(&grid, [2.0, 10.0, 2.0], [0.0, -1.0, 0.0], 1000.0, false).is_none());
        // From inside, looking sideways out into air and onto a wall.
        grid.set([3, 2, 0], Cell::full(Material::Rock));
        let hit = raycast(&grid, [2.0, 10.0, 2.0], [1.0, 0.0, 0.0], 1000.0, false).unwrap();
        assert_eq!(hit.voxel, [3, 2, 0]);
    }

    #[test]
    fn a_before_view_aims_at_the_terrain_an_edit_has_not_made_yet() {
        let mut grid = floor();
        let mut chunks = std::collections::HashMap::new();
        let key = crate::ChunkKey::containing([0, 5, 0]);
        chunks.insert(key, grid.chunk(key).cloned());
        // The edit raises a pillar the ray would otherwise hit first.
        grid.set([0, 5, 0], Cell::full(Material::Rock));
        let before = crate::Before {
            grid: &grid,
            chunks: &chunks,
        };
        let hit = raycast(&before, [2.0, 50.0, 2.0], [0.0, -1.0, 0.0], 1000.0, false).unwrap();
        assert_eq!(hit.voxel, [0, -1, 0]);
        let now = raycast(&grid, [2.0, 50.0, 2.0], [0.0, -1.0, 0.0], 1000.0, false).unwrap();
        assert_eq!(now.voxel, [0, 5, 0]);
    }

    #[test]
    fn water_stops_the_ray_unless_ignored() {
        let mut grid = floor();
        grid.set([0, 2, 0], Cell::full(Material::Water));
        let hit = raycast(&grid, [2.0, 50.0, 2.0], [0.0, -1.0, 0.0], 1000.0, false).unwrap();
        assert_eq!(hit.voxel, [0, 2, 0]);
        let through = raycast(&grid, [2.0, 50.0, 2.0], [0.0, -1.0, 0.0], 1000.0, true).unwrap();
        assert_eq!(through.voxel, [0, -1, 0]);
    }
}
