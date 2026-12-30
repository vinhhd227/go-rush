//! The engine that IBus starts to type Vietnamese

#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

mod compose;
#[cfg(target_os = "linux")]
mod ibus;
mod keymap;

#[cfg(target_os = "linux")]
fn main() {
    if let Err(error) = ibus::run() {
        eprintln!("Gõ Rush: {error}");
        std::process::exit(1);
    }
}

#[cfg(not(target_os = "linux"))]
fn main() {}
