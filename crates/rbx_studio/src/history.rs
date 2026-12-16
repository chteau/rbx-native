//! Undo/redo: a bounded stack of whole-DOM snapshots, taken right before each
//! mutation (see `shell::history`, which calls [`History::push`] at every
//! call site `shell::command`, `shell::edit` and `shell::keys` already use to
//! take `Shell::dom` out, mutate it, and put it back), each paired with the
//! `Change` log that mutation went on to produce (see [`History::record_changes`]).
//!
//! Keeping a full [`WeakDom`] clone per entry rather than a diff is the same
//! trade `shell::command` already makes for a script run: places are small
//! enough in practice that a clone is cheap, and a diff format would have to
//! track every mutation path (script, property edit, insert, delete)
//! separately instead of once, here. The `Change` log carried alongside each
//! snapshot is that same log, not a second one: every mutation path already
//! writes to `WeakDom`'s own change log (`shell::command`'s `reflect_changes`
//! hands it to the viewport), so recording it here costs nothing beyond
//! draining it at the right two moments.

use gpui_kit::Modifiers;
use rbx_dom::{Change, WeakDom};

/// How many undo steps are kept before the oldest is dropped, bounds memory
/// rather than growing the stack for the length of a whole editing session.
pub(crate) const DEFAULT_CAP: usize = 50;

/// What Ctrl+Z / Ctrl+Y / Ctrl+Shift+Z do, the window-level shortcuts this
/// module owns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    Undo,
    Redo,
}

/// Maps one keystroke to an undo/redo action. Mirrors `save::action_for`'s
/// pure-function shape: the mapping is testable without a window, and
/// `shell::history` only has to call it. Both `Ctrl+Y` and `Ctrl+Shift+Z` redo
/// Studio uses the former, most other editors the latter.
pub(crate) fn action_for(key: &str, modifiers: Modifiers) -> Option<Action> {
    let keystroke = gpui_kit::Keystroke {
        key: key.into(),
        modifiers,
        key_char: None,
    };
    if crate::shortcuts::pressed(crate::shortcuts::Command::Redo, &keystroke) {
        Some(Action::Redo)
    } else if crate::shortcuts::pressed(crate::shortcuts::Command::Undo, &keystroke) {
        Some(Action::Undo)
    } else {
        None
    }
}

/// One snapshot on either stack: the DOM as it stood at that point, plus the
/// `Change` log the mutation right after it went on to produce. Handed by
/// `shell::history::install` to `shell::command`'s `reflect_changes`: the
/// same path an ordinary edit's viewport reflection takes, so the viewport
/// patches exactly the instances the step touched, without re-diffing two
/// `WeakDom` trees to find them.
///
/// `changes` starts empty and is filled in once, after the fact, by
/// [`History::record_changes`], `push` runs *before* the mutation it
/// snapshots, so the log it produces isn't known yet. An entry whose
/// mutation never actually changed anything (a Properties-panel commit that
/// failed validation, say) simply keeps the empty log `push` left it with,
/// and reflecting an empty log is a no-op.
struct Entry {
    dom: WeakDom,
    changes: Vec<Change>,
    /// What `ChangeHistoryService` calls the step: a plugin's waypoint or
    /// recording, "Command Bar Run", or one told from the changes (see
    /// [`told_name`]); `None` until either is known.
    name: Option<String>,
}

impl Entry {
    fn name(&self) -> String {
        self.name.clone().unwrap_or_else(|| "Edit".to_string())
    }
}

/// A name for one of the editor's own steps, which carry none, told from
/// what it changed, with the names Studio 0.751 gives the commonest:
/// "Insert" for the Part button, "DeleteSelectedAction" for Delete.
/// Anything else is an "Edit".
fn told_name(changes: &[Change]) -> &'static str {
    let only = |f: fn(&Change) -> bool| !changes.is_empty() && changes.iter().all(f);
    if changes.iter().any(|c| matches!(c, Change::Added(_)))
        && only(|c| {
            matches!(
                c,
                Change::Added(_) | Change::Parent { .. } | Change::Property { .. }
            )
        })
    {
        "Insert"
    } else if only(|c| matches!(c, Change::Removed(_) | Change::Parent { .. })) {
        "DeleteSelectedAction"
    } else {
        "Edit"
    }
}

pub(crate) struct History {
    undo: Vec<Entry>,
    redo: Vec<Entry>,
    cap: usize,
    /// Moves on every push, undo and redo, every way the DOM changes goes
    /// through one of the three, so a reader that only needs to know
    /// *whether* the tree moved since it last looked (`luau-lsp`'s copy of
    /// the place) can compare one number instead of two trees.
    revision: u64,
}

impl History {
    pub(crate) fn new(cap: usize) -> Self {
        History {
            undo: Vec::new(),
            redo: Vec::new(),
            cap,
            revision: 0,
        }
    }

    /// Forgets every step (the place was replaced wholesale).
    pub(crate) fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.revision += 1;
    }

    /// Snapshots `dom` onto the undo stack right before a mutation is
    /// applied to it, and clears the redo stack: a new action invalidates
    /// whatever could have been redone. Drops the oldest snapshot once the
    /// stack exceeds `cap`, so the stack never grows past it.
    pub(crate) fn push(&mut self, dom: WeakDom) {
        if self.undo.len() >= self.cap {
            self.undo.remove(0);
        }
        self.undo.push(Entry {
            dom,
            changes: Vec::new(),
            name: None,
        });
        self.redo.clear();
        self.revision += 1;
    }

    /// Names the newest step.
    pub(crate) fn name_last(&mut self, name: impl Into<String>) {
        if let Some(entry) = self.undo.last_mut() {
            entry.name = Some(name.into());
        }
    }

    /// Every step's name, oldest first, on the undo and the redo stack:
    /// the last of each is what an undo or a redo would step over.
    pub(crate) fn names(&self) -> (Vec<String>, Vec<String>) {
        let names = |stack: &[Entry]| stack.iter().map(Entry::name).collect();
        (names(&self.undo), names(&self.redo))
    }

    /// The name of the step [`History::undo`] would take back.
    pub(crate) fn next_undo(&self) -> Option<String> {
        self.undo.last().map(Entry::name)
    }

    /// The name of the step [`History::redo`] would put back.
    pub(crate) fn next_redo(&self) -> Option<String> {
        self.redo.last().map(Entry::name)
    }

    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }

    /// Attaches `changes` to the entry `push` most recently added, see
    /// [`Entry`]'s doc comment. A no-op if nothing has been pushed yet
    /// (should not happen given `Shell::push_history`'s own call sites, but
    /// costs nothing to guard).
    pub(crate) fn record_changes(&mut self, changes: Vec<Change>) {
        if let Some(entry) = self.undo.last_mut() {
            if entry.name.is_none() {
                entry.name = Some(told_name(&changes).to_string());
            }
            entry.changes = changes;
        }
    }

    /// Pops the last snapshot, pushes `current` onto the redo stack, paired
    /// with the same `Change` log, since redoing this step reapplies exactly
    /// the mutation undoing it just reverted, and returns the popped DOM
    /// plus that log, for the caller to classify and install. `None` with
    /// nothing to undo, a no-op that leaves both stacks untouched.
    pub(crate) fn undo(&mut self, current: WeakDom) -> Option<(WeakDom, Vec<Change>)> {
        let previous = self.undo.pop()?;
        self.revision += 1;
        self.redo.push(Entry {
            dom: current,
            changes: previous.changes.clone(),
            name: previous.name.clone(),
        });
        Some((previous.dom, previous.changes))
    }

    /// Symmetric to [`History::undo`]: pops the last undone snapshot, pushes
    /// `current` back onto the undo stack (with the same log, for the same
    /// reason `undo` carries it onto `redo`), and returns the popped DOM
    /// plus that log.
    pub(crate) fn redo(&mut self, current: WeakDom) -> Option<(WeakDom, Vec<Change>)> {
        let next = self.redo.pop()?;
        self.revision += 1;
        self.undo.push(Entry {
            dom: current,
            changes: next.changes.clone(),
            name: next.name.clone(),
        });
        Some((next.dom, next.changes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_keep_their_names_across_undo_and_redo() {
        let mut history = History::new(DEFAULT_CAP);
        assert_eq!(history.next_undo(), None);
        history.push(named("Before"));
        history.record_changes(vec![Change::Added(rbx_dom::Ref::new(1))]);
        history.push(named("Moved"));
        history.name_last("Move");
        assert_eq!(
            history.names(),
            (vec!["Insert".to_string(), "Move".to_string()], vec![])
        );
        let (undone, _) = history.undo(named("Now")).unwrap();
        assert_eq!(history.next_undo().as_deref(), Some("Insert"));
        assert_eq!(history.next_redo().as_deref(), Some("Move"));
        history.redo(undone).unwrap();
        assert_eq!(history.next_undo().as_deref(), Some("Move"));
        assert_eq!(history.next_redo(), None);
    }

    #[test]
    fn unnamed_steps_are_told_from_their_changes() {
        let mut history = History::new(DEFAULT_CAP);
        history.push(named("a"));
        history.record_changes(vec![Change::Removed(rbx_dom::Ref::new(1))]);
        assert_eq!(history.next_undo().as_deref(), Some("DeleteSelectedAction"));
        history.push(named("b"));
        history.record_changes(vec![Change::Class(rbx_dom::Ref::new(1))]);
        assert_eq!(history.next_undo().as_deref(), Some("Edit"));
    }

    fn named(name: &str) -> WeakDom {
        let mut dom = WeakDom::new();
        dom.new_instance("Part", name, None);
        dom
    }

    fn root_name(dom: &WeakDom) -> String {
        dom.root_refs()
            .first()
            .and_then(|r| dom.get(*r))
            .map(|instance| instance.name().to_string())
            .expect("a root instance")
    }

    #[test]
    fn undo_then_redo_returns_to_the_same_state() {
        let mut history = History::new(DEFAULT_CAP);
        let before = named("Before");
        let after = named("After");

        history.push(before);
        let (undone, _) = history.undo(after.clone()).expect("something to undo");
        assert_eq!(root_name(&undone), "Before");

        let (redone, _) = history.redo(undone).expect("something to redo");
        assert_eq!(root_name(&redone), "After");
    }

    #[test]
    fn pushing_past_cap_drops_the_oldest_and_does_not_grow_unbounded() {
        let mut history = History::new(2);
        history.push(named("One"));
        history.push(named("Two"));
        history.push(named("Three"));

        assert_eq!(history.undo.len(), 2);
        let (top, _) = history.undo(named("Current")).expect("something to undo");
        assert_eq!(root_name(&top), "Three");
        let (next, _) = history
            .undo(named("Current"))
            .expect("still something to undo");
        assert_eq!(
            root_name(&next),
            "Two",
            "the oldest entry (\"One\") was evicted"
        );
    }

    #[test]
    fn a_new_push_clears_the_redo_stack() {
        let mut history = History::new(DEFAULT_CAP);
        history.push(named("Before"));
        let (undone, _) = history.undo(named("After")).expect("something to undo");
        assert!(!history.redo.is_empty());

        history.push(undone);
        assert!(
            history.redo.is_empty(),
            "a new action must invalidate any redo history"
        );
    }

    #[test]
    fn a_recorded_change_log_survives_undo_and_carries_onto_redo() {
        let mut history = History::new(DEFAULT_CAP);
        history.push(named("Before"));
        let change = Change::Property {
            referent: rbx_dom::Ref::new(1),
            name: "Transparency".to_string(),
        };
        history.record_changes(vec![change.clone()]);

        let (undone, changes) = history.undo(named("After")).expect("something to undo");
        assert_eq!(
            changes,
            vec![change.clone()],
            "the log recorded before undo travels with the snapshot"
        );

        let (_, changes) = history.redo(undone).expect("something to redo");
        assert_eq!(
            changes,
            vec![change],
            "redo reapplies the same mutation, so it carries the same log"
        );
    }

    #[test]
    fn record_changes_with_nothing_pushed_is_a_no_op() {
        let mut history = History::new(DEFAULT_CAP);
        history.record_changes(vec![Change::Added(rbx_dom::Ref::new(1))]);
        assert!(history.undo.is_empty());
    }

    #[test]
    fn undo_with_an_empty_stack_is_a_no_op() {
        let mut history = History::new(DEFAULT_CAP);
        assert!(history.undo(named("Current")).is_none());
        assert!(history.undo.is_empty());
        assert!(history.redo.is_empty());
    }

    #[test]
    fn redo_with_an_empty_stack_is_a_no_op() {
        let mut history = History::new(DEFAULT_CAP);
        assert!(history.redo(named("Current")).is_none());
    }

    #[test]
    fn ctrl_z_undoes() {
        let modifiers = Modifiers::secondary_key();
        assert_eq!(action_for("z", modifiers), Some(Action::Undo));
    }

    #[test]
    fn ctrl_y_and_ctrl_shift_z_both_redo() {
        let ctrl_y = Modifiers::secondary_key();
        assert_eq!(action_for("y", ctrl_y), Some(Action::Redo));

        let ctrl_shift_z = Modifiers {
            shift: true,
            ..Modifiers::secondary_key()
        };
        assert_eq!(action_for("z", ctrl_shift_z), Some(Action::Redo));
    }

    #[test]
    fn z_without_control_does_nothing() {
        assert_eq!(action_for("z", Modifiers::none()), None);
    }

    #[test]
    fn revision_moves_on_every_change_and_not_on_a_no_op() {
        let mut history = History::new(DEFAULT_CAP);
        assert!(history.undo(named("a")).is_none());
        assert_eq!(history.revision(), 0);
        history.push(named("a"));
        history.undo(named("b"));
        history.redo(named("a"));
        assert_eq!(history.revision(), 3);
        assert!(history.redo(named("b")).is_none());
        assert_eq!(history.revision(), 3);
    }
}
