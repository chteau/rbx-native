use gpui_kit::{Action, OwnedMenuItem};

use super::menus::{menus_with, Betas};
use super::{
    menus, MenuAbout, MenuClosePlace, MenuExportFbx, MenuExportGltf, MenuInsertTemplate,
    MenuLinkRobloxPlace, MenuMergePlace, MenuOpenAutoSaves, MenuOpenLogs, MenuPlaceholder,
    MenuPublishToRoblox, MenuSave, MenuSaveToFile, MenuSaveToRoblox, MenuVersionHistory,
};
use crate::script_templates::Template;

/// Every item in the bar either does something or is visibly greyed out.
/// The two halves are one invariant, not two: an enabled item wired to
/// [`MenuPlaceholder`] would look live and do nothing, and a disabled item
/// wired to a real command would hide a feature the editor actually has.
#[test]
fn a_placeholder_item_is_exactly_the_set_of_disabled_items() {
    let placeholder = MenuPlaceholder.name();
    for menu in menus(&[]) {
        for item in menu.items {
            let OwnedMenuItem::Action {
                name,
                action,
                disabled,
                ..
            } = item
            else {
                continue;
            };
            assert_eq!(
                action.name() == placeholder,
                disabled,
                "{} ⟩ {name}",
                menu.name
            );
        }
    }
}

/// The five titles the rest of this module's doc comment describes, in the
/// order Studio itself puts them, Help last as every app does; a reordering
/// here changes what F10 lands on, so it is worth being deliberate about.
#[test]
fn the_bar_holds_studios_seven_titles_in_order() {
    let names: Vec<String> = menus(&[])
        .iter()
        .map(|menu| menu.name.to_string())
        .collect();
    assert_eq!(
        names,
        ["File", "Edit", "View", "Plugins", "Test", "Window", "Help"]
    );
}

/// Help holds Studio's Documentation and Developer Forum, then the logs
/// folder and About RbxNative, the way to the version and the credits.
#[test]
fn help_opens_the_docs_the_forum_the_logs_and_about() {
    let help = menu("Help");
    assert_eq!(
        action_names(&help),
        [
            "Documentation",
            "Developer Forum",
            "Open Logs Folder",
            "About RbxNative"
        ]
    );
    assert!(help.items.iter().any(|item| matches!(
        item,
        OwnedMenuItem::Action { name, action, .. }
            if name == "About RbxNative" && action.partial_eq(&MenuAbout)
    )));
    assert!(help.items.iter().any(|item| matches!(
        item,
        OwnedMenuItem::Action { name, action, .. }
            if name == "Open Logs Folder" && action.partial_eq(&MenuOpenLogs)
    )));
}

/// A menu whose first entry is a separator draws a stray rule at the top,
/// and `PopupMenu::separator` silently drops a leading one, so a menu that
/// starts with one would quietly lose it rather than fail.
#[test]
fn no_menu_opens_or_closes_on_a_separator() {
    for menu in menus(&[]) {
        let separator =
            |item: Option<&OwnedMenuItem>| matches!(item, Some(OwnedMenuItem::Separator));
        assert!(
            !separator(menu.items.first()),
            "{} starts on a rule",
            menu.name
        );
        assert!(
            !separator(menu.items.last()),
            "{} ends on a rule",
            menu.name
        );
    }
}

/// Auto-Recovery's copies are reachable from File, as Studio's are, and
/// the item is live rather than one more placeholder.
#[test]
fn file_opens_the_auto_saves_folder() {
    let file = menus(&[])
        .into_iter()
        .find(|menu| menu.name == "File")
        .expect("a File menu");
    let found = file.items.iter().any(|item| {
        matches!(
            item,
            OwnedMenuItem::Action { name, action, disabled: false, .. }
                if name == "Open Auto Saves" && action.partial_eq(&MenuOpenAutoSaves)
        )
    });
    assert!(found);
}

/// Close Place is live and sits under the opens, where Studio files it.
#[test]
fn file_closes_the_place_under_open() {
    let file = menus(&[])
        .into_iter()
        .find(|menu| menu.name == "File")
        .expect("a File menu");
    let names: Vec<&str> = file
        .items
        .iter()
        .filter_map(|item| match item {
            OwnedMenuItem::Action { name, .. } => Some(name.as_ref()),
            _ => None,
        })
        .collect();
    let close = names.iter().position(|name| *name == "Close Place");
    let open = names
        .iter()
        .position(|name| *name == "Open from File\u{2026}");
    assert_eq!(close, open.map(|at| at + 2));
    assert!(file.items.iter().any(|item| matches!(
        item,
        OwnedMenuItem::Action { name, action, disabled: false, .. }
            if name == "Close Place" && action.partial_eq(&MenuClosePlace)
    )));
}

/// Save and Publish to Roblox are two live, distinct commands, not one
/// placeholder, and not the local Save under another name.
#[test]
fn file_saves_and_publishes_to_roblox_as_two_live_commands() {
    let file = menus(&[])
        .into_iter()
        .find(|menu| menu.name == "File")
        .expect("a File menu");
    let live = |label: &str, wanted: &dyn Action| {
        file.items.iter().any(|item| {
            matches!(
                item,
                OwnedMenuItem::Action { name, action, disabled: false, .. }
                    if name == label && action.partial_eq(wanted)
            )
        })
    };
    assert!(live("Save to Roblox", &MenuSaveToRoblox));
    assert!(live("Publish", &MenuPublishToRoblox));
    assert!(live("Link to Roblox Place\u{2026}", &MenuLinkRobloxPlace));
    assert!(live("Version History\u{2026}", &MenuVersionHistory));
    assert!(live("Merge Place\u{2026}", &MenuMergePlace));
    // The whole place to a local file of the user's naming, and as glTF:
    // live, and neither one Ctrl+S's own Save.
    assert!(live("Save to File", &MenuSave));
    assert!(live("Save to File As\u{2026}", &MenuSaveToFile));
    assert!(live("Export as glTF\u{2026}", &MenuExportGltf));
    assert!(live("Export as FBX\u{2026}", &MenuExportFbx));
}

/// The settings windows and the templates window open from File's tail,
/// Studio's three in Studio's order, then Open Auto Saves last.
#[test]
fn file_ends_with_the_settings_then_auto_saves() {
    let file = menus(&[])
        .into_iter()
        .find(|menu| menu.name == "File")
        .expect("a File menu");
    let names: Vec<String> = file
        .items
        .iter()
        .filter_map(|item| match item {
            OwnedMenuItem::Action { name, .. } => Some(name.to_string()),
            _ => None,
        })
        .collect();
    assert_eq!(
        names[names.len() - 6..],
        [
            "Studio Settings\u{2026}",
            "Beta Features\u{2026}",
            "Customize Shortcuts\u{2026}",
            "Connect an AI Assistant\u{2026}",
            "Script Templates\u{2026}",
            "Open Auto Saves"
        ]
    );
}

/// The user's templates close Edit after a separator (a long list must not
/// push the inserts off the screen), labelled the way the ribbon's Script
/// menu labels them, each running the template at its own index.
#[test]
fn the_users_templates_close_the_edit_menu() {
    let templates = [
        Template {
            class: "Script",
            name: "Enemy AI".into(),
            source: String::new(),
        },
        Template {
            class: "ModuleScript",
            name: "Signal".into(),
            source: String::new(),
        },
    ];
    let model = menus(&templates)
        .into_iter()
        .find(|menu| menu.name == "Edit")
        .expect("an Edit menu");
    let names: Vec<String> = model
        .items
        .iter()
        .filter_map(|item| match item {
            OwnedMenuItem::Action { name, .. } => Some(name.to_string()),
            _ => None,
        })
        .collect();
    assert_eq!(
        names[names.len() - 3..],
        [
            "Unmark Shared",
            "Insert Enemy AI (Script)",
            "Insert Signal (ModuleScript)"
        ]
    );
    let n = model.items.len();
    assert!(matches!(model.items[n - 3], OwnedMenuItem::Separator));

    let second = model
        .items
        .iter()
        .find_map(|item| match item {
            OwnedMenuItem::Action { name, action, .. }
                if name == "Insert Signal (ModuleScript)" =>
            {
                Some(action.boxed_clone())
            }
            _ => None,
        })
        .unwrap();
    assert!(second.partial_eq(&MenuInsertTemplate { index: 1 }));
}

/// WCAG 2.5.5: Save to File, Save to Roblox, Publish to Roblox and Delete
/// are drawn as 44px element rows (see `popup::PRIMARY_ROWS`), measured
/// through the toolkit's own popup layout.
#[gpui_kit::test]
fn the_primary_menu_rows_lay_out_at_least_44_tall(cx: &mut gpui_kit::TestAppContext) {
    use gpui_kit::ParentElement as _;
    let selectors: Vec<&'static str> = super::popup::PRIMARY_ROWS
        .iter()
        .map(|(name, _)| &*Box::leak(format!("menu-row-{name}").into_boxed_str()))
        .collect();
    let mut found = 0;
    for menu in menus(&[]) {
        let items = menu.items.clone();
        let sizes = crate::probe::bounds_of(cx, &selectors, 900., move |window, cx| {
            gpui_kit::div().child(super::popup::dropdown(&items, None, window, cx))
        });
        for (selector, size) in sizes {
            assert!(
                f32::from(size.height) >= 44.,
                "{selector} is {:?} tall",
                size.height
            );
            found += 1;
        }
    }
    assert_eq!(
        found,
        selectors.len(),
        "every primary row exists in some menu"
    );
}

/// New and Open… are keys `Shell` matches itself, not GPUI keymap entries,
/// so their hint has to come from the shortcuts registry: both rows are drawn
/// as hinted element rows, and the registry has a key for each.
#[gpui_kit::test]
fn file_new_and_open_show_their_registry_shortcut(cx: &mut gpui_kit::TestAppContext) {
    use gpui_kit::ParentElement as _;
    let file = menus(&[])
        .into_iter()
        .find(|menu| menu.name == "File")
        .unwrap();
    for name in ["New", "Open from File…"] {
        let action = file
            .items
            .iter()
            .find_map(|item| match item {
                OwnedMenuItem::Action {
                    name: n, action, ..
                } if n == name => Some(action.boxed_clone()),
                _ => None,
            })
            .unwrap();
        let command = crate::shortcuts::command_for_action(action.as_ref()).unwrap();
        assert!(
            crate::shortcuts::hint(command).is_some(),
            "{name} has no key"
        );
    }
    let items = file.items.clone();
    let found = crate::probe::bounds_of(
        cx,
        &["menu-row-New", "menu-row-Open from File…"],
        900.,
        move |window, cx| gpui_kit::div().child(super::popup::dropdown(&items, None, window, cx)),
    );
    assert_eq!(found.len(), 2);
}

fn menu(name: &str) -> gpui_kit::OwnedMenu {
    menus_with(&[], ALL_BETAS)
        .into_iter()
        .find(|menu| menu.name == name)
        .unwrap_or_else(|| panic!("no {name} menu"))
}

fn action_names(menu: &gpui_kit::OwnedMenu) -> Vec<String> {
    menu.items
        .iter()
        .filter_map(|item| match item {
            OwnedMenuItem::Action { name, .. } => Some(name.to_string()),
            _ => None,
        })
        .collect()
}

const ALL_BETAS: Betas = Betas {
    update_planning: true,
    local_run: true,
    pseudo_loc: true,
    require_graph: true,
};

/// Studio's Window menu opens on its five, in its order, and every dock
/// this editor has is in it: a dock closed from its own tab comes back
/// from here.
#[test]
fn window_holds_studios_docks_first_and_every_dock() {
    let window = action_names(&menu("Window"));
    assert_eq!(
        window[..5],
        [
            "Toolbox",
            "Properties",
            "Explorer",
            "Output",
            "Insert Object\u{2026}"
        ]
    );
    for dock in [
        "Terrain Editor",
        "Collaborators",
        "Call Stack",
        "Watch",
        "Input Actions",
        "Localization",
        "MicroProfiler",
        "Command Bar",
        "Find in Place",
        "Script Analysis",
        "Viewport",
        "Style Editor",
        "Layers",
        "Loren",
        "Security Audit",
        "Pre-publish Check",
        "Require Graph",
        "Playtests",
        "Remote Inspector",
        "Leak Finder",
        "Load Test",
    ] {
        assert!(window.iter().any(|name| name == dock), "no {dock}");
    }
    assert_eq!(window.last().map(String::as_str), Some("Reset Layout"));
}

/// The debugging tools Studio's View tab holds, also in Window.
const IN_VIEW_AND_WINDOW: [&str; 3] = ["Remote Inspector", "Leak Finder", "MicroProfiler"];

/// No command is listed twice across the bar but the debugging tools View
/// and Window both hold, as Studio's View tab and Window menu do.
#[test]
fn no_item_is_in_two_menus() {
    let mut seen = std::collections::HashSet::new();
    for menu in menus_with(&[], ALL_BETAS) {
        for name in action_names(&menu) {
            let shared = IN_VIEW_AND_WINDOW.contains(&name.as_str())
                && ["View", "Window"].contains(&menu.name.as_ref());
            assert!(
                seen.insert(name.clone()) || shared,
                "{name} is listed twice"
            );
        }
    }
}

#[test]
fn view_holds_the_debugging_tools_too() {
    let view = action_names(&menu("View"));
    let window = action_names(&menu("Window"));
    for tool in IN_VIEW_AND_WINDOW {
        assert!(view.iter().any(|name| name == tool), "no {tool} in View");
        assert!(
            window.iter().any(|name| name == tool),
            "no {tool} in Window"
        );
    }
}

/// Every beta's items go with its beta.
#[test]
fn beta_items_stay_out_with_their_beta_off() {
    let off: Vec<String> = menus_with(&[], Betas::default())
        .iter()
        .flat_map(action_names)
        .collect();
    for gated in [
        "Update Planning\u{2026}",
        "Run (local)",
        "Localization",
        "MicroProfiler",
        "Require Graph",
        "Remote Inspector",
        "Leak Finder",
        "Load Test",
    ] {
        assert!(!off.iter().any(|name| name == gated), "{gated} shows");
    }
    let on = action_names(&menu("Test"));
    assert_eq!(on, ["Play", "Run (local)", "Stop", "Controller Emulator"]);
}

/// The commands that left the old Model menu are all still in the bar.
#[test]
fn the_old_model_menu_items_all_have_a_new_home() {
    let all: Vec<String> = menus_with(&[], ALL_BETAS)
        .iter()
        .flat_map(action_names)
        .collect();
    for name in [
        "Insert Part",
        "Insert Folder",
        "Insert Script",
        "Insert LocalScript",
        "Insert ModuleScript",
        "Insert ModuleScript (Class)",
        "Insert Object\u{2026}",
        "Insert Mesh\u{2026}",
        "Insert Rig\u{2026}",
        "Import 3D Model\u{2026}",
        "Import Image\u{2026}",
        "Mark as Shared",
        "Unmark Shared",
        "Group",
        "Ungroup",
        "Run (local)",
    ] {
        assert!(all.iter().any(|n| n == name), "{name} was dropped");
    }
}

/// A window taller than its screen (1456×819 here) still keeps a dropdown
/// on the screen; one that fits is capped by its own bottom.
#[test]
fn a_dropdown_stops_at_the_screen_bottom() {
    use super::popup::menu_room;
    use gpui_kit::px;
    assert_eq!(
        menu_room(px(1000.), px(25.), Some(px(819.))),
        px(819. - 25. - 80.)
    );
    assert_eq!(menu_room(px(600.), px(25.), Some(px(819.))), px(600. - 80.));
    assert_eq!(menu_room(px(600.), px(0.), None), px(520.));
    assert!(menu_room(px(50.), px(0.), None) > px(0.));
}
