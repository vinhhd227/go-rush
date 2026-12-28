//! Puts a downloaded version in the place of the running one

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;
use std::{env, fs, io, thread};

use gorush_app::update::Update;
use objc2_foundation::NSBundle;

use super::net;
use crate::link::{self, Role};

const APP: &str = "GoRush.app";

/// The .app this runs from, `None` for the bare exe
fn running_app() -> Option<PathBuf> {
    let app = NSBundle::mainBundle().bundleURL().to_file_path()?;
    (app.extension()? == "app").then_some(app)
}

/// Not from the disk image, nor from where macOS runs a download that was never moved
pub fn possible() -> bool {
    running_app().is_some_and(|app| {
        let probe = beside(&app, "probe");
        let _ = fs::remove_dir(&probe);
        fs::create_dir(&probe).is_ok() && fs::remove_dir(&probe).is_ok()
    })
}

/// Hidden, and on the same drive
fn beside(app: &Path, what: &str) -> PathBuf {
    app.with_file_name(format!(".GoRush-{what}"))
}

/// Downloads and unpacks, without touching the installed version. Returns the new app.
pub fn download(update: &Update, progress: impl Fn(u32)) -> io::Result<PathBuf> {
    let zip = net::get(&update.url, progress)?;
    if net::sha256(&zip) != update.sha256 {
        return Err(io::Error::other("tệp tải về không đúng bản gốc"));
    }
    let folder = env::temp_dir().join(format!("GoRush-update-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir(&folder)?;
    let unpacked = unpack(&zip, &folder, &update.version.to_string());
    if unpacked.is_err() {
        let _ = fs::remove_dir_all(&folder);
    }
    unpacked
}

fn unpack(zip: &[u8], folder: &Path, version: &str) -> io::Result<PathBuf> {
    let (file, app) = (folder.join("GoRush.zip"), folder.join(APP));
    fs::write(&file, zip)?;
    run(Command::new("/usr/bin/ditto")
        .args(["-x", "-k"])
        .args([&file, folder]))
    .map_err(|_| io::Error::other("không giải nén được bản mới"))?;
    run(Command::new("/usr/bin/codesign")
        .args(["--verify", "--strict"])
        .arg(&app))
    .map_err(|_| io::Error::other("bản mới bị hỏng"))?;
    // Another version would be offered again and again
    let expected = NSBundle::mainBundle()
        .bundleIdentifier()
        .map(|id| id.to_string());
    if value(&app, "CFBundleIdentifier") != expected
        || value(&app, "CFBundleShortVersionString").as_deref() != Some(version)
    {
        return Err(io::Error::other("tệp tải về không phải bản đã báo"));
    }
    Ok(app)
}

fn value(app: &Path, key: &str) -> Option<String> {
    let output = Command::new("/usr/bin/plutil")
        .args(["-extract", key, "raw"])
        .arg(app.join("Contents/Info.plist"))
        .output()
        .ok()?;
    let value = String::from_utf8(output.stdout).ok()?;
    output.status.success().then(|| value.trim().to_owned())
}

fn run(command: &mut Command) -> io::Result<()> {
    let status = command
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!("{status}")))
    }
}

/// Replaces this app and starts the new one if the old one was typing
pub fn install(new: &Path) -> io::Result<()> {
    let app = running_app().ok_or_else(|| io::Error::other("Gõ Rush không chạy từ ứng dụng"))?;
    replace(&app, new)?;
    if let Some(folder) = new.parent() {
        let _ = fs::remove_dir_all(folder);
    }
    link::tell(link::CLOSE_SETTINGS);
    let typing = link::running(Role::Typing);
    if typing {
        link::tell(link::QUIT);
        if !stopped() {
            return Err(io::Error::other(
                "đã cài bản mới, nhưng bản cũ chưa thoát. Hãy thoát Gõ Rush trên thanh menu rồi mở lại",
            ));
        }
    }
    let _ = fs::remove_dir_all(beside(&app, "old"));
    if typing {
        start(&app)?;
    }
    Ok(())
}

/// The old version stays beside the new one, as it is still running
fn replace(app: &Path, new: &Path) -> io::Result<()> {
    let (staged, old) = (beside(app, "new"), beside(app, "old"));
    for left in [&staged, &old] {
        let _ = fs::remove_dir_all(left);
    }
    // First onto the same drive: from there on nothing is copied, so nothing can stop halfway
    let replaced = run(Command::new("/usr/bin/ditto").args([new, &staged]))
        .and_then(|()| fs::rename(app, &old))
        .and_then(|()| {
            fs::rename(&staged, app).inspect_err(|_| {
                let _ = fs::rename(&old, app);
            })
        });
    if replaced.is_err() {
        let _ = fs::remove_dir_all(&staged);
    }
    replaced.map_err(|error| io::Error::other(format!("không thay được bản cũ ({error})")))
}

/// The new version refuses to start as long as the old one is there
fn stopped() -> bool {
    (0..100).any(|_| {
        thread::sleep(Duration::from_millis(100));
        !link::running(Role::Typing)
    })
}

/// By the system, not as a child of this process: macOS would take the permission of the old version
/// for that of the new one. `-n` as this process counts as the app already being open.
fn start(app: &Path) -> io::Result<()> {
    let mut open = Command::new("/usr/bin/open");
    open.arg("-n");
    if let Ok(settings) = env::var("GORUSH_SETTINGS") {
        open.arg("--env").arg(format!("GORUSH_SETTINGS={settings}"));
    }
    run(open.arg(app).args(["--args", link::UPDATED_ARGUMENT]))
        .map_err(|_| io::Error::other("đã cài bản mới, nhưng chưa mở được. Hãy mở lại Gõ Rush"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaces_all_or_nothing() {
        let folder = env::temp_dir().join(format!("gorush-replace-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        let (app, new) = (folder.join(APP), folder.join("tải về").join(APP));
        for (app, text) in [(&app, "cũ"), (&new, "mới")] {
            fs::create_dir_all(app).unwrap();
            fs::write(app.join("tệp"), text).unwrap();
        }
        let text = || fs::read_to_string(app.join("tệp")).unwrap();
        assert!(replace(&app, &folder.join("không có")).is_err());
        assert_eq!(text(), "cũ");
        replace(&app, &new).unwrap();
        assert_eq!(text(), "mới");
        assert!(beside(&app, "old").exists());
        assert!(!beside(&app, "new").exists());
        fs::remove_dir_all(&folder).unwrap();
    }
}
