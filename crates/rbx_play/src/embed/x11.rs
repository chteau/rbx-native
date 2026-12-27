//! The X11 back end: puts the Roblox client's window inside the editor's viewport, frameless:
//! find the client's top-level X11 window, drop its decorations, re-parent it
//! under a window the editor owns, and keep it sized to the viewport rect.
//!
//! X11 only. Sober must run under X11/XWayland for this; on a pure Wayland
//! client the window is never found and the caller leaves it standalone.
//! Flatpak gives the client its own PID namespace, so windows are found by
//! `WM_CLASS`, not `_NET_WM_PID`, among those created after Play started
//! ([`Before`]).

mod focus;
mod follow;
mod input;
mod keys;

pub use follow::FocusFollow;
pub use input::Input;
pub use keys::Key;

use super::{visible_parts, EmbedError, Rect};
use std::time::{Duration, Instant};

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    AtomEnum, ChangeWindowAttributesAux, ConfigureWindowAux, ConnectionExt, EventMask, InputFocus,
    MapState, PropMode,
};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

/// Lowercased `WM_CLASS` (instance or class) substrings that identify a
/// Roblox client window: Sober, Roséline's game window (`rosemary`; its own
/// launcher windows are `roseline`, never the game) and the official player
/// under Wine.
pub const CLIENT_CLASSES: &[&str] = &["sober", "rosemary", "robloxplayerbeta"];

/// Sober's own dialogs ("Gameplay Unavailable", …): never the game.
const SOBER_SERVICES: &str = "sober_services";

/// The title of the dialog Sober shows instead of the game when it cannot
/// join any (seen with a Roblox build it does not support yet).
const UNAVAILABLE_TITLE: &str = "Gameplay Unavailable";

fn x11<E: ToString>(e: E) -> EmbedError {
    EmbedError::X11(e.to_string())
}

fn class_parts(wm_class: &[u8]) -> Vec<String> {
    wm_class
        .to_ascii_lowercase()
        .split(|&b| b == 0)
        .map(|part| String::from_utf8_lossy(part).into_owned())
        .collect()
}

/// True when a window's `WM_CLASS` (the two NUL-separated strings, as raw
/// bytes) contains one of `CLIENT_CLASSES`, case-insensitively, and is not
/// one of Sober's dialogs.
pub fn is_client_class(wm_class: &[u8]) -> bool {
    let parts = class_parts(wm_class);
    !parts.iter().any(|p| p.contains(SOBER_SERVICES))
        && parts
            .iter()
            .any(|p| CLIENT_CLASSES.iter().any(|c| p.contains(c)))
}

/// Roséline's own window (its "Launching Roblox…" splash, and the dialogs
/// it shows inside it): `WM_CLASS` `roseline` / `roseline`. The game itself
/// is `rosemary`.
pub fn is_launcher_window(wm_class: &[u8]) -> bool {
    class_parts(wm_class)
        .iter()
        .filter(|part| !part.is_empty())
        .all(|part| part == "roseline")
        && !wm_class.is_empty()
}

/// True for Sober's "Gameplay Unavailable" dialog, by `WM_CLASS` and title.
pub fn is_unavailable_dialog(wm_class: &[u8], title: &str) -> bool {
    title == UNAVAILABLE_TITLE && class_parts(wm_class).iter().any(|p| p == SOBER_SERVICES)
}

/// `_MOTIF_WM_HINTS` value that removes all decorations:
/// flags = MWM_HINTS_DECORATIONS (2), functions 0, decorations 0, input mode 0, status 0.
pub fn motif_no_decorations() -> [u32; 5] {
    [2, 0, 0, 0, 0]
}

fn connect() -> Result<(RustConnection, u32), EmbedError> {
    let (conn, screen) = x11rb::connect(None).map_err(|e| EmbedError::NoDisplay(e.to_string()))?;
    let root = conn.setup().roots[screen].root;
    Ok((conn, root))
}

fn is_viewable(conn: &RustConnection, window: u32) -> bool {
    conn.get_window_attributes(window)
        .ok()
        .and_then(|c| c.reply().ok())
        .is_some_and(|a| a.map_state == MapState::VIEWABLE)
}

fn property(conn: &RustConnection, window: u32, name: impl Into<u32>) -> Vec<u8> {
    conn.get_property(false, window, name, AtomEnum::ANY, 0, 256)
        .ok()
        .and_then(|c| c.reply().ok())
        .map(|p| p.value)
        .unwrap_or_default()
}

fn is_viewable_client(conn: &RustConnection, window: u32) -> bool {
    is_viewable(conn, window) && is_client_class(&property(conn, window, AtomEnum::WM_CLASS))
}

/// `net_wm_name` is the interned `_NET_WM_NAME`; `WM_NAME` stands in when
/// it is unset.
fn is_viewable_unavailable_dialog(conn: &RustConnection, window: u32, net_wm_name: u32) -> bool {
    if !is_viewable(conn, window) {
        return false;
    }
    let class = property(conn, window, AtomEnum::WM_CLASS);
    let mut title = property(conn, window, net_wm_name);
    if title.is_empty() {
        title = property(conn, window, AtomEnum::WM_NAME);
    }
    is_unavailable_dialog(&class, &String::from_utf8_lossy(&title))
}

fn children(conn: &RustConnection, window: u32) -> Vec<u32> {
    conn.query_tree(window)
        .ok()
        .and_then(|c| c.reply().ok())
        .map(|t| t.children)
        .unwrap_or_default()
}

/// Windows `matches` accepts among the root's children and their children,
/// since reparenting WMs wrap each client in a frame.
fn scan(conn: &RustConnection, root: u32, matches: impl Fn(u32) -> bool) -> Vec<u32> {
    let mut found = Vec::new();
    for top in children(conn, root) {
        if matches(top) {
            found.push(top);
        }
        for child in children(conn, top) {
            if matches(child) {
                found.push(child);
            }
        }
    }
    found
}

/// Withdraws a top-level window the way ICCCM 4.1.4 asks a client to: unmap
/// it, send the root a synthetic `UnmapNotify`, and wait (up to 2 s) until
/// the window manager has let go of it, i.e. removed `WM_STATE` or set it to
/// Withdrawn. Reparenting before that races the window manager, which
/// reparents a window it unmanages back to the root and manages it again
/// when it is mapped (seen with GNOME Shell). Without a window manager
/// `WM_STATE` never exists and this returns at once.
fn withdraw(conn: &RustConnection, root: u32, window: u32) -> Result<(), EmbedError> {
    use x11rb::protocol::xproto::{EventMask, UnmapNotifyEvent, UNMAP_NOTIFY_EVENT};

    conn.unmap_window(window).map_err(x11)?;
    let event = UnmapNotifyEvent {
        response_type: UNMAP_NOTIFY_EVENT,
        sequence: 0,
        event: root,
        window,
        from_configure: false,
    };
    conn.send_event(
        false,
        root,
        EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
        event,
    )
    .map_err(x11)?;
    conn.flush().map_err(x11)?;
    let wm_state = conn
        .intern_atom(false, b"WM_STATE")
        .map_err(x11)?
        .reply()
        .map_err(x11)?
        .atom;
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let state = conn
            .get_property(false, window, wm_state, wm_state, 0, 1)
            .map_err(x11)?
            .reply()
            .map_err(x11)?;
        let withdrawn = state
            .value32()
            .and_then(|mut v| v.next())
            .is_none_or(|s| s == 0);
        if withdrawn || Instant::now() >= deadline {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Sets `WM_STATE` to Normal on the embedded window. The window manager left
/// it at Withdrawn (`withdraw`), and none manages the window any more to
/// change it. Sober takes Withdrawn as hidden and ignores mouse and keyboard
/// input, though it still gets the events (measured under dwm 6.8: input
/// stops and returns as the property is switched).
fn mark_normal(conn: &RustConnection, window: u32) -> Result<(), EmbedError> {
    const NORMAL_STATE: u32 = 1;
    let wm_state = conn
        .intern_atom(false, b"WM_STATE")
        .map_err(x11)?
        .reply()
        .map_err(x11)?
        .atom;
    conn.change_property32(
        PropMode::REPLACE,
        window,
        wm_state,
        wm_state,
        &[NORMAL_STATE, x11rb::NONE],
    )
    .map_err(x11)?;
    Ok(())
}

/// Gives the client the keyboard however the desktop is arranged: the X
/// focus, which XTest's keys go to, and an `EnterNotify`. Sober drops key
/// presses (not releases) while it believes the pointer is elsewhere, as it
/// is whenever another window covers the editor or is active; a synthetic
/// crossing is enough for it (measured), so the pointer is never moved.
/// Placed where the pointer is when that is over the window, else in its
/// middle.
fn claim_keyboard(conn: &RustConnection, root: u32, window: u32) -> Result<(), EmbedError> {
    use x11rb::protocol::xproto::{EnterNotifyEvent, NotifyDetail, NotifyMode, ENTER_NOTIFY_EVENT};

    conn.set_input_focus(InputFocus::PARENT, window, x11rb::CURRENT_TIME)
        .map_err(x11)?;
    let size = conn
        .get_geometry(window)
        .map_err(x11)?
        .reply()
        .map_err(x11)?;
    let pointer = conn
        .query_pointer(window)
        .map_err(x11)?
        .reply()
        .map_err(x11)?;
    let within = |at: i16, extent: u16| {
        if (0..i32::from(extent)).contains(&i32::from(at)) {
            at
        } else {
            i16::try_from(extent / 2).unwrap_or(0)
        }
    };
    let enter = EnterNotifyEvent {
        response_type: ENTER_NOTIFY_EVENT,
        detail: NotifyDetail::NONLINEAR,
        sequence: 0,
        time: x11rb::CURRENT_TIME,
        root,
        event: window,
        child: x11rb::NONE,
        root_x: pointer.root_x,
        root_y: pointer.root_y,
        event_x: within(pointer.win_x, size.width),
        event_y: within(pointer.win_y, size.height),
        state: 0u16.into(),
        mode: NotifyMode::NORMAL,
        // `same-screen` and `focus`.
        same_screen_focus: 3,
    };
    conn.send_event(false, window, EventMask::ENTER_WINDOW, enter)
        .map_err(x11)?;
    Ok(())
}

fn parent_of(conn: &RustConnection, window: u32) -> Option<u32> {
    conn.query_tree(window)
        .ok()
        .and_then(|c| c.reply().ok())
        .map(|t| t.parent)
}

/// The screen as it was before the client started, so only a window
/// created since counts as the new client's. Window ids cannot tell: the X
/// server hands a closed client's ids to the next one (every Sober run here
/// got the same window id), so a Sober window still on screen when Play
/// started, one closing down or left over, used to put the new client's id
/// on the ignore list and the 90 s wait ran out with the game open.
/// Default: no watch, any client window counts.
#[derive(Default)]
pub struct Before {
    watch: Option<(RustConnection, u32)>,
}

impl Before {
    /// Every window created as a top-level since the watch began and not
    /// destroyed since, added to `fresh`.
    fn note_created(&self, fresh: &mut std::collections::HashSet<u32>) {
        let Some((conn, root)) = &self.watch else {
            return;
        };
        while let Ok(Some(event)) = conn.poll_for_event() {
            match event {
                Event::CreateNotify(e) if e.parent == *root => {
                    fresh.insert(e.window);
                }
                Event::DestroyNotify(e) => {
                    fresh.remove(&e.window);
                }
                _ => {}
            }
        }
    }

    fn is_new(&self, window: u32, fresh: &std::collections::HashSet<u32>) -> bool {
        self.watch.is_none() || fresh.contains(&window)
    }
}

/// The new client's window, waited for as [`Embedded::attach`] says.
fn wait_for_client(
    conn: &RustConnection,
    root: u32,
    before: &Before,
    timeout: Duration,
    give_up: &dyn Fn() -> Option<EmbedError>,
) -> Result<u32, EmbedError> {
    let net_wm_name = conn
        .intern_atom(false, b"_NET_WM_NAME")
        .map_err(x11)?
        .reply()
        .map_err(x11)?
        .atom;
    let deadline = Instant::now() + timeout;
    let mut fresh = std::collections::HashSet::new();
    let mut hidden: Vec<u32> = Vec::new();
    let give_back = |hidden: &[u32], err: EmbedError| {
        for &w in hidden {
            let _ = conn.map_window(w);
        }
        let _ = conn.flush();
        Err(err)
    };
    loop {
        before.note_created(&mut fresh);
        let new = |w: u32| before.is_new(w, &fresh);
        if let Some(w) = scan(conn, root, |w| is_viewable_client(conn, w))
            .into_iter()
            .find(|&w| new(w))
        {
            return Ok(w);
        }
        for w in scan(conn, root, |w| {
            new(w)
                && is_viewable(conn, w)
                && is_launcher_window(&property(conn, w, AtomEnum::WM_CLASS))
        }) {
            if withdraw(conn, root, w).is_ok() {
                hidden.push(w);
            }
        }
        if let Some(err) = give_up() {
            return give_back(&hidden, err);
        }
        if !scan(conn, root, |w| {
            new(w) && is_viewable_unavailable_dialog(conn, w, net_wm_name)
        })
        .is_empty()
        {
            return give_back(
                &hidden,
                EmbedError::Unavailable(UNAVAILABLE_TITLE.to_owned()),
            );
        }
        if Instant::now() >= deadline {
            return give_back(&hidden, EmbedError::NotFound);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// A client window living inside the editor.
pub struct Embedded {
    conn: RustConnection,
    root: u32,
    window: u32,
}

impl Embedded {
    /// Opens its own X connection, polls the root window's children (and
    /// one level below, for reparenting WMs) every 100 ms until a viewable
    /// window with a client `WM_CLASS` created after `before` exists, or
    /// `timeout` passes, or `give_up` returns an error (checked every poll,
    /// e.g. for the client having exited). Sober's "Gameplay Unavailable"
    /// dialog showing up instead ends it with [`EmbedError::Unavailable`].
    /// Roséline's splash ([`is_launcher_window`]) is withdrawn as it shows,
    /// since the game takes its place in the editor, and mapped again if
    /// no game window comes, so a dialog Roséline put in it is still seen.
    /// Then: sets `_MOTIF_WM_HINTS` to
    /// `motif_no_decorations()`, withdraws it from the window manager
    /// (`withdraw`), reparents it under `parent`
    /// at `rect`, maps it, marks it shown (`mark_normal`), and waits
    /// until the X server has done all that.
    pub fn attach(
        parent: u32,
        rect: Rect,
        before: &Before,
        timeout: Duration,
        give_up: &dyn Fn() -> Option<EmbedError>,
    ) -> Result<Self, EmbedError> {
        let (conn, root) = connect()?;
        let window = wait_for_client(&conn, root, before, timeout, give_up)?;

        let motif = conn
            .intern_atom(false, b"_MOTIF_WM_HINTS")
            .map_err(x11)?
            .reply()
            .map_err(x11)?
            .atom;
        conn.change_property32(
            PropMode::REPLACE,
            window,
            motif,
            motif,
            &motif_no_decorations(),
        )
        .map_err(x11)?;
        withdraw(&conn, root, window)?;
        // A window manager that was still letting go can reparent the
        // window back to the root after ours; check, and try again.
        for _ in 0..5 {
            conn.reparent_window(window, parent, rect.x as i16, rect.y as i16)
                .map_err(x11)?;
            conn.flush().map_err(x11)?;
            std::thread::sleep(Duration::from_millis(50));
            if parent_of(&conn, window) == Some(parent) {
                break;
            }
            withdraw(&conn, root, window)?;
        }
        let this = Embedded { conn, root, window };
        this.set_rect(rect)?;
        this.conn.map_window(window).map_err(x11)?;
        mark_normal(&this.conn, window)?;
        // A round trip, not just a flush: whoever looks at the window next
        // may do so over another connection, which the server serves in any
        // order.
        this.conn.sync().map_err(x11)?;
        Ok(this)
    }

    /// Waits for the client's window like [`Embedded::attach`], with the same
    /// errors, and leaves it alone: for a playtest in its own window.
    pub fn wait_in_own_window(
        before: &Before,
        timeout: Duration,
        give_up: &dyn Fn() -> Option<EmbedError>,
    ) -> Result<(), EmbedError> {
        let (conn, root) = connect()?;
        wait_for_client(&conn, root, before, timeout, give_up).map(drop)
    }

    /// Starts watching for new top-level windows, before the client is
    /// started, so a Roblox window opened before Play is not the one
    /// grabbed ([`Before`]).
    pub fn existing_clients() -> Result<Before, EmbedError> {
        let (conn, root) = connect()?;
        conn.change_window_attributes(
            root,
            &ChangeWindowAttributesAux::new().event_mask(EventMask::SUBSTRUCTURE_NOTIFY),
        )
        .map_err(x11)?;
        conn.sync().map_err(x11)?;
        Ok(Before {
            watch: Some((conn, root)),
        })
    }

    /// The embedded window id.
    pub fn window(&self) -> u32 {
        self.window
    }

    /// Moves/resizes to follow the viewport.
    pub fn set_rect(&self, rect: Rect) -> Result<(), EmbedError> {
        let aux = ConfigureWindowAux::new()
            .x(rect.x)
            .y(rect.y)
            .width(rect.width)
            .height(rect.height);
        self.conn.configure_window(self.window, &aux).map_err(x11)?;
        self.conn.flush().map_err(x11)
    }

    /// Clips the window to its rect minus `holes` (rects in the window's own
    /// coordinates, i.e. relative to its top-left), with the X Shape
    /// extension's bounding region, so editor popups drawn under it show
    /// through. Empty `holes` restores the full window. Uses
    /// `visible_parts`; a hole covering everything leaves an empty shape.
    pub fn set_holes(&self, holes: &[Rect]) -> Result<(), EmbedError> {
        use x11rb::protocol::shape::{self, ConnectionExt as _};
        use x11rb::protocol::xproto::{ClipOrdering, Rectangle};

        if holes.is_empty() {
            self.conn
                .shape_mask(
                    shape::SO::SET,
                    shape::SK::BOUNDING,
                    self.window,
                    0,
                    0,
                    x11rb::NONE,
                )
                .map_err(x11)?;
        } else {
            let geometry = self
                .conn
                .get_geometry(self.window)
                .map_err(x11)?
                .reply()
                .map_err(x11)?;
            let full = Rect {
                x: 0,
                y: 0,
                width: u32::from(geometry.width),
                height: u32::from(geometry.height),
            };
            let rects: Vec<Rectangle> = visible_parts(full, holes)
                .into_iter()
                .map(|r| Rectangle {
                    x: r.x as i16,
                    y: r.y as i16,
                    width: r.width as u16,
                    height: r.height as u16,
                })
                .collect();
            self.conn
                .shape_rectangles(
                    shape::SO::SET,
                    shape::SK::BOUNDING,
                    ClipOrdering::UNSORTED,
                    self.window,
                    0,
                    0,
                    &rects,
                )
                .map_err(x11)?;
        }
        self.conn.flush().map_err(x11)
    }

    /// The window's whole contents as `(width, height, RGBA)`.
    pub fn capture(&self) -> Result<(u32, u32, Vec<u8>), EmbedError> {
        use x11rb::protocol::xproto::ImageFormat;

        let g = self
            .conn
            .get_geometry(self.window)
            .map_err(x11)?
            .reply()
            .map_err(x11)?;
        let (w, h) = (u32::from(g.width), u32::from(g.height));
        let image = self
            .conn
            .get_image(
                ImageFormat::Z_PIXMAP,
                self.window,
                0,
                0,
                g.width,
                g.height,
                !0,
            )
            .map_err(x11)?
            .reply()
            .map_err(x11)?;
        if image.depth != 24 && image.depth != 32 {
            return Err(EmbedError::X11(format!(
                "unsupported window depth {}",
                image.depth
            )));
        }
        if image.data.len() != (w as usize) * (h as usize) * 4 {
            return Err(EmbedError::X11("unexpected image size".into()));
        }
        Ok((w, h, super::bgrx_to_rgba(&image.data)))
    }

    /// Unmaps the window, so a client about to be killed does not flash on
    /// the desktop when `Drop` hands it back to the root.
    pub fn hide(&self) {
        let _ = self.conn.unmap_window(self.window);
        let _ = self.conn.flush();
    }

    /// Maps the window again after `hide`, at its last rect.
    pub fn show(&self) {
        let _ = self.conn.map_window(self.window);
        let _ = self.conn.flush();
    }

    /// Gives it keyboard focus (`SetInputFocus`, revert to parent).
    pub fn focus(&self) -> Result<(), EmbedError> {
        self.conn
            .set_input_focus(InputFocus::PARENT, self.window, x11rb::CURRENT_TIME)
            .map_err(x11)?;
        self.conn.flush().map_err(x11)
    }

    /// False once the window is destroyed (the client quit or crashed);
    /// checked with `GetWindowAttributes`, which errors for a dead window.
    pub fn alive(&self) -> bool {
        self.conn
            .get_window_attributes(self.window)
            .ok()
            .and_then(|c| c.reply().ok())
            .is_some()
    }
}

impl Drop for Embedded {
    /// Gives back the keycodes typing borrowed, and if still alive,
    /// reparents the window back to the root so it is not destroyed with
    /// the editor's parent window.
    fn drop(&mut self) {
        self.return_borrowed();
        if self.alive() {
            let _ = self.conn.reparent_window(self.window, self.root, 0, 0);
            let _ = self.conn.flush();
        }
    }
}
