//! A text field to type into, for the tests
#![allow(dead_code)] // Not every test uses all of it

use gorush_app::{keys, KeyPress, Method, Modifiers, Reaction, Session, Settings};

pub const NONE: Modifiers = Modifiers {
    ctrl: false,
    alt: false,
    shift: false,
    logo: false,
};
pub const CTRL: Modifiers = Modifiers { ctrl: true, ..NONE };

pub const SHIFT: Modifiers = Modifiers {
    ctrl: false,
    alt: false,
    shift: true,
    logo: false,
};

/// A text field: applies reactions the way an app would show them
pub struct Field {
    pub session: Session,
    pub text: String,
    pub caps_lock: bool,
}

impl Field {
    pub fn new(method: Method) -> Self {
        Self::with(Settings {
            method,
            ..Settings::default()
        })
    }

    pub fn with(settings: Settings) -> Self {
        Self {
            session: Session::new(settings),
            text: String::new(),
            caps_lock: false,
        }
    }

    pub fn press(&mut self, key: u16, mods: Modifiers, own_text: &str) {
        let reaction = self.session.key_down(KeyPress {
            key: Some(key),
            mods,
            caps_lock: self.caps_lock,
        });
        match reaction {
            Reaction::Pass => self.apply_key(key, own_text),
            Reaction::Replace {
                backspaces,
                text,
                resend_key,
            } => {
                for _ in 0..backspaces {
                    self.text.pop();
                }
                self.text.extend(text);
                if resend_key {
                    self.apply_key(key, own_text);
                }
            }
            Reaction::Toggle => self.toggle(),
        }
    }

    pub fn toggle(&mut self) {
        let mut settings = self.session.settings().clone();
        settings.vietnamese = !settings.vietnamese;
        self.session.apply(settings);
    }

    pub fn vietnamese(&self) -> bool {
        self.session.settings().vietnamese
    }

    /// Holds these modifiers one after the other, as a hand would; true if that was the hotkey
    pub fn hold(&mut self, steps: &[Modifiers]) -> bool {
        let hits = steps
            .windows(2)
            .filter(|step| self.session.modifiers_changed(step[0], step[1]));
        hits.count() > 0
    }

    pub fn apply_key(&mut self, key: u16, own_text: &str) {
        if key == keys::DELETE {
            self.text.pop();
        } else {
            self.text.push_str(own_text);
        }
    }

    pub fn type_keys(&mut self, input: &str) -> &mut Self {
        for c in input.chars() {
            let (key, shift) = key_for(c);
            let mods = if shift { SHIFT } else { Modifiers::default() };
            let shown = if c.is_ascii_alphabetic() && self.caps_lock {
                if shift {
                    c.to_ascii_lowercase()
                } else {
                    c.to_ascii_uppercase()
                }
            } else {
                c
            };
            let own_text = if c == '<' {
                String::new()
            } else {
                shown.to_string()
            };
            self.press(key, mods, &own_text);
        }
        self
    }
}

/// `<` stands for Backspace
fn key_for(c: char) -> (u16, bool) {
    let key = match c.to_ascii_lowercase() {
        'a' => keys::A,
        'b' => keys::B,
        'c' => keys::C,
        'd' => keys::D,
        'e' => keys::E,
        'f' => keys::F,
        'g' => keys::G,
        'h' => keys::H,
        'i' => keys::I,
        'j' => keys::J,
        'k' => keys::K,
        'l' => keys::L,
        'm' => keys::M,
        'n' => keys::N,
        'o' => keys::O,
        'p' => keys::P,
        'q' => keys::Q,
        'r' => keys::R,
        's' => keys::S,
        't' => keys::T,
        'u' => keys::U,
        'v' => keys::V,
        'w' => keys::W,
        'x' => keys::X,
        'y' => keys::Y,
        'z' => keys::Z,
        '1' | '!' => keys::N1,
        '2' | '@' => keys::N2,
        '3' | '#' => keys::N3,
        '4' => keys::N4,
        '5' => keys::N5,
        '6' => keys::N6,
        '7' => keys::N7,
        '8' => keys::N8,
        '9' | '(' => keys::N9,
        '0' | ')' => keys::N0,
        '/' | '?' => keys::SLASH,
        ':' => keys::SEMICOLON,
        '~' => keys::BACKQUOTE,
        ' ' => keys::SPACE,
        ',' => keys::COMMA,
        '.' => keys::DOT,
        '\n' => keys::RETURN,
        '\t' => keys::TAB,
        '<' => keys::DELETE,
        '[' => keys::LBRACKET,
        ']' => keys::RBRACKET,
        '-' => keys::MINUS,
        '>' => keys::DOT,
        '\u{1b}' => keys::ESC,
        _ => panic!("no key for {c:?}"),
    };
    (
        key,
        c.is_ascii_uppercase() || matches!(c, '!' | '@' | '#' | '>' | '?' | ':' | '~' | '(' | ')'),
    )
}

pub fn typed(method: Method, input: &str) -> String {
    Field::new(method).type_keys(input).text.clone()
}
