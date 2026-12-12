use gpui_kit::{Action, OwnedMenu, OwnedMenuItem};

use super::menus::{menus_with, Betas};
use super::{MenuPluginButton, PluginMenu};

fn plugins_menu(plugins: &[PluginMenu]) -> OwnedMenu {
    menus_with(&[], plugins, Betas::default())
        .into_iter()
        .find(|menu| menu.name == "Plugins")
        .expect("a Plugins menu")
}

fn toolbar(name: &str, buttons: &[(u32, &str, bool)]) -> PluginMenu {
    PluginMenu {
        toolbar: name.into(),
        buttons: buttons
            .iter()
            .map(|&(id, text, enabled)| (id, text.into(), enabled))
            .collect(),
    }
}

#[test]
fn with_no_plugin_toolbar_the_plugins_menu_is_only_its_own_commands() {
    let menu = plugins_menu(&[]);
    assert_eq!(menu.items.len(), 5);
    assert!(!menu
        .items
        .iter()
        .any(|item| matches!(item, OwnedMenuItem::Submenu(_))));
}

/// Studio 0.750 lists each plugin toolbar as a submenu of Plugins, after a
/// separator, in the order the toolbars were made, its buttons inside by
/// their text, and a toolbar with no buttons not at all.
#[test]
fn each_plugin_toolbar_is_a_submenu_of_its_buttons() {
    let menu = plugins_menu(&[
        toolbar("UI Labs", &[(1, "UI Labs", true), (2, "Stop", false)]),
        toolbar("Empty", &[]),
        toolbar("rbx-native", &[(5, "Presence", true)]),
    ]);
    assert!(matches!(menu.items[5], OwnedMenuItem::Separator));
    let subs: Vec<_> = menu
        .items
        .iter()
        .filter_map(|item| match item {
            OwnedMenuItem::Submenu(sub) => Some(sub),
            _ => None,
        })
        .collect();
    let names: Vec<&str> = subs.iter().map(|sub| sub.name.as_ref()).collect();
    assert_eq!(names, ["UI Labs", "rbx-native"]);

    let rows: Vec<(String, bool, Box<dyn Action>)> = subs[0]
        .items
        .iter()
        .filter_map(|item| match item {
            OwnedMenuItem::Action {
                name,
                action,
                disabled,
                checked,
                ..
            } => {
                assert!(!checked, "Studio shows no check on a plugin button");
                Some((name.to_string(), *disabled, action.boxed_clone()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(rows.len(), 2);
    assert_eq!((rows[0].0.as_str(), rows[0].1), ("UI Labs", false));
    assert!(rows[0].2.partial_eq(&MenuPluginButton { id: 1 }));
    assert_eq!((rows[1].0.as_str(), rows[1].1), ("Stop", true));
    assert!(rows[1].2.partial_eq(&MenuPluginButton { id: 2 }));
}
