//! The keyboard follows the pointer's presses between the editor and the
//! client embedded in it.

use std::time::{Duration, Instant};

use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    ChangeWindowAttributesAux, ConnectionExt as _, EventMask, FocusInEvent, InputFocus,
    NotifyDetail, NotifyMode, FOCUS_IN_EVENT, FOCUS_OUT_EVENT,
};
use x11rb::rust_connection::RustConnection;

use super::{connect, x11};
use crate::embed::{EmbedError, Rect};

/// Keyboard focus for an embedded client. A child window gets no focus
/// from the window manager, so this watches every pointer press (XInput2
/// raw events on the root, which every client may select) and moves X
/// focus itself: a press over the client gives it the keyboard, a press
/// anywhere else in the editor window takes it back. It also follows raw
/// motion, to tell whether the pointer is over the client
/// (`pointer_inside`): Sober reads the wheel wherever the pointer is.
/// A window manager that won't let the client keep the focus gets around it
/// ([`Keyboard`]).
/// Runs on its own thread and connection; dropping it stops the thread
/// within ~50 ms.
pub struct FocusFollow {
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// `POINTER_*`.
    pointer: std::sync::Arc<std::sync::atomic::AtomicU8>,
    /// See [`FocusFollow::keep_client_focus_in`].
    keep: std::sync::Arc<std::sync::Mutex<Option<Rect>>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

const POINTER_UNKNOWN: u8 = 0;
const POINTER_INSIDE: u8 = 1;
const POINTER_OUTSIDE: u8 = 2;

/// XI2's `XIAllMasterDevices`.
const ALL_MASTER_DEVICES: u16 = 1;

impl FocusFollow {
    /// Starts following for `client`, embedded in the editor's top-level
    /// `editor` window, and gives `client` the keyboard right away.
    pub fn start(editor: u32, client: u32) -> Result<Self, EmbedError> {
        use x11rb::protocol::xinput::{self, ConnectionExt as _};

        let (conn, root) = connect()?;
        conn.xinput_xi_query_version(2, 2)
            .map_err(x11)?
            .reply()
            .map_err(|e| EmbedError::X11(format!("XInput 2.2 is not available: {e}")))?;
        conn.xinput_xi_select_events(
            root,
            &[xinput::EventMask {
                deviceid: ALL_MASTER_DEVICES,
                mask: vec![xinput::XIEventMask::RAW_BUTTON_PRESS | xinput::XIEventMask::RAW_MOTION],
            }],
        )
        .map_err(x11)?;
        conn.change_window_attributes(
            client,
            &ChangeWindowAttributesAux::new().event_mask(EventMask::FOCUS_CHANGE),
        )
        .map_err(x11)?;
        conn.flush().map_err(x11)?;

        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stopping = stop.clone();
        let pointer = std::sync::Arc::new(std::sync::atomic::AtomicU8::new(POINTER_UNKNOWN));
        let pointing = pointer.clone();
        let keep = std::sync::Arc::new(std::sync::Mutex::new(None));
        let keeping = keep.clone();
        let thread = std::thread::Builder::new()
            .name("embed-focus".into())
            .spawn(move || {
                use std::sync::atomic::Ordering;
                let mut moved = true;
                let mut keyboard = Keyboard::new(&conn, root, editor, client);
                let _ = keyboard.give_client(START_TRIES);
                while !stopping.load(Ordering::Relaxed) {
                    let mut pressed = false;
                    while let Ok(Some(event)) = conn.poll_for_event() {
                        match event {
                            x11rb::protocol::Event::XinputRawButtonPress(_) => pressed = true,
                            x11rb::protocol::Event::XinputRawMotion(_) => moved = true,
                            x11rb::protocol::Event::FocusOut(e)
                                if !matches!(
                                    e.detail,
                                    NotifyDetail::POINTER | NotifyDetail::INFERIOR
                                ) =>
                            {
                                keyboard.client_lost_it();
                            }
                            _ => {}
                        }
                    }
                    if moved || pressed {
                        moved = false;
                        if let Ok(path) = pointer_path(&conn, root) {
                            let inside = path.contains(&client);
                            keyboard.pointer_inside = inside;
                            pointing.store(
                                if inside {
                                    POINTER_INSIDE
                                } else {
                                    POINTER_OUTSIDE
                                },
                                Ordering::Relaxed,
                            );
                        }
                    }
                    if pressed {
                        // After the window manager's own click-to-focus, so
                        // ours is the focus change that sticks.
                        std::thread::sleep(Duration::from_millis(30));
                        let kept = *keeping.lock().unwrap_or_else(|e| e.into_inner());
                        let _ = route_focus(&mut keyboard, kept);
                    }
                    let kept = *keeping.lock().unwrap_or_else(|e| e.into_inner());
                    let _ = keyboard.lend(kept);
                    std::thread::sleep(Duration::from_millis(20));
                }
            })
            .map_err(|e| EmbedError::X11(e.to_string()))?;
        Ok(FocusFollow {
            stop,
            pointer,
            keep,
            thread: Some(thread),
        })
    }

    /// A press inside `rect` (editor-window pixels) leaves the keyboard with
    /// the client, `None` for nowhere. For the keyboard cover drawn over
    /// the client: the macOS client under Roséline drops a TextBox's focus
    /// when its window loses the keyboard, so typing on the cover must not
    /// hand it to the editor.
    pub fn keep_client_focus_in(&self, rect: Option<Rect>) {
        *self.keep.lock().unwrap_or_else(|e| e.into_inner()) = rect;
    }

    /// Whether the pointer was over the client at its last move; `None`
    /// before the first reading.
    pub fn pointer_inside(&self) -> Option<bool> {
        match self.pointer.load(std::sync::atomic::Ordering::Relaxed) {
            POINTER_INSIDE => Some(true),
            POINTER_OUTSIDE => Some(false),
            _ => None,
        }
    }
}

/// The windows under the pointer, outermost first, below `root`.
fn pointer_path(conn: &RustConnection, root: u32) -> Result<Vec<u32>, EmbedError> {
    let mut window = root;
    let mut path = Vec::new();
    loop {
        let reply = conn
            .query_pointer(window)
            .map_err(x11)?
            .reply()
            .map_err(x11)?;
        if reply.child == x11rb::NONE {
            return Ok(path);
        }
        window = reply.child;
        path.push(window);
    }
}

/// Which window is under the pointer decides: the client (or anything
/// inside it) takes focus; elsewhere in the editor's top-level, the editor,
/// unless the press is inside `keep` (editor-window pixels).
fn route_focus(keyboard: &mut Keyboard, keep: Option<Rect>) -> Result<(), EmbedError> {
    let (conn, editor) = (keyboard.conn, keyboard.editor);
    let path = pointer_path(conn, keyboard.root)?;
    if path.contains(&keyboard.client) {
        keyboard.give_client(PRESS_TRIES)
    } else if path.contains(&editor) || path.iter().any(|&w| is_ancestor(conn, w, editor)) {
        if pointer_in(conn, editor, keep)? {
            return Ok(());
        }
        keyboard.give_editor()
    } else {
        Ok(())
    }
}

/// Whether the pointer is inside `rect` (`window`'s pixels).
fn pointer_in(conn: &RustConnection, window: u32, rect: Option<Rect>) -> Result<bool, EmbedError> {
    let Some(rect) = rect else {
        return Ok(false);
    };
    let at = conn
        .query_pointer(window)
        .map_err(x11)?
        .reply()
        .map_err(x11)?;
    let (x, y) = (i32::from(at.win_x), i32::from(at.win_y));
    Ok((rect.x..rect.x + rect.width as i32).contains(&x)
        && (rect.y..rect.y + rect.height as i32).contains(&y))
}

/// How long a window manager gets to take the focus back.
const SETTLE: Duration = Duration::from_millis(60);
/// Times the client is given the focus before the window manager is said to
/// refuse it. More at the start, where one may still be arranging what the
/// client's own window left behind.
const START_TRIES: u32 = 5;
const PRESS_TRIES: u32 = 3;
/// How often a lent focus checks that the editor still has the real one.
const LEND_CHECK: Duration = Duration::from_millis(100);

/// Who the keyboard goes to, and how.
///
/// The client normally gets the real X focus. dwm before 6.4 doesn't allow
/// it: it goes on listening to a window it no longer manages, and answers
/// the client's `FocusIn` by giving the focus back to the editor, every
/// time. The client then takes itself for a background window and ignores
/// keys and clicks alike.
///
/// Against such a window manager (`refused`) the editor keeps the real
/// focus and the client is only told it has it, by events sent to it alone
/// (SDL takes those as real ones, see `Embedded::lend_focus`).
/// That is enough: X delivers a key to the window under the pointer when
/// the focus is on one of its ancestors, so the client reads real key
/// events for as long as the pointer is over it.
struct Keyboard<'a> {
    conn: &'a RustConnection,
    root: u32,
    editor: u32,
    client: u32,
    pointer_inside: bool,
    /// The window manager takes the focus back from the client.
    refused: bool,
    /// The last press was on the client.
    wanted: bool,
    /// The client was told it has the focus.
    lent: bool,
    checked: Option<Instant>,
}

#[derive(PartialEq, Eq)]
enum Holder {
    Client,
    Editor,
    Other,
}

impl<'a> Keyboard<'a> {
    fn new(conn: &'a RustConnection, root: u32, editor: u32, client: u32) -> Self {
        Keyboard {
            conn,
            root,
            editor,
            client,
            pointer_inside: false,
            refused: false,
            wanted: false,
            lent: false,
            checked: None,
        }
    }

    fn holder(&self) -> Result<Holder, EmbedError> {
        let focus = self
            .conn
            .get_input_focus()
            .map_err(x11)?
            .reply()
            .map_err(x11)?
            .focus;
        Ok(if focus == self.client {
            Holder::Client
        } else if focus == self.editor
            || focus != self.root && is_ancestor(self.conn, focus, self.editor)
        {
            Holder::Editor
        } else {
            Holder::Other
        })
    }

    fn set(&self, window: u32) -> Result<(), EmbedError> {
        self.conn
            .set_input_focus(InputFocus::PARENT, window, x11rb::CURRENT_TIME)
            .map_err(x11)?;
        self.conn.flush().map_err(x11)
    }

    fn give_client(&mut self, tries: u32) -> Result<(), EmbedError> {
        self.wanted = true;
        if !self.refused {
            for _ in 0..tries {
                self.set(self.client)?;
                std::thread::sleep(SETTLE);
                // Anything but the editor is the user's own doing: another
                // window, picked meanwhile.
                if self.holder()? != Holder::Editor {
                    return Ok(());
                }
            }
            self.refused = true;
        }
        self.checked = None;
        self.set(self.editor)
    }

    /// A real `FocusOut` undoes what the client was told: typing into it or
    /// the MCP's input gave it the focus, and the window manager took it.
    fn client_lost_it(&mut self) {
        self.lent = false;
        self.checked = None;
    }

    fn give_editor(&mut self) -> Result<(), EmbedError> {
        self.wanted = false;
        self.tell(false)?;
        self.set(self.editor)
    }

    /// Keeps what the client believes in step with whether keys reach it:
    /// while they don't it is told so, or a key let go of elsewhere would
    /// stay down for it.
    fn lend(&mut self, keep: Option<Rect>) -> Result<(), EmbedError> {
        if !self.refused || self.checked.is_some_and(|at| at.elapsed() < LEND_CHECK) {
            return Ok(());
        }
        self.checked = Some(Instant::now());
        let reached = self.wanted
            && (self.pointer_inside || pointer_in(self.conn, self.editor, keep)?)
            && self.holder()? == Holder::Editor;
        self.tell(reached)
    }

    /// Sends the client a `FocusIn` or `FocusOut` of its own. With an empty
    /// event mask it goes to the client that made the window and nobody
    /// else, so the window manager doesn't see it.
    fn tell(&mut self, focused: bool) -> Result<(), EmbedError> {
        if self.lent == focused {
            return Ok(());
        }
        self.lent = focused;
        let event = FocusInEvent {
            response_type: if focused {
                FOCUS_IN_EVENT
            } else {
                FOCUS_OUT_EVENT
            },
            detail: NotifyDetail::NONLINEAR,
            sequence: 0,
            event: self.client,
            mode: NotifyMode::NORMAL,
        };
        self.conn
            .send_event(false, self.client, EventMask::NO_EVENT, event)
            .map_err(x11)?;
        self.conn.flush().map_err(x11)
    }
}

/// Whether `window` is `editor` or contains it (a WM frame around it).
fn is_ancestor(conn: &RustConnection, window: u32, editor: u32) -> bool {
    let mut current = editor;
    for _ in 0..8 {
        if current == window {
            return true;
        }
        match conn.query_tree(current).ok().and_then(|c| c.reply().ok()) {
            Some(tree) if tree.parent != tree.root && tree.parent != x11rb::NONE => {
                current = tree.parent;
            }
            Some(tree) => return tree.parent == window,
            None => return false,
        }
    }
    false
}

impl Drop for FocusFollow {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
