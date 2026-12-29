//! Animations named by a file (`rbxasset://...`) rather than an asset id:
//! the ones RbxNative brings itself, for a place or an exported game that
//! plays ours instead of Roblox's.

use rbx_animation::clip::Clip;
use rbx_animation::import::asset::clip_from_model;
use rbx_assets::{AssetCache, AssetRef};

/// Asset ids stop well short of this bit and registered clips have the one
/// above it, so a file can share their map.
const MARK: u64 = 1 << 62;

/// The file `text` names, `None` when it is no `rbxasset://` path.
pub(super) fn path(text: &str) -> Option<String> {
    match AssetRef::parse(text.trim()) {
        Ok(AssetRef::Native(path)) => Some(path),
        _ => None,
    }
}

/// What the clip in the file at `path` is held under.
pub(super) fn key(path: &str) -> u64 {
    let fnv = |hash: u64, byte: u8| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    path.bytes().fold(0xcbf2_9ce4_8422_2325, fnv) >> 2 | MARK
}

pub(super) fn is_key(id: u64) -> bool {
    id >> 62 == 1
}

pub(super) fn bytes(path: &str) -> Result<Vec<u8>, String> {
    AssetCache::new(None)
        .map_err(|e| e.to_string())?
        .get_native(path)
        .ok_or_else(|| format!("rbxasset://{path}: there is no such file"))
}

pub(super) fn clip(path: &str) -> Result<Clip, String> {
    clip_from_model(&bytes(path)?, path).map_err(|e| format!("rbxasset://{path}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_has_a_key_no_asset_or_registered_clip_can_have() {
        let walk = path("rbxasset://rbxnative/animations/r15/walk.rbxm").unwrap();
        let run = path(" rbxasset://rbxnative/animations/r15/run.rbxm").unwrap();
        assert_ne!(key(&walk), key(&run));
        for file in [walk, run] {
            assert!(is_key(key(&file)));
        }
        assert_eq!(path("rbxassetid://507777826"), None);
        assert_eq!(path(""), None);
    }
}
