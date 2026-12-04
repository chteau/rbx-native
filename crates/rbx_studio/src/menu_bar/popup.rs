//! One title's dropdown, built from the `OwnedMenu` items `menu_bar::menus`
//! declares.
//!
//! The toolkit builds the same thing from the same structures internally, but
//! only for its own `AppMenuBar`, the entry point is `pub(super)` to it, so
//! this is that translation, written out against `PopupMenu`'s public
//! builders. Nothing here is a behaviour change from what the toolkit did:
//! an action item keeps its checked and disabled state, a separator stays a
//! separator, and the component still owns everything below that.

use gpui_kit::component::kbd::Kbd;
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::tokens;

/// The rows that commit or destroy. The toolkit sizes an ordinary item at
/// 26px and offers no per-item height, but its `ElementItem` takes any
/// element and keeps the action, the disabled state and keyboard
/// navigation, so these rows are drawn as elements 44px tall (WCAG 2.5.5)
/// with the shortcut hint rendered the way the toolkit's own rows do.
///
/// A bare label centred in 44px read as blank gaps around these rows
/// between the 26px ones, so each carries a second line saying what it
/// does: the height is the target, and now it holds something.
///
/// A row whose command lives in the shortcuts registry is drawn the same
/// way at its ordinary height: the toolkit only finds a hint in GPUI's
/// keymap, and most of those commands (New, Open, Undo, Copy…) are keys
/// `Shell` matches itself, so the registry is the only place that knows
/// them and the toolkit's own row would show none.
pub(super) const PRIMARY_ROWS: [(&str, &str); 4] = [
    ("Save to File", key!("menubar-save-file-detail")),
    ("Save to Roblox", key!("menubar-save-roblox-detail")),
    ("Publish", key!("menubar-publish-detail")),
    ("Delete", key!("menubar-delete-detail")),
];

/// The second line of the row labelled `name`; [`PRIMARY_ROWS`] names each
/// row in English, whatever language the label is drawn in.
fn primary_detail(name: &str) -> Option<&'static str> {
    PRIMARY_ROWS.iter().find_map(|&(row, detail)| {
        let label = match row {
            "Save to File" => t!("menubar-save-file"),
            "Save to Roblox" => t!("menubar-save-roblox"),
            "Publish" => t!("menubar-publish"),
            "Delete" => t!("menubar-delete"),
            other => other,
        };
        (label == name).then(|| crate::i18n::text(detail))
    })
}

/// How far down the window a dropdown starts (the title bar, the menu row
/// and the popup's own offset), plus the anchor's 8px margin below it.
const BAR_BOTTOM: Pixels = px(80.);

/// How tall a dropdown may grow: down to the window's bottom or the
/// screen's usable bottom, whichever comes first, never below one row.
pub(super) fn menu_room(
    viewport: Pixels,
    window_top: Pixels,
    screen_bottom: Option<Pixels>,
) -> Pixels {
    let bottom = match screen_bottom {
        Some(screen) => viewport.min(screen - window_top),
        None => viewport,
    };
    (bottom - BAR_BOTTOM).max(tokens::primary_target())
}

/// `action_context` is where an item's action dispatches from, the handle
/// focus was on before the bar took it, so a command reads the same world it
/// would have if its shortcut had been typed instead.
pub(super) fn dropdown(
    items: &[OwnedMenuItem],
    action_context: Option<FocusHandle>,
    window: &mut Window,
    cx: &mut App,
) -> Entity<PopupMenu> {
    let items = items.to_vec();
    // Room under the bar. The File menu is taller than a 1080p window at
    // 125 %, and the anchor's snap then pushed it up over the bar itself;
    // capped here it stays under its title and scrolls instead.
    // A window taller than its screen (a 1456×819 Mac keeps the size it was
    // opened at elsewhere) would let the menu run off the bottom, so the
    // screen's usable bottom caps it too.
    let room = menu_room(
        window.viewport_size().height,
        window.bounds().origin.y,
        window
            .display(cx)
            .map(|display| display.visible_bounds().bottom()),
    );
    // Read once as the menu opens: a command that needs Roblox reads
    // "You're offline" beside its name, greyed out.
    let offline = crate::offline::blocked();
    PopupMenu::build(window, cx, move |menu, window, cx| {
        let menu = add_items(menu, &items, &action_context, offline, window, cx);
        menu.scrollable(true)
            .max_h(room)
            .when_some(action_context, |menu, context| menu.action_context(context))
    })
}

/// Folds `items` onto `menu`, drawing a nested dropdown for each submenu.
/// Separate so a submenu's items go through the same translation (the
/// primary-row elements, the offline readout and the keyboard hints) as the
/// top level.
fn add_items(
    menu: PopupMenu,
    items: &[OwnedMenuItem],
    action_context: &Option<FocusHandle>,
    offline: bool,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    items.iter().fold(menu, |menu, item| match item {
        OwnedMenuItem::Action {
            name,
            action,
            checked,
            disabled,
            ..
        } if primary_detail(name).is_some()
            || crate::shortcuts::command_for_action(action.as_ref()).is_some()
            || (offline && crate::offline::needs_roblox(action.as_ref())) =>
        {
            let (label, shortcut_action) = (name.clone(), action.boxed_clone());
            let cut_off = offline && crate::offline::needs_roblox(action.as_ref());
            // Offline, the reason sits where the shortcut would, on the
            // row's own line: a second line under every greyed command
            // made the File menu taller than a 1080p screen.
            let detail = (!cut_off).then(|| primary_detail(name)).flatten();
            let row_height = if detail.is_some() {
                tokens::primary_target()
            } else {
                px(0.)
            };
            let context = action_context.clone();
            menu.item(
                PopupMenuItem::element(move |window, _| {
                    let hint = context
                        .as_ref()
                        .and_then(|handle| {
                            Kbd::binding_for_action_in(shortcut_action.as_ref(), handle, window)
                        })
                        .or_else(|| {
                            Kbd::binding_for_action(shortcut_action.as_ref(), None, window)
                        });
                    let hint = hint.filter(|_| !cut_off);
                    let fallback = match hint {
                        Some(_) => None,
                        None if cut_off => Some(crate::offline::TIP.to_owned()),
                        None => crate::shortcuts::command_for_action(shortcut_action.as_ref())
                            .and_then(crate::shortcuts::hint),
                    };
                    h_flex()
                        .debug_selector(|| format!("menu-row-{label}"))
                        .w_full()
                        .min_h(row_height)
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(v_flex().child(label.clone()).children(detail.map(|detail| {
                            div().text_xs().text_color(tokens::text3()).child(detail)
                        })))
                        .children(
                            hint.map(|kbd| kbd.p_0().border_0().bg(gpui::transparent_white())),
                        )
                        .children(
                            fallback.map(|text| {
                                div().text_sm().text_color(tokens::text3()).child(text)
                            }),
                        )
                })
                .action(action.boxed_clone())
                .checked(*checked)
                .disabled(*disabled || cut_off),
            )
        }
        OwnedMenuItem::Action {
            name,
            action,
            checked,
            disabled,
            ..
        } => menu.menu_with_check_and_disabled(
            name.clone(),
            *checked,
            action.boxed_clone(),
            *disabled,
        ),
        OwnedMenuItem::Separator => menu.separator(),
        OwnedMenuItem::Submenu(sub) => {
            let title = sub.name.clone();
            let sub_items = sub.items.clone();
            let context = action_context.clone();
            menu.submenu(title, window, cx, move |menu, window, cx| {
                let menu = add_items(menu, &sub_items, &context, offline, window, cx);
                menu.when_some(context.clone(), |menu, handle| menu.action_context(handle))
            })
        }
        // There is nothing sensible to draw for an OS-managed menu on this
        // platform.
        OwnedMenuItem::SystemMenu(_) => menu,
    })
}
