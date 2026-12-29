//! How bright each material is over all, and how strongly marked.
//!
//! A builder picks a part's colour while looking at Roblox's material on it,
//! so ours has to darken that colour as much or every wall and road comes
//! out paler than it was meant. These are fitted to the mean light and
//! spread of a grey slab of each material as Roblox's client shows it; what
//! is painted on the slab is ours.

use super::Surface;

/// By name: what every channel's light is multiplied by, and how far a texel
/// may stray from the mean, 1 leaving both as they were painted.
const TONES: [(&str, [f32; 3], f32); 37] = [
    ("Asphalt", [0.659, 0.685, 0.674], 0.45),
    ("Basalt", [1.169, 1.169, 1.123], 0.52),
    ("Brick", [1.114, 1.175, 1.198], 0.95),
    ("Cardboard", [0.512, 0.540, 0.571], 1.44),
    ("Carpet", [1.167, 1.188, 1.176], 0.45),
    ("CeramicTiles", [1.015, 1.040, 1.058], 0.49),
    ("ClayRoofTiles", [0.751, 0.773, 0.791], 1.77),
    ("Cobblestone", [1.221, 1.121, 1.005], 0.45),
    ("Concrete", [0.795, 0.825, 0.853], 1.60),
    ("CorrodedMetal", [0.979, 0.765, 0.524], 0.59),
    ("CrackedLava", [0.461, 0.516, 0.526], 0.65),
    ("DiamondPlate", [0.721, 0.678, 0.629], 2.22),
    ("Fabric", [0.260, 0.273, 0.272], 2.60),
    ("Foil", [0.566, 0.729, 0.849], 2.09),
    ("Glacier", [1.129, 1.162, 1.101], 2.60),
    ("Granite", [0.409, 0.419, 0.410], 2.60),
    ("Grass", [0.591, 0.603, 0.679], 1.58),
    ("Ground", [0.393, 0.431, 0.444], 1.15),
    ("Ice", [1.762, 1.553, 1.420], 2.60),
    ("LeafyGrass", [0.424, 0.396, 0.459], 0.89),
    ("Leather", [1.201, 1.231, 1.243], 2.60),
    ("Limestone", [1.049, 1.090, 1.119], 1.89),
    ("Marble", [0.627, 0.645, 0.652], 0.58),
    ("Metal", [0.976, 0.909, 0.838], 2.60),
    ("Mud", [0.479, 0.510, 0.546], 0.77),
    ("Pavement", [0.522, 0.538, 0.550], 0.83),
    ("Pebble", [1.252, 1.253, 1.280], 0.45),
    ("Plaster", [0.814, 0.834, 0.856], 2.23),
    ("Rock", [0.589, 0.603, 0.603], 2.53),
    ("RoofShingles", [1.116, 1.146, 1.086], 0.91),
    ("Salt", [0.881, 0.905, 0.931], 0.98),
    ("Sand", [0.868, 0.920, 0.995], 2.59),
    ("Sandstone", [0.688, 0.696, 0.746], 1.13),
    ("Slate", [0.989, 0.993, 0.975], 1.74),
    ("Snow", [0.890, 0.887, 0.872], 2.60),
    ("Wood", [0.933, 1.020, 1.144], 0.45),
    ("WoodPlanks", [0.846, 0.893, 0.912], 0.45),
];

pub(super) fn set(name: &str, surface: &mut Surface) {
    let Some((_, gain, contrast)) = TONES.iter().find(|(of, ..)| *of == name) else {
        return;
    };
    let count = surface.color.len() as f32;
    let mean: [f32; 3] =
        std::array::from_fn(|c| surface.color.iter().map(|p| p[c]).sum::<f32>() / count);
    for texel in &mut surface.color {
        *texel = std::array::from_fn(|c| {
            (gain[c] * (mean[c] + contrast * (texel[c] - mean[c]))).max(0.)
        });
    }
    surface.hollows *= contrast.min(1.);
}
