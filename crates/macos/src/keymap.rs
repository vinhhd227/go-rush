//! Key codes of a Mac to those of gorush-app

use gorush_app::keys;

const Z: u16 = 6;
/// The keypad, whose keys type the same characters as others
const KEYPAD: std::ops::RangeInclusive<u16> = 65..=92;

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

/// `code` says where the key is, `typed` what it types there in the user's layout. With a modifier
/// for shortcuts held, what it types means nothing.
pub fn engine_key(code: u16, typed: Option<char>, shift: bool, shortcut: bool) -> Option<u16> {
    match code {
        49 => return Some(keys::SPACE),
        51 => return Some(keys::DELETE),
        48 => return Some(keys::TAB),
        36 => return Some(keys::RETURN),
        53 => return Some(keys::ESC),
        123 => return Some(keys::LEFT),
        124 => return Some(keys::RIGHT),
        125 => return Some(keys::DOWN),
        126 => return Some(keys::UP),
        _ if KEYPAD.contains(&code) => return None,
        _ if shortcut => return (code == Z).then_some(keys::Z),
        _ => {}
    }
    let typed = typed?;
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

/// Whether Caps Lock counts for this key. With Shift held too, macOS types capitals, where Windows
/// types small letters.
pub fn caps_lock_counts(typed: Option<char>, shift: bool, caps_lock: bool) -> bool {
    match typed {
        Some(c) if c.is_ascii_alphabetic() => c.is_ascii_uppercase() != shift,
        _ => caps_lock,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(code: u16, typed: char) -> Option<u16> {
        engine_key(code, Some(typed), false, false)
    }

    #[test]
    fn follows_the_layout_of_the_user() {
        assert_eq!(plain(0, 'a'), Some(keys::A));
        // The same key on a French keyboard
        assert_eq!(plain(0, 'q'), Some(keys::Q));
        assert_eq!(plain(19, 'é'), None);
    }

    #[test]
    fn shift_and_caps_lock() {
        let key = |typed, shift| engine_key(0, Some(typed), shift, false);
        assert_eq!(key('A', true), Some(keys::A));
        assert_eq!(key('A', false), Some(keys::A));
        assert_eq!(key('!', true), Some(keys::N1));
        assert_eq!(key('1', false), Some(keys::N1));
        // Typed with Shift on a French keyboard: the engine would take it for "!"
        assert_eq!(key('1', true), None);
    }

    /// What the session makes of it: a capital when Caps Lock and Shift differ
    #[test]
    fn capitals_are_what_macos_types() {
        for (typed, shift, caps_lock) in [
            ('A', true, false),
            ('A', false, true),
            ('A', true, true),
            ('a', false, false),
        ] {
            let capital = caps_lock_counts(Some(typed), shift, caps_lock) != shift;
            assert_eq!(capital, typed == 'A');
        }
    }

    #[test]
    fn the_keypad_is_not_for_marks() {
        assert_eq!(plain(83, '1'), None);
        assert_eq!(plain(76, '\u{3}'), None);
    }

    #[test]
    fn hotkeys_are_known_whatever_they_type() {
        let key = |code, typed| engine_key(code, typed, false, true);
        assert_eq!(key(6, Some('Ω')), Some(keys::Z));
        assert_eq!(key(49, Some('\0')), Some(keys::SPACE));
        assert_eq!(key(0, Some('å')), None);
    }
}
