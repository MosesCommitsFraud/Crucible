//! The setup of Crucible for Windows. Other systems have no use for it, so nothing of it is built there.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(windows)]
extern crate rune_small as rune;

#[cfg(windows)]
mod setup;

fn main() {
    #[cfg(windows)]
    setup::run();
}
