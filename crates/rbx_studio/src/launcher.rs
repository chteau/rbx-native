//! The launcher: the three windows a bare `rbxstudio` opens before any
//! place is loaded, the API key setup wizard (first launch), Home (every
//! launch after), and Roblox publishing (the key, from Home's sidebar card).
//! What they stand on is
//! `crate::home` and `crate::key_store`.
//!
//! Only one launcher window is open at a time and it is the app's only
//! window, so closing it quits; handing over to the editor closes it
//! without quitting. The one exception is Home's My Games reopened over the
//! editor as its game picker ([`open_game_picker`]), which only closes.

use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::component::Root;
use gpui_kit::*;

use crate::tokens;

pub(crate) mod cache;
mod fixtures;
mod home_window;
mod key_check;
mod publishing;
pub(crate) mod setup;
pub(crate) mod startup;
pub(crate) mod ui;
mod wizard;

pub(crate) use cache::{cached_games, read_icon as cached_icon};
pub(crate) use home_window::reload_all as reload_home;
pub(crate) use home_window::HomeWindow;
pub(crate) use key_check::{
    checking as key_checking, summary as key_summary, unreachable as key_unreachable, KeyCheck,
    Summary as KeySummary, Tag as KeyTag,
};

/// A check of the stored key, started now, Settings › Account's card.
pub(crate) fn check_stored_key(cx: &mut App) -> Entity<KeyCheck> {
    cx.new(|cx| KeyCheck::with_key(key_check::stored_secret(), cx))
}

/// What the editor window needs beyond the place, held from `main` until a
/// place is picked. Taken exactly once.
pub(crate) type Boot = Rc<RefCell<Option<crate::EditorBoot>>>;

fn options(
    title: &'static str,
    size: (f32, f32),
    min: Option<(f32, f32)>,
    cx: &App,
) -> WindowOptions {
    let window_size = gpui_kit::size(tokens::scaled_width(size.0), tokens::scaled_width(size.1));
    WindowOptions {
        app_id: Some(crate::APP_ID.to_owned()),
        window_bounds: Some(WindowBounds::Windowed(crate::fit_to_screen(
            window_size,
            cx,
        ))),
        is_resizable: min.is_some(),
        window_min_size: min.map(|(w, h)| gpui_kit::size(px(w), px(h))),
        app_owns_titlebar_drag: true,
        titlebar: Some(TitlebarOptions {
            title: Some(title.into()),
            appears_transparent: true,
            ..Default::default()
        }),
        window_decorations: Some(WindowDecorations::Client),
        window_background: crate::theme::active().effects.window,
        ..Default::default()
    }
}

/// First launch: the setup wizard (1040×720, fixed).
/// The groups the last signed-in account belongs to, as Home last listed
/// them; empty until Home has loaded once. Used to offer a group as the
/// creator of an upload without a network call.
pub(crate) fn cached_groups() -> Vec<rbx_cloud::Group> {
    cache::GamesCache::last_user()
        .and_then(cache::GamesCache::load)
        .map(|c| c.listing.groups)
        .unwrap_or_default()
}

/// Runs when a setup opened over the editor finishes or is closed, in place
/// of opening Home.
pub(crate) type Finish = Rc<dyn Fn(&mut App)>;

/// The setup wizard showing `plan`'s steps. With `on_finish`, it was opened
/// over the editor: finishing or closing it runs that and only closes.
/// `from_home`, it replaced Home, which closing it brings back; a first
/// launch's wizard quits when closed.
pub(crate) fn open_wizard(
    boot: Boot,
    plan: setup::SetupPlan,
    on_finish: Option<Finish>,
    from_home: bool,
    cx: &mut App,
) -> Option<WindowHandle<Root>> {
    let title = if plan.key {
        t!("launcher-setup-title")
    } else {
        t!("launcher-sign-in-title")
    };
    let options = options(title, (1040., 720.), None, cx);
    let opened = cx
        .open_window(options, move |window, cx| {
            if on_finish.is_none() {
                // A standalone wizard can replace Home and keep the app alive.
                crate::mark_primary(window, cx);
            }
            let view =
                cx.new(|cx| wizard::Wizard::new(boot, plan, on_finish, from_home, window, cx));
            cx.new(|cx| Root::new(crate::window_blur::wrap(view, cx), window, cx))
        })
        .ok();
    crate::bring_to_front(cx);
    opened
}

/// Home (1440×900, resizable down to 1100×700).
pub(crate) fn open_home(boot: Boot, cx: &mut App) {
    open_home_maximized(boot, false, cx);
}

/// Home's least size.
const HOME_MIN: (f32, f32) = (1100., 700.);

/// [`open_home`], maximized when `maximized` or when Home last was. A Home
/// opened again comes back where and as big as the last one was.
pub(crate) fn open_home_maximized(boot: Boot, maximized: bool, cx: &mut App) {
    let mut options = options("RbxNative", (1440., 900.), Some(HOME_MIN), cx);
    let last = cx.try_global::<HomeBounds>().map(|last| last.0);
    if let Some(WindowBounds::Windowed(bounds)) = last {
        options.window_bounds = Some(WindowBounds::Windowed(bounds));
    }
    if maximized || matches!(last, Some(WindowBounds::Maximized(_))) {
        let wanted = match last {
            Some(WindowBounds::Maximized(restore)) => restore,
            _ => options
                .window_bounds
                .map_or_else(Bounds::default, |b| b.get_bounds()),
        };
        let area = cx.primary_display().map(|display| display.visible_bounds());
        let restore = area.map_or(wanted, |area| restore_bounds(wanted, area, HOME_MIN));
        options.window_bounds = Some(WindowBounds::Maximized(restore));
    }
    let _ = cx.open_window(options, move |window, cx| {
        crate::mark_primary(window, cx);
        let view = cx.new(|cx| HomeWindow::new(boot, window, cx));
        view.update(cx, |home, cx| home.follow_bounds(window, cx));
        cx.set_global(LiveHome(view.downgrade()));
        cx.new(|cx| Root::new(crate::window_blur::wrap(view, cx), window, cx))
    });
    crate::bring_to_front(cx);
}

/// How Home's window last was, kept after it closes for the next Home.
struct HomeBounds(WindowBounds);

impl Global for HomeBounds {}

pub(super) fn remember_home_bounds(bounds: WindowBounds, cx: &mut App) {
    cx.set_global(HomeBounds(bounds));
}

/// The size a maximized Home restores to: `wanted`, unless that covers
/// (nearly) all of `area`, as a window that was never anything but
/// maximized does, where restoring would look like nothing happened. Then
/// a normal window, four fifths of the area (never under `min`), centred.
fn restore_bounds(wanted: Bounds<Pixels>, area: Bounds<Pixels>, min: (f32, f32)) -> Bounds<Pixels> {
    let full =
        wanted.size.width >= area.size.width * 0.9 || wanted.size.height >= area.size.height * 0.9;
    if !full {
        return wanted;
    }
    let fit = |share: Pixels, least: f32, most: Pixels| share.max(px(least)).min(most);
    let size = gpui_kit::size(
        fit(area.size.width * 0.8, min.0, area.size.width),
        fit(area.size.height * 0.8, min.1, area.size.height),
    );
    Bounds::new(
        point(
            area.center().x - size.width / 2.0,
            area.center().y - size.height / 2.0,
        ),
        size,
    )
}

/// The Home window last opened, while it is still open.
struct LiveHome(WeakEntity<HomeWindow>);

impl Global for LiveHome {}

/// A place file the OS asked this running app to open (Finder, `open -a`):
/// from Home as if picked there, so Home closes behind it, else in a new
/// editor window as File › Open does.
pub(crate) fn open_document(path: std::path::PathBuf, cx: &mut App) {
    let home = cx
        .try_global::<LiveHome>()
        .and_then(|live| live.0.upgrade());
    if let Some(home) = home {
        home.update(cx, |home, cx| home.open_path_later(path, cx));
        return;
    }
    if let Err(message) = crate::open_place(&path, cx) {
        eprintln!("rbxstudio: {message}");
    }
}

/// The editor's game picker (1040×720, resizable down to 760×520): Home's
/// My Games, where picking a game, or adding one by place ID or link, hands
/// it to `on_pick` and closes the picker. A `shell` adds New experience,
/// for picking where to publish, following that editor's Roblox sign-in.
pub(crate) fn open_game_picker(
    on_pick: impl Fn(rbx_cloud::Experience, Option<String>, &mut App) + 'static,
    shell: Option<WeakEntity<crate::shell::Shell>>,
    cx: &mut App,
) -> Option<WindowHandle<Root>> {
    let options = options(
        t!("launcher-link-title"),
        (1040., 720.),
        Some((760., 520.)),
        cx,
    );
    cx.open_window(options, move |window, cx| {
        let view = cx.new(|cx| HomeWindow::picker(Rc::new(on_pick), shell, window, cx));
        cx.new(|cx| Root::new(crate::window_blur::wrap(view, cx), window, cx))
    })
    .ok()
}

/// Roblox publishing (760×720, height resizable), over Home. `on_change`
/// runs after the key was replaced or removed, so Home can reload.
pub(crate) fn open_publishing(on_change: impl Fn(&mut App) + 'static, cx: &mut App) {
    let options = options(
        t!("launcher-publishing-title"),
        (760., 720.),
        Some((760., 520.)),
        cx,
    );
    let on_change = Rc::new(on_change);
    let _ = cx.open_window(options, move |window, cx| {
        let view = cx.new(|cx| publishing::Publishing::new(on_change, window, cx));
        cx.new(|cx| Root::new(crate::window_blur::wrap(view, cx), window, cx))
    });
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use gpui_kit::{AnyWindowHandle, AppContext, EmptyView, TestAppContext, WindowOptions};

    use gpui_kit::{point, px, size, Bounds};

    use super::{open_wizard, restore_bounds, setup::SetupPlan};

    /// 1920x1080 at 125 %, under the taskbar.
    fn laptop() -> Bounds<gpui_kit::Pixels> {
        Bounds::new(point(px(0.), px(0.)), size(px(1536.), px(824.)))
    }

    #[test]
    fn a_home_maximized_from_the_start_restores_to_a_smaller_window() {
        let area = laptop();
        let restored = restore_bounds(area, area, (1100., 700.));
        assert_eq!(restored.size, size(px(1228.8), px(700.)));
        assert_eq!(restored.center(), area.center());
    }

    #[test]
    fn a_home_that_was_resized_restores_to_that_size() {
        let wanted = Bounds::new(point(px(40.), px(30.)), size(px(1200.), px(720.)));
        assert_eq!(restore_bounds(wanted, laptop(), (1100., 700.)), wanted);
    }

    #[gpui_kit::test]
    fn standalone_wizard_keeps_the_app_alive_after_home_closes(cx: &mut TestAppContext) {
        let wizard = cx.update(|cx| {
            gpui_kit::init(cx);
            let home = cx
                .open_window(WindowOptions::default(), |window, cx| {
                    crate::mark_primary(window, cx);
                    cx.new(|_| EmptyView)
                })
                .unwrap();
            let wizard = open_wizard(
                Rc::new(RefCell::new(None)),
                SetupPlan::KEY_ONLY,
                None,
                false,
                cx,
            )
            .unwrap();
            home.update(cx, |_, window, _| window.remove_window())
                .unwrap();
            AnyWindowHandle::from(wizard).window_id()
        });
        cx.read(|cx| {
            let windows = &cx.global::<crate::PrimaryWindows>().0;
            assert!(windows.contains(&wizard));
            assert_eq!(windows.len(), 1);
        });
    }
}
