//! rbx-native addition: the software keyboard edits a mirror of the
//! focused input, as GameTextInput does, instead of an empty proxy.
//!
//! The upstream proxy was an `EditText` that never held the editor's text:
//! the keyboard saw an empty field, so it had nothing to autocorrect, no
//! word to resume composing on after a backspace, and no selection to show
//! suggestions for. Here the host's `InputConnection` edits a copy of the
//! text around the caret (a span that starts on a [`WINDOW`] boundary
//! before it and moves only when the caret leaves it, so typing never
//! restarts the keyboard), with the editor's selection and composing
//! region:
//!
//! - Rust → Java ([`sync`], each frame while the keyboard is up): when the
//!   editor's state differs from what the mirror last held (a tap moved the
//!   caret, a hardware key typed, the editor auto-indented), it is sent with
//!   a new generation and the keyboard is told (`updateSelection`, or
//!   `restartInput` when the text itself changed).
//! - Java → Rust ([`enqueue`], from the host's JNI): after each batch of
//!   keyboard edits the whole mirror comes back; [`apply`] turns the
//!   difference into `replace_text_in_range` / `replace_and_mark_text_in_range`
//!   calls on GPUI's input handler. A report from an older generation is
//!   dropped: the editor moved on under it.

use std::collections::VecDeque;
use std::ops::Range;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};

use gpui::PlatformInputHandler;
use parking_lot::Mutex;

/// The step the keyboard's span of text moves by, in UTF-16 units.
const WINDOW: usize = 2048;

/// The keyboard's copy of the focused input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Mirror {
    /// Where `text` starts in the document, in UTF-16 units.
    pub offset: usize,
    pub text: Vec<u16>,
    /// In `text`'s UTF-16 units.
    pub selection: Range<usize>,
    pub composing: Option<Range<usize>>,
}

/// What the host reports after the keyboard edited the mirror.
pub struct Reported {
    pub session: u64,
    pub generation: i32,
    pub text: String,
    pub selection: Range<usize>,
    pub composing: Option<Range<usize>>,
}

static ACTIVE: AtomicBool = AtomicBool::new(false);
static GENERATION: AtomicI32 = AtomicI32::new(0);
static MIRROR: Mutex<Option<Mirror>> = Mutex::new(None);
static REPORTS: Mutex<VecDeque<Reported>> = Mutex::new(VecDeque::new());

/// The keyboard came up (`true`) or went away: the first frame after it
/// comes up sends the whole state.
pub(super) fn set_active(active: bool) {
    ACTIVE.store(active, Ordering::Release);
    forget();
}

/// A new session: the next frame sends the whole state again.
pub(super) fn forget() {
    *MIRROR.lock() = None;
    REPORTS.lock().clear();
}

pub fn enqueue(reported: Reported) {
    if ACTIVE.load(Ordering::Acquire) {
        REPORTS.lock().push_back(reported);
        crate::mark_text_input_dirty();
    }
}

/// Applies what the keyboard reported, then tells it about whatever the
/// editor changed on its own. Runs on GPUI's thread, before a frame.
pub(super) fn drain(handler: &mut PlatformInputHandler, session: u64) {
    if !ACTIVE.load(Ordering::Acquire) {
        return;
    }
    let reports = std::mem::take(&mut *REPORTS.lock());
    for reported in reports {
        if reported.session != session || reported.generation != GENERATION.load(Ordering::Acquire)
        {
            continue;
        }
        let Some(old) = MIRROR.lock().clone() else {
            continue;
        };
        let new = Mirror {
            offset: old.offset,
            text: reported.text.encode_utf16().collect(),
            selection: reported.selection,
            composing: reported.composing,
        };
        apply(handler, &old, &new);
        *MIRROR.lock() = Some(new);
    }
    sync(handler, session);
}

fn sync(handler: &mut PlatformInputHandler, session: u64) {
    let mut mirror = MIRROR.lock();
    let Some(now) = read(handler, mirror.as_ref()) else {
        return;
    };
    if mirror.as_ref() == Some(&now) {
        return;
    }
    let text_changed = mirror
        .as_ref()
        .is_none_or(|old| old.text != now.text || old.offset != now.offset);
    let generation = GENERATION.fetch_add(1, Ordering::AcqRel) + 1;
    super::jni::sync_keyboard(session, generation, &now, text_changed);
    *mirror = Some(now);
}

/// The editor's state as the keyboard should see it: over the span the
/// keyboard already holds while the selection stays inside it, so an edit
/// it made reads back the same.
fn read(handler: &mut PlatformInputHandler, held: Option<&Mirror>) -> Option<Mirror> {
    let selection = handler.selected_text_range(false)?.range;
    let marked = handler.marked_text_range();
    let wanted = span(
        selection.clone(),
        held.map(|held| (held.offset, held.text.len())),
    );
    let mut adjusted = None;
    let text = handler.text_for_range(wanted.clone(), &mut adjusted)?;
    let offset = adjusted.map_or(wanted.start, |range| range.start);
    let text: Vec<u16> = text.encode_utf16().collect();
    let local = |range: Range<usize>| {
        range.start.saturating_sub(offset).min(text.len())
            ..range.end.saturating_sub(offset).min(text.len())
    };
    Some(Mirror {
        offset,
        selection: local(selection),
        composing: marked.map(local).filter(|range| !range.is_empty()),
        text,
    })
}

/// The document span to mirror for `selection`: `held` (offset, length)
/// while the selection lies inside it, else from the [`WINDOW`] boundary
/// before the selection to two windows past it.
fn span(selection: Range<usize>, held: Option<(usize, usize)>) -> Range<usize> {
    match held {
        Some((offset, length)) if selection.start >= offset && selection.end <= offset + length => {
            offset..offset + length
        }
        _ => {
            let start = (selection.start / WINDOW).saturating_sub(1) * WINDOW;
            start..selection.end.saturating_add(2 * WINDOW)
        }
    }
}

/// The edit that turns `old` into `new`, both mirrors of the same span:
/// the changed run, widened to cover both composing regions, replaced as
/// one; then the new composing region marked, or the selection put where
/// the keyboard left it.
pub(super) fn apply(handler: &mut impl Handler, old: &Mirror, new: &Mirror) {
    let (before, after) = (&old.text, &new.text);
    let prefix = before
        .iter()
        .zip(after.iter())
        .take_while(|(a, b)| a == b)
        .count();
    let room = before.len().min(after.len()) - prefix;
    let suffix = before
        .iter()
        .rev()
        .zip(after.iter().rev())
        .take(room)
        .take_while(|(a, b)| a == b)
        .count();
    let grown = after.len() as isize - before.len() as isize;
    let mut start = prefix;
    let mut new_end = after.len() - suffix;
    if let Some(composing) = &new.composing {
        start = start.min(composing.start);
        new_end = new_end.max(composing.end);
    }
    if let Some(composing) = &old.composing {
        start = start.min(composing.start);
        new_end = new_end.max((composing.end as isize + grown).max(0) as usize);
    }
    let new_end = new_end.min(after.len()).max(start.min(after.len()));
    let start = start.min(new_end);
    let old_end = ((new_end as isize - grown).max(start as isize) as usize).min(before.len());
    let base = new.offset;
    if before[start..old_end] != after[start..new_end] || old.composing.is_some() {
        handler.replace(
            base + start..base + old_end,
            &String::from_utf16_lossy(&after[start..new_end]),
        );
    }
    match &new.composing {
        Some(composing) => {
            let length = composing.len();
            let within = |at: usize| at.saturating_sub(composing.start).min(length);
            handler.mark(
                base + composing.start..base + composing.end,
                &String::from_utf16_lossy(&after[composing.clone()]),
                within(new.selection.start)..within(new.selection.end),
            );
        }
        None => {
            let wanted = base + new.selection.start..base + new.selection.end;
            if handler.selection() != Some(wanted.clone()) {
                let selected = &after[new.selection.clone()];
                // GPUI's handler has no "select": marking the range with
                // its own text and the whole of it selected, then
                // unmarking, leaves exactly that selection.
                handler.mark(
                    wanted,
                    &String::from_utf16_lossy(selected),
                    0..selected.len(),
                );
                handler.unmark();
            }
        }
    }
}

/// The input handler's calls [`apply`] makes, so it can be tested without
/// a window.
pub(super) trait Handler {
    fn replace(&mut self, range: Range<usize>, text: &str);
    fn mark(&mut self, range: Range<usize>, text: &str, selected: Range<usize>);
    fn unmark(&mut self);
    fn selection(&mut self) -> Option<Range<usize>>;
}

impl Handler for PlatformInputHandler {
    fn replace(&mut self, range: Range<usize>, text: &str) {
        self.replace_text_in_range(Some(range), text);
    }

    fn mark(&mut self, range: Range<usize>, text: &str, selected: Range<usize>) {
        self.replace_and_mark_text_in_range(Some(range), text, Some(selected));
    }

    fn unmark(&mut self) {
        self.unmark_text();
    }

    fn selection(&mut self) -> Option<Range<usize>> {
        self.selected_text_range(false)
            .map(|selection| selection.range)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A plain text field: a document, a selection and a marked range.
    #[derive(Default)]
    struct Field {
        text: Vec<u16>,
        selection: Range<usize>,
        marked: Option<Range<usize>>,
        edits: usize,
    }

    impl Field {
        fn new(text: &str, caret: usize) -> Field {
            Field {
                text: text.encode_utf16().collect(),
                selection: caret..caret,
                ..Field::default()
            }
        }

        fn text(&self) -> String {
            String::from_utf16_lossy(&self.text)
        }

        fn mirror(&self) -> Mirror {
            Mirror {
                offset: 0,
                text: self.text.clone(),
                selection: self.selection.clone(),
                composing: self.marked.clone(),
            }
        }
    }

    impl Handler for Field {
        fn replace(&mut self, range: Range<usize>, text: &str) {
            let inserted: Vec<u16> = text.encode_utf16().collect();
            let end = range.start + inserted.len();
            self.text.splice(range, inserted);
            self.selection = end..end;
            self.marked = None;
            self.edits += 1;
        }

        fn mark(&mut self, range: Range<usize>, text: &str, selected: Range<usize>) {
            let inserted: Vec<u16> = text.encode_utf16().collect();
            let start = range.start;
            let length = inserted.len();
            self.text.splice(range, inserted);
            self.marked = Some(start..start + length);
            self.selection = start + selected.start..start + selected.end;
        }

        fn unmark(&mut self) {
            self.marked = None;
        }

        fn selection(&mut self) -> Option<Range<usize>> {
            Some(self.selection.clone())
        }
    }

    fn mirror(text: &str, selection: Range<usize>, composing: Option<Range<usize>>) -> Mirror {
        Mirror {
            offset: 0,
            text: text.encode_utf16().collect(),
            selection,
            composing,
        }
    }

    /// Runs one keyboard edit and checks the field ends up as the mirror.
    fn typed(field: &mut Field, new: Mirror) {
        let old = field.mirror();
        apply(field, &old, &new);
        assert_eq!(field.mirror(), new, "field is {:?}", field.text());
    }

    #[test]
    fn composing_then_committing_a_word() {
        let mut field = Field::new("local x = ", 10);
        typed(&mut field, mirror("local x = he", 12..12, Some(10..12)));
        typed(&mut field, mirror("local x = hel", 13..13, Some(10..13)));
        typed(&mut field, mirror("local x = hello ", 16..16, None));
        assert_eq!(field.text(), "local x = hello ");
    }

    #[test]
    fn autocorrect_replaces_the_word_before_the_caret() {
        let mut field = Field::new("prnit(1)", 5);
        typed(&mut field, mirror("print(1)", 5..5, None));
        assert_eq!(field.edits, 1);
    }

    #[test]
    fn backspacing_into_a_word_resumes_composing_it() {
        let mut field = Field::new("foo bar", 7);
        typed(&mut field, mirror("foo ba", 6..6, Some(4..6)));
        typed(&mut field, mirror("foo baz", 7..7, Some(4..7)));
        typed(&mut field, mirror("foo baz", 7..7, None));
        assert_eq!(field.text(), "foo baz");
    }

    #[test]
    fn a_caret_move_alone_edits_nothing() {
        let mut field = Field::new("abc def", 7);
        typed(&mut field, mirror("abc def", 2..2, None));
        typed(&mut field, mirror("abc def", 4..7, None));
        assert_eq!((field.edits, field.text().as_str()), (0, "abc def"));
    }

    #[test]
    fn emoji_are_whole_utf16_pairs() {
        let mut field = Field::new("a😀", 3);
        typed(&mut field, mirror("a😀👍", 5..5, None));
        typed(&mut field, mirror("a👍", 3..3, None));
        assert_eq!(field.text(), "a👍");
    }

    #[test]
    fn the_span_stays_put_while_the_caret_is_inside_it() {
        assert_eq!(span(10..10, None), 0..10 + 2 * WINDOW);
        assert_eq!(span(5000..5000, None), 2048..5000 + 2 * WINDOW);
        assert_eq!(span(5001..5001, Some((2048, 3000))), 2048..5048);
        assert_eq!(
            span(9000..9000, Some((2048, 3000))),
            6144..9000 + 2 * WINDOW
        );
    }

    #[test]
    fn the_mirror_starts_at_its_offset() {
        let mut field = Field::new("0123456789", 8);
        let old = Mirror {
            offset: 5,
            text: "56789".encode_utf16().collect(),
            selection: 3..3,
            composing: None,
        };
        let new = Mirror {
            text: "567x89".encode_utf16().collect(),
            selection: 4..4,
            ..old.clone()
        };
        apply(&mut field, &old, &new);
        assert_eq!(field.text(), "01234567x89");
        assert_eq!(field.selection, 9..9);
    }
}
