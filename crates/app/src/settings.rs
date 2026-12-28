//! What the user can change, kept in one TOML file that the typing process and the settings window
//! both read and write

use std::collections::BTreeMap;
use std::env::var_os;
use std::fmt;
use std::path::{Path, PathBuf};
use std::{fs, io};

use serde::{Deserialize, Serialize};

use crate::Modifiers;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Method {
    #[default]
    Telex,
    Vni,
}

impl Method {
    pub const ALL: [Self; 2] = [Self::Telex, Self::Vni];

    pub fn name(self) -> &'static str {
        match self {
            Method::Telex => "Telex",
            Method::Vni => "VNI",
        }
    }
}

/// Switches between Vietnamese and English
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Hotkey {
    #[default]
    CtrlSpace,
    CtrlShift,
    AltZ,
}

impl Hotkey {
    pub const ALL: [Self; 3] = [Self::CtrlSpace, Self::CtrlShift, Self::AltZ];

    pub fn name(self) -> &'static str {
        match self {
            Hotkey::CtrlSpace => "Ctrl+Space",
            Hotkey::CtrlShift => "Ctrl+Shift",
            Hotkey::AltZ => "Alt+Z",
        }
    }

    pub(crate) fn modifiers(self) -> Modifiers {
        Modifiers {
            ctrl: self != Hotkey::AltZ,
            alt: self == Hotkey::AltZ,
            shift: self == Hotkey::CtrlShift,
            logo: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shortcut {
    pub trigger: String,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShortcutError {
    NoTrigger,
    SpaceInTrigger,
    LongTrigger,
    NoText,
    LongText,
}

impl fmt::Display for ShortcutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoTrigger => write!(f, "Nhập chữ tắt"),
            Self::SpaceInTrigger => write!(f, "Viết liền, không có dấu cách"),
            Self::LongTrigger => write!(f, "Tối đa {} ký tự", Shortcut::MAX_TRIGGER),
            Self::NoText => write!(f, "Nhập nội dung thay thế"),
            Self::LongText => write!(f, "Tối đa {} ký tự", Shortcut::MAX_TEXT),
        }
    }
}

impl Shortcut {
    pub const MAX_TRIGGER: usize = 32;
    /// The engine returns at most 255 characters, the space that ended the word included
    pub const MAX_TEXT: usize = 254;

    pub fn new(trigger: &str, text: &str) -> Result<Self, ShortcutError> {
        let (trigger, text) = (trigger.trim(), text.trim());
        if trigger.is_empty() {
            Err(ShortcutError::NoTrigger)
        } else if trigger.contains(char::is_whitespace) {
            Err(ShortcutError::SpaceInTrigger)
        } else if trigger.chars().count() > Self::MAX_TRIGGER {
            Err(ShortcutError::LongTrigger)
        } else if text.is_empty() {
            Err(ShortcutError::NoText)
        } else if text.chars().count() > Self::MAX_TEXT {
            Err(ShortcutError::LongText)
        } else {
            Ok(Self {
                // The engine ignores case when matching
                trigger: trigger.to_lowercase(),
                text: text.to_owned(),
            })
        }
    }
}

/// Shortcuts as UniKey keeps them, `trigger:text` on each line. Other input methods read this too.
pub mod unikey {
    use super::Shortcut;

    const HEADER: &str = "DO NOT DELETE THIS LINE*** version=1 ***";

    /// Also the number of lines that make no valid shortcut
    pub fn parse(file: &str) -> (Vec<Shortcut>, usize) {
        let mut skipped = 0;
        let shortcuts = file
            .trim_start_matches('\u{feff}')
            .lines()
            .filter(|line| !line.trim().is_empty())
            .filter(|line| !line.starts_with(';') && !line.contains("DO NOT DELETE THIS LINE"))
            .filter_map(|line| {
                let shortcut = line
                    .split_once(':')
                    .and_then(|(trigger, text)| Shortcut::new(trigger, text).ok());
                skipped += shortcut.is_none() as usize;
                shortcut
            })
            .collect();
        (shortcuts, skipped)
    }

    pub fn format(shortcuts: &[Shortcut]) -> String {
        let mut file = format!("\u{feff};{HEADER};\r\n");
        for Shortcut { trigger, text } in shortcuts {
            file.push_str(&format!("{trigger}:{text}\r\n"));
        }
        file
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub vietnamese: bool,
    pub method: Method,
    pub hotkey: Hotkey,
    /// Telex: "w" types "ư"
    pub w_types_u_horn: bool,
    /// Telex: "[" types "ơ" and "]" types "ư"
    pub brackets_type_vowels: bool,
    pub restore_english: bool,
    /// Backspace right after a space that changed the word takes the change back
    pub backspace_takes_back: bool,
    /// Esc gives back the keys typed: "việt" becomes "vieetj"
    pub esc_restores_keys: bool,
    /// "hoà" rather than "hòa"
    pub modern_tone: bool,
    /// z, w, j, f as first consonants
    pub foreign_consonants: bool,
    pub capitalize_sentences: bool,
    /// Only mark words that can be Vietnamese
    pub check_spelling: bool,
    /// Beep when switching between Vietnamese and English
    pub sound: bool,
    pub expand_shortcuts: bool,
    pub shortcuts_in_english: bool,
    /// Go back to what was last chosen in each app
    pub remember_apps: bool,
    /// Also handle keys sent by other programs: remote control, on-screen keyboards. Not by
    /// default, since password managers send keys too.
    pub accept_sent_keys: bool,
    /// Look for a new version every day. Installing it is still up to the user.
    pub check_updates: bool,
    pub shortcuts: Vec<Shortcut>,
    /// Whether to type Vietnamese, by the name of the app
    pub apps: BTreeMap<String, bool>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            vietnamese: true,
            method: Method::default(),
            hotkey: Hotkey::default(),
            w_types_u_horn: true,
            brackets_type_vowels: false,
            restore_english: true,
            backspace_takes_back: true,
            esc_restores_keys: false,
            modern_tone: true,
            foreign_consonants: false,
            capitalize_sentences: false,
            check_spelling: true,
            sound: false,
            expand_shortcuts: true,
            shortcuts_in_english: false,
            remember_apps: true,
            accept_sent_keys: false,
            check_updates: true,
            shortcuts: Vec::new(),
            apps: BTreeMap::new(),
        }
    }
}

impl Settings {
    /// The user's choice, made while typing in `app`
    pub fn choose(&mut self, vietnamese: bool, app: Option<&str>) {
        self.vietnamese = vietnamese;
        if let Some(app) = app.filter(|_| self.remember_apps) {
            self.apps.insert(app.to_owned(), vietnamese);
        }
    }

    /// What to type when the user goes to `app`: apps without a choice of their own change nothing
    pub fn vietnamese_in(&self, app: &str) -> bool {
        let remembered = self.apps.get(app).filter(|_| self.remember_apps);
        *remembered.unwrap_or(&self.vietnamese)
    }

    /// The options as they were at first, with the user's own data and current choice kept
    pub fn reset(&mut self) {
        *self = Self {
            vietnamese: self.vietnamese,
            shortcuts: std::mem::take(&mut self.shortcuts),
            apps: std::mem::take(&mut self.apps),
            ..Self::default()
        };
    }

    /// Adds these, replacing those with the same trigger
    pub fn add_shortcuts(&mut self, new: impl IntoIterator<Item = Shortcut>) {
        for shortcut in new {
            match self
                .shortcuts
                .iter_mut()
                .find(|old| old.trigger == shortcut.trigger)
            {
                Some(old) => *old = shortcut,
                None => self.shortcuts.push(shortcut),
            }
        }
        self.shortcuts.sort_by(|a, b| a.trigger.cmp(&b.trigger));
    }

    /// Where the settings are, unless `GORUSH_SETTINGS` names another file (for tests)
    pub fn path() -> PathBuf {
        if let Some(path) = var_os("GORUSH_SETTINGS") {
            return path.into();
        }
        let home = || PathBuf::from(var_os("HOME").unwrap_or_default());
        let folder = if cfg!(windows) {
            PathBuf::from(var_os("APPDATA").unwrap_or_default()).join("GoRush")
        } else if cfg!(target_os = "macos") {
            home().join("Library/Application Support/GoRush")
        } else {
            var_os("XDG_CONFIG_HOME")
                .map_or_else(|| home().join(".config"), PathBuf::from)
                .join("gorush")
        };
        folder.join("settings.toml")
    }

    /// `None` when there is no file yet, or none that makes sense
    pub fn load(path: &Path) -> Option<Self> {
        toml::from_str(&fs::read_to_string(path).ok()?).ok()
    }

    /// Changes what is in the file now, since the other process may have written it too. The new
    /// settings are valid even when they could not be saved.
    pub fn update(path: &Path, change: impl FnOnce(&mut Self)) -> (Self, io::Result<()>) {
        let current = Self::load(path);
        let saved = if current.is_none() && path.exists() {
            // Somebody edited it by hand: don't lose their work over a typo
            fs::copy(path, path.with_extension("bak")).map(drop)
        } else {
            Ok(())
        };
        let mut settings = current.unwrap_or_default();
        change(&mut settings);
        let saved = saved.and_then(|()| settings.write(path));
        (settings, saved)
    }

    fn write(&self, path: &Path) -> io::Result<()> {
        let text = toml::to_string(self).map_err(io::Error::other)?;
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        // Renamed into place, so that nobody ever reads half a file
        let new = path.with_extension(format!("{}.tmp", std::process::id()));
        fs::write(&new, text)?;
        fs::rename(&new, path)
    }
}
