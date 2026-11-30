//! The X11 requests, Win32 calls and CoreGraphics calls the pointer lock is
//! made of, and the nothing it becomes everywhere else.
//!
//! On X11 the connection is the lock's own, never GPUI's: warping and hiding are
//! not part of what GPUI's event loop does, and a second client connection costs
//! one socket and no synchronisation with it.
//!
//! On Windows there is nothing to open. GPUI already calls `SetCapture` on
//! every button press, so moves keep arriving while the hidden pointer is off
//! the window between two warps; that is why no `ClipCursor` is taken either.

#[cfg(any(target_os = "linux", windows))]
use super::{At, WindowId};

#[cfg(target_os = "linux")]
use std::env;

#[cfg(target_os = "linux")]
use x11rb::connection::Connection as _;
#[cfg(target_os = "linux")]
use x11rb::protocol::xfixes;
#[cfg(target_os = "linux")]
use x11rb::protocol::xproto::ConnectionExt as _;
#[cfg(target_os = "linux")]
use x11rb::rust_connection::RustConnection;

#[cfg(target_os = "linux")]
pub(super) struct Server {
    connection: RustConnection,
    /// Whether XFixes answered. Without it the pointer is still pinned, only
    /// visibly: a cursor that does not move is far less wrong than a look that
    /// escapes the viewport.
    hides: bool,
}

#[cfg(target_os = "linux")]
impl Server {
    pub(super) fn open() -> Option<Self> {
        let session = env::var("XDG_SESSION_TYPE").ok();
        let wayland = env::var("WAYLAND_DISPLAY").ok();
        if !super::x11_session(session.as_deref(), wayland.as_deref()) {
            return None;
        }

        let (connection, _) = x11rb::connect(None).ok()?;
        // XFixes refuses every request until a version has been negotiated;
        // hiding the cursor arrived in 4.0.
        let hides = xfixes::query_version(&connection, 4, 0)
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            .is_some();

        Some(Server { connection, hides })
    }

    /// The pointer's position relative to `window`, in physical pixels.
    pub(super) fn pointer(&self, window: WindowId) -> Option<At> {
        let reply = self.connection.query_pointer(window).ok()?.reply().ok()?;
        Some((reply.win_x, reply.win_y))
    }

    /// Whether no mouse button is held any more, as the server sees it.
    pub(super) fn buttons_up(&self, window: WindowId) -> bool {
        use x11rb::protocol::xproto::KeyButMask;
        let held = KeyButMask::BUTTON1 | KeyButMask::BUTTON2 | KeyButMask::BUTTON3;
        self.connection
            .query_pointer(window)
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            .is_some_and(|reply| u16::from(reply.mask) & u16::from(held) == 0)
    }

    pub(super) fn warp(&self, window: WindowId, to: At) {
        // Failures are dropped throughout: a window already gone, or a server
        // that dislikes the request, must not take the camera down with it.
        let _ = self
            .connection
            .warp_pointer(x11rb::NONE, window, 0, 0, 0, 0, to.0, to.1);
        let _ = self.connection.flush();
    }

    pub(super) fn hide(&self, window: WindowId) {
        if self.hides {
            let _ = xfixes::hide_cursor(&self.connection, window);
            let _ = self.connection.flush();
        }
    }

    pub(super) fn show(&self, window: WindowId) {
        if self.hides {
            let _ = xfixes::show_cursor(&self.connection, window);
            let _ = self.connection.flush();
        }
    }
}

#[cfg(windows)]
pub(super) struct Server;

#[cfg(windows)]
impl Server {
    pub(super) fn open() -> Option<Self> {
        Some(Server)
    }

    /// The pointer's position relative to `window`'s client area, in physical
    /// pixels (GPUI makes the process per-monitor DPI aware).
    pub(super) fn pointer(&self, window: WindowId) -> Option<At> {
        use windows_sys::Win32::Foundation::POINT;
        use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
        use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;

        let mut at = POINT { x: 0, y: 0 };
        // SAFETY: both calls only write through the pointer they are handed,
        // and a stale `HWND` makes `ScreenToClient` fail rather than misbehave.
        let found =
            unsafe { GetCursorPos(&mut at) != 0 && ScreenToClient(hwnd(window), &mut at) != 0 };
        if !found {
            return None;
        }
        Some((i16::try_from(at.x).ok()?, i16::try_from(at.y).ok()?))
    }

    /// Whether no mouse button is physically held any more. A release that
    /// lands after something else took GPUI's capture (a window raised over
    /// this one mid-look) never reaches the view, and the look would stay on.
    pub(super) fn buttons_up(&self, _window: WindowId) -> bool {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
            GetAsyncKeyState, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON,
        };
        [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON]
            .into_iter()
            .all(|button| {
                // SAFETY: no pointers involved.
                let state = unsafe { GetAsyncKeyState(button.into()) };
                state as u16 & 0x8000 == 0
            })
    }

    pub(super) fn warp(&self, window: WindowId, to: At) {
        use windows_sys::Win32::Foundation::POINT;
        use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
        use windows_sys::Win32::UI::WindowsAndMessaging::SetCursorPos;

        let mut at = POINT {
            x: to.0.into(),
            y: to.1.into(),
        };
        // SAFETY: as in `pointer`. Failures are dropped, as on X11.
        unsafe {
            if ClientToScreen(hwnd(window), &mut at) != 0 {
                SetCursorPos(at.x, at.y);
            }
        }
    }

    // `ShowCursor` moves a per-thread counter rather than setting a state, so
    // the two below must stay paired, which `PointerLock` guarantees by only
    // showing on the release of a look it hid for. Both run on GPUI's main
    // thread, the one that owns the window.
    pub(super) fn hide(&self, _window: WindowId) {
        // SAFETY: no pointers involved.
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::ShowCursor(0) };
    }

    pub(super) fn show(&self, _window: WindowId) {
        // SAFETY: no pointers involved.
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::ShowCursor(1) };
    }
}

#[cfg(windows)]
fn hwnd(window: WindowId) -> windows_sys::Win32::Foundation::HWND {
    window as windows_sys::Win32::Foundation::HWND
}

/// macOS hides the cursor and freezes it in place itself
/// (`CGAssociateMouseAndMouseCursorPosition`), and reports the travel the
/// frozen cursor would have made. So there is no real warp: `pointer` is a
/// virtual position, moved by that travel, and `warp` just sets it, which is
/// all the tracker needs to see the same deltas it sees elsewhere.
#[cfg(target_os = "macos")]
pub(super) struct Server {
    at: std::cell::Cell<super::At>,
    /// Mouse events seen so far: GPUI repeats the last drag every 16 ms
    /// while a button is held, and only a new event carries new travel.
    seen: std::cell::Cell<u32>,
}

#[cfg(target_os = "macos")]
mod cg {
    /// `kCGEventSourceStateCombinedSessionState`.
    pub(super) const SESSION: i32 = 0;
    /// Mouse moved, left/right dragged, other dragged.
    pub(super) const MOTION: [u32; 4] = [5, 6, 7, 27];

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        pub(super) fn CGMainDisplayID() -> u32;
        pub(super) fn CGDisplayHideCursor(display: u32) -> i32;
        pub(super) fn CGDisplayShowCursor(display: u32) -> i32;
        pub(super) fn CGAssociateMouseAndMouseCursorPosition(connected: i32) -> i32;
        pub(super) fn CGGetLastMouseDelta(dx: *mut i32, dy: *mut i32);
        pub(super) fn CGEventSourceCounterForEventType(state: i32, kind: u32) -> u32;
    }
}

#[cfg(target_os = "macos")]
impl Server {
    pub(super) fn open() -> Option<Self> {
        Some(Server {
            at: std::cell::Cell::new((0, 0)),
            seen: std::cell::Cell::new(0),
        })
    }

    fn motion_events() -> u32 {
        cg::MOTION
            .iter()
            // SAFETY: a plain query with no pointers.
            .map(|&kind| unsafe { cg::CGEventSourceCounterForEventType(cg::SESSION, kind) })
            .fold(0, u32::wrapping_add)
    }

    pub(super) fn pointer(&self, _window: super::WindowId) -> Option<super::At> {
        let (x, y) = self.at.get();
        let events = Self::motion_events();
        if self.seen.replace(events) == events {
            return Some((x, y));
        }
        let (mut dx, mut dy) = (0, 0);
        // SAFETY: both pointers are to live locals.
        unsafe { cg::CGGetLastMouseDelta(&mut dx, &mut dy) };
        let step = |at: i16, by: i32| at.saturating_add(by.clamp(-1000, 1000) as i16);
        Some((step(x, dx), step(y, dy)))
    }

    pub(super) fn warp(&self, _window: super::WindowId, to: super::At) {
        self.at.set(to);
    }

    /// AppKit delivers every release to the window that saw the press.
    pub(super) fn buttons_up(&self, _window: super::WindowId) -> bool {
        false
    }

    pub(super) fn hide(&self, _window: super::WindowId) {
        self.seen.set(Self::motion_events());
        // SAFETY: plain calls on the main display, no pointers.
        unsafe {
            cg::CGDisplayHideCursor(cg::CGMainDisplayID());
            cg::CGAssociateMouseAndMouseCursorPosition(0);
        }
    }

    pub(super) fn show(&self, _window: super::WindowId) {
        // SAFETY: as in `hide`.
        unsafe {
            cg::CGAssociateMouseAndMouseCursorPosition(1);
            cg::CGDisplayShowCursor(cg::CGMainDisplayID());
        }
    }
}

/// Never constructed: no other backend gets a lock, so every call below is
/// unreachable by construction rather than by convention.
#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
pub(super) enum Server {}

#[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
impl Server {
    pub(super) fn open() -> Option<Self> {
        None
    }

    pub(super) fn pointer(&self, _window: super::WindowId) -> Option<super::At> {
        match *self {}
    }

    pub(super) fn warp(&self, _window: super::WindowId, _to: super::At) {
        match *self {}
    }

    pub(super) fn buttons_up(&self, _window: super::WindowId) -> bool {
        match *self {}
    }

    pub(super) fn hide(&self, _window: super::WindowId) {
        match *self {}
    }

    pub(super) fn show(&self, _window: super::WindowId) {
        match *self {}
    }
}
