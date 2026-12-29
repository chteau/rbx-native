//! Play (local): the keyboard and mouse go to the game, as a client's do,
//! not to the free camera. They're queued here as `rbx_sim` inputs; the run
//! hands them to the game each frame, and the game's camera (our own
//! default one, or the place's scripts) decides where the view looks and
//! whether the mouse is locked.

use std::collections::HashSet;
use std::rc::Rc;

use gpui_kit::Keystroke;
use rbx_sim::{Input, MouseBehavior};

/// Takes input the moment it happens (see [`PlayInput::send_to`]).
#[derive(Clone)]
pub(crate) struct Sink(pub(crate) Rc<dyn Fn(Input)>);

impl std::fmt::Debug for Sink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Sink")
    }
}

#[derive(Debug, Default)]
pub(crate) struct PlayInput {
    queued: Vec<Input>,
    /// Where input goes the moment it happens, instead of waiting in
    /// `queued` for whoever takes it next.
    sink: Option<Sink>,
    /// Keys (as `KeyCode` names) and mouse buttons down, so a repeat isn't
    /// a second press and losing focus releases them.
    keys: HashSet<String>,
    /// A key was let go that wasn't down: another key's release came under
    /// the wrong name (see [`Self::pressed_again`]).
    stray: bool,
    buttons: HashSet<u8>,
    /// What the game asked of the mouse on the last frame.
    pub(crate) mouse: MouseBehavior,
}

/// The `Enum.KeyCode` of a GPUI key name. A `KeyCode` names a key by where
/// it sits on a US keyboard, whatever the layout types there: measured in
/// Studio's Play on a French layout, the key typing `&` is `One` with or
/// without Shift, `a` is `Q`, `m` is `Semicolon` and `!` is `Slash`. GPUI
/// reports the character typed, not the key, so the place is worked back
/// from the character and the layout: a shifted character (`!` on US, `1`
/// on AZERTY) gives its key too.
pub(crate) fn key_code(key: &str, azerty: bool) -> Option<String> {
    let named = match key {
        "space" => "Space",
        "enter" => "Return",
        "tab" => "Tab",
        "backspace" => "Backspace",
        "escape" => "Escape",
        "delete" => "Delete",
        "insert" => "Insert",
        "home" => "Home",
        "end" => "End",
        "pageup" => "PageUp",
        "pagedown" => "PageDown",
        "up" => "Up",
        "down" => "Down",
        "left" => "Left",
        "right" => "Right",
        "shift" => "LeftShift",
        "control" => "LeftControl",
        "alt" => "LeftAlt",
        _ => "",
    };
    if !named.is_empty() {
        return Some(named.to_owned());
    }
    if let Some(f) = key.strip_prefix('f').filter(|n| n.parse::<u8>().is_ok()) {
        return Some(format!("F{f}"));
    }
    let position = if azerty {
        azerty_position(key)
    } else {
        us_position(key)
    };
    position.map(str::to_owned)
}

const DIGITS: [&str; 10] = [
    "Zero", "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine",
];

/// A letter's own key, either case (one let go with Shift held can come
/// back as its capital).
fn letter(key: &str) -> Option<char> {
    let mut chars = key.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if c.is_ascii_alphabetic() => Some(c.to_ascii_uppercase()),
        _ => None,
    }
}

fn letter_code(c: char) -> &'static str {
    const LETTERS: [&str; 26] = [
        "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R",
        "S", "T", "U", "V", "W", "X", "Y", "Z",
    ];
    LETTERS[(c as u8 - b'A') as usize]
}

/// The US key typing `key`, unshifted or shifted.
fn us_position(key: &str) -> Option<&'static str> {
    if let Some(c) = letter(key) {
        return Some(letter_code(c));
    }
    Some(match key {
        "0" | ")" => DIGITS[0],
        "1" | "!" => DIGITS[1],
        "2" | "@" => DIGITS[2],
        "3" | "#" => DIGITS[3],
        "4" | "$" => DIGITS[4],
        "5" | "%" => DIGITS[5],
        "6" | "^" => DIGITS[6],
        "7" | "&" => DIGITS[7],
        "8" | "*" => DIGITS[8],
        "9" | "(" => DIGITS[9],
        "-" | "_" => "Minus",
        "=" | "+" => "Equals",
        "[" | "{" => "LeftBracket",
        "]" | "}" => "RightBracket",
        "\\" | "|" => "BackSlash",
        ";" | ":" => "Semicolon",
        "'" | "\"" => "Quote",
        "," | "<" => "Comma",
        "." | ">" => "Period",
        "/" | "?" => "Slash",
        "`" | "~" => "Backquote",
        _ => return None,
    })
}

/// The US key at the place of the French AZERTY key typing `key`,
/// unshifted or shifted. Its non-ASCII characters come as themselves
/// (Windows, macOS) or as their X keysym names (Linux). The key between
/// left Shift and W, `<`, has no US place: Studio reads it as
/// `KeyCode.None`, so it gives nothing here.
fn azerty_position(key: &str) -> Option<&'static str> {
    if let Some(c) = letter(key) {
        return Some(match c {
            'A' => "Q",
            'Q' => "A",
            'Z' => "W",
            'W' => "Z",
            'M' => "Semicolon",
            c => letter_code(c),
        });
    }
    Some(match key {
        "&" | "1" => DIGITS[1],
        "é" | "eacute" | "2" => DIGITS[2],
        "\"" | "3" => DIGITS[3],
        "'" | "4" => DIGITS[4],
        "(" | "5" => DIGITS[5],
        "-" | "6" => DIGITS[6],
        "è" | "egrave" | "7" => DIGITS[7],
        "_" | "8" => DIGITS[8],
        "ç" | "ccedilla" | "9" => DIGITS[9],
        "à" | "agrave" | "0" => DIGITS[0],
        ")" | "°" | "degree" => "Minus",
        "=" | "+" => "Equals",
        "^" | "dead_circumflex" | "¨" | "dead_diaeresis" => "LeftBracket",
        "$" | "dollar" | "£" | "sterling" => "RightBracket",
        "ù" | "ugrave" | "%" => "Quote",
        "*" | "µ" | "mu" => "BackSlash",
        "," | "?" => "M",
        ";" | "." => "Comma",
        ":" | "/" => "Period",
        "!" | "§" | "section" => "Slash",
        "²" | "twosuperior" => "Backquote",
        _ => return None,
    })
}

/// The platform's name for the key `code` (an `Enum.KeyCode` name) on this
/// layout, [`key_code`] worked backwards.
pub(crate) fn platform_key(code: &str, azerty: bool) -> Option<String> {
    const NAMED: &[&str] = &[
        "space",
        "enter",
        "tab",
        "backspace",
        "escape",
        "delete",
        "insert",
        "home",
        "end",
        "pageup",
        "pagedown",
        "up",
        "down",
        "left",
        "right",
        "shift",
        "control",
        "alt",
    ];
    let typed = ('a'..='z')
        .chain('0'..='9')
        .chain("&é\"'(-è_çà)=^$ù*,;:!<`~[]\\/.-'".chars())
        .map(String::from);
    let function = (1..=12).map(|n| format!("f{n}"));
    NAMED
        .iter()
        .map(|key| (*key).to_owned())
        .chain(function)
        .chain(typed)
        .find(|key| key_code(key, azerty).as_deref() == Some(code))
}

impl PlayInput {
    /// A key by its `Enum.KeyCode` name, held or let go.
    pub(crate) fn code_name(&mut self, code: &str, pressed: bool) {
        self.code(code.to_owned(), pressed);
    }

    /// A key pressed or released; `false` for one the game has no code for.
    pub(crate) fn key(&mut self, key: &str, pressed: bool, azerty: bool) -> bool {
        let Some(code) = key_code(key, azerty) else {
            self.stray |= !pressed;
            return false;
        };
        self.stray |= !pressed && !self.keys.contains(&code);
        self.code(code, pressed);
        true
    }

    /// A press of `key` that the platform doesn't call a repeat, before it
    /// goes to [`Self::keystroke`]. X never says which presses are repeats,
    /// so one of a key already down is taken for a repeat, unless a release
    /// went astray since: X reports a letter let go after Shift as another
    /// key, and then the key is let go here first.
    pub(crate) fn pressed_again(&mut self, key: &str, azerty: bool) {
        let Some(code) = key_code(key, azerty) else {
            return;
        };
        if self.keys.contains(&code) && std::mem::take(&mut self.stray) {
            self.code(code, false);
        }
    }

    /// A platform keystroke pressed or released, with the Shift it was
    /// typed with: X reports that Shift on the key itself and may report
    /// the modifier change after it. Only ever a press: Windows and macOS
    /// clear Shift off a key it changed (Shift+1 comes as `!`) while Shift
    /// is still down, and its release comes as a modifier change.
    pub(crate) fn keystroke(&mut self, keystroke: &Keystroke, pressed: bool, azerty: bool) -> bool {
        if pressed && keystroke.modifiers.shift {
            self.shift(true);
        }
        self.key(&keystroke.key, pressed, azerty)
    }

    /// Characters typed or pasted, for the game's focused TextBox. Empty,
    /// it tells the game up front that text comes this way: the platform
    /// sends a key's text after the key, and a box must not type the key's
    /// US character first.
    pub(crate) fn text(&mut self, text: &str) {
        self.push(Input::Text {
            text: text.to_owned(),
        });
    }

    /// A character that came with no key (see `WorkspaceView::keyed`):
    /// the game also gets a press of the key it is on, so `W` still walks.
    pub(crate) fn tap_typed(&mut self, text: &str, azerty: bool) {
        let mut chars = text.chars();
        if let (Some(c), None) = (chars.next(), chars.next()) {
            if let Some(code) = key_code(&c.to_string(), azerty) {
                self.tap(&code);
            }
        }
    }

    /// Shift, which only ever arrives as a modifier change.
    pub(crate) fn shift(&mut self, held: bool) {
        self.code("LeftShift".to_owned(), held);
    }

    fn code(&mut self, code: String, pressed: bool) {
        let changed = if pressed {
            self.keys.insert(code.clone())
        } else {
            self.keys.remove(&code)
        };
        if changed {
            self.push(Input::Key {
                code,
                down: pressed,
            });
        }
    }

    pub(crate) fn button(&mut self, button: u8, down: bool) {
        let changed = if down {
            self.buttons.insert(button)
        } else {
            self.buttons.remove(&button)
        };
        if changed {
            self.push(Input::Button { button, down });
        }
    }

    /// A key pressed and let go at once (a hotbar slot clicked).
    pub(crate) fn tap(&mut self, code: &str) {
        for down in [true, false] {
            self.push(Input::Key {
                code: code.to_owned(),
                down,
            });
        }
    }

    pub(crate) fn moved(&mut self, position: [f32; 2], delta: [f32; 2]) {
        self.push(Input::Move { position, delta });
    }

    pub(crate) fn wheel(&mut self, notches: f32) {
        self.push(Input::Wheel { notches });
    }

    /// Every mouse button is up: any still held is let go.
    pub(crate) fn buttons_up(&mut self) {
        for button in std::mem::take(&mut self.buttons) {
            self.push(Input::Button {
                button,
                down: false,
            });
        }
    }

    /// Nothing stays held once the view loses the keyboard.
    pub(crate) fn release(&mut self) {
        self.stray = false;
        for code in std::mem::take(&mut self.keys) {
            self.push(Input::Key { code, down: false });
        }
        self.buttons_up();
    }

    fn push(&mut self, input: Input) {
        match &self.sink {
            Some(sink) => (sink.0)(input),
            None => self.queued.push(input),
        }
    }

    /// Sends input to `sink` as it happens from here on.
    pub(crate) fn send_to(&mut self, sink: Sink) {
        for input in std::mem::take(&mut self.queued) {
            (sink.0)(input);
        }
        self.sink = Some(sink);
    }

    /// What happened since the last frame, in order.
    pub(crate) fn take(&mut self) -> Vec<Input> {
        std::mem::take(&mut self.queued)
    }

    /// Whether the game wants the pointer held (shift lock, first person,
    /// a right-drag).
    pub(crate) fn wants_lock(&self) -> bool {
        self.mouse != MouseBehavior::Default
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A character with no key (Windows' `VK_PACKET`) still presses its key
    /// for the game; a whole string (an input method's commit) presses none.
    #[test]
    fn a_keyless_character_taps_its_key() {
        let mut play = PlayInput::default();
        play.tap_typed("w", false);
        play.tap_typed("\u{e9}", true);
        play.tap_typed("\u{3042}\u{3044}", false);
        let codes: Vec<(String, bool)> = play
            .take()
            .into_iter()
            .filter_map(|input| match input {
                Input::Key { code, down } => Some((code, down)),
                _ => None,
            })
            .collect();
        let expected = [("W", true), ("W", false), ("Two", true), ("Two", false)];
        assert_eq!(codes, expected.map(|(code, down)| (code.to_owned(), down)));
    }

    #[test]
    fn keys_become_key_codes_by_position() {
        assert_eq!(key_code("w", false).as_deref(), Some("W"));
        assert_eq!(key_code("W", false).as_deref(), Some("W"));
        assert_eq!(key_code("space", false).as_deref(), Some("Space"));
        assert_eq!(key_code("3", false).as_deref(), Some("Three"));
        assert_eq!(key_code("f5", false).as_deref(), Some("F5"));
        // Shift held: the US digit row's symbols are still its digits.
        assert_eq!(key_code("!", false).as_deref(), Some("One"));
        assert_eq!(key_code("?", false).as_deref(), Some("Slash"));
    }

    /// Every French AZERTY key Studio's Play was pressed with, and the
    /// `KeyCode` it printed, unshifted and (digits) shifted.
    #[test]
    fn azerty_keys_read_like_studio_s() {
        let measured = [
            ("&", "One"),
            ("1", "One"),
            ("é", "Two"),
            ("eacute", "Two"),
            ("ç", "Nine"),
            ("ccedilla", "Nine"),
            ("à", "Zero"),
            ("agrave", "Zero"),
            (")", "Minus"),
            ("=", "Equals"),
            ("a", "Q"),
            ("z", "W"),
            ("q", "A"),
            ("w", "Z"),
            ("dead_circumflex", "LeftBracket"),
            ("$", "RightBracket"),
            ("m", "Semicolon"),
            ("*", "BackSlash"),
            (",", "M"),
            (";", "Comma"),
            (":", "Period"),
            ("/", "Period"),
            ("!", "Slash"),
        ];
        for (key, code) in measured {
            assert_eq!(key_code(key, true).as_deref(), Some(code), "{key}");
        }
        assert_eq!(key_code("<", true), None);
    }

    #[test]
    fn a_repeat_is_not_a_second_press_and_release_lets_go() {
        let mut input = PlayInput::default();
        assert!(input.key("w", true, false));
        assert!(input.key("w", true, false));
        input.button(2, true);
        input.release();
        assert_eq!(
            input.take(),
            vec![
                Input::Key {
                    code: "W".into(),
                    down: true
                },
                Input::Button {
                    button: 2,
                    down: true
                },
                Input::Key {
                    code: "W".into(),
                    down: false
                },
                Input::Button {
                    button: 2,
                    down: false
                },
            ]
        );
    }

    fn keys_of(input: &mut PlayInput) -> Vec<(String, bool)> {
        input
            .take()
            .into_iter()
            .filter_map(|input| match input {
                Input::Key { code, down } => Some((code, down)),
                _ => None,
            })
            .collect()
    }

    /// A key held on X sends press after press, none marked as a repeat:
    /// the game hears one, and one release.
    #[test]
    fn a_held_key_is_one_press() {
        let mut input = PlayInput::default();
        for _ in 0..5 {
            input.pressed_again("w", false);
            input.key("w", true, false);
        }
        input.key("w", false, false);
        let expected = [("W", true), ("W", false)];
        assert_eq!(
            keys_of(&mut input),
            expected.map(|(code, down)| (code.to_owned(), down))
        );
    }

    /// A release that came as another key's (known here or not): the next
    /// press of the key is a new one, and the repeats after it are not.
    #[test]
    fn a_key_whose_release_went_astray_is_pressed_again() {
        for astray in ["q", "no such key"] {
            let mut input = PlayInput::default();
            input.pressed_again("w", false);
            input.key("w", true, false);
            input.key(astray, false, false);
            for _ in 0..3 {
                input.pressed_again("w", false);
                input.key("w", true, false);
            }
            let expected = [("W", true), ("W", false), ("W", true)];
            assert_eq!(
                keys_of(&mut input),
                expected.map(|(code, down)| (code.to_owned(), down)),
                "{astray}"
            );
        }
    }

    /// The keystrokes GPUI's Windows back end makes of a scan-code
    /// `SendInput` (`1`, `W`, Shift+1): the key as the virtual key's
    /// character, and Shift taken off a key it changed. Each reaches the
    /// game as its `KeyCode`, and Shift stays held through Shift+1.
    #[test]
    fn windows_keystrokes_reach_the_game_by_key_code() {
        let windows = |key: &str, shift: bool| Keystroke {
            key: key.into(),
            key_char: Some(key.into()),
            modifiers: gpui_kit::Modifiers {
                shift,
                ..Default::default()
            },
        };
        let mut input = PlayInput::default();
        for key in ["1", "w"] {
            assert!(input.keystroke(&windows(key, false), true, false));
            assert!(input.keystroke(&windows(key, false), false, false));
        }
        input.shift(true);
        assert!(input.keystroke(&windows("!", false), true, false));
        let pressed = keys_of(&mut input);
        let expected = [
            ("One", true),
            ("One", false),
            ("W", true),
            ("W", false),
            ("LeftShift", true),
            ("One", true),
        ];
        assert_eq!(
            pressed,
            expected.map(|(code, down)| (code.to_owned(), down))
        );
        // AZERTY on Windows: the digit row's unshifted characters.
        let mut azerty = PlayInput::default();
        assert!(azerty.keystroke(&windows("&", false), true, true));
        assert_eq!(keys_of(&mut azerty), [("One".to_owned(), true)]);
    }
}
