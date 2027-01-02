//! Desktop shell of the editor: the wgpu viewer of `rbx_viewer` drawn inside a
//! GPUI Kit window, next to the Explorer of the place, mutable through the
//! Command Bar (see `command_bar`).
//!
//! One place per process; the command line it takes lives in [`cli`], and
//! `--help` prints it. `--select` and `--run` are the supported spelling of
//! the first two variables below, same behaviour, the flag winning when both
//! are given. The rest stay variables: they are aids for scripted
//! screenshots, not a surface worth committing to.
//!
//! `RBX_NATIVE_KEYRING=none` stops every OS keyring read and write, here and
//! in `rbxcloud`, and `RBX_NATIVE_KEYRING=file:<path>` keeps credentials in a
//! scratch JSON file instead, so a test run cannot reach the user's real
//! keyring (`RBX_NO_KEYRING=1` still means `none`).
//!
//! `RBX_STUDIO_SELECT=<target>[,<target>...]` pre-selects the first instance
//! that target names, an Explorer path (`Workspace.Model.Part`) or a bare
//! name, see `explorer::resolve`: at startup, then adds each
//! further comma-separated target to the selection exactly as a
//! `Shift`/`Ctrl`/`Cmd`-click would, a debugging aid for scripted
//! screenshots of the Properties panel and the viewport's multi-selection
//! outline/gizmo, since nothing else can click the tree or the viewport on
//! the editor's behalf; re-applied after `RBX_STUDIO_RUN` too, so a
//! screenshot can show what a script just created without a click.
//! `RBX_STUDIO_RUN=<source>` runs one Luau chunk against the place right
//! after the window opens, exactly as typing it into the Command Bar and
//! pressing Ctrl+Enter would, the same aid, for the Command Bar itself.
//! `RBX_STUDIO_TOOL=move[,local][,nosnap]` picks a transform tool (and its
//! world/local orientation, and whether the move/scale snap starts switched
//! on) at startup, the same aid for the transform toolbar and its viewport
//! draggers (see `shell::toolbar`). `RBX_STUDIO_DRAG=<dx>,<dy>,<dz>` moves the
//! selection by that offset through the same path a real gizmo or cursor drag
//! ends with, the same aid for a group drag; `RBX_STUDIO_RESIZE=<dx>,<dy>,<dz>`
//! grows the selected part by that much along its own axes through the path
//! a Scale drag ends with, the same aid for the Scale tool (see
//! `shell::drag::debug` for both). `RBX_STUDIO_SCROLL=<x>,<y>,<dx>,<dy>`
//! rolls the wheel once over viewport pixel `(x, y)` by that many notches
//! once the first frame is up, the same aid for scrolling a `ScrollingFrame`
//! drawn in the viewport (see `workspace_view::scroll`).
//! `RBX_STUDIO_SETTINGS=1` opens Studio Settings with the editor, on the
//! page `RBX_STUDIO_SETTINGS_PAGE=<first word of its name>` names, with
//! Viewport › Advanced open under `RBX_STUDIO_SETTINGS_ADVANCED=1` and the
//! page scrolled `RBX_STUDIO_SETTINGS_SCROLL=<px>` down, the same aid, for
//! the Settings window (see `shell::settings_window`).
//!
//! `RBX_STUDIO_TESTS=1|run` opens the Tests dock, and with `run` runs every
//! spec at once (see `shell::tests_dock`).
//!
//! `RBX_STUDIO_BYTECODE=1|<view>[,<target>]` opens the Bytecode dock, on the
//! view and native target named by their labels, `Assembly,ARM64` say (see
//! `shell::bytecode_dock`).
//!
//! `RBX_STUDIO_OPEN_SCRIPT=<name>[,<name>...]` opens each named
//! `Script`/`LocalScript`/`ModuleScript` in the Script Editor panel exactly as
//! double-clicking its Explorer row would, the same aid, for the script
//! editor and its Luau highlighting (see `shell::scripts`).
//! `RBX_STUDIO_SCRIPT_VIEW=graph[=<file>]` then puts the front tab on its
//! Graph side, first saving the graph JSON in `<file>` as its graph through
//! the same path an edit on the canvas takes.
//! `RBX_STUDIO_GRAPH_MENU=<query>` then opens the graph's add menu with
//! `<query>` typed, as if a wire had been dropped from the first node's
//! first value output (or as Shift+A would, on an empty graph).
//! `RBX_STUDIO_UI_EDITOR=1|<width>x<height>` opens the UI Editor on its
//! canvas at startup, at that simulated resolution when one is given, the
//! same aid, for the canvas (see `shell::ui_editor`).
//! `RBX_STUDIO_PSEUDO_LOC=1|rtl|strings` turns the pseudo-localization
//! preview on and opens the Localization dock, the same aid, for that beta
//! (see `shell::localization`).
//! `RBX_STUDIO_FRAME_SHEET=1|picker|picker:<query>|fit` then opens the
//! `ViewportFrame` sheet on the selected frame, with the Workspace picker
//! (searching for `<query>`) or the Fit menu up, the same aid, for the
//! sheet (see `shell::ui_editor::frame_sheet`).
//! `RBX_STUDIO_GROUP=1` wraps the current selection in a new `Model` exactly
//! as `Ctrl+G` would; `RBX_STUDIO_UNGROUP=1` unwraps it back out exactly as
//! `Ctrl+U` would, the same aid, for the Explorer's Group/Ungroup
//! (see `shell::group`).
//! Ctrl+S writes the place back to the file it was opened from, in the
//! format it was opened in; `RBX_STUDIO_SAVE_AS=<path>` makes the editor
//! save the place to that scratch path once at startup, after every other
//! debug variable has been applied (see `save`).
//! `RBX_STUDIO_ARGON_CONNECT=1|<host>:<port>` clicks Connect on the Script
//! Editor's Argon dock at startup, the same aid, for a real connection to
//! a running `argon serve` (see `shell::argon_sync`); the address form
//! overrides the dock's own address field first.
//! `RBX_STUDIO_WALLY_INSTALL=<scope>/<name>` resolves and installs that
//! Wally package at startup exactly as clicking its search result row
//! would, the same aid, for the Wally dock (see `shell::wally_sync`).
//! `RBX_STUDIO_ARGON_DIFF=1` opens the Argon review prompt's Diff window on
//! a small synthetic batch at startup, the same aid, for a window that
//! otherwise only opens once a live `argon serve` session pushes five or
//! more real changes at once (see `shell::argon_sync`).
//! `RBX_STUDIO_TERRAIN=<tool>[,apply]` opens the Terrain Editor on that tool
//! (`draw`, `sealevel`, `generate`, …) and with `apply` presses its main
//! button, the same aid, for the Terrain Editor (see `shell::terrain`).
//! `RBX_STUDIO_ANIMATION=<step>[,<step>...]` opens the Animation Editor and
//! runs each step (`rig=<name>`, `demo`, `import=<path>`, `time=<seconds>`,
//! `joint=<name>`, `save`, `graph`, `graph-demo`, `play`, …) as the matching
//! click would, the same aid, for the Animation Editor (see
//! `shell::animation::debug` for every step).
//!
//! `RBX_STUDIO_PERF=<word of a measure's name>` turns the Performance view
//! on with that measure (see `shell::perf_view`).

// A GUI program on Windows: double-clicking it opens no console window next
// to the editor (closing that window used to kill the editor). The command
// line uses still print: `attach_parent_console` below.
#![cfg_attr(windows, windows_subsystem = "windows")]

// `println!` and `eprintln!` that never panic, for every module below. Std's
// panic when the write fails, and a console that went away (the terminal
// that launched the editor was closed, a caller closed its end of the pipe)
// must not take the editor down with it; on Windows that panic lands in a
// window procedure, which cannot unwind, and aborts. Tests keep std's, whose
// output the harness captures.
#[cfg(not(test))]
macro_rules! println {
    () => { $crate::console::line(&mut ::std::io::stdout().lock(), format_args!("")) };
    ($($arg:tt)*) => { $crate::console::line(&mut ::std::io::stdout().lock(), format_args!($($arg)*)) };
}
#[cfg(not(test))]
macro_rules! eprintln {
    () => { $crate::console::line(&mut ::std::io::stderr().lock(), format_args!("")) };
    ($($arg:tt)*) => { $crate::console::line(&mut ::std::io::stderr().lock(), format_args!($($arg)*)) };
}

// The UI text macros (`t!`, `tn!`, `key!`), for every module below.
#[macro_use]
mod i18n;

mod accent;
mod activity;
mod align;
mod anim_editor;
mod app_export;
mod argon_client;
mod audio;
mod auto_level;
mod avatar_settings;
mod beta;
mod camera;
mod change_class;
mod class_icons;
mod cli;
mod command_bar;
mod console;
mod crash_log;
mod credits;
mod debugger;
mod device_sim;
mod discord_presence;
mod display;
mod dragger;
mod explorer;
mod figma_store;
mod folder_colors;
mod freeze;
mod game_settings;
mod headshot;
mod history;
mod home;
mod input_actions;
mod key_store;
mod kits;
mod launcher;
mod layers;
mod live_dump;
mod localization;
mod login_flow;
mod luau_lsp;
mod mcp;
mod menu_bar;
mod modeling;
mod notes;
mod offline;
mod pacing;
mod packs;
mod place_templates;
mod playtests;
mod pointer_lock;
#[cfg(test)]
mod probe;
mod properties;
mod query;
mod recovery;
mod render_image;
mod ribbon_icons;
mod save;
mod scale;
mod script_editor;
mod script_templates;
mod sequence_editor;
mod sequence_window;
mod settings;
mod settle;
mod shell;
mod shortcuts;
mod splash;
mod strip;
mod style_editor;
mod sun;
mod terrain;
mod theme;
mod timeline;
mod tokens;
mod transform;
mod ui_canvas;
mod update_planning;
mod updater;
mod viewport_frame;
mod wally_client;
mod window_blur;
mod workspace_view;

use std::borrow::Cow;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_kit::component::{Root, ThemeMode};
use gpui_kit::*;
use rbx_dom::{Ref, WeakDom};
use rbx_reflection::ReflectionDatabase;
use rbx_viewer::Headless;

use camera::PlaceCamera;
use class_icons::IconPack;
use cli::Launch;
use explorer::Explorer;
use folder_colors::FolderColors;
use properties::Properties;
use save::Format;
use settings::Settings;
use shell::Shell;

/// The fallback for `--select`, resolved into [`Launch`] below and read
/// nowhere else, `shell` takes the whole comma list from there rather than
/// reaching back into the environment for it.
/// The app id every window carries (Wayland `app_id`, X11 `WM_CLASS`), the
/// same as the `.desktop` file's name, so the desktop matches windows to it.
pub(crate) const APP_ID: &str = "io.github.chteau.rbx_native.Editor";

const SELECT_VARIABLE: &str = "RBX_STUDIO_SELECT";

const WINDOW_SIZE: (f32, f32) = (1600.0, 900.0);

/// How long quitting waits for team presence to leave its room: a couple of
/// small ntfy posts and the tunnel closing. With ntfy out of reach the posts
/// are left behind rather than holding the quit up.
const PRESENCE_LEAVE_LIMIT: std::time::Duration = std::time::Duration::from_millis(300);

/// Run from a terminal, a GUI-subsystem program gets no stdout or stderr, so
/// `--help`, `loren` and errors would print nowhere. Attach to the parent's
/// console in that case. Handles a parent already gave us (an MCP client's
/// pipes, a redirect to a file) are kept as they are.
#[cfg(windows)]
fn attach_parent_console() {
    use windows_sys::Win32::System::Console::{
        AttachConsole, GetStdHandle, ATTACH_PARENT_PROCESS, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE,
    };
    // SAFETY: plain Win32 calls with no pointers.
    unsafe {
        let has = |which| {
            let handle = GetStdHandle(which);
            !handle.is_null() && handle != windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE
        };
        if !has(STD_OUTPUT_HANDLE) && !has(STD_ERROR_HANDLE) {
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}

fn main() {
    rbx_sim::heap::limit_arenas();
    #[cfg(windows)]
    attach_parent_console();
    // Before any thread starts: Play runs Sober, a user Flatpak, and an
    // isolated `XDG_DATA_HOME` would hide it from `flatpak`.
    #[cfg(target_os = "linux")]
    if let Some(dir) = rbx_play::launch::missed_user_flatpaks() {
        std::env::set_var("FLATPAK_USER_DIR", dir);
    }
    #[cfg(target_os = "linux")]
    display::pin_unnamed_x11_scale();
    // The Network Simulator's elevated helper is this same executable,
    // relaunched by `rbx_play::netsim::Shaper::start`; it needs none of the
    // editor, so it branches off before anything else loads.
    #[cfg(windows)]
    if std::env::args().nth(1).as_deref() == Some(rbx_play::netsim::windivert::HELPER_FLAG) {
        let arguments: Vec<String> = std::env::args().skip(2).collect();
        std::process::exit(rbx_play::netsim::windivert::run_helper(&arguments));
    }
    // An MCP client's bridge to an editor already running (see `mcp`): no
    // window of its own, and stdout belongs to the protocol.
    if std::env::args().nth(1).as_deref() == Some(mcp::BRIDGE_FLAG) {
        std::process::exit(mcp::bridge::run());
    }
    // `rbxstudio loren <command>`: the Loren CLI, no window.
    if std::env::args().nth(1).as_deref() == Some("loren") {
        let arguments: Vec<String> = std::env::args().skip(2).collect();
        std::process::exit(rbx_loren::cli::main(
            &arguments,
            rbx_loren::cli::Overrides::default(),
        ));
    }
    // `rbxstudio export <place>`: a place as an app of its own, no window.
    if std::env::args().nth(1).as_deref() == Some("export") {
        std::process::exit(app_export::main(std::env::args().skip(2)));
    }
    // The update-planning helper the OS runs every minute: no window.
    if std::env::args().nth(1).as_deref() == Some(update_planning::helper::TICK_FLAG) {
        std::process::exit(update_planning::tick_main());
    }
    // Before any other thread, so every panic and stderr line is caught.
    crash_log::init();
    // RbxNative's own character and motions, for a place that names them.
    rbx_own::serve();
    // Before anything can ask whether a beta feature is on.
    beta::init();
    // Loaded once, up front: the CLI's `--quality` still wins when given (see
    // `parse`), and the Explorer's initial visibility set comes straight from
    // here since nothing on the command line can express it.
    let settings = Settings::load();
    // Offline mode is one switch for the whole app, kept in `rbx_net` from
    // here on: every window reads it there, and Settings › Account writes
    // it there and to disk. Before the update check, which would otherwise
    // still go out at launch with it on.
    rbx_net::set_forced(settings.offline);
    // Roblox's materials and sky as ever, and ours where they can't be had
    // (offline with nothing cached, no Studio) instead of flat colours.
    rbx_viewer::set_look(rbx_viewer::Look::RobloxOrOwn);
    // Answered before anything starts in the background: `--help` neither
    // downloads anything nor has a thread's words mixed into its own.
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let cli::Arguments {
        path,
        quality,
        select,
        run,
        verbose,
        setup,
    } = match cli::parse(&arguments, settings.quality) {
        Ok(cli::Parsed::Open(parsed)) => parsed,
        Ok(cli::Parsed::Usage) => {
            println!("{}", cli::USAGE);
            return;
        }
        Err(message) => {
            eprintln!("{message}\n{}", cli::USAGE);
            std::process::exit(2);
        }
    };
    // `game:GetObjects` in Edit downloads what the Toolbox would insert, and
    // `InsertService:LoadAsset` what a run's may load, for the Command Bar
    // and for a plugin that runs before any command has; nothing is ever
    // uploaded.
    rbx_lua::set_model_loader(std::sync::Arc::new(|id| {
        mcp::toolbox_fetch(id).map(|(dom, _)| dom)
    }));
    rbx_lua::set_model_reader(std::sync::Arc::new(|bytes| {
        mcp::read_model(bytes, "the asset".as_ref())
    }));
    shell::local_run::serve_edit_assets();
    // And `Players:CreateHumanoidModelFromDescription` builds as in a run.
    // For the command bar and plugins; a run sets it again.
    shell::local_run::measure_text_as_drawn();
    rbx_lua::set_avatar_builder(shell::local_run::avatars::edit_builder());
    // `Mass` and `AssemblyMass` too, worked out as a run does.
    rbx_sim::edit_world::serve();
    // Clears the last update's leftovers and starts the launch check, on its
    // own thread: nothing here waits for the network.
    updater::startup();
    // The downloaded-asset cache only grows otherwise. Off the main thread:
    // walking a large cache takes a moment, and nothing waits on it.
    std::thread::spawn(|| {
        if let Ok(cache) = rbx_assets::AssetCache::new(None) {
            cache.trim_to_default();
        }
        home::untitled::sweep();
        if let Some(folder) = recovery::folder() {
            recovery::sweep_locks(&folder);
        }
    });
    // Before anything builds the reflection database, which the cached
    // newer API dump has to reach first.
    live_dump::startup();
    // The CLI's own `--quality` wins over the persisted one from here on;
    // `Shell::new` takes the whole struct rather than one parameter per
    // field, so this is the one place that resolved value has to land.
    let settings = Settings {
        quality,
        ..settings
    };
    // From here on stderr is the app's, not the command line's: copied into
    // the session log, which Help › Open Logs Folder finds.
    crash_log::start_session();
    // Before any place is built: the first build starts at this level
    // instead of the top, which a small GPU may not even fit.
    auto_level::load();
    rbx_viewer::prefer_level(match quality {
        rbx_viewer::QualityLevel::Automatic => rbx_viewer::QualityLevel::Level(
            auto_level::get().unwrap_or(rbx_viewer::QualityLevel::MAX),
        ),
        pinned => pinned,
    });

    // A flag wins over the variable it supersedes: a wrapper script that
    // exports one and then passes the other meant the one it spelled out on
    // the line. `--run`'s file is read here, before anything expensive, so a
    // typo in its path is an exit code rather than a line in the Output dock
    // on the first frame.
    let launch = Launch {
        select: select.or_else(|| std::env::var(SELECT_VARIABLE).ok()),
        run: match run {
            Some(script) => Some(read_script(&script)),
            None => std::env::var(command_bar::RUN_VARIABLE).ok(),
        },
        verbose,
        configure: None,
        settings_only: false,
        test_peer: false,
        repro: None,
        replay: None,
    };

    // Everything read from the config directory beyond `settings.json`, in one
    // pass before the window exists. The icon pack goes in before `load`: the
    // Explorer's rows resolve their icons while the place is built.
    let mut user = packs::UserContent::load();
    class_icons::set_user_pack(packs::layered(
        user.theme.icons.clone(),
        user.icon_overlay.take(),
    ));
    ribbon_icons::set_choice(user.appearance.ribbon_icons);
    i18n::apply(user.appearance.language.as_deref());
    let theme = user.theme.clone();
    let overrides = user.appearance.overrides();
    let settings = themed(settings, theme.palette.mode);

    // The full Lucide catalog: the menu bar's icons are well outside the
    // default bundle the components themselves use. The Explorer's own class
    // icons are rasterized straight from `class_icons`'s embedded SVGs, not
    // painted through this asset source at all, see its own doc comment.
    // Closing the last window quits on macOS too, as on Linux and Windows:
    // a Mac app left running with no window kept hosting team presence
    // (and its tunnels) with nothing on screen to stop it.
    let app = gpui_kit::application()
        .with_assets(gpui_kit::assets::AllAssets)
        .with_quit_mode(gpui_kit::QuitMode::LastWindowClosed);
    // macOS hands a place opened from Finder or `open -a` to the app as an
    // open-document event, not as an argument: the launch's own arrives
    // before `run` starts, later ones while it runs.
    let (opened_tx, mut opened) = futures::channel::mpsc::unbounded::<PathBuf>();
    app.on_open_urls(move |urls| {
        for url in urls {
            if let Some(path) = url::Url::parse(&url)
                .ok()
                .and_then(|url| url.to_file_path().ok())
            {
                let _ = opened_tx.unbounded_send(path);
            }
        }
    });
    app.run(move |cx| {
        let path = path.or_else(|| opened.try_recv().ok());
        gpui_kit::init(cx);
        install_fonts(cx);
        theme::startup(&theme, &overrides, cx);
        scale::install(cx);
        shell::install_key_bindings(cx);
        shell::install_text_box_keys(cx);
        workspace_view::install_key_bindings(cx);
        menu_bar::install_key_bindings(cx);
        menu_bar::install_app(cx);
        activity::track_windows(cx);
        // Quitting ends every thread with the process: give team presence a
        // moment to leave its room first, so a host's goodbye reaches the
        // others instead of leaving them on a dead address.
        cx.on_app_quit(|_| {
            crash_log::quit_cleanly();
            auto_level::save();
            recovery::release_all();
            rbx_presence::client::leave_all(PRESENCE_LEAVE_LIMIT);
            home::untitled::discard_all();
            crash_log::finish_session();
            async {}
        })
        .detach();
        // Only a bare launch: opening a place blocks this thread, which
        // would freeze the logo mid-spin.
        let splash = path.is_none().then(|| splash::open(cx)).flatten();

        cx.spawn(async move |cx| {
            // The sign-in has to be in `rbx_cloud` before `load`: the
            // place's asset downloads sign with it. A store that never
            // answered may well hold one, so that launch goes Home, which
            // says so, rather than to the sign-in window.
            key_store::restore_at_startup(cx).await;
            // Checked while the logo plays, so Roblox's answer costs no
            // extra wait in front of the first window.
            let check = path
                .is_none()
                .then(|| cx.spawn(async move |cx| launcher::startup::session(cx).await));
            if let Some(splash) = splash {
                splash.finished(cx).await;
            }
            let boot = EditorBoot {
                settings,
                launch,
                user,
            };
            let plan = match check {
                Some(check) => launcher::setup::plan(check.await, home::sign_in_skipped(), setup),
                None => None,
            };
            cx.update(|cx| match home::route(path, plan) {
                home::Route::Editor(path) => {
                    if let Err(failed) = open_editor(&path, boot, cx) {
                        let (message, _) = *failed;
                        eprintln!("rbxstudio: {message}");
                        crash_log::finish_session();
                        std::process::exit(1);
                    }
                    launcher::startup::check_in_background(cx);
                }
                home::Route::Wizard(plan) => {
                    launcher::open_wizard(Rc::new(RefCell::new(Some(boot))), plan, None, false, cx);
                }
                home::Route::Home => launcher::open_home(Rc::new(RefCell::new(Some(boot))), cx),
            });
            while let Some(path) = futures::StreamExt::next(&mut opened).await {
                cx.update(|cx| launcher::open_document(path, cx));
            }
        })
        .detach();
    });
}

/// [`Settings::themed`], saving a settled old file so it is settled once.
fn themed(settings: Settings, mode: ThemeMode) -> Settings {
    let (settings, migrated) = settings.themed(mode);
    if migrated {
        if let Err(err) = settings.save() {
            eprintln!("rbxstudio: could not save settings: {err}");
        }
    }
    settings
}

/// File › Close Place's way back: Home again, with a boot read from disk as
/// `main` reads it (the session saved its settings as they changed). The
/// launch aids (`--select`, `--run`) were for the first place only.
/// `maximized` when the editor it replaces was, so Home comes back the same.
pub(crate) fn open_home_again(maximized: bool, cx: &mut App) {
    let user = packs::UserContent::load();
    let settings = themed(Settings::load(), user.theme.palette.mode);
    let boot = EditorBoot {
        settings,
        launch: Launch::default(),
        user,
    };
    launcher::open_home_maximized(Rc::new(RefCell::new(Some(boot))), maximized, cx);
}

/// File › New / Open…: a new editor window on `path`, with the boot read
/// from disk as [`open_home_again`] reads it. The error is the message for
/// the Output dock; the caller keeps its own window then.
pub(crate) fn open_place(path: &Path, cx: &mut App) -> Result<(), String> {
    open_editor(path, fresh_boot(), cx).map_err(|failed| failed.0)
}

/// The settings and user content as they are on disk now, for an editor
/// opened after launch.
fn fresh_boot() -> EditorBoot {
    let user = packs::UserContent::load();
    let settings = themed(Settings::load(), user.theme.palette.mode);
    EditorBoot {
        settings,
        launch: Launch::default(),
        user,
    }
}

/// Starts a fresh editor process on `place`, for settings that only take
/// effect at launch. The child is not waited on, so it outlives this one.
pub(crate) fn relaunch(place: &std::path::Path) {
    let result = std::env::current_exe().and_then(|exe| {
        std::process::Command::new(exe)
            .arg(place)
            .stdin(std::process::Stdio::inherit())
            .stdout(std::process::Stdio::inherit())
            .stderr(std::process::Stdio::inherit())
            .spawn()
    });
    if let Err(err) = result {
        eprintln!("could not restart: {err}");
    }
}

/// What the editor window needs beyond its place: the resolved settings,
/// the scripted-launch aids, and the user's packs. `main` builds it; the
/// launcher holds it until a place is picked.
pub(crate) struct EditorBoot {
    settings: Settings,
    launch: Launch,
    user: packs::UserContent,
}

/// Reads `path` and opens the editor on it, recording it in Recent. Hands
/// `boot` back with the message when the place cannot be read, so the
/// launcher can offer another.
///
/// Parsing and the asset downloads both block; this runs before the editor
/// window exists, so only the launcher (if any) waits on it.
pub(crate) fn open_editor(
    path: &Path,
    boot: EditorBoot,
    cx: &mut App,
) -> Result<(), Box<(String, EditorBoot)>> {
    if shell::game::manifest::is_manifest(path) {
        return shell::game::open_game(path, boot, cx);
    }
    if playtests::repro::is_repro(path) {
        return open_repro(path, boot, cx);
    }
    if playtests::repro::is_run_recording(path) {
        return open_run_recording(path, boot, cx);
    }
    let unpacked = match home::untitled::unpack_archive(path) {
        Ok(unpacked) => unpacked,
        Err(message) => return Err(Box::new((message, boot))),
    };
    let path = unpacked.as_deref().unwrap_or(path);
    let EditorBoot {
        settings,
        launch,
        user,
    } = boot;
    println!("loading {}…", path.display());
    let place = match load(path, &launch, settings.icon_pack) {
        Ok(place) => place,
        Err(message) => {
            return Err(Box::new((
                message,
                EditorBoot {
                    settings,
                    launch,
                    user,
                },
            )))
        }
    };
    // An untitled place joins the Recent list once it's saved somewhere.
    if home::untitled::is_untitled(path) {
        home::untitled::opened(path);
    } else if let Err(err) = home::remember(home::RecentPlace {
        path: dunce::canonicalize(path).unwrap_or(path.to_path_buf()),
        universe_id: None,
        place_id: None,
        name: None,
        opened: None,
    }) {
        eprintln!("rbxstudio: could not update the Recent list: {err}");
    }
    // A place linked to Roblox (opened from Home, or linked since) goes by
    // its game's name, not the `<universe>-<place>.rbxl` local copy's.
    let title = SharedString::from(
        home::link_of(path)
            .and_then(|link| link.name)
            .unwrap_or_else(|| file_name(path)),
    );
    open_editor_window(title, place, settings, launch, user, cx);
    Ok(())
}

/// A shared `.rbxrepro`, read-only in a window of its own over a copy of its
/// place (see `playtests::repro`). Not added to Recent: the place it opens
/// is a temporary copy.
fn open_repro(
    path: &Path,
    boot: EditorBoot,
    cx: &mut App,
) -> Result<(), Box<(String, EditorBoot)>> {
    let EditorBoot {
        settings,
        mut launch,
        user,
    } = boot;
    let failed = |message: String, settings, launch, user| {
        Err(Box::new((
            t!("core-cant-open", file = file_name(path), message = message),
            EditorBoot {
                settings,
                launch,
                user,
            },
        )))
    };
    println!("opening repro {}…", path.display());
    let opened = match playtests::repro::open_for_editor(path) {
        Ok(opened) => opened,
        Err(message) => return failed(message, settings, launch, user),
    };
    let place = match load(&opened.place, &launch, settings.icon_pack) {
        Ok(place) => place,
        Err(message) => return failed(message, settings, launch, user),
    };
    let title = SharedString::from(format!("{} (repro)", opened.manifest.place.name));
    launch.repro = Some(opened);
    open_editor_window(title, place, settings, launch, user, cx);
    Ok(())
}

/// A Local Run `.rbxnrec`, replayed read-only in a window of its own over a
/// copy of the place it started from. Not added to Recent either.
fn open_run_recording(
    path: &Path,
    boot: EditorBoot,
    cx: &mut App,
) -> Result<(), Box<(String, EditorBoot)>> {
    let EditorBoot {
        settings,
        mut launch,
        user,
    } = boot;
    println!("opening recording {}…", path.display());
    let loaded = playtests::repro::open_run_for_editor(path)
        .and_then(|opened| Ok((load(&opened.place, &launch, settings.icon_pack)?, opened)));
    let (place, opened) = match loaded {
        Ok(loaded) => loaded,
        Err(message) => {
            return Err(Box::new((
                t!("core-cant-open", file = file_name(path), message = message),
                EditorBoot {
                    settings,
                    launch,
                    user,
                },
            )))
        }
    };
    let title = SharedString::from(t!("localrun3-replay-title", file = file_name(path)));
    launch.replay = Some(opened);
    open_editor_window(title, place, settings, launch, user, cx);
    Ok(())
}

fn open_editor_window(
    title: SharedString,
    place: Place,
    settings: Settings,
    launch: Launch,
    user: packs::UserContent,
    cx: &mut App,
) {
    let options = window_options(&title, cx);
    cx.open_window(options, |window, cx| {
        mark_primary(window, cx);
        let shell = cx.new(|cx| Shell::new(title, place, settings, launch, user, window, cx));
        let closing = shell.downgrade();
        window.on_window_should_close(cx, move |_, cx| {
            closing
                .update(cx, |shell, cx| shell.request_quit(cx))
                .unwrap_or(true)
        });
        cx.new(|cx| Root::new(crate::window_blur::wrap(shell, cx), window, cx))
    })
    .expect("failed to open the main window");
    bring_to_front(cx);
}

/// Makes this app the frontmost one on macOS, where nothing else does it
/// for a binary started from a terminal, or once the keychain prompt at
/// launch has had the keyboard: the window shows but its keys (Cmd+,,
/// Cmd+Q) went to whichever app was in front until it was clicked.
pub(crate) fn bring_to_front(cx: &mut App) {
    #[cfg(target_os = "macos")]
    cx.activate(true);
    let _ = cx;
}

/// The windows the app lives for: editors and Home. Settings and the other
/// secondary windows don't keep it running on their own; GPUI only quits
/// once every window is gone, so closing the editor with Settings open used
/// to leave a process holding nothing but Settings.
#[derive(Default)]
struct PrimaryWindows(std::collections::HashSet<WindowId>);

impl Global for PrimaryWindows {}

/// Counts `window` as primary: when the last primary window closes the app
/// quits, whatever else is open. Not on macOS, where an app outlives its
/// windows.
pub(crate) fn mark_primary(window: &Window, cx: &mut App) {
    if !cx.has_global::<PrimaryWindows>() {
        cx.set_global(PrimaryWindows::default());
        cx.on_window_closed(|cx, id| {
            let primary = cx.global_mut::<PrimaryWindows>();
            if primary.0.remove(&id) && primary.0.is_empty() && cfg!(not(target_os = "macos")) {
                cx.quit();
            }
        })
        .detach();
    }
    cx.global_mut::<PrimaryWindows>()
        .0
        .insert(window.window_handle().window_id());
}

/// Home's Settings host: a hidden editor over an empty place (see
/// [`open_settings_from_home`]), alive while its Settings window is.
enum SettingsHost {
    /// The Settings window is up (or opening) and its host still loading.
    Loading(Option<WindowHandle<Root>>),
    Ready {
        window: AnyWindowHandle,
        shell: WeakEntity<Shell>,
    },
}

impl Global for SettingsHost {}

/// The page Home asked its Settings to open on while the host loaded.
struct HomeSettingsPage(&'static str);

impl Global for HomeSettingsPage {}

/// Studio Settings with no place open. The Settings window is built around
/// an editor (it applies every change to one live), so Home gets a hidden
/// one over an empty place that starts no plugins, presence or MCP, never
/// takes the menus, and goes when Settings closes. The window opens first
/// and its pages fill in once that place has loaded off the UI thread.
/// `page` names the page to show (as `Page::from_key` reads it).
pub(crate) fn open_settings_from_home(page: Option<&'static str>, cx: &mut App) {
    match cx.try_global::<SettingsHost>() {
        Some(SettingsHost::Ready { shell, .. }) => {
            if let Some(shell) = shell.upgrade() {
                shell.update(cx, |shell, cx| match page {
                    Some(page) => shell.open_settings_on(page, cx),
                    None => shell.open_settings(cx),
                });
                return;
            }
        }
        Some(SettingsHost::Loading(window)) => {
            // One closed before its host loaded starts over.
            let Some(window) = *window else {
                return;
            };
            if let Some(page) = page {
                cx.set_global(HomeSettingsPage(page));
            }
            if shell::bring_settings_forward(window.into(), cx) {
                return;
            }
        }
        None => {}
    }
    match page {
        Some(page) => cx.set_global(HomeSettingsPage(page)),
        None if cx.has_global::<HomeSettingsPage>() => {
            cx.remove_global::<HomeSettingsPage>();
        }
        None => {}
    }
    // Claimed before the window opens, so no second press opens another.
    cx.set_global(SettingsHost::Loading(None));
    let Some(window) = shell::open_loading_settings(cx) else {
        cx.remove_global::<SettingsHost>();
        return;
    };
    cx.set_global(SettingsHost::Loading(Some(window)));
    cx.spawn(async move |cx| {
        let loaded = cx.background_spawn(async { settings_place() }).await;
        cx.update(|cx| host_settings(window, loaded, cx));
    })
    .detach();
}

/// The temporary place Home's Settings host edits, and its viewer. The
/// host is never shown, so its viewer draws nothing: a real renderer took
/// 15 to 25 s to compile its pipelines on a laptop GPU, all of it spent
/// before Settings could fill in.
fn settings_place() -> Result<(PathBuf, Headless), String> {
    let dir = std::env::temp_dir().join(format!("rbxnative-settings-{}", std::process::id()));
    let path = dir.join("Settings.rbxlx");
    std::fs::create_dir_all(&dir)
        .and_then(|()| {
            std::fs::write(
                &path,
                "<roblox version=\"4\"><Item class=\"Workspace\" referent=\"RBX0\">\
                 <Properties><string name=\"Name\">Workspace</string></Properties></Item></roblox>",
            )
        })
        .map_err(|err| err.to_string())?;
    let viewer = Headless::load_undrawn(&path)?;
    Ok((path, viewer))
}

/// Builds Home's Settings host once its place has loaded and fills
/// `window` with its Settings.
fn host_settings(
    window: WindowHandle<Root>,
    loaded: Result<(PathBuf, Headless), String>,
    cx: &mut App,
) {
    // Closed and opened again while this loaded: the newer load fills it.
    let current = matches!(
        cx.try_global::<SettingsHost>(),
        Some(SettingsHost::Loading(Some(open))) if *open == window
    );
    if !current {
        return;
    }
    let EditorBoot { settings, user, .. } = fresh_boot();
    let launch = Launch {
        settings_only: true,
        ..Launch::default()
    };
    let place = match loaded
        .and_then(|(path, viewer)| load_viewed(&path, viewer, &launch, settings.icon_pack))
    {
        Ok(place) => place,
        Err(err) => {
            eprintln!("rbxstudio: could not open Settings from Home: {err}");
            cx.remove_global::<SettingsHost>();
            let _ = window.update(cx, |_, window, _| window.remove_window());
            return;
        }
    };
    let mut options = window_options(&SharedString::from("Settings"), cx);
    options.show = false;
    options.focus = false;
    let mut host = None;
    let opened = cx.open_window(options, |window, cx| {
        let page = cx
            .has_global::<HomeSettingsPage>()
            .then(|| cx.remove_global::<HomeSettingsPage>().0);
        let shell = cx.new(|cx| {
            let mut shell = Shell::new("Settings", place, settings, launch, user, window, cx);
            shell.settings_open_on = page;
            shell
        });
        host = Some(shell.downgrade());
        let id = shell.entity_id();
        let view = crate::window_blur::wrap(shell, cx);
        // Never shown: the log's Settings line is the window that is.
        activity::unnamed(id);
        cx.new(|cx| Root::new(view, window, cx))
    });
    let (Ok(hidden), Some(shell)) = (opened, host) else {
        cx.remove_global::<SettingsHost>();
        return;
    };
    cx.set_global(SettingsHost::Ready {
        window: hidden.into(),
        shell: shell.clone(),
    });
    if let Some(shell) = shell.upgrade() {
        if !shell::fill_loading_settings(window, shell.clone(), cx) {
            close_settings_host(&shell, cx);
        }
    }
}

/// Called as a Settings window closes: when `shell` is Home's hidden host,
/// it goes too, with its temporary place.
pub(crate) fn close_settings_host(shell: &Entity<Shell>, cx: &mut App) {
    let Some(SettingsHost::Ready {
        window,
        shell: host,
    }) = cx.try_global::<SettingsHost>()
    else {
        return;
    };
    if host.entity_id() != shell.entity_id() {
        return;
    }
    let window = *window;
    drop_settings_host(vec![window], cx);
}

/// Closes Home's Settings window, loading or not, and its host, unless
/// that host is the editor `keep` (its own Settings asked for again).
pub(crate) fn close_home_settings(keep: EntityId, cx: &mut App) {
    let windows = match cx.try_global::<SettingsHost>() {
        None => return,
        Some(SettingsHost::Loading(window)) => window.iter().map(|&w| w.into()).collect(),
        Some(SettingsHost::Ready { window, shell }) => {
            if shell.entity_id() == keep {
                return;
            }
            let shown = shell
                .upgrade()
                .and_then(|shell| shell.read(cx).settings_window());
            std::iter::once(*window).chain(shown).collect()
        }
    };
    drop_settings_host(windows, cx);
}

fn drop_settings_host(windows: Vec<AnyWindowHandle>, cx: &mut App) {
    cx.remove_global::<SettingsHost>();
    cx.defer(move |cx| {
        for window in windows {
            let _ = window.update(cx, |_, window, _| window.remove_window());
        }
        let dir = std::env::temp_dir().join(format!("rbxnative-settings-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(dir);
    });
}

/// A place file, read before the window exists: the tree the Explorer lists,
/// the properties behind it, the viewpoint it was saved at, and the viewer that
/// draws it.
struct Place {
    explorer: Explorer,
    properties: Properties,
    /// The instance `--select` named, when it exists in the file.
    selected: Option<Ref>,
    camera: Option<PlaceCamera>,
    viewer: Headless,
    /// The canonical, mutable tree: what the Command Bar's `rbx_lua::Runtime`
    /// takes ownership of and hands back, what the Explorer and viewport are
    /// rebuilt from afterwards, and what `properties` reads on every render.
    dom: WeakDom,
    /// Cloned once per run into a fresh `rbx_lua::Runtime`, which takes
    /// ownership of its copy.
    database: ReflectionDatabase,
    /// Where Ctrl+S writes back to, and in which format, see `save`.
    /// `rbx_viewer::read_place` sniffs the same bytes internally but does not
    /// expose its choice, so `load` sniffs them a second time here rather
    /// than widening that crate's public surface for this.
    path: PathBuf,
    format: Format,
    /// This place's `Folder` colour tags, see `folder_colors`. Loaded here
    /// (and pruned of any entry whose folder no longer resolves) rather than
    /// lazily on first use, since the Explorer's own tints are baked in by
    /// `Explorer::from_dom` from the moment the window opens.
    folder_colors: FolderColors,
    /// The Output warning for the asset ids [`load_viewed`] brought into
    /// line with their `Content` twins, when it had to.
    repaired: Option<String>,
}

/// The design system's own fonts, shipped with the editor (OFL, see the
/// licence files next to them) so that no machine has to have them
/// installed: `fc-query` names them `Manrope` (Regular, Medium, SemiBold,
/// Bold) and `JetBrains Mono` (Regular, Medium).
const BUNDLED_FONTS: [&[u8]; 6] = [
    include_bytes!("../../../assets/fonts/Manrope-Regular.ttf"),
    include_bytes!("../../../assets/fonts/Manrope-Medium.ttf"),
    include_bytes!("../../../assets/fonts/Manrope-SemiBold.ttf"),
    include_bytes!("../../../assets/fonts/Manrope-Bold.ttf"),
    include_bytes!("../../../assets/fonts/JetBrainsMono-Regular.ttf"),
    include_bytes!("../../../assets/fonts/JetBrainsMono-Medium.ttf"),
];

/// Registers the bundled fonts; `theme` then names them, for whichever of
/// their families the text system ends up with. Registration failing is
/// reported and survived: the platform UI font is a worse look, not a
/// reason to refuse to start.
fn install_fonts(cx: &mut App) {
    let fonts = BUNDLED_FONTS
        .iter()
        .map(|bytes| Cow::Borrowed(*bytes))
        .collect();
    if let Err(err) = cx.text_system().add_fonts(fonts) {
        eprintln!(
            "rbxstudio: the bundled fonts could not be registered, using the platform font: {err}"
        );
    }
}

fn load(path: &Path, launch: &Launch, icon_pack: IconPack) -> Result<Place, String> {
    // An Argon/Rojo project opens as the place it builds.
    let imported = shell::project::place_for(path)?;
    let path = imported.as_deref().unwrap_or(path);
    // The viewer reads the file for itself and then builds a renderer: the
    // editor's own copy is read next to it rather than after it, or a big
    // place kept the window waiting for two parses in a row.
    let (viewer, file) = std::thread::scope(|scope| {
        let file = std::thread::Builder::new()
            .name("place reader".to_owned())
            // A deeply nested place takes the stack a main thread has.
            .stack_size(8 << 20)
            .spawn_scoped(scope, || PlaceFile::read(path));
        let viewer = Headless::load_or_undrawn(path);
        let file = match file {
            Ok(reader) => reader
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic)),
            Err(_) => PlaceFile::read(path),
        };
        (viewer, file)
    });
    build_place(path, viewer?, file?, launch, icon_pack)
}

/// A place as its file holds it.
struct PlaceFile {
    size: usize,
    format: Format,
    dom: WeakDom,
    /// See [`twins_repaired`].
    repaired: Vec<(Ref, String)>,
}

impl PlaceFile {
    fn read(path: &Path) -> Result<PlaceFile, String> {
        let bytes = std::fs::read(path)
            .map_err(|err| format!("failed to read {}: {err}", path.display()))?;
        let (dom, repaired) = rbx_viewer::read_place_repairing(path)?;
        Ok(PlaceFile {
            size: bytes.len(),
            format: Format::sniff(&bytes),
            dom,
            repaired,
        })
    }
}

/// [`load`] with its viewer, the slow part (it builds a renderer), already
/// built.
fn load_viewed(
    path: &Path,
    viewer: Headless,
    launch: &Launch,
    icon_pack: IconPack,
) -> Result<Place, String> {
    build_place(path, viewer, PlaceFile::read(path)?, launch, icon_pack)
}

fn build_place(
    path: &Path,
    viewer: Headless,
    file: PlaceFile,
    launch: &Launch,
    icon_pack: IconPack,
) -> Result<Place, String> {
    let PlaceFile {
        size,
        format,
        mut dom,
        repaired,
    } = file;
    launch.say(format!(
        "read {} ({size} bytes, {} place)",
        path.display(),
        match format {
            Format::Binary => "binary",
            Format::Xml => "XML",
        }
    ));
    camera::ensure(&mut dom);
    let repaired = twins_repaired(&dom, &repaired);
    let database = ReflectionDatabase::embedded();

    let mut folder_colors = FolderColors::load();
    if folder_colors.prune(path, &dom) {
        let _ = folder_colors.save();
    }

    Ok(Place {
        explorer: Explorer::from_dom(&dom, icon_pack, &folder_colors, path),
        selected: launch
            .select
            .as_deref()
            .and_then(|target| explorer::resolve(&dom, target)),
        camera: PlaceCamera::from_dom(&dom),
        viewer,
        properties: Properties::new(database.clone()),
        dom,
        database,
        path: path.to_path_buf(),
        format,
        folder_colors,
        repaired,
    })
}

/// Studio refuses a place whose ContentId and `Content` twin hold different
/// values ("Content property conflict"), one an older build of ours could
/// save. `rbx_viewer` brings them into line on open, so saving or publishing
/// fixes the place; this is the one Output warning saying so, naming the
/// first instance.
fn twins_repaired(dom: &WeakDom, fixed: &[(Ref, String)]) -> Option<String> {
    let (first, property) = fixed.first()?;
    Some(t!(
        "misc6-twins-repaired",
        count = fixed.len(),
        first = format!("{}.{property}", rbx_audit::full_name(dom, *first))
    ))
}

/// `wanted` centred on the primary screen's work area and no bigger than
/// it: at 1600x900, on a 1366x768 laptop or at 1080p with 125 % scaling the
/// title bar used to land off the top and the bottom rows (the Command Bar)
/// under the Windows taskbar. The area is in logical pixels, so the display
/// scale is already in it.
pub(crate) fn fit_to_screen(wanted: Size<Pixels>, cx: &App) -> Bounds<Pixels> {
    let Some(display) = cx.primary_display() else {
        return Bounds::centered(None, wanted, cx);
    };
    centred_in(display.visible_bounds(), wanted)
}

/// GPUI's X11 back end opens every window 2px right of where it's asked
/// (a workaround for GNOME on Ubuntu 22). Where no window manager places it
/// again, a screen-wide window, and Play's Fullscreen with it, showed a
/// 2px black strip down the left edge and lost 2px off the right.
const X11_NUDGE: f32 = if cfg!(target_os = "linux") { 2.0 } else { 0.0 };

fn centred_in(area: Bounds<Pixels>, wanted: Size<Pixels>) -> Bounds<Pixels> {
    let fitted = wanted.min(&area.size);
    let center = area.center();
    Bounds::new(
        point(
            center.x - fitted.width / 2.0 - px(X11_NUDGE),
            center.y - fitted.height / 2.0,
        ),
        fitted,
    )
}

fn window_options(title: &SharedString, cx: &App) -> WindowOptions {
    let bounds = fit_to_screen(size(px(WINDOW_SIZE.0), px(WINDOW_SIZE.1)), cx);

    WindowOptions {
        app_id: Some(crate::APP_ID.to_owned()),
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        // The editor draws its own title bar (see `shell::chrome::topbar`),
        // so the window manager is asked not to. The title itself still
        // goes through `TitlebarOptions`: that is what names the window in
        // a taskbar, an alt-tab switcher and a screenshot tool, none of
        // which can read the row this app paints for itself.
        titlebar: Some(TitlebarOptions {
            title: Some(title.clone()),
            appears_transparent: true,
            ..Default::default()
        }),
        window_decorations: Some(WindowDecorations::Client),
        window_background: crate::theme::active().effects.window,
        ..Default::default()
    }
}

/// `--run`'s script, read before the window and the GPU exist so that a path
/// typo stops the process outright instead of surfacing as an Output-dock
/// error on the first frame.
fn read_script(path: &Path) -> String {
    match std::fs::read_to_string(path) {
        Ok(source) => source,
        Err(err) => {
            eprintln!("rbxstudio: failed to read {}: {err}", path.display());
            crash_log::finish_session();
            std::process::exit(1);
        }
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::file_name;
    use std::path::Path;

    /// Guards `BUNDLED_FONTS`: every embedded file is a TrueType font
    /// (`sfnt` version 1.0), so a swapped or truncated asset fails here
    /// rather than as a silent fallback to the platform font at startup.
    #[test]
    fn every_bundled_font_is_a_truetype_file() {
        for font in super::BUNDLED_FONTS {
            assert_eq!(&font[..4], &[0, 1, 0, 0]);
        }
    }

    /// A window as wide as the screen lands on its left edge once GPUI's
    /// X11 back end has moved it right by its 2px.
    #[test]
    fn a_screen_wide_window_lands_on_the_left_edge() {
        use gpui_kit::{point, px, size, Bounds};
        let area = Bounds::new(point(px(0.), px(0.)), size(px(1280.), px(860.)));
        let placed = super::centred_in(area, size(px(1600.), px(900.)));
        assert_eq!(placed.size, area.size);
        assert_eq!(f32::from(placed.origin.x) + super::X11_NUDGE, 0.0);
        assert_eq!(placed.origin.y, px(0.));
    }

    #[test]
    fn the_window_is_titled_after_the_file() {
        assert_eq!(file_name(Path::new("/places/Demo.rbxl")), "Demo.rbxl");
        assert_eq!(file_name(Path::new("Demo.rbxl")), "Demo.rbxl");
    }
}
