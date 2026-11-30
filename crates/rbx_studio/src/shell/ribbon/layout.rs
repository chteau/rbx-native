//! Which commands each ribbon tab shows, grouped and ordered as Roblox
//! Studio 0.748's own ribbon (measured in Studio, tab by tab), with this
//! editor's own commands beside their nearest Studio neighbour.
//!
//! Studio commands that live only in Studio's menus (Cut/Copy/Paste in
//! Edit, Experience Settings in File, Input Action Manager, Localization
//! Tools and MicroProfiler in Window) are only in this editor's menus too.
//! Studio's own repeats are kept: the transform tools and their snap
//! increments head Home, Avatar and Model, as in Studio, and Part, Character,
//! GUI and the part-property tiles show on two tabs each.
//!
//! Data only, so the tests can hold the layout to that: every command has a
//! home, nothing repeats that Studio doesn't repeat, and a beta command is
//! gone with its beta off.

use super::Tab;
use crate::shell::layout::Panel;

/// One ribbon control. Most are one tile; `Tools`, `Pivot`,
/// `SolidModeling`, `Sun` and `Test` are the clusters and stacks those
/// commands already draw as one piece.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(in crate::shell) enum Item {
    /// Select, Move, Scale, Rotate, Transform and the Local toggle.
    Tools,
    /// Studio's Geometric options and its two increments: the snap stack.
    Snap,
    Part,
    Terrain,
    Character,
    Gui,
    Script,
    Import,
    Material,
    Color,
    Group,
    Ungroup,
    Lock,
    Anchor,
    /// A dock's show/hide toggle.
    Dock(Panel),
    DataStores,
    UpdatePlanning,
    AvatarSettings,
    Setup,
    Accessory,
    UgcValidation,
    Upload,
    FacePreview,
    ClipEditor,
    StyleEditor,
    PseudoLoc,
    Format,
    Find,
    CommandBar,
    Pivot,
    Effect,
    Align,
    SolidModeling,
    Sun,
    /// Play, Stop and the rest of the test controls, `test_tile_order`'s.
    Test,
    ViewportSettings,
    ShowUi,
    Fullbright,
    /// Every plugin toolbar, a group each.
    PluginToolbars,
    /// This editor's own commands on a page, folded into one dropdown tile
    /// when the page doesn't fit (see [`compacted`]); the ones whose beta
    /// is off are left out of it.
    More(&'static [Item]),
    /// Popular, Manage, Folder and Reload.
    PluginTools,
}

/// The beta switches that add commands to the ribbon.
#[derive(Debug, Clone, Copy, Default)]
pub(in crate::shell) struct Gates {
    pub(in crate::shell) update_planning: bool,
    pub(in crate::shell) pseudo_loc: bool,
    pub(in crate::shell) local_run: bool,
}

impl Gates {
    pub(in crate::shell) fn current() -> Self {
        Gates {
            update_planning: crate::beta::enabled(crate::update_planning::BETA_ID),
            pseudo_loc: crate::beta::enabled(crate::shell::PSEUDO_LOC_BETA_ID),
            local_run: crate::beta::enabled(crate::shell::LOCAL_RUN_BETA_ID),
        }
    }
}

/// Local Run's own debugging docks, only with its beta on.
const LOCAL_RUN_DOCKS: [Panel; 3] = [Panel::RemoteInspector, Panel::LeakFinder, Panel::LoadTest];

/// Whether `item` shows with these betas.
pub(in crate::shell) fn shown(item: Item, gates: Gates) -> bool {
    match item {
        Item::UpdatePlanning => gates.update_planning,
        Item::PseudoLoc => gates.pseudo_loc,
        Item::Dock(panel) if LOCAL_RUN_DOCKS.contains(&panel) => gates.local_run,
        _ => true,
    }
}

/// Home's own extras, the ones Studio doesn't have.
const HOME_MORE: &[Item] = &[
    Item::Dock(Panel::Layers),
    Item::Dock(Panel::Loren),
    Item::DataStores,
    Item::UpdatePlanning,
    Item::Dock(Panel::PrePublish),
    Item::Dock(Panel::SecurityAudit),
];

/// Model's own extra, the Sun tool.
const MODEL_MORE: &[Item] = &[Item::Sun];

/// `tab`'s own extras, the ones [`compacted`] folds.
fn extras(tab: Tab) -> &'static [Item] {
    match tab {
        Tab::Home => HOME_MORE,
        Tab::Model => MODEL_MORE,
        _ => &[],
    }
}

/// How many of `tab`'s tighter shapes fold its extras into More: one for a
/// tab that has extras.
fn folds(tab: Tab) -> u8 {
    u8::from(!extras(tab).is_empty())
}

/// How many tighter shapes `tab` has: the fold ([`compacted`]), then the
/// dense one ([`dense`]).
pub(in crate::shell) fn compact_levels(tab: Tab) -> u8 {
    folds(tab) + 1
}

/// Whether `tab` at `level` is drawn dense: narrower tiles closer together,
/// every button still a labelled tile. Past the fold, this is what keeps
/// Studio's own buttons on screen in a 1280-point window (a 1600-pixel
/// screen at 125 %), where Studio itself scrolls its ribbon sideways.
pub(in crate::shell) fn dense(tab: Tab, level: u8) -> bool {
    level > folds(tab)
}

/// `groups` (`tab`'s, from [`groups`]) for a window too narrow for them:
/// this editor's own extras fold into one More dropdown where the first of
/// them stood. Studio's own buttons stay full tiles, as in Studio 0.748,
/// whose ribbon never stacks or folds them (it scrolls instead, which the
/// chevrons and the wheel do here past this step).
pub(in crate::shell) fn compacted(tab: Tab, groups: Vec<Vec<Item>>, level: u8) -> Vec<Vec<Item>> {
    let more = extras(tab);
    if level == 0 || more.is_empty() {
        return groups;
    }
    let mut folded = false;
    groups
        .into_iter()
        .map(|group| {
            let mut out = Vec::new();
            for item in group {
                if !more.contains(&item) {
                    out.push(item);
                } else if !folded {
                    folded = true;
                    out.push(Item::More(more));
                }
            }
            out
        })
        .filter(|group| !group.is_empty())
        .collect()
}

/// `tab`'s groups, left to right, a separator between each.
pub(in crate::shell) fn groups(tab: Tab, gates: Gates) -> Vec<Vec<Item>> {
    use Item::*;
    let groups = match tab {
        Tab::Home => vec![
            vec![Tools, Snap],
            vec![Part, Terrain, Character, Gui, Script, Import],
            vec![Material, Color, Group, Ungroup, Lock, Anchor],
            vec![
                Dock(Panel::Explorer),
                Dock(Panel::Properties),
                Dock(Panel::Toolbox),
                Dock(Panel::Viewport),
                Dock(Panel::Layers),
                Dock(Panel::Loren),
            ],
            vec![
                DataStores,
                UpdatePlanning,
                Dock(Panel::PrePublish),
                Dock(Panel::SecurityAudit),
            ],
        ],
        Tab::Avatar => vec![
            vec![Tools, Snap],
            vec![AvatarSettings],
            vec![
                Character,
                Setup,
                Accessory,
                UgcValidation,
                Upload,
                FacePreview,
            ],
            vec![ClipEditor],
        ],
        Tab::Ui => vec![vec![Gui], vec![StyleEditor, PseudoLoc]],
        Tab::Script => vec![
            vec![Script, Format, Find],
            vec![CommandBar, Dock(Panel::Output)],
            vec![Dock(Panel::CallStack), Dock(Panel::Watch)],
            vec![
                Dock(Panel::ScriptAnalysis),
                Dock(Panel::Bytecode),
                Dock(Panel::Tests),
            ],
            vec![Dock(Panel::Argon), Dock(Panel::Wally)],
        ],
        Tab::Model => vec![
            vec![Tools, Snap],
            vec![Pivot],
            vec![Part, Effect],
            vec![Material, Color, Group, Ungroup, Lock, Anchor],
            vec![Align],
            vec![SolidModeling],
            vec![Sun],
        ],
        Tab::Test => vec![
            vec![Test],
            vec![
                Dock(Panel::Playtests),
                Dock(Panel::RemoteInspector),
                Dock(Panel::LeakFinder),
                Dock(Panel::LoadTest),
            ],
            vec![ViewportSettings, ShowUi, Fullbright],
        ],
        Tab::Plugins => vec![vec![PluginToolbars], vec![PluginTools]],
    };
    groups
        .into_iter()
        .map(|group| {
            group
                .into_iter()
                .filter(|&item| shown(item, gates))
                .collect::<Vec<_>>()
        })
        .filter(|group| !group.is_empty())
        .collect()
}

#[cfg(test)]
#[path = "layout_tests.rs"]
mod tests;
