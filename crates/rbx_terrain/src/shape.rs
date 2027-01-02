//! How a material roughens the surface it makes: rock is broken up, planks
//! come in cubes, the rest stays as round as its voxels.
//!
//! Measured in Studio 0.751 by casting rays at slabs, wedges and balls of
//! every material and solving for the corners of the triangles they hit. What
//! is drawn there is what is walked on, so the drawn mesh and the collision
//! mesh both come here. The sizes are Studio's; the noise is this crate's own,
//! so rock is as rough as on Roblox, with its bumps in other places.

use crate::{Cell, Material, VOXEL_STUDS};

/// The furthest a surface vertex gets from the corner its eight voxels share,
/// on each axis.
const REACH: f64 = VOXEL_STUDS as f64 / 2.0;

enum Form {
    Round,
    /// Moved up to this many studs each way on each axis.
    Shaken(f64),
    /// Moved to the nearest multiple of this many studs from the corner.
    Stepped(f64),
    /// Moved onto the corner, which leaves whole cubes.
    Cubes,
}

fn form(material: Material) -> Form {
    match material {
        Material::Rock => Form::Shaken(1.2),
        Material::Basalt => Form::Shaken(0.8),
        Material::Ice => Form::Shaken(0.6),
        Material::Slate | Material::CrackedLava => Form::Shaken(0.4),
        Material::Cobblestone => Form::Stepped(0.6),
        Material::Pavement => Form::Stepped(1.0),
        Material::Concrete => Form::Stepped(2.0),
        Material::Brick | Material::WoodPlanks => Form::Cubes,
        _ => Form::Round,
    }
}

/// The slot that shapes the vertex between eight voxels: the one filling most
/// of them, leaving out voxels no more than half as full as the fullest, and
/// the lowest slot of two that fill as much (Studio, planks against every
/// other material at every fill).
pub fn leading(voxels: &[Cell; 8]) -> Material {
    let fills = voxels.map(|v| v.solid_fraction());
    let half = fills.iter().copied().fold(0.0, f32::max) / 2.0;
    let mut best = (0.0, Material::Air);
    for (voxel, fill) in voxels.iter().zip(fills) {
        if fill <= half {
            continue;
        }
        let total = (voxels.iter().zip(fills))
            .filter(|(other, fill)| other.material == voxel.material && *fill > half)
            .map(|(_, fill)| fill)
            .sum::<f32>();
        let first = voxel.material.slot() < best.1.slot();
        if total > best.0 + 1e-4 || ((total - best.0).abs() <= 1e-4 && first) {
            best = (total, voxel.material);
        }
    }
    best.1
}

/// Whether each triangle of `material` is lit as the flat face it is, rather
/// than shaded into the next.
pub fn is_faceted(material: Material) -> bool {
    matches!(
        material,
        Material::Rock
            | Material::Basalt
            | Material::Cobblestone
            | Material::Pavement
            | Material::Concrete
            | Material::Brick
            | Material::WoodPlanks
    )
}

/// Where a surface vertex made mostly of `material` goes. `corner` is the
/// point its eight voxels share, in voxels, and `offset` the vertex in studs
/// from there.
pub fn shaped(material: Material, corner: [i32; 3], offset: [f64; 3]) -> [f64; 3] {
    match form(material) {
        Form::Round => offset,
        Form::Cubes => [0.0; 3],
        // Steps that don't divide the reach stop short of it: a slab of
        // Cobblestone ends 1.8 studs up where the others do at 2.
        Form::Stepped(step) => offset.map(|o| {
            let most = (REACH / step).floor();
            (o / step).round().clamp(-most, most) * step
        }),
        Form::Shaken(most) => {
            let noise = noise(corner);
            std::array::from_fn(|a| (offset[a] + noise[a] * most).clamp(-REACH, REACH))
        }
    }
}

/// Three numbers from -1 to 1 that are always the same for a corner.
fn noise(corner: [i32; 3]) -> [f64; 3] {
    let mut hash = 0x9e37_79b9_7f4a_7c15u64;
    for at in corner {
        hash = mixed(hash ^ u64::from(at as u32));
    }
    [0, 16, 32].map(|shift| ((hash >> shift) & 0xffff) as f64 / 32767.5 - 1.0)
}

/// The finalizer of SplitMix64 (public domain).
fn mixed(mut hash: u64) -> u64 {
    hash = (hash ^ hash >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    hash = (hash ^ hash >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
    hash ^ hash >> 31
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The top of a slab, as Studio's rays find it.
    fn top(material: Material, corner: [i32; 3]) -> f64 {
        shaped(material, corner, [0.0, 2.0, 0.0])[1]
    }

    #[test]
    fn slabs_end_where_studios_do() {
        let at = [3, 0, 7];
        assert_eq!(top(Material::Grass, at), 2.0);
        assert_eq!(top(Material::Concrete, at), 2.0);
        assert_eq!(top(Material::Pavement, at), 2.0);
        assert!((top(Material::Cobblestone, at) - 1.8).abs() < 1e-9);
        assert_eq!(top(Material::WoodPlanks, at), 0.0);
        assert_eq!(top(Material::Brick, at), 0.0);
    }

    /// What Studio's rays find over the seam of two materials.
    #[test]
    fn the_material_filling_most_of_it_shapes_a_vertex() {
        let (grass, planks) = (Material::Grass, Material::WoodPlanks);
        let of = |cells: &[(Material, f32)]| {
            let mut voxels = [Cell::default(); 8];
            for (voxel, (material, fill)) in voxels.iter_mut().zip(cells) {
                *voxel = Cell::with_fraction(*material, *fill);
            }
            leading(&voxels)
        };
        let two = |a, b| of(&[a, a, b, b]);
        assert_eq!(two((planks, 1.0), (grass, 1.0)), grass);
        assert_eq!(two((Material::Rock, 1.0), (planks, 1.0)), planks);
        assert_eq!(two((grass, 0.9), (planks, 1.0)), planks);
        let three = |fill, one| of(&[(planks, fill), (planks, fill), (planks, fill), (grass, one)]);
        assert_eq!(three(0.45, 1.0), grass);
        assert_eq!(three(0.55, 1.0), planks);
        assert_eq!(three(0.3, 0.7), grass);
        assert_eq!(three(0.4, 0.7), planks);
        assert_eq!(of(&[]), Material::Air);
    }

    #[test]
    fn steps_round_to_the_nearest() {
        let down = |material| shaped(material, [0; 3], [-0.29, -1.74, 0.39]);
        assert_eq!(down(Material::Concrete), [0.0, -2.0, 0.0]);
        assert_eq!(down(Material::Pavement), [0.0, -2.0, 0.0]);
        let [x, y, z] = down(Material::Cobblestone);
        assert!(x == 0.0 && (y + 1.8).abs() < 1e-9 && (z - 0.6).abs() < 1e-9);
    }

    #[test]
    fn rock_is_rough_both_ways_and_stays_in_its_cell() {
        let (mut least, mut most) = (0.0f64, 0.0f64);
        for x in -20..20 {
            for z in -20..20 {
                let [dx, y, dz] = shaped(Material::Rock, [x, 0, z], [0.0, 2.0, 0.0]);
                assert!((0.8..=2.0).contains(&y), "{y}");
                assert!(dx.abs() <= 1.2 && dz.abs() <= 1.2);
                (least, most) = (least.min(dx), most.max(dx));
            }
        }
        assert!(least < -1.1 && most > 1.1, "{least} {most}");
        let at = [-4, 9, 2];
        let rock = shaped(Material::Rock, at, [0.0; 3]);
        assert_eq!(rock, shaped(Material::Rock, at, [0.0; 3]));
        let slate = shaped(Material::Slate, at, [0.0; 3]);
        assert!((0..3).all(|a| (slate[a] * 3.0 - rock[a]).abs() < 1e-9));
    }
}
