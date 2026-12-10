//! Themes: the editor's whole look as data. A theme is a folder with a
//! `manifest.json` (who made it, what it is, a preview), and optionally a
//! `theme.json` (the palette, the size/type scale, window and hover
//! effects, a background image), a `widgets.json` (a GPUI Kit `ThemeSet` for
//! the toolkit's own widgets) and an `icons/` folder (an icon pack).
//!
//! The editor's own look is the built-in `Default` theme, shipped in
//! `assets/themes/default` and embedded. Its `theme.json` holds *every*
//! token, which makes it both the source of truth `tokens` reads and the
//! template a theme author copies. Every other theme is layered over it:
//! whatever a theme leaves out is Default's, so a theme that recolours one
//! accent is a valid theme, and a theme without icons draws Default's.
//! Light and High contrast are built in the same way, embedded beside it.
//! The Appearance page lists every theme, built in or installed, as a card.
//!
//! `tokens` reads the active [`Palette`] on every call through [`color`] and
//! [`size`]. It is process-wide state for the same reason `tokens`' UI scale
//! is: the readers are styling callbacks with no `App` to hand.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, RwLock};

use gpui_kit::component::ThemeMode;
use gpui_kit::{BoxShadow, ObjectFit, Rgba, WindowBackgroundAppearance};

mod apply;
mod blur;
pub(crate) mod effects;
mod github;
mod overrides;
mod pack;
mod palette;
mod watch;

pub(crate) use apply::{apply, startup};
pub(crate) use github::{install, label as install_label, Progress, Source};
pub(crate) use overrides::Overrides;
pub(crate) use pack::{
    installed, is_reserved, preview, themes_dir, uninstall, unlisted, Manifest, ThemePack,
};
pub(crate) use watch::{fingerprint, Watch, POLL_INTERVAL};

/// The folder name, and `appearance.json` value, of the built-in theme. No
/// installed theme may take it, which is what makes Default impossible to
/// uninstall or shadow.
pub(crate) const DEFAULT_ID: &str = "default";

/// The other built-in themes, embedded like Default and reserved the
/// same way (see `pack::is_reserved`): layered over Default like any
/// other theme, shipped in `assets/themes/<id>`.
pub(crate) const LIGHT_ID: &str = "light";
pub(crate) const HIGH_CONTRAST_ID: &str = "high-contrast";
/// Roblox Studio's own dark palette, dumped colour for colour from the
/// documented `Settings().Studio.Theme:GetColor` API (see
/// `assets/themes/roblox-studio-dark`).
pub(crate) const ROBLOX_STUDIO_DARK_ID: &str = "roblox-studio-dark";
/// Its light twin, dumped the same way with Studio set to Light.
pub(crate) const ROBLOX_STUDIO_LIGHT_ID: &str = "roblox-studio-light";

/// Everything a theme decides, resolved: every token has a value, every
/// `@reference` has been followed, every path points inside the theme.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Palette {
    /// Which of the toolkit's modes the theme is drawn in: its widgets,
    /// its syntax colours, and which of the kit's two icon variants suits it.
    pub(crate) mode: ThemeMode,
    colors: HashMap<String, Rgba>,
    sizes: HashMap<String, f32>,
    pub(crate) effects: Effects,
}

/// What a theme can do beyond recolouring and resizing.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Effects {
    /// Transparent and blurred windows only show the desktop through
    /// surfaces the theme also gave some transparency; who blurs, and where
    /// nobody can, is `window_blur`'s business.
    pub(crate) window: WindowBackgroundAppearance,
    pub(crate) background: Option<Background>,
    /// Added to every hover state the chrome draws, on top of its fill.
    pub(crate) hover_glow: Option<BoxShadow>,
    pub(crate) fonts: Fonts,
    /// `"icons": "colour"`: the ribbon draws `ribbon_icons`' colour set
    /// unless the user picked a style of their own.
    pub(crate) colour_icons: bool,
}

/// The families a theme sets, and the font files it ships for them.
/// `theme.json`'s `"fonts": { "ui": "Inter", "mono": "Fira Code",
/// "files": ["fonts/Inter-Regular.ttf", ...] }`.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Fonts {
    /// The interface's family; `None` keeps `tokens::FONT_FAMILY_UI`.
    pub(crate) ui: Option<String>,
    /// The code family; `None` keeps `tokens::FONT_FAMILY_MONO`.
    pub(crate) mono: Option<String>,
    /// TTF, OTF or TTC files inside the theme folder, each checked to be
    /// there and under `palette::MAX_FONT_BYTES`, registered with the text
    /// system before the families are named.
    pub(crate) files: Vec<PathBuf>,
}

/// An image under (or over) the whole editor window.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Background {
    pub(crate) path: PathBuf,
    pub(crate) opacity: f32,
    pub(crate) fit: Fit,
    /// `true` paints it over the chrome (it never takes a click); `false`,
    /// the default, under it, where it shows through translucent surfaces.
    pub(crate) over: bool,
}

/// How a background image fills the window, CSS's `object-fit`, minus
/// the values that leave part of the window uncovered by accident.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fit {
    Cover,
    Contain,
    Fill,
}

impl From<Fit> for ObjectFit {
    fn from(fit: Fit) -> Self {
        match fit {
            Fit::Cover => ObjectFit::Cover,
            Fit::Contain => ObjectFit::Contain,
            Fit::Fill => ObjectFit::Fill,
        }
    }
}

static ACTIVE: LazyLock<RwLock<Arc<Palette>>> =
    LazyLock::new(|| RwLock::new(Arc::new(Palette::builtin().clone())));

/// The active palette. Cheap: an `Arc` clone under an uncontended read lock.
pub(crate) fn active() -> Arc<Palette> {
    ACTIVE
        .read()
        .map(|palette| palette.clone())
        .unwrap_or_else(|poisoned| poisoned.into_inner().clone())
}

fn set_active(palette: Palette) {
    let palette = Arc::new(effects::applied(palette));
    match ACTIVE.write() {
        Ok(mut active) => *active = palette,
        Err(poisoned) => *poisoned.into_inner() = palette,
    }
}

impl Palette {
    /// One colour token of this palette, which need not be the active one.
    pub(crate) fn color(&self, name: &str) -> Rgba {
        self.colors.get(name).copied().unwrap_or_default()
    }
}

/// A colour token by name. Every name `tokens` asks for is in Default's
/// `theme.json` (its tests check both directions), and every palette is
/// built over Default, so a miss is a bug in this crate, not in a theme.
pub(crate) fn color(name: &str) -> Rgba {
    active()
        .colors
        .get(name)
        .copied()
        .unwrap_or_else(|| panic!("colour token {name:?} is missing from the default theme"))
}

/// A size token's unscaled value, in pixels, see [`color`].
pub(crate) fn size(name: &str) -> f32 {
    active()
        .sizes
        .get(name)
        .copied()
        .unwrap_or_else(|| panic!("size token {name:?} is missing from the default theme"))
}

/// The theme's hover glow, when it has one.
pub(crate) fn hover_glow() -> Option<BoxShadow> {
    active().effects.hover_glow.clone()
}

#[cfg(test)]
#[path = "theme/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "theme/studio_tests.rs"]
mod studio_tests;
