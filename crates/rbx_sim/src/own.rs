//! RbxNative's own interface over a running game, and the `rbxnative` API
//! games change it with. All of it is Luau (`own/`), on the GUI instances any
//! game uses: a menu, a hotbar, a player list, a health bar and notices, in
//! two styles. A session has it when the host asks ([`crate::Session::set_own`]):
//! exported games always, the editor's Local Run when the user picks it.

use rbx_lua::server::{CoreRequest, UserSettings};
use serde_json::{json, Value};

use crate::gui::CoreGui;

/// The Luau, by the name it is imported under.
pub(crate) const SOURCES: rbx_lua::server::Sources = &[
    ("Client", include_str!("own/Client.luau")),
    ("Server", include_str!("own/Server.luau")),
    ("App", include_str!("own/App.luau")),
    ("Api", include_str!("own/Api.luau")),
    ("Signal", include_str!("own/Signal.luau")),
    ("Theme", include_str!("own/Theme.luau")),
    ("Make", include_str!("own/Make.luau")),
    ("Icons", include_str!("own/Icons.luau")),
    ("Controls", include_str!("own/Controls.luau")),
    ("Menu", include_str!("own/Menu.luau")),
    ("Classic", include_str!("own/Classic.luau")),
    ("Docks", include_str!("own/Docks.luau")),
    ("Pages", include_str!("own/Pages.luau")),
    ("Hud", include_str!("own/Hud.luau")),
    ("Tools", include_str!("own/Tools.luau")),
    ("Notices", include_str!("own/Notices.luau")),
];

/// Which of the two styles the interface opens in. A game may change it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Style {
    /// Laid out as Roblox players know it, drawn by us.
    Classic,
    #[default]
    RbxNative,
}

impl Style {
    pub fn name(self) -> &'static str {
        match self {
            Style::Classic => "Classic",
            Style::RbxNative => "RbxNative",
        }
    }

    pub fn parse(name: &str) -> Option<Style> {
        [Style::Classic, Style::RbxNative]
            .into_iter()
            .find(|style| style.name().eq_ignore_ascii_case(name))
    }
}

/// What the host says of itself and of the game.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Own {
    pub title: String,
    pub version: String,
    /// `Windows`, `macOS`, `Linux`, `Android` or `iOS`.
    pub platform: String,
    /// A game exported as an app, rather than the editor's Local Run.
    pub exported: bool,
    pub touch: bool,
    /// The window can go full screen.
    pub windowed: bool,
    pub style: Style,
    /// What the interface asked to keep last time (`Save`).
    pub kept: Value,
}

impl Own {
    pub(crate) fn setup(&self) -> Value {
        json!({
            "title": self.title,
            "version": self.version,
            "platform": self.platform,
            "exported": self.exported,
            "touch": self.touch,
            "windowed": self.windowed,
            "style": self.style.name(),
            "kept": self.kept,
        })
    }
}

/// What the player asked for that only the host can do.
#[derive(Clone, Debug, PartialEq)]
pub enum HostRequest {
    Leave,
    Fullscreen(bool),
    /// The player's settings changed: draw and keep them.
    Settings(UserSettings),
    /// Keep this for the next start's [`Own::kept`].
    Save(Value),
}

/// The interface of one running client.
#[derive(Default)]
pub(crate) struct Running {
    /// The state it last heard.
    told: Value,
    pub(crate) asked: Vec<HostRequest>,
}

impl Running {
    /// Whether `state` is news.
    pub(crate) fn tell(&mut self, state: &Value) -> bool {
        let news = self.told != *state;
        if news {
            self.told = state.clone();
        }
        news
    }
}

/// What the interface reads of the game.
pub(crate) fn state(core: &CoreGui, settings: &UserSettings) -> Value {
    json!({
        "topbar": core.topbar,
        "typing": core.typing,
        "canReset": core.can_reset,
        "health": core.health.map(|(now, max)| json!({ "now": now, "max": max })),
        "hotbar": core.hotbar.as_ref().map(|slots| {
            slots.iter().map(|slot| json!({
                "name": slot.name, "icon": slot.icon, "held": slot.held,
            })).collect::<Vec<_>>()
        }),
        "stats": core.stats,
        "players": core.players.as_ref().map(|rows| {
            rows.iter().map(|row| json!({
                "userId": row.user_id, "name": row.name, "display": row.display_name,
                "team": row.team, "stats": row.stats,
            })).collect::<Vec<_>>()
        }),
        "emotes": core.emotes.as_ref().map(|menu| {
            menu.slots.iter().map(|slot| json!({
                "slot": slot.slot, "name": slot.name,
            })).collect::<Vec<_>>()
        }),
        "mouseLockOff": core.mouse_lock_off,
        "settings": settings_json(settings),
    })
}

/// `settings` as the interface and the kept file have them.
pub fn settings_json(settings: &UserSettings) -> Value {
    json!({
        "Volume": settings.master_volume,
        "Quality": settings.saved_quality,
        "Sensitivity": settings.mouse_sensitivity,
        "CameraInverted": settings.camera_inverted,
        "ShiftLock": settings.shift_lock_switch,
        "ReducedMotion": settings.reduced_motion,
        "Stats": settings.performance_stats,
        "Fullscreen": settings.fullscreen,
    })
}

/// Sets the settings `values` has in `settings`; what doesn't fit is left.
pub fn read_settings(settings: &mut UserSettings, values: &Value) {
    let flag = |name: &str, into: &mut bool| {
        if let Some(value) = values[name].as_bool() {
            *into = value;
        }
    };
    let number =
        |name: &str, low: f64, high: f64| values[name].as_f64().map(|value| value.clamp(low, high));
    flag("CameraInverted", &mut settings.camera_inverted);
    flag("ShiftLock", &mut settings.shift_lock_switch);
    flag("ReducedMotion", &mut settings.reduced_motion);
    flag("Stats", &mut settings.performance_stats);
    flag("Fullscreen", &mut settings.fullscreen);
    if let Some(volume) = number("Volume", 0., 1.) {
        settings.master_volume = volume as f32;
    }
    if let Some(level) = number("Quality", 0., 10.) {
        settings.saved_quality = level as u32;
    }
    if let Some(speed) = number("Sensitivity", 0.05, 4.) {
        settings.mouse_sensitivity = speed as f32;
    }
}

/// What the simulation does about a request itself.
pub(crate) enum Do {
    Nothing,
    Menu(bool),
    Reset,
    /// The hotbar slot whose key was as good as pressed.
    Equip(usize),
    Emote(u8),
    Settings(UserSettings),
}

/// Sorts `request` into what is done here and what the host has to do.
pub(crate) fn sort(
    request: &CoreRequest,
    settings: &UserSettings,
    asked: &mut Vec<HostRequest>,
) -> Do {
    let value = &request.value;
    match request.name.as_str() {
        "Leave" => asked.push(HostRequest::Leave),
        "Save" => asked.push(HostRequest::Save(value.clone())),
        "Menu" => return Do::Menu(value.as_bool().unwrap_or(false)),
        "Reset" => return Do::Reset,
        "Equip" => {
            if let Some(slot) = value.as_u64() {
                return Do::Equip(slot as usize);
            }
        }
        "Emote" => {
            if let Some(slot) = value.as_u64() {
                return Do::Emote(slot as u8);
            }
        }
        "Settings" => {
            let mut changed = settings.clone();
            read_settings(&mut changed, value);
            if changed.fullscreen != settings.fullscreen {
                asked.push(HostRequest::Fullscreen(changed.fullscreen));
            }
            if changed != *settings {
                asked.push(HostRequest::Settings(changed.clone()));
            }
            return Do::Settings(changed);
        }
        _ => {}
    }
    Do::Nothing
}
