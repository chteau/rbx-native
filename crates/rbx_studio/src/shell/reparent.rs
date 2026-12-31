//! Drag-and-drop reparenting in the Explorer.
//!
//! GPUI performs the gesture itself: `on_drag` on the row a drag starts from,
//! `can_drop`/`on_drop` on the row under the cursor, `drag_over` for the
//! highlight, and a ghost it paints at the cursor every frame. What lives here
//! is the two halves it cannot know about, what a dragged row carries, and
//! what a drop does to the DOM. Which drops are legal at all is
//! `explorer::reparent`'s question, asked from both `can_drop` (so an illegal
//! target never lights up) and the drop itself (so nothing else can slip
//! through, and no undo step is pushed for a move that moves nothing).
//!
//! There is deliberately no "drop between two rows" here: real Studio has
//! none either, because a place has no user-orderable sibling order to
//! rearrange, see `explorer::reparent`'s own module comment.

use gpui_kit::component::ActiveTheme;
use gpui_kit::*;
use rbx_dom::Ref;

use crate::explorer::reparent;

use super::asset_manager::drag::DraggedAssets;
use super::Shell;

/// What a dragged Explorer row hands to GPUI, and what a drop target reads
/// back out of it.
///
/// A set rather than one referent: dragging a row that belongs to the
/// selection drags the whole selection, which is what creator-docs describes
/// ("to change the parent of **one or more** children (reparent), simply drag
/// and drop them onto the new parent").
#[derive(Clone)]
pub(super) struct DraggedInstances {
    references: Vec<Ref>,
    label: SharedString,
}

impl DraggedInstances {
    /// What dragging the row for `reference` picks up, given what is currently
    /// selected. A row outside the selection drags only itself, pressing it
    /// replaced the selection anyway, and carrying the old one would move
    /// instances the user never touched. Pressing any row inside it keeps the
    /// selection whole (see `defers_press`), so any of them carries it all.
    pub(super) fn new(selected: &[Ref], reference: Ref, name: &SharedString) -> Self {
        let references = if selected.contains(&reference) {
            selected.to_vec()
        } else {
            vec![reference]
        };
        let label = match references.len() {
            0 | 1 => name.clone(),
            count => SharedString::from(tn!(count, "misc7-drag-instances")),
        };

        DraggedInstances { references, label }
    }
}

/// Whether a plain press on `target` leaves the selection alone until the
/// release, the way a desktop file manager does: on a row of a
/// multi-selection the press may grow into a drag of all of it, so only a
/// release that never became a drag (`on_click`) narrows the selection to
/// that row. Anywhere else the press selects at once, as before.
fn defers_press(selected: &[Ref], target: Ref) -> bool {
    selected.len() > 1 && selected.contains(&target)
}

/// The modifiers held when a click's button went *down*. GPUI's own
/// `ClickEvent::modifiers` reports the release's, but the press is what
/// decided whether to defer (see `defers_press`): a `Ctrl`-press whose `Ctrl`
/// lets go before the button would otherwise read as a plain click and undo
/// its own add.
fn press_modifiers(event: &ClickEvent) -> Modifiers {
    match event {
        ClickEvent::Mouse(click) => click.down.modifiers,
        _ => event.modifiers(),
    }
}

/// Whether a click on `target` should narrow the selection down to it before
/// whatever its click count does next. This is the other half of
/// `defers_press`: the plain press it deferred fires no `on_click` of its own
/// once it grows into a drag, so a plain click that still finds `target`
/// inside a multi-selection is that deferred press's release, landing here
/// instead. On a double-click inside the selection this only holds for the
/// first click, by the second, the first has already narrowed the
/// selection down to one row, so `defers_press` no longer applies and the
/// click is free to open it instead.
fn narrows_on_click(selected: &[Ref], target: Ref, modifiers: Modifiers) -> bool {
    let plain = !(modifiers.shift || modifiers.control || modifiers.platform);
    plain && defers_press(selected, target)
}

/// The ghost that follows the cursor while a drag is in flight. GPUI paints it
/// at the cursor itself, so this only has to say what it looks like.
pub(super) struct DragPreview {
    label: SharedString,
}

impl DragPreview {
    pub(super) fn new(label: SharedString) -> Self {
        DragPreview { label }
    }
}

impl Render for DragPreview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_1p5()
            .py_0p5()
            .rounded_sm()
            .text_xs()
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().accent)
            .text_color(cx.theme().accent_foreground)
            .child(self.label.clone())
    }
}

/// One Explorer row, wrapped in everything the drag gesture needs: it can be
/// picked up, and it can be dropped onto.
///
/// The wrapper carries its own `id` because `on_drag` is only offered on a
/// stateful element, and GPUI needs somewhere to keep the pending mouse-down
/// a drag grows out of. It sits *inside* the tree widget's own row div, whose
/// mouse-down already selects, so pressing a row still selects it, and only
/// a press that then moves becomes a drag.
pub(super) fn draggable_row(
    shell: &Entity<Shell>,
    index: usize,
    target: Ref,
    dragged: DraggedInstances,
    row: AnyElement,
) -> AnyElement {
    div()
        .id(("explorer-drag", index))
        // A `Ref` row waiting for its target takes the press before the
        // tree's own row can select with it (see `shell::ref_pick`). A press,
        // not a selection change: the arrows and type-ahead move the
        // selection too, and must not pick; and the row already selected is
        // a valid target (`ObjectValue.Value` may be the instance itself).
        .capture_any_mouse_down({
            let shell = shell.clone();
            move |event: &MouseDownEvent, _, cx| {
                if event.button == MouseButton::Left
                    && shell.update(cx, |shell, cx| shell.finish_ref_pick(target, cx))
                {
                    cx.stop_propagation();
                }
            }
        })
        // Modifier clicks, as Studio's Explorer takes them: `Ctrl`/`Cmd`
        // adds the row to the selection or drops it, and moves the range
        // anchor there; `Shift` selects the range from the anchor, and
        // `Ctrl`+`Shift` adds that range. The tree widget's own row reads no
        // modifiers and would replace the selection, so the press stops here
        // before it bubbles up to that row; the tree is focused by hand, the
        // way a plain click on it would have. A plain press on a row of a
        // multi-selection stops here too (see `defers_press`); GPUI has
        // already noted it as a pending drag by then, so it can still grow
        // into one.
        .on_mouse_down(MouseButton::Left, {
            let shell = shell.clone();
            move |event: &MouseDownEvent, window, cx| {
                let modifiers = event.modifiers;
                let toggle = modifiers.control || modifiers.platform;
                let plain = !(modifiers.shift || toggle);
                if plain && !defers_press(shell.read(cx).selection.all(), target) {
                    // The tree's row selects it next.
                    return;
                }
                cx.stop_propagation();
                shell.update(cx, |shell, cx| {
                    if modifiers.shift {
                        shell.select_range(target, toggle, cx);
                    } else if !plain {
                        shell.extend_selection(target, cx);
                        shell.range_anchor = Some(target);
                    }
                    shell.tree.update(cx, |tree, cx| tree.focus(window, cx));
                });
            }
        })
        .on_drag(dragged, |dragged, _, _, cx| {
            let label = dragged.label.clone();
            cx.new(|_| DragPreview { label })
        })
        // Gates the highlight below as well as the drop itself (GPUI skips
        // every `drag_over` style when this says no), so an illegal target,
        // the dragged instance itself, its own subtree, the parent it already
        // has, simply never lights up.
        .can_drop({
            let shell = shell.clone();
            move |payload, _, cx| {
                payload.is::<DraggedAssets>()
                    || payload
                        .downcast_ref::<DraggedInstances>()
                        .is_some_and(|dragged| shell.read(cx).accepts_drop(dragged, target))
            }
        })
        .drag_over::<DraggedInstances>(|style, _, _, cx| style.bg(cx.theme().drop_target))
        .drag_over::<DraggedAssets>(|style, _, _, cx| style.bg(cx.theme().drop_target))
        // Double-click opens a script, the way Studio's own Explorer does.
        // It rides on this wrapper rather than on the tree widget's row,
        // which offers no click handler of its own; the row's mouse-down has
        // already selected by the time a second click arrives, so opening and
        // selecting do not compete. A row that is not a script ignores this
        // (see `Shell::open_script`), which is why no class check happens
        // here, the DOM is the thing that knows.
        //
        // A single click is also where a deferred plain press lands (GPUI
        // fires no click once the press became a drag): it narrows the
        // multi-selection to this row. A modifier click already did its own
        // selecting on the press.
        .on_click({
            let shell = shell.clone();
            move |event: &ClickEvent, window, cx| {
                let modifiers = press_modifiers(event);
                shell.update(cx, |shell, cx| {
                    if narrows_on_click(shell.selection.all(), target, modifiers) {
                        shell.select_row(target, cx);
                    }
                    if event.click_count() >= 2 {
                        shell.open_script(target, window, cx);
                    }
                });
            }
        })
        // The `+` draws on the hovered row alone, so the tree has to say
        // which row that is. GPUI reports the leave as the row's own
        // `false`, which is what `Shell::hover_row` is written around.
        .on_hover({
            let shell = shell.clone();
            move |hovered: &bool, _, cx| {
                let hovered = *hovered;
                shell.update(cx, |shell, cx| shell.hover_row(target, hovered, cx));
            }
        })
        // Right-click opens the row's own menu at the pointer. On mouse
        // *down*, the way every desktop context menu opens, waiting for the
        // release would leave the press with no feedback at all.
        .on_mouse_down(MouseButton::Right, {
            let shell = shell.clone();
            move |event: &MouseDownEvent, _, cx| {
                let position = event.position;
                shell.update(cx, |shell, cx| shell.open_row_menu(target, position, cx));
            }
        })
        .on_drop({
            let shell = shell.clone();
            move |dragged: &DraggedInstances, _, cx| {
                let dragged = dragged.clone();
                shell.update(cx, |shell, cx| {
                    shell.reparent_dropped(&dragged, target, cx);
                });
            }
        })
        // Assets from the Asset Manager go in under the row.
        .on_drop({
            let shell = shell.clone();
            move |dragged: &DraggedAssets, _, cx| {
                let assets = dragged.assets.to_vec();
                shell.update(cx, |shell, cx| {
                    shell.insert_assets(assets, Some(target), None, cx);
                });
            }
        })
        .child(row)
        .into_any_element()
}

impl Shell {
    /// What a plain press on a row would have done had it not been deferred
    /// to the release: selects the row alone, synchronously like
    /// [`Shell::select`] (the tree may already point at it, so its observer
    /// would see no change), without `select`'s reveal, the row is under
    /// the pointer, and scrolling it to the centre would move it away.
    fn select_row(&mut self, target: Ref, cx: &mut Context<Self>) {
        self.point_tree_at(Some(target), cx);
        self.range_anchor = Some(target);
        if self.selection.set(Some(target)) {
            self.selection_changed(cx);
        }
    }

    /// Whether dropping `dragged` onto `target` would move anything, asked
    /// once per visible row per frame while a drag is in flight, which is why
    /// `explorer::reparent` walks parents rather than subtrees.
    pub(super) fn accepts_drop(&self, dragged: &DraggedInstances, target: Ref) -> bool {
        reparent::accepts(&self.dom, &self.database, &dragged.references, target)
    }

    /// Reparents whatever the drop legitimately moves, as one undo step,
    /// through the same take/put-back path `shell::keys`' insert and delete
    /// use.
    pub(super) fn reparent_dropped(
        &mut self,
        dragged: &DraggedInstances,
        target: Ref,
        cx: &mut Context<Self>,
    ) {
        let moving = reparent::movable(&self.dom, &self.database, &dragged.references, target);
        // `can_drop` should already have refused this, but a drop that moves
        // nothing must not push an undo step that undoes nothing.
        if moving.is_empty() {
            return;
        }

        // See `shell::history`: snapshotted before the moves below, so one
        // drag is one Ctrl+Z however many instances it carried.
        self.push_history();
        for reference in &moving {
            self.dom.set_parent(*reference, Some(target));
        }
        // One `Change::Parent` per moved reference: each subtree is re-read
        // where it landed, nothing new to draw for a move within
        // `Workspace`, built or taken out for one across its boundary, and
        // undoing the drag reflects the same log from the other end.
        let changes = self.dom.take_changes();

        self.sync_explorer(&changes, cx);
        self.reveal_moved(&moving, cx);
        self.reflect_changes(&changes, cx);
        self.record_history_change(changes);
        cx.notify();
    }

    /// Expands the branch the instances landed in and scrolls it into view.
    /// Dropping into a collapsed parent otherwise reads as a delete: the rows
    /// leave where they were and appear nowhere.
    fn reveal_moved(&mut self, moving: &[Ref], cx: &mut Context<Self>) {
        let Some(&landed) = moving.first() else {
            return;
        };
        self.open_way_to(Some(landed), cx);
        let id = crate::explorer::item_id(landed);
        self.tree.update(cx, |tree, _| {
            if let Some(at) = tree.index_of(&id) {
                tree.scroll_to_item(at, ScrollStrategy::Center);
            }
        });
    }
}

#[cfg(test)]
#[path = "reparent/tests.rs"]
mod tests;
