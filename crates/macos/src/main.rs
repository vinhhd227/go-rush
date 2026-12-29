//! Gõ Rush on macOS: an icon in the menu bar, and an event tap that types

#[cfg(all(target_os = "macos", feature = "check"))]
mod check;
#[cfg(target_os = "macos")]
mod focus;
#[cfg(target_os = "macos")]
mod inject;
#[cfg(target_os = "macos")]
mod input_source;
#[cfg(target_os = "macos")]
mod keymap;
#[cfg(target_os = "macos")]
mod link;
#[cfg(target_os = "macos")]
mod other_ime;
#[cfg(target_os = "macos")]
mod permission;
#[cfg(target_os = "macos")]
mod settings;
#[cfg(target_os = "macos")]
mod tap;
#[cfg(target_os = "macos")]
mod typing;
#[cfg(target_os = "macos")]
mod update;

#[cfg(target_os = "macos")]
fn main() {
    match std::env::args().nth(1).as_deref() {
        Some(link::SETTINGS_ARGUMENT) => settings::open(),
        Some(link::UPDATE_ARGUMENT) => update::open(false),
        Some(link::CHECK_UPDATE_ARGUMENT) => update::open(true),
        #[cfg(feature = "check")]
        Some("--check-typing") => check::run(),
        #[cfg(feature = "check")]
        Some("--check-spotlight") => check::spotlight(),
        argument => typing::run(argument == Some(link::UPDATED_ARGUMENT)),
    }
}

/// So that `cargo test` can build the whole workspace on the other systems
#[cfg(not(target_os = "macos"))]
fn main() {}
