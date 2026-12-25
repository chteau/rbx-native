//! Copy/Paste/Duplicate (`Ctrl+C`/`V`/`D`): a deep, in-process copy of the
//! selection, pushed through the same take/put-back path `shell::keys`'
//! insert and `shell::group`'s wrap already use for Paste and Duplicate,
//! one `push_history`/`take_changes` pair per call, however many instances
//! it copies, so one Paste or Duplicate is one `Ctrl+Z`. Copy itself never
//! touches `self.dom`, so it pushes nothing onto the undo stack.
//!
//! The clipboard (`Shell::clipboard`) is this window's own deep copy. Copy
//! also puts the selection on the system clipboard as the JSON text Studio
//! 0.750 writes (see [`json`]), and Paste reads JSON back from there when the
//! system clipboard holds something other than what our last Copy put on it,
//! so instances copied in Studio paste here and ours paste in Studio. Our
//! own copy survives a selection change, copy something, click elsewhere,
//! Paste still pastes what was copied, but not a window restart, which real
//! Studio's own clipboard doesn't promise either.
//!
//! Real Studio's plain `Ctrl+V` always lands in `Workspace`, not wherever
//! the selection happens to be (`studio/explorer.md`: "Pastes the clipboard
//! contents into the top‑level Workspace branch"). `Ctrl+Shift+V`, "Paste
//! Into", is the separate shortcut real Studio offers for pasting into the
//! selection instead: "Using this action on multiple selected objects is a
//! convenient way to paste the same clipboard items into multiple parents",
//! so each selected instance receives its own independent copy of the
//! whole clipboard. `Ctrl+D` duplicates each selected instance into its own
//! existing parent, "the same branch" real Studio duplicates into, rather
//! than `Workspace`.

use std::collections::HashMap;

use gpui_kit::{ClipboardItem, Context, Keystroke, Modifiers};
use rbx_dom::{attributes, Content, Ref, Variant, WeakDom};
use rbx_reflection::ReflectionDatabase;

use crate::explorer::{self, insert};
use crate::properties::attributes::ATTRIBUTES_PROPERTY;

use super::Shell;
use crate::command_bar::Feedback;

mod json;
mod lift;

const WORKSPACE_NAME: &str = "Workspace";
/// `Instance.Archivable` as a file saves it, and as a loaded place holds it
/// (see `rbx_reflection::ReflectionDatabase::normalize_names`).
const ARCHIVABLE: &str = "archivable";

/// Where a paste puts its copies: lifted clear of whatever they would land
/// inside, as Studio's Paste and Paste Into do, or exactly where the
/// originals were, its "at Original Location" pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Landing {
    Clear,
    Original,
}

/// What one keystroke does at the window level, or `None` if it means
/// something else, see [`action_for`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Action {
    Copy,
    Cut,
    Paste,
    PasteInto,
    Duplicate,
}

/// Checked at the window level (see `Shell::handle_shell_key`) rather than
/// only while the Explorer has focus, the same reasoning `shell::group`'s
/// own `action_for` gives for Ctrl+G: copying, pasting or duplicating the
/// selection is just as sensible from a viewport click as from the tree.
/// Safe to run no matter what else has focus, `InputState`'s own
/// Ctrl+C/X/V bindings are scoped to its own `"Input"` key context and
/// resolve first, so a text field being edited (a Properties row, the
/// Command Bar, an open script) keeps its own copy/paste and this handler
/// never sees the keystroke.
pub(super) fn action_for(key: &str, modifiers: Modifiers) -> Option<Action> {
    use crate::shortcuts::{pressed, Command};
    let keystroke = Keystroke {
        key: key.into(),
        modifiers,
        key_char: None,
    };
    [
        (Command::Copy, Action::Copy),
        (Command::Cut, Action::Cut),
        (Command::Paste, Action::Paste),
        (Command::PasteInto, Action::PasteInto),
        (Command::Duplicate, Action::Duplicate),
    ]
    .into_iter()
    .find(|&(command, _)| pressed(command, &keystroke))
    .map(|(_, action)| action)
}

/// One instance as copied to the clipboard, together with every
/// descendant, enough to build a wholly independent copy without reading
/// the DOM it came from again. `origin` is the referent it held at copy
/// time: meaningless once that DOM moves on, kept only so [`materialize`]
/// can tell which pasted copy a `Variant::Ref`/`Content::Object` elsewhere
/// in this same entry was pointing at (see [`remap`]).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Clipped {
    origin: Ref,
    class: String,
    name: String,
    properties: rbx_dom::Properties,
    children: Vec<Clipped>,
}

/// Deep-copies `reference` and its whole subtree out of `dom`, or `None` if
/// it no longer resolves. `Variant`'s own clone is already a full, owned
/// copy, nothing in it is a shared reference, so the result shares no
/// state with `dom` at all.
///
/// `reference` itself is snapshotted regardless of its own `Archivable`
/// property, real Studio's Copy/Duplicate "ignore its own `Archivable`"
/// the same way, unlike `Instance:Clone()`: but a *descendant* that is not
/// `Archivable` is skipped along with everything under it, matching
/// `Archivable`'s own docs ("determines if an instance **and its
/// descendants** can be cloned"). Checked once per child, before recursing,
/// so a skipped subtree is never walked at all rather than walked and
/// discarded.
pub(super) fn snapshot(dom: &WeakDom, reference: Ref) -> Option<Clipped> {
    let instance = dom.get(reference)?;
    Some(Clipped {
        origin: reference,
        class: instance.class().to_owned(),
        name: instance.name().to_owned(),
        properties: instance.properties().clone(),
        children: instance
            .children()
            .iter()
            .filter(|&&child| dom.get(child).is_some_and(|i| archivable(i.properties())))
            .filter_map(|&child| snapshot(dom, child))
            .collect(),
    })
}

/// `Archivable`'s documented default is `true`; only an explicit `false`
/// excludes an instance from a copy.
fn archivable(properties: &rbx_dom::Properties) -> bool {
    !matches!(properties.get(ARCHIVABLE), Some(Variant::Bool(false)))
}

/// Every entry of `selected` this editor will copy, duplicate or let
/// through to the clipboard at all: still resolving, and not a service,
/// Roblox creates exactly one of each service and parenting a second one
/// anywhere would be meaningless, the same rule `shell::group`'s own
/// `common_parent`/`ungroupable` already enforce for Group/Ungroup. Anything
/// else in a mixed selection still goes through,
/// `shell::group::ungroup_selected` sets the precedent in this codebase for
/// skipping just the part of a selection that cannot follow along rather
/// than refusing the whole call.
fn copyable(dom: &WeakDom, database: &ReflectionDatabase, selected: &[Ref]) -> Vec<Ref> {
    selected
        .iter()
        .copied()
        .filter(|&reference| {
            dom.get(reference)
                .is_some_and(|instance| !database.is_service(instance.class()))
        })
        .collect()
}

/// Whether Copy and Duplicate would do anything with the current selection.
///
/// The same question both handlers ask before returning early, asked once
/// here so the ribbon can grey them instead of offering a click that no-ops.
/// A selection of nothing but services is not "something selected" for this
/// purpose, [`copyable`] drops them, so both handlers would return early
/// on one.
pub(super) fn has_copyable(dom: &WeakDom, database: &ReflectionDatabase, selected: &[Ref]) -> bool {
    !copyable(dom, database, selected).is_empty()
}

/// Materializes one clipboard entry under `parent`: every instance in it,
/// freshly created, with its own class, name and properties. Two passes,
/// every instance is created first, then every property is written, so a
/// `Variant::Ref`/`Content::Object` from an earlier sibling to a later one
/// still resolves to that later one's fresh copy (see [`remap`]) however
/// the tree is shaped, not just for a parent pointing at a child.
///
/// The root's own `Archivable` is then forced to `true`, regardless of what
/// `node` carried, the other half of the same real-Studio rule [`snapshot`]
/// applies on the way in: the original's `Archivable` never gates whether
/// the *root* of a copy happens, but the copy itself is always `Archivable`.
/// Nothing below the root needs the same treatment: every descendant that
/// made it into `node` at all already passed [`archivable`], so it was
/// already `true` (or absent, which reads the same way).
///
/// By leaving the key out rather than writing `true`: absent is the
/// default, and a value nothing else of its class stores is a column the
/// binary writer has to fill for every other instance.
pub(super) fn materialize(dom: &mut WeakDom, node: &Clipped, parent: Option<Ref>) -> Ref {
    materialize_mapped(dom, node, parent).0
}

/// [`materialize`], also returning which fresh instance each referent the
/// entry was copied from became.
pub(super) fn materialize_mapped(
    dom: &mut WeakDom,
    node: &Clipped,
    parent: Option<Ref>,
) -> (Ref, HashMap<Ref, Ref>) {
    let mut map = HashMap::new();
    let root = create(dom, node, parent, &mut map);
    write_properties(dom, node, &map);
    // The root was just created, so its `Added` is already in the change
    // log; removing a key through the raw handle needs no entry of its own.
    if let Some(instance) = dom.get_mut(root) {
        instance.properties_mut().remove(ARCHIVABLE);
    }
    (root, map)
}

/// `roots`' subtrees copied into a DOM of their own, as top-level instances:
/// what Save to File writes as a model file. A root under another root comes
/// along with that one rather than twice.
///
/// A reference between copied instances follows them, as on paste. One to
/// anything left behind is dropped, read back as nil, which is what a
/// model file can say about an instance it does not hold. Left as it was,
/// its raw id could name an unrelated instance of the new DOM.
pub(super) fn detached(source: &WeakDom, roots: &[Ref]) -> WeakDom {
    let covered = |reference: Ref| {
        std::iter::successors(source.parent(reference), |&up| source.parent(up))
            .any(|ancestor| roots.contains(&ancestor))
    };
    let nodes: Vec<Clipped> = roots
        .iter()
        .filter(|&&root| !covered(root))
        .filter_map(|&root| snapshot(source, root))
        .collect();
    let mut dom = WeakDom::new();
    let mut map = HashMap::new();
    for node in &nodes {
        create(&mut dom, node, None, &mut map);
    }
    for node in &nodes {
        write_properties(&mut dom, node, &map);
        drop_outside(&mut dom, node, &map);
    }
    dom
}

fn drop_outside(dom: &mut WeakDom, node: &Clipped, map: &HashMap<Ref, Ref>) {
    for (name, value) in &node.properties {
        if name == ATTRIBUTES_PROPERTY {
            let inside = attributes::remap_refs(value, |r| map.get(&r).copied());
            if let Some(blob) = inside {
                let _ = dom.set_property(map[&node.origin], name, blob);
            }
        }
        if let Variant::Ref(r) | Variant::Content(Content::Object(r)) = value {
            if !map.contains_key(r) {
                let _ = dom.remove_property(map[&node.origin], name);
            }
        }
    }
    for child in &node.children {
        drop_outside(dom, child, map);
    }
}

/// One Duplicate of `reference`: a copy under the same parent, placed right
/// after the original among its siblings, where real Studio's Explorer
/// shows it (Studio lists same-class siblings by name, so `Lobby1` follows
/// `Lobby`; this Explorer lists the DOM's own order, so the copy has to sit
/// there in the DOM), renamed to the next free numbered name when
/// `increment` is on.
fn duplicate(dom: &mut WeakDom, reference: Ref, increment: bool) -> Option<Ref> {
    let parent = dom.parent(reference);
    let node = snapshot(dom, reference)?;
    let name = increment.then(|| insert::incremented_name(dom, parent, &node.name));
    let copy = materialize(dom, &node, parent);
    dom.place_after(copy, reference);
    if let Some(name) = name {
        let _ = dom.set_name(copy, &name);
    }
    Some(copy)
}

/// A `Clone()` of `source` under `parent`, the way Paste Into lands one:
/// references inside the copy point at the copy. What the UI editor's frame
/// sheet inserts into a `ViewportFrame` with.
pub(super) fn clone_into(dom: &mut WeakDom, source: Ref, parent: Ref) -> Option<Ref> {
    let node = snapshot(dom, source)?;
    Some(materialize(dom, &node, Some(parent)))
}

/// `source`'s `root` subtree copied under `parent` of another DOM, as a
/// model file's contents land in a place. A reference to anything outside
/// the subtree is left as it was, as in [`clone_into`].
pub(super) fn graft(dom: &mut WeakDom, source: &WeakDom, root: Ref, parent: Ref) -> Option<Ref> {
    let node = snapshot(source, root)?;
    Some(materialize(dom, &node, Some(parent)))
}

fn create(
    dom: &mut WeakDom,
    node: &Clipped,
    parent: Option<Ref>,
    map: &mut HashMap<Ref, Ref>,
) -> Ref {
    let reference = dom.new_instance(&node.class, &node.name, parent);
    map.insert(node.origin, reference);
    for child in &node.children {
        create(dom, child, Some(reference), map);
    }
    reference
}

fn write_properties(dom: &mut WeakDom, node: &Clipped, map: &HashMap<Ref, Ref>) {
    let Some(&reference) = map.get(&node.origin) else {
        return;
    };
    for (name, value) in &node.properties {
        let _ = dom.set_property(reference, name, remap(name, value, map));
    }
    for child in &node.children {
        write_properties(dom, child, map);
    }
}

/// Rewrites a `Ref`-carrying property, or the attributes, through `map`: built fresh per
/// [`materialize`] call from this one clipboard entry's own referents, so
/// a reference to something that was copied *along with* it now points at
/// the copy, exactly as `Class.Instance:Clone()`'s own docs describe: "If a
/// reference property refers to an instance that was also cloned, the copy
/// will refer to the copy... If [it] refers to an instance that was not
/// cloned, the same value is maintained." A referent absent from `map`
/// (something outside this entry, or the null referent) is left as-is.
fn remap(name: &str, value: &Variant, map: &HashMap<Ref, Ref>) -> Variant {
    match value {
        Variant::Content(Content::Object(r)) => {
            Variant::Content(Content::Object(map.get(r).copied().unwrap_or(*r)))
        }
        other => attributes::copied_value(name, other, |r| Some(map.get(&r).copied().unwrap_or(r)))
            .unwrap_or_else(|| other.clone()),
    }
}

impl Shell {
    /// The window-level `on_key_down` handler's clipboard half; called from
    /// `Shell::handle_shell_key` alongside `shell::history`/`shell::group`'s
    /// own checks, see [`action_for`] for why this runs no matter what
    /// currently has focus.
    pub(super) fn handle_clipboard_key(&mut self, keystroke: &Keystroke, cx: &mut Context<Self>) {
        match action_for(&keystroke.key, keystroke.modifiers) {
            Some(Action::Copy) => self.copy_selected(cx),
            Some(Action::Cut) => self.cut_selected(cx),
            Some(Action::Paste) => self.paste_clipboard(cx),
            Some(Action::PasteInto) => self.paste_into_selected(cx),
            Some(Action::Duplicate) => self.duplicate_selected(cx),
            None => {}
        }
    }

    /// Ctrl+C: snapshots every copyable entry of the selection (see
    /// [`copyable`]) into `self.clipboard`, replacing whatever it held
    /// before. A no-op, the previous clipboard survives untouched, if
    /// nothing in the selection can be copied. Never touches `self.dom`, so
    /// there is nothing here for `Ctrl+Z` to undo. `pub(crate)`: also
    /// `menu_bar`'s Copy item's entry point, so a menu click runs the exact
    /// same path `Ctrl+C` does.
    pub(crate) fn copy_selected(&mut self, cx: &mut Context<Self>) {
        if self.terrain_select_keys() {
            self.terrain_copy(false, cx);
            return;
        }
        let selected = copyable(&self.dom, &self.database, self.selected_all());
        if selected.is_empty() {
            return;
        }
        let text = json::copy_text(&self.dom, &self.database, &selected);
        self.clipboard = selected
            .into_iter()
            .filter_map(|reference| snapshot(&self.dom, reference))
            .collect();
        if let Some(text) = &text {
            cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
        }
        self.clipboard_text = text;
        cx.notify();
    }

    /// Copy As › Copy as JSON: only the text, as Studio does it, so a Paste
    /// right after reads it back as JSON.
    pub(super) fn copy_selected_as_json(&mut self, cx: &mut Context<Self>) {
        let selected = copyable(&self.dom, &self.database, self.selected_all());
        if let Some(text) = json::copy_text(&self.dom, &self.database, &selected) {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            self.clipboard_text = None;
        }
    }

    /// Pastes the system clipboard as JSON under each of `parents` when it
    /// holds text our own last Copy didn't put there. Returns whether it
    /// did (or refused it in Output), so the instance paste stays out.
    fn paste_json(&mut self, parents: &[Option<Ref>], cx: &mut Context<Self>) -> bool {
        let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) else {
            return false;
        };
        if self.clipboard_text.as_deref() == Some(text.as_str()) {
            return false;
        }
        let selected: Vec<Ref> = self
            .selected_all()
            .iter()
            .copied()
            .filter(|&reference| self.dom.get(reference).is_some())
            .collect();
        let classes: Vec<&str> = selected
            .iter()
            .filter_map(|&reference| Some(self.dom.get(reference)?.class()))
            .collect();
        let paste = match json::read(&self.database, &text, &classes) {
            Ok(paste) => paste,
            Err(message) => {
                self.output
                    .push(t!("clipjson-source"), Feedback::Error(message));
                self.reveal_output(cx);
                return true;
            }
        };
        if matches!(paste, json::Paste::Override(_)) && selected.is_empty() {
            return true;
        }
        self.push_history();
        let mut dom = std::mem::replace(&mut self.dom, WeakDom::new());
        let touched = match &paste {
            json::Paste::Override(object) => {
                for &reference in &selected {
                    json::apply(&mut dom, &self.database, reference, object);
                }
                selected
            }
            json::Paste::Create(objects) => {
                let mut made = Vec::new();
                for &parent in parents {
                    for (class, object) in objects {
                        let reference = dom.new_instance(class, class, parent);
                        json::apply(&mut dom, &self.database, reference, object);
                        made.push(reference);
                    }
                }
                made
            }
        };
        self.dom = dom;
        let changes = self.dom.take_changes();
        self.sync_explorer(&changes, cx);
        self.reselect(touched, cx);
        self.reflect_changes(&changes, cx);
        self.record_history_change(changes);
        cx.notify();
        true
    }

    /// Ctrl+X: Copy, then remove what was copied. Deliberately built out of
    /// the two existing halves rather than as a third DOM path, a cut whose
    /// clipboard and whose deletion could disagree about what
    /// `Archivable`/service filtering left out is exactly the bug this
    /// avoids: what lands on the clipboard is what leaves the tree.
    ///
    /// Two undo steps, not one: `copy_selected` pushes none at all, so the
    /// removal below is the only thing `Ctrl+Z` has to take back, and taking
    /// it back restores the instances *and* leaves them on the clipboard.
    /// `pub(crate)`: also `menu_bar`'s and the ribbon's Cut entry point.
    pub(crate) fn cut_selected(&mut self, cx: &mut Context<Self>) {
        if self.terrain_select_keys() {
            self.terrain_copy(true, cx);
            return;
        }
        let cut = copyable(&self.dom, &self.database, self.selected_all());
        if cut.is_empty() {
            return;
        }
        self.copy_selected(cx);
        self.remove_instances(&cut, cx);
    }

    /// Whether Paste/Paste Into would have anything to paste, the guard
    /// their own handlers return early on, asked by the ribbon and the
    /// Explorer's context menu so neither offers a row that does nothing.
    pub(super) fn clipboard_is_empty(&self) -> bool {
        self.clipboard.is_empty()
    }

    /// Ctrl+V: pastes every clipboard entry into `Workspace`: real
    /// Studio's own target for a plain paste, never the current selection
    /// (see this module's doc comment), each an independent deep copy, and
    /// selects the pasted copies. A no-op with nothing on the clipboard.
    /// `pub(crate)`: also `menu_bar`'s Paste item's entry point.
    pub(crate) fn paste_clipboard(&mut self, cx: &mut Context<Self>) {
        if self.terrain_select_keys() {
            self.terrain_paste(false, cx);
            return;
        }
        let parent = explorer::find_by_name(&self.dom, WORKSPACE_NAME);
        if self.paste_json(&[parent], cx) || self.clipboard.is_empty() {
            return;
        }
        self.paste_under(&[parent], Landing::Clear, cx);
    }

    /// Edit › Paste at Original Location: Paste without the lift, the copy
    /// exactly where the original was, overlapping it or not.
    pub(crate) fn paste_at_original(&mut self, cx: &mut Context<Self>) {
        if self.clipboard.is_empty() {
            return;
        }
        let parent = explorer::find_by_name(&self.dom, WORKSPACE_NAME);
        self.paste_under(&[parent], Landing::Original, cx);
    }

    /// Ctrl+Shift+V: pastes the whole clipboard into *each* selected
    /// instance, a service included, since `Workspace` and its siblings are
    /// ordinary places to put a script or a folder, as an independent deep
    /// copy per parent, then selects everything that was pasted. A no-op
    /// with nothing on the clipboard or nothing selected. `pub(crate)`: also
    /// `menu_bar`'s Paste Into item's entry point.
    pub(crate) fn paste_into_selected(&mut self, cx: &mut Context<Self>) {
        self.paste_into(Landing::Clear, cx);
    }

    /// Edit › Paste into at Original Location: Paste Into without the lift.
    pub(crate) fn paste_into_at_original(&mut self, cx: &mut Context<Self>) {
        self.paste_into(Landing::Original, cx);
    }

    fn paste_into(&mut self, landing: Landing, cx: &mut Context<Self>) {
        let parents: Vec<Option<Ref>> = self
            .selected_all()
            .iter()
            .copied()
            .filter(|&reference| self.dom.get(reference).is_some())
            .map(Some)
            .collect();
        if parents.is_empty() || self.paste_json(&parents, cx) || self.clipboard.is_empty() {
            return;
        }
        self.paste_under(&parents, landing, cx);
    }

    /// Materializes the clipboard once under every entry of `parents`,
    /// selects the copies and records the whole batch as one undo step,
    /// the single path Paste and Paste Into share, so neither can drift from
    /// the other in how it reaches the history or the viewport.
    fn paste_under(&mut self, parents: &[Option<Ref>], landing: Landing, cx: &mut Context<Self>) {
        let increment = self.increment_names();
        // See `shell::history`: snapshotted before the inserts below, so one
        // Paste is one undo step however many entries the clipboard holds.
        self.push_history();
        let mut dom = std::mem::replace(&mut self.dom, WeakDom::new());
        let mut pasted: Vec<Ref> = Vec::new();
        for &parent in parents {
            for node in &self.clipboard {
                // Resolved before the copy exists, so it cannot collide with
                // itself; with the preference off the copy simply keeps the
                // original's name, sibling or not.
                let name = increment.then(|| insert::incremented_name(&dom, parent, &node.name));
                let copy = materialize(&mut dom, node, parent);
                if let Some(name) = name {
                    let _ = dom.set_name(copy, &name);
                }
                pasted.push(copy);
            }
            // One parent's batch at a time, so a copy pasted into two
            // parents climbs onto the first one's.
            if landing == Landing::Clear {
                let batch = &pasted[pasted.len() - self.clipboard.len()..];
                lift::lift(&mut dom, &self.database, batch);
            }
        }
        self.dom = dom;
        let changes = self.dom.take_changes();

        self.sync_explorer(&changes, cx);
        self.reselect(pasted, cx);
        self.reflect_changes(&changes, cx);
        self.record_history_change(changes);
        cx.notify();
    }

    /// Ctrl+D: duplicates every copyable entry of the selection (see
    /// [`copyable`]) into its own existing parent, "the same branch" real
    /// Studio duplicates into, unlike Paste's fixed `Workspace` target, and
    /// selects the duplicates. A no-op if nothing in the selection can be
    /// duplicated. `pub(crate)`: also `menu_bar`'s Duplicate item's entry
    /// point.
    pub(crate) fn duplicate_selected(&mut self, cx: &mut Context<Self>) {
        if self.terrain_select_keys() {
            self.terrain_paste(true, cx);
            return;
        }
        let selected = copyable(&self.dom, &self.database, self.selected_all());
        if selected.is_empty() {
            return;
        }

        let increment = self.increment_names();
        // See `shell::history`: snapshotted before the inserts below, so one
        // Duplicate is one undo step however many instances it duplicates.
        self.push_history();
        let mut dom = std::mem::replace(&mut self.dom, WeakDom::new());
        let duplicated: Vec<Ref> = selected
            .into_iter()
            .filter_map(|reference| duplicate(&mut dom, reference, increment))
            .collect();
        self.dom = dom;
        let changes = self.dom.take_changes();

        self.sync_explorer(&changes, cx);
        self.reselect(duplicated, cx);
        self.reflect_changes(&changes, cx);
        self.record_history_change(changes);
        cx.notify();
    }
}

#[cfg(test)]
#[path = "clipboard/tests.rs"]
mod tests;
