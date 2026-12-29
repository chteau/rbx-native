//! The files our character is made of.

use crate::OWN_PREFIX;

/// The picture every mesh shares.
pub(super) const PICTURE: &str = "Character.png";

macro_rules! files {
    ($($name:literal),* $(,)?) => {
        [$(($name, include_bytes!(concat!("../../assets/character/", $name)))),*]
    };
}

static FILES: [(&str, &[u8]); 23] = files![
    "Character.png",
    "Head.mesh",
    "UpperTorso.mesh",
    "LowerTorso.mesh",
    "LeftUpperArm.mesh",
    "LeftLowerArm.mesh",
    "LeftHand.mesh",
    "RightUpperArm.mesh",
    "RightLowerArm.mesh",
    "RightHand.mesh",
    "LeftUpperLeg.mesh",
    "LeftLowerLeg.mesh",
    "LeftFoot.mesh",
    "RightUpperLeg.mesh",
    "RightLowerLeg.mesh",
    "RightFoot.mesh",
    "Hair.mesh",
    "R6Head.mesh",
    "R6Torso.mesh",
    "R6LeftArm.mesh",
    "R6RightArm.mesh",
    "R6LeftLeg.mesh",
    "R6RightLeg.mesh",
];

const FOLDER: &str = "character/";

pub(super) fn uri(name: &str) -> String {
    format!("rbxasset://{OWN_PREFIX}{FOLDER}{name}")
}

/// The file at `path`, given from [`OWN_PREFIX`] on. Case-blind, as
/// `rbxasset://` paths are.
pub(crate) fn file(path: &str) -> Option<Vec<u8>> {
    let name = path.strip_prefix(FOLDER)?;
    let found = FILES.iter().find(|(n, _)| n.eq_ignore_ascii_case(name));
    found.map(|(_, bytes)| bytes.to_vec())
}
