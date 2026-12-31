//! What the player shows and plays where Roblox's client has a file of its
//! own: a character and its motions, images drawn in code, and the fonts the
//! editor already ships. None of it is copied from Roblox's files or meant
//! to pass for them.

mod character;
mod icons;
mod images;
mod motion;
mod sounds;

pub use character::{character, Blocks, Body};
pub use motion::clip;

use rbx_assets::AssetRef;
use rbx_sim::character::animate;

/// Where our own files answer, inside `rbxasset://`: a place may name them
/// outright (`rbxasset://rbxnative/fonts/Manrope.json`).
pub const OWN_PREFIX: &str = "rbxnative/";

/// The licence of the fonts, the only files here somebody else made.
const FONT_LICENCE: &str = "SIL Open Font License 1.1";
/// The licence of everything else, which RbxNative made.
const OWN_LICENCE: &str = "MIT License";
/// What a part wearing one of Roblox's materials is drawn with, see
/// `rbx_look`.
pub const MATERIAL: &str = "RbxNative's own material of that name";

/// The default sky's six panels, its sun and its moon.
pub const SKY_FILES: [&str; 8] = [
    "sky/sky512_up.tex",
    "sky/sky512_dn.tex",
    "sky/sky512_lf.tex",
    "sky/sky512_rt.tex",
    "sky/sky512_ft.tex",
    "sky/sky512_bk.tex",
    "sky/sun.jpg",
    "sky/moon.jpg",
];

/// What a `SpecialMesh` of type Head is drawn with.
const HEAD: &str = "avatar/heads/head.mesh";
/// The files of Roblox's the default character would load.
pub const CHARACTER_FILES: [&str; 2] = [HEAD, "textures/face.png"];

/// Folders holding only sounds: a file we have none for is silence, which a
/// game survives.
const SOUNDS: &str = "sounds/";
const FAMILIES: &str = "fonts/families/";

/// The fonts' licences, which have to travel with every exported game: file
/// name and text.
pub const FONT_LICENCES: [(&str, &str); 2] = [
    (
        "OFL-Manrope.txt",
        include_str!("../../../assets/fonts/OFL-Manrope.txt"),
    ),
    (
        "OFL-JetBrainsMono.txt",
        include_str!("../../../assets/fonts/OFL-JetBrainsMono.txt"),
    ),
];

struct FontFile {
    file: &'static str,
    weight: u16,
    bytes: &'static [u8],
}

macro_rules! font {
    ($file:literal, $weight:literal) => {
        FontFile {
            file: $file,
            weight: $weight,
            bytes: include_bytes!(concat!("../../../assets/fonts/", $file)),
        }
    };
}

static MANROPE: [FontFile; 4] = [
    font!("Manrope-Regular.ttf", 400),
    font!("Manrope-Medium.ttf", 500),
    font!("Manrope-SemiBold.ttf", 600),
    font!("Manrope-Bold.ttf", 700),
];
static MONO: [FontFile; 2] = [
    font!("JetBrainsMono-Regular.ttf", 400),
    font!("JetBrainsMono-Medium.ttf", 500),
];

/// The licence of our own file at `path` under `rbxasset://`, `None` when we
/// have none there.
pub fn own_licence(path: &str) -> Option<&'static str> {
    let name = path.strip_prefix(OWN_PREFIX)?;
    if font(name).is_some() {
        return Some(FONT_LICENCE);
    }
    (rbx_look::has(name) || file(path).is_some()).then_some(OWN_LICENCE)
}

/// One of our own files, by its path under `rbxasset://`. A material is
/// painted on the spot: ask [`own_licence`] whether there is one.
pub fn own_file(path: &str) -> Option<Vec<u8>> {
    file(path).or_else(|| images::look(path))
}

/// Makes our own files answer in this process wherever `rbxasset://` is
/// read, so a place in the editor can name them too. Not the sky and the
/// materials: the renderer paints those itself.
pub fn serve() {
    rbx_assets::builtin::serve(file);
}

fn file(path: &str) -> Option<Vec<u8>> {
    let path = path.strip_prefix(OWN_PREFIX)?;
    font(path)
        .or_else(|| icons::png(path.strip_prefix("icons/")?.strip_suffix(".png")?))
        .or_else(|| sounds::file(path.strip_prefix("sounds/")?))
        .or_else(|| character::file(path))
        .or_else(|| motion::file(path))
}

fn font(path: &str) -> Option<Vec<u8>> {
    let name = path.strip_prefix("fonts/")?;
    match name {
        "Manrope.json" => Some(family("Manrope", &MANROPE)),
        "JetBrainsMono.json" => Some(family("JetBrains Mono", &MONO)),
        _ => MANROPE
            .iter()
            .chain(&MONO)
            .find(|font| font.file == name)
            .map(|font| font.bytes.to_vec()),
    }
}

/// A font family's description, in the shape the renderer reads.
fn family(name: &str, files: &[FontFile]) -> Vec<u8> {
    let faces: Vec<serde_json::Value> = files
        .iter()
        .map(|font| {
            serde_json::json!({
                "name": font.weight.to_string(),
                "weight": font.weight,
                "style": "normal",
                "assetId": format!("rbxasset://{OWN_PREFIX}fonts/{}", font.file),
            })
        })
        .collect();
    serde_json::json!({ "name": name, "faces": faces })
        .to_string()
        .into_bytes()
}

/// The default sky's file for what `property` of a `Sky` names.
pub fn sky_file(property: &str) -> Option<&'static str> {
    let file = match property {
        "SunTextureId" => "sky/sun.jpg".to_owned(),
        "MoonTextureId" => "sky/moon.jpg".to_owned(),
        _ => {
            let side = property.strip_prefix("Skybox")?.to_ascii_lowercase();
            format!("sky/sky512_{side}.tex")
        }
    };
    SKY_FILES.iter().find(|path| **path == file).copied()
}

/// `path` as the tables here write it: Roblox's paths are case-blind and
/// old places write backslashes.
fn plain(path: &str) -> String {
    path.replace('\\', "/").to_ascii_lowercase()
}

/// What stands in for `reference`, in words, or `None` when nothing does.
pub fn describe(reference: &AssetRef) -> Option<&'static str> {
    match reference {
        AssetRef::Native(path) => {
            let path = plain(path);
            if path.starts_with(SOUNDS) {
                Some(match sounds::instead_of(&path) {
                    Some(_) => "RbxNative's own sound",
                    None => "silence",
                })
            } else if path.starts_with(FAMILIES) {
                Some(match is_mono(&path) {
                    true => "JetBrains Mono",
                    false => "Manrope",
                })
            } else if path == HEAD {
                Some("a round head made in code")
            } else {
                images::describe(&path)
            }
        }
        AssetRef::Id(id) if rbx_materials::is_builtin_map(*id) => Some(MATERIAL),
        AssetRef::Id(id) => {
            let (state, variant, r15) = animate::stock_animation(*id)?;
            motion::clip(state, variant, r15).map(|_| "RbxNative's own motion")
        }
        AssetRef::Thumb(_) | AssetRef::Empty => None,
    }
}

/// The stand-in's bytes, made on the spot. `None` for one that is the
/// absence of the file (silence, a map our material does without) and for no
/// stand-in.
pub fn bytes(reference: &AssetRef) -> Option<Vec<u8>> {
    match reference {
        AssetRef::Native(path) => {
            if let Some(own) = own_file(path) {
                return Some(own);
            }
            let path = plain(path);
            if path.starts_with(FAMILIES) && path.ends_with(".json") {
                return Some(match is_mono(&path) {
                    true => family("JetBrains Mono", &MONO),
                    false => family("Manrope", &MANROPE),
                });
            }
            if path == HEAD {
                return Some(character::head_mesh());
            }
            if let Some(ours) = sounds::instead_of(&path) {
                return sounds::file(ours);
            }
            images::file(&path)
        }
        AssetRef::Id(id) if rbx_materials::is_builtin_map(*id) => {
            let (name, kind) = rbx_materials::builtin_map(*id)?;
            let map = rbx_look::materials::Map::ALL[kind.index()];
            images::look(&rbx_look::materials::material_named(name)?.path(map))
        }
        AssetRef::Id(id) => {
            let (state, variant, r15) = animate::stock_animation(*id)?;
            motion::model(state, variant, r15)
        }
        AssetRef::Thumb(_) | AssetRef::Empty => None,
    }
}

/// Whether the family at `path` is one whose letters are all as wide.
fn is_mono(path: &str) -> bool {
    ["mono", "inconsolata", "code"]
        .iter()
        .any(|part| path.contains(part))
}

#[cfg(test)]
mod tests {
    use rbx_assets::{decode_image, sniff, Asset};

    use super::*;

    fn native(path: &str) -> AssetRef {
        AssetRef::Native(path.into())
    }

    #[test]
    fn every_font_family_leads_to_faces_we_have() {
        for family in ["SourceSansPro", "GothamSSm", "RobotoMono"] {
            let json = bytes(&native(&format!("fonts/families/{family}.json"))).unwrap();
            let json: serde_json::Value = serde_json::from_slice(&json).unwrap();
            let faces = json["faces"].as_array().unwrap();
            assert!(!faces.is_empty());
            for face in faces {
                let face = AssetRef::parse(face["assetId"].as_str().unwrap()).unwrap();
                assert!(bytes(&face).is_some_and(|b| b.len() > 10_000), "{face:?}");
            }
        }
    }

    #[test]
    fn images_drawn_here_decode() {
        let others = ["textures/face.png", "Textures\\SpawnLocation.png"];
        for path in SKY_FILES.iter().chain(&others) {
            let bytes = bytes(&native(path)).unwrap_or_else(|| panic!("{path} has no stand-in"));
            let kind = sniff(&bytes);
            decode_image(&Asset { bytes, kind }).unwrap();
            assert!(describe(&native(path)).is_some());
        }
    }

    #[test]
    fn every_stock_motion_has_a_stand_in() {
        for id in animate::animation_ids().map(AssetRef::Id) {
            assert!(bytes(&id).is_some(), "{id:?}");
            assert!(describe(&id).is_some());
        }
    }

    #[test]
    fn a_material_map_is_answered_with_ours() {
        use rbx_materials::{material, MapKind, Set};
        let brick = material("Brick", Set::Current).unwrap();
        let id = AssetRef::Id(brick.map(MapKind::Color).unwrap());
        let theirs = bytes(&id).unwrap();
        assert_eq!(
            Some(&theirs),
            own_file("rbxnative/materials/brick/color").as_ref()
        );
        let kind = sniff(&theirs);
        assert_eq!(
            decode_image(&Asset {
                bytes: theirs,
                kind
            })
            .unwrap()
            .width(),
            512
        );
        assert_eq!(describe(&id), Some(MATERIAL));
    }

    #[test]
    fn our_own_files_say_their_licence_and_nothing_else_has_one() {
        for (path, licence) in [
            (
                "rbxnative/fonts/Manrope.json",
                Some("SIL Open Font License 1.1"),
            ),
            ("rbxnative/sky/up", Some("MIT License")),
            ("rbxnative/animations/r15/walk.rbxm", Some("MIT License")),
            ("rbxnative/animations/r15/fly.rbxm", None),
            ("rbxnative/character/UpperArm.mesh", Some("MIT License")),
            ("rbxnative/materials/grass/normal", Some("MIT License")),
            ("rbxnative/materials/grass/other", None),
            ("rbxnative/materials/plastic/color", None),
            ("rbxnative/fonts/Arial.json", None),
            ("materials/grass/color", None),
        ] {
            assert_eq!(own_licence(path), licence, "{path}");
        }
    }

    #[test]
    fn nobody_elses_asset_gets_a_stand_in() {
        assert!(bytes(&AssetRef::Id(9001)).is_none());
        assert!(bytes(&native("sounds/anything.mp3")).is_none());
        assert!(own_file("rbxnative/fonts/../../secret").is_none());
    }
}
