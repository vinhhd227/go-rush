//! How the typing process and the windows for the settings and for updates, processes of the same
//! app, find and tell each other

use std::fs::{create_dir_all, File, TryLockError};
use std::io;
use std::path::PathBuf;
use std::process::Command;

use gorush_app::Settings;
use objc2::runtime::{AnyObject, Sel};
use objc2_foundation::{NSDistributedNotificationCenter, NSString};

pub const SETTINGS_ARGUMENT: &str = "--settings";
pub const UPDATE_ARGUMENT: &str = "--update";
/// Not asked for by the user
pub const CHECK_UPDATE_ARGUMENT: &str = "--check-update";
/// For the typing process of a version that has just been installed
pub const UPDATED_ARGUMENT: &str = "--updated";

/// To the typing process: the settings file has changed
pub const SETTINGS_CHANGED: &str = "GoRush.SettingsChanged";
/// To the typing process: Gõ Rush was opened again
pub const OPENED_AGAIN: &str = "GoRush.OpenedAgain";
/// To the typing process
pub const QUIT: &str = "GoRush.Quit";
/// To the settings window: come to the front
pub const SHOW_SETTINGS: &str = "GoRush.ShowSettings";
/// To the settings window: it is of a version that has been replaced
pub const CLOSE_SETTINGS: &str = "GoRush.CloseSettings";
/// To the window for updates: come to the front
pub const SHOW_UPDATE: &str = "GoRush.ShowUpdate";

#[derive(Clone, Copy)]
pub enum Role {
    Typing,
    Settings,
    Update,
}

fn lock_file(role: Role) -> io::Result<File> {
    let path = Settings::path().with_extension(match role {
        Role::Typing => "typing.lock",
        Role::Settings => "window.lock",
        Role::Update => "update.lock",
    });
    if let Some(folder) = path.parent() {
        create_dir_all(folder)?;
    }
    File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)
}

/// `Err` when another process has this role. Otherwise the role is ours for as long as the file is
/// kept; without a file to lock, better two of us than none.
pub fn claim(role: Role) -> Result<Option<File>, ()> {
    // `running` holds the lock too, for an instant
    for _ in 0..5 {
        let Ok(file) = lock_file(role) else {
            return Ok(None);
        };
        match file.try_lock() {
            Ok(()) => return Ok(Some(file)),
            Err(TryLockError::Error(_)) => return Ok(None),
            Err(TryLockError::WouldBlock) => {}
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    Err(())
}

pub fn running(role: Role) -> bool {
    lock_file(role)
        .is_ok_and(|file| matches!(file.try_lock_shared(), Err(TryLockError::WouldBlock)))
}

/// Everything but typing happens in another process of this exe
pub fn run_self(argument: Option<&str>) -> io::Result<()> {
    Command::new(std::env::current_exe()?)
        .args(argument)
        .spawn()
        .map(drop)
}

/// Those with other settings, in tests, are not meant
fn whom() -> PathBuf {
    Settings::path()
}

pub fn tell(message: &str) {
    let whom = NSString::from_str(&whom().to_string_lossy());
    // Or it would wait until the other one is in front, and that has no window
    // SAFETY: only strings are sent
    unsafe {
        NSDistributedNotificationCenter::defaultCenter()
            .postNotificationName_object_userInfo_deliverImmediately(
                &NSString::from_str(message),
                Some(&whom),
                None,
                true,
            );
    }
}

/// `action` takes the notification, and `observer` lives until the app quits
pub unsafe fn listen(observer: &AnyObject, action: Sel, message: &str) {
    let whom = NSString::from_str(&whom().to_string_lossy());
    // SAFETY: up to the caller
    unsafe {
        NSDistributedNotificationCenter::defaultCenter().addObserver_selector_name_object(
            observer,
            action,
            Some(&NSString::from_str(message)),
            Some(&whom),
        );
    }
}
