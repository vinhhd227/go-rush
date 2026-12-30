//! Windows virtual keys to those of gorush-app

use gorush_app::keys;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

#[rustfmt::skip]
const LETTERS: [u16; 26] = [
    keys::A, keys::B, keys::C, keys::D, keys::E, keys::F, keys::G, keys::H, keys::I,
    keys::J, keys::K, keys::L, keys::M, keys::N, keys::O, keys::P, keys::Q, keys::R,
    keys::S, keys::T, keys::U, keys::V, keys::W, keys::X, keys::Y, keys::Z,
];

#[rustfmt::skip]
const DIGITS: [u16; 10] = [
    keys::N0, keys::N1, keys::N2, keys::N3, keys::N4,
    keys::N5, keys::N6, keys::N7, keys::N8, keys::N9,
];

pub fn engine_key(vk: u16) -> Option<u16> {
    Some(match vk {
        VK_A..=VK_Z => LETTERS[(vk - VK_A) as usize],
        VK_0..=VK_9 => DIGITS[(vk - VK_0) as usize],
        VK_SPACE => keys::SPACE,
        VK_BACK => keys::DELETE,
        VK_TAB => keys::TAB,
        VK_RETURN => keys::RETURN,
        VK_ESCAPE => keys::ESC,
        VK_LEFT => keys::LEFT,
        VK_RIGHT => keys::RIGHT,
        VK_UP => keys::UP,
        VK_DOWN => keys::DOWN,
        VK_OEM_1 => keys::SEMICOLON,
        VK_OEM_2 => keys::SLASH,
        VK_OEM_3 => keys::BACKQUOTE,
        VK_OEM_4 => keys::LBRACKET,
        VK_OEM_5 => keys::BACKSLASH,
        VK_OEM_6 => keys::RBRACKET,
        VK_OEM_7 => keys::QUOTE,
        VK_OEM_COMMA => keys::COMMA,
        VK_OEM_PERIOD => keys::DOT,
        VK_OEM_MINUS => keys::MINUS,
        VK_OEM_PLUS => keys::EQUAL,
        _ => return None,
    })
}

/// Changes the text or moves the caret, unlike the unassigned keys that some programs send to keep
/// the computer awake or a menu closed
pub fn edits_text(vk: u16) -> bool {
    engine_key(vk).is_some() || matches!(vk, VK_PACKET | VK_DELETE | VK_HOME | VK_END)
}

/// Modifier and lock keys: they type nothing and don't move the caret
pub fn is_state_key(vk: u16) -> bool {
    matches!(
        vk,
        VK_SHIFT
            | VK_LSHIFT
            | VK_RSHIFT
            | VK_CONTROL
            | VK_LCONTROL
            | VK_RCONTROL
            | VK_MENU
            | VK_LMENU
            | VK_RMENU
            | VK_LWIN
            | VK_RWIN
            | VK_CAPITAL
            | VK_NUMLOCK
            | VK_SCROLL
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_that_do_nothing_edit_no_text() {
        for vk in [VK_A, VK_BACK, VK_PACKET, VK_HOME] {
            assert!(edits_text(vk));
        }
        for vk in [0xE8, VK_F15, VK_LSHIFT, VK_VOLUME_UP] {
            assert!(!edits_text(vk));
        }
    }

    #[test]
    fn letters_and_digits_match_their_characters() {
        for (vk, c) in (VK_A..=VK_Z)
            .zip('a'..='z')
            .chain((VK_0..=VK_9).zip('0'..='9'))
        {
            let key = engine_key(vk).unwrap();
            assert_eq!(keys::char_of(key, false), Some(c));
        }
    }
}
