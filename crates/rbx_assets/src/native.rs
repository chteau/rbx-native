//! Resolves `rbxasset://` paths against the Studio content packages Roblox
//! publishes on `setup.rbxcdn.com` (the same CDN Vinegar/Sober pull from).
//!
//! Nothing is embedded in this crate: packages are fetched on demand, cached
//! whole, then the one requested file is extracted from the cached zip. When
//! the CDN cannot serve a file, a local Sober or Windows Roblox install is
//! read as a last resort (see [`crate::sober`] and [`crate::local_install`]).

use std::collections::BTreeMap;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use crate::error::AssetError;
use crate::legacy::{self, LegacyIds};
use crate::local_install::LocalInstall;
use crate::sealed;
use crate::sober::Sober;

const SETUP_CDN: &str = "https://setup.rbxcdn.com";
/// The Studio build Roblox currently ships, the same endpoint Vinegar asks.
/// `setup.rbxcdn.com/versionQTStudio` was used before and stopped moving: it
/// still named a build from months back whose fonts package has no
/// `Arimo.json` or `BuilderSans.json`, so `Enum.Font.Arial` and the Builder
/// fonts fell back to a system face wherever no local install filled in.
const VERSION_ENDPOINT: &str =
    "https://clientsettings.roblox.com/v2/client-version/WindowsStudio64";
/// The player build, asked for a file Studio's packages dropped: the client
/// still ships `sounds/action_falling.ogg` (the character's falling loop)
/// where Studio's content-sounds only has an `.mp3` of it.
const PLAYER_VERSION_ENDPOINT: &str =
    "https://clientsettings.roblox.com/v2/client-version/WindowsPlayer";
/// Packages have been observed in the tens of MiB; anything past this is
/// almost certainly a manifest pointing at the wrong URL, not a real package.
#[cfg(not(target_arch = "wasm32"))]
const MAX_PACKAGE_DOWNLOAD_BYTES: u64 = 200 * 1024 * 1024;

/// When a package's last download failed, and why.
type Failed = Option<(Instant, String)>;

/// Whose turn it is to download each package, by where it is kept: loads
/// running side by side share a cache but not a [`NativeContent`].
static DOWNLOADS: Mutex<BTreeMap<PathBuf, Arc<Mutex<Failed>>>> = Mutex::new(BTreeMap::new());

/// Where a native file's bytes came from, which decides whether the caller
/// may keep them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Source {
    Cdn,
    Sober,
    LocalInstall,
}

impl Source {
    /// Whether the bytes may go into the asset cache.
    ///
    /// That cache is keyed by the file's path alone, so whatever is stored
    /// answers that path on every later run, CDN reachable or not. A local
    /// install is searched newest version first but falls through to older
    /// ones (see [`LocalInstall::read`]), so its copy can be years behind the
    /// CDN's, fine as a stopgap for one offline session, wrong as the
    /// permanent answer.
    pub(crate) fn is_cacheable(self) -> bool {
        self != Source::LocalInstall
    }
}

/// A native file's bytes together with where they came from.
pub(crate) struct Fetched {
    pub(crate) bytes: Vec<u8>,
    pub(crate) source: Source,
}

pub struct NativeContent {
    packages_dir: PathBuf,
    /// Built once here rather than per lookup: offline, every asset in a
    /// place misses the CDN and lands on it.
    local_install: Option<LocalInstall>,
    legacy: LegacyIds,
}

impl NativeContent {
    /// `packages_dir` is where downloaded package zips are cached
    /// (conventionally `<asset cache root>/native-packages/`).
    pub fn new(packages_dir: PathBuf) -> Self {
        Self {
            legacy: LegacyIds::new(packages_dir.clone()),
            packages_dir,
            local_install: LocalInstall::new(),
        }
    }

    /// Stands `local_install` in for the machine's own, so a test never
    /// depends on what is installed where it runs.
    #[cfg(test)]
    pub(crate) fn with_local_install(
        packages_dir: PathBuf,
        local_install: Option<LocalInstall>,
    ) -> Self {
        Self {
            legacy: LegacyIds::new(packages_dir.clone()),
            packages_dir,
            local_install,
        }
    }

    /// Fetches the single file at `path` (e.g. `"sky/sun.jpg"`) from whichever
    /// Studio content package contains it, or failing that from a local
    /// install. The caller decides what to keep from [`Fetched::source`].
    pub(crate) fn fetch(&self, path: &str) -> Result<Fetched, AssetError> {
        if sealed::is_sealed() {
            return Err(AssetError::NativeFileNotFound(path.to_string()));
        }
        self.fetch_from_cdn(path)
            .map(|bytes| Fetched {
                bytes,
                source: Source::Cdn,
            })
            .or_else(|cdn_err| self.fetch_fallback(path).ok_or(cdn_err))
    }

    /// The public asset Roblox serves for a classic `path` no package
    /// holds any more (see [`crate::legacy`]).
    pub(crate) fn legacy_id(&self, path: &str) -> Option<u64> {
        if sealed::is_sealed() {
            return None;
        }
        self.legacy.id_for(path, legacy::search_catalog)
    }

    /// The sources tried once the CDN has failed, in order.
    fn fetch_fallback(&self, path: &str) -> Option<Fetched> {
        self.fetch_from_sober(path)
            .map(|bytes| Fetched {
                bytes,
                source: Source::Sober,
            })
            .or_else(|| self.fetch_from_local_install(path))
    }

    fn fetch_from_cdn(&self, path: &str) -> Result<Vec<u8>, AssetError> {
        let candidates = package_candidates_for_path(path)
            .ok_or_else(|| AssetError::UnknownNativePackage("<none>", path.to_string()))?;

        let version = fetch_studio_version();
        let mut last_not_found = None;
        for package in candidates {
            let found = match &version {
                Ok(version) => match self.fetch_from_package(version, package, path) {
                    Err(AssetError::NativeFileNotFound(p)) => fetch_player_version()
                        .map_err(|_| AssetError::NativeFileNotFound(p))
                        .and_then(|player| self.fetch_from_package(&player, package, path)),
                    found => found,
                },
                // Offline, or Roblox unreachable: a package downloaded on an
                // earlier run still holds every file it held then, the
                // newest copy holding it wins.
                Err(_) => {
                    let mut found = None;
                    for zip_bytes in self.cached_packages(package) {
                        found = Some(extract_file_from_zip(&zip_bytes, path));
                        if matches!(found, Some(Ok(_))) {
                            break;
                        }
                    }
                    match found {
                        Some(found) => found,
                        None => continue,
                    }
                }
            };
            match found {
                Ok(bytes) => return Ok(bytes),
                Err(AssetError::NativeFileNotFound(p)) => last_not_found = Some(p),
                Err(other) => return Err(other),
            }
        }
        match (version, last_not_found) {
            (Err(err), None) => Err(err),
            (_, last_not_found) => Err(AssetError::NativeFileNotFound(
                last_not_found.unwrap_or_else(|| path.to_string()),
            )),
        }
    }

    /// The most recently written copy of `package` in the cache.
    #[cfg(test)]
    fn newest_cached_package(&self, package: &str) -> Option<Vec<u8>> {
        self.cached_packages(package).next()
    }

    /// Every copy of `package` in the cache, newest first, whatever build
    /// it came from (Studio's, or the player's for a file Studio dropped).
    fn cached_packages(&self, package: &str) -> impl Iterator<Item = Vec<u8>> {
        let suffix = format!("-{package}");
        let mut copies: Vec<_> = std::fs::read_dir(&self.packages_dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| entry.file_name().to_string_lossy().ends_with(&suffix))
            .map(|entry| {
                (
                    entry.metadata().and_then(|m| m.modified()).ok(),
                    entry.path(),
                )
            })
            .collect();
        copies.sort_by_key(|(modified, _)| std::cmp::Reverse(*modified));
        copies
            .into_iter()
            .filter_map(|(_, path)| std::fs::read(path).ok())
    }

    /// Best-effort extra fallback through a local Sober (Flatpak) install,
    /// tried only after the CDN attempt above has already failed. `None` on
    /// any failure (Sober not installed, never run, or the file absent from
    /// its APK too) so the caller keeps surfacing the original CDN error
    /// rather than a confusing Sober-specific one.
    fn fetch_from_sober(&self, path: &str) -> Option<Vec<u8>> {
        if !Sober::is_installed() {
            return None;
        }
        Sober::new()?.extract_texture(path).ok()
    }

    fn fetch_from_package(
        &self,
        version: &str,
        package: &'static str,
        path: &str,
    ) -> Result<Vec<u8>, AssetError> {
        let zip_bytes = self.package_zip_bytes(version, package)?;
        extract_file_from_zip(&zip_bytes, path)
    }

    fn package_zip_bytes(&self, version: &str, package: &str) -> Result<Vec<u8>, AssetError> {
        self.package_zip_through(version, package, http_get_bytes)
    }

    /// The package from the cache, or through `download`, which one thread
    /// runs while the others that want the same package wait for it: a place
    /// asks for dozens of files at once, and each worker fetched the same tens
    /// of MiB, six times as long on a slow connection.
    fn package_zip_through(
        &self,
        version: &str,
        package: &str,
        download: impl Fn(&str) -> Result<Vec<u8>, AssetError>,
    ) -> Result<Vec<u8>, AssetError> {
        let cache_path = self.packages_dir.join(format!("{version}-{package}"));
        if let Ok(bytes) = std::fs::read(&cache_path) {
            return Ok(bytes);
        }
        let asked = Instant::now();
        let turn = {
            let mut turns = DOWNLOADS.lock().unwrap_or_else(|e| e.into_inner());
            turns.entry(cache_path.clone()).or_default().clone()
        };
        let mut failed = turn.lock().unwrap_or_else(|e| e.into_inner());
        if let Ok(bytes) = std::fs::read(&cache_path) {
            return Ok(bytes);
        }
        // Whoever waited through a failure takes it for an answer, rather
        // than one after the other waiting for the next.
        if let Some((_, why)) = failed.as_ref().filter(|(when, _)| *when >= asked) {
            return Err(AssetError::Network(why.clone()));
        }
        // Note: `version` already carries the "version-" prefix returned by
        // versionQTStudio; don't prepend another one here.
        let url = format!("{SETUP_CDN}/{version}-{package}");
        match download(&url) {
            Ok(bytes) => {
                *failed = None;
                write_atomic(&cache_path, &bytes)?;
                Ok(bytes)
            }
            Err(err) => {
                *failed = Some((Instant::now(), err.to_string()));
                Err(err)
            }
        }
    }

    /// Best-effort extra fallback through a Roblox/Studio install on this
    /// machine (see [`LocalInstall`]), tried after the CDN and Sober have both
    /// failed. `None` when there is no install or it lacks the file.
    ///
    /// The bytes are tagged [`Source::LocalInstall`] so the resolver does not
    /// persist them: unlike the package zips above, which are cached by
    /// Studio version, its native-file cache has no version in the key.
    fn fetch_from_local_install(&self, path: &str) -> Option<Fetched> {
        let bytes = self.local_install.as_ref()?.read(path)?;
        Some(Fetched {
            bytes,
            source: Source::LocalInstall,
        })
    }
}

/// Maps a `rbxasset://` path's top-level directory to the Studio content
/// package(s) that can contain it, in the order they should be tried.
/// Case-blind like Studio on Windows: places saved by Roblox name
/// `rbxasset://Textures/SpawnLocation.png`.
fn package_candidates_for_path(path: &str) -> Option<Vec<&'static str>> {
    let top_level = path.split('/').next().unwrap_or("").to_ascii_lowercase();
    match top_level.as_str() {
        "textures" => Some(vec!["content-textures2.zip", "content-textures3.zip"]),
        // Studio's default skybox panels (`sky512_*.tex`) live in the textures
        // package under a `sky\` entry prefix, not in content-sky.zip with the
        // sun/moon (verified against the packages themselves); try the latter
        // first since it holds the common case.
        "sky" => Some(vec!["content-sky.zip", "content-textures3.zip"]),
        "fonts" => Some(vec!["content-fonts.zip"]),
        "sounds" => Some(vec!["content-sounds.zip"]),
        "models" => Some(vec!["content-models.zip"]),
        // The engine's own character meshes, `SpecialMesh` Head's among them.
        "avatar" => Some(vec!["content-avatar.zip"]),
        _ => None,
    }
}

/// Extracts a file from a Studio content package.
///
/// Packages are rooted at the `rbxasset://` directory (not `sky/` within the
/// zip), with nested entries using backslash separators. Fallbacks handle
/// slash-separated and `content/`-prefixed paths in case Roblox changes the
/// convention.
fn extract_file_from_zip(zip_bytes: &[u8], path: &str) -> Result<Vec<u8>, AssetError> {
    let mut archive =
        zip::ZipArchive::new(Cursor::new(zip_bytes)).map_err(|e| AssetError::Zip(e.to_string()))?;

    let remainder = path.split_once('/').map(|(_, rest)| rest).unwrap_or(path);
    let candidates = [
        remainder.replace('/', "\\"),
        remainder.to_string(),
        path.to_string(),
        // Some packages (e.g. content-textures3.zip's `sky\` entries) keep
        // the rbxasset directory itself as a backslash-joined path segment,
        // rather than rooting the zip at that directory like content-sky.zip.
        path.replace('/', "\\"),
        format!("content/{path}"),
    ];
    for candidate in candidates {
        if let Ok(mut entry) = archive.by_name(&candidate) {
            let mut buf = Vec::new();
            entry
                .read_to_end(&mut buf)
                .map_err(|e| AssetError::Zip(e.to_string()))?;
            return Ok(buf);
        }
    }
    Err(AssetError::NativeFileNotFound(path.to_string()))
}

/// Asked once per run: the answer moves weekly at most, and every native
/// file a place names would otherwise cost a round trip of its own. A
/// failure is not kept, so a run that starts offline picks the version up
/// once Roblox is reachable again.
fn fetch_studio_version() -> Result<String, AssetError> {
    static VERSION: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
    fetch_version(&VERSION, VERSION_ENDPOINT)
}

fn fetch_player_version() -> Result<String, AssetError> {
    static VERSION: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
    fetch_version(&VERSION, PLAYER_VERSION_ENDPOINT)
}

/// The build `endpoint` names, asked once per run.
fn fetch_version(
    slot: &std::sync::Mutex<Option<String>>,
    endpoint: &str,
) -> Result<String, AssetError> {
    let mut known = slot.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(version) = known.as_ref() {
        return Ok(version.clone());
    }
    let body = http_get_text(endpoint)?;
    let version = client_version_upload(&body)
        .ok_or_else(|| AssetError::Network(format!("{endpoint} named no clientVersionUpload")))?;
    *known = Some(version.clone());
    Ok(version)
}

/// `clientVersionUpload` out of the client-settings answer,
/// `{"version": "0.748.0.7481526", "clientVersionUpload": "version-8d7a1009c17e4ff8", ...}`.
fn client_version_upload(body: &str) -> Option<String> {
    let (_, rest) = body.split_once("\"clientVersionUpload\"")?;
    let (_, rest) = rest.split_once('"')?;
    let (value, _) = rest.split_once('"')?;
    value.starts_with("version-").then(|| value.to_string())
}

#[cfg(not(target_arch = "wasm32"))]
fn http_get_text(url: &str) -> Result<String, AssetError> {
    let mut response = rbx_net::agent()
        .get(url)
        .call()
        .map_err(|e| AssetError::Network(e.to_string()))?;
    response
        .body_mut()
        .read_to_string()
        .map_err(|e| AssetError::Network(e.to_string()))
}

#[cfg(not(target_arch = "wasm32"))]
fn http_get_bytes(url: &str) -> Result<Vec<u8>, AssetError> {
    let mut response = rbx_net::agent()
        .get(url)
        .call()
        .map_err(|e| AssetError::Network(e.to_string()))?;
    check_content_length(url, response.headers())?;
    // ureq caps in-memory body reads at 10 MiB by default: content packages
    // are typically 20-50 MiB, so we override that limit with our safety check.
    response
        .body_mut()
        .with_config()
        .limit(MAX_PACKAGE_DOWNLOAD_BYTES)
        .read_to_vec()
        .map_err(|e| AssetError::Network(e.to_string()))
}

#[cfg(not(target_arch = "wasm32"))]
fn check_content_length(url: &str, headers: &ureq::http::HeaderMap) -> Result<(), AssetError> {
    let Some(len) = headers
        .get(ureq::http::header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok())
    else {
        return Ok(());
    };
    if len > MAX_PACKAGE_DOWNLOAD_BYTES {
        return Err(AssetError::PackageTooLarge {
            package: url.to_string(),
            size_mb: len as f64 / (1024.0 * 1024.0),
            limit_mb: MAX_PACKAGE_DOWNLOAD_BYTES / (1024 * 1024),
        });
    }
    Ok(())
}

// A browser has no HTTP client this crate could block on, and Roblox's CDNs
// send no CORS headers a page could read them through anyway: a wasm build
// reaches its assets through `rbxview --serve` instead (see `rbx_viewer`).
#[cfg(target_arch = "wasm32")]
fn http_get_text(_url: &str) -> Result<String, AssetError> {
    Err(AssetError::Network("no HTTP client on wasm".to_string()))
}

#[cfg(target_arch = "wasm32")]
fn http_get_bytes(_url: &str) -> Result<Vec<u8>, AssetError> {
    Err(AssetError::Network("no HTTP client on wasm".to_string()))
}

pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), AssetError> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent).map_err(|e| AssetError::Network(e.to_string()))?;
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    // One temp file per write: two threads rewriting the same entry must
    // not share one, or a reader can see it half-written.
    static WRITES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = WRITES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp_path = parent.join(format!("{file_name}.tmp-{}-{n}", std::process::id()));
    std::fs::write(&tmp_path, bytes).map_err(|e| AssetError::Network(e.to_string()))?;
    std::fs::rename(&tmp_path, path).map_err(|e| AssetError::Network(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_textures_to_both_packages_in_order() {
        assert_eq!(
            package_candidates_for_path("textures/SpawnLocation.png"),
            Some(vec!["content-textures2.zip", "content-textures3.zip"])
        );
        assert_eq!(
            package_candidates_for_path("Textures/SpawnLocation.png"),
            Some(vec!["content-textures2.zip", "content-textures3.zip"])
        );
    }

    #[test]
    fn maps_sky_fonts_sounds_models() {
        assert_eq!(
            package_candidates_for_path("sky/sun.jpg"),
            Some(vec!["content-sky.zip", "content-textures3.zip"])
        );
        assert_eq!(
            package_candidates_for_path("fonts/foo.ttf"),
            Some(vec!["content-fonts.zip"])
        );
        assert_eq!(
            package_candidates_for_path("sounds/foo.ogg"),
            Some(vec!["content-sounds.zip"])
        );
        assert_eq!(
            package_candidates_for_path("models/foo.mesh"),
            Some(vec!["content-models.zip"])
        );
        assert_eq!(
            package_candidates_for_path("avatar/heads/head.mesh"),
            Some(vec!["content-avatar.zip"])
        );
    }

    #[test]
    fn unknown_top_level_directory_has_no_candidates() {
        assert_eq!(package_candidates_for_path("unknown/foo.bin"), None);
    }

    fn build_test_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut buf = Vec::new();
        {
            let mut writer = zip::ZipWriter::new(Cursor::new(&mut buf));
            let options: zip::write::FileOptions<'_, ()> = zip::write::FileOptions::default()
                .compression_method(zip::CompressionMethod::Stored);
            for (name, data) in entries {
                writer.start_file(*name, options).unwrap();
                std::io::Write::write_all(&mut writer, data).unwrap();
            }
            writer.finish().unwrap();
        }
        buf
    }

    /// This is the layout actually observed in `content-sky.zip`: the
    /// package root is the `sky/` directory, so the entry is just `sun.jpg`.
    #[test]
    fn extracts_package_root_entry() {
        let zip = build_test_zip(&[("sun.jpg", b"jpegdata")]);
        assert_eq!(
            extract_file_from_zip(&zip, "sky/sun.jpg").unwrap(),
            b"jpegdata"
        );
    }

    /// Observed in `content-models.zip`: nested paths use a backslash, not a
    /// forward slash.
    #[test]
    fn extracts_backslash_nested_entry() {
        let zip = build_test_zip(&[("AnimationEditor\\Gui.rbxm", b"rbxmdata")]);
        assert_eq!(
            extract_file_from_zip(&zip, "models/AnimationEditor/Gui.rbxm").unwrap(),
            b"rbxmdata"
        );
    }

    #[test]
    fn extracts_direct_path_entry() {
        let zip = build_test_zip(&[("sky/sun.jpg", b"jpegdata")]);
        assert_eq!(
            extract_file_from_zip(&zip, "sky/sun.jpg").unwrap(),
            b"jpegdata"
        );
    }

    /// Observed in content-textures3.zip: the default skybox panels sit under
    /// a `sky\` entry prefix that matches the `rbxasset://` path's own
    /// directory segment, unlike content-sky.zip which roots at it instead.
    #[test]
    fn extracts_entry_keeping_the_directory_segment_backslash_joined() {
        let zip = build_test_zip(&[("sky\\sky512_up.tex", b"ddsdata")]);
        assert_eq!(
            extract_file_from_zip(&zip, "sky/sky512_up.tex").unwrap(),
            b"ddsdata"
        );
    }

    #[test]
    fn extracts_content_prefixed_entry() {
        let zip = build_test_zip(&[("content/sky/sun.jpg", b"jpegdata")]);
        assert_eq!(
            extract_file_from_zip(&zip, "sky/sun.jpg").unwrap(),
            b"jpegdata"
        );
    }

    #[test]
    fn missing_entry_is_reported() {
        let zip = build_test_zip(&[("sky/moon.jpg", b"x")]);
        let err = extract_file_from_zip(&zip, "sky/sun.jpg");
        assert!(matches!(err, Err(AssetError::NativeFileNotFound(_))));
    }

    #[test]
    fn content_length_under_limit_is_accepted() {
        let mut headers = ureq::http::HeaderMap::new();
        headers.insert(ureq::http::header::CONTENT_LENGTH, "1024".parse().unwrap());
        assert!(check_content_length("http://example.test/pkg.zip", &headers).is_ok());
    }

    #[test]
    fn content_length_over_limit_is_rejected() {
        let mut headers = ureq::http::HeaderMap::new();
        let too_big = MAX_PACKAGE_DOWNLOAD_BYTES + 1;
        headers.insert(
            ureq::http::header::CONTENT_LENGTH,
            too_big.to_string().parse().unwrap(),
        );
        let err = check_content_length("http://example.test/pkg.zip", &headers);
        assert!(matches!(err, Err(AssetError::PackageTooLarge { .. })));
    }

    #[test]
    fn missing_content_length_is_accepted() {
        let headers = ureq::http::HeaderMap::new();
        assert!(check_content_length("http://example.test/pkg.zip", &headers).is_ok());
    }

    fn install_with(file: &str, bytes: &[u8]) -> LocalInstall {
        let versions = std::env::temp_dir().join(format!(
            "rbx_assets_native_test_{}_{}",
            std::process::id(),
            file.replace('/', "_")
        ));
        let path = versions.join("version-aaaa").join("content").join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
        LocalInstall::with_versions_dir(versions)
    }

    // The asset cache is keyed by path alone and outlives the session, so a
    // local copy, possibly from an old version, must not be kept in it.
    #[test]
    fn a_file_read_from_a_local_install_is_not_cacheable() {
        let native = NativeContent::with_local_install(
            std::env::temp_dir(),
            Some(install_with("textures/x.png", b"local")),
        );

        let fetched = native.fetch_from_local_install("textures/x.png").unwrap();

        assert_eq!(fetched.bytes, b"local");
        assert_eq!(fetched.source, Source::LocalInstall);
        assert!(!fetched.source.is_cacheable());
    }

    #[test]
    fn cdn_and_sober_bytes_stay_cacheable() {
        assert!(Source::Cdn.is_cacheable());
        assert!(Source::Sober.is_cacheable());
    }

    #[test]
    fn no_local_install_means_no_local_fallback() {
        let native = NativeContent::with_local_install(std::env::temp_dir(), None);
        assert!(native.fetch_from_local_install("textures/x.png").is_none());
    }

    #[test]
    fn the_studio_version_is_read_off_client_settings() {
        let body = r#"{
 "version": "0.748.0.7481526",
 "clientVersionUpload": "version-8d7a1009c17e4ff8",
 "bootstrapperVersion": ""
}"#;
        assert_eq!(
            client_version_upload(body).as_deref(),
            Some("version-8d7a1009c17e4ff8")
        );
        assert_eq!(client_version_upload(r#"{"version": "0.748"}"#), None);
        assert_eq!(
            client_version_upload(r#"{"clientVersionUpload": ""}"#),
            None
        );
    }

    // Offline the version can't be asked, and the package from the last run
    // that could still answers, whichever build it came from.
    #[test]
    fn the_newest_cached_copy_of_a_package_answers_without_a_version() {
        let dir =
            std::env::temp_dir().join(format!("rbx_assets_native_packages_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let write = |name: &str, bytes: &[u8], age: u64| {
            let path = dir.join(name);
            std::fs::write(&path, bytes).unwrap();
            let when = std::time::SystemTime::now() - std::time::Duration::from_secs(age);
            std::fs::File::options()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(when)
                .unwrap();
        };
        write("version-old-content-fonts.zip", b"old", 600);
        write("version-new-content-fonts.zip", b"new", 60);
        write("version-newer-content-sky.zip", b"sky", 0);
        let native = NativeContent::with_local_install(dir.clone(), None);

        assert_eq!(
            native.newest_cached_package("content-fonts.zip").as_deref(),
            Some(&b"new"[..])
        );
        assert_eq!(native.newest_cached_package("content-models.zip"), None);
        // A file the newest copy dropped is still read off an older one.
        assert_eq!(
            native
                .cached_packages("content-fonts.zip")
                .collect::<Vec<_>>(),
            [b"new".to_vec(), b"old".to_vec()]
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Six threads after the same package, through a download that takes a
    /// moment: how many downloads it took, and what each thread got.
    fn six_at_once(
        name: &str,
        answer: impl Fn() -> Result<Vec<u8>, AssetError> + Sync,
    ) -> (usize, Vec<Result<Vec<u8>, String>>) {
        let dir = std::env::temp_dir().join(format!("{name}_{}", std::process::id()));
        let downloads = std::sync::atomic::AtomicUsize::new(0);
        let start = std::sync::Barrier::new(6);
        let got = std::thread::scope(|scope| {
            let threads: Vec<_> = (0..6)
                .map(|_| {
                    scope.spawn(|| {
                        let native = NativeContent::with_local_install(dir.clone(), None);
                        start.wait();
                        native
                            .package_zip_through("version-a", "content-sky.zip", |_| {
                                downloads.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                                std::thread::sleep(std::time::Duration::from_millis(300));
                                answer()
                            })
                            .map_err(|e| e.to_string())
                    })
                })
                .collect();
            threads.into_iter().map(|t| t.join().unwrap()).collect()
        });
        let _ = std::fs::remove_dir_all(dir);
        (downloads.into_inner(), got)
    }

    #[test]
    fn threads_after_the_same_package_download_it_once() {
        let (downloads, got) =
            six_at_once("rbx_assets_one_download", || Ok(b"the package".to_vec()));
        assert_eq!(downloads, 1);
        assert!(got.iter().all(|g| g.as_deref() == Ok(b"the package")));
    }

    #[test]
    fn threads_that_waited_through_a_failed_download_do_not_each_try_again() {
        let (downloads, got) = six_at_once("rbx_assets_failed_download", || {
            Err(AssetError::Network("no route".into()))
        });
        assert_eq!(downloads, 1);
        assert!(got.iter().all(|g| g.is_err()), "{got:?}");
    }
}
