//! Gives the Windows program its icon, its version and what it says about itself.

use std::path::Path;

use rune_update::win_install::resources::{Resources, embed};

fn main() -> Result<(), String> {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return Ok(());
    }
    // The state of the window is large, and without optimisation it is copied through many calls. The main thread has
    // 1 MiB here otherwise, and 8 MiB on the other systems.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bins=/STACK:8388608");
    }
    let icon = Path::new("../../design/final/icons/crucible.ico");
    let resources = Resources::new(
        icon,
        Path::new("windows.manifest"),
        "crucible-desktop.exe",
        env!("CARGO_PKG_VERSION"),
    );
    embed(&resources.names("Crucible", "Crucible", "Crucible"))
}
