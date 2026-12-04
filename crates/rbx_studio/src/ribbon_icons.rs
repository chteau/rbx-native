//! The ribbon's and toolbars' full-colour icon set: this project's own
//! drawings in `assets/icons/ribbon`, one per Lucide name the ribbon uses,
//! two-tone on a 24px grid. The Roblox Studio themes turn it on, and
//! Settings › Appearance › Icon style turns it on or off for any theme.
//!
//! GPUI's `svg()` paints one flat colour, so these go through the same
//! resvg rasterizer as the Explorer's class icons (`class_icons`). The
//! drawings' neutral greys are placeholder colours swapped for the active
//! ground's before rasterizing, so one file serves dark and light themes.
//! A name with no drawing, or the outline style, stays a Lucide glyph.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, LazyLock, RwLock};

use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, ThemeMode};
use gpui_kit::{img, AnyElement, IntoElement, Pixels, RenderImage, Styled as _};

#[derive(rust_embed::RustEmbed)]
#[folder = "$CARGO_MANIFEST_DIR/../../assets/icons/ribbon"]
struct Drawings;

/// Which ribbon icons to draw: the theme's choice, or the user's over it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum IconStyle {
    #[default]
    Theme,
    Outline,
    Colour,
}

impl IconStyle {
    pub(crate) const ALL: [IconStyle; 3] =
        [IconStyle::Theme, IconStyle::Outline, IconStyle::Colour];

    pub(crate) fn label(self) -> &'static str {
        match self {
            IconStyle::Theme => t!("misc3-icon-style-theme"),
            IconStyle::Outline => t!("misc3-icon-style-outline"),
            IconStyle::Colour => t!("misc3-icon-style-colour"),
        }
    }

    /// `appearance.json`'s spelling; [`IconStyle::Theme`] is the key left out.
    pub(crate) fn key(self) -> Option<&'static str> {
        match self {
            IconStyle::Theme => None,
            IconStyle::Outline => Some("outline"),
            IconStyle::Colour => Some("colour"),
        }
    }

    pub(crate) fn from_key(key: &str) -> Option<Self> {
        match key {
            "outline" => Some(IconStyle::Outline),
            "colour" | "color" => Some(IconStyle::Colour),
            _ => None,
        }
    }
}

static CHOICE: AtomicU8 = AtomicU8::new(0);

pub(crate) fn set_choice(style: IconStyle) {
    CHOICE.store(style as u8, Ordering::Relaxed);
}

pub(crate) fn choice() -> IconStyle {
    match CHOICE.load(Ordering::Relaxed) {
        1 => IconStyle::Outline,
        2 => IconStyle::Colour,
        _ => IconStyle::Theme,
    }
}

/// Whether the ribbon draws the colour set right now.
pub(crate) fn colour() -> bool {
    match choice() {
        IconStyle::Theme => crate::theme::active().effects.colour_icons,
        IconStyle::Outline => false,
        IconStyle::Colour => true,
    }
}

/// `icon` at `size`: the colour drawing when the colour set is on and has
/// one, the Lucide glyph otherwise (which takes the text colour around it).
pub(crate) fn glyph(icon: IconName, size: Pixels) -> AnyElement {
    match colour_image(icon, size) {
        Some(image) => img(image).size(size).into_any_element(),
        None => Icon::new(icon).size(size).into_any_element(),
    }
}

/// [`glyph`] filling its parent, for a box that grows on hover; `size` is
/// the box's resting size, what the drawing is rasterized for.
pub(crate) fn fill(icon: IconName, size: Pixels) -> AnyElement {
    match colour_image(icon, size) {
        Some(image) => img(image).size_full().into_any_element(),
        None => Icon::new(icon).size_full().into_any_element(),
    }
}

fn colour_image(icon: IconName, size: Pixels) -> Option<Arc<RenderImage>> {
    if !colour() {
        return None;
    }
    // Twice the box: a clean halving on a 1x screen, one to one on a 2x one.
    let side = (f32::from(size) * 2.).round().clamp(16., 128.) as u32;
    let dark = crate::theme::active().mode == ThemeMode::Dark;
    let key = (icon, dark, side);
    if let Some(hit) = CACHE.read().ok().and_then(|cache| cache.get(&key).cloned()) {
        return hit;
    }
    let image = drawing(icon)
        .and_then(|svg| crate::class_icons::rasterize_at(recolour(&svg, dark).as_bytes(), side));
    if let Ok(mut cache) = CACHE.write() {
        cache.insert(key, image.clone());
    }
    image
}

/// Every rasterized drawing, misses too; bounded by names x grounds x the
/// handful of sizes the ribbon uses.
type Cache = HashMap<(IconName, bool, u32), Option<Arc<RenderImage>>>;
static CACHE: LazyLock<RwLock<Cache>> = LazyLock::new(|| RwLock::new(HashMap::new()));

/// The drawing's file stem: the Lucide name in kebab case, digits split
/// off (`Move3d` is `move-3d`), as Lucide names its own files. A few names
/// share a drawing with their numbered twin.
pub(crate) fn slug(icon: IconName) -> String {
    slug_of(&format!("{icon:?}"))
}

fn slug_of(name: &str) -> String {
    let name = match name {
        "Undo" => "Undo2",
        "Redo" => "Redo2",
        "Trash2" => "Trash",
        other => other,
    };
    let mut slug = String::with_capacity(name.len() + 4);
    let mut previous: Option<char> = None;
    for c in name.chars() {
        let boundary = match previous {
            Some(p) => {
                (c.is_ascii_uppercase() && !p.is_ascii_uppercase())
                    || (c.is_ascii_digit() && !p.is_ascii_digit())
            }
            None => false,
        };
        if boundary {
            slug.push('-');
        }
        slug.push(c.to_ascii_lowercase());
        previous = Some(c);
    }
    slug
}

fn drawing(icon: IconName) -> Option<String> {
    let file = Drawings::get(&format!("{}.svg", slug(icon)))?;
    String::from_utf8(file.data.into_owned()).ok()
}

/// The drawings' neutral placeholders and what they become on a dark and on
/// a light ground: light greys that read on Studio's #191A1F, darker ones
/// that read on white.
const NEUTRALS: [(&str, &str, &str); 5] = [
    ("#0A0A01", "#E4E6EC", "#3B3F4C"),
    ("#0A0A02", "#B9BECA", "#A3A8B5"),
    ("#0A0A03", "#8C92A2", "#7D8392"),
    ("#0A0A04", "#F1F2F6", "#FFFFFF"),
    ("#0A0A05", "#7C8296", "#5A6070"),
];

fn recolour(svg: &str, dark: bool) -> String {
    NEUTRALS
        .iter()
        .fold(svg.to_owned(), |svg, (placeholder, on_dark, on_light)| {
            svg.replace(placeholder, if dark { on_dark } else { on_light })
        })
}

#[cfg(test)]
#[path = "ribbon_icons/tests.rs"]
mod tests;
