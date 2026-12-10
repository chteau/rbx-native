//! What only the Android host can tell the editor, or do for it: the
//! device's heat and installing an APK. The host
//! (`crates/rbx_android`) fills these in at boot; elsewhere they stay empty.

use std::path::Path;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::OnceLock;

use crate::settings::Thermal;

static THERMAL: AtomicI32 = AtomicI32::new(0);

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
