//! The bars' right-click menu: where the bar goes, Add to Toolbar for the
//! ribbon tile under the pointer, Remove for a toolbar button, and the way
//! to the toolbar editor.

use gpui_kit::assets::IconName;
use gpui_kit::*;

use super::super::layout::BarPlace;
use super::super::menu::{self, MenuId};
use super::super::Shell;
use super::{commands, BarId, MenuTarget, TILE};

impl Shell {
    /// A right-click on the ribbon (Row B, the strip, or a tile).
    pub(in crate::shell) fn open_ribbon_menu(
        &mut self,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tile = TILE.with(|tile| tile.borrow_mut().take());
        self.open_bar_menu(at, MenuTarget::Ribbon(tile), window, cx);
    }

    pub(super) fn open_bar_menu(
        &mut self,
        at: Point<Pixels>,
        target: MenuTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.bars_ui.menu = Some((at, target));
        menu::focus_for_pointer_menu(self, MenuId::BarContext, window, cx);
        cx.stop_propagation();
        cx.notify();
    }

    /// The open right-click menu, painted at the window's root.
    pub(in crate::shell) fn bar_menu(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (at, target) = self.bars_ui.menu.clone()?;
        let mut items = Vec::new();
        let bar = match &target {
            MenuTarget::Ribbon(tile) => {
                if let Some(tile) = tile {
                    items.extend(self.add_to_toolbar_items(tile));
                    items.push(menu::separator());
                }
                BarId::Ribbon
            }
            MenuTarget::Toolbar(name, button) => {
                if let Some(index) = *button {
                    let owner = name.clone();
                    items.push(
                        menu::item("Remove from Toolbar")
                            .icon(IconName::Minus)
                            .on_click(move |shell, cx| {
                                shell.layout.bars_mut().remove(&owner, index);
                                shell.save_settings();
                                cx.notify();
                            }),
                    );
                    items.push(menu::separator());
                }
                BarId::Toolbar(name.clone())
            }
        };
        let current = match &bar {
            BarId::Ribbon => Some(self.layout.bars().ribbon),
            BarId::Toolbar(name) => self.layout.bars().toolbar(name).map(|t| t.place),
        };
        for place in BarPlace::ALL {
            let bar = bar.clone();
            items.push(
                menu::item(place_label(place))
                    .checked(current == Some(place))
                    .on_click(move |shell, cx| shell.place_bar(&bar, place, cx)),
            );
        }
        items.push(menu::separator());
        match &bar {
            BarId::Ribbon => {
                items.push(
                    menu::item("New Toolbar")
                        .icon(IconName::Plus)
                        .on_click(|shell, cx| shell.new_toolbar(None, cx)),
                );
                items.push(
                    menu::item("Customize Toolbars\u{2026}")
                        .icon(IconName::Settings2)
                        .on_click(|shell, cx| shell.open_toolbar_editor(None, cx)),
                );
            }
            BarId::Toolbar(name) => {
                let edit = name.clone();
                items.push(
                    menu::item(format!("Customize {name}\u{2026}"))
                        .icon(IconName::Settings2)
                        .on_click(move |shell, cx| {
                            shell.open_toolbar_editor(Some(edit.clone()), cx)
                        }),
                );
                let gone = name.clone();
                items.push(
                    menu::item(format!("Delete {name}"))
                        .icon(IconName::Trash)
                        .on_click(move |shell, cx| {
                            shell.layout.bars_mut().delete(&gone);
                            shell.save_settings();
                            cx.notify();
                        }),
                );
            }
        }
        menu::at_pointer(self, MenuId::BarContext, at, items, window, cx)
    }

    /// "Add to <toolbar>" for each toolbar, and "Add to New Toolbar", for
    /// the ribbon tile labelled `tile`; one greyed row saying why when the
    /// tile is a menu or a readout rather than one command.
    fn add_to_toolbar_items(&self, tile: &str) -> Vec<menu::Item> {
        let registry = self.command_registry();
        let Some(command) = commands::for_tile(&registry, tile) else {
            return vec![menu::item("Add to Toolbar")
                .icon(IconName::Plus)
                .disabled()
                .hint(format!(
                    "{tile} opens a menu or shows a value, not one command"
                ))];
        };
        let label = command.label.to_string();
        let mut items: Vec<menu::Item> = self
            .layout
            .bars()
            .toolbars
            .iter()
            .map(|toolbar| {
                let held = toolbar.commands.contains(&label);
                let (name, label) = (toolbar.name.clone(), label.clone());
                let item = menu::item(format!("Add to {}", toolbar.name)).icon(IconName::Plus);
                match held {
                    true => item
                        .disabled()
                        .hint(format!("{} already has it", toolbar.name)),
                    false => item.on_click(move |shell, cx| {
                        shell.layout.bars_mut().add(&name, &label);
                        shell.save_settings();
                        cx.notify();
                    }),
                }
            })
            .collect();
        items.push(
            menu::item("Add to New Toolbar")
                .icon(IconName::SquarePlus)
                .on_click(move |shell, cx| shell.new_toolbar(Some(label.clone()), cx)),
        );
        items
    }
}

/// A placement row's words.
fn place_label(place: BarPlace) -> &'static str {
    match place {
        BarPlace::Top => "Dock at Top",
        BarPlace::Bottom => "Dock at Bottom",
        BarPlace::Left => "Dock on Left",
        BarPlace::Right => "Dock on Right",
        BarPlace::Floating => "Float",
    }
}
