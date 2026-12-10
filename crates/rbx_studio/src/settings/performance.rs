//! Studio Settings › Viewport › Performance: what a slow device trades for
//! frame rate, and the frame-time overlay testers read the numbers off.
//!
//! The defaults are the platform's: on Android they are the low-end preset
//! (a phone with a Mali-G52 or an Adreno 610 and 3 GB is who the app has to
//! work for first), everywhere else they change nothing.

use std::time::Duration;

/// The viewport's frame-rate cap, on top of the display's refresh rate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FpsCap {
    /// The display's own rate, what the desktop always did.
    Display,
    Fps60,
    Fps30,
}

impl FpsCap {
    pub(crate) const ALL: [FpsCap; 3] = [FpsCap::Display, FpsCap::Fps60, FpsCap::Fps30];

    pub(crate) fn fps(self) -> Option<u32> {
        match self {
            FpsCap::Display => None,
            FpsCap::Fps60 => Some(60),
            FpsCap::Fps30 => Some(30),
        }
    }

    fn from_fps(fps: u64) -> FpsCap {
        match fps {
            60 => FpsCap::Fps60,
            30 => FpsCap::Fps30,
            _ => FpsCap::Display,
        }
    }
}

/// The largest side a material texture layer is uploaded at
/// (`rbx_viewer::set_texture_cap`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TextureCap {
    Full,
    Px512,
    Px256,
}

impl TextureCap {
    pub(crate) const ALL: [TextureCap; 3] =
        [TextureCap::Full, TextureCap::Px512, TextureCap::Px256];

    pub(crate) fn side(self) -> Option<u32> {
        match self {
            TextureCap::Full => None,
            TextureCap::Px512 => Some(512),
            TextureCap::Px256 => Some(256),
        }
    }

    fn from_side(side: u64) -> TextureCap {
        match side {
            512 => TextureCap::Px512,
            256 => TextureCap::Px256,
            _ => TextureCap::Full,
        }
    }
}

/// Which graphics API the UI and the viewport draw with on Android, read
/// before the first surface exists, so a change applies from the next
/// launch. `Auto` is the known-bad-driver list and the first-launch probe
/// (`crate::mobile::gpu_choice`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GpuBackend {
    Auto,
    Vulkan,
    Gles,
}

impl GpuBackend {
    pub(crate) const ALL: [GpuBackend; 3] =
        [GpuBackend::Auto, GpuBackend::Vulkan, GpuBackend::Gles];

    pub(crate) fn key(self) -> &'static str {
        match self {
            GpuBackend::Auto => "auto",
            GpuBackend::Vulkan => "vulkan",
            GpuBackend::Gles => "gles",
        }
    }

    pub(crate) fn from_key(key: &str) -> GpuBackend {
        match key {
            "vulkan" => GpuBackend::Vulkan,
            "gles" => GpuBackend::Gles,
            _ => GpuBackend::Auto,
        }
    }
}

/// Android's `PowerManager.THERMAL_STATUS_*`, 0 (none) to 6 (shutdown).
/// Always 0 elsewhere.
pub(crate) type Thermal = i32;

pub(crate) const THERMAL_MODERATE: Thermal = 2;
const THERMAL_SEVERE: Thermal = 3;

pub(crate) const RENDER_SCALE_RANGE: (f32, f32) = (0.5, 1.0);

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Performance {
    /// The frame-time overlay (`shell::perf_overlay`).
    pub(crate) overlay: bool,
    /// The 3D view renders at this share of its pixels per side, and the
    /// frame is stretched back over the panel.
    pub(crate) render_scale: f32,
    pub(crate) fps_cap: FpsCap,
    pub(crate) texture_cap: TextureCap,
    /// Blur, glow, drop shadows and see-through windows in the UI, all of
    /// which the theme gives up when this is off (`theme::set_effects`).
    pub(crate) ui_effects: bool,
    /// Whether the device getting hot steps the view down further.
    pub(crate) thermal: bool,
    pub(crate) gpu_backend: GpuBackend,
}

impl Default for Performance {
    fn default() -> Self {
        if cfg!(target_os = "android") {
            Tier::first_run(device_ram()).apply(Performance::low_end())
        } else {
            Performance {
                overlay: false,
                render_scale: 1.,
                fps_cap: FpsCap::Display,
                texture_cap: TextureCap::Full,
                ui_effects: true,
                thermal: true,
                gpu_backend: GpuBackend::Auto,
            }
        }
    }
}

/// What the viewport is paced and sized to once the thermal state is in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Effective {
    pub(crate) render_scale: f32,
    pub(crate) fps: Option<u32>,
}

impl Effective {
    /// The cap as a frame budget, for `WorkspaceView::retarget_pacing`.
    pub(crate) fn interval(self) -> Option<Duration> {
        self.fps
            .map(|fps| Duration::from_secs_f32(1. / fps.max(1) as f32))
    }
}

impl Performance {
    /// The preset: a 75% render, 30 fps, 256 px materials and a flat UI.
    /// The quality level the preset pins (1) is the quality setting's own.
    pub(crate) fn low_end() -> Performance {
        Performance {
            overlay: false,
            render_scale: 0.75,
            fps_cap: FpsCap::Fps30,
            texture_cap: TextureCap::Px256,
            ui_effects: false,
            thermal: true,
            gpu_backend: GpuBackend::Auto,
        }
    }

    /// The preset's settings, keeping the overlay and the backend, which
    /// are not about how much the view draws.
    pub(crate) fn with_low_end(self) -> Performance {
        Performance {
            overlay: self.overlay,
            gpu_backend: self.gpu_backend,
            ..Performance::low_end()
        }
    }

    #[cfg(test)]
    fn is_low_end(&self) -> bool {
        *self == self.with_low_end()
    }

    /// Moderate heat halves the frame rate it would allow and takes the
    /// render to its floor; severe and worse also stop at 15 fps. Below
    /// moderate (light throttling) the device copes on its own.
    pub(crate) fn effective(&self, thermal: Thermal) -> Effective {
        let base = Effective {
            render_scale: clamp_render_scale(self.render_scale),
            fps: self.fps_cap.fps(),
        };
        if !self.thermal || thermal < THERMAL_MODERATE {
            return base;
        }
        let floor = if thermal >= THERMAL_SEVERE { 15 } else { 20 };
        Effective {
            render_scale: RENDER_SCALE_RANGE.0,
            fps: Some(base.fps.map_or(floor, |fps| (fps / 2).max(floor).min(fps))),
        }
    }

    pub(super) fn read(value: &serde_json::Value) -> Self {
        let fallback = Performance::default();
        let Some(saved) = value.get("performance") else {
            return fallback;
        };
        let flag =
            |key: &str, default: bool| saved.get(key).and_then(|v| v.as_bool()).unwrap_or(default);
        Performance {
            overlay: flag("overlay", fallback.overlay),
            render_scale: saved
                .get("render_scale")
                .and_then(|v| v.as_f64())
                .map_or(fallback.render_scale, |scale| {
                    clamp_render_scale(scale as f32)
                }),
            fps_cap: saved
                .get("fps_cap")
                .and_then(|v| v.as_u64())
                .map_or(fallback.fps_cap, FpsCap::from_fps),
            texture_cap: saved
                .get("texture_cap")
                .and_then(|v| v.as_u64())
                .map_or(fallback.texture_cap, TextureCap::from_side),
            ui_effects: flag("ui_effects", fallback.ui_effects),
            thermal: flag("thermal", fallback.thermal),
            gpu_backend: saved
                .get("gpu_backend")
                .and_then(|v| v.as_str())
                .map_or(fallback.gpu_backend, GpuBackend::from_key),
        }
    }

    pub(super) fn json(&self) -> serde_json::Value {
        serde_json::json!({
            "overlay": self.overlay,
            "render_scale": self.render_scale,
            "fps_cap": self.fps_cap.fps().unwrap_or(0),
            "texture_cap": self.texture_cap.side().unwrap_or(0),
            "ui_effects": self.ui_effects,
            "thermal": self.thermal,
            "gpu_backend": self.gpu_backend.key(),
        })
    }
}

/// Settings › Performance's one slider: three stops, each setting the
/// render scale, the frame rate cap, the texture size, the UI effects and
/// the graphics quality (which is what turns shadows and the rest on)
/// together. The individual knobs stay below it; moving one off a stop
/// leaves the slider reading Custom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tier {
    Battery,
    Balanced,
    Pretty,
}

/// A phone with this much memory or less starts on Battery saver.
const SMALL_PHONE_RAM: u64 = 4 << 30;

impl Tier {
    pub(crate) const ALL: [Tier; 3] = [Tier::Battery, Tier::Balanced, Tier::Pretty];

    /// The tier's knobs over `now`, keeping the overlay, the thermal
    /// step-down and the graphics API, which are not about how much the
    /// view draws.
    pub(crate) fn apply(self, now: Performance) -> Performance {
        let (render_scale, fps_cap, texture_cap, ui_effects) = match self {
            Tier::Battery => return now.with_low_end(),
            Tier::Balanced => (0.9, FpsCap::Fps60, TextureCap::Px512, false),
            Tier::Pretty => (1., FpsCap::Display, TextureCap::Full, true),
        };
        Performance {
            render_scale,
            fps_cap,
            texture_cap,
            ui_effects,
            ..now
        }
    }

    /// The graphics quality the tier pins.
    pub(crate) fn quality(self) -> rbx_viewer::QualityLevel {
        use rbx_viewer::QualityLevel;
        match self {
            Tier::Battery => QualityLevel::Level(QualityLevel::MIN),
            Tier::Balanced => QualityLevel::Level(8),
            Tier::Pretty => QualityLevel::Automatic,
        }
    }

    /// The stop `performance` and `quality` sit on, `None` for Custom.
    pub(crate) fn of(performance: Performance, quality: rbx_viewer::QualityLevel) -> Option<Tier> {
        Tier::ALL
            .into_iter()
            .find(|tier| tier.apply(performance) == performance && tier.quality() == quality)
    }

    /// Where a fresh install starts: Battery saver on a phone with 4 GB or
    /// less (or one that would not say), Balanced on a bigger one.
    pub(crate) fn first_run(ram: Option<u64>) -> Tier {
        match ram {
            Some(bytes) if bytes > SMALL_PHONE_RAM => Tier::Balanced,
            _ => Tier::Battery,
        }
    }
}

/// `MemTotal` from `/proc/meminfo`'s text, in bytes.
pub(crate) fn mem_total(meminfo: &str) -> Option<u64> {
    let line = meminfo.lines().find(|line| line.starts_with("MemTotal:"))?;
    let kib: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kib * 1024)
}

/// This device's memory, where the system says.
pub(crate) fn device_ram() -> Option<u64> {
    mem_total(&std::fs::read_to_string("/proc/meminfo").ok()?)
}

/// Rounded to the slider's 5% step and kept in range: a hand-edited 0.1
/// still draws something worth looking at.
pub(crate) fn clamp_render_scale(scale: f32) -> f32 {
    if !scale.is_finite() {
        return 1.;
    }
    ((scale * 20.).round() / 20.).clamp(RENDER_SCALE_RANGE.0, RENDER_SCALE_RANGE.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn desktop() -> Performance {
        Performance {
            overlay: false,
            render_scale: 1.,
            fps_cap: FpsCap::Display,
            texture_cap: TextureCap::Full,
            ui_effects: true,
            thermal: true,
            gpu_backend: GpuBackend::Auto,
        }
    }

    #[test]
    fn the_desktop_default_changes_nothing() {
        if cfg!(target_os = "android") {
            return;
        }
        assert_eq!(Performance::default(), desktop());
        assert_eq!(
            desktop().effective(0),
            Effective {
                render_scale: 1.,
                fps: None
            }
        );
    }

    #[test]
    fn the_preset_keeps_the_overlay_and_the_backend() {
        let mine = Performance {
            overlay: true,
            gpu_backend: GpuBackend::Gles,
            ..desktop()
        };
        let low = mine.with_low_end();
        assert!(low.overlay && low.gpu_backend == GpuBackend::Gles);
        assert_eq!(
            (
                low.render_scale,
                low.fps_cap,
                low.texture_cap,
                low.ui_effects
            ),
            (0.75, FpsCap::Fps30, TextureCap::Px256, false)
        );
        assert!(low.is_low_end() && !mine.is_low_end());
    }

    #[test]
    fn heat_steps_the_view_down() {
        let low = Performance::low_end();
        let at = |thermal| low.effective(thermal);
        assert_eq!(
            at(1),
            Effective {
                render_scale: 0.75,
                fps: Some(30)
            }
        );
        assert_eq!(
            at(2),
            Effective {
                render_scale: 0.5,
                fps: Some(20)
            }
        );
        assert_eq!(
            at(3),
            Effective {
                render_scale: 0.5,
                fps: Some(15)
            }
        );
        // Uncapped, heat still caps.
        assert_eq!(desktop().effective(2).fps, Some(20));
        // A 60 cap halves.
        let sixty = Performance {
            fps_cap: FpsCap::Fps60,
            ..low
        };
        assert_eq!(sixty.effective(2).fps, Some(30));
        // Switched off, heat changes nothing.
        let off = Performance {
            thermal: false,
            ..low
        };
        assert_eq!(off.effective(4), off.effective(0));
    }

    #[test]
    fn each_tier_is_its_own_stop_and_a_moved_knob_is_custom() {
        let base = desktop();
        for tier in Tier::ALL {
            let applied = tier.apply(base);
            assert_eq!(Tier::of(applied, tier.quality()), Some(tier));
            // The overlay and the API are not the slider's to change.
            assert_eq!(applied.overlay, base.overlay);
            assert_eq!(applied.gpu_backend, base.gpu_backend);
        }
        let battery = Tier::Battery.apply(base);
        assert_eq!(battery, base.with_low_end());
        let nudged = Performance {
            render_scale: 0.8,
            ..battery
        };
        assert_eq!(Tier::of(nudged, Tier::Battery.quality()), None);
        // The right knobs at the wrong quality are Custom too.
        assert_eq!(Tier::of(battery, Tier::Pretty.quality()), None);
        let pretty = Tier::Pretty.apply(battery);
        assert_eq!(
            (
                pretty.render_scale,
                pretty.fps_cap,
                pretty.texture_cap,
                pretty.ui_effects
            ),
            (1., FpsCap::Display, TextureCap::Full, true)
        );
    }

    #[test]
    fn small_phones_start_on_battery_saver() {
        let gib = 1u64 << 30;
        assert_eq!(Tier::first_run(Some(3 * gib)), Tier::Battery);
        assert_eq!(Tier::first_run(Some(4 * gib)), Tier::Battery);
        assert_eq!(Tier::first_run(Some(6 * gib)), Tier::Balanced);
        assert_eq!(Tier::first_run(None), Tier::Battery);
        let meminfo = "MemTotal:        3887412 kB\nMemFree:          112000 kB\n";
        assert_eq!(mem_total(meminfo), Some(3887412 * 1024));
        assert_eq!(mem_total("nothing here"), None);
    }

    #[test]
    fn round_trips_and_clamps() {
        let saved = Performance {
            overlay: true,
            render_scale: 0.6,
            fps_cap: FpsCap::Fps60,
            texture_cap: TextureCap::Px512,
            ui_effects: false,
            thermal: false,
            gpu_backend: GpuBackend::Vulkan,
        };
        let value = serde_json::json!({ "performance": saved.json() });
        assert_eq!(Performance::read(&value), saved);
        let odd = serde_json::json!({ "performance": {
            "render_scale": 0.1, "fps_cap": 45, "texture_cap": 100, "gpu_backend": "metal"
        }});
        let read = Performance::read(&odd);
        assert_eq!(read.render_scale, 0.5);
        assert_eq!(
            (read.fps_cap, read.texture_cap, read.gpu_backend),
            (FpsCap::Display, TextureCap::Full, GpuBackend::Auto)
        );
        assert_eq!(clamp_render_scale(0.83), 0.85);
        assert_eq!(clamp_render_scale(f32::NAN), 1.);
    }

    #[test]
    fn a_cap_is_a_frame_budget() {
        let thirty = Effective {
            render_scale: 1.,
            fps: Some(30),
        };
        assert_eq!(thirty.interval(), Some(Duration::from_secs_f32(1. / 30.)));
        assert_eq!(
            Effective {
                fps: None,
                ..thirty
            }
            .interval(),
            None
        );
    }
}
