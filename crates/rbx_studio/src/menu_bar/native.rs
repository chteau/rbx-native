//! macOS's own menu bar: the app menu, then the in-window bar's menus, so
//! the system bar names this app instead of whichever one was in front
//! before. Every item dispatches the same action as its in-window twin.

use gpui_kit::component::input::SelectAll;
use gpui_kit::*;

use super::{menus, MenuAbout, MenuQuit, MenuStudioSettings, Template};

actions!(
    menu_bar,
    [
        MenuHide,
        MenuHideOthers,
        MenuShowAll,
        /// What a disabled item points at in the system bar. Nothing
        /// handles it, and that's the point: AppKit asks GPUI whether each
        /// item may be chosen (`validateMenuItem:`), GPUI answers from
        /// whether its action has a handler and never looks at the item's
        /// own `disabled`, so an offline Publish or a `MenuPlaceholder`
        /// (handled, by a no-op) stayed enabled. An action with no
        /// handler is the one answer AppKit greys out.
        MenuUnavailable,
    ]
);

pub(super) fn install(cx: &mut App) {
    cx.on_action(|_: &MenuHide, cx| cx.hide());
    cx.on_action(|_: &MenuHideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &MenuShowAll, cx| cx.unhide_other_apps());
    cx.bind_keys([
        KeyBinding::new("cmd-h", MenuHide, None),
        KeyBinding::new("alt-cmd-h", MenuHideOthers, None),
    ]);
    name_process();
    set(&[], &[], cx);
}

/// AppKit titles the app menu (and Force Quit, the Dock's tooltip for an
/// unbundled binary) after the process, which is the binary's file name.
fn name_process() {
    let name = objc2_foundation::NSString::from_str("RbxNative");
    objc2_foundation::NSProcessInfo::processInfo().setProcessName(&name);
}

/// Rebuilt with the in-window bar, whose Edit menu lists the user's
/// templates and whose Plugins menu lists the plugins' toolbars.
pub(super) fn set(templates: &[Template], plugins: &[super::PluginMenu], cx: &App) {
    let app = Menu::new("RbxNative").items([
        MenuItem::action(t!("menubar-about"), MenuAbout),
        MenuItem::separator(),
        MenuItem::action(t!("menubar-app-settings"), MenuStudioSettings),
        MenuItem::separator(),
        MenuItem::os_submenu(t!("menubar-app-services"), SystemMenuType::Services),
        MenuItem::separator(),
        MenuItem::action(t!("menubar-app-hide"), MenuHide),
        MenuItem::action(t!("menubar-app-hide-others"), MenuHideOthers),
        MenuItem::action(t!("menubar-app-show-all"), MenuShowAll),
        MenuItem::separator(),
        MenuItem::action(t!("menubar-app-quit"), MenuQuit),
    ]);
    cx.set_menus(std::iter::once(app).chain(menus(templates, plugins).into_iter().map(menu)));
}

fn menu(owned: OwnedMenu) -> Menu {
    let mut items: Vec<MenuItem> = owned.items.into_iter().map(item).collect();
    if owned.name.as_ref() == t!("menubar-edit") {
        // The focused text field's; the place itself has no select-all.
        items.push(MenuItem::separator());
        items.push(MenuItem::action(t!("menubar-select-all"), SelectAll));
    }
    Menu::new(owned.name).items(items).disabled(owned.disabled)
}

fn item(owned: OwnedMenuItem) -> MenuItem {
    match owned {
        OwnedMenuItem::Separator => MenuItem::separator(),
        OwnedMenuItem::Submenu(owned) => MenuItem::submenu(menu(owned)),
        OwnedMenuItem::SystemMenu(owned) => MenuItem::os_submenu(owned.name, owned.menu_type),
        OwnedMenuItem::Action {
            name,
            action,
            os_action,
            checked,
            disabled,
        } => {
            let disabled = disabled
                || (crate::offline::needs_roblox(action.as_ref()) && crate::offline::blocked());
            if disabled {
                return MenuItem::Action {
                    name: name.into(),
                    action: Box::new(MenuUnavailable),
                    os_action: None,
                    checked,
                    disabled,
                };
            }
            MenuItem::Action {
                name: name.into(),
                disabled,
                action,
                os_action,
                checked,
            }
        }
    }
}

/// Whether the menu item running now was chosen by its key equivalent
/// rather than clicked. The Edit items show their keys (see
/// `shortcuts::apply_bindings`), but the editor's own key handlers already
/// ran for that key press without telling AppKit, which then fires the menu
/// item too: acting again would undo twice.
pub(super) fn picked_by_key(command: crate::shortcuts::Command) -> bool {
    use objc2_app_kit::{NSApplication, NSEventModifierFlags, NSEventType};
    let Some(main) = objc2::MainThreadMarker::new() else {
        return false;
    };
    let Some(event) = NSApplication::sharedApplication(main).currentEvent() else {
        return false;
    };
    if event.r#type() != NSEventType::KeyDown {
        return false;
    }
    let flags = event.modifierFlags();
    let chars = event
        .charactersIgnoringModifiers()
        .map(|s| s.to_string())
        .unwrap_or_default();
    // AppKit's own function keys (the arrows, F1 and up, forward delete)
    // come as private-use characters and always carry the Function flag,
    // which GPUI's keystroke for the same press leaves out.
    let code = chars.chars().next().map_or(0, u32::from);
    let function_key = (0xF700..=0xF747).contains(&code);
    let key = match chars.as_str() {
        "\u{7f}" => "backspace".to_owned(),
        "\u{f728}" => "delete".to_owned(),
        _ if (0xF704..=0xF726).contains(&code) => format!("f{}", code - 0xF703),
        other => other.to_lowercase(),
    };
    let keystroke = Keystroke {
        key,
        modifiers: Modifiers {
            control: flags.contains(NSEventModifierFlags::Control),
            alt: flags.contains(NSEventModifierFlags::Option),
            shift: flags.contains(NSEventModifierFlags::Shift),
            platform: flags.contains(NSEventModifierFlags::Command),
            function: flags.contains(NSEventModifierFlags::Function) && !function_key,
        },
        key_char: None,
    };
    crate::shortcuts::pressed(command, &keystroke)
}

#[cfg(test)]
mod tests {
    use gpui_kit::{MenuItem, OwnedMenuItem};

    use super::super::{MenuDocumentation, MenuPlaceholder};
    use super::{item, MenuUnavailable};

    fn owned(action: Box<dyn gpui_kit::Action>, disabled: bool) -> OwnedMenuItem {
        OwnedMenuItem::Action {
            name: "Item".into(),
            action,
            os_action: None,
            checked: false,
            disabled,
        }
    }

    #[test]
    fn a_disabled_item_points_at_nothing_the_app_handles() {
        match item(owned(Box::new(MenuPlaceholder), true)) {
            MenuItem::Action {
                action, disabled, ..
            } => {
                assert!(disabled);
                assert!(action.partial_eq(&MenuUnavailable));
            }
            _ => panic!("an action stays an action"),
        }
    }

    #[test]
    fn an_enabled_item_keeps_its_action() {
        match item(owned(Box::new(MenuDocumentation), false)) {
            MenuItem::Action { action, .. } => assert!(action.partial_eq(&MenuDocumentation)),
            _ => panic!("an action stays an action"),
        }
    }
}
