//! Ctrl+Z / Ctrl+Y / Ctrl+Shift+Z, dispatched from the same window-level
//! `Shell::handle_shell_key` Ctrl+S already uses (see `shell::save`) rather
//! than a second `on_key_down`: a key event bubbles up from whatever holds
//! focus, and undo must go through no matter which panel is focused.
//!
//! Undo/redo reaches the viewport exactly the way the mutation it reverts or
//! reapplies did: `crate::history::History` records the `Change` log each
//! pushed snapshot's mutation produced (see `Shell::push_history`/
//! `Shell::record_history_change`, called from every mutating call site),
//! and [`Shell::install`] below hands that same log to
//! `Shell::reflect_changes` (see `shell::command`) with the restored DOM.
//! The viewport reads a log as *which* instances to look at again, not as
//! what happened to them, so the log of an insert, applied against the DOM
//! the undo put back, takes the part out; applied again by the redo, it puts
//! it back, and every step, whatever it was, patches in place.
//!
//! `RBX_STUDIO_UNDO=1` applies one undo once, right after startup, through
//! this exact path, a debugging aid for a screenshot that proves a mutation
//! was reverted, since nothing else can send a keystroke to the window on the
//! editor's behalf.

use gpui_kit::Context;
use rbx_dom::{Change, WeakDom};
use rbx_lua::plugin::HistorySignal;

use crate::history;

use super::Shell;

/// Read once at startup by `Shell::new`; documented in this module's doc
/// comment.
pub(crate) const UNDO_VARIABLE: &str = "RBX_STUDIO_UNDO";

impl Shell {
    /// Snapshots `self.dom` onto the undo stack. Called right before every
    /// mutation call site, `shell::command`'s script run, `shell::edit`'s
    /// committed property edit, `shell::keys`'s insert and delete, a
    /// viewport drag's first step, so the snapshot always reflects the DOM
    /// as it stood immediately before that mutation was applied. Also
    /// drains whatever the change log holds already: it belongs to
    /// something already reflected before this checkpoint, not to the
    /// mutation that follows it (see `record_history_change`).
    pub(super) fn push_history(&mut self) {
        self.dom.take_changes();
        let before = self.dom.clone();
        self.push_history_snapshot(before);
    }

    /// [`Shell::push_history`] for a mutation that has to be attempted before
    /// anyone can know whether it will reach the DOM at all: the caller takes
    /// `before` itself, tries the mutation, and pushes only once it has
    /// landed. Draining the stale change log is then the caller's job too,
    /// for the reason `push_history` does it above.
    ///
    /// `shell::scripts`'s debounced `Source` write needs this, a tab can
    /// outlive its script by a frame, and so does a Properties edit
    /// (`Shell::apply_edit`), which can be refused or change nothing. A
    /// snapshot pushed for a write that never happened is a Ctrl+Z that
    /// reverts nothing, having cleared the redo stack to offer it.
    pub(super) fn push_history_snapshot(&mut self, mut before: WeakDom) {
        // The fitting preview is never a step (see `ugc::fitting`).
        super::ugc::strip_preview(&mut before);
        // Plugin edits made before this one are a step of their own, below.
        self.commit_plugin_step();
        // Every recorded edit lands here, including the ones (a script
        // editor's `Source` write) that never reach `reflect_changes`.
        self.recovery.changed();
        self.history.push(before);
    }

    /// The snapshot [`Shell::push_history_snapshot`] takes, drained of the
    /// stale change log like [`Shell::push_history`], for a mutation that may
    /// write nothing (an equal value, a refused name).
    pub(super) fn history_snapshot(&mut self) -> WeakDom {
        self.dom.take_changes();
        self.dom.clone()
    }

    /// Files `changes`, the log of the mutation `before` preceded, as one
    /// undo step, unless it is empty: a step that reverts nothing would
    /// still clear the redo stack to offer itself.
    pub(super) fn commit_history_step(&mut self, before: WeakDom, changes: Vec<Change>) {
        if !changes.is_empty() {
            self.push_history_snapshot(before);
            self.record_history_change(changes);
        }
    }

    /// Attaches `changes`: the `Change` log the mutation `push_history`
    /// (or, for a multi-step drag, the gesture's own most recent step) just
    /// preceded produced, to the entry currently on top of the undo stack.
    /// Called once per mutating call site, right after that mutation
    /// completes, so undo/redo can reflect it later without re-diffing two
    /// `WeakDom` trees.
    pub(super) fn record_history_change(&mut self, mut changes: Vec<Change>) {
        // A union's collision pieces follow its `CollisionFidelity` in the
        // same step, the way Studio rebuilds them (`csg::refresh_collision`).
        let mut refreshed = false;
        for change in &changes {
            if let Change::Property { referent, name } = change {
                if name == "CollisionFidelity" {
                    refreshed |=
                        rbx_lua::csg::refresh_collision(&mut self.dom, &self.database, *referent);
                }
            }
        }
        if refreshed {
            let rebuilt = self.dom.take_changes();
            self.note_explorer(&rebuilt);
            changes.extend(rebuilt);
        }
        self.history.record_changes(changes);
    }

    /// Ctrl+Z: installs the DOM as it stood before the last pushed mutation,
    /// if any. A no-op with nothing to undo. `pub(crate)`: also `menu_bar`'s
    /// Undo item's entry point, so a menu click runs the exact same path
    /// Ctrl+Z does.
    pub(crate) fn undo(&mut self, cx: &mut Context<Self>) {
        // In the Graph side a move or Optimize graph is undone first; it
        // never reached the DOM.
        if self.undo_graph_layout(cx) || self.undo_animation(cx) || self.undo_vfx(cx) {
            return;
        }
        // A script editor's text reaches the DOM on a debounce (see
        // `shell::scripts`), so without this an undo moments after typing
        // would step over text that had not become a history entry yet, and
        // the pending write would then land on top of the undone DOM.
        self.commit_plugin_step();
        self.flush_script_edits(cx);
        let (current, gone) = self.history_copy();
        let name = self.history.next_undo();
        if let Some((previous, changes)) = self.history.undo(current) {
            self.install(previous, &[changes, gone].concat(), cx);
            self.autorig_follow_history(cx);
            if let Some(name) = name {
                self.plugins_history(HistorySignal::Undo(name), cx);
            }
        }
    }

    /// Ctrl+Y / Ctrl+Shift+Z: symmetric to [`Shell::undo`]. A no-op with
    /// nothing to redo. `pub(crate)` for the same reason as `undo` above.
    pub(crate) fn redo(&mut self, cx: &mut Context<Self>) {
        if self.redo_animation(cx) || self.redo_vfx(cx) {
            return;
        }
        self.commit_plugin_step();
        self.flush_script_edits(cx);
        let (current, gone) = self.history_copy();
        let name = self.history.next_redo();
        if let Some((next, changes)) = self.history.redo(current) {
            self.install(next, &[changes, gone].concat(), cx);
            self.autorig_follow_history(cx);
            if let Some(name) = name {
                self.plugins_history(HistorySignal::Redo(name), cx);
            }
        }
    }

    /// `self.dom` as the redo (or undo) stack keeps it, without the fitting
    /// preview, and the preview's removals: installing any step takes the
    /// preview out, and the viewport has to be told. The Fitting Tool builds
    /// it again (see `history_installs`).
    fn history_copy(&self) -> (WeakDom, Vec<Change>) {
        let mut dom = self.dom.clone();
        let gone = super::ugc::strip_preview(&mut dom);
        (dom, gone)
    }

    /// Installs `dom` as the canonical tree and reflects it in the viewport
    /// through `Shell::reflect_changes`, with the log the step's mutation
    /// produced (see this module's doc comment), plus the Explorer and the
    /// selection: each entry kept exactly as far as its referent still
    /// resolves in `dom`, the same rule `shell::keys::selection_after_removal`
    /// applies to a delete, so undoing a group drag leaves the group
    /// selected rather than just its anchor. The selection settles before
    /// the viewport is told, since what the viewport refreshes on this side
    /// depends on it.
    pub(super) fn install(&mut self, dom: WeakDom, changes: &[Change], cx: &mut Context<Self>) {
        // Instances allocated after `dom` was copied may live on outside it
        // (a plugin's parked widgets, see `shell::plugins`): its allocator
        // must never hand their referents out again.
        let floor = self.dom.next_ref();
        self.dom = dom;
        self.dom.raise_next_ref(floor);
        self.history_installs += 1;
        self.sync_explorer(changes, cx);
        let kept: Vec<rbx_dom::Ref> = self
            .selected_all()
            .iter()
            .copied()
            .filter(|reference| self.dom.get(*reference).is_some())
            .collect();
        self.reselect(kept, cx);
        self.reflect_changes(changes, cx);
        cx.notify();
    }

    /// The window-level `on_key_down` handler's undo/redo half; called from
    /// `Shell::handle_shell_key` alongside `shell::save`'s own check.
    pub(super) fn handle_history_key(
        &mut self,
        keystroke: &gpui_kit::Keystroke,
        window: &gpui_kit::Window,
        cx: &mut Context<Self>,
    ) {
        // See `Shell::script_editor_focused`: the script editor owns Ctrl+Z
        // while it has focus.
        if self.script_editor_focused(window, cx) || self.graph_field_focused() {
            return;
        }
        match history::action_for(&keystroke.key, keystroke.modifiers) {
            Some(history::Action::Undo) => self.undo(cx),
            Some(history::Action::Redo) => self.redo(cx),
            None => {}
        }
    }

    /// `RBX_STUDIO_UNDO=1`: documented in this module's doc comment.
    pub(super) fn apply_debug_undo(&mut self, cx: &mut Context<Self>) {
        if std::env::var(UNDO_VARIABLE).is_ok() {
            self.undo(cx);
        }
    }
}

// `Shell::undo`/`redo`/`install` themselves need a live GPUI `Context` (a
// window, a viewport entity, an Explorer tree) this crate has no headless
// harness for, see the other `shell::*` test modules, which stop at the
// same boundary and test the pure logic underneath a GPUI call instead of
// the call itself. What is tested below is that same underneath: a real
// `History` (from `crate::history`), fed real `WeakDom` mutations, and what
// it hands `install` for each, the restored DOM, and the log the viewport
// is then told to reflect against it, which has to be the mutation's own
// (its referents are what the viewport looks at again) for undo and redo
// alike.
#[cfg(test)]
mod tests {
    use rbx_dom::{CFrameData, Change, Ref, Variant, Vector3Data, WeakDom};

    use crate::history::{History, DEFAULT_CAP};
    use crate::script_editor::source;

    fn write(referent: Ref, name: &str) -> Change {
        Change::Property {
            referent,
            name: name.to_string(),
        }
    }

    fn vector3(x: f32, y: f32, z: f32) -> Variant {
        Variant::Vector3(Vector3Data { x, y, z })
    }

    /// An unrotated frame centred at `(x, y, z)`: the whole of what a move
    /// or Scale step changes about a part's `CFrame`.
    fn cframe_at(x: f32, y: f32, z: f32) -> Variant {
        Variant::CFrame(CFrameData {
            position: Vector3Data { x, y, z },
            rotation: [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0],
        })
    }

    #[test]
    fn undoing_a_property_edit_restores_the_old_value_and_names_the_instance() {
        let mut dom = WeakDom::new();
        let part = dom.new_instance("Part", "Part", None);
        dom.set_property(part, "Transparency", Variant::Float32(0.0))
            .unwrap();
        dom.take_changes(); // the write above is the part's creation, not the edit under test

        let mut history = History::new(DEFAULT_CAP);
        history.push(dom.clone()); // `Shell::push_history`'s snapshot, before the edit

        dom.set_property(part, "Transparency", Variant::Float32(0.5))
            .unwrap();
        history.record_changes(dom.take_changes()); // `Shell::record_history_change`, right after it

        let (previous, changes) = history.undo(dom.clone()).expect("something to undo");
        assert_eq!(
            changes,
            vec![write(part, "Transparency")],
            "the viewport is pointed at the one instance the edit wrote"
        );
        assert_eq!(
            previous.get(part).unwrap().properties().get("Transparency"),
            Some(&Variant::Float32(0.0)),
            "undo must actually restore the old value"
        );

        let (next, changes) = history.redo(previous).expect("something to redo");
        assert_eq!(
            changes,
            vec![write(part, "Transparency")],
            "redo reapplies the same edit, so it hands over the same log"
        );
        assert_eq!(
            next.get(part).unwrap().properties().get("Transparency"),
            Some(&Variant::Float32(0.5)),
            "redo must actually reapply the new value"
        );
    }

    #[test]
    fn undoing_a_reparent_restores_the_old_parent_with_the_move_it_reverts() {
        let mut dom = WeakDom::new();
        let a = dom.new_instance("Model", "A", None);
        let b = dom.new_instance("Model", "B", None);
        let part = dom.new_instance("Part", "Part", Some(a));
        dom.take_changes();

        let mut history = History::new(DEFAULT_CAP);
        history.push(dom.clone());

        dom.set_parent(part, Some(b));
        history.record_changes(dom.take_changes());

        let (previous, changes) = history.undo(dom.clone()).expect("something to undo");
        assert_eq!(
            changes,
            vec![Change::Parent {
                referent: part,
                old: Some(a),
                new: Some(b),
            }]
        );
        assert_eq!(
            previous.parent(part),
            Some(a),
            "undo must restore the old parent"
        );
    }

    // The log of a delete names every instance of the subtree; against the
    // restored DOM, each of those is an instance to build again.
    #[test]
    fn undoing_an_instance_delete_restores_the_whole_subtree_and_names_all_of_it() {
        let mut dom = WeakDom::new();
        let model = dom.new_instance("Model", "Model", None);
        let child = dom.new_instance("Part", "Child", Some(model));
        dom.take_changes();

        let mut history = History::new(DEFAULT_CAP);
        history.push(dom.clone()); // `Shell::push_history`, before the delete

        dom.remove(model); // `WeakDom::remove` logs one `Change::Removed` per instance in the subtree
        history.record_changes(dom.take_changes());

        let (previous, changes) = history.undo(dom.clone()).expect("something to undo");
        assert_eq!(changes.len(), 2);
        for referent in [model, child] {
            assert!(
                changes.contains(&Change::Removed(referent)),
                "the log names {referent:?}"
            );
        }
        assert!(
            previous.get(model).is_some() && previous.get(child).is_some(),
            "undo must restore the whole removed subtree, not just its root"
        );
    }

    // The log of an insert, against a DOM the insert has been undone in,
    // names an instance that is no longer there, which is exactly how the
    // viewport learns to take it out.
    #[test]
    fn undoing_an_instance_create_removes_it_and_names_it() {
        let mut dom = WeakDom::new();
        dom.take_changes();

        let mut history = History::new(DEFAULT_CAP);
        history.push(dom.clone());

        let part = dom.new_instance("Part", "Part", None);
        history.record_changes(dom.take_changes());

        let (previous, changes) = history.undo(dom.clone()).expect("something to undo");
        assert_eq!(changes, vec![Change::Added(part)]);
        assert!(
            previous.get(part).is_none(),
            "undo must remove the instance the insert created"
        );
    }

    #[test]
    fn undoing_a_scale_drag_restores_both_properties_it_wrote() {
        // What one Scale step logs (see `shell::drag::resize_part`): `size`
        // and `CFrame` together, on the one part, because the face opposite
        // the grabbed one holds still and the centre moves by half the
        // growth. Undoing it has to put both back.
        let mut dom = WeakDom::new();
        let part = dom.new_instance("Part", "Part", None);
        dom.set_property(part, "size", vector3(4.0, 1.0, 2.0))
            .unwrap();
        dom.set_property(part, "CFrame", cframe_at(0.0, 0.0, 0.0))
            .unwrap();
        dom.take_changes();

        let mut history = History::new(DEFAULT_CAP);
        history.push(dom.clone()); // the drag's `first` step

        dom.set_property(part, "size", vector3(6.0, 1.0, 2.0))
            .unwrap();
        dom.set_property(part, "CFrame", cframe_at(1.0, 0.0, 0.0))
            .unwrap();
        history.record_changes(dom.take_changes());

        let (previous, changes) = history.undo(dom.clone()).expect("something to undo");
        assert_eq!(changes, vec![write(part, "size"), write(part, "CFrame")]);
        let properties = previous.get(part).unwrap().properties();
        assert_eq!(properties.get("size"), Some(&vector3(4.0, 1.0, 2.0)));
        assert_eq!(properties.get("CFrame"), Some(&cframe_at(0.0, 0.0, 0.0)));

        let (next, changes) = history.redo(previous).expect("something to redo");
        assert_eq!(changes, vec![write(part, "size"), write(part, "CFrame")]);
        let properties = next.get(part).unwrap().properties();
        assert_eq!(properties.get("size"), Some(&vector3(6.0, 1.0, 2.0)));
        assert_eq!(properties.get("CFrame"), Some(&cframe_at(1.0, 0.0, 0.0)));
    }

    // `shell::drag::move_parts` writes one `CFrame` per part carried, and
    // the whole gesture is one undo step: every part goes back at once.
    #[test]
    fn undoing_a_group_drag_restores_every_part_in_one_step() {
        let mut dom = WeakDom::new();
        let a = dom.new_instance("Part", "A", None);
        let b = dom.new_instance("Part", "B", None);
        dom.set_property(a, "CFrame", cframe_at(0.0, 0.0, 0.0))
            .unwrap();
        dom.set_property(b, "CFrame", cframe_at(2.0, 0.0, 0.0))
            .unwrap();
        dom.take_changes();

        let mut history = History::new(DEFAULT_CAP);
        history.push(dom.clone());

        dom.set_property(a, "CFrame", cframe_at(1.0, 0.0, 0.0))
            .unwrap();
        dom.set_property(b, "CFrame", cframe_at(3.0, 0.0, 0.0))
            .unwrap();
        history.record_changes(dom.take_changes());

        let (previous, changes) = history.undo(dom.clone()).expect("something to undo");
        assert_eq!(changes, vec![write(a, "CFrame"), write(b, "CFrame")]);
        assert_eq!(
            previous.get(a).unwrap().properties().get("CFrame"),
            Some(&cframe_at(0.0, 0.0, 0.0))
        );
        assert_eq!(
            previous.get(b).unwrap().properties().get("CFrame"),
            Some(&cframe_at(2.0, 0.0, 0.0))
        );
    }

    // `Shell::apply_edit` snapshots once, writes every selected instance
    // through `properties::edit::commit_all`, then records the whole log:
    // one Properties edit over a multi-selection is one undo step.
    #[test]
    fn undoing_a_property_edit_over_a_multi_selection_restores_every_instance_at_once() {
        let database = rbx_reflection::ReflectionDatabase::embedded();
        let mut dom = WeakDom::new();
        let workspace = dom.new_instance("Workspace", "Workspace", None);
        let parts: Vec<Ref> = ["A", "B", "C"]
            .iter()
            .map(|name| dom.new_instance("Part", name, Some(workspace)))
            .collect();
        dom.take_changes();

        let mut history = History::new(DEFAULT_CAP);
        history.push(dom.clone());
        crate::properties::edit::commit_all(&mut dom, &database, &parts, "Transparency", "0.5")
            .unwrap();
        history.record_changes(dom.take_changes());
        for &part in &parts {
            let properties = dom.get(part).unwrap().properties();
            assert_eq!(properties.get("Transparency"), Some(&Variant::Float32(0.5)));
        }

        let (previous, _) = history.undo(dom.clone()).expect("something to undo");
        assert!(
            history.undo(previous.clone()).is_none(),
            "the edit was one step"
        );
        for &part in &parts {
            let properties = previous.get(part).unwrap().properties();
            assert_eq!(properties.get("Transparency"), None);
        }
    }

    // The UI Editor's design panel, as `Shell::write_drag_with` runs it: a
    // Tile click and a typed `Scale` each come with `first` set, so each is
    // a step of its own, while a scrub of `Scale` pushes on its first step
    // only and every later one rewrites that entry's log. Undo then walks
    // back one edit at a time: the scrub, the typed value, the click.
    #[test]
    fn design_panel_edits_undo_one_at_a_time_and_a_scrub_as_one() {
        let mut dom = WeakDom::new();
        let gradient = dom.new_instance("UIGradient", "UIGradient", None);
        dom.set_property(gradient, "TileMode", Variant::Float32(0.0))
            .unwrap();
        dom.set_property(gradient, "Scale", Variant::Float32(1.0))
            .unwrap();
        dom.take_changes();
        let mut history = History::new(DEFAULT_CAP);
        let mut step = |dom: &mut WeakDom, first: bool, property: &str, value: f32| {
            if first {
                history.push(dom.clone());
            }
            dom.set_property(gradient, property, Variant::Float32(value))
                .unwrap();
            history.record_changes(dom.take_changes());
        };
        step(&mut dom, true, "TileMode", 2.0); // Mirror clicked
        step(&mut dom, true, "Scale", 0.4); // 0.4 typed, Enter
        step(&mut dom, true, "Scale", 0.5); // scrub: first step
        step(&mut dom, false, "Scale", 0.6);
        step(&mut dom, false, "Scale", 0.7);

        let read = |dom: &WeakDom| {
            let properties = dom.get(gradient).unwrap().properties();
            [properties.get("TileMode"), properties.get("Scale")].map(|v| v.cloned())
        };
        let mut expect = |tile: f32, scale: f32| {
            let (previous, _) = history.undo(dom.clone()).expect("something to undo");
            assert_eq!(
                read(&previous),
                [Some(Variant::Float32(tile)), Some(Variant::Float32(scale))]
            );
            dom = previous;
        };
        expect(2.0, 0.4); // the whole scrub
        expect(2.0, 1.0); // the typed value, Mirror kept
        expect(0.0, 1.0); // the click
        assert!(history.undo(dom.clone()).is_none());
    }

    #[test]
    fn undoing_a_script_source_edit_re_seeds_its_tab() {
        // Both halves of what an undo owes an open script tab, on the one
        // return value `History::undo` hands back: the `Change` log names
        // the script (which the viewport then finds nothing to draw for),
        // and the DOM beside it is what `Shell::resync_scripts` compares an
        // open tab's last-synced text against. A tab is re-seeded exactly
        // when that comparison fails.
        let mut dom = WeakDom::new();
        let script = dom.new_instance("Script", "Greeter", None);
        dom.set_property(
            script,
            source::SOURCE_PROPERTY,
            Variant::String("print(1)\n".into()),
        )
        .unwrap();

        let mut history = History::new(DEFAULT_CAP);
        // `shell::scripts::commit_script`, in the order it runs.
        dom.take_changes();
        history.push(dom.clone());
        assert!(source::write(&mut dom, script, "print(2)\n"));
        history.record_changes(dom.take_changes());

        // What the tab holds on screen once its own debounced write landed.
        let synced = "print(2)\n";
        assert!(source::is(&dom, script, synced), "nothing to re-seed yet");

        let (previous, changes) = history.undo(dom.clone()).expect("the edit to undo");
        assert_eq!(changes, vec![write(script, source::SOURCE_PROPERTY)]);
        assert!(
            !source::is(&previous, script, synced),
            "the undone DOM must read to the tab as the mismatch it re-seeds on"
        );
        assert_eq!(
            source::read(&previous, script).as_deref(),
            Some("print(1)\n"),
            "and re-seeding must put the pre-edit source back, not something else"
        );

        let (next, changes) = history.redo(previous).expect("the edit to redo");
        assert_eq!(changes, vec![write(script, source::SOURCE_PROPERTY)]);
        assert!(
            source::is(&next, script, synced),
            "redo puts the tab back in agreement with the DOM, so nothing re-seeds"
        );
    }

    // Enter on a Properties field nobody changed commits the value already
    // there: the log stays empty, so `Shell::apply_edit` files no step, and
    // the redo stack an earlier undo filled is still there.
    #[test]
    fn an_unchanged_property_commit_leaves_redo_alone() {
        let database = rbx_reflection::ReflectionDatabase::embedded();
        let mut dom = WeakDom::new();
        let part = dom.new_instance("Part", "Part", None);
        crate::properties::edit::commit_all(&mut dom, &database, &[part], "Transparency", "0.5")
            .unwrap();
        dom.take_changes();
        let mut history = History::new(DEFAULT_CAP);
        history.push(dom.clone());
        history.undo(dom.clone()).expect("something to undo");

        crate::properties::edit::commit_all(&mut dom, &database, &[part], "Transparency", "0.5")
            .unwrap();
        let changes = dom.take_changes();
        assert!(changes.is_empty());
        if !changes.is_empty() {
            history.push(dom.clone());
        }
        assert!(history.redo(dom.clone()).is_some(), "redo survives");
    }
}
