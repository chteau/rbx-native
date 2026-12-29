//! What the player shows and plays where Roblox's client has a file of its
//! own: a character and its motions, images drawn in code, and the fonts the
//! editor already ships. None of it is copied from Roblox's files or meant
//! to pass for them.

mod character;
mod images;
mod look;
mod motion;

pub use character::character;
pub use look::Look;
pub use motion::clip;

use rbx_assets::AssetRef;
use rbx_sim::character::animate;

/// Where our own files answer, inside `rbxasset://`: a place may name them
/// outright (`rbxasset://rbxnative/fonts/Manrope.json`).
pub const OWN_PREFIX: &str = "rbxnative/";

/// The licence of the fonts, the only files here somebody else made.
pub const OWN_LICENCE: &str = "SIL Open Font License 1.1";
/// The licence of everything else, which RbxNative made.
pub const MADE_HERE: &str = "MIT, made by RbxNative";
/// How a part wearing one of Roblox's materials looks: the renderer draws
/// it as smooth plastic once none of the material's maps can be had.
pub const MATERIAL: &str = "a plain surface in the part's colour";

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

/// Folders holding only sounds: a file missing there is silence, which a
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

/// One of our own files, by its path under `rbxasset://`.
pub fn own_file(path: &str) -> Option<Vec<u8>> {
    let path = path.strip_prefix(OWN_PREFIX)?;
    font(path)
        .or_else(|| character::file(path))
        .or_else(|| motion::file(path))
}

/// The licence of the file [`own_file`] has at `path`.
pub fn own_licence(path: &str) -> &'static str {
    match path.strip_prefix(OWN_PREFIX).and_then(font) {
        Some(_) => OWN_LICENCE,
        None => MADE_HERE,
    }
}

/// Makes our own files answer in this process wherever `rbxasset://` is
/// read, so a place in the editor can name them too.
pub fn serve() {
    rbx_assets::builtin::serve(own_file);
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

/// The default sky's panel for the side `property` of a `Sky` names.
pub fn sky_side(property: &str) -> Option<&'static str> {
    let side = property.strip_prefix("Skybox")?.to_ascii_lowercase();
    let is_it = |path: &&&str| path.strip_prefix("sky/sky512_") == Some(&format!("{side}.tex"));
    SKY_FILES.iter().find(is_it).copied()
}

/// `path` as the tables here write it: Roblox's paths are case-blind and
/// old places write backslashes.
fn plain(path: &str) -> String {
    path.replace('\\', "/").to_ascii_lowercase()
}

/// What stands in for `reference` in a game of `look`, in words, or `None`
/// when nothing does.
pub fn describe(reference: &AssetRef, look: Look) -> Option<&'static str> {
    match reference {
        AssetRef::Native(path) => {
            let path = plain(path);
            if path.starts_with(SOUNDS) {
                Some("silence")
            } else if path.starts_with(FAMILIES) {
                Some(match is_mono(&path) {
                    true => "JetBrains Mono",
                    false => "Manrope",
                })
            } else {
                images::describe(&path)
            }
        }
        AssetRef::Id(id) if rbx_materials::is_builtin_map(*id) => Some(MATERIAL),
        AssetRef::Id(id) => {
            let (state, variant, r15) = animate::stock_animation(*id)?;
            motion::clip(look, state, variant, r15).map(|_| match look {
                Look::Classic => "a simple motion made in code",
                Look::RbxNative => "RbxNative's own motion",
            })
        }
        AssetRef::Thumb(_) | AssetRef::Empty => None,
    }
}

/// The stand-in's bytes, made on the spot. `None` for one that is the
/// absence of the file (silence, a plain material) and for no stand-in.
pub fn bytes(reference: &AssetRef, look: Look) -> Option<Vec<u8>> {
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
            images::png(&path)
        }
        AssetRef::Id(id) => {
            let (state, variant, r15) = animate::stock_animation(*id)?;
            motion::model(look, state, variant, r15)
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

    const OURS: Look = Look::RbxNative;

    fn native(path: &str) -> AssetRef {
        AssetRef::Native(path.into())
    }

    #[test]
    fn every_font_family_leads_to_faces_we_have() {
        for family in ["SourceSansPro", "GothamSSm", "RobotoMono"] {
            let json = bytes(&native(&format!("fonts/families/{family}.json")), OURS).unwrap();
            let json: serde_json::Value = serde_json::from_slice(&json).unwrap();
            let faces = json["faces"].as_array().unwrap();
            assert!(!faces.is_empty());
            for face in faces {
                let face = AssetRef::parse(face["assetId"].as_str().unwrap()).unwrap();
                assert!(
                    bytes(&face, OURS).is_some_and(|b| b.len() > 10_000),
                    "{face:?}"
                );
            }
        }
    }

    #[test]
    fn images_drawn_here_decode() {
        let others = ["textures/face.png", "Textures\\SpawnLocation.png"];
        for path in SKY_FILES.iter().chain(&others) {
            let bytes =
                bytes(&native(path), OURS).unwrap_or_else(|| panic!("{path} has no stand-in"));
            let kind = sniff(&bytes);
            decode_image(&Asset { bytes, kind }).unwrap();
            assert!(describe(&native(path), OURS).is_some());
        }
    }

    #[test]
    fn every_stock_motion_has_a_stand_in_and_the_classic_look_has_the_basic_ones() {
        for id in animate::animation_ids().map(AssetRef::Id) {
            assert!(bytes(&id, OURS).is_some(), "{id:?}");
            assert!(describe(&id, OURS).is_some());
        }
        let stock = |state| AssetRef::Id(animate::r15_animation(state).unwrap());
        assert!(bytes(&stock("walk"), Look::Classic).is_some());
        assert_eq!(describe(&stock("dance"), Look::Classic), None);
    }

    #[test]
    fn nobody_elses_asset_gets_a_stand_in() {
        assert!(bytes(&AssetRef::Id(9001), OURS).is_none());
        assert!(bytes(&native("sounds/anything.mp3"), OURS).is_none());
        assert!(own_file("rbxnative/fonts/../../secret").is_none());
    }
}
