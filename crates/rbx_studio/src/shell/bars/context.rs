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
                        menu::item(t!("bars-remove-from-toolbar"))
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
                    menu::item(t!("bars-new-toolbar"))
                        .icon(IconName::Plus)
                        .on_click(|shell, cx| shell.new_toolbar(None, cx)),
                );
                items.push(
                    menu::item(t!("bars-customize-toolbars"))
                        .icon(IconName::Settings2)
                        .on_click(|shell, cx| shell.open_toolbar_editor(None, cx)),
                );
            }
            BarId::Toolbar(name) => {
                let edit = name.clone();
                items.push(
                    menu::item(t!("bars-customize-named", name = name))
                        .icon(IconName::Settings2)
                        .on_click(move |shell, cx| {
                            shell.open_toolbar_editor(Some(edit.clone()), cx)
                        }),
                );
                let gone = name.clone();
                items.push(
                    menu::item(t!("bars-delete-named", name = name))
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
        // Matched in English: the tile and its menu item may be worded
        // differently in another language.
        let source = crate::i18n::in_source(|| self.command_registry());
        let Some(command) =
            crate::i18n::english(tile).find_map(|tile| commands::for_tile(&source, tile))
        else {
            return vec![menu::item(t!("bars-add-to-toolbar"))
                .icon(IconName::Plus)
                .disabled()
                .hint(t!("bars-tile-not-command", name = tile))];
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
                let item =
                    menu::item(t!("bars-add-to-named", name = toolbar.name)).icon(IconName::Plus);
                match held {
                    true => item
                        .disabled()
                        .hint(t!("bars-already-has", name = toolbar.name)),
                    false => item.on_click(move |shell, cx| {
                        shell.layout.bars_mut().add(&name, &label);
                        shell.save_settings();
                        cx.notify();
                    }),
                }
            })
            .collect();
        items.push(
            menu::item(t!("bars-add-to-new-toolbar"))
                .icon(IconName::SquarePlus)
                .on_click(move |shell, cx| shell.new_toolbar(Some(label.clone()), cx)),
        );
        items
    }
}

/// A placement row's words.
fn place_label(place: BarPlace) -> &'static str {
    match place {
        BarPlace::Top => t!("bars-dock-top"),
        BarPlace::Bottom => t!("bars-dock-bottom"),
        BarPlace::Left => t!("bars-dock-left"),
        BarPlace::Right => t!("bars-dock-right"),
        BarPlace::Floating => t!("bars-float"),
    }
}
