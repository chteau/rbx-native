#![cfg(target_os = "linux")]

use rbx_play::embed::{
    is_client_class, is_launcher_window, is_unavailable_dialog, motif_no_decorations,
    visible_parts, Embedded, Rect,
};

fn r(x: i32, y: i32, width: u32, height: u32) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

fn area(rects: &[Rect]) -> u64 {
    rects
        .iter()
        .map(|r| u64::from(r.width) * u64::from(r.height))
        .sum()
}

fn overlaps(a: Rect, b: Rect) -> bool {
    a.x < b.x + b.width as i32
        && b.x < a.x + a.width as i32
        && a.y < b.y + b.height as i32
        && b.y < a.y + a.height as i32
}

#[test]
fn no_holes_keeps_full() {
    assert_eq!(visible_parts(r(0, 0, 100, 50), &[]), vec![r(0, 0, 100, 50)]);
}

#[test]
fn hole_outside_keeps_full() {
    let full = r(0, 0, 100, 50);
    assert_eq!(visible_parts(full, &[r(200, 200, 10, 10)]), vec![full]);
}

#[test]
fn hole_covering_all_leaves_nothing() {
    assert!(visible_parts(r(0, 0, 100, 50), &[r(-10, -10, 200, 200)]).is_empty());
}

#[test]
fn centre_hole_makes_four_parts() {
    let hole = r(40, 20, 20, 10);
    let parts = visible_parts(r(0, 0, 100, 50), &[hole]);
    assert_eq!(parts.len(), 4);
    assert_eq!(area(&parts), 5000 - 200);
    assert!(parts.iter().all(|p| !overlaps(*p, hole)));
}

#[test]
fn overlapping_holes_total_area() {
    let parts = visible_parts(r(0, 0, 100, 100), &[r(10, 10, 30, 30), r(20, 20, 30, 30)]);
    assert_eq!(area(&parts), 10000 - (900 + 900 - 400));
    for (i, a) in parts.iter().enumerate() {
        for b in &parts[i + 1..] {
            assert!(!overlaps(*a, *b));
        }
    }
}

#[test]
fn sober_class_matches() {
    assert!(is_client_class(b"sober\0Sober\0"));
}

/// Roséline's game window (seen live, 2026-11-05); its own launcher and
/// settings windows are `roseline` and never the game.
#[test]
fn roseline_game_class_matches() {
    assert!(is_client_class(b"rosemary\0net.buwryy.Roseline\0"));
    assert!(!is_client_class(b"roseline\0roseline\0"));
}

#[test]
fn wine_player_class_matches() {
    assert!(is_client_class(b"Wine\0RobloxPlayerBeta.exe\0"));
}

/// Sober's own dialogs share its name but are never the game: embedding
/// its "Gameplay Unavailable" box made Play look like it was running.
#[test]
fn sober_services_dialog_is_not_a_client() {
    assert!(!is_client_class(b"sober_services\0sober_services\0"));
}

#[test]
fn unavailable_dialog_matches_by_class_and_title() {
    let class = b"sober_services\0sober_services\0";
    assert!(is_unavailable_dialog(class, "Gameplay Unavailable"));
    assert!(!is_unavailable_dialog(class, "sober_services"));
    assert!(!is_unavailable_dialog(
        b"sober\0Sober\0",
        "Gameplay Unavailable"
    ));
}

#[test]
fn other_class_does_not_match() {
    assert!(!is_client_class(b"firefox\0Firefox\0"));
}

#[test]
fn empty_class_does_not_match() {
    assert!(!is_client_class(b""));
}

#[test]
fn motif_hints_remove_decorations() {
    assert_eq!(motif_no_decorations(), [2, 0, 0, 0, 0]);
}

/// A mapped top-level window with Sober's `WM_CLASS`, on its own
/// connection (as the real client is), and that connection.
fn sober_window() -> (x11rb::rust_connection::RustConnection, u32) {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{
        AtomEnum, ConnectionExt, CreateWindowAux, PropMode, WindowClass,
    };
    use x11rb::wrapper::ConnectionExt as _;

    let (conn, screen) = x11rb::connect(None).unwrap();
    let root = conn.setup().roots[screen].root;
    let window = conn.generate_id().unwrap();
    conn.create_window(
        0,
        window,
        root,
        0,
        0,
        64,
        48,
        0,
        WindowClass::INPUT_OUTPUT,
        0,
        &CreateWindowAux::new(),
    )
    .unwrap();
    conn.change_property8(
        PropMode::REPLACE,
        window,
        AtomEnum::WM_CLASS,
        AtomEnum::STRING,
        b"sober\0org.vinegarhq.Sober\0",
    )
    .unwrap();
    conn.map_window(window).unwrap();
    conn.sync().unwrap();
    (conn, window)
}

/// A Sober window already on screen when Play starts is never taken for
/// the new client's, and the new one is found whatever its id.
#[test]
#[ignore = "needs a running X display ($DISPLAY) with no window manager"]
fn only_a_window_created_after_the_watch_is_attached() {
    let (_old_conn, old) = sober_window();
    let (_parent_conn, parent) = sober_window();
    let before = Embedded::existing_clients().unwrap();
    let missed = Embedded::attach(
        parent,
        r(0, 0, 32, 24),
        &before,
        std::time::Duration::from_millis(300),
        &|| None,
    );
    assert!(missed.is_err(), "a window from before Play was taken");
    let (_new_conn, new) = sober_window();
    let embedded = Embedded::attach(
        parent,
        r(0, 0, 32, 24),
        &before,
        std::time::Duration::from_secs(5),
        &|| None,
    )
    .unwrap();
    assert_eq!(embedded.window(), new);
    assert_ne!(embedded.window(), old);
}

/// Roséline's splash is hidden while Play waits; the game is never.
#[test]
fn only_roselines_own_window_is_its_launcher() {
    assert!(is_launcher_window(b"roseline\0roseline\0"));
    assert!(!is_launcher_window(b"rosemary\0net.buwryy.Roseline\0"));
    assert!(!is_launcher_window(b"sober\0Sober\0"));
    assert!(!is_launcher_window(b""));
}

/// Whether a client that reads its focus the way SDL does (`Pointer` and
/// `Inferior` details ignored) has it, and the keycodes it got as real
/// events, from `conn`'s queue.
fn read_input(conn: &x11rb::rust_connection::RustConnection, focused: &mut bool) -> Vec<u8> {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::NotifyDetail;
    use x11rb::protocol::Event;

    let counts = |detail| !matches!(detail, NotifyDetail::POINTER | NotifyDetail::INFERIOR);
    let mut keys = Vec::new();
    while let Some(event) = conn.poll_for_event().unwrap() {
        let sent = event.sent_event();
        match event {
            Event::FocusIn(e) if counts(e.detail) => *focused = true,
            Event::FocusOut(e) if counts(e.detail) => *focused = false,
            Event::KeyPress(e) if !sent => keys.push(e.detail),
            _ => {}
        }
    }
    keys
}

/// Clicks on the embedded client, presses a key, clicks on the editor next
/// to it, presses a key again. `(client focused, its keys)` after each key.
/// `takes_back`: with a window manager like dwm before 6.4, which gives the
/// focus back to the editor at each `FocusIn` of the client.
fn play_with(takes_back: bool) -> [(bool, Vec<u8>); 2] {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{
        ChangeWindowAttributesAux, ConfigureWindowAux, ConnectionExt, EventMask, InputFocus,
        BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT, KEY_PRESS_EVENT, KEY_RELEASE_EVENT,
        MOTION_NOTIFY_EVENT,
    };
    use x11rb::protocol::xtest::ConnectionExt as _;
    use x11rb::protocol::Event;
    use x11rb::wrapper::ConnectionExt as _;

    let (editor_conn, editor) = sober_window();
    editor_conn
        .configure_window(editor, &ConfigureWindowAux::new().width(400).height(300))
        .unwrap();
    editor_conn.sync().unwrap();
    let before = Embedded::existing_clients().unwrap();
    let (client_conn, client) = sober_window();
    let watch = |mask| ChangeWindowAttributesAux::new().event_mask(mask);
    client_conn
        .change_window_attributes(
            client,
            &watch(EventMask::KEY_PRESS | EventMask::BUTTON_PRESS | EventMask::FOCUS_CHANGE),
        )
        .unwrap();
    client_conn.sync().unwrap();

    let stop = AtomicBool::new(false);
    std::thread::scope(|scope| {
        if takes_back {
            let (wm, _) = x11rb::connect(None).unwrap();
            wm.change_window_attributes(client, &watch(EventMask::FOCUS_CHANGE))
                .unwrap();
            wm.sync().unwrap();
            let stop = &stop;
            // Ends by itself too, or a failed attach would hang the test.
            let deadline = std::time::Instant::now() + Duration::from_secs(30);
            scope.spawn(move || {
                while !stop.load(Ordering::Relaxed) && std::time::Instant::now() < deadline {
                    while let Some(event) = wm.poll_for_event().unwrap() {
                        if matches!(event, Event::FocusIn(_)) {
                            wm.set_input_focus(
                                InputFocus::POINTER_ROOT,
                                editor,
                                x11rb::CURRENT_TIME,
                            )
                            .unwrap();
                            wm.sync().unwrap();
                        }
                    }
                    std::thread::sleep(Duration::from_millis(1));
                }
            });
        }

        let embedded = Embedded::attach(
            editor,
            r(100, 100, 200, 100),
            &before,
            Duration::from_secs(5),
            &|| None,
        )
        .unwrap();
        assert_eq!(embedded.window(), client);
        let follow = rbx_play::embed::FocusFollow::start(editor, client).unwrap();

        let (hands, screen) = x11rb::connect(None).unwrap();
        let root = hands.setup().roots[screen].root;
        let send = |kind, detail, x, y| {
            hands
                .xtest_fake_input(kind, detail, x11rb::CURRENT_TIME, root, x, y, 0)
                .unwrap();
            hands.sync().unwrap();
        };
        // The keycode of W on an evdev keyboard.
        const W: u8 = 25;
        let mut focused = false;
        let results = [(150, 150), (20, 20)].map(|(x, y)| {
            send(MOTION_NOTIFY_EVENT, 0, x, y);
            send(BUTTON_PRESS_EVENT, 1, 0, 0);
            send(BUTTON_RELEASE_EVENT, 1, 0, 0);
            std::thread::sleep(Duration::from_millis(1000));
            read_input(&client_conn, &mut focused);
            send(KEY_PRESS_EVENT, W, 0, 0);
            send(KEY_RELEASE_EVENT, W, 0, 0);
            std::thread::sleep(Duration::from_millis(200));
            let keys = read_input(&client_conn, &mut focused);
            (focused, keys)
        });
        drop(follow);
        drop(embedded);
        stop.store(true, Ordering::Relaxed);
        results
    })
}

/// The game reads keys after a click on it, and stops after one beside it,
/// also under a window manager that never lets it keep the focus.
#[test]
#[ignore = "needs a running X display ($DISPLAY) with no window manager"]
fn a_clicked_client_gets_the_keyboard_whatever_the_window_manager_does() {
    for takes_back in [false, true] {
        assert_eq!(
            play_with(takes_back),
            [(true, vec![25]), (false, vec![])],
            "window manager takes the focus back: {takes_back}"
        );
    }
}

/// A window manager that marks a window it lets go of Withdrawn, as dwm
/// does, instead of deleting `WM_STATE`: the embedded client still ends up
/// Normal, or Sober takes itself for hidden and ignores all input.
#[test]
#[ignore = "needs a running X display ($DISPLAY) with no window manager"]
fn a_client_the_window_manager_marked_withdrawn_is_normal_once_embedded() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{
        ChangeWindowAttributesAux, ConnectionExt, EventMask, PropMode, Window,
    };
    use x11rb::protocol::Event;
    use x11rb::rust_connection::RustConnection;
    use x11rb::wrapper::ConnectionExt as _;

    const WITHDRAWN: u32 = 0;
    const NORMAL: u32 = 1;
    let set = |conn: &RustConnection, atom: u32, window: Window, state: u32| {
        conn.change_property32(PropMode::REPLACE, window, atom, atom, &[state, x11rb::NONE])
            .unwrap();
        conn.sync().unwrap();
    };

    let (_parent_conn, parent) = sober_window();
    let before = Embedded::existing_clients().unwrap();
    let (client_conn, client) = sober_window();
    let wm_state = client_conn
        .intern_atom(false, b"WM_STATE")
        .unwrap()
        .reply()
        .unwrap()
        .atom;
    set(&client_conn, wm_state, client, NORMAL);

    let (wm, screen) = x11rb::connect(None).unwrap();
    let root = wm.setup().roots[screen].root;
    wm.change_window_attributes(
        root,
        &ChangeWindowAttributesAux::new().event_mask(EventMask::SUBSTRUCTURE_NOTIFY),
    )
    .unwrap();
    wm.sync().unwrap();
    let (stop, let_go) = (AtomicBool::new(false), AtomicBool::new(false));
    std::thread::scope(|scope| {
        scope.spawn(|| {
            while !stop.load(Ordering::Relaxed) {
                match wm.poll_for_event().unwrap() {
                    // Once, as a window manager forgets a window it let go.
                    Some(Event::UnmapNotify(e)) if e.window == client => {
                        if !let_go.swap(true, Ordering::Relaxed) {
                            set(&wm, wm_state, client, WITHDRAWN);
                        }
                    }
                    Some(_) => {}
                    None => std::thread::sleep(Duration::from_millis(5)),
                }
            }
        });
        let embedded = Embedded::attach(
            parent,
            r(0, 0, 32, 24),
            &before,
            Duration::from_secs(5),
            &|| None,
        );
        stop.store(true, Ordering::Relaxed);
        assert_eq!(embedded.as_ref().unwrap().window(), client);
        let state: Vec<u32> = client_conn
            .get_property(false, client, wm_state, wm_state, 0, 2)
            .unwrap()
            .reply()
            .unwrap()
            .value32()
            .unwrap()
            .collect();
        assert!(let_go.load(Ordering::Relaxed), "it was never withdrawn");
        assert_eq!(state, [NORMAL, x11rb::NONE]);
    });
}
