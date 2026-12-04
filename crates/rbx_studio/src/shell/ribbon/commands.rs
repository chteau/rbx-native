//! The ribbon's live commands as data, what each is called and what it
//! does, read by the ribbon to build its tiles and menus, and by the
//! command palette to list them, so the two cannot drift apart. How a tile
//! looks (its icon, its selected state, why it is greyed) stays in the
//! ribbon; only the name and the effect live here.

use gpui_kit::assets::IconName;
use gpui_kit::{Context, SharedString};
use rbx_viewer::sun::Body;

use crate::sun::Mode;
use crate::transform::{Action, SnapKind, Tool};

use super::super::keys::{PART_TYPE_BALL, PART_TYPE_CYLINDER};
use super::super::layout::Panel;
use super::super::Shell;

/// An insert's name: a catalog key, or a Roblox class name, which no catalog
/// holds and so reads the same in every language.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::shell) struct Label(&'static str);

impl Label {
    fn text(self) -> &'static str {
        crate::i18n::text(self.0)
    }
}

impl From<Label> for SharedString {
    fn from(label: Label) -> Self {
        SharedString::new_static(label.text())
    }
}

impl std::fmt::Display for Label {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.text())
    }
}

/// One insert-menu item.
///
/// `shape` (`Enum.PartType`) is only ever `Some` for the Part menu's Sphere
/// and Cylinder items, they're the only two of the five whose `class`
/// (`Part`) doesn't already say which shape they are. Block shares that same
/// class but needs no override: `Shell::insert_instance`'s own defaults
/// already land on `Enum.PartType.Block`. Wedge/CornerWedge disambiguate
/// through their own class instead and never carry a `Shape` property at
/// all, see `rbx_viewer::scene::shape::resolve`.
#[derive(Debug, PartialEq, Eq)]
pub(in crate::shell) struct Insert {
    pub(in crate::shell) label: Label,
    pub(in crate::shell) icon: IconName,
    pub(in crate::shell) class: &'static str,
    pub(in crate::shell) shape: Option<u32>,
}

const fn insert(
    label: &'static str,
    icon: IconName,
    class: &'static str,
    shape: Option<u32>,
) -> Insert {
    Insert {
        label: Label(label),
        icon,
        class,
        shape,
    }
}

/// Home › Part's menu.
pub(in crate::shell) static PART_INSERTS: [Insert; 5] = [
    insert(key!("ribbon2-part-block"), IconName::Box, "Part", None),
    insert(
        key!("ribbon2-part-sphere"),
        IconName::Circle,
        "Part",
        Some(PART_TYPE_BALL),
    ),
    insert(
        key!("ribbon2-part-wedge"),
        IconName::Triangle,
        "WedgePart",
        None,
    ),
    insert(
        key!("ribbon2-part-corner-wedge"),
        IconName::TriangleRight,
        "CornerWedgePart",
        None,
    ),
    insert(
        key!("ribbon2-part-cylinder"),
        IconName::Cylinder,
        "Part",
        Some(PART_TYPE_CYLINDER),
    ),
];

/// Home › Script's three built-in classes.
pub(in crate::shell) static SCRIPT_INSERTS: [Insert; 3] = [
    insert("Script", IconName::FileCode, "Script", None),
    insert(
        key!("ribbon2-script-local"),
        IconName::FileCode,
        "LocalScript",
        None,
    ),
    insert(
        key!("ribbon2-script-module"),
        IconName::Package,
        "ModuleScript",
        None,
    ),
];

/// Home/UI › UI's inserts, in Studio's order. An `AdGui` only shows ads
/// once the experience has an ad unit, but Studio inserts it all the same.
pub(in crate::shell) static GUI_INSERTS: [Insert; 4] = [
    insert("ScreenGui", IconName::AppWindow, "ScreenGui", None),
    insert("SurfaceGui", IconName::Frame, "SurfaceGui", None),
    insert("AdGui", IconName::Megaphone, "AdGui", None),
    insert("BillboardGui", IconName::Presentation, "BillboardGui", None),
];

/// Model › Effect's inserts, in Studio 0.748's order: each goes into the
/// selection, as Studio's do.
pub(in crate::shell) static EFFECT_INSERTS: [Insert; 11] = [
    insert("Beam", IconName::Spline, "Beam", None),
    insert("Explosion", IconName::Bomb, "Explosion", None),
    insert("Fire", IconName::Flame, "Fire", None),
    insert("Highlight", IconName::Highlighter, "Highlight", None),
    insert(
        "ParticleEmitter",
        IconName::Sparkles,
        "ParticleEmitter",
        None,
    ),
    insert("Smoke", IconName::Cloudy, "Smoke", None),
    insert("Sparkles", IconName::Sparkle, "Sparkles", None),
    insert("Trail", IconName::Waypoints, "Trail", None),
    insert("PointLight", IconName::Lightbulb, "PointLight", None),
    insert("SpotLight", IconName::Flashlight, "SpotLight", None),
    insert("SurfaceLight", IconName::LampWallUp, "SurfaceLight", None),
];

/// Model › Sun's two bodies: which one the Sun tool places.
pub(in crate::shell) const SUN_BODIES: [(Body, &str); 2] =
    [(Body::Sun, "Sun"), (Body::Moon, "Moon")];

/// Model › Sun's four gestures, in the two rows the ribbon stacks them in.
pub(in crate::shell) const SUN_MODES: [[Mode; 2]; 2] =
    [[Mode::Sky, Mode::Face], [Mode::Shadow, Mode::Glint]];

/// One live ribbon command.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::shell) enum RibbonCommand {
    Insert(&'static Insert),
    /// The `L` beside the transform tools.
    Local,
    /// The Align popover's Align button, with whatever it is set to.
    Align,
    /// One of the snap popover's two checkboxes.
    Snap(SnapKind),
    EditPivot,
    PivotSnap,
    PivotReset,
    SunBody(Body),
    SunMode(Mode),
    /// Home › Terrain: opens the editor on its last tool, or shuts it.
    TerrainEditor,
    /// Avatar › Character (the Rig Builder): opens the dialog that inserts a rig.
    RigBuilder,
    /// Avatar › Clip Editor: opens the Animation Editor document.
    AnimationEditor,
    /// Home › Data Stores: opens (or raises) the Data Stores window.
    DataStores,
    /// Home › Update Planning (beta): opens (or raises) its window.
    UpdatePlanning,
}

impl RibbonCommand {
    /// Whether this needs Roblox's servers, and so greys out offline.
    pub(in crate::shell) fn needs_roblox(self) -> bool {
        matches!(self, RibbonCommand::DataStores)
    }

    pub(in crate::shell) fn run(self, shell: &mut Shell, cx: &mut Context<Shell>) {
        match self {
            RibbonCommand::Insert(item) => match item.shape {
                Some(shape) => shell.insert_part(item.class, shape, cx),
                None if shell.database.is_subclass_of(item.class, "BasePart") => {
                    shell.insert_part_in_view(item.class, None, cx)
                }
                None => shell.insert_instance(item.class, cx),
            },
            RibbonCommand::Local => shell.transform_action(Action::ToggleLocal, cx),
            RibbonCommand::Align => shell.align_selected(cx),
            RibbonCommand::Snap(kind) => shell.transform_action(Action::ToggleSnap(kind), cx),
            RibbonCommand::EditPivot => shell.transform_action(Action::Use(Tool::Pivot), cx),
            RibbonCommand::PivotSnap => shell.transform_action(Action::TogglePivotSnap, cx),
            RibbonCommand::PivotReset => shell.reset_pivot(cx),
            RibbonCommand::SunBody(body) => shell.use_sun(Some(body), None, cx),
            RibbonCommand::SunMode(mode) => shell.use_sun(None, Some(mode), cx),
            RibbonCommand::TerrainEditor => {
                let showing = shell.is_panel_showing(Panel::TerrainEditor);
                shell.toggle_terrain_editor(!showing, cx);
            }
            RibbonCommand::RigBuilder => shell.open_rig_dialog(cx),
            RibbonCommand::AnimationEditor => {
                shell.set_document(super::super::chrome::Document::Animation, cx)
            }
            RibbonCommand::DataStores => shell.open_data_stores(cx),
            RibbonCommand::UpdatePlanning => shell.open_update_planning(cx),
        }
    }
}

/// Every live ribbon command as `(category, name, shortcut, command)`, for
/// the palette. Home › Script's built-ins are left out: the Edit menu
/// already lists the same three inserts under their own names, and the
/// palette lists that menu.
pub(in crate::shell) fn palette_entries(
) -> Vec<(&'static str, String, Option<String>, RibbonCommand)> {
    let mut entries = Vec::new();
    for item in &PART_INSERTS {
        entries.push((
            t!("ribbon2-category-part"),
            item.label.to_string(),
            None,
            RibbonCommand::Insert(item),
        ));
    }
    for item in &EFFECT_INSERTS {
        entries.push((
            t!("ribbon2-category-effect"),
            item.label.to_string(),
            None,
            RibbonCommand::Insert(item),
        ));
    }
    for item in &GUI_INSERTS {
        entries.push((
            t!("ribbon2-category-ui"),
            item.label.to_string(),
            None,
            RibbonCommand::Insert(item),
        ));
    }
    entries.extend([
        (
            t!("ribbon2-category-tool"),
            t!("ribbon2-local-orientation").to_owned(),
            crate::shortcuts::hint(crate::shortcuts::Command::ToggleLocal),
            RibbonCommand::Local,
        ),
        (
            t!("ribbon2-category-tool"),
            t!("ribbon2-align-selection").to_owned(),
            None,
            RibbonCommand::Align,
        ),
        (
            t!("ribbon2-category-tool"),
            t!("ribbon2-toggle-move-scale-snap").to_owned(),
            None,
            RibbonCommand::Snap(SnapKind::Translate),
        ),
        (
            t!("ribbon2-category-tool"),
            t!("ribbon2-toggle-rotate-snap").to_owned(),
            None,
            RibbonCommand::Snap(SnapKind::Rotate),
        ),
        (
            t!("ribbon2-category-pivot"),
            t!("ribbon2-edit-pivot").to_owned(),
            None,
            RibbonCommand::EditPivot,
        ),
        (
            t!("ribbon2-category-pivot"),
            t!("ribbon2-toggle-snap").to_owned(),
            None,
            RibbonCommand::PivotSnap,
        ),
        (
            t!("ribbon2-category-pivot"),
            t!("ribbon2-pivot-reset").to_owned(),
            None,
            RibbonCommand::PivotReset,
        ),
    ]);
    for (body, _) in SUN_BODIES {
        let name = match body {
            Body::Sun => t!("ribbon2-place-sun"),
            Body::Moon => t!("ribbon2-place-moon"),
        };
        entries.push((
            t!("ribbon2-category-sun"),
            name.to_owned(),
            None,
            RibbonCommand::SunBody(body),
        ));
    }
    for mode in SUN_MODES.into_iter().flatten() {
        entries.push((
            t!("ribbon2-category-sun"),
            mode.label().to_owned(),
            None,
            RibbonCommand::SunMode(mode),
        ));
    }
    entries.push((
        t!("ribbon2-category-home"),
        t!("ribbon2-terrain").to_owned(),
        None,
        RibbonCommand::TerrainEditor,
    ));
    entries.push((
        t!("ribbon2-category-home"),
        t!("ribbon2-data-stores").to_owned(),
        None,
        RibbonCommand::DataStores,
    ));
    if crate::beta::enabled(crate::update_planning::BETA_ID) {
        entries.push((
            t!("ribbon2-category-home"),
            t!("ribbon2-update-planning").to_owned(),
            None,
            RibbonCommand::UpdatePlanning,
        ));
    }
    entries.push((
        t!("ribbon2-category-avatar"),
        t!("ribbon2-rig-builder").to_owned(),
        None,
        RibbonCommand::RigBuilder,
    ));
    entries.push((
        t!("ribbon2-category-avatar"),
        t!("ribbon2-animation-editor").to_owned(),
        None,
        RibbonCommand::AnimationEditor,
    ));
    entries
}
