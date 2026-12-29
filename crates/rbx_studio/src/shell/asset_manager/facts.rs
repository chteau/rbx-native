//! What is known about each asset beyond the place itself: who made it,
//! whether an exported app may carry it, whether Roblox still has it and
//! how big its file is. Kept for the session, by id, and filled in from
//! background threads (see `makers`), so anything here can be missing.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use rbx_assets::{beside, AssetRef};
use rbx_cloud::{is_roblox, AssetPresence, Made, Owner};

use super::collect::{Asset, Kind};

/// The longest side a picture has before it counts as large.
const LARGE_SIDE: u32 = 1024;
/// The size a file has from which it counts as large.
const LARGE_BYTES: u64 = 2 * 1024 * 1024;
/// How much of a picture is read for its header.
const HEADER_BYTES: u64 = 256 * 1024;

/// Whether an asset goes in an app exported from this game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Rights {
    Goes,
    /// Somebody else's, or a group's this game's owner doesn't own.
    Somebody,
    Roblox,
    Unknown,
}

/// How far the question of whose game this is has got.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) enum Account {
    #[default]
    Unasked,
    SignedOut,
    Offline,
    Ready,
    /// The game belongs to somebody else, so nothing can go in an app.
    NotTheirs,
    Failed(String),
}

/// A file as measured on disk.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Size {
    pub(super) bytes: u64,
    pub(super) pixels: Option<(u32, u32)>,
}

impl Size {
    /// Measures the file at `path`; `None` when it isn't there.
    pub(super) fn read(path: &Path) -> Option<Size> {
        use std::io::Read as _;
        let file = std::fs::File::open(path).ok()?;
        let bytes = file.metadata().ok()?.len();
        let mut head = Vec::new();
        file.take(HEADER_BYTES).read_to_end(&mut head).ok()?;
        Some(Size {
            bytes,
            pixels: rbx_assets::image_dimensions(&head),
        })
    }

    pub(super) fn is_large(self) -> bool {
        self.bytes >= LARGE_BYTES
            || self
                .pixels
                .is_some_and(|(width, height)| width.max(height) > LARGE_SIDE)
    }
}

#[derive(Default)]
pub(super) struct Facts {
    pub(super) account: Account,
    /// Who made each asset asked about; `None` when Roblox gave no answer.
    pub(super) made: HashMap<u64, Option<Made>>,
    /// Whether an export may carry each maker's assets.
    pub(super) covers: HashMap<Owner, bool>,
    pub(super) makers: HashMap<Owner, String>,
    /// Whether Roblox still has it. Only what was asked is here.
    pub(super) presence: HashMap<u64, AssetPresence>,
    pub(super) sizes: HashMap<AssetRef, Size>,
    /// Files the place names that aren't beside it.
    pub(super) local_gone: HashSet<AssetRef>,
    /// Counts changes, for whatever is worked out from these.
    pub(super) stamp: u64,
}

impl Facts {
    pub(super) fn changed(&mut self) {
        self.stamp += 1;
    }

    pub(super) fn made(&self, key: &AssetRef) -> Option<&Made> {
        match key {
            AssetRef::Id(id) => self.made.get(id)?.as_ref(),
            _ => None,
        }
    }

    pub(super) fn rights(&self, key: &AssetRef) -> Rights {
        if beside::name_of(key).is_some() {
            return Rights::Goes;
        }
        let AssetRef::Id(id) = key else {
            // `rbxasset://` is Roblox's own folder.
            return Rights::Roblox;
        };
        if rbx_assets::is_roblox_upload(*id) {
            return Rights::Roblox;
        }
        let Some(made) = self.made(key) else {
            return Rights::Unknown;
        };
        if is_roblox(made.by) {
            return Rights::Roblox;
        }
        if self.account == Account::NotTheirs {
            return Rights::Somebody;
        }
        match self.covers.get(&made.by) {
            Some(true) => Rights::Goes,
            Some(false) => Rights::Somebody,
            None => Rights::Unknown,
        }
    }

    /// The asset's own name when Roblox gave one, else what the place calls
    /// it. Never empty.
    pub(super) fn name(&self, asset: &Asset) -> String {
        let own = self.made(&asset.key).map(|made| made.name.trim());
        match own.filter(|name| !name.is_empty()) {
            Some(name) => name.to_owned(),
            None if !asset.name.trim().is_empty() => asset.name.trim().to_owned(),
            None => match asset.id() {
                Some(id) => t!("assetmanager-unnamed", id = id),
                None => asset.key.uri(),
            },
        }
    }

    /// The asset's kind, by Roblox's word when only a script names it.
    pub(super) fn kind(&self, asset: &Asset) -> Kind {
        match (asset.kind, self.made(&asset.key)) {
            (Kind::Other, Some(made)) => Kind::of_type(&made.kind),
            (kind, _) => kind,
        }
    }

    /// Its maker's name, `None` while it isn't known.
    pub(super) fn maker(&self, key: &AssetRef) -> Option<&str> {
        if beside::name_of(key).is_some() {
            return Some(t!("assetmanager-local-maker"));
        }
        if self.rights(key) == Rights::Roblox {
            return Some("Roblox");
        }
        self.makers
            .get(&self.made(key)?.by)
            .map(String::as_str)
            .filter(|name| !name.is_empty())
    }

    pub(super) fn is_missing(&self, key: &AssetRef) -> bool {
        // A file beside the place is measured from the disk, every time.
        let gone = beside::name_of(key).is_some() && self.local_gone.contains(key);
        gone || self.presence_of(key) == Some(AssetPresence::Missing)
    }

    /// Whether Roblox refuses to hand it out: private to somebody else, or
    /// taken down.
    pub(super) fn is_refused(&self, key: &AssetRef) -> bool {
        // Somebody Roblox names the maker to can see it.
        self.presence_of(key) == Some(AssetPresence::Restricted) && self.made(key).is_none()
    }

    fn presence_of(&self, key: &AssetRef) -> Option<AssetPresence> {
        match key {
            AssetRef::Id(id) => self.presence.get(id).copied(),
            _ => None,
        }
    }

    pub(super) fn size(&self, key: &AssetRef) -> Option<Size> {
        self.sizes.get(key).copied()
    }

    pub(super) fn is_large(&self, key: &AssetRef) -> bool {
        self.size(key).is_some_and(Size::is_large)
    }
}

/// A file size, in the unit that suits it.
pub(super) fn bytes_label(bytes: u64) -> String {
    let kilobytes = bytes as f64 / 1024.;
    if kilobytes < 1024. {
        t!("assetmanager-size-kb", size = kilobytes.ceil() as u64)
    } else {
        t!(
            "assetmanager-size-mb",
            size = format!("{:.1}", kilobytes / 1024.)
        )
    }
}

#[cfg(test)]
#[path = "tests/facts.rs"]
pub(super) mod tests;
