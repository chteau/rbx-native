//! What only the Android host can tell the editor, or do for it: the
//! device's heat and installing an APK. The host
//! (`crates/rbx_android`) fills these in at boot; elsewhere they stay empty.

use std::path::Path;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::OnceLock;

use crate::settings::Thermal;

static THERMAL: AtomicI32 = AtomicI32::new(0);
static LAST_EXIT: AtomicI32 = AtomicI32::new(-1);
/// Whether the network is Wi-Fi (or otherwise unmetered): 1 yes, 0 no, -1
/// not said (a desktop, which counts as yes).
static UNMETERED: AtomicI32 = AtomicI32::new(-1);

type Installer = fn(&Path) -> Result<(), String>;

static INSTALLER: OnceLock<Installer> = OnceLock::new();

/// `PowerManager.getCurrentThermalStatus()`, pushed by the host whenever
/// the system reports a change.
pub fn set_thermal_status(status: i32) {
    THERMAL.store(status.clamp(0, 6), Ordering::Relaxed);
}

pub(crate) fn thermal_status() -> Thermal {
    THERMAL.load(Ordering::Relaxed)
}

/// Why the previous run of the app ended: `ApplicationExitInfo.getReason()`,
/// or -1 where the system can't say. Set by the host before the launch.
pub fn set_last_exit(reason: i32) {
    LAST_EXIT.store(reason, Ordering::Relaxed);
}

pub(crate) fn last_exit() -> i32 {
    LAST_EXIT.load(Ordering::Relaxed)
}

/// Whether the active network is unmetered (Wi-Fi), from the host at
/// start and on every change.
pub fn set_network(unmetered: bool) {
    UNMETERED.store(i32::from(unmetered), Ordering::Relaxed);
}

/// For the updater's Wi-Fi-only check.
pub(crate) fn on_unmetered() -> bool {
    UNMETERED.load(Ordering::Relaxed) != 0
}

/// Hands a downloaded, checked APK to the system installer.
pub fn set_apk_installer(installer: Installer) {
    let _ = INSTALLER.set(installer);
}

pub(crate) fn install_apk(path: &Path) -> Result<(), String> {
    match INSTALLER.get() {
        Some(install) => install(path),
        None => Err(t!("mobileperf-update-no-installer").to_owned()),
    }
}

/// What the install says when Android first wants "install unknown apps"
/// turned on for RbxNative.
pub fn unknown_sources_hint() -> String {
    t!("mobileperf-update-allow").to_owned()
}
