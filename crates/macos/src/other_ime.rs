//! Other Vietnamese input methods that follow the keyboard too

use objc2_app_kit::NSWorkspace;

fn name_of(app: &str) -> Option<&'static str> {
    match app.to_ascii_lowercase().as_str() {
        "gonhanh" => Some("Gõ Nhanh"),
        "unikey" => Some("UniKey"),
        "evkey" => Some("EVKey"),
        "openkey" => Some("OpenKey"),
        "gotiengviet" => Some("GoTiengViet"),
        "xkey" => Some("XKey"),
        "phtv" => Some("PHTV"),
        _ => None,
    }
}

pub fn running() -> Vec<&'static str> {
    let mut found = Vec::new();
    for app in NSWorkspace::sharedWorkspace().runningApplications() {
        let exe = app.executableURL().and_then(|url| url.to_file_path());
        let name = exe.and_then(|exe| name_of(&exe.file_name()?.to_string_lossy()));
        if let Some(name) = name.filter(|name| !found.contains(name)) {
            found.push(name);
        }
    }
    found
}
