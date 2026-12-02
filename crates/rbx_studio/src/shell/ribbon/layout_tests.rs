use std::collections::{HashMap, HashSet};

use super::{compact_levels, compacted, dense, groups, shown, Gates, Item, Tab};
use crate::shell::layout::Panel;

const ALL_ON: Gates = Gates {
    update_planning: true,
};

/// What Studio 0.748 itself shows on more than one tab: the transform tools
/// and snap (Home, Avatar, Model), Part and the part-property tiles (Home,
/// Model), Character (Home, Avatar), GUI (Home, UI) and Script (Home,
/// Script).
const STUDIO_REPEATS: [Item; 13] = [
    Item::Tools,
    Item::Dragger,
    Item::Snap,
    Item::Part,
    Item::Character,
    Item::Gui,
    Item::Script,
    Item::Material,
    Item::Color,
    Item::Group,
    Item::Ungroup,
    Item::Lock,
    Item::Anchor,
];

fn tab_items(tab: Tab, gates: Gates) -> Vec<Item> {
    groups(tab, gates).into_iter().flatten().collect()
}

/// Every command the ribbon carried before it was reorganised, bar the ones
/// Studio keeps in its menus only (Cut/Copy/Paste/Duplicate, Experience
/// Settings, Input Actions, Localization, MicroProfiler, Find in Place),
/// which the menu tests hold to.
fn every_ribbon_command() -> Vec<Item> {
    use Item::*;
    let mut items = vec![
        Tools,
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
        Test,
        ViewportSettings,
        ShowUi,
        Fullbright,
        PluginToolbars,
        PluginTools,
    ];
    items.extend(
        [
            Panel::Explorer,
            Panel::Properties,
            Panel::Output,
            Panel::Viewport,
            Panel::Toolbox,
            Panel::SecurityAudit,
            Panel::PrePublish,
            Panel::Playtests,
            Panel::Layers,
            Panel::Loren,
            Panel::RemoteInspector,
            Panel::LeakFinder,
            Panel::LoadTest,
            Panel::Argon,
            Panel::Wally,
            Panel::ScriptAnalysis,
            Panel::Watch,
            Panel::CallStack,
            Panel::Tests,
            Panel::Bytecode,
        ]
        .map(Dock),
    );
    items
}

#[test]
fn the_tabs_are_studios_in_studios_order() {
    let labels: Vec<&str> = Tab::ALL.iter().map(|tab| tab.label()).collect();
    // Studio 0.748: Home, Avatar, UI, Script, Model, Plugins. Test is this
    // editor's own, with Studio's test controls on it.
    assert_eq!(
        labels,
        ["Home", "Avatar", "UI", "Script", "Model", "Test", "Plugins"]
    );
}

#[test]
fn every_command_is_on_some_tab() {
    let shown: HashSet<Item> = Tab::ALL
        .into_iter()
        .flat_map(|tab| tab_items(tab, ALL_ON))
        .collect();
    for item in every_ribbon_command() {
        assert!(shown.contains(&item), "{item:?} has no tab");
    }
}

#[test]
fn nothing_repeats_within_a_tab() {
    for tab in Tab::ALL {
        let items = tab_items(tab, ALL_ON);
        let unique: HashSet<Item> = items.iter().copied().collect();
        assert_eq!(unique.len(), items.len(), "{tab:?} lists a command twice");
    }
}

#[test]
fn only_studios_own_repeats_span_tabs() {
    let mut tabs_of: HashMap<Item, Vec<Tab>> = HashMap::new();
    for tab in Tab::ALL {
        for item in tab_items(tab, ALL_ON) {
            tabs_of.entry(item).or_default().push(tab);
        }
    }
    for (item, tabs) in tabs_of {
        if tabs.len() > 1 {
            assert!(
                STUDIO_REPEATS.contains(&item),
                "{item:?} is on {tabs:?}, Studio has it once"
            );
        }
    }
}

#[test]
fn studios_tabs_open_on_its_first_buttons() {
    assert_eq!(
        tab_items(Tab::Home, ALL_ON)[..3],
        [Item::Tools, Item::Dragger, Item::Snap]
    );
    assert_eq!(
        tab_items(Tab::Model, ALL_ON)[..3],
        [Item::Tools, Item::Dragger, Item::Snap]
    );
    assert_eq!(
        groups(Tab::Home, ALL_ON)[1],
        [
            Item::Part,
            Item::Terrain,
            Item::Character,
            Item::Gui,
            Item::Script,
            Item::Import
        ]
    );
    assert_eq!(groups(Tab::Avatar, ALL_ON)[1], [Item::AvatarSettings]);
    assert_eq!(groups(Tab::Ui, ALL_ON)[0], [Item::Gui]);
    assert_eq!(
        groups(Tab::Script, ALL_ON)[0],
        [Item::Script, Item::Format, Item::Find]
    );
    let model = tab_items(Tab::Model, ALL_ON);
    let at = |item| model.iter().position(|i| *i == item).unwrap();
    // Pivot, Part, Material…Anchor, Align, Union…: Studio's order.
    assert!(at(Item::Pivot) < at(Item::Part));
    assert!(at(Item::Anchor) < at(Item::Align));
    assert!(at(Item::Align) < at(Item::SolidModeling));
}

#[test]
fn beta_commands_stay_hidden_with_their_beta_off() {
    let off = Gates::default();
    let all: Vec<Item> = Tab::ALL
        .into_iter()
        .flat_map(|tab| tab_items(tab, off))
        .collect();
    // Update planning is still a beta.
    assert!(
        !all.contains(&Item::UpdatePlanning),
        "Update Planning shows with its beta off"
    );
    // Pseudo-localization and Local Run's docks graduated: always shown.
    for graduated in [
        Item::PseudoLoc,
        Item::Dock(Panel::RemoteInspector),
        Item::Dock(Panel::LeakFinder),
        Item::Dock(Panel::LoadTest),
    ] {
        assert!(
            all.contains(&graduated),
            "{graduated:?} is missing with no beta set"
        );
    }
    assert!(all.contains(&Item::Test) && all.contains(&Item::Dock(Panel::Playtests)));
    let planning_on = Gates {
        update_planning: true,
    };
    assert!(tab_items(Tab::Home, planning_on).contains(&Item::UpdatePlanning));
}

#[test]
fn no_group_is_left_empty() {
    for gates in [ALL_ON, Gates::default()] {
        for tab in Tab::ALL {
            assert!(groups(tab, gates).iter().all(|group| !group.is_empty()));
        }
    }
}

/// What a compacted page still offers, the More menu opened up.
fn offered(groups: Vec<Vec<Item>>, gates: Gates) -> Vec<Item> {
    fn open(item: Item, gates: Gates, out: &mut Vec<Item>) {
        match item {
            Item::More(items) => items
                .iter()
                .filter(|&&item| shown(item, gates))
                .for_each(|&item| open(item, gates, out)),
            item => out.push(item),
        }
    }
    let mut out = Vec::new();
    groups
        .into_iter()
        .flatten()
        .for_each(|item| open(item, gates, &mut out));
    out.sort_by_key(|item| format!("{item:?}"));
    out
}

#[test]
fn a_tighter_ribbon_keeps_every_command() {
    for gates in [ALL_ON, Gates::default()] {
        for tab in Tab::ALL {
            let full = offered(groups(tab, gates), gates);
            for level in 0..=compact_levels(tab) {
                let tight = compacted(tab, groups(tab, gates), level);
                assert!(tight.iter().all(|group| !group.is_empty()));
                assert_eq!(offered(tight, gates), full, "{tab:?} at level {level}");
            }
        }
    }
}

/// Studio 0.748 keeps every one of its own buttons a full tile at any
/// window width (it scrolls its ribbon instead): only this editor's extras
/// fold, into one More dropdown.
#[test]
fn only_our_extras_fold_and_studio_s_buttons_stay_tiles() {
    for tab in [Tab::Home, Tab::Model] {
        let full = groups(tab, ALL_ON);
        let tight = compacted(tab, full.clone(), 1);
        let more: Vec<Item> = tight
            .iter()
            .flatten()
            .filter_map(|item| match item {
                Item::More(items) => Some(items.to_vec()),
                _ => None,
            })
            .flatten()
            .collect();
        assert!(!more.is_empty(), "{tab:?} has nothing to fold");
        let kept: Vec<Item> = full
            .into_iter()
            .flatten()
            .filter(|item| !more.contains(item))
            .collect();
        let tiles: Vec<Item> = tight
            .into_iter()
            .flatten()
            .filter(|item| !matches!(item, Item::More(_)))
            .collect();
        assert_eq!(tiles, kept, "{tab:?}");
    }
    assert!(more_free(
        Tab::Model,
        &[Item::Group, Item::Lock, Item::SolidModeling]
    ));
    assert!(more_free(
        Tab::Home,
        &[Item::Group, Item::Ungroup, Item::Lock, Item::Anchor]
    ));
}

fn more_free(tab: Tab, items: &[Item]) -> bool {
    compacted(tab, groups(tab, ALL_ON), compact_levels(tab))
        .iter()
        .flatten()
        .filter(|item| items.contains(item))
        .count()
        == items.len()
}

/// Every tab can still go dense once its extras have folded, so a window too
/// narrow for full tiles keeps Studio's buttons on screen instead of
/// scrolling them away; only the last step is dense.
#[test]
fn every_tab_ends_dense_after_its_fold() {
    for tab in Tab::ALL {
        let last = compact_levels(tab);
        assert!(dense(tab, last), "{tab:?}");
        assert!((0..last).all(|level| !dense(tab, level)), "{tab:?}");
    }
}

/// Studio 0.748's Model tab: Attachment, Constraint and Weld after Part
/// and Effect, Texture between Color and Group; Home's Assets beside
/// Toolbox.
#[test]
fn models_joint_tools_texture_and_homes_assets_sit_where_studio_has_them() {
    let model = groups(Tab::Model, ALL_ON);
    let effect = model
        .iter()
        .position(|g| g == &[Item::Part, Item::Effect])
        .unwrap();
    assert_eq!(model[effect + 1], [Item::Joints]);
    let flags = &model[effect + 2];
    let color = flags.iter().position(|&i| i == Item::Color).unwrap();
    assert_eq!(flags[color + 1], Item::Texture);
    let home = tab_items(Tab::Home, ALL_ON);
    let toolbox = home
        .iter()
        .position(|&i| i == Item::Dock(Panel::Toolbox))
        .unwrap();
    assert_eq!(home[toolbox + 1], Item::Dock(Panel::AssetManager));
}
