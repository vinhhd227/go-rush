//! The word being typed is only lent to the app, which shows it before the caret, and handed over
//! when it is complete. So nothing has to be erased while it changes. Backspace after a word is the
//! exception: the word is in the app then, and stays there while it is changed.

use gorush_app::{keys, KeyPress, Modifiers, Reaction, Session, Settings};

#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    /// Take this many characters before the caret out of the app
    Erase(usize),
    Commit(String),
    /// Show this as the word being typed, in place of the one shown before
    Show(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Swallowed,
    /// The app gets it, after the actions
    Passed,
    /// Swallowed, and Vietnamese was switched on or off
    Toggled,
}

pub struct Composer {
    session: Session,
    /// Not handed over yet
    shown: String,
    /// The app shows something of it
    visible: bool,
    /// The word being typed is in the app already
    in_app: bool,
}

impl Composer {
    pub fn new(settings: Settings) -> Self {
        Self {
            session: Session::new(settings),
            shown: String::new(),
            visible: false,
            in_app: false,
        }
    }

    pub fn settings(&self) -> &Settings {
        self.session.settings()
    }

    pub fn apply(&mut self, settings: Settings) -> Vec<Action> {
        self.session.apply(settings);
        self.hand_over("")
    }

    /// The caret is somewhere else, and the app has kept or dropped what was shown
    pub fn forget(&mut self) {
        self.session.forget_word();
        self.shown.clear();
        self.visible = false;
        self.in_app = false;
    }

    /// As [`Session::modifiers_changed`]
    pub fn modifiers_changed(
        &mut self,
        before: Modifiers,
        after: Modifiers,
    ) -> (bool, Vec<Action>) {
        let toggled = self.session.modifiers_changed(before, after);
        // Ctrl alone ends the word
        let ended = self.session.word_len() == 0;
        let actions = if ended {
            self.hand_over("")
        } else {
            Vec::new()
        };
        (toggled, actions)
    }

    /// `typed`: what the app would insert for this key
    pub fn key_down(&mut self, press: KeyPress, typed: Option<char>) -> (Key, Vec<Action>) {
        let erases = press.key == Some(keys::DELETE) && typed.is_none();
        match self.session.key_down(press) {
            Reaction::Toggle => (Key::Toggled, self.hand_over("")),
            Reaction::Pass => self.pass(typed, erases && plain(press.mods)),
            Reaction::Replace {
                backspaces,
                text,
                resend_key,
            } => self.replace(backspaces.into(), text, typed.filter(|_| resend_key), {
                resend_key && typed.is_none()
            }),
        }
    }

    fn pass(&mut self, typed: Option<char>, erases: bool) -> (Key, Vec<Action>) {
        let in_word = self.session.word_len() > 0;
        if self.shown.is_empty() {
            // Backspace may have opened the word before again
            self.in_app = in_word && (self.in_app || erases);
            if let Some(c) = typed.filter(|_| in_word && !self.in_app) {
                self.shown.push(c);
                return (Key::Swallowed, self.show());
            }
            return (Key::Passed, Vec::new());
        }
        if erases {
            self.shown.pop();
            return (Key::Swallowed, self.show());
        }
        match typed {
            Some(c) if in_word => {
                self.shown.push(c);
                (Key::Swallowed, self.show())
            }
            Some(c) => (Key::Swallowed, self.hand_over(c.encode_utf8(&mut [0; 4]))),
            None => (Key::Passed, self.hand_over("")),
        }
    }

    /// `then`: the character of the key, when that comes after the text. `pass`: the key types none
    /// but has to reach the app.
    fn replace(
        &mut self,
        backspaces: usize,
        text: Vec<char>,
        then: Option<char>,
        pass: bool,
    ) -> (Key, Vec<Action>) {
        let mut left = backspaces;
        while left > 0 && self.shown.pop().is_some() {
            left -= 1;
        }
        let text: String = text.into_iter().chain(then).collect();
        let in_word = self.session.word_len() > 0;
        self.in_app = in_word && (self.in_app || left > 0);
        if in_word && !self.in_app {
            self.shown += &text;
            return (Key::Swallowed, self.show());
        }
        let mut actions = self.hand_over(&text);
        if left > 0 {
            let at = actions.iter().take_while(|a| matches!(a, Action::Show(_)));
            actions.insert(at.count(), Action::Erase(left));
        }
        self.in_app = in_word;
        let key = if pass { Key::Passed } else { Key::Swallowed };
        (key, actions)
    }

    fn show(&mut self) -> Vec<Action> {
        self.visible = !self.shown.is_empty();
        vec![Action::Show(self.shown.clone())]
    }

    /// Everything shown, and `then` after it
    fn hand_over(&mut self, then: &str) -> Vec<Action> {
        self.in_app = false;
        let shown = std::mem::take(&mut self.shown);
        let mut actions = Vec::new();
        if std::mem::take(&mut self.visible) {
            actions.push(Action::Show(String::new()));
        }
        let text = shown + then;
        if !text.is_empty() {
            actions.push(Action::Commit(text));
        }
        actions
    }
}

fn plain(mods: Modifiers) -> bool {
    !(mods.ctrl || mods.alt || mods.logo)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keymap;
    use gorush_app::{Method, Shortcut};

    /// An app with a text field
    struct App {
        composer: Composer,
        text: String,
        shown: String,
    }

    impl App {
        fn new(change: impl FnOnce(&mut Settings)) -> Self {
            let mut settings = Settings::default();
            change(&mut settings);
            Self {
                composer: Composer::new(settings),
                text: String::new(),
                shown: String::new(),
            }
        }

        fn act(&mut self, actions: Vec<Action>) {
            for action in actions {
                match action {
                    Action::Erase(count) => {
                        assert!(self.shown.is_empty(), "erases beside a word that is shown");
                        for _ in 0..count {
                            self.text.pop().expect("nothing left to erase");
                        }
                    }
                    Action::Commit(text) => self.text += &text,
                    Action::Show(text) => self.shown = text,
                }
            }
        }

        /// `<` is Backspace, `^` Ctrl alone
        fn type_keys(&mut self, input: &str) -> &mut Self {
            for c in input.chars() {
                if c == '^' {
                    let ctrl = Modifiers {
                        ctrl: true,
                        ..Modifiers::default()
                    };
                    for (before, after) in
                        [(Modifiers::default(), ctrl), (ctrl, Modifiers::default())]
                    {
                        let (_, actions) = self.composer.modifiers_changed(before, after);
                        self.act(actions);
                    }
                    continue;
                }
                let (keyval, state) = match c {
                    '<' => (0xFF08, 0),
                    '\n' => (0xFF0D, 0),
                    _ => (
                        c as u32,
                        (c.is_ascii_uppercase() || "!@#>?:(".contains(c)) as u32,
                    ),
                };
                let (press, typed) = keymap::press(keyval, state);
                let (key, actions) = self.composer.key_down(press, typed);
                self.act(actions);
                if key == Key::Passed {
                    assert!(self.shown.is_empty(), "{c:?} overtakes the word shown");
                    match c {
                        '<' => drop(self.text.pop()),
                        _ => self.text.push(c),
                    }
                }
            }
            self
        }

        fn all(&self) -> String {
            format!("{}{}", self.text, self.shown)
        }
    }

    fn typed(input: &str) -> String {
        App::new(|settings| {
            settings.shortcuts = [("ko", "không"), ("#hcm", "Hồ Chí Minh"), ("->", "→")]
                .map(|(trigger, text)| Shortcut::new(trigger, text).unwrap())
                .to_vec();
        })
        .type_keys(input)
        .all()
    }

    #[test]
    fn types_like_the_other_systems() {
        for (input, expected) in [
            ("Tieengs Vieetj cos daaus. ", "Tiếng Việt có dấu. "),
            ("xin,chaof", "xin,chào"),
            ("expect, reset\n", "expect, reset\n"),
            ("vieetj<<", "vi"),
            ("vieetjk<", "việt"),
            // Words that are in the app already
            ("hoa <f ", "hoà "),
            ("vieet nam <<<<<j ", "việt "),
            ("tooi <<", "tô"),
            ("reset <", "rết"),
            ("reset < as ", "rết á "),
            ("ko, #hcm a -> ", "không, Hồ Chí Minh a → "),
            ("ko <n ", "kon "),
            ("kh^phas ", "khphá "),
            ("test1 12 ", "test1 12 "),
        ] {
            assert_eq!(typed(input), expected, "{input:?}");
        }
    }

    #[test]
    fn the_word_is_handed_over_when_it_ends() {
        let mut app = App::new(|_| {});
        app.type_keys("vieetj");
        assert_eq!((&*app.text, &*app.shown), ("", "việt"));
        app.type_keys(" ");
        assert_eq!((&*app.text, &*app.shown), ("việt ", ""));
        // Changed where it is
        app.type_keys("<");
        assert_eq!((&*app.text, &*app.shown), ("việt", ""));
        app.type_keys("s");
        assert_eq!((&*app.text, &*app.shown), ("viết", ""));
        app.type_keys(" as");
        assert_eq!((&*app.text, &*app.shown), ("viết ", "á"));
    }

    #[test]
    fn nothing_is_held_back_in_english() {
        let mut app = App::new(|settings| settings.vietnamese = false);
        app.type_keys("as");
        assert_eq!((&*app.text, &*app.shown), ("as", ""));
    }

    #[test]
    fn other_settings_keep_what_is_shown() {
        let mut app = App::new(|_| {});
        app.type_keys("as");
        let actions = app.composer.apply(Settings {
            method: Method::Vni,
            ..Settings::default()
        });
        app.act(actions);
        assert_eq!(app.type_keys(" a1").all(), "á á");
    }

    /// Every sequence must give what the other systems type, which erase and type again
    #[test]
    fn anything_typed_comes_out_as_in_a_plain_field() {
        let mut seed = 0x2545_F491_4F6C_DD1D_u64;
        let mut next = |most: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % most as u64) as usize
        };
        let keys: Vec<char> = "aeiouwsfrxjdnghtcmk<< < ,.->#12".chars().collect();
        for _ in 0..4_000 {
            let input: String = (0..next(24)).map(|_| keys[next(keys.len())]).collect();
            let mut session = Session::new(Settings::default());
            let mut plain = String::new();
            for c in input.chars() {
                let keyval = if c == '<' { 0xFF08 } else { c as u32 };
                let (press, typed) = keymap::press(keyval, "#>".contains(c) as u32);
                let own = |plain: &mut String| match typed {
                    Some(c) => plain.push(c),
                    None => drop(plain.pop()),
                };
                match session.key_down(press) {
                    Reaction::Replace {
                        backspaces,
                        text,
                        resend_key,
                    } => {
                        for _ in 0..backspaces {
                            plain.pop();
                        }
                        plain.extend(text);
                        if resend_key {
                            own(&mut plain);
                        }
                    }
                    _ => own(&mut plain),
                }
            }
            assert_eq!(App::new(|_| {}).type_keys(&input).all(), plain, "{input:?}");
        }
    }
}
