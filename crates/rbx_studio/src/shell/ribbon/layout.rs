//! Which commands each ribbon tab shows, grouped and ordered as Roblox
//! Studio 0.748's own ribbon (measured in Studio, tab by tab), with this
//! editor's own commands beside their nearest Studio neighbour.
//!
//! Studio commands that live only in Studio's menus (Cut/Copy/Paste in
//! Edit, Input Action Manager, Localization Tools and MicroProfiler in
//! Window) are only in this editor's menus too.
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
    /// `SolidModeling` as two stacks of small rows (see [`compacted`]).
    SolidModelingRows,
    Sun,
    /// Play, Stop and the rest of the test controls, `test_tile_order`'s.
    Test,
    ViewportSettings,
    ShowUi,
    Fullbright,
    /// Every plugin toolbar, a group each.
    PluginToolbars,
    /// Game Settings, File › Experience Settings as a Home button.
    GameSettings,
    /// A few one-click commands as one stack of small rows: the shape a
    /// window too narrow for their tiles gives them (see [`compacted`]).
    Stack(&'static [Item]),
    /// Commands folded into one dropdown tile when even the stacks don't
    /// fit; the ones whose beta is off are left out of it.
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

const GROUP_STACK: &[Item] = &[Item::Group, Item::Ungroup];
const FLAG_STACK: &[Item] = &[Item::Lock, Item::Anchor];

/// Home's own extras, the ones Studio doesn't have: folded into one
/// dropdown first when Home doesn't fit.
const HOME_MORE: &[Item] = &[
    Item::Dock(Panel::Layers),
    Item::Dock(Panel::Loren),
    Item::DataStores,
    Item::UpdatePlanning,
    Item::Dock(Panel::PrePublish),
    Item::Dock(Panel::SecurityAudit),
];

/// How many tighter shapes [`compacted`] has for `tab`.
pub(in crate::shell) fn compact_levels(tab: Tab) -> u8 {
    match tab {
        Tab::Home => 2,
        Tab::Model => 2,
        _ => 0,
    }
}

/// `groups` (`tab`'s, from [`groups`]) tightened `level` steps for a
/// window too narrow for them, the way Studio's ribbon tightens: Group,
/// Ungroup, Lock and Anchor become two stacks of small rows (and every
/// stack hugs its rows, see `ribbon::stack`), then Home's extras fold into
/// one More dropdown and Model's solid modeling tools stack too. Every
/// command is still there; the chevrons take over past the last step.
pub(in crate::shell) fn compacted(tab: Tab, groups: Vec<Vec<Item>>, level: u8) -> Vec<Vec<Item>> {
    let stacks = level >= 1;
    let fold = tab == Tab::Home && level >= 2;
    let solid_rows = tab == Tab::Model && level >= 2;
    let mut folded = false;
    groups
        .into_iter()
        .map(|group| {
            let mut out = Vec::new();
            for item in group {
                match item {
                    Item::Group | Item::Lock if stacks => {
                        out.push(Item::Stack(if item == Item::Group {
                            GROUP_STACK
                        } else {
                            FLAG_STACK
                        }))
                    }
                    Item::Ungroup | Item::Anchor if stacks => {}
                    Item::SolidModeling if solid_rows => out.push(Item::SolidModelingRows),
                    _ if fold && HOME_MORE.contains(&item) => {
                        if !folded {
                            folded = true;
                            out.push(Item::More(HOME_MORE));
                        }
                    }
                    _ => out.push(item),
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
            vec![GameSettings],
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
