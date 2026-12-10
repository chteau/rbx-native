//! Which graphics API the Android app draws its UI with, Vulkan or GLES.
//! The 3D view always tries Vulkan first: its renderer needs storage
//! buffers that GLES doesn't give it, so on a GLES-only phone it says so
//! and the rest of the editor works. Decided by the host before the first
//! surface exists ([`for_launch`]), so it holds for the whole run:
//!
//! 1. Settings › Viewport › Graphics API, when it names one.
//! 2. What the probe measured on this adapter (the 3D view's renderer on
//!    each API): the faster one, and never one that crashed the app while
//!    being measured. Until the renderer builds on GLES, that means Vulkan
//!    unless Vulkan took the process down.
//! 3. Before any probe, the known-bad-driver list ([`known_bad`]).
//! 4. Otherwise Vulkan, which every device from Android 8 on has.
//!
//! The probe ([`start_probe`]) runs once per adapter and driver version, in
//! the background after launch, and its verdict applies from the next one.
//! It writes down the API it is about to try before trying it, so a driver
//! that takes the process down is remembered as having done so.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::settings::GpuBackend;

/// A graphics API the app can draw with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Api {
    Vulkan,
    Gles,
}

impl Api {
    /// `WGPU_BACKEND`'s spelling, which the host exports so the 3D view
    /// (`rbx_viewer::gpu::backend_order`) and the UI renderer agree.
    pub fn wgpu_name(self) -> &'static str {
        match self {
            Api::Vulkan => "vulkan",
            Api::Gles => "gl",
        }
    }

    fn gl(self) -> bool {
        self == Api::Gles
    }
}

/// Why [`for_launch`] picked what it did, for the log and the overlay.
#[derive(Debug, Clone, PartialEq)]
pub enum Reason {
    Setting,
    Probed { vulkan_ms: f32, gles_ms: f32 },
    Crashed(Api),
    KnownBad(String),
    NoVulkan,
    Default,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub api: Api,
    pub reason: Reason,
}

/// `<config>/gpu-probe.json`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Record {
    /// The Vulkan adapter it was measured on, name and driver, so a new
    /// phone (a restored backup) or a driver update measures again.
    adapter: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    vulkan_ms: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    gles_ms: Option<f32>,
    #[serde(default)]
    failed: Vec<Api>,
    /// The API being measured right now; still set at the next launch means
    /// it crashed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pending: Option<Api>,
}

impl Record {
    /// A crash mid-probe left `pending` behind: it failed.
    fn settled(mut self) -> Record {
        if let Some(api) = self.pending.take() {
            if !self.failed.contains(&api) {
                self.failed.push(api);
            }
        }
        self
    }

    fn done(&self) -> bool {
        [Api::Vulkan, Api::Gles].into_iter().all(|api| {
            self.failed.contains(&api)
                || match api {
                    Api::Vulkan => self.vulkan_ms.is_some(),
                    Api::Gles => self.gles_ms.is_some(),
                }
        })
    }
}

/// Drivers whose Vulkan is known to draw this kind of UI badly or not at
/// all, by adapter name: Adreno's proprietary 5xx and 6xx drivers (Mesa's
/// Turnip, on the same chips, reports a driver name of its own and is
/// fine), ARM's Midgard Malis (the T series, Vulkan 1.0 drivers that were
/// never fixed) and PowerVR Rogue GE8xxx, the low-end MediaTek GPU.
pub fn known_bad(adapter: &rbx_viewer::AdapterSummary) -> bool {
    let name = adapter.name.to_ascii_lowercase();
    let driver = adapter.driver.to_ascii_lowercase();
    let adreno = name
        .strip_prefix("adreno (tm) ")
        .or_else(|| name.strip_prefix("adreno "))
        .and_then(|model| model.chars().next());
    let proprietary = !driver.contains("turnip") && !driver.contains("mesa");
    (proprietary && matches!(adreno, Some('5' | '6')))
        || name.starts_with("mali-t")
        || name.contains("powervr rogue ge8")
}

fn decide(
    setting: GpuBackend,
    vulkan: Option<&rbx_viewer::AdapterSummary>,
    record: Option<&Record>,
) -> Choice {
    let chosen = |api, reason| Choice { api, reason };
    match setting {
        GpuBackend::Vulkan => return chosen(Api::Vulkan, Reason::Setting),
        GpuBackend::Gles => return chosen(Api::Gles, Reason::Setting),
        GpuBackend::Auto => {}
    }
    let Some(vulkan) = vulkan else {
        return chosen(Api::Gles, Reason::NoVulkan);
    };
    if let Some(record) = record.filter(|record| record.adapter == describe(vulkan)) {
        if record.failed.contains(&Api::Vulkan) {
            return chosen(Api::Gles, Reason::Crashed(Api::Vulkan));
        }
        if record.failed.contains(&Api::Gles) {
            return chosen(Api::Vulkan, Reason::Crashed(Api::Gles));
        }
        if let (Some(vulkan_ms), Some(gles_ms)) = (record.vulkan_ms, record.gles_ms) {
            // Vulkan keeps a tie: it is the API the renderer is written for,
            // and GL's frame times swing more.
            let api = if gles_ms * 1.1 < vulkan_ms {
                Api::Gles
            } else {
                Api::Vulkan
            };
            return chosen(api, Reason::Probed { vulkan_ms, gles_ms });
        }
    }
    if known_bad(vulkan) {
        return chosen(Api::Gles, Reason::KnownBad(vulkan.name.clone()));
    }
    chosen(Api::Vulkan, Reason::Default)
}

fn describe(adapter: &rbx_viewer::AdapterSummary) -> String {
    format!(
        "{} | {} | {}",
        adapter.name, adapter.driver, adapter.driver_info
    )
}

fn record_path() -> Option<PathBuf> {
    crate::settings::default_config_dir().map(|dir| dir.join("gpu-probe.json"))
}

fn load(path: &Path) -> Option<Record> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str::<Record>(&text)
        .ok()
        .map(Record::settled)
}

fn save(path: &Path, record: &Record) {
    let written = serde_json::to_vec_pretty(record)
        .map_err(|error| error.to_string())
        .and_then(|bytes| {
            crate::settings::write_atomic(path, &bytes).map_err(|error| error.to_string())
        });
    if let Err(error) = written {
        log::info!("could not save {}: {error}", path.display());
    }
}

fn first_vulkan() -> Option<rbx_viewer::AdapterSummary> {
    rbx_viewer::adapter_summaries(false).into_iter().next()
}

static LAUNCHED: OnceLock<Choice> = OnceLock::new();

/// What [`for_launch`] picked for this run, `None` off Android.
pub(crate) fn launched() -> Option<Choice> {
    LAUNCHED.get().cloned()
}

/// What this launch draws with. Reads the settings file and the probe's
/// record and asks Vulkan which adapter it has, opening nothing.
pub fn for_launch() -> Choice {
    let setting = crate::settings::Settings::load().performance.gpu_backend;
    let vulkan = first_vulkan();
    let record = record_path().and_then(|path| load(&path));
    let choice = decide(setting, vulkan.as_ref(), record.as_ref());
    let _ = LAUNCHED.set(choice.clone());
    log::info!(
        "rbxstudio: drawing with {:?} ({:?}) on {}",
        choice.api,
        choice.reason,
        vulkan
            .as_ref()
            .map_or("no Vulkan adapter".to_owned(), describe)
    );
    choice
}

/// Measures both APIs in the background, once per adapter, unless the
/// setting already picks one. Only on Android: the desktop never asks.
pub(crate) fn start_probe(setting: GpuBackend) {
    if !cfg!(target_os = "android") || setting != GpuBackend::Auto {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("gpu probe".to_owned())
        .spawn(probe);
    if let Err(error) = spawned {
        log::warn!("no gpu probe: {error}");
    }
}

fn probe() {
    let (Some(path), Some(vulkan)) = (record_path(), first_vulkan()) else {
        return;
    };
    let adapter = describe(&vulkan);
    let mut record = load(&path)
        .filter(|record| record.adapter == adapter)
        .unwrap_or_else(|| Record {
            adapter,
            ..Record::default()
        });
    if record.done() {
        return;
    }
    // Let the launch settle first: Home is still loading its thumbnails.
    std::thread::sleep(Duration::from_secs(3));
    for api in [Api::Vulkan, Api::Gles] {
        let measured = match api {
            Api::Vulkan => record.vulkan_ms,
            Api::Gles => record.gles_ms,
        };
        if measured.is_some() || record.failed.contains(&api) {
            continue;
        }
        record.pending = Some(api);
        save(&path, &record);
        let probed = rbx_viewer::backend_probe::probe(api.gl());
        record.pending = None;
        match probed {
            Ok(probed) => {
                let ms = probed.frame.as_secs_f32() * 1000.;
                log::info!("gpu probe: {api:?} {ms:.1} ms on {}", probed.adapter);
                match api {
                    Api::Vulkan => record.vulkan_ms = Some(ms),
                    Api::Gles => record.gles_ms = Some(ms),
                }
            }
            Err(error) => {
                log::warn!("gpu probe: {api:?} failed: {error}");
                record.failed.push(api);
            }
        }
        save(&path, &record);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rbx_viewer::AdapterSummary;

    fn adapter(name: &str, driver: &str) -> AdapterSummary {
        AdapterSummary {
            name: name.to_owned(),
            driver: driver.to_owned(),
            driver_info: "v1".to_owned(),
        }
    }

    #[test]
    fn the_list_knows_the_bad_drivers_and_spares_turnip() {
        assert!(known_bad(&adapter(
            "Adreno (TM) 610",
            "Qualcomm Technologies Inc. Adreno Vulkan Driver"
        )));
        assert!(known_bad(&adapter("Adreno (TM) 506", "Qualcomm")));
        assert!(!known_bad(&adapter(
            "Turnip Adreno (TM) 610",
            "turnip Mesa driver"
        )));
        assert!(!known_bad(&adapter(
            "Adreno (TM) 610",
            "turnip Mesa driver"
        )));
        assert!(!known_bad(&adapter("Adreno (TM) 740", "Qualcomm")));
        assert!(known_bad(&adapter("Mali-T830", "Mali")));
        assert!(!known_bad(&adapter("Mali-G52", "Mali")));
        assert!(known_bad(&adapter("PowerVR Rogue GE8320", "PowerVR")));
    }

    #[test]
    fn the_setting_wins_then_the_probe_then_the_list() {
        let mali = adapter("Mali-G52", "Mali");
        let adreno = adapter("Adreno (TM) 610", "Qualcomm");
        assert_eq!(decide(GpuBackend::Gles, Some(&mali), None).api, Api::Gles);
        assert_eq!(
            decide(GpuBackend::Vulkan, Some(&adreno), None).api,
            Api::Vulkan
        );
        assert_eq!(
            decide(GpuBackend::Auto, Some(&mali), None).reason,
            Reason::Default
        );
        assert_eq!(decide(GpuBackend::Auto, Some(&adreno), None).api, Api::Gles);
        assert_eq!(
            decide(GpuBackend::Auto, None, None).reason,
            Reason::NoVulkan
        );

        let measured = |vulkan_ms, gles_ms| Record {
            adapter: describe(&adreno),
            vulkan_ms: Some(vulkan_ms),
            gles_ms: Some(gles_ms),
            ..Record::default()
        };
        // Measured, the probe overrules the list both ways, and a tie is Vulkan's.
        assert_eq!(
            decide(GpuBackend::Auto, Some(&adreno), Some(&measured(8., 20.))).api,
            Api::Vulkan
        );
        assert_eq!(
            decide(GpuBackend::Auto, Some(&adreno), Some(&measured(20., 8.))).api,
            Api::Gles
        );
        assert_eq!(
            decide(GpuBackend::Auto, Some(&adreno), Some(&measured(10., 9.5))).api,
            Api::Vulkan
        );
        // Another adapter's record counts for nothing.
        assert_eq!(
            decide(GpuBackend::Auto, Some(&mali), Some(&measured(20., 8.))).api,
            Api::Vulkan
        );
    }

    #[test]
    fn a_crash_mid_probe_is_remembered() {
        let mali = adapter("Mali-G52", "Mali");
        let crashed = Record {
            adapter: describe(&mali),
            pending: Some(Api::Vulkan),
            ..Record::default()
        }
        .settled();
        assert_eq!(crashed.failed, vec![Api::Vulkan]);
        assert!(!crashed.done());
        assert_eq!(
            decide(GpuBackend::Auto, Some(&mali), Some(&crashed)).reason,
            Reason::Crashed(Api::Vulkan)
        );
        let finished = Record {
            gles_ms: Some(12.),
            ..crashed
        };
        assert!(finished.done());
    }

    #[test]
    fn the_record_reads_back() {
        let path = std::env::temp_dir().join(format!("rbxn-gpu-probe-{}.json", std::process::id()));
        let record = Record {
            adapter: "Mali-G52 | Mali | v1".to_owned(),
            vulkan_ms: Some(14.5),
            gles_ms: None,
            failed: vec![Api::Gles],
            pending: None,
        };
        save(&path, &record);
        assert_eq!(load(&path), Some(record));
        let _ = std::fs::remove_file(&path);
    }
}
