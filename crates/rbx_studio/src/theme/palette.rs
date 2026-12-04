//! `theme.json`: parsing one, layering it over Default's, and resolving the
//! result into a [`Palette`].
//!
//! A colour is `#RRGGBB`, `#RRGGBBAA`, or a reference to another colour
//! token, `@dock`, or `@check_on/0.12` for the same colour at another
//! alpha. References resolve *after* the theme is layered over Default, so
//! a theme that only changes `dock` also changes `tile` and `chrome`, which
//! Default defines as `@dock`.

use std::collections::HashMap;
use std::path::Path;
use std::sync::LazyLock;

use gpui_kit::component::ThemeMode;
use gpui_kit::{point, px, rgb, rgba, BoxShadow, Rgba, WindowBackgroundAppearance};
use serde::Deserialize;

use super::blur;
use super::pack::{inside, MAX_IMAGE_BYTES};
use super::{Background, Effects, Fit, Fonts, Palette};

/// Sizes earlier themes had and nothing reads now (the old transform
/// cluster's square and glyph): taken quietly, so those themes still load clean.
const RETIRED_SIZES: [&str; 2] = ["ribbon_cluster", "ribbon_cluster_icon"];

pub(super) const DEFAULT_THEME_JSON: &str =
    include_str!("../../../../assets/themes/default/theme.json");

/// Far past any real chain; what stops `a: @b, b: @a` looping.
const MAX_REFERENCE_DEPTH: usize = 16;

/// A size is a pixel length before the UI scale. Beyond this it is a typo,
/// and one that would lay the window out off-screen.
const MAX_SIZE: f32 = 2000.;

const IMAGE_EXTENSIONS: [&str; 5] = ["png", "jpg", "jpeg", "webp", "gif"];

pub(super) const MAX_FONT_BYTES: u64 = 8 * 1024 * 1024;
const FONT_EXTENSIONS: [&str; 3] = ["ttf", "otf", "ttc"];
const MAX_FONT_FILES: usize = 16;
const MAX_FAMILY_CHARS: usize = 64;

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(super) struct ThemeFile {
    mode: Option<String>,
    colors: HashMap<String, String>,
    sizes: HashMap<String, f32>,
    window: Option<String>,
    background: Option<BackgroundFile>,
    hover: Option<HoverFile>,
    fonts: Option<FontsFile>,
    icons: Option<String>,
}

#[derive(Debug, Deserialize)]
struct FontsFile {
    #[serde(default)]
    ui: Option<String>,
    #[serde(default)]
    mono: Option<String>,
    #[serde(default)]
    files: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct BackgroundFile {
    image: String,
    #[serde(default = "opaque")]
    opacity: f32,
    #[serde(default)]
    fit: Option<String>,
    #[serde(default)]
    layer: Option<String>,
    #[serde(default)]
    blur: f32,
}

fn opaque() -> f32 {
    1.
}

#[derive(Debug, Deserialize)]
struct HoverFile {
    glow: Option<String>,
    #[serde(default = "glow_radius")]
    glow_radius: f32,
}

fn glow_radius() -> f32 {
    8.
}

static DEFAULT_FILE: LazyLock<ThemeFile> = LazyLock::new(|| {
    serde_json::from_str(DEFAULT_THEME_JSON)
        .expect("assets/themes/default/theme.json is valid theme JSON")
});

static BUILTIN: LazyLock<Palette> = LazyLock::new(|| {
    let (palette, warnings) = build(None, None).expect("assets/themes/default/theme.json resolves");
    debug_assert!(warnings.is_empty(), "{warnings:?}");
    palette
});

impl Palette {
    /// Default's palette: the editor's own look.
    pub(crate) fn builtin() -> &'static Palette {
        &BUILTIN
    }
}

pub(super) fn parse(json: &str) -> Result<ThemeFile, String> {
    serde_json::from_str(json).map_err(|err| format!("theme.json: {err}"))
}

/// `theme` layered over Default, with its effects' paths resolved against
/// `dir`. A token Default does not have is skipped and named in the
/// warnings, a theme written for a newer editor should still load, but a
/// value that does not parse is an error: guessing a colour is worse than
/// saying which one is wrong.
pub(super) fn build(
    theme: Option<&ThemeFile>,
    dir: Option<&Path>,
) -> Result<(Palette, Vec<String>), String> {
    let base = &*DEFAULT_FILE;
    let mut warnings = Vec::new();

    let mut raw_colors = base.colors.clone();
    let mut sizes = base.sizes.clone();
    if let Some(theme) = theme {
        for (name, value) in &theme.colors {
            match raw_colors.get_mut(name) {
                Some(slot) => *slot = value.clone(),
                None => warnings.push(t!("theme-unknown-colour", name = format!("{name:?}"))),
            }
        }
        for (name, value) in &theme.sizes {
            if !(0.0..=MAX_SIZE).contains(value) {
                return Err(t!(
                    "theme-size-outside",
                    name = format!("{name:?}"),
                    value = value,
                    max = MAX_SIZE
                ));
            }
            match sizes.get_mut(name) {
                Some(slot) => *slot = *value,
                None if RETIRED_SIZES.contains(&name.as_str()) => {}
                None => warnings.push(t!("theme-unknown-size", name = format!("{name:?}"))),
            }
        }
    }

    // Sorted, so a theme with several mistakes is always told about the
    // same one first.
    let mut names: Vec<&String> = raw_colors.keys().collect();
    names.sort();
    let colors = names
        .into_iter()
        .map(|name| {
            let value = resolve(&raw_colors[name], &raw_colors, 0).map_err(|err| {
                t!(
                    "theme-colour-error",
                    name = format!("{name:?}"),
                    error = err
                )
            })?;
            Ok((name.clone(), value))
        })
        .collect::<Result<HashMap<_, _>, String>>()?;

    let mut effects = match theme {
        Some(theme) => effects(theme, dir, &raw_colors)?,
        None => Effects::default(),
    };
    effects.colour_icons = match theme
        .and_then(|theme| theme.icons.as_deref())
        .map(str::trim)
    {
        None | Some("outline") => false,
        Some("colour" | "color") => true,
        Some(other) => return Err(t!("theme-icons-invalid", value = format!("{other:?}"))),
    };
    let mode = match theme.and_then(|theme| theme.mode.as_deref()).map(str::trim) {
        None | Some("dark") => ThemeMode::Dark,
        Some("light") => ThemeMode::Light,
        Some(other) => return Err(t!("theme-mode-invalid", value = format!("{other:?}"))),
    };
    Ok((
        Palette {
            mode,
            colors,
            sizes,
            effects,
        },
        warnings,
    ))
}

fn resolve(value: &str, raw: &HashMap<String, String>, depth: usize) -> Result<Rgba, String> {
    let value = value.trim();
    let Some(reference) = value.strip_prefix('@') else {
        return hex(value).ok_or_else(|| t!("theme-not-hex", value = format!("{value:?}")));
    };
    if depth >= MAX_REFERENCE_DEPTH {
        return Err(t!("theme-reference-loop", value = format!("{value:?}")));
    }
    let (name, alpha) = match reference.split_once('/') {
        Some((name, alpha)) => (name, Some(alpha)),
        None => (reference, None),
    };
    let target = raw
        .get(name)
        .ok_or_else(|| t!("theme-not-colour-token", name = name))?;
    let color = resolve(target, raw, depth + 1).map_err(|err| format!("@{name}: {err}"))?;
    match alpha {
        // Parsed as `f32` straight from the text, as a Rust `0.12` literal
        // is, so Default's `@check_on/0.12` is bit-identical to the
        // `Rgba { a: 0.12, .. }` it replaced.
        Some(alpha) => match alpha.trim().parse::<f32>() {
            Ok(a) if (0.0..=1.0).contains(&a) => Ok(Rgba { a, ..color }),
            _ => Err(t!("theme-alpha-invalid", alpha = format!("{alpha:?}"))),
        },
        None => Ok(color),
    }
}

/// Through `rgb`/`rgba` themselves, so a hex string lands on exactly the
/// floats the Rust literal it replaced did.
fn hex(value: &str) -> Option<Rgba> {
    let digits = value.strip_prefix('#')?;
    if !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let bits = u32::from_str_radix(digits, 16).ok()?;
    match digits.len() {
        6 => Some(rgb(bits)),
        8 => Some(rgba(bits)),
        _ => None,
    }
}

fn effects(
    theme: &ThemeFile,
    dir: Option<&Path>,
    raw: &HashMap<String, String>,
) -> Result<Effects, String> {
    let window = match theme.window.as_deref().map(str::trim) {
        None | Some("opaque") => WindowBackgroundAppearance::Opaque,
        Some("transparent") => WindowBackgroundAppearance::Transparent,
        Some("blurred") => WindowBackgroundAppearance::Blurred,
        Some(other) => return Err(t!("theme-window-invalid", value = format!("{other:?}"))),
    };

    let background = match &theme.background {
        Some(background) => Some(self::background(background, dir)?),
        None => None,
    };

    let hover_glow = match &theme.hover {
        Some(HoverFile {
            glow: Some(glow),
            glow_radius,
        }) => {
            let color =
                resolve(glow, raw, 0).map_err(|err| t!("theme-hover-glow-error", error = err))?;
            if !(0.0..=64.0).contains(glow_radius) {
                return Err(t!("theme-glow-radius-outside", radius = glow_radius));
            }
            Some(BoxShadow {
                color: color.into(),
                offset: point(px(0.), px(0.)),
                blur_radius: px(*glow_radius),
                spread_radius: px(0.),
                inset: false,
            })
        }
        _ => None,
    };

    Ok(Effects {
        window,
        background,
        hover_glow,
        fonts: fonts(theme.fonts.as_ref(), dir)?,
        colour_icons: false,
    })
}

fn family(field: &str, value: &Option<String>) -> Result<Option<String>, String> {
    let Some(value) = value else { return Ok(None) };
    let name = value.trim();
    if name.is_empty() || name.chars().count() > MAX_FAMILY_CHARS {
        return Err(t!(
            "theme-font-family-length",
            field = field,
            max = MAX_FAMILY_CHARS
        ));
    }
    Ok(Some(name.to_string()))
}

fn fonts(file: Option<&FontsFile>, dir: Option<&Path>) -> Result<Fonts, String> {
    let Some(file) = file else {
        return Ok(Fonts::default());
    };
    let ui = family("ui", &file.ui)?;
    let mono = family("mono", &file.mono)?;
    if file.files.len() > MAX_FONT_FILES {
        return Err(t!(
            "theme-fonts-too-many",
            count = file.files.len(),
            max = MAX_FONT_FILES
        ));
    }
    let mut files = Vec::new();
    for name in &file.files {
        let dir = dir.ok_or(t!("theme-fonts-need-folder"))?;
        let path = inside(dir, name)
            .ok_or_else(|| t!("theme-font-outside", name = format!("{name:?}")))?;
        let extension = path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_lowercase)
            .unwrap_or_default();
        if !FONT_EXTENSIONS.contains(&extension.as_str()) {
            return Err(t!(
                "theme-font-extension",
                name = format!("{name:?}"),
                extensions = format!("{FONT_EXTENSIONS:?}")
            ));
        }
        let meta = std::fs::metadata(&path)
            .map_err(|err| t!("theme-font-error", name = format!("{name:?}"), error = err))?;
        if !meta.is_file() || meta.len() > MAX_FONT_BYTES {
            return Err(t!(
                "theme-font-too-big",
                name = format!("{name:?}"),
                max = MAX_FONT_BYTES / (1024 * 1024)
            ));
        }
        files.push(path);
    }
    Ok(Fonts { ui, mono, files })
}

fn background(file: &BackgroundFile, dir: Option<&Path>) -> Result<Background, String> {
    let dir = dir.ok_or(t!("theme-background-need-folder"))?;
    let image_name = || format!("{:?}", file.image);
    let path = inside(dir, &file.image)
        .ok_or_else(|| t!("theme-background-outside", image = image_name()))?;
    let extension = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_lowercase)
        .unwrap_or_default();
    if !IMAGE_EXTENSIONS.contains(&extension.as_str()) {
        return Err(t!(
            "theme-background-extension",
            image = image_name(),
            extensions = format!("{IMAGE_EXTENSIONS:?}")
        ));
    }
    let meta = std::fs::metadata(&path)
        .map_err(|err| t!("theme-background-error", image = image_name(), error = err))?;
    if !meta.is_file() || meta.len() > MAX_IMAGE_BYTES {
        return Err(t!(
            "theme-background-too-big",
            image = image_name(),
            max = MAX_IMAGE_BYTES / (1024 * 1024)
        ));
    }
    // Only the header is read: enough to turn a file that isn't an image
    // into the same clear refusal as a missing one, instead of a theme that
    // applies with nothing painted where its image should be.
    image::image_dimensions(&path).map_err(|err| {
        t!(
            "theme-background-unreadable",
            image = image_name(),
            error = err
        )
    })?;
    if !(0.0..=1.0).contains(&file.opacity) {
        return Err(t!("theme-background-opacity", opacity = file.opacity));
    }
    let fit = match file.fit.as_deref() {
        None | Some("cover") => Fit::Cover,
        Some("contain") => Fit::Contain,
        Some("fill") => Fit::Fill,
        Some(other) => return Err(t!("theme-background-fit", value = format!("{other:?}"))),
    };
    let over = match file.layer.as_deref() {
        None | Some("behind") => false,
        Some("over") => true,
        Some(other) => return Err(t!("theme-background-layer", value = format!("{other:?}"))),
    };
    if !(0.0..=64.0).contains(&file.blur) {
        return Err(t!("theme-background-blur", blur = file.blur));
    }
    // A blur that cannot be made (undecodable image, unwritable cache)
    // costs only the frosting: the sharp image still paints.
    let path = match blur::cache_dir() {
        Some(cache) if file.blur > 0. => blur::blurred(&path, file.blur, &cache).unwrap_or(path),
        _ => path,
    };
    Ok(Background {
        path,
        opacity: file.opacity,
        fit,
        over,
    })
}

/// Every colour and size token name Default defines, for tests elsewhere.
#[cfg(test)]
pub(super) fn default_names() -> (Vec<String>, Vec<String>) {
    (
        DEFAULT_FILE.colors.keys().cloned().collect(),
        DEFAULT_FILE.sizes.keys().cloned().collect(),
    )
}

#[cfg(test)]
#[path = "fonts_tests.rs"]
mod fonts_tests;
