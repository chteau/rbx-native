//! Text typed into a running game. The platform's text input (what the key
//! typed in the keyboard layout, an input method's commit, the emoji
//! picker, dictation, a remote desktop's characters) is what a focused
//! TextBox and the chat bar get, never a guess from the key that was
//! pressed: that one only becomes the game's `KeyCode`.

use std::ops::Range;

use gpui_kit::*;

use super::WorkspaceView;

/// The game view's [`InputHandler`] while a game runs: each piece of text
/// the platform commits goes to [`WorkspaceView::game_text`]. There is no
/// text to edit here, so the queries answer nothing, and a composition
/// shows only once it's committed. It is still reported as marked, so the
/// platform hands the keys that finish it to the input method first.
pub(super) struct GameText(pub(super) WeakEntity<WorkspaceView>);

/// What an input method is composing (marked text): held until the input
/// method commits it, or until a key that ends the typing commits it as it
/// stands.
#[derive(Default)]
pub(super) struct Composition(Option<String>);

impl Composition {
    fn mark(&mut self, text: &str) {
        self.0 = (!text.is_empty()).then(|| text.to_owned());
    }

    fn range(&self) -> Option<Range<usize>> {
        self.0.as_ref().map(|text| 0..text.encode_utf16().count())
    }

    fn take(&mut self) -> Option<String> {
        self.0.take()
    }

    /// What to type before `key` (GPUI's key name) reaches the game: the
    /// open composition when the key submits or leaves the box. Escape
    /// throws it away, as an input method does.
    pub(super) fn before_key(&mut self, key: &str) -> Option<String> {
        match key {
            "enter" | "tab" => self.take(),
            "escape" => self.take().and(None),
            _ => None,
        }
    }
}

impl InputHandler for GameText {
    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Option<UTF16Selection> {
        None
    }

    fn marked_text_range(&mut self, _window: &mut Window, cx: &mut App) -> Option<Range<usize>> {
        self.0.upgrade()?.read(cx).composing.range()
    }

    fn text_for_range(
        &mut self,
        _range_utf16: Range<usize>,
        _adjusted_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Option<String> {
        None
    }

    fn replace_text_in_range(
        &mut self,
        _replacement_range: Option<Range<usize>>,
        text: &str,
        _window: &mut Window,
        cx: &mut App,
    ) {
        let _ = self.0.update(cx, |view, cx| {
            view.composing.take();
            view.game_text(text, cx);
        });
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _range_utf16: Option<Range<usize>>,
        new_text: &str,
        _new_selected_range: Option<Range<usize>>,
        _window: &mut Window,
        cx: &mut App,
    ) {
        let _ = self.0.update(cx, |view, _| view.composing.mark(new_text));
    }

    /// The input method takes the composition as it stands.
    fn unmark_text(&mut self, _window: &mut Window, cx: &mut App) {
        let _ = self.0.update(cx, |view, cx| {
            if let Some(text) = view.composing.take() {
                view.game_text(&text, cx);
            }
        });
    }

    fn bounds_for_range(
        &mut self,
        _range_utf16: Range<usize>,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Option<Bounds<Pixels>> {
        None
    }

    fn character_index_for_point(
        &mut self,
        _point: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Option<usize> {
        None
    }

    /// A touch screen's keyboard comes up only for typing (see
    /// [`wants_keyboard`]), not over the game the moment it runs.
    fn accepts_text_input(&mut self, _window: &mut Window, cx: &mut App) -> bool {
        let Some(view) = self.0.upgrade() else {
            return false;
        };
        let view = view.read(cx);
        wants_keyboard(
            crate::mobile::layout::enabled(),
            view.play.as_ref().is_some_and(|play| play.text_box),
            view.core_gui.has_keys(),
        )
    }

    /// A held key repeats, as it does in Roblox, instead of opening
    /// macOS's accent picker over the game (holding `a` or `e` to walk).
    fn apple_press_and_hold_enabled(&mut self) -> bool {
        false
    }
}

/// Whether the game takes the platform's text input. A hardware keyboard
/// always types (a key is a key, and an input method may compose it); on a
/// touch screen, where taking text input brings the on-screen keyboard
/// up, only while a TextBox or the chat bar is the one typing.
pub(super) fn wants_keyboard(touch: bool, text_box: bool, chat: bool) -> bool {
    !touch || text_box || chat
}

/// What of `text` goes into a TextBox or the chat bar: Return, Tab and
/// Backspace act as keys there, so their control characters are dropped.
pub(super) fn typed(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).collect()
}

#[cfg(test)]
mod tests {
    use rbx_sim::Input;

    use super::super::play_input::PlayInput;
    use super::Composition;

    /// Marked text then Return: the game gets the text first, then the
    /// key, so the box's `FocusLost` sees it typed.
    #[test]
    fn a_composition_is_typed_before_the_return_that_ends_it() {
        let mut composing = Composition::default();
        let mut play = PlayInput::default();
        composing.mark("e\u{301}");
        composing.mark("\u{ea}");
        assert_eq!(composing.range(), Some(0..1));
        assert_eq!(composing.before_key("a"), None);
        if let Some(text) = composing.before_key("enter") {
            play.text(&text);
        }
        play.key("enter", true, false);
        let queued = play.take();
        assert!(matches!(&queued[..], [
            Input::Text { text },
            Input::Key { code, down: true },
        ] if text == "\u{ea}" && code == "Return"));
        assert_eq!(composing.before_key("enter"), None);
    }

    #[test]
    fn escape_throws_the_composition_away() {
        let mut composing = Composition::default();
        composing.mark("\u{3042}");
        assert_eq!(composing.before_key("escape"), None);
        assert_eq!(composing.range(), None);
    }

    #[test]
    fn a_touch_keyboard_only_comes_up_for_typing() {
        use super::wants_keyboard;
        // Playing on a phone: no keyboard over the game.
        assert!(!wants_keyboard(true, false, false));
        // A TextBox focused, or the chat bar open: the keyboard.
        assert!(wants_keyboard(true, true, false));
        assert!(wants_keyboard(true, false, true));
        // A desktop takes its keyboard's text whatever has the focus.
        assert!(wants_keyboard(false, false, false));
    }

    #[test]
    fn control_characters_are_left_to_the_keys() {
        assert_eq!(super::typed("h\u{e9}\r\n\t\u{8}"), "h\u{e9}");
        assert_eq!(super::typed("\u{1f600}"), "\u{1f600}");
    }
}
