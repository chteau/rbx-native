//! The Explorer's right-click menu.
//!
//! `studio/explorer.md`: "Right-clicking on an instance opens the options
//! menu, contextually adjusted for the object type. For example,
//! right-clicking a `Model` reveals standard options like Copy and
//! Duplicate, and also options specific to Models like Ungroup. In contrast,
//! right-clicking a service like `Lighting` reveals a more concise menu."
//!
//! Contextual here means *greyed*, not absent, §6's "disabled beats
//! absent": a service's menu still shows Cut and Group so the shape of what
//! an instance can do stays the same wherever you right-click, and each row
//! is enabled by exactly the predicate its own handler returns early on
//! (`clipboard::has_copyable`, `group::has_groupable`/`has_ungroupable`), so
//! a row can never be clickable and do nothing. Play Animation is greyed
//! unless the row is an `Animation` with a published AnimationId and a rig
//! to play on. Copy Path and the Hierarchy rows (Select Children, Expand
//! All, Collapse All) sit flat here, as Save/Export already does, where real
//! Studio nests them under Copy As and Hierarchy; the last three are greyed
//! on a row with no children.
//! Paste Properties is greyed until a copied set has something
//! that applies to the selection (see `shell::property_clipboard`).
//!
//! Rows are built here rather than through [`menu::item`] because Rename,
//! Insert and Change Class need a `Window` the controlled dropdown's action type does not
//! carry; they share [`menu::row_chrome`] so both menus stay one design.
//!
//! The keyboard follows the same WAI-ARIA menu pattern as the dropdowns:
//! Shift+F10 or the Menu key opens it on the selected row (at the pointer,
//! where every Explorer popup goes); open, it holds focus, Up/Down move a
//! highlight and wrap, Home/End jump to the ends, Enter or Space runs the
//! highlighted row, and Escape closes it. However it closes, focus goes
//! back to wherever it was when the menu opened (the tree, or the UI
//! editor's canvas). Disabled rows take the highlight but cannot run, and
//! the pointer moves the same highlight.

use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rbx_dom::{Ref, WeakDom};
use rbx_reflection::ReflectionDatabase;

use super::super::export::{self, Export};
use super::super::property_clipboard::{applies_to_any, CopiedProperties};
use super::super::roving::Move;
use super::super::{clipboard, freeze, group, keys, menu, reimport};
use super::rename::renameable;
use super::{give_focus_back, Shell};
use crate::change_class;

/// Which of the menu's rows are live. Every field is the guard the row's own
/// handler returns early on, so a row can never be clickable and do nothing
/// and the whole set is decidable without a window, which is what makes
/// the contextual half of this menu testable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Availability {
    /// Cut, Copy and Duplicate, which all act on the same filtered set.
    pub(super) clipboard: bool,
    pub(super) paste: bool,
    pub(super) rename: bool,
    pub(super) group: bool,
    pub(super) ungroup: bool,
    pub(super) delete: bool,
    /// Live while any of the selection can change class; the command
    /// converts those and names the rest (see `shell::change_class`).
    pub(super) change_class: bool,
    /// Export Selection, Export as glTF and Export as FBX: some part to write.
    pub(super) export_mesh: bool,
    /// Some turned `MeshPart` whose rotation can be baked into its mesh.
    pub(super) freeze: bool,
    /// Select Children, Expand All and Collapse All: the row has children.
    pub(super) children: bool,
}

pub(super) fn availability(
    dom: &WeakDom,
    database: &ReflectionDatabase,
    selected: &[Ref],
    clipboard_empty: bool,
    target: Ref,
) -> Availability {
    Availability {
        clipboard: clipboard::has_copyable(dom, database, selected),
        paste: !clipboard_empty,
        rename: renameable(dom, database, target),
        group: group::has_groupable(dom, database, selected),
        ungroup: group::has_ungroupable(dom, database, selected),
        delete: keys::removable(dom, database, target),
        change_class: selected
            .iter()
            .any(|&referent| change_class::changeable(dom, database, referent)),
        export_mesh: export::has_geometry(dom, database, selected),
        freeze: freeze::has_freezable(dom, database, selected),
        children: super::hierarchy::has_listed_children(dom, target),
    }
}

/// One open context menu: the row it was opened on, kept so Insert and
/// Rename act on that row rather than on whatever the selection later
/// becomes, and its keyboard focus and highlight.
pub(super) struct RowMenu {
    target: Ref,
    focus: FocusHandle,
    cursor: Option<usize>,
    /// What had focus before the menu took it, given back on close.
    previous: Option<FocusHandle>,
    /// Where it opened, kept rather than read off the pointer each frame:
    /// a menu that followed the pointer would slide under the click meant
    /// to dismiss it.
    anchor: Point<Pixels>,
}

impl RowMenu {
    pub(super) fn focus(&mut self, window: &mut Window, cx: &mut App) {
        if self.previous.is_none() {
            self.previous = window.focused(cx);
        }
        self.focus.focus(window, cx);
    }
}

/// Whether `keystroke` asks for the selected row's menu: Shift+F10, or the
/// Menu key on keyboards that have one, the two every desktop shares.
pub(in crate::shell) fn opens_row_menu(keystroke: &Keystroke) -> bool {
    crate::shortcuts::pressed(crate::shortcuts::Command::RowMenu, keystroke)
}

impl Shell {
    /// A right-click on an Explorer row. Selects the row first unless it is
    /// already part of the selection, right-clicking one of three selected
    /// parts has to keep all three, or Copy would silently copy one.
    pub(in crate::shell) fn open_row_menu(
        &mut self,
        target: Ref,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        if !self.selected_all().contains(&target) {
            self.select(target, cx);
        }
        self.explorer_edit.picker = None;
        self.explorer_edit.renaming = None;
        // A menu reopened over another keeps what the first one took
        // focus from, rather than the first menu itself.
        let previous = self
            .explorer_edit
            .menu
            .take()
            .and_then(|menu| menu.previous);
        self.explorer_edit.menu = Some(RowMenu {
            target,
            focus: cx.focus_handle(),
            cursor: None,
            previous,
            anchor: position,
        });
        self.explorer_edit.focus_menu = true;
        cx.notify();
    }

    /// Shift+F10 or the Menu key in the tree: the selected row's menu, at
    /// the pointer like every Explorer popup, starting on its first row.
    /// False with nothing selected, so the key falls through.
    pub(in crate::shell) fn open_row_menu_from_keyboard(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(target) = self.selected() else {
            return false;
        };
        self.open_row_menu(target, self.explorer_edit.pointer, cx);
        if let Some(menu) = &mut self.explorer_edit.menu {
            menu.cursor = Some(0);
        }
        true
    }

    /// Closes the row menu and hands focus back to what had it when the menu
    /// opened, as a popover does (see [`give_focus_back`]).
    fn close_row_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(menu) = self.explorer_edit.menu.take() {
            give_focus_back(menu.previous, &menu.focus, window, cx);
        }
        cx.notify();
    }

    /// The open menu's keys. `actions` is each row's handler where the row
    /// can run, in row order.
    fn row_menu_key(
        &mut self,
        keystroke: &Keystroke,
        actions: &[Option<RowAction>],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(menu) = &mut self.explorer_edit.menu else {
            return false;
        };
        if let Some(movement) = Move::of(keystroke, true) {
            menu.cursor = movement.from(menu.cursor, actions.len());
            cx.notify();
            return true;
        }
        match keystroke.key.as_str() {
            "escape" => {
                self.close_row_menu(window, cx);
                true
            }
            "enter" | "space" => {
                // Nothing highlighted (a right-click open): just close, as
                // the dropdowns do. A disabled row runs nothing.
                let Some(index) = menu.cursor else {
                    self.close_row_menu(window, cx);
                    return true;
                };
                if let Some(action) = actions.get(index).cloned().flatten() {
                    // Closed and focus handed back first, as a click does:
                    // Rename and Insert open something of their own, which
                    // then takes focus from it.
                    self.close_row_menu(window, cx);
                    action(self, window, cx);
                    cx.notify();
                }
                true
            }
            _ => false,
        }
    }

    pub(super) fn row_menu_popup(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let open = self.explorer_edit.menu.as_ref()?;
        let (target, focus, cursor, anchor) =
            (open.target, open.focus.clone(), open.cursor, open.anchor);
        let mut live = availability(
            &self.dom,
            &self.database,
            self.selected_all(),
            self.clipboard_is_empty(),
            target,
        );
        // On the UI editor's canvas a group is a `Frame`, and a `Frame`
        // comes apart again (see `ui_editor::arrange`).
        let canvas = self.ui_canvas_active();
        live.ungroup |= canvas && self.ui_can_ungroup();
        let playable = crate::shell::animation::published::playable(
            &self.dom,
            target,
            self.anim_bound_model(),
        )
        .is_some();
        let pastable = cx.try_global::<CopiedProperties>().is_some_and(|copied| {
            applies_to_any(&self.dom, &self.database, copied, self.selected_all())
        });

        let rows = [
            row(
                "cut",
                IconName::Scissors,
                t!("exploreredit-cut"),
                live.clipboard,
                |shell, _, cx| shell.cut_selected(cx),
            ),
            row(
                "copy",
                IconName::Copy,
                t!("exploreredit-copy"),
                live.clipboard,
                |shell, _, cx| shell.copy_selected(cx),
            ),
            row(
                "copy-path",
                IconName::Link,
                t!("exploreredit-copy-path"),
                true,
                |shell, _, cx| shell.copy_selected_paths(cx),
            ),
            row(
                "copy-as-json",
                IconName::FileCode,
                t!("exploreredit-copy-as-json"),
                live.clipboard,
                |shell, _, cx| shell.copy_selected_as_json(cx),
            ),
            row(
                "duplicate",
                IconName::CopyPlus,
                t!("exploreredit-duplicate"),
                live.clipboard,
                |shell, _, cx| shell.duplicate_selected(cx),
            ),
            row(
                "paste-into",
                IconName::ClipboardPaste,
                t!("exploreredit-paste-into"),
                live.paste,
                |shell, _, cx| shell.paste_into_selected(cx),
            ),
            row(
                "paste-into-original",
                IconName::ClipboardPaste,
                t!("exploreredit-paste-into-original"),
                live.paste,
                |shell, _, cx| shell.paste_into_at_original(cx),
            ),
            row(
                "copy-properties",
                IconName::ClipboardCopy,
                t!("exploreredit-copy-properties"),
                true,
                move |shell, _, cx| shell.copy_properties_of(target, cx),
            ),
            row(
                "paste-properties",
                IconName::ClipboardPaste,
                t!("exploreredit-paste-properties"),
                pastable,
                |shell, _, cx| shell.paste_properties(cx),
            ),
            row(
                "rename",
                IconName::Pencil,
                t!("exploreredit-rename"),
                live.rename,
                move |shell, window, cx| shell.begin_rename(target, window, cx),
            ),
            row(
                "insert",
                IconName::Plus,
                t!("exploreredit-insert-object"),
                true,
                move |shell, window, cx| shell.open_insert_picker(target, window, cx),
            ),
            row(
                "insert-from-file",
                IconName::FileBox,
                t!("exploreredit-insert-from-file"),
                true,
                move |shell, _, cx| shell.insert_from_file(Some(target), cx),
            ),
            row(
                "select-children",
                IconName::ListTree,
                t!("exploreredit-select-children"),
                live.children,
                move |shell, _, cx| shell.select_children_of(target, cx),
            ),
            row(
                "expand-all",
                IconName::ChevronsUpDown,
                t!("exploreredit-expand-all"),
                live.children,
                move |shell, _, cx| shell.set_subtree_expanded(target, true, cx),
            ),
            row(
                "collapse-all",
                IconName::ChevronsDownUp,
                t!("exploreredit-collapse-all"),
                live.children,
                move |shell, _, cx| shell.set_subtree_expanded(target, false, cx),
            ),
            row(
                "change-class",
                IconName::Replace,
                t!("exploreredit-change-class"),
                live.change_class,
                |shell, window, cx| {
                    let targets = shell.selected_all().to_vec();
                    shell.open_change_class_picker(targets, window, cx);
                },
            ),
            row(
                "freeze-rotation",
                IconName::Rotate3d,
                t!("exploreredit-freeze-rotation"),
                live.freeze,
                |shell, _, cx| shell.freeze_selected(cx),
            ),
            row(
                "play-animation",
                IconName::Play,
                t!("exploreredit-play-animation"),
                playable,
                move |shell, _, cx| shell.play_published_animation(target, cx),
            ),
            row(
                "group",
                IconName::Package,
                if canvas {
                    t!("exploreredit-group-frame")
                } else {
                    t!("exploreredit-group-model")
                },
                live.group,
                |shell, _, cx| shell.group_selected(cx),
            ),
            row(
                "ungroup",
                IconName::PackageOpen,
                t!("exploreredit-ungroup"),
                live.ungroup,
                |shell, _, cx| shell.ungroup_selected(cx),
            ),
            row(
                "move-to-layer",
                IconName::Layers,
                t!("exploreredit-move-to-layer"),
                true,
                |shell, _, cx| shell.assign_selection_to_active_layer(cx),
            ),
            row(
                "remove-from-layer",
                IconName::Layers,
                t!("exploreredit-remove-from-layer"),
                true,
                |shell, _, cx| shell.assign_selection_to_layer(None, cx),
            ),
            row(
                "pin-note",
                IconName::Pencil,
                t!("exploreredit-pin-note"),
                true,
                |shell, window, cx| shell.pin_note(window, cx),
            ),
            row(
                "delete",
                IconName::Trash,
                t!("exploreredit-delete"),
                live.delete,
                |shell, _, cx| shell.delete_selected(cx),
            ),
            row(
                "script-sync",
                IconName::RefreshCw,
                if self.is_sync_root(target) {
                    t!("exploreredit-stop-sync")
                } else {
                    t!("exploreredit-start-sync")
                },
                self.is_sync_root(target) || self.can_start_sync(target),
                move |shell, _, cx| {
                    if shell.is_sync_root(target) {
                        shell.stop_sync(cx);
                    } else {
                        shell.start_sync(target, cx);
                    }
                },
            ),
            row(
                "save-to-file",
                IconName::Save,
                t!("exploreredit-save-to-file"),
                true,
                |shell, _, cx| shell.export_selected(Export::Model, cx),
            ),
            row(
                "export-obj",
                IconName::FileAxis3d,
                t!("exploreredit-export-selection"),
                live.export_mesh,
                |shell, _, cx| shell.export_selected(Export::Obj, cx),
            ),
            row(
                "export-gltf",
                IconName::FileBox,
                t!("exploreredit-export-gltf"),
                live.export_mesh,
                |shell, _, cx| shell.export_selected(Export::Gltf, cx),
            ),
            row(
                "export-fbx",
                IconName::FileBox,
                t!("exploreredit-export-fbx"),
                live.export_mesh,
                |shell, _, cx| shell.export_selected(Export::Fbx, cx),
            ),
        ];
        let mut rows = Vec::from(rows);
        if super::super::reimport::enabled() {
            rows.extend(reimport_rows(
                self.reimport_rows(target),
                self.reimports.is_watched(target),
                crate::offline::blocked(),
                target,
            ));
        }
        let actions: Vec<Option<RowAction>> = rows
            .iter()
            .map(|row| row.enabled.then(|| row.action.clone()))
            .collect();
        let rows = rows
            .into_iter()
            .enumerate()
            .map(|(index, row)| row.build(index, cursor == Some(index), cx))
            .collect::<Vec<_>>();

        let surface = menu::surface()
            .id("explorer-row-menu")
            .track_focus(&focus)
            .on_key_down(cx.listener(move |shell, event: &KeyDownEvent, window, cx| {
                if shell.row_menu_key(&event.keystroke, &actions, window, cx) {
                    cx.stop_propagation();
                }
            }))
            .occlude()
            .relative()
            .on_mouse_down_out(cx.listener(|shell, _: &MouseDownEvent, window, cx| {
                shell.close_row_menu(window, cx);
                // The click that closes the menu does nothing else, as a
                // native menu's does: it is caught on its way down (this
                // runs in the capture phase), so the row beneath is neither
                // selected nor expanded by it.
                cx.stop_propagation();
            }))
            .children(rows)
            .child(gpui_base::occlusion::probe());

        Some(
            deferred(
                anchored()
                    .position(anchor)
                    .snap_to_window_with_margin(px(8.))
                    .child(surface),
            )
            .into_any_element(),
        )
    }
}

/// Studio's Reimport submenu, flat as the rest of this menu: Reimport,
/// Configure…, Remove reimport config and Auto-Reimport, each greyed where
/// its handler would do nothing (see `shell::reimport`).
fn reimport_rows(live: reimport::Rows, watched: bool, offline: bool, target: Ref) -> [Row; 4] {
    [
        // An upload of the file again (`shell::reimport`).
        cloud_row(
            "reimport",
            IconName::RefreshCw,
            t!("exploreredit-reimport"),
            live.configured,
            offline,
            move |shell, _, cx| shell.reimport(target, cx),
        ),
        row(
            "reimport-configure",
            IconName::FolderOpen,
            t!("exploreredit-reimport-configure"),
            live.model,
            move |shell, _, cx| shell.configure_reimport(target, cx),
        ),
        row(
            "reimport-remove",
            IconName::Unlink,
            t!("exploreredit-reimport-remove"),
            live.has_id,
            move |shell, _, cx| shell.remove_reimport_config(target, cx),
        ),
        row(
            "auto-reimport",
            if watched {
                IconName::Check
            } else {
                IconName::RefreshCwOff
            },
            t!("exploreredit-auto-reimport"),
            live.configured,
            move |shell, _, cx| shell.toggle_auto_reimport(target, cx),
        ),
    ]
}

/// What one row does when clicked. A `Window` as well as a `Context`,
/// unlike the controlled dropdown's own action: Rename and Insert both open
/// something that needs one.
type RowAction = std::rc::Rc<dyn Fn(&mut Shell, &mut Window, &mut Context<Shell>)>;

/// One row of the menu, before it has a `Context` to bind its handler
/// through, the array above has to be built as data first so every row can
/// be laid out in one `map`.
struct Row {
    id: &'static str,
    icon: IconName,
    label: &'static str,
    enabled: bool,
    /// Needs Roblox's servers: greyed out offline, saying so.
    cut_off: bool,
    action: RowAction,
}

fn row(
    id: &'static str,
    icon: IconName,
    label: &'static str,
    enabled: bool,
    action: impl Fn(&mut Shell, &mut Window, &mut Context<Shell>) + 'static,
) -> Row {
    Row {
        id,
        icon,
        label,
        enabled,
        cut_off: false,
        action: std::rc::Rc::new(action),
    }
}

/// [`row`] for a command that uploads: off while offline.
fn cloud_row(
    id: &'static str,
    icon: IconName,
    label: &'static str,
    enabled: bool,
    offline: bool,
    action: impl Fn(&mut Shell, &mut Window, &mut Context<Shell>) + 'static,
) -> Row {
    Row {
        enabled: enabled && !offline,
        cut_off: offline,
        ..row(id, icon, label, enabled, action)
    }
}

/// One row's chrome. Delete is the one destructive row: 44 tall (WCAG 2.5.5)
/// while the rest keep the menu's 24.
pub(super) fn chrome(
    id: &'static str,
    icon: IconName,
    label: &'static str,
    enabled: bool,
) -> Stateful<Div> {
    let name = SharedString::from(format!("row-menu-{id}"));
    menu::row_chrome(name.clone(), Some(icon), label.into(), enabled, false)
        .debug_selector(move || name.to_string())
        .when(id == "delete", |this| {
            this.h(crate::tokens::primary_target())
        })
}

impl Row {
    fn build(self, index: usize, highlighted: bool, cx: &mut Context<Shell>) -> AnyElement {
        let Row {
            id,
            icon,
            label,
            enabled,
            cut_off,
            action,
        } = self;
        chrome(id, icon, label, enabled)
            .when(cut_off, |this| {
                this.tooltip(|window, cx| {
                    crate::shell::tooltip::text(crate::offline::TIP, window, cx)
                })
            })
            // The keyboard's highlight wears the hover's surface, and the
            // pointer moves it, as in the dropdowns (`shell::menu`).
            .when(highlighted, |this| this.bg(crate::tokens::hover()))
            .on_hover(cx.listener(move |shell, hovered: &bool, _, cx| {
                if let Some(menu) = shell.explorer_edit.menu.as_mut().filter(|_| *hovered) {
                    menu.cursor = Some(index);
                    cx.notify();
                }
            }))
            .when(enabled, |this| {
                this.on_click(cx.listener(move |shell, _, window, cx| {
                    // Closed before the action runs, not after: Rename and
                    // Insert both open something of their own, and clearing
                    // the menu afterwards would take that with it.
                    shell.close_row_menu(window, cx);
                    action(shell, window, cx);
                    cx.notify();
                }))
            })
            .into_any_element()
    }
}

#[cfg(test)]
mod offline_tests {
    use super::{reimport, reimport_rows};

    /// Reimport uploads the file again, so it greys out offline and says
    /// why; the rest of Reimport's rows are local and stay as they were.
    #[test]
    fn offline_greys_out_reimport_only() {
        let live = reimport::Rows {
            model: true,
            configured: true,
            has_id: true,
        };
        let online = reimport_rows(live, false, false, rbx_dom::Ref::new(1));
        let offline = reimport_rows(live, false, true, rbx_dom::Ref::new(1));
        assert!(online[0].enabled && !online[0].cut_off);
        assert!(!offline[0].enabled && offline[0].cut_off);
        for (on, off) in online.iter().zip(&offline).skip(1) {
            assert_eq!(
                (on.enabled, on.cut_off),
                (off.enabled, off.cut_off),
                "{}",
                on.id
            );
        }
    }
}
