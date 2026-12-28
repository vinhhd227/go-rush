//! Key codes: what the key types on a US keyboard without Shift, or for the others a number of ours

pub const A: u16 = b'a' as u16;
pub const B: u16 = b'b' as u16;
pub const C: u16 = b'c' as u16;
pub const D: u16 = b'd' as u16;
pub const E: u16 = b'e' as u16;
pub const F: u16 = b'f' as u16;
pub const G: u16 = b'g' as u16;
pub const H: u16 = b'h' as u16;
pub const I: u16 = b'i' as u16;
pub const J: u16 = b'j' as u16;
pub const K: u16 = b'k' as u16;
pub const L: u16 = b'l' as u16;
pub const M: u16 = b'm' as u16;
pub const N: u16 = b'n' as u16;
pub const O: u16 = b'o' as u16;
pub const P: u16 = b'p' as u16;
pub const Q: u16 = b'q' as u16;
pub const R: u16 = b'r' as u16;
pub const S: u16 = b's' as u16;
pub const T: u16 = b't' as u16;
pub const U: u16 = b'u' as u16;
pub const V: u16 = b'v' as u16;
pub const W: u16 = b'w' as u16;
pub const X: u16 = b'x' as u16;
pub const Y: u16 = b'y' as u16;
pub const Z: u16 = b'z' as u16;

pub const N0: u16 = b'0' as u16;
pub const N1: u16 = b'1' as u16;
pub const N2: u16 = b'2' as u16;
pub const N3: u16 = b'3' as u16;
pub const N4: u16 = b'4' as u16;
pub const N5: u16 = b'5' as u16;
pub const N6: u16 = b'6' as u16;
pub const N7: u16 = b'7' as u16;
pub const N8: u16 = b'8' as u16;
pub const N9: u16 = b'9' as u16;

pub const DELETE: u16 = 8;
pub const TAB: u16 = 9;
pub const RETURN: u16 = 13;
pub const ESC: u16 = 27;
pub const SPACE: u16 = b' ' as u16;
pub const LEFT: u16 = 0x100;
pub const RIGHT: u16 = 0x101;
pub const UP: u16 = 0x102;
pub const DOWN: u16 = 0x103;

pub const DOT: u16 = b'.' as u16;
pub const COMMA: u16 = b',' as u16;
pub const SLASH: u16 = b'/' as u16;
pub const SEMICOLON: u16 = b';' as u16;
pub const QUOTE: u16 = b'\'' as u16;
pub const LBRACKET: u16 = b'[' as u16;
pub const RBRACKET: u16 = b']' as u16;
pub const BACKSLASH: u16 = b'\\' as u16;
pub const MINUS: u16 = b'-' as u16;
pub const EQUAL: u16 = b'=' as u16;
pub const BACKQUOTE: u16 = b'`' as u16;

pub fn is_letter(key: u16) -> bool {
    (A..=Z).contains(&key)
}

/// `None` for keys that type nothing, Enter and Tab included
pub fn char_of(key: u16, shift: bool) -> Option<char> {
    const PLAIN: &str = "1234567890-=[]\\;',./`";
    const SHIFTED: &str = "!@#$%^&*()_+{}|:\"<>?~";
    let c = char::from(u8::try_from(key).ok()?);
    if c.is_control() {
        None
    } else if !shift {
        Some(c)
    } else if is_letter(key) {
        Some(c.to_ascii_uppercase())
    } else {
        let shifted = PLAIN
            .find(c)
            .and_then(|index| SHIFTED[index..].chars().next());
        shifted.or(Some(c))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn characters() {
        assert_eq!(char_of(A, false), Some('a'));
        assert_eq!(char_of(A, true), Some('A'));
        assert_eq!(char_of(N0, true), Some(')'));
        assert_eq!(char_of(BACKQUOTE, true), Some('~'));
        assert_eq!(char_of(BACKSLASH, true), Some('|'));
        assert_eq!(char_of(SPACE, true), Some(' '));
        for key in [DELETE, TAB, RETURN, ESC, LEFT, DOWN] {
            assert_eq!(char_of(key, false), None);
        }
    }
}
