//! The Android launch: what [`crate::run_desktop`] does inside its `run`
//! callback, minus what a host-driven app cannot have. No command line, no
//! splash window and no updater; the host (`crates/rbx_android`) builds the
//! GPUI application on its render thread and already holds the one surface
//! every window draws on.

pub mod gpu_choice;
pub(crate) mod layout;
pub mod orientation;
mod platform;
pub mod touch;

pub use orientation::Orientation;
pub(crate) use platform::{
    install_apk, last_exit, on_unmetered, request_orientation, thermal_status,
};
pub use platform::{
    reapply_orientation, set_apk_installer, set_last_exit, set_network, set_orienter,
    set_thermal_status, unknown_sources_hint,
};

use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::App;

use crate::{
    beta, class_icons, crash_log, i18n, key_store, launcher, live_dump, menu_bar, packs,
    ribbon_icons, scale, shell, theme, themed, workspace_view, EditorBoot, Settings,
};

/// Called once, from the host's launch closure, with the application alive.
pub fn boot(cx: &mut App) {
    crash_log::init();
    beta::init();
    // Before Home opens: the manifest starts the app sideways, and a saved
    // Portrait or Auto turns it now rather than after the first screen.
    request_orientation(layout::Prefs::load().orientation);
    let settings = Settings::load();
    // Finger-sized targets everywhere the desktop's controls show (Home,
    // Settings, the editor's own), unless turned off in Settings.
    crate::tokens::set_large_targets(settings.large_targets);
    rbx_net::set_forced(settings.offline);
    live_dump::startup();
    crash_log::start_session();
    crate::updater::startup();
    rbx_viewer::prefer_level(settings.quality);
    rbx_viewer::set_texture_cap(settings.performance.texture_cap.side());
    theme::effects::init(settings.performance.ui_effects);
    std::thread::spawn(|| {
        if let Ok(cache) = rbx_assets::AssetCache::new(None) {
            cache.trim_to_default();
        }
    });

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

    gpui_kit::init(cx);
    gpu_choice::start_probe(cx);
    touch::install(crate::shell::deliver_gesture, cx);
    // The launch's update check ends on its own thread: redraw once it has,
    // so a downloaded APK's Install prompt shows without waiting for a tap.
    cx.spawn(async move |cx| {
        while crate::updater::running() {
            cx.background_executor()
                .timer(std::time::Duration::from_secs(2))
                .await;
        }
        cx.refresh();
    })
    .detach();
    crate::install_fonts(cx);
    theme::startup(&theme, &overrides, cx);
    scale::install(cx);
    shell::install_key_bindings(cx);
    shell::install_text_box_keys(cx);
    workspace_view::install_key_bindings(cx);
    menu_bar::install_key_bindings(cx);

    let boot = EditorBoot {
        settings,
        launch: Default::default(),
        user,
    };
    // The key goes into `rbx_cloud` before Home reads it, as on the desktop;
    // the host's store is a file in the app's private storage, so this
    // answers at once.
    cx.spawn(async move |cx| {
        key_store::restore_at_startup(cx).await;
        cx.update(|cx| launcher::open_home(Rc::new(RefCell::new(Some(boot))), cx));
    })
    .detach();
}

/// Whether Android's exit reason for the last run says it ended on purpose
/// rather than crashed (see [`gpu_choice::Exit`]).
pub(crate) fn exit_was_clean(reason: i32) -> bool {
    gpu_choice::Exit::from_reason(reason) == gpu_choice::Exit::Clean
}
