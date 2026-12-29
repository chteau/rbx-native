//! The pictures smooth terrain is drawn with where they aren't a part's:
//! transcribed from the terrain tables of Roblox's own material reference,
//! one row per material and face.

use crate::{Flavor, Material, Set, DEFAULT_STUDS_PER_TILE};

/// Which way a piece of ground looks, `Enum.TerrainFace`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Face {
    Top,
    Side,
    Bottom,
}

impl Face {
    pub const ALL: [Face; 3] = [Face::Top, Face::Side, Face::Bottom];
}

const fn face(
    name: &'static str,
    face: Face,
    color: u64,
    normal: u64,
    roughness: u64,
) -> (Face, Material) {
    let material = Material {
        name,
        flavor: Flavor::Solid,
        studs_per_tile: DEFAULT_STUDS_PER_TILE,
        color,
        normal,
        metalness: 0,
        roughness,
    };
    (face, material)
}

/// The 2022 set. Its tops are the parts' own packs, so only what differs is
/// here.
const CURRENT: [(Face, Material); 15] = [
    face("Asphalt", Face::Side, 9930005689, 9429465046, 9429466226),
    face("Glacier", Face::Side, 9920520269, 9438853412, 9438853585),
    face("Glacier", Face::Bottom, 9920521000, 9438867267, 9438867465),
    face("Grass", Face::Side, 9932815307, 9438958337, 9439010060),
    face("Grass", Face::Bottom, 9932815307, 9439011893, 9439012136),
    face("Ice", Face::Side, 9920556722, 9439071195, 9439071371),
    face("LeafyGrass", Face::Side, 9932815307, 9439151713, 9439151929),
    face(
        "LeafyGrass",
        Face::Bottom,
        9932815307,
        9439151713,
        9439151929,
    ),
    face("Limestone", Face::Side, 9920562675, 9439417923, 9439418334),
    face("Pavement", Face::Side, 9920580293, 9439527387, 9439527572),
    face("Salt", Face::Side, 9920590689, 9439568299, 9439575868),
    face("Sand", Face::Side, 9920592270, 9439586304, 9439593887),
    face("Sandstone", Face::Side, 9920628274, 9439605275, 9439605506),
    face("Slate", Face::Side, 9920614158, 9439615040, 9439621979),
    face("Snow", Face::Side, 9920620898, 9439639648, 9439640077),
];

/// The set before it, which has nothing in common with the parts'.
const LEGACY: [(Face, Material); 36] = [
    face("Asphalt", Face::Top, 7547349715, 7547350415, 7551984908),
    face("Asphalt", Face::Side, 7551989667, 7547322693, 7547350597),
    face("Basalt", Face::Top, 7551975939, 7547348152, 7551977581),
    face("Brick", Face::Top, 7547631333, 7547633037, 7546657679),
    face("Cobblestone", Face::Top, 7551992689, 7547351364, 7547351553),
    face(
        "Cobblestone",
        Face::Side,
        7547648825,
        7547352096,
        7547649793,
    ),
    face("Concrete", Face::Top, 7547196561, 7547337919, 7547197958),
    face("Concrete", Face::Side, 7547628584, 7547199386, 7547310473),
    face("CrackedLava", Face::Top, 7551980711, 7547320674, 7551982079),
    face("Glacier", Face::Top, 7547646888, 7551930815, 7551932698),
    face("Glacier", Face::Side, 7551937696, 7551940030, 7551941712),
    face("Glacier", Face::Bottom, 7551946144, 7551948150, 7551932698),
    face("Grass", Face::Top, 7547307376, 7547336606, 7547308019),
    face("Grass", Face::Side, 7547621556, 7547191705, 7547622691),
    face("Grass", Face::Bottom, 7551927733, 7547193357, 7547625590),
    face("Ground", Face::Top, 7547348623, 7547348887, 7547349016),
    face("Ice", Face::Top, 7547352634, 7547651999, 7547652934),
    face("Ice", Face::Side, 7547656350, 7547657495, 7546663210),
    face("LeafyGrass", Face::Top, 7546663659, 7546664288, 7546664614),
    face("LeafyGrass", Face::Side, 7546665232, 7546666003, 7546666120),
    face("Limestone", Face::Top, 7547206319, 7547670319, 7547671387),
    face("Limestone", Face::Side, 7547206579, 7547674533, 7547206799),
    face("Mud", Face::Top, 7551972606, 7552022188, 7552023936),
    face("Pavement", Face::Top, 7547678151, 7547207799, 7547207869),
    face("Pavement", Face::Side, 7547680765, 7547208846, 7547682025),
    face("Rock", Face::Top, 7546659890, 7546660701, 7547643804),
    face("Salt", Face::Top, 7546666647, 7547660879, 7547661939),
    face("Salt", Face::Side, 7547665222, 7547667170, 7547668252),
    face("Sand", Face::Top, 7547635114, 7547311493, 7546658153),
    face("Sand", Face::Side, 7546658461, 7546659003, 7546659187),
    face("Sandstone", Face::Top, 7547202858, 7547204511, 7551954003),
    face("Sandstone", Face::Side, 7551958805, 7551960790, 7551962377),
    face(
        "Sandstone",
        Face::Bottom,
        7551967204,
        7551968869,
        7551970693,
    ),
    face("Slate", Face::Top, 7547309616, 7546656859, 7547626537),
    face("Snow", Face::Top, 7547315875, 7547201338, 7547316776),
    face("WoodPlanks", Face::Top, 7547637836, 7547639230, 7547640511),
];

/// The pack `name` has for one face of the ground, `None` where that is the
/// one a part draws with (see [`crate::material`]). A face with no pack of
/// its own takes the next one up: the underside the sides', those the top's.
pub fn terrain(name: &str, set: Set, face: Face) -> Option<&'static Material> {
    let rows: &[(Face, Material)] = match set {
        Set::Current => &CURRENT,
        Set::Legacy => &LEGACY,
    };
    let find = |face: Face| {
        let row = rows.iter().find(|(f, m)| *f == face && m.name == name)?;
        Some(&row.1)
    };
    match face {
        Face::Top => find(Face::Top),
        Face::Side => find(Face::Side).or_else(|| find(Face::Top)),
        Face::Bottom => find(Face::Bottom)
            .or_else(|| find(Face::Side))
            .or_else(|| find(Face::Top)),
    }
}

pub(crate) fn all() -> impl Iterator<Item = &'static Material> {
    CURRENT.iter().chain(&LEGACY).map(|(_, material)| material)
}
