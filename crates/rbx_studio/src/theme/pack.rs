//! A theme on disk: `<config>/themes/<id>/`, read whole and validated into
//! a [`ThemePack`] before anything is applied, so a broken theme is an
//! error message and never a half-switched editor.
//!
//! ```text
//! <config>/themes/<id>/manifest.json   required: name, author, description, version; optional: preview
//! <config>/themes/<id>/theme.json      optional: colours, sizes, effects (see `palette`)
//! <config>/themes/<id>/widgets.json    optional: a GPUI Kit `ThemeSet` for the toolkit's widgets
//! <config>/themes/<id>/icons/*.svg     optional: an icon pack (see `packs::IconOverlay`)
//! ```
//!
//! A plain `<config>/themes/<id>.json`: the widgets-only theme file this
//! editor read before theme folders existed, still loads, as a theme with
//! only a `widgets.json`.

use std::fs;
use std::path::{Component, Path, PathBuf};

use gpui_kit::component::{ThemeConfig, ThemeMode, ThemeSet};
use gpui_kit::Rgba;
use serde::Deserialize;

use super::palette;
use super::{
    Palette, DEFAULT_ID, HIGH_CONTRAST_ID, LIGHT_ID, ROBLOX_STUDIO_DARK_ID, ROBLOX_STUDIO_LIGHT_ID,
};
use crate::packs::{is_plain_name, IconOverlay};
use crate::settings::default_config_dir;

/// A preview or background image; a 4K PNG screenshot is well under this.
pub(crate) const MAX_IMAGE_BYTES: u64 = 16 * 1024 * 1024;

/// `manifest.json`, `theme.json`, `widgets.json`: a few kilobytes each.
const MAX_JSON_BYTES: u64 = 1024 * 1024;

const DEFAULT_MANIFEST_JSON: &str = include_str!("../../../../assets/themes/default/manifest.json");
const DEFAULT_WIDGETS_JSON: &str = include_str!("../../../../assets/themes/default/widgets.json");
const LIGHT_WIDGETS_JSON: &str = include_str!("../../../../assets/themes/light/widgets.json");

/// The themes shipped inside the editor besides Default, which is their
/// base: `(id, manifest.json, theme.json, widgets.json)`, in the order a
/// chooser lists them. Their ids are reserved like Default's.
const EMBEDDED: [(&str, &str, &str, &str); 4] = [
    (
        ROBLOX_STUDIO_DARK_ID,
        include_str!("../../../../assets/themes/roblox-studio-dark/manifest.json"),
        include_str!("../../../../assets/themes/roblox-studio-dark/theme.json"),
        include_str!("../../../../assets/themes/roblox-studio-dark/widgets.json"),
    ),
    (
        ROBLOX_STUDIO_LIGHT_ID,
        include_str!("../../../../assets/themes/roblox-studio-light/manifest.json"),
        include_str!("../../../../assets/themes/roblox-studio-light/theme.json"),
        include_str!("../../../../assets/themes/roblox-studio-light/widgets.json"),
    ),
    (
        HIGH_CONTRAST_ID,
        include_str!("../../../../assets/themes/high-contrast/manifest.json"),
        include_str!("../../../../assets/themes/high-contrast/theme.json"),
        include_str!("../../../../assets/themes/high-contrast/widgets.json"),
    ),
    (
        LIGHT_ID,
        include_str!("../../../../assets/themes/light/manifest.json"),
        include_str!("../../../../assets/themes/light/theme.json"),
        LIGHT_WIDGETS_JSON,
    ),
];

/// Whether `id` names a theme shipped inside the editor, which no installed
/// theme may shadow or remove.
pub(crate) fn is_reserved(id: &str) -> bool {
    id == DEFAULT_ID || EMBEDDED.iter().any(|(embedded, ..)| *embedded == id)
}

/// Who made a theme and what it is, what a theme chooser shows.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub(crate) struct Manifest {
    pub(crate) name: String,
    pub(crate) author: String,
    pub(crate) description: String,
    pub(crate) version: String,
    /// Relative to the theme folder. Empty when the theme has none: its
    /// card is then drawn from its own colours.
    #[serde(default)]
    pub(crate) preview: String,
}

impl Manifest {
    /// Every required field present and non-blank, and every field of a
    /// length a chooser can lay out.
    pub(crate) fn parse(json: &str) -> Result<Self, String> {
        let manifest: Manifest =
            serde_json::from_str(json).map_err(|err| format!("manifest.json: {err}"))?;
        for (field, value, max, required) in [
            ("name", &manifest.name, 64, true),
            ("author", &manifest.author, 64, true),
            ("description", &manifest.description, 500, true),
            ("version", &manifest.version, 32, true),
            ("preview", &manifest.preview, 256, false),
        ] {
            if required && value.trim().is_empty() {
                return Err(t!("theme-manifest-field-empty", field = field));
            }
            if value.chars().count() > max {
                return Err(t!("theme-manifest-field-long", field = field, max = max));
            }
        }
        Ok(manifest)
    }

    /// Why the preview the manifest names can't be shown from `dir`, the
    /// theme's folder: outside it, missing, too big or not an image. `None`
    /// when it can, or when the manifest names none. A theme with a bad
    /// preview still loads and is listed; this is what its card and the
    /// Output dock tell the author.
    pub(crate) fn preview_problem(&self, dir: &Path) -> Option<String> {
        if self.preview.trim().is_empty() {
            return None;
        }
        let quoted = format!("{:?}", self.preview);
        let Some(preview) = inside(dir, &self.preview) else {
            return Some(t!("theme-preview-outside", preview = quoted));
        };
        let is_image = matches!(
            preview
                .extension()
                .and_then(|e| e.to_str())
                .map(str::to_lowercase)
                .as_deref(),
            Some("png" | "jpg" | "jpeg" | "webp")
        );
        let fits = fs::metadata(&preview)
            .is_ok_and(|meta| meta.is_file() && meta.len() <= MAX_IMAGE_BYTES);
        (!is_image || !fits).then(|| t!("theme-preview-not-image", preview = quoted))
    }
}

/// A theme, loaded and checked, ready for `theme::apply`.
#[derive(Debug, Clone)]
pub(crate) struct ThemePack {
    pub(crate) id: String,
    pub(crate) manifest: Manifest,
    /// Where it was read from; `None` for Default, which is embedded.
    pub(crate) dir: Option<PathBuf>,
    pub(crate) palette: Palette,
    pub(crate) widgets: ThemeConfig,
    /// `None` draws the built-in icon kit.
    pub(crate) icons: Option<IconOverlay>,
    /// Things worth telling the author that did not stop the theme loading.
    pub(crate) warnings: Vec<String>,
}

impl ThemePack {
    pub(crate) fn builtin() -> Self {
        ThemePack {
            id: DEFAULT_ID.to_owned(),
            manifest: Manifest::parse(DEFAULT_MANIFEST_JSON)
                .expect("assets/themes/default/manifest.json is a valid manifest"),
            dir: None,
            palette: Palette::builtin().clone(),
            widgets: widgets_config(DEFAULT_WIDGETS_JSON, ThemeMode::Dark)
                .expect("assets/themes/default/widgets.json has a dark theme"),
            icons: None,
            warnings: Vec::new(),
        }
    }

    /// A theme shipped inside the editor: Default, or one of [`EMBEDDED`].
    pub(crate) fn embedded(id: &str) -> Option<Self> {
        if id == DEFAULT_ID {
            return Some(Self::builtin());
        }
        let (id, manifest, theme, widgets) = EMBEDDED.into_iter().find(|(e, ..)| *e == id)?;
        let pack = || -> Result<Self, String> {
            let (palette, warnings) = palette::build(Some(&palette::parse(theme)?), None)?;
            Ok(ThemePack {
                id: id.to_owned(),
                manifest: Manifest::parse(manifest)?,
                dir: None,
                widgets: widgets_config(widgets, palette.mode)?,
                palette,
                icons: None,
                warnings,
            })
        };
        Some(pack().unwrap_or_else(|err| panic!("assets/themes/{id} does not load: {err}")))
    }

    /// The theme `appearance.json` names, from the config directory.
    pub(crate) fn load(id: &str) -> Result<Self, String> {
        if let Some(pack) = Self::embedded(id) {
            return Ok(pack);
        }
        let themes = themes_dir().ok_or(t!("theme-no-config-dir"))?;
        Self::load_from(&themes, id)
    }

    pub(crate) fn load_from(themes: &Path, id: &str) -> Result<Self, String> {
        if let Some(pack) = Self::embedded(id) {
            return Ok(pack);
        }
        if !is_plain_name(id) {
            return Err(t!("theme-not-folder-name", id = format!("{id:?}")));
        }
        let dir = themes.join(id);
        if !dir.is_dir() {
            let legacy = themes.join(format!("{id}.json"));
            if legacy.is_file() {
                return Self::legacy(id, &legacy);
            }
            return Err(t!("theme-not-installed", id = format!("{id:?}")));
        }
        Self::read(id, &dir)
    }

    /// The theme in `dir`, installed under `id`: also how the installer
    /// checks a download before it replaces anything.
    pub(super) fn read(id: &str, dir: &Path) -> Result<Self, String> {
        let dir = dir.to_path_buf();
        let manifest = Manifest::parse(&read_json(&dir.join("manifest.json"))?)?;
        let theme_file = match optional_json(&dir.join("theme.json"))? {
            Some(json) => Some(palette::parse(&json)?),
            None => None,
        };
        let (palette, mut warnings) = palette::build(theme_file.as_ref(), Some(&dir))?;
        warnings.extend(manifest.preview_problem(&dir));
        let widgets = match optional_json(&dir.join("widgets.json"))? {
            Some(json) => follow_palette(widgets_config(&json, palette.mode)?, &palette, false),
            None if palette.mode == ThemeMode::Light => follow_palette(
                widgets_config(LIGHT_WIDGETS_JSON, ThemeMode::Light)?,
                &palette,
                true,
            ),
            None => follow_palette(
                widgets_config(DEFAULT_WIDGETS_JSON, ThemeMode::Dark)?,
                &palette,
                true,
            ),
        };
        let icons_dir = dir.join("icons");
        let icons = if icons_dir.is_dir() {
            IconOverlay::load_from(&icons_dir)
        } else {
            None
        };
        Ok(ThemePack {
            id: id.to_owned(),
            manifest,
            dir: Some(dir),
            palette,
            widgets,
            icons,
            warnings,
        })
    }

    fn legacy(id: &str, path: &Path) -> Result<Self, String> {
        let mut pack = Self::builtin();
        pack.widgets = widgets_config(&read_json(path)?, ThemeMode::Dark)?;
        pack.id = id.to_owned();
        pack.manifest = Manifest {
            name: id.to_owned(),
            author: t!("theme-legacy-author").to_owned(),
            description: t!("theme-legacy-description").to_owned(),
            version: "0".to_owned(),
            preview: String::new(),
        };
        pack.dir = Some(path.to_path_buf());
        Ok(pack)
    }
}

/// The first theme of the palette's `mode` in a `ThemeSet`, in the file's
/// own order.
///
/// Applied straight to `Theme::dark_theme` (or `light_theme`) rather than
/// through the kit's registry, which ignores a name it already holds, and
/// a theme being edited, or switched back to, always has a name it already
/// holds.
pub(super) fn widgets_config(json: &str, mode: ThemeMode) -> Result<ThemeConfig, String> {
    let set: ThemeSet = serde_json::from_str(json).map_err(|err| format!("widgets.json: {err}"))?;
    set.themes
        .into_iter()
        .find(|theme| theme.mode == mode)
        .ok_or_else(|| t!("theme-widgets-no-mode", mode = mode.name()))
}

/// The widget colours a built-in `widgets.json` copies from its palette,
/// `(widgets key, palette token)`: the Root's `background` is the window's
/// ground, so a translucent `black` has to reach it too.
pub(super) const PALETTE_WIDGETS: [(&str, &str); 15] = [
    ("background", "black"),
    ("foreground", "text"),
    ("popover.background", "field_select"),
    ("border", "border"),
    ("muted.background", "field_select"),
    ("muted.foreground", "text3"),
    ("sidebar.background", "dock"),
    ("secondary.foreground", "text2"),
    ("primary.background", "check_on"),
    ("ring", "check_on"),
    ("selection.background", "selection"),
    ("accent.background", "hover"),
    ("tab_bar.background", "black"),
    ("title_bar.background", "black"),
    ("danger.background", "text_error"),
];

/// `config` with the [`PALETTE_WIDGETS`] colours taken from `palette`:
/// every one when `config` is a built-in theme's borrowed as a stand-in,
/// only those it leaves unset when it is the theme's own.
fn follow_palette(config: ThemeConfig, palette: &Palette, replace: bool) -> ThemeConfig {
    let Ok(mut value) = serde_json::to_value(&config) else {
        return config;
    };
    let Some(colors) = value["colors"].as_object_mut() else {
        return config;
    };
    for (key, token) in PALETTE_WIDGETS {
        if replace || colors.get(key).is_none_or(serde_json::Value::is_null) {
            colors.insert(key.to_owned(), hex_rgba(palette.color(token)).into());
        }
    }
    serde_json::from_value(value).unwrap_or(config)
}

/// `#RRGGBB`, or `#RRGGBBAA` when the colour is translucent.
pub(super) fn hex_rgba(color: Rgba) -> String {
    let rgb = crate::accent::hex(color);
    if color.a >= 1. {
        rgb
    } else {
        format!("{rgb}{:02X}", (color.a * 255.).round() as u8)
    }
}

pub(crate) fn themes_dir() -> Option<PathBuf> {
    default_config_dir().map(|dir| dir.join("themes"))
}

/// Every installed theme folder, with its manifest or why it has none
/// that can be listed.
fn scan(themes: &Path) -> impl Iterator<Item = (String, Result<Manifest, String>)> + '_ {
    fs::read_dir(themes)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .filter_map(|entry| entry.file_name().to_str().map(str::to_owned))
        .filter(|id| is_plain_name(id) && !is_reserved(id))
        .map(|id| {
            let manifest = read_json(&themes.join(&id).join("manifest.json"))
                .and_then(|json| Manifest::parse(&json));
            (id, manifest)
        })
}

/// Default and the other themes shipped inside the editor first, then
/// every installed theme with a valid manifest, by name. What a theme
/// chooser lists.
pub(crate) fn installed(themes: &Path) -> Vec<(String, Manifest)> {
    let mut found: Vec<(String, Manifest)> = scan(themes)
        .filter_map(|(id, manifest)| Some((id, manifest.ok()?)))
        .collect();
    found.sort_by_cached_key(|(id, manifest)| (manifest.name.to_lowercase(), id.clone()));
    let embedded = [DEFAULT_ID]
        .into_iter()
        .chain(EMBEDDED.map(|(id, ..)| id))
        .filter_map(ThemePack::embedded)
        .map(|pack| (pack.id, pack.manifest));
    embedded.chain(found).collect()
}

/// The theme folders [`installed`] leaves out, by folder name, each with
/// what is wrong with its manifest, so a chooser can say so rather than
/// drop them silently.
pub(crate) fn unlisted(themes: &Path) -> Vec<(String, String)> {
    let mut skipped: Vec<(String, String)> = scan(themes)
        .filter_map(|(id, manifest)| Some((id, manifest.err()?)))
        .collect();
    skipped.sort();
    skipped
}

/// The preview image of an installed theme, for a chooser's card. `None`
/// for the built-in themes (they are drawn) and for a theme with no usable
/// preview (see [`Manifest::preview_problem`]).
pub(crate) fn preview(themes: &Path, id: &str, manifest: &Manifest) -> Option<PathBuf> {
    if is_reserved(id) || !is_plain_name(id) || manifest.preview.trim().is_empty() {
        return None;
    }
    let dir = themes.join(id);
    if manifest.preview_problem(&dir).is_some() {
        return None;
    }
    inside(&dir, &manifest.preview)
}

/// Deletes an installed theme's folder. The themes shipped inside the
/// editor are not folders and cannot be removed.
pub(crate) fn uninstall(themes: &Path, id: &str) -> Result<(), String> {
    if is_reserved(id) {
        return Err(t!("theme-builtin-uninstall", id = format!("{id:?}")));
    }
    if !is_plain_name(id) {
        return Err(t!("theme-not-folder-name", id = format!("{id:?}")));
    }
    let dir = themes.join(id);
    if !dir.is_dir() {
        return Err(t!("theme-not-installed", id = format!("{id:?}")));
    }
    fs::remove_dir_all(&dir)
        .map_err(|err| t!("theme-remove-failed", path = dir.display(), error = err))
}

/// `relative` joined onto `dir`, or `None` when it could reach outside it:
/// an absolute path, a `..`, a drive prefix, or a symlink that resolves
/// elsewhere. Theme files are a stranger's data.
pub(crate) fn inside(dir: &Path, relative: &str) -> Option<PathBuf> {
    let relative = Path::new(relative);
    let plain = relative
        .components()
        .all(|component| matches!(component, Component::Normal(_)));
    if !plain || relative.as_os_str().is_empty() {
        return None;
    }
    let path = dir.join(relative);
    match (path.canonicalize(), dir.canonicalize()) {
        (Ok(real), Ok(root)) if !real.starts_with(&root) => None,
        _ => Some(path),
    }
}

fn read_json(path: &Path) -> Result<String, String> {
    optional_json(path)?.ok_or_else(|| t!("theme-file-missing", file = file_label(path)))
}

/// A missing file is `None`; one that is there but unreadable or too big is
/// an error, since the theme plainly meant it to be used.
fn optional_json(path: &Path) -> Result<Option<String>, String> {
    let Ok(meta) = fs::metadata(path) else {
        return Ok(None);
    };
    if !meta.is_file() || meta.len() > MAX_JSON_BYTES {
        return Err(t!("theme-file-not-small", file = file_label(path)));
    }
    fs::read_to_string(path)
        .map(Some)
        .map_err(|err| format!("{}: {err}", file_label(path)))
}

fn file_label(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

#[cfg(test)]
mod preview_tests {
    use super::*;

    fn manifest(preview: &str) -> Manifest {
        Manifest {
            name: "n".into(),
            author: "a".into(),
            description: "d".into(),
            version: "1".into(),
            preview: preview.into(),
        }
    }

    #[test]
    fn preview_is_the_file_inside_the_theme_folder_only() {
        let root = std::env::temp_dir().join(format!("rbx-preview-test-{}", std::process::id()));
        let dir = root.join("mine");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("p.png"), b"x").unwrap();
        assert_eq!(
            preview(&root, "mine", &manifest("p.png")),
            Some(dir.join("p.png"))
        );
        assert_eq!(preview(&root, "mine", &manifest("missing.png")), None);
        assert_eq!(preview(&root, "mine", &manifest("../mine/p.png")), None);
        assert_eq!(preview(&root, DEFAULT_ID, &manifest("p.png")), None);
        assert_eq!(preview(&root, "mine", &manifest("")), None);
        let _ = fs::remove_dir_all(&root);
    }
}
