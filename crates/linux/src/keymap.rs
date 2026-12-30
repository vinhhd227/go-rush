//! Keys as IBus sends them: what they type in the user's layout, as an X11 keysym, and the state of
//! the modifiers before the key

use gorush_app::{keys, KeyPress, Modifiers};

const SHIFT: u32 = 1;
const LOCK: u32 = 1 << 1;
const CONTROL: u32 = 1 << 2;
const ALT: u32 = 1 << 3;
const SUPER: u32 = 1 << 6 | 1 << 26 | 1 << 28;
/// The key went up
pub const RELEASE: u32 = 1 << 30;

const SYMBOLS: [u16; 11] = [
    keys::DOT,
    keys::COMMA,
    keys::SLASH,
    keys::SEMICOLON,
    keys::QUOTE,
    keys::LBRACKET,
    keys::RBRACKET,
    keys::BACKSLASH,
    keys::MINUS,
    keys::EQUAL,
    keys::BACKQUOTE,
];

pub fn modifiers(state: u32) -> Modifiers {
    Modifiers {
        ctrl: state & CONTROL != 0,
        alt: state & ALT != 0,
        shift: state & SHIFT != 0,
        logo: state & SUPER != 0,
    }
}

/// Modifier and lock keys, dead keys and the like: they type nothing and don't move the caret
pub fn is_state_key(keyval: u32) -> bool {
    matches!(keyval, 0xFFE1..=0xFFEE | 0xFF7F | 0xFF14 | 0xFE01..=0xFE0F)
}

/// The modifiers held once this key is down or up
pub fn after(keyval: u32, state: u32) -> Modifiers {
    let down = state & RELEASE == 0;
    let mut held = modifiers(state);
    match keyval {
        0xFFE1 | 0xFFE2 => held.shift = down,
        0xFFE3 | 0xFFE4 => held.ctrl = down,
        0xFFE7..=0xFFEA => held.alt = down,
        0xFFEB | 0xFFEC => held.logo = down,
        _ => {}
    }
    held
}

/// The key press for the session, and the character the app would insert
pub fn press(keyval: u32, state: u32) -> (KeyPress, Option<char>) {
    let mods = modifiers(state);
    let shortcut = mods.ctrl || mods.alt || mods.logo;
    let typed = match keyval {
        0x20..=0x7E | 0xA0..=0xFF => char::from_u32(keyval),
        // Letters of other alphabets
        0x0100_0100..=0x0110_FFFF => char::from_u32(keyval - 0x0100_0000),
        _ => None,
    }
    .filter(|_| !shortcut);
    let key = match keyval {
        0xFF08 => Some(keys::DELETE),
        0xFF09 => Some(keys::TAB),
        0xFF0D => Some(keys::RETURN),
        0xFF1B => Some(keys::ESC),
        0xFF51 => Some(keys::LEFT),
        0xFF52 => Some(keys::UP),
        0xFF53 => Some(keys::RIGHT),
        0xFF54 => Some(keys::DOWN),
        0x20 => Some(keys::SPACE),
        0x5A | 0x7A if shortcut => Some(keys::Z),
        _ => typed.and_then(|c| key_of(c, mods.shift)),
    };
    let caps_lock = match typed {
        Some(c) if c.is_ascii_alphabetic() => c.is_ascii_uppercase() != mods.shift,
        _ => state & LOCK != 0,
    };
    let press = KeyPress {
        key,
        mods,
        caps_lock,
    };
    (press, typed)
}

fn key_of(typed: char, shift: bool) -> Option<u16> {
    (keys::A..=keys::Z)
        .chain(keys::N0..=keys::N9)
        .chain(SYMBOLS)
        .find(|&key| {
            if keys::is_letter(key) {
                keys::char_of(key, false) == Some(typed.to_ascii_lowercase())
            } else {
                keys::char_of(key, shift) == Some(typed)
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_whatever_types_them() {
        let capital = |state| {
            let (press, typed) = press('A' as u32, state);
            assert_eq!((press.key, typed), (Some(keys::A), Some('A')));
            press.caps_lock != press.mods.shift
        };
        assert!(capital(SHIFT) && capital(LOCK));
        // Both give a small letter
        let (both, _) = press('a' as u32, SHIFT | LOCK);
        assert!(both.caps_lock && both.mods.shift);
    }

    #[test]
    fn what_types_nothing() {
        assert_eq!(press('a' as u32, CONTROL).1, None);
        assert_eq!(press(0xFF0D, 0).1, None);
        // The keypad
        assert_eq!(press(0xFFB1, 0).0.key, None);
        // French, and Russian
        assert_eq!(press(0xE9, 0).1, Some('é'));
        assert_eq!(press(0x0100_0430, 0).1, Some('а'));
    }

    #[test]
    fn hotkeys() {
        let (space, _) = press(0x20, CONTROL);
        assert!(space.key == Some(keys::SPACE) && space.mods.ctrl);
        assert_eq!(press('z' as u32, ALT).0.key, Some(keys::Z));
        assert!(after(0xFFE3, 0).ctrl);
        assert!(!after(0xFFE3, CONTROL | RELEASE).ctrl);
    }
}
