//! The player's own game settings, what the Escape menu's Settings tab
//! sets: Roblox keeps them per user in `UserGameSettings` (its
//! `GlobalBasicSettings` file), across sessions and places, and so do we,
//! under `local_run_settings` in settings.json. One copy for the process:
//! every Local Run view (Play, a Server & Clients tab, a collaborator's
//! view) reads and writes the same one, as every Roblox window shares its
//! settings file.

use std::sync::RwLock;
use std::time::Duration;

use serde::{Deserialize, Serialize};

/// The steps Camera Sensitivity's `-`/`+` go through, as the real client's
/// do (measured off its menu: 0.2 to 1 in fifths, then 1 to 4 by 0.6).
pub(crate) const SENSITIVITY_STEPS: [f32; 11] =
    [0.2, 0.36, 0.52, 0.68, 0.84, 1.0, 1.6, 2.2, 2.8, 3.4, 4.0];

/// Maximum Frame Rate's choices after Default (the display's rate), in FPS.
pub(crate) const FRAME_RATES: [i32; 8] = [60, 120, 144, 160, 165, 180, 200, 240];

/// `Enum.ComputerCameraMovementMode` values the menu cycles through, in
/// its order (Orbital is a developer-only mode).
pub(crate) const CAMERA_MODES: [u8; 4] = [0, 1, 2, 4];

/// `Enum.ComputerMovementMode` values the menu cycles through.
pub(crate) const MOVEMENT_MODES: [u8; 3] = [0, 1, 2];

/// What the Settings tab sets. Names follow `UserGameSettings` where a
/// property exists, and its saved values (enum numbers, -1 for Default).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct GameSettings {
    /// `MasterVolume`, 0 to 1 in tenths.
    pub(crate) master_volume: f32,
    /// The output device's name; `None` follows the system's default.
    pub(crate) output_device: Option<String>,
    /// The microphone's name; `None` follows the system's default.
    pub(crate) input_device: Option<String>,
    /// Chat translation and safety switches. They're kept so the menu
    /// shows what was picked; Local Run has no Roblox chat servers to do
    /// either.
    pub(crate) rephrase: bool,
    pub(crate) auto_translate: bool,
    pub(crate) chat_translation: bool,
    pub(crate) friend_notifications: bool,
    /// Game Language: the locale the place's `LocalizationTable`s translate
    /// to; `None` is the game's own language.
    pub(crate) game_locale: Option<String>,
    pub(crate) fullscreen: bool,
    /// Background transparency, 0 (Transparent, the default) to 10
    /// (Opaque): `GuiService.PreferredTransparency` is 1 - level / 10.
    pub(crate) transparency: u8,
    /// `Enum.PreferredTextSize`: 1 Medium (Default) to 4 Largest.
    pub(crate) text_size: u8,
    /// `PerformanceStatsVisible`.
    pub(crate) performance_stats: bool,
    /// The MicroProfiler dock open; the real client doesn't keep this one
    /// between sessions either.
    #[serde(skip)]
    pub(crate) micro_profiler: bool,
    /// Graphics Mode Manual (`SavedQualityLevel` set) or Automatic.
    pub(crate) graphics_manual: bool,
    /// `SavedQualityLevel` while Manual, 1 to 10.
    pub(crate) graphics_level: u8,
    pub(crate) haptics: bool,
    /// `GuiService.ReducedMotionEnabled`.
    pub(crate) reduced_motion: bool,
    /// `FramerateCap`: -1 is Default (the display's rate).
    pub(crate) framerate_cap: i32,
    /// `ComputerCameraMovementMode`.
    pub(crate) camera_mode: u8,
    /// `CameraYInverted`.
    pub(crate) camera_inverted: bool,
    /// `MouseSensitivity`.
    pub(crate) mouse_sensitivity: f32,
    /// `ComputerMovementMode`.
    pub(crate) movement_mode: u8,
    /// `ControlMode` MouseLockSwitch (on) or Classic.
    pub(crate) shift_lock_switch: bool,
    /// `UiNavigationKeyBindEnabled`: `\` toggles UI navigation.
    pub(crate) ui_navigation: bool,
    /// `PlayerNamesEnabled`.
    pub(crate) player_names: bool,
    /// `BadgeVisible`.
    pub(crate) badge_visible: bool,
    /// Whose interface the next run has.
    pub(crate) interface: Interface,
}

/// The menu, hotbar, health bar and player list over a running game.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Interface {
    /// As close to the real client's as the editor draws it.
    #[default]
    Roblox,
    /// An exported app's, in its two styles (`rbx_sim::own`): scripts get
    /// `rbxnative` with it.
    RbxNative,
    Classic,
}

impl Interface {
    pub(crate) fn style(self) -> Option<rbx_sim::own::Style> {
        match self {
            Interface::Roblox => None,
            Interface::RbxNative => Some(rbx_sim::own::Style::RbxNative),
            Interface::Classic => Some(rbx_sim::own::Style::Classic),
        }
    }
}

impl Default for GameSettings {
    fn default() -> Self {
        GameSettings {
            master_volume: 0.8,
            output_device: None,
            input_device: None,
            rephrase: false,
            auto_translate: false,
            chat_translation: false,
            friend_notifications: true,
            game_locale: None,
            fullscreen: false,
            transparency: 0,
            text_size: 1,
            performance_stats: false,
            micro_profiler: false,
            graphics_manual: false,
            graphics_level: 5,
            haptics: true,
            reduced_motion: false,
            framerate_cap: -1,
            camera_mode: 0,
            camera_inverted: false,
            mouse_sensitivity: 0.2,
            movement_mode: 0,
            shift_lock_switch: true,
            ui_navigation: true,
            player_names: true,
            badge_visible: true,
            interface: Interface::Roblox,
        }
    }
}

impl GameSettings {
    /// Read back from settings.json, every value clamped into its range.
    pub(crate) fn read(value: &serde_json::Value) -> Self {
        let mut read: GameSettings = value
            .get("local_run_settings")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default();
        read.clamp();
        read
    }

    pub(crate) fn json(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap_or_default()
    }

    fn clamp(&mut self) {
        self.master_volume = (self.master_volume.clamp(0., 1.) * 10.).round() / 10.;
        self.transparency = self.transparency.min(10);
        self.text_size = self.text_size.clamp(1, 4);
        self.graphics_level = self.graphics_level.clamp(1, 10);
        if !CAMERA_MODES.contains(&self.camera_mode) {
            self.camera_mode = 0;
        }
        if !MOVEMENT_MODES.contains(&self.movement_mode) {
            self.movement_mode = 0;
        }
        if self.framerate_cap != -1 && !FRAME_RATES.contains(&self.framerate_cap) {
            self.framerate_cap = -1;
        }
        if !self.mouse_sensitivity.is_finite() || self.mouse_sensitivity <= 0. {
            self.mouse_sensitivity = 0.2;
        }
    }

    /// `GuiService.PreferredTransparency`.
    pub(crate) fn preferred_transparency(&self) -> f32 {
        1. - f32::from(self.transparency) / 10.
    }

    /// The frame budget the play view is held to on a display that
    /// refreshes every `refresh`: the display's own rate, as Roblox's
    /// Default does, unless Maximum Frame Rate asks for a lower one.
    pub(crate) fn play_interval(&self, refresh: Duration) -> Duration {
        if self.framerate_cap > 0 {
            refresh.max(Duration::from_secs_f64(1. / f64::from(self.framerate_cap)))
        } else {
            refresh
        }
    }

    /// How much bigger Roblox draws core text at this Text size, in px
    /// (Large is +4, measured on the real client's game text).
    pub(crate) fn text_boost(&self) -> f32 {
        f32::from(self.text_size.saturating_sub(1)) * 4.
    }

    /// The renderer's quality level while Manual; `None` is Automatic.
    pub(crate) fn quality_level(&self) -> Option<u8> {
        self.graphics_manual.then_some(self.graphics_level)
    }

    /// The level the renderer draws at: the menu's ten steps spread over
    /// `Enum.QualityLevel`'s 21 (10 is Level21), Automatic left to the
    /// renderer's own frame-rate manager.
    pub(crate) fn render_quality(&self) -> rbx_viewer::QualityLevel {
        match self.quality_level() {
            Some(level) => rbx_viewer::QualityLevel::Level(render_level(level)),
            None => rbx_viewer::QualityLevel::Automatic,
        }
    }

    /// What the game sees of these: `UserSettings().GameSettings`,
    /// `GuiService`'s preferences and the player's `LocaleId`.
    pub(crate) fn user_settings(&self) -> rbx_lua::server::UserSettings {
        rbx_lua::server::UserSettings {
            camera_mode: u32::from(self.camera_mode),
            movement_mode: u32::from(self.movement_mode),
            shift_lock_switch: self.shift_lock_switch,
            mouse_sensitivity: self.mouse_sensitivity,
            camera_inverted: self.camera_inverted,
            saved_quality: self.quality_level().map_or(0, u32::from),
            quality: u32::from(self.quality_level().unwrap_or(self.graphics_level)),
            master_volume: self.master_volume,
            fullscreen: self.fullscreen,
            performance_stats: self.performance_stats,
            player_names: self.player_names,
            badge_visible: self.badge_visible,
            haptics: self.haptics,
            ui_navigation: self.ui_navigation,
            text_size: u32::from(self.text_size),
            transparency: self.preferred_transparency(),
            reduced_motion: self.reduced_motion,
            locale: self.game_locale.clone().unwrap_or_default(),
        }
    }

    /// These with what our own interface's Settings page changes.
    pub(crate) fn with_user(mut self, user: &rbx_lua::server::UserSettings) -> GameSettings {
        self.master_volume = user.master_volume;
        self.graphics_manual = user.saved_quality > 0;
        if self.graphics_manual {
            self.graphics_level = user.saved_quality.min(10) as u8;
        }
        self.mouse_sensitivity = user.mouse_sensitivity;
        self.camera_inverted = user.camera_inverted;
        self.shift_lock_switch = user.shift_lock_switch;
        self.reduced_motion = user.reduced_motion;
        self.performance_stats = user.performance_stats;
        self.clamp();
        self
    }
}

/// The menu's quality step (1 to 10) as an `Enum.QualityLevel` level.
pub(crate) fn render_level(step: u8) -> u8 {
    ((u16::from(step.clamp(1, 10)) * 21 + 5) / 10) as u8
}

/// How many of Camera Sensitivity's ten segments light up for `value`: the
/// nearest step, ties going up (2.5 lights eight, as on the real client).
pub(crate) fn sensitivity_segments(value: f32) -> usize {
    let mut best = 0;
    for (i, step) in SENSITIVITY_STEPS.iter().enumerate() {
        if (value - step).abs() <= (value - SENSITIVITY_STEPS[best]).abs() + 1e-4 {
            best = i;
        }
    }
    best
}

/// The next sensitivity step from `value`, `up` or down; `value` itself at
/// either end.
pub(crate) fn step_sensitivity(value: f32, up: bool) -> f32 {
    if up {
        SENSITIVITY_STEPS
            .iter()
            .copied()
            .find(|s| *s > value + 1e-4)
            .unwrap_or(value)
    } else {
        SENSITIVITY_STEPS
            .iter()
            .rev()
            .copied()
            .find(|s| *s < value - 1e-4)
            .unwrap_or(value)
    }
}

/// The value typed into Camera Sensitivity's box: shown as typed, used
/// clamped to what the camera can take.
pub(crate) fn typed_sensitivity(text: &str) -> Option<f32> {
    text.trim()
        .parse::<f32>()
        .ok()
        .filter(|v| v.is_finite() && *v > 0.)
        .map(|v| v.min(10.))
}

/// The sensitivity shown in the box: two decimals at most, no trailing
/// zeros ("0.2", "0.36", "1").
pub(crate) fn sensitivity_label(value: f32) -> String {
    let text = format!("{:.2}", value);
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// The next item after `current` in `cycle`, wrapping, `forward` or back.
pub(crate) fn cycle<T: PartialEq + Copy>(cycle: &[T], current: T, forward: bool) -> T {
    let at = cycle.iter().position(|v| *v == current).unwrap_or(0);
    let len = cycle.len();
    cycle[if forward {
        (at + 1) % len
    } else {
        (at + len - 1) % len
    }]
}

/// What a game's own settings (`CoreGui:AddSetting`) were left at, for the
/// editor's next run of it.
static KEPT: RwLock<Option<serde_json::Value>> = RwLock::new(None);

pub(crate) fn kept() -> serde_json::Value {
    let kept = KEPT.read().ok().and_then(|kept| kept.clone());
    kept.unwrap_or_default()
}

pub(crate) fn keep(value: serde_json::Value) {
    if let Ok(mut kept) = KEPT.write() {
        *kept = Some(value);
    }
}

static CURRENT: RwLock<Option<GameSettings>> = RwLock::new(None);

/// The settings now.
pub(crate) fn get() -> GameSettings {
    CURRENT
        .read()
        .ok()
        .and_then(|s| s.clone())
        .unwrap_or_default()
}

/// Replaces the settings; whether anything changed.
pub(crate) fn set(settings: GameSettings) -> bool {
    let Ok(mut current) = CURRENT.write() else {
        return false;
    };
    let changed = current.as_ref() != Some(&settings);
    *current = Some(settings);
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sensitivity_steps_like_the_real_client() {
        assert_eq!(step_sensitivity(0.2, true), 0.36);
        assert_eq!(step_sensitivity(1.0, true), 1.6);
        assert_eq!(step_sensitivity(4.0, true), 4.0);
        assert_eq!(step_sensitivity(0.2, false), 0.2);
        assert_eq!(sensitivity_segments(0.2), 0);
        assert_eq!(sensitivity_segments(1.0), 5);
        assert_eq!(sensitivity_segments(2.5), 8);
        assert_eq!(sensitivity_segments(9.0), 10);
        assert_eq!(sensitivity_segments(0.1), 0);
        assert_eq!(sensitivity_label(0.36), "0.36");
        assert_eq!(sensitivity_label(1.0), "1");
        assert_eq!(sensitivity_label(0.2), "0.2");
        assert_eq!(typed_sensitivity(" 2.5 "), Some(2.5));
        assert_eq!(typed_sensitivity("abc"), None);
    }

    #[test]
    fn our_settings_page_changes_only_what_it_shows() {
        let before = GameSettings {
            framerate_cap: 120,
            ..GameSettings::default()
        };
        let mut user = before.user_settings();
        user.saved_quality = 7;
        user.master_volume = 0.3;
        let after = before.clone().with_user(&user);
        assert_eq!(after.quality_level(), Some(7));
        assert_eq!(after.master_volume, 0.3);
        assert_eq!(after.framerate_cap, 120);
        user.saved_quality = 0;
        assert_eq!(after.with_user(&user).quality_level(), None);
    }

    #[test]
    fn quality_steps_spread_over_the_21_levels() {
        assert_eq!(render_level(1), 2);
        assert_eq!(render_level(5), 11);
        assert_eq!(render_level(10), 21);
        let manual = GameSettings {
            graphics_manual: true,
            graphics_level: 3,
            ..GameSettings::default()
        };
        assert_eq!(manual.render_quality(), rbx_viewer::QualityLevel::Level(6));
        assert_eq!(manual.user_settings().saved_quality, 3);
        assert_eq!(GameSettings::default().user_settings().saved_quality, 0);
    }

    #[test]
    fn the_camera_mode_cycle_skips_orbital_and_wraps() {
        assert_eq!(cycle(&CAMERA_MODES, 0, true), 1);
        assert_eq!(cycle(&CAMERA_MODES, 2, true), 4);
        assert_eq!(cycle(&CAMERA_MODES, 4, true), 0);
        assert_eq!(cycle(&CAMERA_MODES, 0, false), 4);
    }

    #[test]
    fn the_default_frame_rate_follows_the_display_and_a_set_one_caps_it() {
        let hz = |hz: f64| Duration::from_secs_f64(1. / hz);
        let default = GameSettings::default();
        for refresh in [60., 75., 144., 240.] {
            assert_eq!(default.play_interval(hz(refresh)), hz(refresh));
        }
        let capped = GameSettings {
            framerate_cap: 60,
            ..GameSettings::default()
        };
        assert_eq!(capped.play_interval(hz(144.)), hz(60.));
        // A cap above the display's rate draws no more than it shows.
        let high = GameSettings {
            framerate_cap: 240,
            ..GameSettings::default()
        };
        assert_eq!(high.play_interval(hz(75.)), hz(75.));
    }

    #[test]
    fn a_saved_file_round_trips_and_bad_values_fall_back() {
        let mut settings = GameSettings {
            master_volume: 0.3,
            camera_mode: 2,
            framerate_cap: 144,
            output_device: Some("sink".into()),
            ..GameSettings::default()
        };
        let file = serde_json::json!({ "local_run_settings": settings.json() });
        assert_eq!(GameSettings::read(&file), settings);
        settings.camera_mode = 3;
        settings.framerate_cap = 59;
        settings.text_size = 9;
        let file = serde_json::json!({ "local_run_settings": settings.json() });
        let read = GameSettings::read(&file);
        assert_eq!(
            (read.camera_mode, read.framerate_cap, read.text_size),
            (0, -1, 4)
        );
        assert_eq!(
            GameSettings::read(&serde_json::json!({})),
            GameSettings::default()
        );
    }
}
