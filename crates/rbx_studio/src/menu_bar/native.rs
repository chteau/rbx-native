//! macOS's own menu bar: the app menu, then the in-window bar's menus, so
//! the system bar names this app instead of whichever one was in front
//! before. Every item dispatches the same action as its in-window twin.

use gpui_kit::component::input::SelectAll;
use gpui_kit::*;

use super::{menus, MenuAbout, MenuQuit, MenuStudioSettings, Template};

actions!(menu_bar, [MenuHide, MenuHideOthers, MenuShowAll]);

pub(super) fn install(cx: &mut App) {
    cx.on_action(|_: &MenuHide, cx| cx.hide());
    cx.on_action(|_: &MenuHideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &MenuShowAll, cx| cx.unhide_other_apps());
    cx.bind_keys([
        KeyBinding::new("cmd-h", MenuHide, None),
        KeyBinding::new("alt-cmd-h", MenuHideOthers, None),
    ]);
    name_process();
    set(&[], cx);
}

/// AppKit titles the app menu (and Force Quit, the Dock's tooltip for an
/// unbundled binary) after the process, which is the binary's file name.
fn name_process() {
    let name = objc2_foundation::NSString::from_str("RbxNative");
    objc2_foundation::NSProcessInfo::processInfo().setProcessName(&name);
}

/// Rebuilt with the in-window bar, whose Edit menu lists the user's
/// templates.
pub(super) fn set(templates: &[Template], cx: &App) {
    let app = Menu::new("RbxNative").items([
        MenuItem::action("About RbxNative", MenuAbout),
        MenuItem::separator(),
        MenuItem::action("Settings\u{2026}", MenuStudioSettings),
        MenuItem::separator(),
        MenuItem::os_submenu("Services", SystemMenuType::Services),
        MenuItem::separator(),
        MenuItem::action("Hide RbxNative", MenuHide),
        MenuItem::action("Hide Others", MenuHideOthers),
        MenuItem::action("Show All", MenuShowAll),
        MenuItem::separator(),
        MenuItem::action("Quit RbxNative", MenuQuit),
    ]);
    cx.set_menus(std::iter::once(app).chain(menus(templates).into_iter().map(menu)));
}

fn menu(owned: OwnedMenu) -> Menu {
    let mut items: Vec<MenuItem> = owned.items.into_iter().map(item).collect();
    if owned.name.as_ref() == "Edit" {
        // The focused text field's; the place itself has no select-all.
        items.push(MenuItem::separator());
        items.push(MenuItem::action("Select All", SelectAll));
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
        } => MenuItem::Action {
            name: name.into(),
            disabled: disabled
                || (crate::offline::needs_roblox(action.as_ref()) && crate::offline::blocked()),
            action,
            os_action,
            checked,
        },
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
