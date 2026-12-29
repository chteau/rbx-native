//! A keyboard's keys on Android. winit has this list too, but keeps it to
//! itself, and the input of a phone doesn't come through winit (see
//! `android.rs` beside this).

use winit::keyboard::KeyCode;

/// The key a `KeyEvent.KEYCODE_` number is.
pub(super) fn code(key: u32) -> Option<KeyCode> {
    use KeyCode::*;
    const DIGITS: [KeyCode; 10] = [
        Digit0, Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9,
    ];
    const LETTERS: [KeyCode; 26] = [
        KeyA, KeyB, KeyC, KeyD, KeyE, KeyF, KeyG, KeyH, KeyI, KeyJ, KeyK, KeyL, KeyM, KeyN, KeyO,
        KeyP, KeyQ, KeyR, KeyS, KeyT, KeyU, KeyV, KeyW, KeyX, KeyY, KeyZ,
    ];
    const FUNCTIONS: [KeyCode; 12] = [F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12];
    const NUMPAD: [KeyCode; 10] = [
        Numpad0, Numpad1, Numpad2, Numpad3, Numpad4, Numpad5, Numpad6, Numpad7, Numpad8, Numpad9,
    ];
    let from = |first: u32| (key - first) as usize;
    Some(match key {
        // The phone's back button opens and shuts the menu.
        4 => Escape,
        7..=16 => DIGITS[from(7)],
        19 => ArrowUp,
        20 => ArrowDown,
        21 => ArrowLeft,
        22 => ArrowRight,
        29..=54 => LETTERS[from(29)],
        55 => Comma,
        56 => Period,
        57 => AltLeft,
        58 => AltRight,
        59 => ShiftLeft,
        60 => ShiftRight,
        61 => Tab,
        62 => Space,
        66 => Enter,
        67 => Backspace,
        68 => Backquote,
        69 => Minus,
        // A key of its own for the plus sits where the equals sign does.
        70 | 81 => Equal,
        71 => BracketLeft,
        72 => BracketRight,
        73 => Backslash,
        74 => Semicolon,
        75 => Quote,
        76 => Slash,
        92 => PageUp,
        93 => PageDown,
        111 => Escape,
        112 => Delete,
        113 => ControlLeft,
        114 => ControlRight,
        115 => CapsLock,
        117 => SuperLeft,
        118 => SuperRight,
        122 => Home,
        123 => End,
        124 => Insert,
        131..=142 => FUNCTIONS[from(131)],
        144..=153 => NUMPAD[from(144)],
        154 => NumpadDivide,
        155 => NumpadMultiply,
        156 => NumpadSubtract,
        157 => NumpadAdd,
        158 => NumpadDecimal,
        160 => NumpadEnter,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_go_by_androids_numbers() {
        for (key, is) in [
            (4, KeyCode::Escape),
            (7, KeyCode::Digit0),
            (16, KeyCode::Digit9),
            (29, KeyCode::KeyA),
            (54, KeyCode::KeyZ),
            (67, KeyCode::Backspace),
            (112, KeyCode::Delete),
            (142, KeyCode::F12),
            (153, KeyCode::Numpad9),
        ] {
            assert_eq!(code(key), Some(is), "{key}");
        }
    }

    #[test]
    fn the_phone_keeps_its_own_keys() {
        // Home, both volume keys and power.
        for key in [3, 24, 25, 26] {
            assert_eq!(code(key), None, "{key}");
        }
    }
}
