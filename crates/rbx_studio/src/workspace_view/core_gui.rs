//! Play (local)'s default core GUI, drawn over the game view, laid out as
//! the current Roblox client lays its own (measured off captures of it):
//! the top bar's menu and chat buttons, the People list with `leaderstats`,
//! the chat window and bubbles, the backpack hotbar, health once hurt, the
//! red edge on death, the Escape menu with its respawn and leave
//! confirmations, the emotes menu, notifications and the message a kicked
//! player gets.
//! Our own drawing and icons from the sim's state (`rbx_sim::gui::CoreGui`);
//! nothing here copies Roblox's CoreScripts or images. Each part shows only
//! while the game leaves its `CoreGuiType` (and `TopbarEnabled`) on.

mod authority;
mod emotes;
mod icons;
pub(crate) mod loading;
mod perf_stats;
pub(crate) mod settings_page;
mod topbar_menu;

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use glam::Vec2;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rbx_lua::server::ChatLine;
use rbx_sim::gui::{CoreGui, HotbarSlot, PlayerRow};

use crate::shell::local_run::badges::Badges;

use self::icons::{icon, Glyph};
use super::WorkspaceView;

/// How long a `SendNotification` stays up.
const TOAST: Duration = Duration::from_secs(5);
/// How long a chat bubble stays over a head.
const BUBBLE: Duration = Duration::from_secs(8);
/// How long the chat window keeps its background after the last message or
/// keystroke; after that only its lines show.
const CHAT_FADE: Duration = Duration::from_secs(8);
/// Chat lines kept in the window.
const CHAT_LINES: usize = 60;
const NUMBER_KEYS: [&str; 10] = [
    "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine", "Zero",
];
/// The client's UI face, read from the Roblox content the player already
/// has (never shipped with us); the app's own face otherwise.
const FONT: &str = "Builder Sans";
/// The backpack's labels, still the legacy font in Studio's Play. Measured
/// there, "TestTool" is 42 px wide in its 60 px slot and a longer name
/// wraps mid-word ("MyVeryLon" / "gToolName"): Source Sans at 12 px here.
const HOTBAR_FONT: &str = "Source Sans Pro";
const WHITE: u32 = 0xf7f7f8;
/// The top bar buttons' fill.
const BAR: u32 = 0x191f24;
/// The top bar's logo from the view's top left corner, and the gap between
/// it and the pill: 16, 12 and 8 px in Studio's Play and in the client
/// alike.
pub(super) const BAR_LEFT: f32 = 16.;
const BAR_TOP: f32 = 12.;
const BAR_GAP: f32 = 8.;
/// Below this view height (logical pixels) the Escape menu packs tighter.
const SHORT_MENU: f32 = 600.;

/// The confirm and Resume buttons' blue.
const BLUE: u32 = 0x1e3072;
/// The equipped slot's outline.
const HELD: u32 = 0x5a8ee9;
/// The Escape menu's backdrop over the whole view, and its panel over
/// that. The game and its GUI stay drawn under both, as in Studio.
const MENU_BACKDROP: u32 = 0x00000080;
const MENU_PANEL: u32 = 0x000000b3;

/// What the player asked of the run through the core GUI, for the shell.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum CoreAction {
    Say(String),
    Reset,
    Leave,
    /// The Settings tab changed something (already kept, see
    /// `game_settings::set`): the shell applies and saves it.
    Settings(crate::game_settings::GameSettings),
    /// The test purchase dialog closed: bought or cancelled.
    Purchase(bool),
    /// The emotes menu opened or closed.
    EmotesMenu(bool),
    /// The emotes menu's pick: the emote in this slot.
    PlayEmote(u8),
}

/// The Escape menu's tabs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Tab {
    #[default]
    People,
    Settings,
    Gallery,
    Report,
    Help,
}

impl Tab {
    const ALL: [Tab; 5] = [
        Tab::People,
        Tab::Settings,
        Tab::Gallery,
        Tab::Report,
        Tab::Help,
    ];

    fn label(self) -> &'static str {
        match self {
            Tab::People => t!("coregui-people"),
            Tab::Settings => t!("coregui-tab-settings"),
            Tab::Gallery => t!("coregui-tab-gallery"),
            Tab::Report => t!("coregui-tab-report"),
            Tab::Help => t!("coregui-tab-help"),
        }
    }

    fn glyph(self) -> Glyph {
        match self {
            Tab::People => Glyph::People,
            Tab::Settings => Glyph::Settings,
            Tab::Gallery => Glyph::Gallery,
            Tab::Report => Glyph::Report,
            Tab::Help => Glyph::Help,
        }
    }
}

/// What the keyboard (or the gamepad's D-pad) has lit in the menu: a
/// Settings row, or one of the buttons (Leave, Respawn, Resume).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Focus {
    Row(settings_page::Row),
    Footer(usize),
}

pub(crate) use perf_stats::PerfSample;

/// The Text size setting's scale for core GUI text: Medium is the size
/// as measured, each step up a quarter more (Large draws 16 px text at 20).
static TEXT_SCALE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x3f80_0000);
/// `GuiService.PreferredTransparency`: 1 draws core GUI backgrounds as
/// they are, 0 opaque.
static PREFERRED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x3f80_0000);

fn set_preferences(settings: &crate::game_settings::GameSettings) {
    use std::sync::atomic::Ordering;
    let scale = 1. + settings.text_boost() / 16.;
    TEXT_SCALE.store(scale.to_bits(), Ordering::Relaxed);
    PREFERRED.store(
        settings.preferred_transparency().to_bits(),
        Ordering::Relaxed,
    );
}

/// `size` px of core GUI text at the player's Text size.
fn tpx(size: f32) -> Pixels {
    let scale = f32::from_bits(TEXT_SCALE.load(std::sync::atomic::Ordering::Relaxed));
    px(size * scale)
}

/// A core GUI background (`0xRRGGBBAA`) at the player's Background
/// transparency: its transparency times `PreferredTransparency`, as Roblox
/// asks of every translucent background.
fn solid(color: u32) -> Rgba {
    let preferred = f32::from_bits(PREFERRED.load(std::sync::atomic::Ordering::Relaxed));
    let mut out = rgba(color);
    out.a = 1. - (1. - out.a) * preferred.clamp(0., 1.);
    out
}

/// A question the menu asks before Respawn or Leave.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Confirm {
    Respawn,
    Leave,
}

/// A tool icon, `None` once it failed to load.
type Icon = Option<Arc<RenderImage>>;

/// What the overlay holds between frames.
pub(crate) struct CoreGuiView {
    pub(crate) state: Option<CoreGui>,
    toasts: Vec<(String, String, Instant)>,
    /// The message shown once the viewed player was kicked.
    pub(crate) kicked: Option<String>,
    /// The test purchase dialog (title, line) a script's prompt opened.
    pub(crate) purchase: Option<(String, String)>,
    /// The Escape menu is open.
    menu: bool,
    tab: Tab,
    confirm: Option<Confirm>,
    /// The chat window is open (the top bar's chat button).
    chat_open: bool,
    /// When the chat window last had something new: its background shows
    /// for [`CHAT_FADE`] after.
    chat_seen: Option<Instant>,
    /// The People list was closed (its X, or Tab).
    list_hidden: bool,
    /// What the player is typing into the chat bar, while it has the keys.
    draft: Option<String>,
    chat: Vec<ChatLine>,
    /// Each speaker's latest bubble, by user id.
    bubbles: HashMap<i64, (String, Instant)>,
    actions: Vec<CoreAction>,
    /// What the menu's keyboard focus lights.
    focus: Option<Focus>,
    /// The Settings dropdown open (Game Language, Maximum Frame Rate).
    dropdown: Option<settings_page::Dropdown>,
    /// What's typed into Camera Sensitivity's box while it has the keys.
    typing: Option<String>,
    settings_scroll: ScrollHandle,
    /// The developer's locks, the place's languages and the machine's
    /// audio devices, for the Settings rows.
    pub(crate) page: settings_page::PageContext,
    /// Performance Stats' history.
    pub(crate) perf: perf_stats::PerfStats,
    /// When Performance Stats last took a reading (four a second).
    perf_at: Option<Instant>,
    /// The machine's audio devices, listed off the UI thread as the
    /// Settings tab opens.
    devices: Arc<Mutex<Option<crate::audio::Devices>>>,
    /// Tool icons by `TextureId`, `None` while loading or when the image
    /// can't be had.
    icons: HashMap<String, Icon>,
    /// Icons the loading threads finished, not yet in `icons`.
    arrived: Arc<Mutex<Vec<(String, Icon)>>>,
    /// Who the People list marks as the owner and as verified.
    pub(crate) badges: crate::shell::local_run::badges::Badges,
    /// Play (local)'s loading screen, from the start until the player is
    /// in and it has faded (or the game took it down).
    pub(crate) loading: Option<loading::LoadingScreen>,
    wheel: emotes::Wheel,
    /// The top bar's menu button dropdown.
    top: topbar_menu::TopMenu,
    /// The Server Authority visualizer (Ctrl+Shift+F6).
    pub(crate) authority: authority::AuthorityViz,
}

impl Default for CoreGuiView {
    fn default() -> Self {
        CoreGuiView {
            state: None,
            toasts: Vec::new(),
            kicked: None,
            purchase: None,
            menu: false,
            tab: Tab::People,
            confirm: None,
            chat_open: false,
            chat_seen: None,
            list_hidden: false,
            draft: None,
            chat: Vec::new(),
            bubbles: HashMap::new(),
            actions: Vec::new(),
            focus: None,
            dropdown: None,
            typing: None,
            settings_scroll: ScrollHandle::new(),
            page: settings_page::PageContext::default(),
            perf: perf_stats::PerfStats::default(),
            perf_at: None,
            devices: Arc::default(),
            icons: HashMap::new(),
            arrived: Arc::default(),
            badges: Default::default(),
            loading: None,
            wheel: emotes::Wheel::default(),
            top: topbar_menu::TopMenu::default(),
            authority: Default::default(),
        }
    }
}

/// A message's text without its rich-text tags (a system message comes
/// wrapped in `<font …>`).
fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for c in text.chars() {
        match c {
            '<' => tag = true,
            '>' if tag => tag = false,
            _ if !tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// A speaker's name colour, steady per name.
fn name_colour(name: &str) -> Rgba {
    const COLOURS: [u32; 8] = [
        0xfd2943, 0x01a2ff, 0x02b857, 0xa75ec9, 0xda8541, 0xf5cd30, 0xe8bac8, 0xd7c59a,
    ];
    let hash = name
        .bytes()
        .fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(u32::from(b)));
    rgb(COLOURS[hash as usize % COLOURS.len()])
}

/// The share of health left, 0 to 1.
fn share(health: f64, max: f64) -> f32 {
    if max > 0.0 {
        (health / max).clamp(0.0, 1.0) as f32
    } else {
        0.0
    }
}

impl CoreGuiView {
    /// What the shell should do, since the last call.
    pub(crate) fn take_actions(&mut self) -> Vec<CoreAction> {
        std::mem::take(&mut self.actions)
    }

    /// Messages the viewed client showed: into the window, and a bubble
    /// over the speaker.
    pub(crate) fn push_chat(&mut self, lines: Vec<ChatLine>) {
        let now = Instant::now();
        if !lines.is_empty() {
            self.chat_seen = Some(now);
        }
        for line in lines {
            if line.user_id != 0 {
                self.bubbles.insert(line.user_id, (plain(&line.text), now));
            }
            self.chat.push(line);
        }
        let extra = self.chat.len().saturating_sub(CHAT_LINES);
        self.chat.drain(..extra);
        self.bubbles
            .retain(|_, (_, at)| now.duration_since(*at) < BUBBLE);
    }

    fn chat_allowed(&self) -> bool {
        self.state.as_ref().is_some_and(|s| s.chat)
    }

    fn typing_allowed(&self) -> bool {
        self.state.as_ref().is_some_and(|s| s.chat_bar)
    }

    /// Opens the chat window with the bar focused.
    fn focus_chat(&mut self) {
        if self.typing_allowed() {
            self.chat_open = true;
            self.draft = Some(String::new());
            self.chat_seen = Some(Instant::now());
        }
    }

    fn toggle_chat(&mut self) {
        self.chat_open = !self.chat_open && self.chat_allowed();
        if self.chat_open {
            // Opened, it shows lit with its bar, and only fades once left
            // alone for a while.
            self.chat_seen = Some(Instant::now());
        } else {
            self.draft = None;
        }
        self.chat_seen = Some(Instant::now());
    }

    fn open_menu(&mut self) {
        self.set_wheel(false);
        self.close_top_menu();
        self.menu = true;
        self.tab = Tab::People;
        self.confirm = None;
        self.draft = None;
        self.focus = None;
        self.dropdown = None;
        self.typing = None;
    }

    fn set_tab(&mut self, tab: Tab) {
        self.tab = tab;
        self.focus = None;
        if tab == Tab::Settings {
            self.settings_opened();
        }
    }

    /// Tab or Shift+Tab in the menu, L1/R1 on a gamepad: the next tab.
    fn next_tab(&mut self, back: bool) {
        let at = Tab::ALL.iter().position(|t| *t == self.tab).unwrap_or(0);
        let len = Tab::ALL.len();
        self.set_tab(
            Tab::ALL[if back {
                (at + len - 1) % len
            } else {
                (at + 1) % len
            }],
        );
    }

    /// A gamepad button pressed (`KeyCode` name) while the game view has
    /// the pad: the top bar and the emotes wheel take theirs first
    /// (`top_pad`, `wheel_pad`); Start opens and closes the menu; in it, the D-pad walks,
    /// A picks, B backs out and the bumpers switch tabs. Whether the menu
    /// took it (the game never sees what it took).
    pub(crate) fn gamepad(&mut self, code: &str) -> bool {
        if self.state.is_none() || self.own() {
            return false;
        }
        if !self.menu {
            if let Some(taken) = self.top_pad(code) {
                return taken;
            }
        }
        if self.wheel_open() {
            if let Some(taken) = self.wheel_pad(code) {
                return taken;
            }
        }
        if code == "ButtonStart" {
            if self.menu {
                self.menu = false;
            } else {
                self.open_menu();
            }
            return true;
        }
        if !self.menu {
            return false;
        }
        let key = match code {
            "DPadUp" => "up",
            "DPadDown" => "down",
            "DPadLeft" => "left",
            "DPadRight" => "right",
            "ButtonA" => "enter",
            "ButtonB" => "escape",
            "ButtonL1" => {
                self.next_tab(true);
                return true;
            }
            "ButtonR1" => {
                self.next_tab(false);
                return true;
            }
            _ => return true,
        };
        self.menu_key(key, false);
        true
    }

    /// A key while the menu is up.
    fn menu_key(&mut self, key: &str, shift: bool) {
        if self.confirm.is_none()
            && self.tab == Tab::Settings
            && (self.dropdown.is_some() || self.typing.is_some() || key != "escape")
            && self.settings_key(key, shift)
        {
            return;
        }
        match (self.confirm, key) {
            (Some(_), "escape") => self.confirm = None,
            (Some(confirm), "enter") => self.confirmed(confirm),
            (None, "escape") => self.menu = false,
            (None, "tab") => self.next_tab(shift),
            (None, "r") => self.ask(Confirm::Respawn),
            (None, "l") => self.ask(Confirm::Leave),
            (None, "enter") => match self.focus {
                Some(Focus::Footer(0)) => self.ask(Confirm::Leave),
                Some(Focus::Footer(1)) => self.ask(Confirm::Respawn),
                Some(Focus::Footer(_)) => self.menu = false,
                _ => {}
            },
            _ => {}
        }
    }

    /// A key while the game view has the keyboard: the menu and the chat
    /// bar take what they need before the game sees it. `true` when it
    /// was theirs. `slash` says the key is `KeyCode.Slash`, the key right
    /// of `.` on a US keyboard (`!` on AZERTY), whatever it types.
    pub(crate) fn key(&mut self, keystroke: &Keystroke, pressed: bool, slash: bool) -> bool {
        if self.state.is_none() {
            return false;
        }
        // The game's focused TextBox takes `/` and Escape itself.
        if self.draft.is_none() && !self.menu && self.state.as_ref().is_some_and(|s| s.typing) {
            return false;
        }
        let key = keystroke.key.as_str();
        if let Some(draft) = self.draft.as_mut() {
            if pressed {
                self.chat_seen = Some(Instant::now());
                match key {
                    "escape" => self.draft = None,
                    "enter" => {
                        let text = draft.trim().to_owned();
                        self.draft = None;
                        if !text.is_empty() {
                            self.actions.push(CoreAction::Say(text));
                        }
                    }
                    "backspace" => {
                        draft.pop();
                    }
                    // What a key types arrives as text (`paste`).
                    _ => {}
                }
            }
            return true;
        }
        if self.menu {
            if pressed {
                self.menu_key(key, keystroke.modifiers.shift);
            }
            return true;
        }
        if pressed && self.authority.key(keystroke) {
            return true;
        }
        if self.own() && matches!(key, "escape" | "tab") {
            return false;
        }
        if self.top.open && key == "escape" {
            if pressed {
                self.close_top_menu();
            }
            return true;
        }
        if let Some(taken) = self.wheel_key(keystroke, pressed) {
            return taken;
        }
        match key {
            "escape" => {
                if pressed {
                    self.open_menu();
                }
                true
            }
            // Roblox's chat hotkey is `KeyCode.Slash`, and the typed `/`
            // too wherever the layout has it: Shift+`:` on AZERTY, which
            // can come as `:` with `/` as the character typed.
            _ if pressed
                && (slash || key == "/" || keystroke.key_char.as_deref() == Some("/"))
                && self.typing_allowed() =>
            {
                self.focus_chat();
                true
            }
            "tab" => {
                if pressed {
                    self.list_hidden = !self.list_hidden;
                }
                true
            }
            _ => false,
        }
    }

    /// Text typed or pasted (Ctrl+V, Cmd+V) into the chat bar, on one
    /// line. Whether the bar took it.
    pub(crate) fn paste(&mut self, text: &str) -> bool {
        if self.menu && self.type_sensitivity(text) {
            return true;
        }
        let Some(draft) = self.draft.as_mut() else {
            return false;
        };
        draft.extend(text.chars().map(|c| if c.is_control() { ' ' } else { c }));
        self.chat_seen = Some(Instant::now());
        true
    }

    fn ask(&mut self, confirm: Confirm) {
        if confirm == Confirm::Respawn && !self.can_reset() {
            return;
        }
        self.confirm = Some(confirm);
    }

    fn confirmed(&mut self, confirm: Confirm) {
        self.confirm = None;
        self.menu = false;
        self.actions.push(match confirm {
            Confirm::Respawn => CoreAction::Reset,
            Confirm::Leave => CoreAction::Leave,
        });
    }

    fn can_reset(&self) -> bool {
        self.state.as_ref().is_some_and(|s| s.can_reset)
    }

    /// Whether the Escape menu is up (the game's `GuiService.MenuIsOpen`).
    pub(crate) fn menu_open(&self) -> bool {
        self.menu
    }

    /// Whether the chat bar is open, typing a message.
    pub(crate) fn chatting(&self) -> bool {
        self.draft.is_some()
    }

    /// Whether the menu or the chat bar holds the keyboard (the game's
    /// held keys are let go).
    pub(crate) fn has_keys(&self) -> bool {
        self.menu || self.draft.is_some()
    }

    /// A Performance Stats reading; kept four times a second.
    pub(crate) fn push_perf(&mut self, sample: PerfSample) {
        if self
            .perf_at
            .is_none_or(|at| at.elapsed() >= Duration::from_millis(250))
        {
            self.perf_at = Some(Instant::now());
            self.perf.push(sample);
        }
    }

    /// Lists the audio devices again, for Input and Output Device.
    fn list_devices(&self) {
        let slot = self.devices.clone();
        std::thread::spawn(move || {
            let devices = crate::audio::devices();
            if let Ok(mut slot) = slot.lock() {
                *slot = Some(devices);
            }
        });
    }

    /// Takes in a device list that came: the system's default first, as
    /// "Default (its name)".
    fn take_devices(&mut self) {
        let Some((outputs, out_default, inputs, in_default)) =
            self.devices.lock().ok().and_then(|mut d| d.take())
        else {
            return;
        };
        let list = |devices: Vec<crate::audio::DeviceInfo>, default: Option<String>| {
            let named = devices
                .iter()
                .find(|d| Some(&d.name) == default.as_ref())
                .map(|d| d.description.clone());
            let first = settings_page::Device {
                name: None,
                label: match named {
                    Some(name) => t!("coreset-default-device", name = name),
                    None => t!("coreset-default").to_owned(),
                },
            };
            std::iter::once(first)
                .chain(devices.into_iter().map(|d| settings_page::Device {
                    name: Some(d.name),
                    label: d.description,
                }))
                .collect()
        };
        self.page.outputs = list(outputs, out_default);
        self.page.inputs = list(inputs, in_default);
    }

    /// The sim's latest state; its notifications join the ones still up.
    pub(crate) fn update(&mut self, mut state: CoreGui) {
        let now = Instant::now();
        if state.loading_screen_removed || self.loading.as_ref().is_some_and(|l| l.done(now)) {
            self.loading = None;
        }
        self.toasts
            .retain(|(_, _, at)| now.duration_since(*at) < TOAST);
        for (title, text) in std::mem::take(&mut state.notifications) {
            self.toasts.push((title, text, now));
        }
        if !state.chat {
            self.chat_open = false;
        }
        if !state.chat_bar {
            self.draft = None;
        }
        for request in std::mem::take(&mut state.asked) {
            self.own_asked(request);
        }
        if state.own {
            self.menu = false;
        }
        self.load_icons(state.hotbar.as_deref().unwrap_or_default());
        self.page.dev_camera = state.dev_camera_mode;
        self.page.dev_movement = state.dev_movement_mode;
        self.page.mouse_lock_off = state.mouse_lock_off;
        self.page.locales.clone_from(&state.locales);
        self.take_devices();
        self.state = Some(state);
        self.update_wheel();
        self.load_wheel_pictures();
    }

    /// Whether an exported app's interface is over the game: Escape, Tab
    /// and the pad's Start are its own then, not this menu's.
    fn own(&self) -> bool {
        self.state.as_ref().is_some_and(|state| state.own)
    }

    fn own_asked(&mut self, request: rbx_sim::own::HostRequest) {
        use rbx_sim::own::HostRequest;
        match request {
            HostRequest::Leave => self.actions.push(CoreAction::Leave),
            HostRequest::Settings(user) => {
                let settings = crate::game_settings::get().with_user(&user);
                if crate::game_settings::set(settings.clone()) {
                    self.actions.push(CoreAction::Settings(settings));
                }
            }
            HostRequest::Save(kept) => crate::game_settings::keep(kept),
            // The editor's window isn't the game's to change, and Local Run
            // has its own way to add players and its own test purchases.
            HostRequest::Fullscreen(_)
            | HostRequest::Copy(_)
            | HostRequest::Paste
            | HostRequest::Open(_)
            | HostRequest::Together(_)
            | HostRequest::Selling(_) => {}
        }
    }

    /// Starts loading the hotbar's icons not asked for yet, and takes in the
    /// ones that came.
    fn load_icons(&mut self, slots: &[HotbarSlot]) {
        if let Ok(mut arrived) = self.arrived.lock() {
            self.icons.extend(arrived.drain(..));
        }
        for slot in slots {
            self.load_image(&slot.icon);
        }
    }

    /// Starts loading the image at `uri`, once.
    fn load_image(&mut self, uri: &str) {
        if uri.is_empty() || self.icons.contains_key(uri) {
            return;
        }
        self.icons.insert(uri.to_owned(), None);
        let (uri, arrived) = (uri.to_owned(), self.arrived.clone());
        std::thread::spawn(move || {
            let image = rbx_viewer::asset_bytes(&uri)
                .ok()
                .and_then(|bytes| image::load_from_memory(&bytes).ok())
                .and_then(|image| {
                    let image = image.to_rgba8();
                    let (w, h) = image.dimensions();
                    crate::render_image::to_render_image(image.into_raw(), w, h)
                });
            if let Ok(mut arrived) = arrived.lock() {
                arrived.push((uri, image));
            }
        });
    }

    pub(crate) fn clear(&mut self) {
        *self = CoreGuiView {
            page: std::mem::take(&mut self.page),
            icons: std::mem::take(&mut self.icons),
            arrived: self.arrived.clone(),
            // Set as Play (local) starts, before the run clears the rest.
            badges: std::mem::take(&mut self.badges),
            ..CoreGuiView::default()
        };
    }
}

/// Loads [`FONT`] once from the Roblox content on disk; whether it is there.
fn client_font(cx: &mut App) -> bool {
    static LOADED: OnceLock<bool> = OnceLock::new();
    *LOADED.get_or_init(|| {
        let Ok(cache) = rbx_assets::AssetCache::new(None) else {
            return false;
        };
        let faces: Vec<Cow<'static, [u8]>> = ["Regular", "Medium", "Bold"]
            .iter()
            .map(|face| format!("fonts/BuilderSans-{face}.otf"))
            .chain(["fonts/SourceSansPro-Regular.ttf".to_owned()])
            .filter_map(|path| cache.get_native(&path))
            .map(Cow::Owned)
            .collect();
        !faces.is_empty() && cx.text_system().add_fonts(faces).is_ok()
    })
}

/// A round dark top bar button.
fn bar_button(id: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(44.))
        .flex()
        .items_center()
        .justify_center()
        .bg(solid(BAR << 8 | 0xf2))
        .rounded_full()
        .cursor_pointer()
}

/// The health bar, top right, once the character is hurt (as the client
/// shows it): a dark-rimmed grey pill, its fill going green to red (the
/// client's yellow-green at 60% is measured; the ends are by eye).
fn health_colour(share: f32) -> Rgba {
    const STOPS: [(f32, [f32; 3]); 4] = [
        (0.0, [232., 48., 48.]),
        (0.3, [250., 170., 20.]),
        (0.6, [207., 232., 20.]),
        (1.0, [60., 220., 90.]),
    ];
    let i = STOPS
        .iter()
        .rposition(|(at, _)| *at <= share)
        .unwrap_or(0)
        .min(2);
    let ((a, from), (b, to)) = (STOPS[i], STOPS[i + 1]);
    let t = ((share - a) / (b - a)).clamp(0., 1.);
    let [r, g, bl] = std::array::from_fn(|k| (from[k] + (to[k] - from[k]) * t) as u32);
    rgb(r << 16 | g << 8 | bl)
}

fn health(share: f32) -> Div {
    div()
        .absolute()
        .top(px(24.))
        .right(px(16.))
        .w(px(125.))
        .h(px(20.))
        .rounded_full()
        .border(px(3.))
        .border_color(rgba(0x000000b3))
        .bg(rgba(0x646464cc))
        .overflow_hidden()
        .child(div().h_full().w(relative(share)).bg(health_colour(share)))
}

/// The red at the screen's edges while the character is dead.
fn vignette() -> Div {
    let edge = |angle: f32| {
        linear_gradient(
            angle,
            linear_color_stop(rgba(0xe0202e58), 0.),
            linear_color_stop(rgba(0xe0202e00), 1.),
        )
    };
    let side = |this: Div| this.absolute().bg(rgba(0));
    div()
        .absolute()
        .inset_0()
        .child(
            side(div())
                .top_0()
                .left_0()
                .bottom_0()
                .w(relative(0.45))
                .bg(edge(90.)),
        )
        .child(
            side(div())
                .top_0()
                .right_0()
                .bottom_0()
                .w(relative(0.45))
                .bg(edge(270.)),
        )
        .child(
            side(div())
                .top_0()
                .left_0()
                .right_0()
                .h(relative(0.4))
                .bg(edge(180.)),
        )
        .child(
            side(div())
                .bottom_0()
                .left_0()
                .right_0()
                .h(relative(0.4))
                .bg(edge(0.)),
        )
}

/// The People list, top right; with `leaderstats`, a column per stat.
/// Sizes are the real client's at 800x600 (M18 probe): 165 px plus 77 a
/// stat wide, stat columns 64 px apart ending 22 px in, 13 px headings and
/// 16 px names, the owner's mark in a 16 px slot before every name and the
/// verified badge 4 px after it. The heading row only shows with stats.
fn player_list(
    players: &[PlayerRow],
    stats: &[String],
    badges: &Badges,
    cx: &mut Context<WorkspaceView>,
) -> Div {
    const STAT: f32 = 64.;
    let row = || div().flex().items_center().pr(px(22.));
    let header = row()
        .h(px(18.))
        .pl(px(15.))
        .text_size(tpx(13.))
        .text_color(rgb(0xb8babf))
        .child(div().flex_1().child(t!("coregui-people")))
        .children(stats.iter().map(|name| {
            // Too long for its column: cut with an ellipsis, never wrapped.
            // Headings cut shorter than values (the real client's "Mid...").
            div()
                .w(px(STAT))
                .px(px(8.))
                .text_center()
                .truncate()
                .child(name.clone())
        }));
    // Under Performance Stats' strip while it shows, as the real client
    // moves it.
    let top = if crate::game_settings::get().performance_stats {
        62. + perf_stats::HEIGHT
    } else {
        62.
    };
    div()
        .absolute()
        .top(px(top))
        .right(px(5.))
        .w(px(165. + 77. * stats.len() as f32))
        .pt(px(6.))
        .pb(px(3.))
        .rounded(px(8.))
        .bg(solid(0x161619b8))
        .text_color(rgb(WHITE))
        .child(
            div()
                .id("core-list-close")
                .ml(px(4.))
                .size(px(14.))
                .cursor_pointer()
                .child(icon(Glyph::Close, 14.))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|view, _: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        view.core_gui.list_hidden = true;
                        cx.notify();
                    }),
                ),
        )
        // Without `leaderstats` the real client shows no heading row at all,
        // only the close button and the names (a 64 px tall list for one).
        .when(!stats.is_empty(), |list| list.child(header))
        .children(players.iter().map(|player| {
            row()
                .h(px(40.))
                .when(!stats.is_empty(), |row| row.mt(px(4.)))
                .pl(px(13.))
                .text_size(tpx(16.))
                .child(
                    div()
                        .w(px(27.))
                        .flex()
                        .items_center()
                        .gap_1()
                        .when_some(player.team, |this, [r, g, b]| {
                            this.child(
                                div()
                                    .size(px(8.))
                                    .rounded_full()
                                    .bg(rgb(u32::from(r) << 16 | u32::from(g) << 8 | u32::from(b))),
                            )
                        })
                        .when(badges.owners.contains(&player.user_id), |this| {
                            this.child(icon(Glyph::Owner, 16.))
                        }),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .child(div().truncate().child(player.display_name.clone()))
                        .when(badges.verified.contains(&player.user_id), |this| {
                            this.child(icon(Glyph::Verified, 14.))
                        }),
                )
                .children(player.stats.iter().map(|value| {
                    div()
                        .w(px(STAT))
                        .text_center()
                        .truncate()
                        .child(value.clone())
                }))
        }))
}

/// One chat line: the speaker's name in their colour, then the text.
fn chat_line(line: &ChatLine, faded: bool) -> Div {
    let text = plain(&line.text);
    let row = div()
        .flex()
        .flex_wrap()
        .text_size(tpx(15.))
        .line_height(px(18.))
        .text_color(rgb(WHITE))
        .when(faded, |this| this.opacity(0.9));
    if line.prefix.is_empty() {
        row.child(text)
    } else {
        let name = line.prefix.trim_end_matches(':').to_owned();
        row.child(div().text_color(name_colour(&name)).child(name))
            .child(format!(": {text}"))
    }
}

/// A key cap, as the menu's buttons show their shortcut.
fn key_cap(label: &'static str) -> Div {
    div()
        .h(px(22.))
        .min_w(px(22.))
        .px(px(4.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(3.))
        .border_1()
        .border_color(rgb(WHITE))
        .text_size(tpx(if label.len() > 1 { 9. } else { 12. }))
        .font_weight(FontWeight::BOLD)
        .child(label)
}

/// A wide menu button; `primary` is the client's outlined blue.
fn menu_button(id: &'static str, primary: bool) -> Stateful<Div> {
    div()
        .id(id)
        .h(px(48.))
        .flex()
        .items_center()
        .justify_center()
        .gap_3()
        .rounded(px(8.))
        .cursor_pointer()
        .text_size(tpx(17.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(WHITE))
        .when(primary, |this| this.bg(rgb(BLUE)))
        .when(!primary, |this| {
            this.bg(rgba(0x2a2c33e6))
                .hover(|this| this.bg(rgba(0x3a3d46e6)))
        })
}

/// A Humanoid's name over its head, its baseline on `at`, the health bar
/// under it: white text with a one-pixel dark edge, as the real client
/// draws it (16 px, edge (51, 58, 64)).
fn name_label(text: &str, health: Option<f32>, at: Point<Pixels>) -> Div {
    const ASCENT: f32 = 14.;
    let line = |colour: u32, dx: f32, dy: f32| {
        div()
            .absolute()
            .left(px(dx))
            .top(px(dy))
            .w_full()
            .text_center()
            .text_color(rgb(colour))
            .child(text.to_owned())
    };
    let mut label = div()
        .absolute()
        .left(at.x - px(150.))
        .top(at.y - px(ASCENT))
        .w(px(300.))
        .h(px(18.))
        .text_size(tpx(16.))
        .line_height(px(18.));
    if !text.is_empty() {
        for (dx, dy) in [(-1., 0.), (1., 0.), (0., -1.), (0., 1.)] {
            label = label.child(line(0x333a40, dx, dy));
        }
        label = label.child(line(0xffffff, 0., 0.));
    }
    label.when_some(health, |this, share| {
        this.child(
            div()
                .absolute()
                .top(px(ASCENT + 5.))
                .left(px(150. - 30.))
                .w(px(60.))
                .h(px(6.))
                .rounded(px(3.))
                .bg(rgba(0x000000a0))
                .child(
                    div()
                        .h_full()
                        .w(px(60. * share))
                        .rounded(px(3.))
                        .bg(health_colour(share)),
                ),
        )
    })
}

/// A speech bubble, its tail under it, centred on `at`'s x and standing
/// on it.
fn bubble(text: &str, at: Point<Pixels>) -> Div {
    div()
        .absolute()
        .left(at.x - px(150.))
        .top(at.y - px(80.))
        .w(px(300.))
        .h(px(80.))
        .flex()
        .flex_col()
        .justify_end()
        .items_center()
        .child(
            div()
                .max_w(px(300.))
                .px(px(14.))
                .py(px(7.))
                .rounded(px(14.))
                .bg(rgba(0xd4d5d6f5))
                .text_color(rgb(0x4a4c50))
                .text_size(tpx(17.))
                .text_center()
                .child(text.to_owned()),
        )
        .child(
            div()
                .size(px(9.))
                .mt(px(-5.))
                .bg(rgba(0xd4d5d6f5))
                .rounded(px(1.)),
        )
}

fn toast(title: &str, text: &str) -> Div {
    div()
        .w(px(260.))
        .px_3()
        .py_2()
        .rounded(px(8.))
        .bg(solid(0x191b1de6))
        .text_color(rgb(WHITE))
        .text_size(tpx(14.))
        .child(div().font_weight(FontWeight::BOLD).child(title.to_owned()))
        .when(!text.is_empty(), |this| {
            this.child(div().text_color(rgb(0xc4c6ca)).child(text.to_owned()))
        })
}

fn kicked(message: &str) -> Div {
    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(rgba(0x00000080))
        .child(
            div()
                .w(px(400.))
                .p_5()
                .flex()
                .flex_col()
                .gap_3()
                .rounded(px(8.))
                .bg(rgba(0x191b1df2))
                .text_color(rgb(WHITE))
                .text_size(tpx(15.))
                .child(
                    div()
                        .text_size(tpx(20.))
                        .font_weight(FontWeight::BOLD)
                        .child(t!("coregui-disconnected")),
                )
                .child(
                    div()
                        .text_color(rgb(0xc4c6ca))
                        .child(if message.is_empty() {
                            t!("coregui-kicked").to_owned()
                        } else {
                            t!("coregui-kicked-reason", message = message)
                        }),
                )
                .child(
                    div()
                        .text_color(rgb(0x8e9196))
                        .text_size(tpx(13.))
                        .child(t!("coregui-kicked-hint")),
                ),
        )
}

impl WorkspaceView {
    /// `point` on the view in logical pixels, or `None` behind the camera.
    fn project_world(&self, point: glam::Vec3, scale: f32) -> Option<Point<Pixels>> {
        let pose = self.view?;
        let viewport = self.viewport.get();
        let size = Vec2::new(viewport.size.0 as f32, viewport.size.1 as f32);
        if size.min_element() <= 0.0 {
            return None;
        }
        let clip = pose.view_projection(self.orthographic, size.x / size.y) * point.extend(1.0);
        if clip.w <= 0.0 {
            return None;
        }
        let ndc = Vec2::new(clip.x, clip.y) / clip.w;
        let pixel = Vec2::new((ndc.x + 1.0) * 0.5 * size.x, (1.0 - ndc.y) * 0.5 * size.y);
        (pixel.cmpge(Vec2::ZERO).all() && pixel.cmple(size).all())
            .then(|| Point::new(px(pixel.x / scale), px(pixel.y / scale)))
    }

    /// The top bar: the logo (the Escape menu), then the pill with the
    /// dropdown's button and the chat toggle.
    fn core_topbar(&self, chat: bool, cx: &mut Context<Self>) -> Div {
        let menu = || {
            cx.listener(|view: &mut Self, _: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                if view.core_gui.menu {
                    view.core_gui.menu = false;
                } else {
                    view.core_gui.open_menu();
                }
                cx.notify();
            })
        };
        div()
            .absolute()
            .top(px(BAR_TOP))
            .left(px(BAR_LEFT))
            .flex()
            .gap(px(BAR_GAP))
            .child(
                bar_button("core-logo")
                    .w(px(44.))
                    .child(icon(Glyph::Logo, 26.))
                    .on_mouse_down(MouseButton::Left, menu()),
            )
            .child(
                bar_button("core-pill")
                    .px(px(4.))
                    .child(
                        div()
                            .id("core-menu")
                            .size(px(44.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                div()
                                    .size(px(36.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded_full()
                                    // Lit while its dropdown is open, as the client's is.
                                    .when(self.core_gui.top.open, |lit| lit.bg(solid(0x353b45ff)))
                                    .when(self.core_gui.top_pad_on_button(), |ring| {
                                        ring.border_2().border_color(solid(WHITE << 8 | 0xff))
                                    })
                                    .child(icon(
                                        if self.core_gui.top.open {
                                            Glyph::Close
                                        } else {
                                            Glyph::Menu
                                        },
                                        24.,
                                    )),
                            )
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|view, _: &MouseDownEvent, _, cx| {
                                    cx.stop_propagation();
                                    view.core_gui.toggle_top_menu();
                                    cx.notify();
                                }),
                            ),
                    )
                    .when(chat, |this| {
                        let open = self.core_gui.chat_open;
                        this.child(
                            div()
                                .id("core-chat")
                                .size(px(44.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(icon(if open { Glyph::ChatOn } else { Glyph::Chat }, 24.))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|view, _: &MouseDownEvent, _, cx| {
                                        cx.stop_propagation();
                                        view.core_gui.toggle_chat();
                                        cx.notify();
                                    }),
                                ),
                        )
                    }),
            )
    }

    /// The chat window under the top bar: its channel tabs, the lines and
    /// the bar. Its background fades once nothing happened for a while,
    /// leaving the lines.
    fn core_chat(&self, typing: bool, cx: &mut Context<Self>) -> Div {
        let core = &self.core_gui;
        let focused = core.draft.is_some();
        let lit = focused || core.chat_seen.is_some_and(|at| at.elapsed() < CHAT_FADE);
        let lines = div()
            .flex_1()
            .min_h_0()
            .px(px(8.))
            .pt(px(8.))
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(
                div()
                    .flex()
                    .justify_between()
                    .child(chat_line(
                        &ChatLine {
                            prefix: String::new(),
                            text: t!("coregui-chat-welcome").into(),
                            channel: String::new(),
                            user_id: 0,
                        },
                        !lit,
                    ))
                    .when(lit, |this| {
                        this.child(div().text_color(rgb(WHITE)).child("\u{b7}\u{b7}\u{b7}"))
                    }),
            )
            .children(
                core.chat
                    .iter()
                    .rev()
                    .take(12)
                    .rev()
                    .map(|l| chat_line(l, !lit)),
            );
        let tabs = div()
            .h(px(40.))
            .flex()
            .rounded_t(px(8.))
            .bg(rgb(0x191b1d))
            .text_size(tpx(17.))
            .font_weight(FontWeight::SEMIBOLD)
            .children(
                [
                    t!("coregui-chat-here"),
                    t!("coregui-chat-global"),
                    t!("coregui-chat-friends"),
                ]
                .into_iter()
                .enumerate()
                .map(|(i, name)| {
                    div()
                        .flex_1()
                        .flex()
                        .items_center()
                        .justify_center()
                        .when(i > 0, |this| {
                            this.border_l_1().border_color(rgba(0xffffff26))
                        })
                        .when(i == 0, |this| {
                            this.text_color(rgb(0xffffff))
                                .border_b(px(3.))
                                .border_color(rgb(0xffffff))
                        })
                        .when(i > 0, |this| this.text_color(rgb(0xafafaf)))
                        .child(name)
                }),
            );
        let bar = div()
            .h(px(52.))
            .px(px(10.))
            .flex()
            .items_center()
            .gap(px(8.))
            .child(
                div()
                    .size(px(30.))
                    .rounded_full()
                    .bg(rgba(0x00000040))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon(Glyph::Smile, 24.)),
            )
            .child(
                div()
                    .id("core-chat-bar")
                    .flex_1()
                    .h(px(38.))
                    .px(px(20.))
                    .flex()
                    .items_center()
                    .rounded_full()
                    .bg(solid(0x0e1012b3))
                    .border_1()
                    .border_color(if focused {
                        rgba(0xffffff80)
                    } else {
                        rgba(0xffffff14)
                    })
                    .text_size(tpx(15.))
                    .cursor_text()
                    .child(match core.draft.as_deref() {
                        Some(text) => div()
                            .text_color(rgb(WHITE))
                            .child(format!("{text}\u{258f}")),
                        None => div()
                            .text_color(rgb(0x8e9196))
                            .child(t!("coregui-chat-placeholder")),
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|view, _: &MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            window.focus(&view.focus, cx);
                            view.core_gui.focus_chat();
                            cx.notify();
                        }),
                    ),
            );
        div()
            .absolute()
            .top(px(62.))
            .left(px(8.))
            .w(px(475.))
            .h(px(298.))
            .flex()
            .flex_col()
            .rounded(px(8.))
            // Faded to its lines, a click anywhere on it is still the
            // chat's: it lights up with the bar focused, as Roblox's does,
            // instead of going through to the game.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|view, _: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    window.focus(&view.focus, cx);
                    view.core_gui.focus_chat();
                    cx.notify();
                }),
            )
            .when(lit, |this| {
                this.bg(linear_gradient(
                    180.,
                    linear_color_stop(rgba(0x191b1dbf), 0.),
                    linear_color_stop(rgba(0x191b1d8c), 1.),
                ))
                .child(tabs)
            })
            .when(!lit, |this| this.pt(px(40.)))
            .child(lines)
            .when(lit && typing, |this| this.child(bar))
            .when(!lit || !typing, |this| this.pb(px(10.)))
    }

    /// The Escape menu: its tabs over the People page (or Settings'
    /// volume), Leave, Respawn and Resume along the bottom; or, once asked,
    /// the respawn or leave question in its place.
    fn core_menu(&self, cx: &mut Context<Self>) -> Div {
        let core = &self.core_gui;
        let can_reset = core.can_reset();
        // A view of a docked editor's usual height packs the menu tighter,
        // so the People page shows its players without scrolling.
        let height = self.viewport.get().size.1 as f32 / self.play_scale.max(0.01);
        let short = height < SHORT_MENU;
        let panel = div()
            .h_full()
            .w(px(840.))
            .max_w(relative(0.94))
            .rounded(px(10.))
            .bg(solid(MENU_PANEL))
            .text_color(rgb(WHITE))
            .flex()
            .flex_col();
        let backdrop = div()
            .absolute()
            .inset_0()
            .pt(px(if short { 64. } else { 72. }))
            .pb(px(if short { 12. } else { 52. }))
            .flex()
            .justify_center()
            .bg(rgba(MENU_BACKDROP))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _: &MouseDownEvent, _, cx| cx.stop_propagation()),
            );
        if let Some(confirm) = core.confirm {
            let (question, yes, no, yes_id, no_id) = match confirm {
                Confirm::Respawn => (
                    t!("coregui-respawn-question"),
                    t!("coregui-respawn"),
                    t!("coregui-respawn-cancel"),
                    "core-confirm-respawn",
                    "core-cancel-respawn",
                ),
                Confirm::Leave => (
                    t!("coregui-leave-question"),
                    t!("coregui-leave"),
                    t!("coregui-leave-cancel"),
                    "core-confirm-leave",
                    "core-cancel-leave",
                ),
            };
            return backdrop.child(
                panel
                    .items_center()
                    .pt(px(158.))
                    .child(
                        div()
                            .text_size(tpx(24.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(question),
                    )
                    .child(
                        div()
                            .mt(px(52.))
                            .flex()
                            .gap(px(12.))
                            .child(
                                menu_button(yes_id, true)
                                    .w(px(212.))
                                    .h(px(52.))
                                    .font_weight(FontWeight::NORMAL)
                                    .child(yes)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |view, _: &MouseDownEvent, _, cx| {
                                            cx.stop_propagation();
                                            view.core_gui.confirmed(confirm);
                                            cx.notify();
                                        }),
                                    ),
                            )
                            .child(
                                menu_button(no_id, false)
                                    .w(px(202.))
                                    .h(px(52.))
                                    .font_weight(FontWeight::NORMAL)
                                    .bg(rgba(0))
                                    .border_1()
                                    .border_color(rgb(0xffffff))
                                    .child(no)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|view, _: &MouseDownEvent, _, cx| {
                                            cx.stop_propagation();
                                            view.core_gui.confirm = None;
                                            cx.notify();
                                        }),
                                    ),
                            ),
                    ),
            );
        }
        let tabs = div()
            .mx(px(20.))
            .h(px(if short { 48. } else { 60. }))
            .flex_none()
            .flex()
            .border_b_1()
            .border_color(rgb(0x42494d))
            .children(Tab::ALL.into_iter().map(|tab| {
                let on = tab == core.tab;
                div()
                    .id(("core-tab", tab as usize))
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(12.))
                    .text_size(tpx(16.))
                    .font_weight(FontWeight::MEDIUM)
                    .cursor_pointer()
                    .text_color(if on { rgb(0xffffff) } else { rgb(0x898d90) })
                    .when(on, |this| this.border_b(px(2.)).border_color(rgb(0xffffff)))
                    .child(icon(tab.glyph(), 20.).when(!on, |this| this.opacity(0.7)))
                    .child(tab.label())
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |view, _: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            view.core_gui.set_tab(tab);
                            cx.notify();
                        }),
                    )
            }));
        let scroller = |page: Div| {
            div()
                .id("core-menu-page")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(page.pb(px(14.)))
        };
        let page = match core.tab {
            Tab::People => scroller(self.menu_people(short)),
            Tab::Settings => self.menu_settings(cx),
            tab => scroller(
                div()
                    .px(px(32.))
                    .pt(px(24.))
                    .text_size(tpx(16.))
                    .text_color(rgb(0xc4c6ca))
                    .child(match tab {
                        Tab::Gallery => t!("coregui-gallery-empty"),
                        Tab::Report => t!("coregui-report-empty"),
                        _ => t!("coregui-help-controls"),
                    }),
            ),
        };
        let focused = |n: usize| core.focus == Some(Focus::Footer(n));
        let buttons = div()
            .px(px(20.))
            .pb(px(if short { 12. } else { 20. }))
            .flex_none()
            .flex()
            .gap(px(8.))
            .child(
                menu_button("core-leave", false)
                    .flex_1()
                    .when(focused(0), |this| {
                        this.border_2().border_color(rgb(0xffffff))
                    })
                    .child(key_cap("L"))
                    .child(t!("coregui-leave"))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|view, _: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            view.core_gui.ask(Confirm::Leave);
                            cx.notify();
                        }),
                    ),
            )
            .child(
                menu_button("core-reset", false)
                    .flex_1()
                    .when(focused(1), |this| {
                        this.border_2().border_color(rgb(0xffffff))
                    })
                    .when(!can_reset, |this| this.opacity(0.4).cursor_default())
                    .child(key_cap("R"))
                    .child(t!("coregui-respawn"))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|view, _: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            view.core_gui.ask(Confirm::Respawn);
                            cx.notify();
                        }),
                    ),
            )
            .child(
                menu_button("core-resume", true)
                    .flex_1()
                    .when(focused(2), |this| {
                        this.border_2().border_color(rgb(0xffffff))
                    })
                    .child(key_cap("ESC"))
                    .child(t!("coregui-resume"))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|view, _: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            view.core_gui.menu = false;
                            cx.notify();
                        }),
                    ),
            );
        let settings = core.tab == Tab::Settings;
        backdrop
            .child(
                panel
                    .relative()
                    .child(tabs)
                    // A short viewport scrolls the page rather than
                    // clipping the People rows off under the buttons.
                    .child(page)
                    .child(buttons)
                    .children(settings.then(|| self.settings_scrollbar()).flatten()),
            )
            .children(self.settings_dropdown(cx))
    }

    /// The menu's People page: Invite Friends, then everyone in the server.
    fn menu_people(&self, short: bool) -> Div {
        let players = self
            .core_gui
            .state
            .as_ref()
            .and_then(|s| s.players.clone())
            .unwrap_or_default();
        let toggle = |glyph, on: bool| {
            div()
                .size(px(40.))
                .rounded(px(6.))
                .flex()
                .items_center()
                .justify_center()
                .when(on, |this| this.bg(rgba(0xffffff1f)))
                .child(icon(glyph, 20.))
        };
        div()
            .px(px(32.))
            .pt(px(if short { 10. } else { 18. }))
            .flex()
            .flex_col()
            .gap(px(if short { 8. } else { 14. }))
            .child(
                div()
                    .h(px(if short { 40. } else { 48. }))
                    .px(px(20.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .rounded(px(6.))
                    .bg(rgba(0xffffff14))
                    .text_size(tpx(17.))
                    .child(icon(Glyph::Invite, 22.))
                    .child(t!("coregui-invite-friends")),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(tpx(22.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(t!("coregui-in-server")),
                    )
                    .child(
                        div()
                            .p(px(2.))
                            .flex()
                            .rounded(px(8.))
                            .bg(rgba(0xffffff0d))
                            .child(toggle(Glyph::Grid, false))
                            .child(toggle(Glyph::List, true)),
                    ),
            )
            .children(players.into_iter().map(|player| {
                let initial = player.display_name.chars().next().unwrap_or('?');
                div()
                    .h(px(60.))
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .rounded(px(6.))
                    .bg(rgba(0xffffff0d))
                    .child(
                        div()
                            .size(px(48.))
                            .rounded_full()
                            .bg(rgb(0x3a3d44))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(tpx(20.))
                            .font_weight(FontWeight::BOLD)
                            .child(initial.to_uppercase().to_string()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .child(div().text_size(tpx(18.)).child(player.display_name.clone()))
                            .child(
                                div()
                                    .text_size(tpx(14.))
                                    .text_color(rgb(0xc4c6ca))
                                    .child(format!("@{}", player.name)),
                            ),
                    )
                    .child(
                        div()
                            .size(px(40.))
                            .rounded(px(6.))
                            .bg(rgba(0xffffff1f))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon(Glyph::Zoom, 24.)),
                    )
            }))
    }

    /// The test purchase dialog: Buy or Cancel, never real Robux; the other
    /// prompts (avatar saves, group joins) Allow or Cancel, nothing saved.
    fn purchase_dialog(&self, title: &str, line: &str, cx: &mut Context<Self>) -> Div {
        // The shell builds the purchase title from this localrun key; the
        // other prompts carry other titles.
        let confirm = if title == crate::i18n::text("localrun-purchase-title") {
            t!("coregui-purchase-buy")
        } else {
            t!("coregui-purchase-allow")
        };
        let button = |id: &'static str, label: &'static str, bought: bool| {
            menu_button(id, bought)
                .flex_1()
                .h(px(44.))
                .font_weight(FontWeight::NORMAL)
                .child(label)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |view, _: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        view.core_gui.purchase = None;
                        view.core_gui.actions.push(CoreAction::Purchase(bought));
                        cx.notify();
                    }),
                )
        };
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x00000080))
            .child(
                div()
                    .w(px(400.))
                    .p_5()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .rounded(px(10.))
                    .bg(rgba(0x191b1df2))
                    .text_color(rgb(WHITE))
                    .text_size(tpx(15.))
                    .child(
                        div()
                            .text_size(tpx(20.))
                            .font_weight(FontWeight::BOLD)
                            .child(title.to_owned()),
                    )
                    .child(div().text_color(rgb(0xc4c6ca)).child(line.to_owned()))
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(button("core-purchase-cancel", t!("coregui-cancel"), false))
                            .child(button("core-purchase-buy", confirm, true)),
                    ),
            )
    }

    /// The backpack hotbar, bottom centre. A tool with a `TextureId` shows
    /// its image, the others their name; the held one's outline lies over
    /// the slot (and its number) without moving what is inside.
    fn core_hotbar(&self, hotbar: &[HotbarSlot], cx: &mut Context<Self>) -> Div {
        let slots = hotbar.iter().take(10).enumerate().map(|(i, slot)| {
            let key = NUMBER_KEYS[i];
            let icon = self.core_gui.icons.get(&slot.icon).cloned().flatten();
            div()
                .id(("core-hotbar", i))
                .size(px(60.))
                .relative()
                .flex()
                .items_center()
                .justify_center()
                .px(px(1.))
                .rounded(px(2.))
                .bg(solid(0x191b1f80))
                .text_color(rgb(0xffffff))
                .text_size(tpx(15.))
                .line_height(px(17.))
                .cursor_pointer()
                .child(match icon {
                    Some(image) => div().size_full().p(px(4.)).child(img(image).size_full()),
                    None => div()
                        .w_full()
                        .text_center()
                        .overflow_hidden()
                        .font_family(HOTBAR_FONT)
                        .text_size(tpx(12.))
                        .line_height(px(14.))
                        .child(slot.name.clone()),
                })
                .child(
                    div()
                        .absolute()
                        .top(px(1.))
                        .left(px(3.))
                        .text_size(tpx(15.))
                        .child(format!("{}", (i + 1) % 10)),
                )
                .when(slot.held, |this| {
                    this.child(
                        div()
                            .absolute()
                            .inset_0()
                            .rounded(px(2.))
                            .border(px(4.))
                            .border_color(rgb(HELD)),
                    )
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |view, _: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        if let Some(play) = view.play.as_mut() {
                            play.tap(key);
                        }
                    }),
                )
        });
        div()
            .absolute()
            .bottom(px(5.))
            .left_0()
            .right_0()
            .flex()
            .justify_center()
            .gap(px(5.))
            .children(slots)
    }

    /// The core GUI over the view, while Play (local) shows a client.
    pub(super) fn core_gui_element(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let core = &self.core_gui;
        if core.state.is_none()
            && core.kicked.is_none()
            && core.purchase.is_none()
            && core.loading.is_none()
        {
            return None;
        }
        let settings = crate::game_settings::get();
        set_preferences(&settings);
        let mut root = div().absolute().inset_0();
        if client_font(cx) {
            root = root.font_family(FONT);
        }
        if let Some(screen) = &core.loading {
            window.request_animation_frame();
            let (w, h) = self.viewport.get().size;
            let scale = window.scale_factor();
            let size = Size::new(px(w as f32 / scale), px(h as f32 / scale));
            let close = cx.listener(|view: &mut Self, _: &MouseDownEvent, _, cx| {
                cx.stop_propagation();
                view.core_gui.actions.push(CoreAction::Leave);
                cx.notify();
            });
            let screen = loading::loading_screen(screen, size, Instant::now(), close);
            return Some(root.child(screen).into_any_element());
        }
        if let Some(state) = &core.state {
            let dead = state.health.is_some_and(|(now, _)| now <= 0.0);
            if dead {
                root = root.child(vignette());
            }
            let scale = window.scale_factor();
            let names = crate::game_settings::get().player_names;
            for label in state.labels.iter().filter(|l| names || !l.player) {
                if let Some(at) = self.project_world(glam::Vec3::from(label.at), scale) {
                    root = root.child(name_label(&label.text, label.health, at));
                }
            }
            let now = Instant::now();
            for (user_id, head) in &state.heads {
                let Some((text, _)) = core
                    .bubbles
                    .get(user_id)
                    .filter(|(_, at)| now.duration_since(*at) < BUBBLE)
                else {
                    continue;
                };
                let top = glam::Vec3::from(*head) + glam::Vec3::Y * 1.6;
                if let Some(at) = self.project_world(top, scale) {
                    root = root.child(bubble(text, at));
                }
            }
            // The menu hides the hotbar, chat and the People list.
            if !core.menu {
                if let Some(hotbar) = state.hotbar.as_ref().filter(|h| !h.is_empty()) {
                    root = root.child(self.core_hotbar(hotbar, cx));
                }
                if state.chat && core.chat_open {
                    root = root.child(self.core_chat(state.chat_bar, cx));
                }
                if let Some(players) = state.players.as_ref().filter(|_| !core.list_hidden) {
                    root = root.child(player_list(players, &state.stats, &core.badges, cx));
                }
            }
            if let Some((now, max)) = state.health.filter(|(now, max)| now < max) {
                root = root.child(health(share(now, max)));
            }
            if settings.performance_stats {
                root = root.child(self.perf_strip(cx)).children(self.perf_detail());
            }
            root = root.children(self.authority_viz(scale));
        }
        if let Some(wheel) = core.emote_wheel(cx) {
            root = root.child(wheel);
        }
        root = root.children(core.emote_notice(window));
        if !core.toasts.is_empty() {
            root = root.child(
                div()
                    .absolute()
                    .bottom(px(90.))
                    .right(px(12.))
                    .flex()
                    .flex_col()
                    .gap_2()
                    .children(core.toasts.iter().map(|(t, x, _)| toast(t, x))),
            );
        }
        if let Some(state) = &core.state {
            if core.menu {
                root = root.child(self.core_menu(cx));
            }
            if state.topbar {
                root = root.child(self.core_topbar(state.chat, cx));
                root = root.children(core.topbar_menu(cx));
            }
        }
        if let Some((title, line)) = &core.purchase {
            root = root.child(self.purchase_dialog(title, line, cx));
        }
        if let Some(message) = &core.kicked {
            root = root.child(kicked(message));
        }
        Some(root.into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::Keystroke;
    use rbx_sim::gui::CoreGui;

    use super::{Confirm, CoreAction, CoreGuiView, MENU_BACKDROP, MENU_PANEL};

    fn press(view: &mut CoreGuiView, key: &str) -> bool {
        let keystroke = Keystroke {
            key: key.into(),
            key_char: (key.chars().count() == 1).then(|| key.into()),
            ..Keystroke::default()
        };
        view.key(&keystroke, true, false)
    }

    fn playing(state: CoreGui) -> CoreGuiView {
        let mut view = CoreGuiView::default();
        view.update(state);
        view
    }

    fn everything() -> CoreGui {
        CoreGui {
            chat: true,
            chat_bar: true,
            topbar: true,
            can_reset: true,
            ..CoreGui::default()
        }
    }

    #[test]
    fn slash_opens_the_chat_and_enter_says_it() {
        let mut view = playing(everything());
        assert!(!view.chat_open);
        assert!(press(&mut view, "/"));
        assert!(view.chat_open && view.has_keys());
        // A key's characters come as the platform's text, not from the key.
        press(&mut view, "q");
        assert!(view.paste("h\u{e9}"));
        press(&mut view, "enter");
        assert_eq!(view.take_actions(), [CoreAction::Say("h\u{e9}".into())]);
        assert!(view.chat_open && !view.has_keys());
    }

    #[test]
    fn a_chat_bar_turned_off_takes_no_typing() {
        let mut view = playing(CoreGui {
            chat_bar: false,
            ..everything()
        });
        assert!(!press(&mut view, "/"));
        assert!(!view.has_keys());
        view.toggle_chat();
        assert!(view.chat_open);
        view.update(CoreGui {
            chat: false,
            ..everything()
        });
        assert!(!view.chat_open);
    }

    #[test]
    fn respawn_asks_first() {
        let mut view = playing(everything());
        press(&mut view, "escape");
        assert!(view.menu_open());
        press(&mut view, "r");
        assert_eq!(view.confirm, Some(Confirm::Respawn));
        press(&mut view, "escape");
        assert!(view.menu_open() && view.confirm.is_none());
        press(&mut view, "r");
        press(&mut view, "enter");
        assert_eq!(view.take_actions(), [CoreAction::Reset]);
        assert!(!view.menu_open());
    }

    #[test]
    fn respawn_off_never_asks() {
        let mut view = playing(CoreGui {
            can_reset: false,
            ..everything()
        });
        press(&mut view, "escape");
        press(&mut view, "r");
        assert!(view.confirm.is_none());
        press(&mut view, "l");
        press(&mut view, "enter");
        assert_eq!(view.take_actions(), [CoreAction::Leave]);
    }

    #[test]
    fn the_chat_opened_from_its_button_starts_lit() {
        let mut view = playing(everything());
        view.chat_seen = None;
        view.toggle_chat();
        assert!(view.chat_open);
        assert!(view
            .chat_seen
            .is_some_and(|at| at.elapsed() < super::CHAT_FADE));
    }

    #[test]
    fn a_paste_lands_in_the_chat_bar_on_one_line() {
        let mut view = playing(everything());
        assert!(!view.paste("ignored"));
        view.focus_chat();
        assert!(view.paste("hello\nworld"));
        assert_eq!(view.draft.as_deref(), Some("hello world"));
    }

    #[test]
    fn a_slash_typed_with_shift_opens_the_chat() {
        let mut view = playing(everything());
        let colon = Keystroke {
            key: ":".into(),
            key_char: Some("/".into()),
            ..Keystroke::default()
        };
        assert!(view.key(&colon, true, false));
        assert!(view.draft.is_some());
    }

    /// AZERTY's `!` key sits where US `/` does: `KeyCode.Slash`, Roblox's
    /// chat hotkey, though it types no `/`.
    #[test]
    fn the_slash_key_opens_the_chat_whatever_it_types() {
        let mut view = playing(everything());
        let bang = Keystroke {
            key: "!".into(),
            key_char: Some("!".into()),
            ..Keystroke::default()
        };
        assert!(view.key(&bang, true, true));
        assert!(view.draft.is_some());
    }

    #[test]
    fn tab_toggles_the_people_list() {
        let mut view = playing(everything());
        assert!(press(&mut view, "tab"));
        assert!(view.list_hidden);
        press(&mut view, "tab");
        assert!(!view.list_hidden);
    }

    /// Studio 0.748's Escape menu dims the game's GUI rather than hiding
    /// it: a magenta Frame under the panel read 38,0,38 and the sky under
    /// the header strip went from 107 to 53.
    #[test]
    fn the_escape_menu_dims_the_game_gui_like_studio() {
        let left = |colour: u32| 1.0 - f32::from((colour & 0xff) as u8) / 255.0;
        let under_panel = 255.0 * left(MENU_BACKDROP) * left(MENU_PANEL);
        assert!((under_panel - 38.0).abs() <= 1.0, "{under_panel}");
        let under_backdrop = 107.0 * left(MENU_BACKDROP);
        assert!((under_backdrop - 53.0).abs() <= 1.0, "{under_backdrop}");
    }
}
