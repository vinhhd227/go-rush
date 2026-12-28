use std::fs;
use std::path::PathBuf;

use gorush_app::{unikey, Hotkey, Method, Settings, Shortcut, ShortcutError};

/// A settings file in a folder of its own, removed afterwards
struct File(PathBuf);

impl File {
    fn new(test: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("gorush-{test}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        Self(folder.join("settings.toml"))
    }
}

impl Drop for File {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(self.0.parent().unwrap());
    }
}

#[test]
fn starts_with_the_defaults_and_keeps_changes() {
    let file = File::new("keeps");
    assert_eq!(Settings::load(&file.0), None);

    let (changed, saved) = Settings::update(&file.0, |settings| {
        settings.vietnamese = false;
        settings.method = Method::Vni;
        settings.hotkey = Hotkey::CtrlShift;
        settings
            .shortcuts
            .push(Shortcut::new("vn", "Việt \"Nam\"").unwrap());
    });
    saved.unwrap();
    assert_eq!(Settings::load(&file.0).as_ref(), Some(&changed));
    assert_eq!(changed.method, Method::Vni);

    let (_, saved) = Settings::update(&file.0, |settings| settings.vietnamese = true);
    saved.unwrap();
    let settings = Settings::load(&file.0).unwrap();
    assert!(settings.vietnamese);
    assert_eq!(settings.shortcuts, changed.shortcuts);
}

#[test]
fn a_file_from_another_version_still_loads() {
    let file = File::new("version");
    fs::create_dir_all(file.0.parent().unwrap()).unwrap();
    fs::write(&file.0, "method = \"vni\"\nfrom_the_future = 3\n").unwrap();
    let expected = Settings {
        method: Method::Vni,
        ..Settings::default()
    };
    assert_eq!(Settings::load(&file.0), Some(expected));
}

#[test]
fn a_broken_file_is_kept_aside() {
    let file = File::new("broken");
    fs::create_dir_all(file.0.parent().unwrap()).unwrap();
    fs::write(&file.0, "method = vni").unwrap();
    assert_eq!(Settings::load(&file.0), None);

    Settings::update(&file.0, |_| {}).1.unwrap();
    let backup = fs::read_to_string(file.0.with_extension("bak")).unwrap();
    assert_eq!(backup, "method = vni");
}

#[test]
fn shortcuts_are_checked() {
    let new = |trigger: &str, text: &str| Shortcut::new(trigger, text).map(|s| s.trigger);
    assert_eq!(new(" KO ", "không"), Ok("ko".to_owned()));
    assert_eq!(new(" ", "không"), Err(ShortcutError::NoTrigger));
    assert_eq!(new("k o", "không"), Err(ShortcutError::SpaceInTrigger));
    assert_eq!(new(&"k".repeat(33), "x"), Err(ShortcutError::LongTrigger));
    assert_eq!(new("ko", ""), Err(ShortcutError::NoText));
    assert_eq!(new("ko", &"đ".repeat(255)), Err(ShortcutError::LongText));
}

#[test]
fn each_app_remembers_its_own_choice() {
    let mut settings = Settings::default();
    settings.choose(false, Some("Code.exe"));
    settings.vietnamese = settings.vietnamese_in("Zalo.exe");
    assert!(!settings.vietnamese, "a new app changes nothing");
    settings.choose(true, Some("Zalo.exe"));
    assert!(!settings.vietnamese_in("Code.exe"));
    assert!(settings.vietnamese_in("Zalo.exe"));

    // Not typing in any app: the settings window
    settings.choose(false, None);
    assert_eq!(settings.apps.len(), 2);

    settings.remember_apps = false;
    assert!(!settings.vietnamese_in("Zalo.exe"));
    settings.choose(true, Some("Word.exe"));
    assert_eq!(settings.apps.len(), 2);
}

#[test]
fn reset_keeps_what_the_user_made() {
    let mut settings = Settings {
        method: Method::Vni,
        modern_tone: false,
        vietnamese: false,
        shortcuts: vec![Shortcut::new("ko", "không").unwrap()],
        ..Settings::default()
    };
    settings.choose(false, Some("Code.exe"));
    settings.reset();
    assert_eq!(settings.method, Method::Telex);
    assert!(settings.modern_tone);
    assert!(!settings.vietnamese);
    assert_eq!((settings.shortcuts.len(), settings.apps.len()), (1, 1));
}

#[test]
fn unikey_shortcut_files() {
    let file = "\u{feff};DO NOT DELETE THIS LINE*** version=1 ***;\r\n\
                KO:không\r\ngio:lúc 8:30\r\n\r\nkhông có gì\r\nx:\r\n";
    let (shortcuts, skipped) = unikey::parse(file);
    let pairs: Vec<_> = shortcuts
        .iter()
        .map(|s| (s.trigger.as_str(), s.text.as_str()))
        .collect();
    assert_eq!(pairs, [("ko", "không"), ("gio", "lúc 8:30")]);
    assert_eq!(skipped, 2);
    assert_eq!(unikey::parse(&unikey::format(&shortcuts)), (shortcuts, 0));
}

#[test]
fn new_shortcuts_replace_old_ones() {
    let new = |trigger, text| Shortcut::new(trigger, text).unwrap();
    let mut settings = Settings::default();
    settings.add_shortcuts([new("ko", "không"), new("dc", "được")]);
    settings.add_shortcuts([new("ko", "khó")]);
    assert_eq!(settings.shortcuts, [new("dc", "được"), new("ko", "khó")]);
}
