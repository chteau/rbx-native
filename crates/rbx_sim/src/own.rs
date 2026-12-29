//! RbxNative's own interface over a running game, and the `rbxnative` API
//! games change it with. All of it is Luau (`own/`), on the GUI instances any
//! game uses: a menu, a hotbar, a player list, a health bar and notices, in
//! two styles. A session has it when the host asks ([`crate::Session::set_own`]):
//! exported games always, the editor's Local Run when the user picks it.

use rbx_lua::server::{CoreName, CoreRequest, UserSettings};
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
    ("Names", include_str!("own/Names.luau")),
    ("Notices", include_str!("own/Notices.luau")),
    ("Multiplayer", include_str!("own/Multiplayer.luau")),
    ("Ads", include_str!("own/Ads.luau")),
    ("Shop", include_str!("own/Shop.luau")),
    ("Play", include_str!("own/Play.luau")),
    ("Talk", include_str!("own/Talk.luau")),
    ("Phrases", include_str!("own/Phrases.luau")),
    ("Room", include_str!("own/Room.luau")),
    ("Doorman", include_str!("own/Doorman.luau")),
    ("Account", include_str!("own/Account.luau")),
    ("AccountPage", include_str!("own/AccountPage.luau")),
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
    /// The host does [`HostRequest::Copy`] and [`HostRequest::Paste`].
    pub clipboard: bool,
    pub style: Style,
    /// What the interface asked to keep last time (`Save`).
    pub kept: Value,
    /// How the game is played with others: `Friends` or `Server`, empty for
    /// one player. Then players talk by the chat rule, and there is a page
    /// to play together.
    pub mode: &'static str,
    /// Words nobody gets to read in the chat, on the machine that has the
    /// say; with any, the players may write their own text.
    pub words: Vec<String>,
    /// The logins this copy or this server has: `Google`, `Apple`,
    /// `Discord`. A player is offered what both have.
    pub logins: Vec<String>,
    /// The company the server has text written by, empty for none.
    pub ai: String,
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
            "clipboard": self.clipboard,
            "kept": self.kept,
            "mode": if self.mode.is_empty() { "Solo" } else { self.mode },
            "words": self.words,
            "logins": self.logins,
            "ai": self.ai,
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
    /// Put this text on the clipboard.
    Copy(String),
    /// Join with the invite on the clipboard.
    Paste,
    /// Show this page in the player's own browser. One of [`safe_link`]'s.
    Open(String),
    Together(Together),
    Selling(Selling),
}

/// What the shop and the ads are asked for, by the player or by the game.
#[derive(Clone, Debug, PartialEq)]
pub enum Selling {
    /// Look again for what the player bought before.
    Restore,
    /// What the player chose in the dialog of a store without one of its
    /// own: `buy`, `wait`, `fail` or `cancel`.
    Answer(String),
    /// Show an ad, `Rewarded` or `Interstitial`. What becomes of it is told
    /// under the same number.
    Show { kind: String, id: u64 },
    /// Tell the game's makers about the last ad.
    Report,
    /// The player's choices about ads and their data.
    Choices,
}

/// What the player asked for on the page to play together.
#[derive(Clone, Debug, PartialEq)]
pub enum Together {
    /// Open this game to others.
    Host,
    /// Go to the game this invite or address is for.
    Join(String),
    /// Close the game to others, or leave someone else's.
    Leave,
    /// See which games there are, for the next few seconds.
    Look,
    /// The name others see.
    Name(String),
    /// Nothing of this player any more, or again.
    Block { user: i64, name: String, on: bool },
    /// Send this player away: the host's word.
    Remove(i64),
}

/// The interface of one running client.
#[derive(Default)]
pub(crate) struct Running {
    /// The state it last heard.
    pub(crate) told: Value,
    /// Whether it draws the names over heads, and the ones it last heard.
    pub(crate) names: bool,
    pub(crate) told_names: Vec<CoreName>,
    /// See [`crate::Simulation::set_together`].
    pub(crate) together: Value,
    /// See [`crate::Simulation::set_selling`].
    pub(crate) selling: Value,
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

/// `url` if it may be handed to a browser: a page on the internet, or on
/// this very machine while a developer tries things out. Anything else could
/// start a program.
pub fn safe_link(url: &str) -> Option<&str> {
    let rest = url.strip_prefix("https://").or_else(|| {
        let rest = url.strip_prefix("http://")?;
        let host = rest.split(['/', ':', '?', '#']).next()?;
        matches!(host, "localhost" | "127.0.0.1").then_some(rest)
    })?;
    let host = rest.split(['/', '?', '#']).next()?;
    let plain = url
        .bytes()
        .all(|b| b.is_ascii_graphic() && !b"\"'`<>\\^{|}".contains(&b));
    (plain && url.len() <= 500 && !host.is_empty() && !host.contains('@')).then_some(url)
}

/// No invite, name or address is near as long.
fn cut(text: &str) -> String {
    text.chars().take(2000).collect()
}

fn selling(request: &CoreRequest) -> Option<Selling> {
    let value = &request.value;
    Some(match request.name.as_str() {
        "Restore" => Selling::Restore,
        "Answer" => Selling::Answer(cut(value.as_str()?)),
        "ShowAd" => Selling::Show {
            kind: cut(value["kind"].as_str()?),
            id: value["id"].as_f64()? as u64,
        },
        "ReportAd" => Selling::Report,
        "AdChoices" => Selling::Choices,
        _ => return None,
    })
}

/// Sorts `request` into what is done here and what the host has to do.
pub(crate) fn sort(
    request: &CoreRequest,
    settings: &UserSettings,
    asked: &mut Vec<HostRequest>,
) -> Do {
    let value = &request.value;
    let text = |value: &Value| value.as_str().map(cut);
    if let Some(ask) = selling(request) {
        asked.push(HostRequest::Selling(ask));
        return Do::Nothing;
    }
    let mut together = |ask: Together| asked.push(HostRequest::Together(ask));
    match request.name.as_str() {
        "Host" => together(Together::Host),
        "Together" => together(Together::Leave),
        "Look" => together(Together::Look),
        "Join" => {
            if let Some(text) = text(value) {
                together(Together::Join(text));
            }
        }
        "Name" => {
            if let Some(text) = text(value) {
                together(Together::Name(text));
            }
        }
        "Block" => {
            if let Some(user) = value["user"].as_f64() {
                together(Together::Block {
                    user: user as i64,
                    name: text(&value["name"]).unwrap_or_default(),
                    on: value["on"].as_bool().unwrap_or(true),
                });
            }
        }
        "Remove" => {
            if let Some(user) = value.as_f64() {
                together(Together::Remove(user as i64));
            }
        }
        "Copy" => {
            if let Some(text) = text(value) {
                asked.push(HostRequest::Copy(text));
            }
        }
        "Paste" => asked.push(HostRequest::Paste),
        "Open" => {
            if let Some(url) = value.as_str().and_then(safe_link) {
                asked.push(HostRequest::Open(url.to_owned()));
            }
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_pages_go_to_the_browser() {
        for good in [
            "https://play.example.com/login/abc",
            "https://example.com",
            "http://localhost:8080/login/abc",
        ] {
            assert_eq!(safe_link(good), Some(good));
        }
        let long = format!("https://example.com/{}", "a".repeat(500));
        for bad in [
            "http://example.com",
            "http://localhost.example.com",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "https://",
            "https://good.example@evil.example",
            "https://example.com/a b",
            "https://example.com/\"&calc",
            "-https://example.com",
            &long,
        ] {
            assert_eq!(safe_link(bad), None, "{bad}");
        }
    }
}
