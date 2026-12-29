//! What Apple's systems want around a player: a folder with an
//! `Info.plist`, and for a phone that folder in a zip.
//!
//! A phone only starts what is signed for it by an Apple account, which is
//! the maker's to do: the app comes out unsigned.

use super::zip::Zip;
use super::SIDECAR;

/// What a Mach-O program says it runs on.
const MACOS: u32 = 1;
const IOS: u32 = 2;

/// Whether `program` was built for a phone.
pub(super) fn for_ios(program: &[u8]) -> bool {
    platform(program) == Some(IOS)
}

/// Whether `program` could be a Mac's: a universal one says it further in.
pub(super) fn for_macos(program: &[u8]) -> bool {
    match program.get(..4) {
        Some([0xca, 0xfe, 0xba, 0xbe]) => true,
        Some([0xcf, 0xfa, 0xed, 0xfe]) => platform(program).is_none_or(|on| on == MACOS),
        _ => false,
    }
}

fn platform(program: &[u8]) -> Option<u32> {
    const BUILD_VERSION: u32 = 0x32;
    const IOS_VERSION: u32 = 0x25;
    const HEADER: usize = 32;
    if program.get(..4)? != [0xcf, 0xfa, 0xed, 0xfe] {
        return None;
    }
    let number = |at: usize| {
        let bytes = program.get(at..at.checked_add(4)?)?;
        Some(u32::from_le_bytes(bytes.try_into().ok()?))
    };
    let mut at = HEADER;
    for _ in 0..number(16)? {
        match number(at)? {
            BUILD_VERSION => return number(at + 8),
            IOS_VERSION => return Some(IOS),
            _ => at = at.checked_add(number(at + 4)?.max(8) as usize)?,
        }
    }
    None
}

/// What an app is called: to the eye, on disk, and to the system.
pub(super) struct Names<'a> {
    pub title: &'a str,
    pub file: &'a str,
    pub id: &'a str,
    /// The game is played with others.
    pub network: bool,
}

/// What the system shows when the game first looks for others nearby.
const LOCAL_NETWORK: &str = "\t<key>NSLocalNetworkUsageDescription</key>\
<string>To play with people on the same network.</string>\n";

fn plist(names: &Names, more: &str) -> String {
    let network = match names.network {
        true => LOCAL_NETWORK,
        false => "",
    };
    let escape = |text: &str| {
        text.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleName</key><string>{title}</string>
	<key>CFBundleDisplayName</key><string>{title}</string>
	<key>CFBundleExecutable</key><string>{file}</string>
	<key>CFBundleIdentifier</key><string>{id}</string>
	<key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
	<key>CFBundlePackageType</key><string>APPL</string>
	<key>CFBundleShortVersionString</key><string>1.0</string>
	<key>CFBundleVersion</key><string>1</string>
{more}{network}</dict>
</plist>
"#,
        title = escape(names.title),
        file = escape(names.file),
        id = names.id,
    )
}

pub(super) fn mac_plist(names: &Names) -> String {
    plist(names, "\t<key>NSHighResolutionCapable</key><true/>\n")
}

fn ios_plist(names: &Names, icon: bool) -> String {
    let mut more =
        r#"	<key>CFBundleSupportedPlatforms</key><array><string>iPhoneOS</string></array>
	<key>DTPlatformName</key><string>iphoneos</string>
	<key>LSRequiresIPhoneOS</key><true/>
	<key>MinimumOSVersion</key><string>14.0</string>
	<key>UIDeviceFamily</key><array><integer>1</integer><integer>2</integer></array>
	<key>UIRequiredDeviceCapabilities</key><array><string>arm64</string><string>metal</string></array>
	<key>UILaunchScreen</key><dict/>
	<key>UIRequiresFullScreen</key><true/>
	<key>UIStatusBarHidden</key><true/>
	<key>UISupportedInterfaceOrientations</key>
	<array>
		<string>UIInterfaceOrientationLandscapeLeft</string>
		<string>UIInterfaceOrientationLandscapeRight</string>
	</array>
"#
        .to_owned();
    if icon {
        more.push_str(&format!(
            "\t<key>CFBundleIcons</key><dict><key>CFBundlePrimaryIcon</key><dict>\
             <key>CFBundleIconFiles</key><array><string>{ICON}</string></array></dict></dict>\n"
        ));
    }
    plist(names, &more)
}

/// An icon's name, without the end that says which screens it is for.
const ICON: &str = "AppIcon60x60";

/// The `.ipa`: the app's folder in a zip, unsigned.
pub(super) fn ipa(
    names: &Names,
    player: &[u8],
    game: &[u8],
    icon: &[u8],
    licences: &[(&str, &str)],
) -> Result<Vec<u8>, String> {
    let folder = format!("Payload/{}.app", names.file);
    let mut zip = Zip::default();
    let list = ios_plist(names, !icon.is_empty());
    zip.add(&format!("{folder}/Info.plist"), list.as_bytes(), 4)?;
    zip.add(&format!("{folder}/PkgInfo"), b"APPL????", 4)?;
    zip.add_program(&format!("{folder}/{}", names.file), player)?;
    zip.add(&format!("{folder}/{SIDECAR}"), game, 4)?;
    if !icon.is_empty() {
        zip.add(&format!("{folder}/{ICON}@2x.png"), icon, 4)?;
        zip.add(&format!("{folder}/{ICON}@3x.png"), icon, 4)?;
    }
    for (name, text) in licences {
        zip.add(&format!("{folder}/licenses/{name}"), text.as_bytes(), 4)?;
    }
    let parts = zip.finish()?;
    Ok([parts.files, parts.directory, parts.end].concat())
}

/// Seals `app` as it is now, without an account, which is all this can do:
/// a Mac calls one that isn't sealed damaged. Only a Mac has the tool.
#[cfg(target_os = "macos")]
pub(super) fn seal(app: &std::path::Path) {
    let done = std::process::Command::new("/usr/bin/codesign")
        .args(["--force", "--deep", "--sign", "-"])
        .arg(app)
        .output();
    // It still runs where it was made.
    if !done.is_ok_and(|done| done.status.success()) {
        eprintln!("the app could not be sealed; sign it before you hand it out");
    }
}

#[cfg(not(target_os = "macos"))]
pub(super) fn seal(_: &std::path::Path) {}
