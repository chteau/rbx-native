//! The UI effects switch (Viewport › Performance): with it off the theme
//! gives up what costs a slow GPU the most for the least, the see-through
//! or blurred window, the background image, the hover glow and the blur of
//! the drop shadows under menus, and keeps every colour.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, RwLock};

use gpui_kit::{App, WindowBackgroundAppearance};

use super::Palette;

static ON: AtomicBool = AtomicBool::new(true);

/// The palette as the theme drew it, effects and all, so switching them
/// back on needs no reload.
static CHOSEN: LazyLock<RwLock<Option<Palette>>> = LazyLock::new(|| RwLock::new(None));

pub(crate) fn enabled() -> bool {
    ON.load(Ordering::Relaxed)
}

/// Before the first window: the saved setting.
pub(crate) fn init(on: bool) {
    ON.store(on, Ordering::Relaxed);
}

pub(crate) fn set(on: bool, cx: &mut App) {
    if ON.swap(on, Ordering::Relaxed) == on {
        return;
    }
    let chosen = CHOSEN
        .read()
        .map(|chosen| chosen.clone())
        .unwrap_or_else(|poisoned| poisoned.into_inner().clone());
    if let Some(palette) = chosen {
        super::set_active(palette);
    }
    let appearance = super::active().effects.window;
    cx.defer(move |cx| {
        for handle in cx.windows() {
            let _ = handle.update(cx, |_, window, _| {
                window.set_background_appearance(appearance);
                crate::window_blur::sync_hint(window);
            });
        }
        cx.refresh_windows();
    });
}

/// What [`super::set_active`] puts on screen for `palette`.
pub(super) fn applied(palette: Palette) -> Palette {
    match CHOSEN.write() {
        Ok(mut chosen) => *chosen = Some(palette.clone()),
        Err(poisoned) => *poisoned.into_inner() = Some(palette.clone()),
    }
    if enabled() {
        palette
    } else {
        flattened(palette)
    }
}

fn flattened(mut palette: Palette) -> Palette {
    palette.effects.window = WindowBackgroundAppearance::Opaque;
    palette.effects.background = None;
    palette.effects.hover_glow = None;
    palette
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat_keeps_the_colours_and_drops_the_effects() {
        let mut palette = Palette::builtin().clone();
        palette.effects.window = WindowBackgroundAppearance::Blurred;
        palette.effects.hover_glow = Some(gpui_kit::BoxShadow {
            color: gpui_kit::black(),
            offset: gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(0.)),
            blur_radius: gpui_kit::px(8.),
            spread_radius: gpui_kit::px(0.),
            inset: false,
        });
        let flat = flattened(palette.clone());
        assert_eq!(flat.effects.window, WindowBackgroundAppearance::Opaque);
        assert!(flat.effects.hover_glow.is_none() && flat.effects.background.is_none());
        assert_eq!(flat.colors, palette.colors);
        assert_eq!(flat.mode, palette.mode);
    }
}
