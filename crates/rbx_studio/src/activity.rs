//! The session log's record of what was done in the editor: commands run
//! (from a menu, a shortcut or the ribbon), windows opened and closed, Play
//! and Local Run starting and ending. One `info:` line each, so a report
//! that says "I clicked X and nothing happened" has X in its log. Nothing
//! per frame or per pointer move: only what a person did on purpose.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt::Display;

use gpui_kit::component::Root;
use gpui_kit::{App, EntityId, WindowId};

thread_local! {
    /// Each window content view's type, by entity, as `window_blur::wrap`
    /// saw it go into a window.
    static VIEWS: RefCell<HashMap<EntityId, &'static str>> = RefCell::new(HashMap::new());
    /// The windows open now, by what they show.
    static WINDOWS: RefCell<HashMap<WindowId, &'static str>> = RefCell::new(HashMap::new());
}

/// One line in the session log.
pub(crate) fn info(what: impl Display) {
    eprintln!("info: {what}");
}

/// Remembers which view `id` is, for the window it is about to fill.
pub(crate) fn name_view<V>(id: EntityId) {
    VIEWS.with(|views| {
        views
            .borrow_mut()
            .insert(id, window_name(std::any::type_name::<V>()))
    });
}

/// Leaves the window `id` fills out of the log (a hidden one).
pub(crate) fn unnamed(id: EntityId) {
    VIEWS.with(|views| views.borrow_mut().remove(&id));
}

/// Logs every window as it opens and closes.
pub(crate) fn track_windows(cx: &mut App) {
    cx.observe_new(|root: &mut Root, window, cx| {
        let Some(window) = window else {
            return;
        };
        let content = crate::window_blur::content(root.view(), cx).entity_id();
        let Some(name) = VIEWS.with(|views| views.borrow_mut().remove(&content)) else {
            return;
        };
        WINDOWS.with(|windows| {
            windows
                .borrow_mut()
                .insert(window.window_handle().window_id(), name)
        });
        info(format_args!("window opened: {name}"));
    })
    .detach();
    cx.on_window_closed(|_, id| {
        if let Some(name) = WINDOWS.with(|windows| windows.borrow_mut().remove(&id)) {
            info(format_args!("window closed: {name}"));
        }
    })
    .detach();
}

/// `rbxstudio::shell::game_settings::GameSettingsWindow` → `GameSettings`.
fn window_name(type_name: &'static str) -> &'static str {
    let last = type_name.rsplit("::").next().unwrap_or(type_name);
    match last {
        "Shell" => "Editor",
        "Loading" | "SettingsWindow" => "Settings",
        "HomeWindow" => "Home",
        "GameWorkspace" => "Game",
        other => other.strip_suffix("Window").unwrap_or(other),
    }
}

#[cfg(test)]
mod tests {
    use super::window_name;

    #[test]
    fn windows_read_as_their_names() {
        assert_eq!(window_name("rbxstudio::shell::Shell"), "Editor");
        assert_eq!(
            window_name("rbxstudio::shell::settings_window::open::Loading"),
            "Settings"
        );
        assert_eq!(
            window_name("rbxstudio::shell::datastores::DataStoresWindow"),
            "DataStores"
        );
        assert_eq!(
            window_name("rbxstudio::shell::ugc::fitting::FittingWindow"),
            "Fitting"
        );
    }
}
