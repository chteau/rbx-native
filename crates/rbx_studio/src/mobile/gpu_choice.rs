//! Which graphics API the Android app draws its UI with, Vulkan or GLES.
//! The 3D view always tries Vulkan first: its renderer needs storage
//! buffers that GLES doesn't give it, so on a GLES-only phone it says so
//! and the rest of the editor works. Decided by the host before the first
//! surface exists ([`for_launch`]), so it holds for the whole run:
//!
//! 1. Settings › Viewport › Graphics API, when it names one.
//! 2. What the probe measured on this adapter: the UI's own frames on each
//!    API, the faster one, and never one that crashed the app while being
//!    measured.
//! 3. While the probe is not done, the API it measures next: Vulkan, then
//!    GLES (only GLES on a driver from the known-bad list, [`known_bad`]).
//! 4. Without a Vulkan adapter, GLES.
//!
//! The probe measures the UI path itself rather than a stand-in: a launch
//! that is measuring draws its first seconds on the API under test, asks
//! for a burst of frames once Home has settled ([`start_probe`]) and keeps
//! the median of what drawing and presenting them cost. One launch per API,
//! once per adapter and driver version; the verdict applies from the next
//! launch.
//!
//! A measuring launch writes the API down first, so one that never comes
//! back is remembered. What it is remembered as depends on how the process
//! ended, which Android 11 and later can tell (`ApplicationExitInfo`, handed
//! over by the host as [`super::set_last_exit`]): a crash marks the API
//! failed, a force-stop or the user swiping the app away only means the
//! measurement starts over. Without that answer (Android 8 to 10) an API
//! has to go down twice before it counts as failed.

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
}

/// Why [`for_launch`] picked what it did, for the log and the overlay.
#[derive(Debug, Clone, PartialEq)]
pub enum Reason {
    Setting,
    /// This launch measures the API it draws with.
    Measuring,
    Probed {
        vulkan_ms: f32,
        gles_ms: f32,
    },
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
    /// that launch died before the measurement was in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pending: Option<Api>,
    /// One entry per measuring launch that died for a reason the system
    /// would not say; two of the same API count as a crash.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    unexplained: Vec<Api>,
}

/// How the previous run of the app ended, as far as the system says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Exit {
    Crash,
    /// Killed by the user or the system without anything going wrong.
    Clean,
    Unknown,
}

impl Exit {
    /// `ApplicationExitInfo.getReason()`, or a negative number when the
    /// system can't say (before Android 11, or no record).
    pub(crate) fn from_reason(reason: i32) -> Exit {
        match reason {
            // REASON_CRASH, REASON_CRASH_NATIVE, REASON_ANR,
            // REASON_INITIALIZATION_FAILURE.
            4..=7 => Exit::Crash,
            // REASON_UNKNOWN.
            r if r <= 0 => Exit::Unknown,
            // Exited itself, a signal, low memory, the user's force-stop or
            // swipe, a permission or package change, the freezer.
            _ => Exit::Clean,
        }
    }
}

/// An unexplained death this many times over is a crash.
const STRIKES: usize = 2;

impl Record {
    /// Accounts for a measuring launch that never finished, by how the
    /// process ended.
    fn settled(mut self, exit: Exit) -> Record {
        let Some(api) = self.pending.take() else {
            return self;
        };
        let failed = match exit {
            Exit::Crash => true,
            Exit::Clean => false,
            Exit::Unknown => {
                self.unexplained.push(api);
                self.unexplained.iter().filter(|a| **a == api).count() >= STRIKES
            }
        };
        if failed && !self.failed.contains(&api) {
            self.failed.push(api);
        }
        self
    }

    fn measured(&self, api: Api) -> Option<f32> {
        match api {
            Api::Vulkan => self.vulkan_ms,
            Api::Gles => self.gles_ms,
        }
    }

    /// The API the probe measures next on this adapter, if any.
    fn next(&self, skip_vulkan: bool) -> Option<Api> {
        [Api::Vulkan, Api::Gles].into_iter().find(|&api| {
            !(api == Api::Vulkan && skip_vulkan)
                && self.measured(api).is_none()
                && !self.failed.contains(&api)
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
    record: &Record,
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
    let bad = known_bad(vulkan);
    match record.next(bad) {
        Some(api) => chosen(api, Reason::Measuring),
        None if bad => chosen(Api::Gles, Reason::KnownBad(vulkan.name.clone())),
        None => chosen(Api::Vulkan, Reason::Default),
    }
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
    serde_json::from_str::<Record>(&text).ok()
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
/// record and asks Vulkan which adapter it has, opening nothing. A
/// measuring launch writes down what it measures before returning.
pub fn for_launch() -> Choice {
    // An Activity recreated (a rotation) launches nothing new.
    if let Some(choice) = LAUNCHED.get() {
        return choice.clone();
    }
    let setting = crate::settings::Settings::load().performance.gpu_backend;
    let vulkan = first_vulkan();
    let adapter = vulkan.as_ref().map(describe).unwrap_or_default();
    let path = record_path();
    let exit = Exit::from_reason(super::last_exit());
    let stored = path.as_deref().and_then(load);
    let had_pending = stored
        .as_ref()
        .is_some_and(|record| record.pending.is_some());
    let mut record = stored
        .filter(|record| record.adapter == adapter)
        .map(|record| record.settled(exit))
        .unwrap_or_else(|| Record {
            adapter,
            ..Record::default()
        });
    let choice = decide(setting, vulkan.as_ref(), &record);
    let measuring = choice.reason == Reason::Measuring;
    if measuring {
        record.pending = Some(choice.api);
    }
    if let Some(path) = path.filter(|_| measuring || had_pending) {
        save(&path, &record);
    }
    let _ = LAUNCHED.set(choice.clone());
    log::info!(
        "rbxstudio: drawing with {:?} ({:?}, last exit {exit:?}) on {}",
        choice.api,
        choice.reason,
        vulkan
            .as_ref()
            .map_or("no Vulkan adapter".to_owned(), describe)
    );
    choice
}

/// How long Home gets to settle before the burst, and how long the burst
/// may wait for frames (the app in the background draws none).
const SETTLE: Duration = Duration::from_secs(4);
const PATIENCE: Duration = Duration::from_secs(60);
/// Frames the burst asks for, one a tick.
const BURST: u64 = 90;
const TICK: Duration = Duration::from_millis(16);

/// On a measuring launch, measures the UI's frames once the launch has
/// settled and writes the result down. Only on Android.
pub(crate) fn start_probe(cx: &mut gpui_kit::App) {
    let Some(Choice {
        api,
        reason: Reason::Measuring,
    }) = launched()
    else {
        return;
    };
    let Some(path) = record_path() else {
        return;
    };
    cx.spawn(async move |cx| {
        let timer = |duration| cx.background_executor().timer(duration);
        timer(SETTLE).await;
        let started = std::time::Instant::now();
        let mut samples = Vec::new();
        while samples.len() < BURST as usize && started.elapsed() < PATIENCE {
            let before = gpui_kit::frame_timing_totals();
            cx.update(|cx| cx.refresh_windows());
            timer(TICK).await;
            let after = gpui_kit::frame_timing_totals();
            if let Some(ms) = frame_ms(before, after) {
                samples.push(ms);
            }
        }
        let Some(ms) = median(&mut samples) else {
            log::info!("gpu probe: no {api:?} frames came; measuring again next launch");
            return;
        };
        log::info!("gpu probe: {api:?} draws a UI frame in {ms:.2} ms");
        let Some(mut record) = load(&path) else {
            return;
        };
        record.pending = None;
        match api {
            Api::Vulkan => record.vulkan_ms = Some(ms),
            Api::Gles => record.gles_ms = Some(ms),
        }
        save(&path, &record);
    })
    .detach();
}

/// What one frame cost between two readings: its layout and paint plus its
/// present, `None` when nothing was presented.
fn frame_ms(before: gpui_kit::FrameTiming, after: gpui_kit::FrameTiming) -> Option<f32> {
    let draws = after.draws.checked_sub(before.draws)?;
    let presents = after.presents.checked_sub(before.presents)?;
    if draws == 0 || presents == 0 {
        return None;
    }
    let draw = (after.draw - before.draw).as_secs_f32() / draws as f32;
    let present = (after.present - before.present).as_secs_f32() / presents as f32;
    Some((draw + present) * 1000.)
}

fn median(samples: &mut [f32]) -> Option<f32> {
    samples.sort_unstable_by(f32::total_cmp);
    samples.get(samples.len() / 2).copied()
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
    fn the_setting_wins_then_the_probe_then_the_next_measurement() {
        let mali = adapter("Mali-G52", "Mali");
        let adreno = adapter("Adreno (TM) 610", "Qualcomm");
        let empty = Record::default();
        assert_eq!(decide(GpuBackend::Gles, Some(&mali), &empty).api, Api::Gles);
        assert_eq!(
            decide(GpuBackend::Vulkan, Some(&adreno), &empty).api,
            Api::Vulkan
        );
        // Nothing measured yet: Vulkan first, or straight to GLES on a
        // driver from the list.
        assert_eq!(
            decide(GpuBackend::Auto, Some(&mali), &empty),
            Choice {
                api: Api::Vulkan,
                reason: Reason::Measuring
            }
        );
        assert_eq!(
            decide(GpuBackend::Auto, Some(&adreno), &empty),
            Choice {
                api: Api::Gles,
                reason: Reason::Measuring
            }
        );
        assert_eq!(
            decide(GpuBackend::Auto, None, &empty).reason,
            Reason::NoVulkan
        );
        // Vulkan in, GLES next.
        let half = Record {
            vulkan_ms: Some(9.),
            ..Record::default()
        };
        assert_eq!(decide(GpuBackend::Auto, Some(&mali), &half).api, Api::Gles);
        // The listed driver with GLES measured stays on GLES.
        let gles_only = Record {
            gles_ms: Some(12.),
            ..Record::default()
        };
        assert_eq!(
            decide(GpuBackend::Auto, Some(&adreno), &gles_only).reason,
            Reason::KnownBad(adreno.name.clone())
        );

        let measured = |vulkan_ms, gles_ms| Record {
            vulkan_ms: Some(vulkan_ms),
            gles_ms: Some(gles_ms),
            ..Record::default()
        };
        // Measured, the probe overrules the list both ways, and a tie is Vulkan's.
        assert_eq!(
            decide(GpuBackend::Auto, Some(&adreno), &measured(8., 20.)).api,
            Api::Vulkan
        );
        assert_eq!(
            decide(GpuBackend::Auto, Some(&adreno), &measured(20., 8.)).api,
            Api::Gles
        );
        assert_eq!(
            decide(GpuBackend::Auto, Some(&adreno), &measured(10., 9.5)).api,
            Api::Vulkan
        );
    }

    #[test]
    fn only_a_crash_fails_an_api_and_a_force_stop_measures_again() {
        let pending = |api| Record {
            pending: Some(api),
            ..Record::default()
        };
        let crashed = pending(Api::Gles).settled(Exit::Crash);
        assert_eq!(crashed.failed, vec![Api::Gles]);
        assert_eq!(crashed.pending, None);
        let mali = adapter("Mali-G52", "Mali");
        let after_crash = Record {
            vulkan_ms: Some(9.),
            ..crashed
        };
        assert_eq!(
            decide(GpuBackend::Auto, Some(&mali), &after_crash).reason,
            Reason::Crashed(Api::Gles)
        );

        // A force-stop or a swipe: nothing failed, GLES is measured again.
        let stopped = Record {
            vulkan_ms: Some(9.),
            ..pending(Api::Gles)
        }
        .settled(Exit::from_reason(10));
        assert!(stopped.failed.is_empty());
        assert_eq!(
            decide(GpuBackend::Auto, Some(&mali), &stopped),
            Choice {
                api: Api::Gles,
                reason: Reason::Measuring
            }
        );

        // Unexplained twice is a crash; once is not.
        let once = pending(Api::Vulkan).settled(Exit::Unknown);
        assert!(once.failed.is_empty());
        let twice = Record {
            pending: Some(Api::Vulkan),
            ..once
        }
        .settled(Exit::Unknown);
        assert_eq!(twice.failed, vec![Api::Vulkan]);
    }

    #[test]
    fn exit_reasons_sort_into_crashes_and_the_rest() {
        for crash in [4, 5, 6, 7] {
            assert_eq!(Exit::from_reason(crash), Exit::Crash);
        }
        for clean in [1, 2, 3, 10, 11, 13] {
            assert_eq!(Exit::from_reason(clean), Exit::Clean);
        }
        assert_eq!(Exit::from_reason(0), Exit::Unknown);
        assert_eq!(Exit::from_reason(-1), Exit::Unknown);
    }

    #[test]
    fn a_frame_is_its_paint_plus_its_present() {
        let ms = Duration::from_millis;
        let before = gpui_kit::FrameTiming {
            draws: 10,
            draw: ms(20),
            presents: 10,
            present: ms(50),
        };
        let after = gpui_kit::FrameTiming {
            draws: 14,
            draw: ms(28),
            presents: 14,
            present: ms(70),
        };
        assert_eq!(frame_ms(before, after), Some(7.));
        assert_eq!(frame_ms(before, before), None);
        assert_eq!(median(&mut [9., 200., 8., 10., 9.]), Some(9.));
        assert_eq!(median(&mut []), None);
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
            unexplained: Vec::new(),
        };
        save(&path, &record);
        assert_eq!(load(&path), Some(record));
        let _ = std::fs::remove_file(&path);
    }
}
