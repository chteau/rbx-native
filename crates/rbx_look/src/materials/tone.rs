//! How bright each material is over all, and how strongly marked.
//!
//! A builder picks a part's colour while looking at Roblox's material on it,
//! so ours has to darken that colour as much or every wall and road comes
//! out paler than it was meant. These are fitted to the mean light and
//! spread of a grey slab of each material as Roblox's client shows it; what
//! is painted on the slab is ours. They are painted for a place with the 2022
//! materials, and [`before_2022`] turns them for one without.

use super::Surface;

/// By name: what every channel's light is multiplied by, and how far a texel
/// may stray from the mean, 1 leaving both as they were painted.
const TONES: [(&str, [f32; 3], f32); 37] = [
    ("Asphalt", [2.304, 2.269, 2.167], 0.30),
    ("Basalt", [1.113, 1.111, 1.054], 0.36),
    ("Brick", [1.466, 1.316, 1.203], 0.87),
    ("Cardboard", [0.457, 0.482, 0.516], 1.38),
    ("Carpet", [1.080, 1.100, 1.103], 0.30),
    ("CeramicTiles", [1.009, 1.021, 1.037], 0.30),
    ("ClayRoofTiles", [0.638, 0.672, 0.706], 1.38),
    ("Cobblestone", [1.369, 1.409, 1.416], 0.35),
    ("Concrete", [0.929, 0.946, 0.968], 1.28),
    ("CorrodedMetal", [1.784, 1.897, 1.793], 1.12),
    ("CrackedLava", [0.419, 0.449, 0.455], 0.96),
    ("DiamondPlate", [1.093, 1.228, 1.289], 2.60),
    ("Fabric", [0.973, 0.970, 0.959], 0.39),
    ("Foil", [1.550, 1.476, 1.455], 2.60),
    ("Glacier", [1.061, 1.079, 1.019], 2.60),
    ("Granite", [0.936, 0.911, 0.865], 0.92),
    ("Grass", [0.941, 0.932, 1.047], 0.89),
    ("Ground", [0.736, 0.785, 0.805], 1.45),
    ("Ice", [1.500, 1.415, 1.356], 2.60),
    ("LeafyGrass", [0.951, 0.879, 1.033], 0.58),
    ("Leather", [1.141, 1.185, 1.222], 2.36),
    ("Limestone", [1.221, 1.236, 1.236], 1.38),
    ("Marble", [0.543, 0.565, 0.632], 2.08),
    ("Metal", [0.410, 0.488, 0.590], 1.18),
    ("Mud", [0.932, 0.968, 1.047], 1.01),
    ("Pavement", [1.129, 1.139, 1.142], 0.82),
    ("Pebble", [1.356, 1.361, 1.351], 0.30),
    ("Plaster", [0.797, 0.810, 0.827], 2.55),
    ("Rock", [1.079, 1.089, 1.095], 2.60),
    ("RoofShingles", [1.019, 1.048, 0.998], 0.98),
    ("Salt", [1.128, 1.137, 1.149], 0.30),
    ("Sand", [0.931, 0.963, 0.963], 2.39),
    ("Sandstone", [1.267, 1.252, 1.312], 1.07),
    ("Slate", [1.392, 1.375, 1.346], 0.87),
    ("Snow", [0.940, 0.937, 0.926], 2.60),
    ("Wood", [0.846, 0.837, 0.936], 0.84),
    ("WoodPlanks", [0.890, 0.944, 1.013], 0.76),
];

/// What a place without the 2022 materials multiplies ours by, and how far a
/// texel may stray from the mean: Roblox's older ones differ as much, three
/// times in the light of asphalt.
const BEFORE_2022: [(&str, [f32; 3], f32); 37] = [
    ("Asphalt", [0.264, 0.277, 0.283], 1.38),
    ("Basalt", [0.924, 0.923, 0.944], 0.44),
    ("Brick", [0.817, 0.908, 0.994], 1.47),
    ("Cardboard", [1.000, 1.000, 0.998], 0.95),
    ("Carpet", [0.990, 0.987, 0.986], 0.50),
    ("CeramicTiles", [0.998, 0.995, 0.993], 0.67),
    ("ClayRoofTiles", [0.998, 0.997, 0.996], 0.80),
    ("Cobblestone", [0.871, 0.773, 0.689], 0.96),
    ("Concrete", [0.834, 0.840, 0.851], 1.46),
    ("CorrodedMetal", [0.468, 0.344, 0.220], 2.48),
    ("CrackedLava", [0.981, 1.002, 1.001], 0.97),
    ("DiamondPlate", [0.603, 0.517, 0.481], 3.31),
    ("Fabric", [0.232, 0.235, 0.231], 4.00),
    ("Foil", [0.845, 0.948, 1.069], 4.00),
    ("Glacier", [0.990, 0.972, 0.976], 1.21),
    ("Granite", [0.300, 0.315, 0.330], 2.02),
    ("Grass", [0.583, 0.591, 0.593], 1.98),
    ("Ground", [0.481, 0.481, 0.486], 1.16),
    ("Ice", [1.020, 1.009, 1.021], 0.30),
    ("LeafyGrass", [0.429, 0.420, 0.408], 0.94),
    ("Leather", [0.975, 0.979, 0.983], 0.96),
    ("Limestone", [0.912, 0.923, 0.925], 1.31),
    ("Marble", [1.172, 1.133, 1.014], 0.35),
    ("Metal", [1.253, 1.126, 0.981], 2.28),
    ("Mud", [0.419, 0.427, 0.426], 1.27),
    ("Pavement", [0.396, 0.405, 0.422], 0.78),
    ("Pebble", [0.863, 0.869, 0.903], 1.34),
    ("Plaster", [0.998, 0.998, 0.996], 1.02),
    ("Rock", [0.428, 0.446, 0.463], 1.53),
    ("RoofShingles", [0.996, 0.996, 0.994], 1.00),
    ("Salt", [0.773, 0.783, 0.802], 0.74),
    ("Sand", [0.877, 0.890, 0.960], 1.39),
    ("Sandstone", [0.505, 0.520, 0.541], 2.34),
    ("Slate", [0.626, 0.639, 0.656], 1.86),
    ("Snow", [0.806, 0.810, 0.819], 2.18),
    ("Wood", [1.022, 1.117, 1.123], 0.54),
    ("WoodPlanks", [0.908, 0.900, 0.870], 0.75),
];

/// By name: what the ground's own colour is multiplied by where it is made of
/// ours, in a place with the 2022 materials and in one without. Roblox colours
/// its ground differently from a part, each material in its own way. Grass is
/// left out: its blades hide what is under them.
const ON_GROUND: [(&str, [f32; 3], [f32; 3]); 20] = [
    ("Slate", [1.091, 1.111, 1.147], [1.093, 1.073, 1.148]),
    ("Concrete", [1.019, 1.018, 1.023], [1.258, 1.242, 1.229]),
    ("Brick", [1.127, 1.425, 1.855], [1.050, 1.319, 1.575]),
    ("Sand", [0.926, 0.926, 0.998], [1.060, 1.058, 1.039]),
    ("WoodPlanks", [1.001, 1.021, 1.082], [1.279, 1.387, 1.246]),
    ("Rock", [1.171, 1.188, 1.206], [1.697, 1.692, 1.724]),
    ("Glacier", [0.903, 0.896, 0.903], [0.879, 0.827, 0.830]),
    ("Snow", [0.974, 0.959, 0.955], [1.036, 1.049, 1.017]),
    ("Sandstone", [1.112, 1.186, 1.403], [1.334, 1.384, 1.328]),
    ("Mud", [1.064, 1.095, 1.163], [6.494, 7.260, 7.181]),
    ("Basalt", [1.805, 1.872, 1.912], [3.155, 3.373, 3.466]),
    ("Ground", [1.098, 1.152, 1.381], [2.529, 2.747, 3.050]),
    ("CrackedLava", [0.512, 11.816, 3.776], [0.850, 4.173, 6.041]),
    ("Asphalt", [1.753, 1.737, 1.821], [3.345, 3.282, 3.309]),
    ("Cobblestone", [1.072, 1.082, 1.186], [0.678, 0.801, 0.905]),
    ("Ice", [0.883, 0.901, 0.920], [0.747, 0.768, 0.800]),
    ("LeafyGrass", [1.338, 1.091, 1.982], [2.734, 2.260, 2.379]),
    ("Salt", [0.972, 0.966, 0.965], [1.103, 1.080, 1.062]),
    ("Limestone", [0.950, 0.952, 0.990], [0.965, 1.018, 0.929]),
    ("Pavement", [1.032, 1.036, 1.100], [1.165, 1.265, 1.134]),
];

/// What to multiply the colour of ground made of our `name` by.
pub fn on_ground(name: &str, before_2022: bool) -> [f32; 3] {
    ON_GROUND
        .iter()
        .find(|(of, ..)| *of == name)
        .map_or(
            [1.; 3],
            |&(_, now, before)| {
                if before_2022 {
                    before
                } else {
                    now
                }
            },
        )
}

/// How to turn the colour picture at `path` (without [`crate::PREFIX`]) for a
/// place without the 2022 materials: a gain for each channel's light, and how
/// far a texel may stray from the mean. `None` for any other picture.
pub fn before_2022(path: &str) -> Option<([f32; 3], f32)> {
    let name = path.strip_prefix("materials/")?.strip_suffix("/color")?;
    BEFORE_2022
        .iter()
        .find(|(of, ..)| of.eq_ignore_ascii_case(name))
        .map(|&(_, gain, contrast)| (gain, contrast))
}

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
