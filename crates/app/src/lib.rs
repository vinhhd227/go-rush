//! What every platform shares: which keys go to the engine, what to do with its answer, and the
//! settings. No OS calls here apart from the settings file; a platform shell feeds in key presses
//! and carries out the returned [`Reaction`].

pub mod keys;
mod settings;
pub mod update;

use gorush_engine::{Edit, Engine, Key, Options};

pub use settings::{unikey, Hotkey, Method, Settings, Shortcut, ShortcutError};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// Windows, Command or Super
    pub logo: bool,
}

impl Modifiers {
    /// Held for a shortcut of the app or the system, never to type text
    fn is_shortcut(self) -> bool {
        self.ctrl || self.alt || self.logo
    }

    fn any(self) -> bool {
        self != Self::default()
    }

    fn within(self, other: Self) -> bool {
        self.ctrl <= other.ctrl
            && self.alt <= other.alt
            && self.shift <= other.shift
            && self.logo <= other.logo
    }
}

/// A key going down. Modifier keys are reported with [`Session::modifiers_changed`] instead, lock
/// keys not at all.
#[derive(Clone, Copy, Debug)]
pub struct KeyPress {
    /// One of [`keys`], `None` for those that type nothing we follow (Home, F5, numpad...)
    pub key: Option<u16>,
    pub mods: Modifiers,
    pub caps_lock: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Reaction {
    /// Let the key through untouched
    Pass,
    /// Swallow the key, erase `backspaces` characters and type `text`
    Replace {
        backspaces: u8,
        text: Vec<char>,
        /// Then send the swallowed key: the text goes before it ("tẽt" + "," gives "text,")
        resend_key: bool,
    },
    /// Swallow the key and switch between Vietnamese and English
    Toggle,
}

/// The engine loads its dictionaries when a word first needs them, which takes a few milliseconds.
/// Call this at startup so that no key waits for it.
pub fn load_dictionaries() {
    gorush_engine::load_words();
}
/// The word being typed. The engine keeps one too, but that is not always what the screen shows.
#[derive(Default)]
struct Word {
    keys: Vec<KeyPress>,
    shown: Vec<char>,
}

impl Word {
    /// Longer than any word; a longer one can't be taken back
    const MAX_KEYS: usize = 64;

    /// `caps` as the engine gets it
    fn follow(&mut self, press: KeyPress, caps: bool, reaction: &Reaction) {
        let KeyPress { key, mods, .. } = press;
        let text = key
            .filter(|_| !mods.is_shortcut())
            .and_then(|key| keys::char_of(key, caps))
            .filter(|c| !c.is_whitespace());
        let erases = key == Some(keys::DELETE) && !mods.is_shortcut();
        let symbol = text.is_some_and(|c| !c.is_alphanumeric());
        if (text.is_none() && !erases) || symbol || self.keys.len() == Self::MAX_KEYS {
            *self = Self::default();
        }
        if text.is_none() && !erases {
            return;
        }
        self.keys.push(press);
        match reaction {
            Reaction::Replace {
                backspaces,
                text: new,
                resend_key,
            } if !symbol => {
                let kept = self.shown.len().saturating_sub(*backspaces as usize);
                self.shown.truncate(kept);
                self.shown.extend(new);
                self.shown.extend(text.filter(|_| *resend_key));
            }
            _ if erases => {
                self.shown.pop();
            }
            _ => self.shown.extend(text),
        }
    }
}

/// A word that the space after it has just changed: an English word restored, a shortcut expanded
struct Change {
    word: Word,
    /// How many characters at the end of the word were erased, and how many typed instead
    erased: usize,
    typed: u8,
}
pub struct Session {
    engine: Engine,
    settings: Settings,
    /// Only modifiers have been pressed since none was held, so releasing them may be the hotkey
    only_modifiers: bool,
    /// Ctrl went down by itself and nothing else has been pressed since
    only_ctrl: bool,
    word: Word,
    /// Made by the last key
    change: Option<Change>,
    /// The last key took a change back: another space means to keep the word
    taken_back: bool,
}

impl Session {
    pub fn new(settings: Settings) -> Self {
        let mut session = Self {
            engine: Engine::new(options(&Settings::default())),
            settings: Settings::default(),
            only_modifiers: false,
            only_ctrl: false,
            word: Word::default(),
            change: None,
            taken_back: false,
        };
        session.apply(settings);
        session
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn apply(&mut self, settings: Settings) {
        let shortcuts = settings
            .shortcuts
            .iter()
            .filter(|_| settings.expand_shortcuts)
            .map(|shortcut| (shortcut.trigger.clone(), shortcut.text.clone()))
            .collect();
        self.engine.set(options(&settings), shortcuts);
        self.settings = settings;
        self.forget_word();
    }

    /// The caret may be somewhere else now (focus change, navigation key): the next key starts a
    /// new word.
    pub fn forget_word(&mut self) {
        self.engine.forget();
        self.forget_typed();
    }

    fn forget_typed(&mut self) {
        self.word = Word::default();
        self.change = None;
        self.taken_back = false;
    }

    /// How long the word being typed is, 0 between words
    pub fn word_len(&self) -> usize {
        self.engine.word_len()
    }

    /// The app says that the focus moved inside its window. Clicks, Tab and shortcuts that do this
    /// are seen by themselves, and browsers say it late, in the middle of a word. Only a first
    /// letter is forgotten: it may have been a command, such as `c` to write a mail.
    pub fn focus_moved_in_window(&mut self) {
        if self.engine.word_len() <= 1 {
            self.engine.focus_moved();
            self.forget_typed();
        }
    }

    pub fn clicked(&mut self) {
        // Ctrl+Shift+click is not the hotkey Ctrl+Shift
        self.only_modifiers = false;
        self.only_ctrl = false;
        self.forget_word();
    }

    /// The modifier keys held before and after one of them went down or up. `true` to switch
    /// between Vietnamese and English; the key itself always goes through. Ctrl pressed and
    /// released alone ends the word, to type "khphá" or to keep a shortcut from expanding.
    pub fn modifiers_changed(&mut self, before: Modifiers, after: Modifiers) -> bool {
        if before == after {
            return false;
        }
        let ctrl = Modifiers {
            ctrl: true,
            ..Modifiers::default()
        };
        if self.only_ctrl && before == ctrl && !after.any() {
            self.forget_word();
        }
        self.only_ctrl = !before.any() && after == ctrl;
        let hotkey = self.settings.hotkey.modifiers();
        if before.within(after) {
            self.only_modifiers = (self.only_modifiers || !before.any()) && after.within(hotkey);
            return false;
        }
        let pressed =
            self.settings.hotkey == Hotkey::CtrlShift && self.only_modifiers && before == hotkey;
        self.only_modifiers &= !pressed;
        pressed
    }

    pub fn key_down(&mut self, press: KeyPress) -> Reaction {
        self.only_modifiers = false;
        self.only_ctrl = false;
        let KeyPress { key, mods, .. } = press;
        let hotkey = match self.settings.hotkey {
            Hotkey::CtrlSpace => Some(keys::SPACE),
            Hotkey::AltZ => Some(keys::Z),
            Hotkey::CtrlShift => None,
        };
        if key.is_some() && key == hotkey && mods == self.settings.hotkey.modifiers() {
            return Reaction::Toggle;
        }
        let change = self.change.take();
        let taken_back = std::mem::take(&mut self.taken_back);
        if !mods.any() {
            match (key, change) {
                (Some(keys::DELETE), Some(change)) => return self.take_back(change),
                (Some(keys::SPACE), _) if taken_back => {
                    self.forget_word();
                    return Reaction::Pass;
                }
                _ => {}
            }
        }
        if key != Some(keys::SPACE) || !self.settings.backspace_takes_back {
            return self.type_key(press);
        }
        let word = std::mem::take(&mut self.word);
        let reaction = self.type_key(press);
        if let Reaction::Replace {
            backspaces, text, ..
        } = &reaction
        {
            let erased = *backspaces as usize;
            // A word reopened with Backspace is not known in full
            let known = erased <= word.shown.len();
            self.change = u8::try_from(text.len())
                .ok()
                .filter(|_| known)
                .map(|typed| Change {
                    word,
                    erased,
                    typed,
                });
        }
        reaction
    }

    /// Gives back the word as it was before the space, also to the engine: it can be typed on as
    /// if there had been no space
    fn take_back(&mut self, change: Change) -> Reaction {
        let known = |word: &str| String::from_iter(&change.word.shown).ends_with(word);
        if !self.engine.take_back().is_some_and(known) {
            self.engine.forget();
        }
        let shown = change.word.shown.clone();
        self.word = change.word;
        self.taken_back = true;
        Reaction::Replace {
            backspaces: change.typed,
            text: shown[shown.len() - change.erased..].to_vec(),
            resend_key: false,
        }
    }
    fn type_key(&mut self, press: KeyPress) -> Reaction {
        // For letters the engine's `caps` means "uppercase"; Caps Lock doesn't affect other keys
        let caps = if press.key.is_some_and(keys::is_letter) {
            press.caps_lock != press.mods.shift
        } else {
            press.mods.shift
        };
        let reaction = self.ask_engine(press, caps);
        self.word.follow(press, caps, &reaction);
        reaction
    }

    fn ask_engine(&mut self, press: KeyPress, caps: bool) -> Reaction {
        let KeyPress { key, mods, .. } = press;
        // Switched to English, the engine still expands shortcuts
        if !self.settings.vietnamese && !self.settings.shortcuts_in_english {
            return Reaction::Pass;
        }
        let Some(key) = key else {
            self.forget_word();
            return Reaction::Pass;
        };
        if mods.is_shortcut() || matches!(key, keys::LEFT | keys::RIGHT | keys::UP | keys::DOWN) {
            self.forget_word();
            return Reaction::Pass;
        }

        let pressed = match key {
            keys::DELETE => Key::Backspace,
            keys::ESC => Key::Esc,
            // Enter, and Tab, which usually moves to another field
            _ => keys::char_of(key, caps).map_or(Key::Enter, Key::Char),
        };
        let edit = self.engine.press(pressed);
        if key == keys::TAB {
            self.forget_word();
        }
        match edit {
            None => Reaction::Pass,
            Some(Edit {
                erase,
                text,
                then_key,
            }) => Reaction::Replace {
                backspaces: erase as u8,
                text,
                resend_key: then_key,
            },
        }
    }
}

fn options(settings: &Settings) -> Options {
    Options {
        vietnamese: settings.vietnamese,
        vni: settings.method == Method::Vni,
        w_types_u_horn: settings.w_types_u_horn,
        brackets_type_vowels: settings.brackets_type_vowels,
        restore_english: settings.restore_english,
        esc_restores_keys: settings.esc_restores_keys,
        modern_tone: settings.modern_tone,
        foreign_consonants: settings.foreign_consonants,
        check_spelling: settings.check_spelling,
        capitalize_sentences: settings.capitalize_sentences,
    }
}
