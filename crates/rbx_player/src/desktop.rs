//! The player's window on Linux, Windows and macOS: winit's events in, the
//! game's picture and sound out. Everything a phone host does differently is
//! in here; the game itself is [`crate::view`]'s.

#[cfg(target_os = "android")]
mod android;
#[cfg(any(test, target_os = "android"))]
mod android_keys;
mod browser;
mod clipboard;
#[cfg(any(test, target_os = "android"))]
pub(crate) mod edges;
mod fingers;
mod keys;
mod screen;
mod sound;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rbx_lua::server::Device;
use rbx_sim::own::{Own, Style, Together as Ask};
use rbx_sim::{Input, MouseBehavior, Phase};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition};
#[cfg(target_os = "android")]
use winit::event::StartCause;
use winit::event::{
    DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent,
};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, KeyCode, NamedKey, PhysicalKey};
use winit::window::{CursorGrabMode, Fullscreen, Icon, Window, WindowId};

use crate::bundle::Bundle;
use crate::game::{SellingSetup, Start};
use crate::stats::{self, Stats};
use crate::together::Together;
use crate::view::{Screen as Shape, View};
use clipboard::Clipboard;
use fingers::Fingers;
use keys::Held;
use screen::Screen;

const SIZE: (f64, f64) = (1280., 720.);
/// How often the game is asked for its next step. Drawing waits for one, so
/// a window nobody sees, which has no vsync to wait for, doesn't spin.
const POLL: Duration = Duration::from_millis(2);
/// Pixels a trackpad scrolls for what a wheel calls one notch.
const PIXELS_PER_NOTCH: f64 = 20.;

/// Plays `bundle` in a window until it is closed, doing `first` first (see
/// [`Start::first`]). Shuts the process off from the network and the
/// machine's Roblox files before that, for good.
pub fn play(bundle: Bundle, first: Option<Ask>) -> Result<(), String> {
    let events = EventLoop::new().map_err(|err| format!("could not open a window: {err}"))?;
    play_on(events, bundle, first)
}

/// [`play`] with the system's events coming from `events`.
pub(crate) fn play_on(
    events: EventLoop<()>,
    bundle: Bundle,
    first: Option<Ask>,
) -> Result<(), String> {
    if !crate::store::close_off(&bundle) {
        return Err("another game already ran in this process".into());
    }
    let title = bundle.meta.title.clone();
    let style = bundle.meta.style;
    let icon = icon(&bundle.meta.icon);
    let place = bundle.place().to_vec();
    let together = bundle.meta.together.clone();
    let selling = SellingSetup {
        shop: bundle.meta.shop.clone(),
        ads: bundle.meta.ads.clone(),
        kids: bundle.meta.kids,
        native: native(),
    };
    drop(bundle);
    let mut host = Host {
        saves: saves(&title),
        title,
        style,
        icon,
        together,
        selling,
        first,
        place: Some(place),
        open: None,
        error: None,
    };
    events
        .run_app(&mut host)
        .map_err(|err| format!("the window failed: {err}"))?;
    host.error.map_or(Ok(()), Err)
}

struct Host {
    title: String,
    style: Style,
    icon: Option<Icon>,
    saves: Option<PathBuf>,
    together: Together,
    selling: SellingSetup,
    first: Option<Ask>,
    /// The place, until the window it runs in is there.
    place: Option<Vec<u8>>,
    open: Option<Open>,
    /// Why the window closed by itself.
    error: Option<String>,
}

struct Open {
    window: Arc<Window>,
    screen: Screen,
    view: View,
    held: Held,
    fingers: Fingers,
    pads: crate::pads::Pads,
    #[cfg(target_os = "android")]
    phone: crate::android::Phone,
    /// The accent typed last, for the letter it goes on.
    #[cfg(target_os = "android")]
    accent: Option<char>,
    /// Where the cursor is, in points.
    cursor: [f32; 2],
    /// Whether the cursor is held in place for the game.
    locked: bool,
    clipboard: Clipboard,
    /// With [`stats::VARIABLE`] set.
    stats: Option<Stats>,
    _sound: sound::Output,
}

impl ApplicationHandler for Host {
    /// Comes ahead of all there is to tell, on Android also ahead of the
    /// input winit is about to read.
    #[cfg(target_os = "android")]
    fn new_events(&mut self, _: &ActiveEventLoop, _: StartCause) {
        if let Some(open) = self.open.as_mut() {
            open.take_input();
        }
    }

    fn resumed(&mut self, events: &ActiveEventLoop) {
        if let Some(open) = self.open.as_mut() {
            let back = open.screen.reopen(&open.window);
            open.view.pause(false);
            open.refit();
            if let Err(why) = back {
                self.fail(events, why);
            }
            return;
        }
        let Some(place) = self.place.take() else {
            return;
        };
        match self.start(events, place) {
            Ok(open) => self.open = Some(open),
            Err(why) => self.fail(events, why),
        }
    }

    fn suspended(&mut self, _: &ActiveEventLoop) {
        if let Some(open) = self.open.as_mut() {
            open.view.pause(true);
            open.screen.hide();
        }
    }

    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(open) = self.open.as_mut() else {
            return;
        };
        let done = match event {
            WindowEvent::CloseRequested => {
                events.exit();
                Ok(())
            }
            WindowEvent::RedrawRequested => open.draw(),
            event => {
                open.heard(event);
                Ok(())
            }
        };
        if let Err(why) = done {
            self.fail(events, why);
        }
    }

    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        let (Some(open), DeviceEvent::MouseMotion { delta }) = (self.open.as_mut(), event) else {
            return;
        };
        // Free, the cursor's own moves say it all; held, it has none.
        if open.locked {
            let scale = open.window.scale_factor();
            open.view.input(Input::Move {
                position: open.cursor,
                delta: [(delta.0 / scale) as f32, (delta.1 / scale) as f32],
            });
        }
    }

    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        let Some(open) = self.open.as_mut() else {
            return;
        };
        #[cfg(target_os = "android")]
        if open.phone.changed() {
            open.pads.system().there(open.phone.pads());
            open.refit();
        }
        for input in open.pads.take(open.window.has_focus()) {
            open.view.input(input);
        }
        let started = Instant::now();
        let stepped = match open.view.advance(open.screen.gpu()) {
            Ok(stepped) => stepped,
            Err(why) => return self.fail(events, why),
        };
        for line in open.view.take_output() {
            println!("{line}");
        }
        if let Some(why) = open.view.ended() {
            let why = why.to_owned();
            return self.fail(events, why);
        }
        if open.view.left() {
            return events.exit();
        }
        if let Some(text) = open.view.take_copied() {
            open.clipboard.write(text);
        }
        if open.view.take_pasting() {
            open.view.join(open.clipboard.read().unwrap_or_default());
        }
        if let Some(url) = open.view.take_opened() {
            browser::show(&url);
        }
        if let Some(on) = open.view.take_fullscreen() {
            open.fill_screen(on);
        }
        open.hold_mouse();
        if stepped {
            if open.view.tick() {
                open.window.request_redraw();
            }
            if let Some(stats) = open.stats.as_mut() {
                stats.stepped(started.elapsed());
            }
        }
        events.set_control_flow(ControlFlow::WaitUntil(Instant::now() + POLL));
    }

    fn exiting(&mut self, _: &ActiveEventLoop) {
        // The game ends before the process does, so what it saves on the way
        // out is saved.
        self.open = None;
    }
}

impl Host {
    fn start(&self, events: &ActiveEventLoop, place: Vec<u8>) -> Result<Open, String> {
        let attributes = Window::default_attributes()
            .with_title(&self.title)
            .with_window_icon(self.icon.clone())
            .with_inner_size(LogicalSize::new(SIZE.0, SIZE.1));
        let window = events
            .create_window(attributes)
            .map_err(|err| format!("could not open a window: {err}"))?;
        let window = Arc::new(window);
        #[cfg(target_os = "android")]
        crate::android::fill_screen();
        let screen = Screen::open(window.clone())?;
        let start = Start {
            saves: self.saves.clone(),
            device: device(),
            own: Own {
                title: self.title.clone(),
                style: self.style,
                version: env!("CARGO_PKG_VERSION").into(),
                platform: platform().into(),
                windowed: !cfg!(any(target_os = "android", target_os = "ios")),
                clipboard: clipboard::HERE,
                logins: self.together.login_names(),
                ..Own::default()
            },
            together: self.together.clone(),
            selling: self.selling.clone(),
            first: self.first.clone(),
            ..Start::default()
        };
        let view = View::start(place, start, shape(&window))?;
        Ok(Open {
            _sound: sound::Output::start(view.sound()),
            window,
            screen,
            view,
            held: Held::default(),
            fingers: Fingers::default(),
            pads: Default::default(),
            #[cfg(target_os = "android")]
            phone: Default::default(),
            #[cfg(target_os = "android")]
            accent: None,
            cursor: [0.; 2],
            locked: false,
            clipboard: Clipboard::default(),
            stats: Stats::asked(),
        })
    }

    fn fail(&mut self, events: &ActiveEventLoop, why: String) {
        self.error.get_or_insert(why);
        events.exit();
    }
}

impl Open {
    fn draw(&mut self) -> Result<(), String> {
        let started = Instant::now();
        let Some(picture) = self.view.draw()? else {
            return Ok(());
        };
        let drawn = Instant::now();
        self.screen.show(picture)?;
        if let Some(stats) = self.stats.as_mut() {
            stats.shown(&stats::Picture {
                started,
                drawn,
                card: self.view.gpu_time(),
                level: self.view.level(),
            });
        }
        Ok(())
    }

    fn refit(&mut self) {
        #[cfg_attr(not(target_os = "android"), allow(unused_mut))]
        let mut shape = shape(&self.window);
        #[cfg(target_os = "android")]
        {
            shape.insets = self.phone.edges().map(|side| side / shape.scale);
        }
        self.screen.resize(shape.width, shape.height);
        self.view.resize(shape);
    }

    fn heard(&mut self, event: WindowEvent) {
        match event {
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                self.refit();
            }
            WindowEvent::KeyboardInput {
                event,
                is_synthetic,
                ..
            } => {
                let down = event.state == ElementState::Pressed;
                // A phone's back button opens and shuts the menu.
                let back = event.logical_key == Key::Named(NamedKey::BrowserBack);
                let code = match event.physical_key {
                    _ if back => KeyCode::Escape,
                    PhysicalKey::Code(code) => code,
                    PhysicalKey::Unidentified(_) => return,
                };
                // Keys held before the window had the keyboard weren't
                // pressed for the game.
                if is_synthetic && down {
                    return;
                }
                if code == KeyCode::F11 && down && !event.repeat {
                    self.toggle_fullscreen();
                }
                let text = event.text.as_deref().filter(|_| down).unwrap_or_default();
                self.pressed(code, down, text);
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let button = match button {
                    MouseButton::Left => 1,
                    MouseButton::Right => 2,
                    MouseButton::Middle => 3,
                    _ => return,
                };
                let down = state == ElementState::Pressed;
                if let Some(input) = self.held.button(button, down) {
                    self.view.input(input);
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let notches = match delta {
                    MouseScrollDelta::LineDelta(_, lines) => lines,
                    MouseScrollDelta::PixelDelta(at) => (at.y / PIXELS_PER_NOTCH) as f32,
                };
                if notches != 0. {
                    self.view.input(Input::Wheel { notches });
                }
            }
            WindowEvent::CursorMoved { position, .. } if !self.locked => {
                let scale = self.window.scale_factor();
                let at = [(position.x / scale) as f32, (position.y / scale) as f32];
                let delta = [at[0] - self.cursor[0], at[1] - self.cursor[1]];
                self.cursor = at;
                self.view.input(Input::Move {
                    position: at,
                    delta,
                });
            }
            WindowEvent::Touch(touch) => {
                let phase = match touch.phase {
                    TouchPhase::Started => Phase::Began,
                    TouchPhase::Moved => Phase::Moved,
                    TouchPhase::Ended | TouchPhase::Cancelled => Phase::Ended,
                };
                let at = touch.location;
                self.touched(touch.id, [at.x, at.y], phase);
            }
            #[cfg(target_os = "android")]
            WindowEvent::Focused(true) => crate::android::fill_screen(),
            WindowEvent::Focused(false) => {
                for input in self.held.let_go() {
                    self.view.input(input);
                }
                self.free_mouse();
            }
            _ => {}
        }
    }

    fn pressed(&mut self, code: KeyCode, down: bool, text: &str) {
        for input in self.held.key(code, down, text) {
            self.view.input(input);
        }
    }

    /// The system's finger `id`, at a pixel of the window.
    fn touched(&mut self, id: u64, at: [f64; 2], phase: Phase) {
        let scale = self.window.scale_factor();
        if let Some(id) = self.fingers.id(id, phase) {
            self.view.input(Input::Touch {
                id,
                position: at.map(|at| (at / scale) as f32),
                phase,
            });
        }
    }

    fn toggle_fullscreen(&mut self) {
        let on = self.window.fullscreen().is_none();
        self.fill_screen(on);
        self.view.set_fullscreen(on);
    }

    fn fill_screen(&self, on: bool) {
        self.window
            .set_fullscreen(on.then_some(Fullscreen::Borderless(None)));
    }

    /// Gives the game the hold of the mouse it asks for.
    fn hold_mouse(&mut self) {
        let wanted = self.view.mouse() != MouseBehavior::Default && self.window.has_focus();
        if wanted == self.locked {
            return;
        }
        if !wanted {
            return self.free_mouse();
        }
        if self.view.mouse() == MouseBehavior::LockCenter {
            let size = self.window.inner_size();
            let center = PhysicalPosition::new(size.width / 2, size.height / 2);
            // Wayland refuses to move the cursor; locked in place is enough.
            let _ = self.window.set_cursor_position(center);
            let scale = self.window.scale_factor() as f32;
            self.cursor = [center.x as f32 / scale, center.y as f32 / scale];
        }
        // X11 has no real lock, only a cursor kept inside the window.
        let held = self
            .window
            .set_cursor_grab(CursorGrabMode::Locked)
            .or_else(|_| self.window.set_cursor_grab(CursorGrabMode::Confined));
        if held.is_ok() {
            self.window.set_cursor_visible(false);
            self.locked = true;
        }
    }

    fn free_mouse(&mut self) {
        let _ = self.window.set_cursor_grab(CursorGrabMode::None);
        self.window.set_cursor_visible(true);
        self.locked = false;
    }
}

/// The phone's store and ads, where this build has them.
fn native() -> Option<crate::native::Native> {
    #[cfg(target_os = "android")]
    return crate::android::native();
    #[cfg(target_os = "ios")]
    return crate::ios::native();
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    None
}

/// What games are told they run on.
fn platform() -> &'static str {
    match std::env::consts::OS {
        "windows" => "Windows",
        "macos" => "macOS",
        "android" => "Android",
        "ios" => "iOS",
        _ => "Linux",
    }
}

/// What there is to play with: fingers on a phone, a keyboard and a mouse
/// anywhere else.
fn device() -> Device {
    let phone = cfg!(any(target_os = "android", target_os = "ios"));
    Device {
        touch: phone,
        keyboard: !phone,
        mouse: !phone,
        gamepad: false,
    }
}

fn shape(window: &Window) -> Shape {
    let size = window.inner_size();
    Shape {
        width: size.width.max(1),
        height: size.height.max(1),
        scale: window.scale_factor() as f32,
        insets: [0.; 4],
        hz: window
            .current_monitor()
            .and_then(|monitor| monitor.refresh_rate_millihertz())
            .map_or(60., |rate| rate as f32 / 1000.),
    }
}

/// The window's icon; one that can't be read is no reason not to play.
fn icon(png: &[u8]) -> Option<Icon> {
    let (rgba, width, height) = crate::export::read_icon(png).ok()?;
    Icon::from_rgba(rgba, width, height).ok()
}

/// Where this game keeps its DataStores: the system's folder for programs'
/// data, under a name of its own.
fn saves(title: &str) -> Option<PathBuf> {
    Some(
        games_folder()?
            .join(crate::export::file_name(title))
            .join("saves.json"),
    )
}

/// Where the user's exported games keep what is theirs.
pub fn games_folder() -> Option<PathBuf> {
    let set = |name| std::env::var_os(name).filter(|value| !value.is_empty());
    let base = if cfg!(windows) {
        PathBuf::from(set("APPDATA")?)
    } else if cfg!(target_vendor = "apple") {
        PathBuf::from(set("HOME")?).join("Library/Application Support")
    } else {
        match set("XDG_DATA_HOME") {
            Some(dir) => PathBuf::from(dir),
            None => PathBuf::from(set("HOME")?).join(".local/share"),
        }
    };
    Some(base.join("rbxnative-games"))
}
