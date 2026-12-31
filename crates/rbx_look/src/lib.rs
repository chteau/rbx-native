//! How a place looks without a single file of Roblox's: a sky and materials
//! that are ours, made by the code in this crate and free to ship with a
//! game. Nothing here was copied or measured from Roblox's pictures; the
//! names are the same so that a place finds what it asks for.

pub mod materials;
mod noise;
pub mod sky;

use std::sync::Arc;

/// Where our own files answer, inside `rbxasset://`.
pub const PREFIX: &str = "rbxnative/";

/// A picture, RGBA, top row first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Pixels {
    fn square(side: usize, rgba: Vec<u8>) -> Pixels {
        Pixels {
            width: side as u32,
            height: side as u32,
            rgba,
        }
    }
}

/// The picture at `path` under `rbxasset://`, with or without [`PREFIX`]:
/// `rbxnative/sky/up`, `rbxnative/materials/grass/color`. A material is
/// painted `side` pixels square; the sky comes no larger than that asks for.
/// Takes up to some hundreds of milliseconds, so not on a thread that draws.
pub fn picture(path: &str, side: u32) -> Option<Arc<Pixels>> {
    match find(path)? {
        Found::Sky(name) => sky::picture(name, side).map(Arc::new),
        Found::Material(material, map) => materials::draw(material, map, side),
    }
}

/// Whether [`picture`] has anything at `path`, without making it.
pub fn has(path: &str) -> bool {
    find(path).is_some()
}

enum Found<'a> {
    Sky(&'a str),
    Material(&'static materials::Material, materials::Map),
}

fn find(path: &str) -> Option<Found<'_>> {
    let path = path.strip_prefix(PREFIX).unwrap_or(path);
    if let Some(name) = path.strip_prefix("sky/") {
        return sky::has(name).then_some(Found::Sky(name));
    }
    let (name, map) = path.strip_prefix("materials/")?.split_once('/')?;
    let map = materials::Map::ALL.into_iter().find(|m| m.name() == map)?;
    let material = materials::material_named(name)?;
    material.has(map).then_some(Found::Material(material, map))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_there_is_can_be_drawn_and_nothing_else() {
        for path in ["rbxnative/sky/dn", "sky/moon", "materials/Brick/normal"] {
            assert!(has(path), "{path}");
            let made = picture(path, 64).unwrap();
            assert_eq!(made.rgba.len(), (made.width * made.height * 4) as usize);
        }
        for path in [
            "sky/other",
            "materials/brick",
            "materials/brick/metalness",
            "brick/color",
        ] {
            assert!(!has(path), "{path}");
            assert!(picture(path, 64).is_none(), "{path}");
        }
    }
}
