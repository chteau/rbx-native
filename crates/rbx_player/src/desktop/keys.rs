//! Which `Enum.KeyCode` a physical key is, and which are down.

use std::collections::HashSet;

use rbx_sim::Input;
use winit::keyboard::KeyCode;

/// Keys and mouse buttons down, so a repeat isn't a second press and a
/// window losing the keyboard lets go of them.
#[derive(Default)]
pub(super) struct Held {
    keys: HashSet<&'static str>,
    buttons: HashSet<u8>,
}

impl Held {
    /// A key pressed or let go, with the characters it typed.
    pub(super) fn key(&mut self, code: KeyCode, down: bool, text: &str) -> Vec<Input> {
        let mut out = Vec::new();
        // A repeat types again, though it doesn't press again.
        let text: String = text.chars().filter(|c| !c.is_control()).collect();
        if down && !text.is_empty() {
            out.push(Input::Text { text });
        }
        let Some(name) = name(code) else {
            return out;
        };
        let changed = match down {
            true => self.keys.insert(name),
            false => self.keys.remove(name),
        };
        if changed {
            out.push(Input::Key {
                code: name.to_owned(),
                down,
            });
        }
        out
    }

    pub(super) fn button(&mut self, button: u8, down: bool) -> Option<Input> {
        let changed = match down {
            true => self.buttons.insert(button),
            false => self.buttons.remove(&button),
        };
        changed.then_some(Input::Button { button, down })
    }

    pub(super) fn let_go(&mut self) -> Vec<Input> {
        let keys = self.keys.drain().map(|name| Input::Key {
            code: name.to_owned(),
            down: false,
        });
        let buttons = self.buttons.drain().map(|button| Input::Button {
            button,
            down: false,
        });
        keys.chain(buttons).collect()
    }
}

/// The `Enum.KeyCode` item for a key, which goes by where the key sits on a
/// US keyboard, as winit's own codes do.
fn name(code: KeyCode) -> Option<&'static str> {
    use KeyCode::*;
    Some(match code {
        KeyA => "A",
        KeyB => "B",
        KeyC => "C",
        KeyD => "D",
        KeyE => "E",
        KeyF => "F",
        KeyG => "G",
        KeyH => "H",
        KeyI => "I",
        KeyJ => "J",
        KeyK => "K",
        KeyL => "L",
        KeyM => "M",
        KeyN => "N",
        KeyO => "O",
        KeyP => "P",
        KeyQ => "Q",
        KeyR => "R",
        KeyS => "S",
        KeyT => "T",
        KeyU => "U",
        KeyV => "V",
        KeyW => "W",
        KeyX => "X",
        KeyY => "Y",
        KeyZ => "Z",
        Digit0 => "Zero",
        Digit1 => "One",
        Digit2 => "Two",
        Digit3 => "Three",
        Digit4 => "Four",
        Digit5 => "Five",
        Digit6 => "Six",
        Digit7 => "Seven",
        Digit8 => "Eight",
        Digit9 => "Nine",
        Numpad0 => "KeypadZero",
        Numpad1 => "KeypadOne",
        Numpad2 => "KeypadTwo",
        Numpad3 => "KeypadThree",
        Numpad4 => "KeypadFour",
        Numpad5 => "KeypadFive",
        Numpad6 => "KeypadSix",
        Numpad7 => "KeypadSeven",
        Numpad8 => "KeypadEight",
        Numpad9 => "KeypadNine",
        NumpadAdd => "KeypadPlus",
        NumpadSubtract => "KeypadMinus",
        NumpadMultiply => "KeypadMultiply",
        NumpadDivide => "KeypadDivide",
        NumpadDecimal => "KeypadPeriod",
        NumpadEnter => "KeypadEnter",
        F1 => "F1",
        F2 => "F2",
        F3 => "F3",
        F4 => "F4",
        F5 => "F5",
        F6 => "F6",
        F7 => "F7",
        F8 => "F8",
        F9 => "F9",
        F10 => "F10",
        F11 => "F11",
        F12 => "F12",
        Space => "Space",
        Enter => "Return",
        Tab => "Tab",
        Backspace => "Backspace",
        Escape => "Escape",
        Delete => "Delete",
        Insert => "Insert",
        Home => "Home",
        End => "End",
        PageUp => "PageUp",
        PageDown => "PageDown",
        ArrowUp => "Up",
        ArrowDown => "Down",
        ArrowLeft => "Left",
        ArrowRight => "Right",
        ShiftLeft => "LeftShift",
        ShiftRight => "RightShift",
        ControlLeft => "LeftControl",
        ControlRight => "RightControl",
        AltLeft => "LeftAlt",
        AltRight => "RightAlt",
        SuperLeft => "LeftSuper",
        SuperRight => "RightSuper",
        CapsLock => "CapsLock",
        Minus => "Minus",
        Equal => "Equals",
        BracketLeft => "LeftBracket",
        BracketRight => "RightBracket",
        Backslash => "BackSlash",
        Semicolon => "Semicolon",
        Quote => "Quote",
        Comma => "Comma",
        Period => "Period",
        Slash => "Slash",
        Backquote => "Backquote",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use rbx_reflection::ReflectionDatabase;

    use super::*;

    #[test]
    fn a_repeat_types_again_but_presses_once() {
        let mut held = Held::default();
        let typed = Input::Text { text: "w".into() };
        let first = held.key(KeyCode::KeyW, true, "w");
        assert_eq!(first.len(), 2);
        assert_eq!(first[0], typed, "text comes ahead of its key");
        assert_eq!(held.key(KeyCode::KeyW, true, "w"), [typed]);
        assert_eq!(held.let_go().len(), 1);
        assert!(held.key(KeyCode::KeyW, false, "").is_empty());
    }

    #[test]
    fn enter_types_nothing() {
        let inputs = Held::default().key(KeyCode::Enter, true, "\r");
        assert_eq!(inputs.len(), 1);
    }

    #[test]
    fn names_are_key_codes() {
        let db = ReflectionDatabase::shared();
        for code in [
            KeyCode::KeyA,
            KeyCode::Digit1,
            KeyCode::Numpad5,
            KeyCode::NumpadDecimal,
            KeyCode::Enter,
            KeyCode::Equal,
            KeyCode::Backslash,
            KeyCode::BracketLeft,
            KeyCode::Backquote,
            KeyCode::SuperLeft,
            KeyCode::ArrowUp,
        ] {
            let name = name(code).unwrap();
            assert!(db.enum_value("KeyCode", name).is_some(), "{name}");
        }
    }
}
