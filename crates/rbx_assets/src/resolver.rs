//! Resolves an [`AssetRef`] to bytes, using the disk cache and falling back
//! to a network fetcher for numeric ids or to [`NativeContent`] for
//! `rbxasset://` paths.

use std::collections::HashMap;
use std::sync::Mutex;

use crate::asset_ref::AssetRef;
use crate::cache::AssetCache;
use crate::error::{AssetError, FetchError};
use crate::native::{Fetched, NativeContent};
use crate::sealed;
use crate::sniff::{sniff, AssetKind};

/// Resolved asset bytes, together with their sniffed format.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    pub bytes: Vec<u8>,
    pub kind: AssetKind,
}

/// The network side of resolving a numeric asset id.
///
/// This crate never talks to the network itself for `rbxassetid://`
/// references, the real implementation lives in the viewer, backed by
/// `rbx_cloud`. Kept as a trait so this crate stays testable offline via
/// [`MemoryFetcher`].
///
/// `Send + Sync` is part of the contract: callers resolve a batch of assets
/// from a handful of threads through a single shared [`AssetResolver`].
pub trait AssetFetcher: Send + Sync {
    fn fetch_id(&self, id: u64) -> Result<Vec<u8>, FetchError>;

    /// The image an `rbxthumb://` content id names (`spec` is what follows
    /// the scheme), for a fetcher that can reach the thumbnails service.
    fn fetch_thumb(&self, _spec: &str) -> Result<Vec<u8>, FetchError> {
        Err(FetchError::NotFound(0))
    }

    /// Whether this fetcher reads the asset cache itself, so a caller
    /// should not look there first (a Local Run recording keeps cache hits
    /// too).
    fn caches(&self) -> bool {
        false
    }

    /// Whether what it fetches is Roblox's and may be read from and kept in
    /// the disk asset cache. An in-memory fetcher's (a test's made-up
    /// assets under small ids) is not: kept, it stood in for the real asset
    /// of that id in every later run on the machine.
    fn keeps(&self) -> bool {
        true
    }
}

/// Combines the disk cache, a network fetcher and native content resolution
/// into a single entry point for turning an [`AssetRef`] into bytes.
pub struct AssetResolver {
    cache: AssetCache,
    fetcher: Box<dyn AssetFetcher>,
    native: NativeContent,
}

impl AssetResolver {
    pub fn new(cache: AssetCache, fetcher: Box<dyn AssetFetcher>, native: NativeContent) -> Self {
        Self {
            cache,
            fetcher,
            native,
        }
    }

    pub fn resolve(&self, r: &AssetRef) -> Result<Asset, AssetError> {
        if let Some(store) = sealed::store() {
            let bytes = store.get(r).ok_or_else(|| absent(r))?;
            let kind = sniff(&bytes);
            return Ok(Asset { bytes, kind });
        }
        let bytes = match r {
            AssetRef::Empty => return Err(AssetError::Empty),
            AssetRef::Thumb(spec) => self.resolve_thumb(spec)?,
            AssetRef::Id(id) => self.resolve_id(*id)?,
            AssetRef::Native(path) => self.resolve_native(path)?,
        };
        let kind = sniff(&bytes);
        Ok(Asset { bytes, kind })
    }

    pub fn cache(&self) -> &AssetCache {
        &self.cache
    }

    /// A thumbnail changes (a new avatar, a new icon), so the web answers
    /// first; the copy kept from the last answer stands in when it can't.
    fn resolve_thumb(&self, spec: &str) -> Result<Vec<u8>, AssetError> {
        match self.fetcher.fetch_thumb(spec) {
            Ok(bytes) => {
                self.cache.put_thumb(spec, &bytes)?;
                Ok(bytes)
            }
            Err(err) => self.cache.get_thumb(spec).ok_or(err.into()),
        }
    }

    fn resolve_id(&self, id: u64) -> Result<Vec<u8>, AssetError> {
        if let Some(bytes) = self.cache.get_id(id) {
            return Ok(bytes);
        }
        let bytes = self.fetcher.fetch_id(id)?;
        self.cache.put_id(id, &bytes)?;
        Ok(bytes)
    }

    fn resolve_native(&self, path: &str) -> Result<Vec<u8>, AssetError> {
        // Before the retired file itself, which an older package or cache
        // still holds: Studio draws the current one whatever is on disk.
        if let Some(Ok(bytes)) = font_replacement(path).map(|current| self.resolve_native(current))
        {
            // Under the path too, so an offline pack pins it.
            if self.cache.get_native(path).as_ref() != Some(&bytes) {
                self.cache.put_native(path, &bytes)?;
            }
            return Ok(bytes);
        }
        if let Some(bytes) = self.cache.get_native(path) {
            return Ok(bytes);
        }
        let Fetched { bytes, source } = match self.native.fetch(path) {
            Ok(fetched) => fetched,
            Err(err) => return self.resolve_stand_in(path, err),
        };
        if source.is_cacheable() {
            self.cache.put_native(path, &bytes)?;
        }
        Ok(bytes)
    }

    /// A file no package or install serves, through the catalogue asset
    /// that stands in for it: Roblox's own upload of it (from the shipped
    /// id list, else the Creator Store search), then [`SUBSTITUTES`]. Kept under the path too,
    /// so an offline pack pins it and an offline run finds it as it is. `err` when neither
    /// knows the path or the asset can't be had.
    fn resolve_stand_in(&self, path: &str, err: AssetError) -> Result<Vec<u8>, AssetError> {
        let Some(id) = self.native.legacy_id(path).or_else(|| substitute_for(path)) else {
            return Err(err);
        };
        // The path's own error, with why its stand-in couldn't be had either
        // (offline with it not cached yet, a denied download).
        let bytes = self
            .resolve_id(id)
            .map_err(|why| AssetError::StandInFailed(Box::new(err), id, why.to_string()))?;
        self.cache.put_native(path, &bytes)?;
        Ok(bytes)
    }
}

/// What a sealed process says of an asset it didn't bring: an answer for
/// good, so nothing asks again.
fn absent(reference: &AssetRef) -> AssetError {
    match reference {
        AssetRef::Empty => AssetError::Empty,
        AssetRef::Id(id) => FetchError::NotFound(*id).into(),
        AssetRef::Thumb(_) => FetchError::NotFound(0).into(),
        AssetRef::Native(path) => AssetError::NativeFileNotFound(path.clone()),
    }
}

/// Public catalogue assets standing in for `rbxasset://` files the Studio
/// content packages on the CDN do not hold (or may stop holding): a place
/// that names one still shows what Studio shows. Tried only after the
/// package itself has answered "not there", so a package that does carry
/// the file wins.
const SUBSTITUTES: [(&str, u64); 3] = [
    // `SpawnLocation`'s own decal, absent from every content-textures package.
    ("textures/SpawnLocation.png", 6891610111),
    // The image an `ImageLabel` shows before it is given one.
    ("textures/ui/GuiImagePlaceholder.png", 6293578665),
    // The death sound the character sounds name, in no package of Studio's or
    // the player's: the real client plays Roblox's "Official OOF Sound
    // Effect" (matched against a Sober capture of five deaths, correlation
    // 0.996, the same 0.33 s).
    ("sounds/uuhhh.mp3", 79348298352567),
];

/// Font files and families the content packages dropped, and the ones the
/// client draws in their place (`Enum.Font`'s notes: Gotham is Montserrat,
/// Arial is Arimo). An old place's `FontFace` still names the retired family,
/// whose JSON (from an older package or a local install) names the retired
/// faces, so each one is served the current file of the same weight, and the
/// retired one only when that can't be had.
const FONT_REPLACEMENTS: [(&str, &str); 8] = [
    (
        "fonts/families/GothamSSm.json",
        "fonts/families/Montserrat.json",
    ),
    ("fonts/GothamSSm-Book.otf", "fonts/Montserrat-Regular.ttf"),
    ("fonts/GothamSSm-Medium.otf", "fonts/Montserrat-Medium.ttf"),
    ("fonts/GothamSSm-Bold.otf", "fonts/Montserrat-Bold.ttf"),
    ("fonts/GothamSSm-Black.otf", "fonts/Montserrat-Black.ttf"),
    ("fonts/families/Arial.json", "fonts/families/Arimo.json"),
    ("fonts/arial.ttf", "fonts/Arimo-Regular.ttf"),
    ("fonts/arialbd.ttf", "fonts/Arimo-Bold.ttf"),
];

/// The current file standing in for the retired font file `path`, see
/// [`FONT_REPLACEMENTS`]. Case-blind, like [`substitute_for`].
fn font_replacement(path: &str) -> Option<&'static str> {
    let path = path.replace('\\', "/");
    FONT_REPLACEMENTS
        .iter()
        .find(|(retired, _)| retired.eq_ignore_ascii_case(path.trim_start_matches('/')))
        .map(|(_, current)| *current)
}

/// The catalogue asset that stands in for `path`, if any, see [`SUBSTITUTES`].
/// Case-blind, like `rbxasset://` paths in Studio.
pub fn substitute_for(path: &str) -> Option<u64> {
    SUBSTITUTES
        .iter()
        .find(|(native, _)| native.eq_ignore_ascii_case(path))
        .map(|(_, id)| *id)
}

/// Whether asset `id` is known to be Roblox's own copy of a content file: a
/// stand-in from [`SUBSTITUTES`] or one of the classic uploads. `false` only
/// means it isn't on those lists.
pub fn is_roblox_upload(id: u64) -> bool {
    SUBSTITUTES.iter().any(|(_, theirs)| *theirs == id) || crate::legacy::is_shipped_upload(id)
}

/// An in-memory [`AssetFetcher`] for tests: no network, just a lookup table.
#[derive(Default)]
pub struct MemoryFetcher {
    assets: Mutex<HashMap<u64, Vec<u8>>>,
}

impl MemoryFetcher {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&self, id: u64, bytes: Vec<u8>) {
        self.assets.lock().unwrap().insert(id, bytes);
    }
}

impl AssetFetcher for MemoryFetcher {
    fn keeps(&self) -> bool {
        false
    }

    fn fetch_id(&self, id: u64) -> Result<Vec<u8>, FetchError> {
        self.assets
            .lock()
            .unwrap()
            .get(&id)
            .cloned()
            .ok_or(FetchError::NotFound(id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native::NativeContent;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    fn temp_cache() -> AssetCache {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "rbx_assets_resolver_test_{}_{n}",
            std::process::id()
        ));
        AssetCache::new(Some(dir)).unwrap()
    }

    fn resolver_with(fetcher: MemoryFetcher) -> AssetResolver {
        let cache = temp_cache();
        let native = NativeContent::new(cache.native_packages_dir());
        AssetResolver::new(cache, Box::new(fetcher), native)
    }

    #[test]
    fn resolves_id_via_fetcher_and_sniffs_kind() {
        let fetcher = MemoryFetcher::new();
        fetcher.insert(1, vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]);
        let resolver = resolver_with(fetcher);
        let asset = resolver.resolve(&AssetRef::Id(1)).unwrap();
        assert_eq!(asset.kind, AssetKind::Png);
    }

    #[test]
    fn caches_id_after_first_fetch() {
        let fetcher = MemoryFetcher::new();
        fetcher.insert(1, b"stuff".to_vec());
        let resolver = resolver_with(fetcher);
        resolver.resolve(&AssetRef::Id(1)).unwrap();
        // A second resolve must hit the cache: drop the fetcher's ability to
        // answer by resolving an id it was never told about but that's now cached.
        assert_eq!(resolver.cache.get_id(1), Some(b"stuff".to_vec()));
    }

    #[test]
    fn missing_id_surfaces_fetch_error() {
        let resolver = resolver_with(MemoryFetcher::new());
        let err = resolver.resolve(&AssetRef::Id(999));
        assert!(matches!(
            err,
            Err(AssetError::Fetch(FetchError::NotFound(999)))
        ));
    }

    #[test]
    fn only_the_files_the_packages_lack_have_a_substitute() {
        assert_eq!(
            substitute_for("textures/SpawnLocation.png"),
            Some(6891610111)
        );
        assert_eq!(
            substitute_for("Textures/SpawnLocation.png"),
            Some(6891610111)
        );
        assert_eq!(
            substitute_for("textures/ui/GuiImagePlaceholder.png"),
            Some(6293578665)
        );
        assert_eq!(substitute_for("sounds/uuhhh.mp3"), Some(79348298352567));
        assert_eq!(substitute_for("sky/sun.jpg"), None);
    }

    #[test]
    fn retired_font_files_map_to_the_current_family_of_the_same_weight() {
        assert_eq!(
            font_replacement("fonts/GothamSSm-Book.otf"),
            Some("fonts/Montserrat-Regular.ttf")
        );
        assert_eq!(
            font_replacement("fonts\\GothamSSm-Black.otf"),
            Some("fonts/Montserrat-Black.ttf")
        );
        assert_eq!(
            font_replacement("fonts/families/gothamssm.json"),
            Some("fonts/families/Montserrat.json")
        );
        assert_eq!(
            font_replacement("fonts/Arial.ttf"),
            Some("fonts/Arimo-Regular.ttf")
        );
        // Every stand-in is a current file, never another retired one.
        for (_, current) in FONT_REPLACEMENTS {
            assert_eq!(font_replacement(current), None);
        }
    }

    // A machine that once cached the real Gotham kept drawing it, wider than
    // the Montserrat Studio draws.
    #[test]
    fn a_retired_font_still_cached_gives_way_to_the_current_one() {
        let cache = temp_cache();
        let native = NativeContent::with_local_install(cache.native_packages_dir(), None);
        cache
            .put_native("fonts/GothamSSm-Book.otf", b"old")
            .unwrap();
        cache
            .put_native("fonts/Montserrat-Regular.ttf", b"new")
            .unwrap();
        let resolver = AssetResolver::new(cache, Box::new(MemoryFetcher::new()), native);
        let book = AssetRef::Native("fonts/GothamSSm-Book.otf".into());

        assert_eq!(resolver.resolve(&book).unwrap().bytes, b"new");
        let kept = resolver.cache().get_native("fonts/GothamSSm-Book.otf");
        assert_eq!(
            kept.as_deref(),
            Some(b"new".as_slice()),
            "for an offline pack"
        );
    }

    // `icons/` has no content package, so nothing here reaches the network:
    // the cached search answer names the id and the fetcher serves it.
    #[test]
    fn a_classic_path_no_package_holds_resolves_through_its_catalogue_id() {
        let cache = temp_cache();
        let packages = cache.native_packages_dir();
        std::fs::create_dir_all(&packages).unwrap();
        std::fs::write(
            packages.join("legacy-content-ids.tsv"),
            "icons/lock_dn.png\t23629186\n",
        )
        .unwrap();
        let fetcher = MemoryFetcher::new();
        fetcher.insert(23629186, b"png".to_vec());
        let native = NativeContent::with_local_install(packages, None);
        let resolver = AssetResolver::new(cache, Box::new(fetcher), native);

        let asset = resolver
            .resolve(&AssetRef::Native("Icons/lock_dn.png".into()))
            .unwrap();

        assert_eq!(asset.bytes, b"png");
        assert!(resolver
            .cache
            .contains(&AssetRef::Native("Icons/lock_dn.png".into())));
    }

    #[test]
    fn empty_ref_is_an_error() {
        let resolver = resolver_with(MemoryFetcher::new());
        assert!(matches!(
            resolver.resolve(&AssetRef::Empty),
            Err(AssetError::Empty)
        ));
    }
}
