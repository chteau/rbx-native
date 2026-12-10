//! The GitHub release the updater reads, and which of its files is ours.
//! The names are the release workflow's (`.github/workflows/release.yml`).

use semver::Version;
use serde::Deserialize;

pub(super) const REPO: &str = "chteau/rbx-native";
pub(super) const SUMS: &str = "SHA256SUMS";
pub(super) const SIGNATURE: &str = "SHA256SUMS.minisig";

/// The target triple this binary was built for, among the three the
/// release workflow builds.
pub(super) const TARGET: Option<&str> = if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
    Some("x86_64-unknown-linux-gnu")
} else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
    Some("aarch64-apple-darwin")
} else if cfg!(all(windows, target_arch = "x86_64")) {
    Some("x86_64-pc-windows-msvc")
} else if cfg!(all(target_os = "android", target_arch = "aarch64")) {
    Some("aarch64-linux-android")
} else if cfg!(all(target_os = "android", target_arch = "x86_64")) {
    Some("x86_64-linux-android")
} else {
    None
};

/// The executable's name inside a package. Lowercase on Linux, where
/// commands are; Windows and macOS file systems ignore case, so
/// `rbxnative` names it everywhere.
pub(super) const EXE_NAME: &str = if cfg!(windows) {
    "RbxNative.exe"
} else if cfg!(target_os = "macos") {
    "RbxNative"
} else {
    "rbxnative"
};

/// What the Linux 0.1.0 package called the executable (see
/// `compat::migrate_legacy_name`).
#[cfg(unix)]
pub(super) const LEGACY_EXE_NAME: &str = "rbxstudio";

/// The release's page, for the toast's "What's new" link. The release JSON
/// isn't signed, so anything off this repo's GitHub pages is replaced by
/// the releases list rather than opened.
pub(super) fn notes_page(html_url: &str) -> String {
    let releases = format!("https://github.com/{REPO}/releases");
    match html_url.strip_prefix(&releases) {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => html_url.to_owned(),
        _ => releases,
    }
}

#[derive(Debug, Deserialize)]
pub(super) struct Release {
    pub(super) tag_name: String,
    pub(super) html_url: String,
    #[serde(default)]
    pub(super) prerelease: bool,
    #[serde(default)]
    pub(super) draft: bool,
    #[serde(default)]
    pub(super) assets: Vec<Asset>,
    /// The release notes, Markdown.
    #[serde(default)]
    pub(super) body: String,
}

#[derive(Debug, Deserialize)]
pub(super) struct Asset {
    pub(super) name: String,
    pub(super) browser_download_url: String,
    #[serde(default)]
    pub(super) size: u64,
}

impl Release {
    pub(super) fn parse(json: &str) -> Result<Release, String> {
        serde_json::from_str(json)
            .map_err(|error| t!("updater-error-release-unreadable", error = error))
    }

    pub(super) fn version(&self) -> Result<Version, String> {
        parse_tag(&self.tag_name)
    }

    /// Whether this is a published, non-prerelease version above `current`.
    pub(super) fn is_newer_than(&self, current: &Version) -> Result<bool, String> {
        let version = self.version()?;
        Ok(!self.prerelease && !self.draft && version.pre.is_empty() && version > *current)
    }

    pub(super) fn asset(&self, name: &str) -> Result<&Asset, String> {
        self.assets
            .iter()
            .find(|asset| asset.name == name)
            .ok_or_else(|| t!("updater-error-no-asset", tag = self.tag_name, name = name))
    }
}

pub(super) fn package_name(version: &Version, target: &str) -> String {
    let extension = if target.contains("windows") {
        "zip"
    } else {
        "tar.gz"
    };
    format!("RbxNative-{version}-{target}.{extension}")
}

/// The Linux AppImage, which replaces itself whole rather than unpacking.
pub(super) fn appimage_name(version: &Version) -> String {
    format!("RbxNative-{version}-x86_64.AppImage")
}

/// `v0.2.0` or `0.2.0`.
/// The Android release asset for an app built for `target`, signed with
/// the release keystore (`.github/workflows/android.yml`).
pub(super) fn apk_name(version: &Version, target: &str) -> String {
    let abi = if target.starts_with("aarch64") {
        "arm64"
    } else {
        "x86_64"
    };
    format!("RbxNative-{version}-android-{abi}.apk")
}

pub(super) fn parse_tag(tag: &str) -> Result<Version, String> {
    Version::parse(tag.strip_prefix('v').unwrap_or(tag))
        .map_err(|error| t!("updater-error-tag", tag = tag, error = error))
}
