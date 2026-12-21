//! The Escape menu's Settings tab, laid out and worded as the real client's
//! (measured off it at 1280×860): four sections of 50 px rows, a title and
//! caption on the left, the control in a 467 px column on the right, the
//! row under the mouse or the keyboard's focus lit. What each row sets
//! lives in [`GameSettings`]; the shell applies it.

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::icons::{icon, Glyph};
use super::{solid, tpx, CoreAction, CoreGuiView, Focus, WHITE};
use crate::game_settings::{self as gs, GameSettings};
use crate::workspace_view::WorkspaceView;

/// A row of the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Row {
    Volume,
    InputDevice,
    OutputDevice,
    VoiceChat,
    Rephrase,
    AutoTranslate,
    GameLanguage,
    Feedback,
    ChatTranslation,
    FriendNotifications,
    Fullscreen,
    Transparency,
    TextSize,
    PerformanceStats,
    MicroProfiler,
    GraphicsMode,
    GraphicsQuality,
    Haptics,
    ReduceMotion,
    FrameRate,
    CameraMode,
    CameraInverted,
    Sensitivity,
    MovementMode,
    ShiftLock,
    UiNavigation,
    PlayerNames,
    Badges,
}

/// The sections, in order, with their rows.
pub(crate) const SECTIONS: [(Section, &[Row]); 4] = [
    (
        Section::Audio,
        &[Row::Volume, Row::InputDevice, Row::OutputDevice],
    ),
    (
        Section::Chat,
        &[
            Row::VoiceChat,
            Row::Rephrase,
            Row::AutoTranslate,
            Row::GameLanguage,
            Row::Feedback,
            Row::ChatTranslation,
            Row::FriendNotifications,
        ],
    ),
    (
        Section::Display,
        &[
            Row::Fullscreen,
            Row::Transparency,
            Row::TextSize,
            Row::PerformanceStats,
            Row::MicroProfiler,
            Row::GraphicsMode,
            Row::GraphicsQuality,
            Row::Haptics,
            Row::ReduceMotion,
            Row::FrameRate,
        ],
    ),
    (
        Section::Controls,
        &[
            Row::CameraMode,
            Row::CameraInverted,
            Row::Sensitivity,
            Row::MovementMode,
            Row::ShiftLock,
            Row::UiNavigation,
            Row::PlayerNames,
            Row::Badges,
        ],
    ),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Section {
    Audio,
    Chat,
    Display,
    Controls,
}

impl Section {
    fn title(self) -> &'static str {
        match self {
            Section::Audio => t!("coreset-audio"),
            Section::Chat => t!("coreset-chat-language"),
            Section::Display => t!("coreset-display-graphics"),
            Section::Controls => t!("coreset-view-controls"),
        }
    }
}

/// Every row, top to bottom.
pub(crate) fn rows() -> impl Iterator<Item = Row> {
    SECTIONS.iter().flat_map(|(_, rows)| rows.iter().copied())
}

/// An audio device a row cycles through: its name (`None` follows the
/// system's default) and what the row shows.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Device {
    pub(crate) name: Option<String>,
    pub(crate) label: String,
}

/// What the page needs beyond the settings: the game's developer locks,
/// its languages and the machine's audio devices.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct PageContext {
    /// `DevComputerCameraMode`, `DevComputerMovementMode`: 0 lets the
    /// player pick.
    pub(crate) dev_camera: u32,
    pub(crate) dev_movement: u32,
    /// `DevEnableMouseLock` off.
    pub(crate) mouse_lock_off: bool,
    /// The locales the place's tables translate to.
    pub(crate) locales: Vec<String>,
    pub(crate) outputs: Vec<Device>,
    pub(crate) inputs: Vec<Device>,
}

/// A row's control, as drawn.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Control {
    /// `<` value `>`; no arrows when it can't change.
    Cycle {
        value: String,
        arrows: bool,
    },
    /// `-` segments `+`, `lit` of `segments` filled; each button hides at
    /// its end. `ends` are the labels under a slider's two ends.
    Bar {
        segments: usize,
        lit: usize,
        minus: bool,
        plus: bool,
        ends: Option<(&'static str, &'static str)>,
    },
    /// Camera Sensitivity: a bar and the number box.
    Sensitivity {
        lit: usize,
        minus: bool,
        plus: bool,
        text: String,
    },
    Dropdown {
        value: String,
    },
    Button {
        label: &'static str,
        enabled: bool,
    },
}

/// One row as drawn: its title, caption lines and control.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RowView {
    pub(crate) row: Row,
    pub(crate) title: &'static str,
    pub(crate) caption: Vec<&'static str>,
    pub(crate) control: Control,
}

fn on_off(on: bool) -> String {
    (if on {
        t!("coreset-on")
    } else {
        t!("coreset-off")
    })
    .to_owned()
}

fn show_hide(on: bool) -> String {
    (if on {
        t!("coreset-show")
    } else {
        t!("coreset-hide")
    })
    .to_owned()
}

fn cycle(value: String) -> Control {
    Control::Cycle {
        value,
        arrows: true,
    }
}

fn locked(value: &str) -> Control {
    Control::Cycle {
        value: value.to_owned(),
        arrows: false,
    }
}

/// A locale's name as the Game Language list shows it.
pub(crate) fn locale_name(locale: &str) -> String {
    let name = match locale.to_lowercase().as_str() {
        "en-us" | "en" => "English (United States)",
        "en-gb" => "English (United Kingdom)",
        "es-es" | "es" => "Spanish (Spain)",
        "es-mx" => "Spanish (Mexico)",
        "fr-fr" | "fr" => "French",
        "de-de" | "de" => "German",
        "it-it" | "it" => "Italian",
        "pt-br" | "pt" => "Portuguese (Brazil)",
        "ja-jp" | "ja" => "Japanese",
        "ko-kr" | "ko" => "Korean",
        "zh-cn" | "zh-hans" => "Chinese (Simplified)",
        "zh-tw" | "zh-hant" => "Chinese (Traditional)",
        "ru-ru" | "ru" => "Russian",
        "th-th" | "th" => "Thai",
        "tr-tr" | "tr" => "Turkish",
        "id-id" | "id" => "Indonesian",
        "vi-vn" | "vi" => "Vietnamese",
        "pl-pl" | "pl" => "Polish",
        "ar-001" | "ar" => "Arabic",
        "nl-nl" | "nl" => "Dutch",
        "sv-se" | "sv" => "Swedish",
        "uk-ua" | "uk" => "Ukrainian",
        other => return other.to_owned(),
    };
    name.to_owned()
}

/// Game Language's choices: the game's own language, then each locale
/// its tables translate to.
pub(crate) fn languages(ctx: &PageContext) -> Vec<(Option<String>, String)> {
    let mut out = vec![(
        None,
        t!("coreset-language-original", name = locale_name("en-us")),
    )];
    for locale in &ctx.locales {
        if locale != "en-us" {
            out.push((Some(locale.clone()), locale_name(locale)));
        }
    }
    out
}

/// Maximum Frame Rate's choices.
pub(crate) fn frame_rates() -> Vec<(i32, String)> {
    let display = crate::pacing::display_fps();
    std::iter::once((-1, t!("coreset-fps-default", fps = display)))
        .chain(
            gs::FRAME_RATES
                .iter()
                .map(|fps| (*fps, t!("coreset-fps", fps = fps))),
        )
        .collect()
}

fn device_label(devices: &[Device], name: &Option<String>) -> String {
    devices
        .iter()
        .find(|d| &d.name == name)
        .map(|d| d.label.clone())
        .unwrap_or_else(|| match name {
            Some(name) => name.clone(),
            None => t!("coreset-default").to_owned(),
        })
}

/// How `row` looks with `s` in `ctx`.
pub(crate) fn view(row: Row, s: &GameSettings, ctx: &PageContext, typing: Option<&str>) -> RowView {
    // Rows whose feature needs Roblox's servers keep the player's choice
    // and say Local Run can't act on it.
    let offline = || t!("coreset-offline");
    let (title, caption, control): (&'static str, Vec<&'static str>, Control) = match row {
        Row::Volume => {
            let lit = (s.master_volume * 10.).round() as usize;
            (
                t!("coregui-volume"),
                vec![],
                Control::Bar {
                    segments: 10,
                    lit,
                    minus: lit > 0,
                    plus: lit < 10,
                    ends: None,
                },
            )
        }
        Row::InputDevice => (
            t!("coreset-input-device"),
            vec![],
            cycle(device_label(&ctx.inputs, &s.input_device)),
        ),
        Row::OutputDevice => (
            t!("coreset-output-device"),
            vec![],
            cycle(device_label(&ctx.outputs, &s.output_device)),
        ),
        Row::VoiceChat => (
            t!("coreset-voice-chat"),
            vec![offline()],
            locked(t!("coreset-off")),
        ),
        Row::Rephrase => (
            t!("coreset-rephrased"),
            vec![t!("coreset-rephrased-caption"), offline()],
            cycle(on_off(s.rephrase)),
        ),
        Row::AutoTranslate => (
            t!("coreset-auto-translations"),
            vec![t!("coreset-auto-translations-caption"), offline()],
            cycle(on_off(s.auto_translate)),
        ),
        Row::GameLanguage => {
            let value = languages(ctx)
                .into_iter()
                .find(|(l, _)| *l == s.game_locale)
                .map(|(_, name)| name)
                .unwrap_or_else(|| locale_name(s.game_locale.as_deref().unwrap_or("en-us")));
            (
                t!("coreset-game-language"),
                vec![],
                Control::Dropdown { value },
            )
        }
        Row::Feedback => (
            t!("coreset-translation-feedback"),
            vec![offline()],
            Control::Button {
                label: t!("coreset-give-feedback"),
                enabled: false,
            },
        ),
        Row::ChatTranslation => (
            t!("coreset-chat-translation"),
            vec![offline()],
            cycle(on_off(s.chat_translation)),
        ),
        Row::FriendNotifications => (
            t!("coreset-friend-notifications"),
            vec![offline()],
            cycle(on_off(s.friend_notifications)),
        ),
        Row::Fullscreen => (
            t!("coreset-fullscreen"),
            vec![],
            cycle(on_off(s.fullscreen)),
        ),
        Row::Transparency => {
            let lit = usize::from(s.transparency);
            (
                t!("coreset-transparency"),
                vec![t!("coreset-transparency-caption")],
                Control::Bar {
                    segments: 10,
                    lit,
                    minus: lit > 0,
                    plus: lit < 10,
                    ends: Some((t!("coreset-transparent"), t!("coreset-opaque"))),
                },
            )
        }
        Row::TextSize => {
            let lit = usize::from(s.text_size - 1);
            (
                t!("coreset-text-size"),
                vec![t!("coreset-text-size-caption")],
                Control::Bar {
                    segments: 3,
                    lit,
                    minus: lit > 0,
                    plus: lit < 3,
                    ends: Some((t!("coreset-default"), t!("coreset-largest"))),
                },
            )
        }
        Row::PerformanceStats => (
            t!("coreset-performance-stats"),
            vec![],
            cycle(on_off(s.performance_stats)),
        ),
        Row::MicroProfiler => (
            t!("coreset-microprofiler"),
            vec![],
            cycle(on_off(s.micro_profiler)),
        ),
        Row::GraphicsMode => (
            t!("coreset-graphics-mode"),
            vec![],
            cycle(
                if s.graphics_manual {
                    t!("coreset-manual")
                } else {
                    t!("coreset-automatic")
                }
                .to_owned(),
            ),
        ),
        // Both buttons always show, as on the real client; in Automatic
        // the bar stays empty and they do nothing.
        Row::GraphicsQuality => (
            t!("coreset-graphics-quality"),
            vec![],
            Control::Bar {
                segments: 10,
                lit: s.quality_level().map_or(0, usize::from),
                minus: true,
                plus: true,
                ends: None,
            },
        ),
        Row::Haptics => (t!("coreset-haptics"), vec![], cycle(on_off(s.haptics))),
        Row::ReduceMotion => (
            t!("coreset-reduce-motion"),
            vec![t!("coreset-reduce-motion-caption")],
            cycle(on_off(s.reduced_motion)),
        ),
        Row::FrameRate => {
            let value = frame_rates()
                .into_iter()
                .find(|(fps, _)| *fps == s.framerate_cap)
                .map(|(_, label)| label)
                .unwrap_or_default();
            (
                t!("coreset-max-frame-rate"),
                vec![t!("coreset-max-frame-rate-caption")],
                Control::Dropdown { value },
            )
        }
        Row::CameraMode => (
            t!("coreset-camera-mode"),
            vec![],
            if ctx.dev_camera != 0 {
                locked(t!("coreset-set-by-developer"))
            } else {
                cycle(camera_mode_label(s.camera_mode).to_owned())
            },
        ),
        Row::CameraInverted => (
            t!("coreset-camera-inverted"),
            vec![],
            cycle(on_off(s.camera_inverted)),
        ),
        Row::Sensitivity => {
            let lit = gs::sensitivity_segments(s.mouse_sensitivity);
            let at_min = s.mouse_sensitivity <= gs::SENSITIVITY_STEPS[0] + 1e-4;
            let at_max = s.mouse_sensitivity >= gs::SENSITIVITY_STEPS[10] - 1e-4;
            (
                t!("coreset-camera-sensitivity"),
                vec![],
                Control::Sensitivity {
                    lit,
                    minus: !at_min,
                    plus: !at_max,
                    text: typing
                        .map(str::to_owned)
                        .unwrap_or_else(|| gs::sensitivity_label(s.mouse_sensitivity)),
                },
            )
        }
        Row::MovementMode => (
            t!("coreset-movement-mode"),
            vec![],
            if ctx.dev_movement != 0 {
                locked(t!("coreset-set-by-developer"))
            } else {
                cycle(movement_mode_label(s.movement_mode).to_owned())
            },
        ),
        Row::ShiftLock => (
            t!("coreset-shift-lock"),
            vec![],
            if ctx.mouse_lock_off {
                locked(t!("coreset-set-by-developer"))
            } else {
                cycle(on_off(s.shift_lock_switch))
            },
        ),
        Row::UiNavigation => (
            t!("coreset-ui-navigation"),
            vec![t!("coreset-ui-navigation-caption")],
            cycle(on_off(s.ui_navigation)),
        ),
        Row::PlayerNames => (
            t!("coreset-player-names"),
            vec![t!("coreset-player-names-caption")],
            cycle(show_hide(s.player_names)),
        ),
        Row::Badges => (
            t!("coreset-badges"),
            vec![t!("coreset-badges-caption"), offline()],
            cycle(show_hide(s.badge_visible)),
        ),
    };
    RowView {
        row,
        title,
        caption,
        control,
    }
}

fn camera_mode_label(mode: u8) -> &'static str {
    match mode {
        1 => t!("coreset-camera-classic"),
        2 => t!("coreset-camera-follow"),
        4 => t!("coreset-camera-toggle"),
        _ => t!("coreset-camera-default"),
    }
}

fn movement_mode_label(mode: u8) -> &'static str {
    match mode {
        1 => t!("coreset-movement-keyboard-mouse"),
        2 => t!("coreset-movement-click"),
        _ => t!("coreset-movement-default"),
    }
}

fn device_step(devices: &[Device], current: &Option<String>, forward: bool) -> Option<String> {
    if devices.is_empty() {
        return current.clone();
    }
    let names: Vec<Option<String>> = devices.iter().map(|d| d.name.clone()).collect();
    let at = names.iter().position(|n| n == current).unwrap_or(0);
    let len = names.len();
    names[if forward {
        (at + 1) % len
    } else {
        (at + len - 1) % len
    }]
    .clone()
}

/// `row`'s value one step on (`forward`: right, `+`) or back; whether it
/// moved. Locked rows and dropdowns don't step.
pub(crate) fn step(row: Row, s: &mut GameSettings, ctx: &PageContext, forward: bool) -> bool {
    let before = s.clone();
    let tenth = |v: f32| ((v * 10.).round() + if forward { 1. } else { -1. }).clamp(0., 10.) / 10.;
    match row {
        Row::Volume => s.master_volume = tenth(s.master_volume),
        Row::InputDevice => s.input_device = device_step(&ctx.inputs, &s.input_device, forward),
        Row::OutputDevice => s.output_device = device_step(&ctx.outputs, &s.output_device, forward),
        Row::Rephrase => s.rephrase = !s.rephrase,
        Row::AutoTranslate => s.auto_translate = !s.auto_translate,
        Row::ChatTranslation => s.chat_translation = !s.chat_translation,
        Row::FriendNotifications => s.friend_notifications = !s.friend_notifications,
        Row::Fullscreen => s.fullscreen = !s.fullscreen,
        Row::Transparency => {
            s.transparency = if forward {
                (s.transparency + 1).min(10)
            } else {
                s.transparency.saturating_sub(1)
            }
        }
        Row::TextSize => {
            s.text_size = if forward {
                (s.text_size + 1).min(4)
            } else {
                (s.text_size - 1).max(1)
            }
        }
        Row::PerformanceStats => s.performance_stats = !s.performance_stats,
        Row::MicroProfiler => s.micro_profiler = !s.micro_profiler,
        // Manual starts where it was left (5 the first time).
        Row::GraphicsMode => s.graphics_manual = !s.graphics_manual,
        Row::GraphicsQuality => {
            if s.graphics_manual {
                s.graphics_level = if forward {
                    (s.graphics_level + 1).min(10)
                } else {
                    (s.graphics_level - 1).max(1)
                }
            }
        }
        Row::Haptics => s.haptics = !s.haptics,
        Row::ReduceMotion => s.reduced_motion = !s.reduced_motion,
        Row::CameraMode if ctx.dev_camera == 0 => {
            s.camera_mode = gs::cycle(&gs::CAMERA_MODES, s.camera_mode, forward)
        }
        Row::CameraInverted => s.camera_inverted = !s.camera_inverted,
        Row::Sensitivity => {
            s.mouse_sensitivity = gs::step_sensitivity(s.mouse_sensitivity, forward)
        }
        Row::MovementMode if ctx.dev_movement == 0 => {
            s.movement_mode = gs::cycle(&gs::MOVEMENT_MODES, s.movement_mode, forward)
        }
        Row::ShiftLock if !ctx.mouse_lock_off => s.shift_lock_switch = !s.shift_lock_switch,
        Row::UiNavigation => s.ui_navigation = !s.ui_navigation,
        Row::PlayerNames => s.player_names = !s.player_names,
        Row::Badges => s.badge_visible = !s.badge_visible,
        _ => {}
    }
    *s != before
}

/// A bar's segment clicked: the value that lights `n` segments.
pub(crate) fn set_segments(row: Row, s: &mut GameSettings, n: usize) -> bool {
    let before = s.clone();
    match row {
        Row::Volume => s.master_volume = n as f32 / 10.,
        Row::Transparency => s.transparency = n as u8,
        Row::TextSize => s.text_size = n as u8 + 1,
        Row::GraphicsQuality if s.graphics_manual => s.graphics_level = (n as u8).max(1),
        Row::Sensitivity => s.mouse_sensitivity = gs::SENSITIVITY_STEPS[n.min(10)],
        _ => {}
    }
    *s != before
}

/// The open dropdown list: its row, its choices' labels and the one lit.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Dropdown {
    pub(crate) row: Row,
    pub(crate) at: usize,
}

pub(crate) fn dropdown_labels(row: Row, ctx: &PageContext) -> Vec<String> {
    match row {
        Row::GameLanguage => languages(ctx).into_iter().map(|(_, l)| l).collect(),
        Row::FrameRate => frame_rates().into_iter().map(|(_, l)| l).collect(),
        _ => Vec::new(),
    }
}

fn dropdown_index(row: Row, s: &GameSettings, ctx: &PageContext) -> usize {
    match row {
        Row::GameLanguage => languages(ctx)
            .iter()
            .position(|(l, _)| *l == s.game_locale)
            .unwrap_or(0),
        Row::FrameRate => frame_rates()
            .iter()
            .position(|(f, _)| *f == s.framerate_cap)
            .unwrap_or(0),
        _ => 0,
    }
}

fn pick(row: Row, s: &mut GameSettings, ctx: &PageContext, at: usize) -> bool {
    let before = s.clone();
    match row {
        Row::GameLanguage => {
            if let Some((locale, _)) = languages(ctx).into_iter().nth(at) {
                s.game_locale = locale;
            }
        }
        Row::FrameRate => {
            if let Some((fps, _)) = frame_rates().into_iter().nth(at) {
                s.framerate_cap = fps;
            }
        }
        _ => {}
    }
    *s != before
}

// Measured colours.
const ROW_LIT: u32 = 0x232527f2;
const DIVIDER: u32 = 0x282a30;
const CAPTION: u32 = 0xc1c2c2;
const SEGMENT_ON: u32 = 0xd9d9d9;
const SEGMENT_OFF: u32 = 0x393b3d;
const FIELD: u32 = 0x232527;
const FIELD_EDGE: u32 = 0x454545;
const FIELD_TEXT: u32 = 0xbdbebf;
const BUTTON_EDGE: u32 = 0xb7b8b9;
const BUTTON_TEXT: u32 = 0xb9b9b9;
const LIST: u32 = 0x393b3d;
const LIST_LIT: u32 = 0x595a5c;

/// The control column's width, its left edge 309 px into the row (after
/// the 10 px inset and the title column).
const COLUMN: f32 = 467.;
const TITLE: f32 = 299.;

impl CoreGuiView {
    /// Applies a change to the settings: kept for every view and handed to
    /// the shell to act on and save.
    pub(crate) fn change(&mut self, f: impl FnOnce(&mut GameSettings, &PageContext) -> bool) {
        let mut s = gs::get();
        if f(&mut s, &self.page) && gs::set(s.clone()) {
            self.actions.push(CoreAction::Settings(s));
        }
    }

    /// The page's rows as the keyboard walks them.
    fn focus_rows(&self) -> Vec<Row> {
        rows().collect()
    }

    /// Up or Down on the Settings page: the next row, then the menu's
    /// buttons (Resume first); Up from the buttons goes back to the last
    /// row.
    fn move_focus(&mut self, down: bool) {
        let rows = self.focus_rows();
        self.focus = Some(match self.focus {
            None => Focus::Row(rows[0]),
            Some(Focus::Row(row)) => {
                let at = rows.iter().position(|r| *r == row).unwrap_or(0);
                match (down, at) {
                    (true, at) if at + 1 == rows.len() => Focus::Footer(2),
                    (true, at) => Focus::Row(rows[at + 1]),
                    (false, 0) => Focus::Row(rows[0]),
                    (false, at) => Focus::Row(rows[at - 1]),
                }
            }
            Some(Focus::Footer(n)) => match down {
                true => Focus::Footer(n),
                false => Focus::Row(rows[rows.len() - 1]),
            },
        });
        if let Some(Focus::Row(row)) = self.focus {
            self.scroll_to(row);
        }
    }

    fn scroll_to(&self, row: Row) {
        // The scroller's children: a header before each section's rows.
        let mut index = 0;
        for (_, rows) in SECTIONS {
            index += 1;
            if let Some(at) = rows.iter().position(|r| *r == row) {
                self.settings_scroll.scroll_to_item(index + at);
                return;
            }
            index += rows.len();
        }
    }

    /// A menu key on the Settings page; whether it was the page's.
    pub(crate) fn settings_key(&mut self, key: &str, shift: bool) -> bool {
        if let Some(text) = self.typing.as_mut() {
            match key {
                "escape" => self.typing = None,
                "enter" => {
                    let typed = gs::typed_sensitivity(text);
                    self.typing = None;
                    if let Some(value) = typed {
                        self.change(|s, _| {
                            let changed = s.mouse_sensitivity != value;
                            s.mouse_sensitivity = value;
                            changed
                        });
                    }
                }
                "backspace" => {
                    text.pop();
                }
                _ => {}
            }
            return true;
        }
        if let Some(open) = self.dropdown.as_mut() {
            let count = dropdown_labels(open.row, &self.page).len();
            match key {
                "escape" => self.dropdown = None,
                "up" => open.at = open.at.saturating_sub(1),
                "down" => open.at = (open.at + 1).min(count.saturating_sub(1)),
                "enter" | "space" => {
                    let (row, at) = (open.row, open.at);
                    self.dropdown = None;
                    self.change(|s, ctx| pick(row, s, ctx, at));
                }
                _ => {}
            }
            return true;
        }
        let _ = shift;
        match (key, self.focus) {
            ("up", _) => self.move_focus(false),
            ("down", _) => self.move_focus(true),
            ("left", Some(Focus::Row(row))) => self.change(|s, ctx| step(row, s, ctx, false)),
            ("right", Some(Focus::Row(row))) => self.change(|s, ctx| step(row, s, ctx, true)),
            ("left", Some(Focus::Footer(n))) => {
                self.focus = Some(Focus::Footer(n.saturating_sub(1)))
            }
            ("right", Some(Focus::Footer(n))) => self.focus = Some(Focus::Footer((n + 1).min(2))),
            ("enter" | "space", Some(Focus::Row(row))) => self.activate(row),
            ("enter" | "space", Some(Focus::Footer(n))) => self.press_footer(n),
            _ => return false,
        }
        true
    }

    /// Enter on a row: a dropdown opens, the number box takes typing.
    fn activate(&mut self, row: Row) {
        match row {
            Row::GameLanguage | Row::FrameRate => {
                self.dropdown = Some(Dropdown {
                    row,
                    at: dropdown_index(row, &gs::get(), &self.page),
                });
            }
            Row::Sensitivity => self.typing = Some(String::new()),
            _ => {}
        }
    }

    /// Text typed while the number box is open; whether it took it.
    pub(crate) fn type_sensitivity(&mut self, text: &str) -> bool {
        let Some(typing) = self.typing.as_mut() else {
            return false;
        };
        typing.extend(text.chars().filter(|c| c.is_ascii_digit() || *c == '.'));
        true
    }

    fn press_footer(&mut self, n: usize) {
        match n {
            0 => self.ask(super::Confirm::Leave),
            1 => self.ask(super::Confirm::Respawn),
            _ => self.menu = false,
        }
    }

    /// The Settings tab coming up: its first row lit, as the real client
    /// lights Volume.
    pub(crate) fn settings_opened(&mut self) {
        // Nothing is lit until the pointer or a key picks a row, as in the
        // real client.
        self.focus = None;
        self.dropdown = None;
        self.typing = None;
        self.settings_scroll.set_offset(Point::default());
        self.list_devices();
    }
}

fn chevron(glyph: Glyph) -> Div {
    div()
        .w(px(32.))
        .flex_none()
        .h(px(36.))
        .flex()
        .items_center()
        .justify_center()
        .child(icon(glyph, 36.))
}

fn round_button(glyph: Glyph, shown: bool) -> Div {
    div()
        .size(px(32.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .when(shown, |this| this.child(icon(glyph, 32.)))
}

impl WorkspaceView {
    /// The Settings page: a header before each section, its rows after,
    /// all children of the scroller so the keyboard's row scrolls into
    /// view.
    pub(super) fn menu_settings(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let core = &self.core_gui;
        let s = gs::get();
        let mut page = div()
            .id("core-menu-page")
            .flex_1()
            .min_h_0()
            .px(px(32.))
            .pb(px(14.))
            .overflow_y_scroll()
            .track_scroll(&core.settings_scroll);
        for (n, (section, rows)) in SECTIONS.iter().enumerate() {
            page = page.child(
                div()
                    .h(px(if n == 0 { 53. } else { 54. }))
                    .when(n > 0, |this| this.pt(px(2.)))
                    .child(
                        div()
                            .h(px(if n == 0 { 53. } else { 52. }))
                            .mx(px(10.))
                            .pt(px(18.))
                            .when(n > 0, |this| {
                                this.pt(px(17.)).border_t_1().border_color(rgb(DIVIDER))
                            })
                            .text_size(tpx(20.))
                            .line_height(tpx(24.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(section.title()),
                    ),
            );
            for row in rows.iter().copied() {
                let view = view(row, &s, &core.page, core.typing.as_deref());
                page = page.child(self.settings_row(view, cx));
            }
        }
        page
    }

    fn settings_row(&self, view: RowView, cx: &mut Context<Self>) -> Stateful<Div> {
        let row = view.row;
        let lit = self.core_gui.focus == Some(Focus::Row(row));
        let captioned = !view.caption.is_empty();
        // Both columns give up width in step on a narrow window.
        let title = div()
            .flex_basis(px(TITLE))
            .flex_shrink(1.)
            .min_w_0()
            .pr(px(10.))
            .flex()
            .flex_col()
            .child(
                div()
                    .text_size(tpx(14.))
                    .line_height(tpx(17.))
                    .child(view.title),
            )
            .children(view.caption.iter().enumerate().map(|(i, line)| {
                div()
                    .when(i == 0, |this| this.mt(px(5.)))
                    .text_size(tpx(10.5))
                    .line_height(tpx(12.))
                    .text_color(rgb(CAPTION))
                    .child(*line)
            }));
        div()
            .id(("core-setting", row as usize))
            .min_h(px(50.))
            .pl(px(10.))
            .flex()
            .items_center()
            .when(captioned, |this| this.min_h(px(64.)).py(px(8.)))
            .rounded(px(6.))
            .when(lit, |this| this.bg(solid(ROW_LIT)))
            .on_mouse_move(cx.listener(move |view, _: &MouseMoveEvent, _, cx| {
                if view.core_gui.focus != Some(Focus::Row(row)) {
                    view.core_gui.focus = Some(Focus::Row(row));
                    cx.notify();
                }
            }))
            .child(title)
            .child(self.settings_control(row, view.control, cx))
    }

    fn settings_control(&self, row: Row, control: Control, cx: &mut Context<Self>) -> Div {
        let stepper = |forward: bool| {
            cx.listener(move |view: &mut Self, _: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                view.core_gui.focus = Some(Focus::Row(row));
                view.core_gui.change(|s, ctx| step(row, s, ctx, forward));
                cx.notify();
            })
        };
        let (back, fwd) = (stepper(false), stepper(true));
        let column = div()
            .flex_basis(px(COLUMN))
            .flex_shrink(1.)
            .min_w_0()
            .flex()
            .items_center()
            .text_size(tpx(14.));
        match control {
            Control::Cycle { value, arrows } => column
                .child(
                    chevron(Glyph::ChevronLeft)
                        .when(!arrows, |this| this.invisible())
                        .id(("core-setting-left", row as usize))
                        .cursor_pointer()
                        .on_mouse_down(MouseButton::Left, back),
                )
                .child(div().flex_1().text_center().truncate().child(value))
                .child(
                    chevron(Glyph::ChevronRight)
                        .when(!arrows, |this| this.invisible())
                        .id(("core-setting-right", row as usize))
                        .cursor_pointer()
                        .on_mouse_down(MouseButton::Left, fwd),
                )
                .when(!arrows, |this| this.text_color(rgb(CAPTION))),
            Control::Bar {
                segments,
                lit,
                minus,
                plus,
                ends,
            } => column
                .child(
                    round_button(Glyph::Minus, minus)
                        .id(("core-setting-minus", row as usize))
                        .when(minus, |this| this.cursor_pointer())
                        .on_mouse_down(MouseButton::Left, back),
                )
                .child(
                    div()
                        .flex_1()
                        .ml(px(21.))
                        .mr(px(19.))
                        .relative()
                        .when(ends.is_some(), |this| this.mb(px(16.)))
                        .child(self.segments(row, segments, lit, cx))
                        .when_some(ends, |this, (from, to)| {
                            this.child(
                                div()
                                    .absolute()
                                    .top(px(37.))
                                    .left_0()
                                    .right_0()
                                    .flex()
                                    .justify_between()
                                    .text_size(tpx(10.))
                                    .line_height(tpx(12.))
                                    .text_color(rgb(CAPTION))
                                    .child(from)
                                    .child(to),
                            )
                        }),
                )
                .child(
                    round_button(Glyph::Plus, plus)
                        .id(("core-setting-plus", row as usize))
                        .when(plus, |this| this.cursor_pointer())
                        .on_mouse_down(MouseButton::Left, fwd),
                ),
            Control::Sensitivity {
                lit,
                minus,
                plus,
                text,
            } => {
                let typing = self.core_gui.typing.is_some();
                column
                    .child(
                        round_button(Glyph::Minus, minus)
                            .id(("core-setting-minus", row as usize))
                            .on_mouse_down(MouseButton::Left, back),
                    )
                    .child(
                        div()
                            .flex_1()
                            .ml(px(21.))
                            .mr(px(21.))
                            .child(self.segments(row, 10, lit, cx)),
                    )
                    .child(
                        round_button(Glyph::Plus, plus)
                            .id(("core-setting-plus", row as usize))
                            .on_mouse_down(MouseButton::Left, fwd),
                    )
                    .child(
                        div()
                            .id("core-sensitivity-box")
                            .ml(px(9.))
                            .mr(px(10.))
                            .w(px(60.))
                            .h(px(32.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(6.))
                            .bg(rgb(FIELD))
                            .when(typing, |this| this.border_1().border_color(rgb(WHITE)))
                            .text_size(tpx(12.))
                            .cursor_text()
                            .child(text)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |view, _: &MouseDownEvent, _, cx| {
                                    cx.stop_propagation();
                                    view.core_gui.focus = Some(Focus::Row(row));
                                    view.core_gui.typing = Some(String::new());
                                    cx.notify();
                                }),
                            ),
                    )
            }
            Control::Dropdown { value } => column.child(
                div()
                    .id(("core-setting-dropdown", row as usize))
                    .flex_1()
                    .h(px(42.))
                    .pl(px(16.))
                    .pr(px(16.))
                    .flex()
                    .items_center()
                    .rounded(px(6.))
                    .bg(rgb(FIELD))
                    .border_1()
                    .border_color(rgb(FIELD_EDGE))
                    .text_color(rgb(FIELD_TEXT))
                    .cursor_pointer()
                    .child(div().flex_1().truncate().child(value))
                    .child(icon(Glyph::Caret, 21.))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |view, _: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            view.core_gui.focus = Some(Focus::Row(row));
                            view.core_gui.activate(row);
                            cx.notify();
                        }),
                    ),
            ),
            Control::Button { label, enabled } => column.child(
                div()
                    .flex_1()
                    .h(px(42.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(6.))
                    .border_1()
                    .border_color(rgb(BUTTON_EDGE))
                    .text_color(rgb(BUTTON_TEXT))
                    .when(!enabled, |this| this.opacity(0.5))
                    .child(label),
            ),
        }
    }

    /// A bar's segments, `lit` of `count` filled, the ends rounded; a
    /// click sets the value that lights up to the clicked one.
    fn segments(&self, row: Row, count: usize, lit: usize, cx: &mut Context<Self>) -> Div {
        div()
            .h(px(24.))
            .flex()
            .gap(px(4.))
            .children((0..count).map(|i| {
                div()
                    .id(("core-segment", row as usize * 16 + i))
                    .flex_1()
                    .h_full()
                    .cursor_pointer()
                    .bg(rgb(if i < lit { SEGMENT_ON } else { SEGMENT_OFF }))
                    .when(i == 0, |this| this.rounded_l(px(6.)))
                    .when(i + 1 == count, |this| this.rounded_r(px(6.)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |view, _: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            view.core_gui.focus = Some(Focus::Row(row));
                            // The first segment again turns the bar off.
                            let n = if i == 0 && lit == 1 { 0 } else { i + 1 };
                            view.core_gui.change(|s, _| set_segments(row, s, n));
                            cx.notify();
                        }),
                    )
            }))
    }

    /// The open dropdown: a list centred over the menu, the current choice
    /// lit (400 px wide, 51 px a choice, as the real client's).
    pub(super) fn settings_dropdown(&self, cx: &mut Context<Self>) -> Option<Div> {
        let open = self.core_gui.dropdown.clone()?;
        let labels = dropdown_labels(open.row, &self.core_gui.page);
        Some(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(rgba(0x000000a0))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|view, _: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        view.core_gui.dropdown = None;
                        cx.notify();
                    }),
                )
                .child(
                    div()
                        .id("core-dropdown")
                        .w(px(400.))
                        .max_h(relative(0.9))
                        .overflow_y_scroll()
                        .pt(px(10.))
                        .pb(px(14.))
                        .px(px(24.))
                        .rounded(px(8.))
                        .bg(rgb(LIST))
                        .text_color(rgb(0xffffff))
                        .text_size(tpx(14.))
                        .flex()
                        .flex_col()
                        .gap(px(1.))
                        .children(labels.into_iter().enumerate().map(|(i, label)| {
                            div()
                                .id(("core-dropdown-item", i))
                                .h(px(50.))
                                .flex_none()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded(px(6.))
                                .cursor_pointer()
                                .when(i == open.at, |this| this.bg(rgb(LIST_LIT)))
                                .child(label)
                                .on_mouse_move(cx.listener(
                                    move |view, _: &MouseMoveEvent, _, cx| {
                                        if let Some(open) = view.core_gui.dropdown.as_mut() {
                                            if open.at != i {
                                                open.at = i;
                                                cx.notify();
                                            }
                                        }
                                    },
                                ))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |view, _: &MouseDownEvent, _, cx| {
                                        cx.stop_propagation();
                                        let row = open.row;
                                        view.core_gui.dropdown = None;
                                        view.core_gui.change(|s, ctx| pick(row, s, ctx, i));
                                        cx.notify();
                                    }),
                                )
                        })),
                ),
        )
    }

    /// The page's scrollbar: a one-pixel line at the panel's right edge
    /// while the page scrolls.
    pub(super) fn settings_scrollbar(&self) -> Option<Div> {
        let handle = &self.core_gui.settings_scroll;
        let max = handle.max_offset().y;
        let view = handle.bounds().size.height;
        if max <= px(0.) || view <= px(0.) {
            return None;
        }
        let total = view + max;
        let thumb = view * (view / total);
        let top = (view - thumb) * (-handle.offset().y / max).clamp(0., 1.);
        Some(
            div()
                .absolute()
                .right(px(20.))
                .top(px(60.) + top)
                .w(px(1.))
                .h(thumb)
                .bg(rgba(0xffffff80)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{
        dropdown_labels, gs, pick, rows, step, view, Control, CoreAction, CoreGuiView, Device,
        Focus, GameSettings, PageContext, Row,
    };

    fn ctx() -> PageContext {
        PageContext {
            outputs: vec![
                Device {
                    name: None,
                    label: "Default (Speakers)".into(),
                },
                Device {
                    name: Some("usb".into()),
                    label: "Headset".into(),
                },
            ],
            ..PageContext::default()
        }
    }

    #[test]
    fn the_rows_follow_the_real_menu_order() {
        let all: Vec<Row> = rows().collect();
        assert_eq!(all.len(), 28);
        assert_eq!(all[0], Row::Volume);
        assert_eq!(all[27], Row::Badges);
    }

    #[test]
    fn volume_steps_in_tenths_and_hides_its_buttons_at_the_ends() {
        let mut s = GameSettings {
            master_volume: 0.1,
            ..GameSettings::default()
        };
        assert!(step(Row::Volume, &mut s, &ctx(), false));
        assert_eq!(s.master_volume, 0.);
        assert!(!step(Row::Volume, &mut s, &ctx(), false));
        let Control::Bar {
            lit, minus, plus, ..
        } = view(Row::Volume, &s, &ctx(), None).control
        else {
            panic!()
        };
        assert_eq!((lit, minus, plus), (0, false, true));
    }

    #[test]
    fn graphics_quality_only_moves_in_manual() {
        let mut s = GameSettings::default();
        assert!(!step(Row::GraphicsQuality, &mut s, &ctx(), true));
        assert!(step(Row::GraphicsMode, &mut s, &ctx(), true));
        assert_eq!(s.quality_level(), Some(5));
        assert!(step(Row::GraphicsQuality, &mut s, &ctx(), true));
        assert_eq!(s.quality_level(), Some(6));
    }

    #[test]
    fn a_developer_lock_shows_set_by_developer_and_holds() {
        let ctx = PageContext {
            dev_camera: 2,
            ..ctx()
        };
        let mut s = GameSettings::default();
        assert!(!step(Row::CameraMode, &mut s, &ctx, true));
        assert_eq!(
            view(Row::CameraMode, &s, &ctx, None).control,
            Control::Cycle {
                value: "Set by Developer".into(),
                arrows: false
            }
        );
    }

    #[test]
    fn devices_cycle_through_the_list_and_wrap() {
        let mut s = GameSettings::default();
        assert!(step(Row::OutputDevice, &mut s, &ctx(), true));
        assert_eq!(s.output_device.as_deref(), Some("usb"));
        assert!(step(Row::OutputDevice, &mut s, &ctx(), true));
        assert_eq!(s.output_device, None);
        let Control::Cycle { value, .. } = view(Row::OutputDevice, &s, &ctx(), None).control else {
            panic!()
        };
        assert_eq!(value, "Default (Speakers)");
    }

    #[test]
    fn the_frame_rate_list_starts_at_default() {
        let labels = dropdown_labels(Row::FrameRate, &ctx());
        assert_eq!(labels[0], "Default (60 FPS)");
        assert_eq!(labels.last().unwrap(), "240 FPS");
        let mut s = GameSettings::default();
        assert!(pick(Row::FrameRate, &mut s, &ctx(), 3));
        assert_eq!(s.framerate_cap, 144);
    }

    #[test]
    fn game_language_lists_the_original_then_the_tables_locales() {
        let ctx = PageContext {
            locales: vec!["en-us".into(), "fr-fr".into()],
            ..ctx()
        };
        assert_eq!(
            dropdown_labels(Row::GameLanguage, &ctx),
            ["English (United States) (Original)", "French"]
        );
    }

    #[test]
    fn keys_walk_the_rows_then_the_buttons() {
        let mut core = CoreGuiView::default();
        core.settings_opened();
        assert!(core.settings_key("up", false));
        assert_eq!(core.focus, Some(Focus::Row(Row::Volume)));
        core.settings_key("down", false);
        assert_eq!(core.focus, Some(Focus::Row(Row::InputDevice)));
        for _ in 0..40 {
            core.settings_key("down", false);
        }
        assert_eq!(core.focus, Some(Focus::Footer(2)));
        core.settings_key("up", false);
        assert_eq!(core.focus, Some(Focus::Row(Row::Badges)));
    }

    #[test]
    fn a_typed_sensitivity_is_kept_as_typed() {
        let mut core = CoreGuiView {
            focus: Some(Focus::Row(Row::Sensitivity)),
            ..Default::default()
        };
        core.activate(Row::Sensitivity);
        assert!(core.type_sensitivity("2.5"));
        assert!(core.settings_key("enter", false));
        assert_eq!(gs::get().mouse_sensitivity, 2.5);
        assert!(matches!(
            core.take_actions().as_slice(),
            [CoreAction::Settings(_)]
        ));
        gs::set(GameSettings::default());
    }
}
