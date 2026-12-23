//! Gives the setup the icon of Crucible, its version and what it says about itself.

use std::path::Path;

use rune_update::win_install::resources::{Resources, embed};

fn main() -> Result<(), String> {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return Ok(());
    }
    let icon = Path::new("../../design/final/icons/crucible.ico");
    let manifest = Path::new("../desktop/windows.manifest");
    let resources = Resources::new(icon, manifest, "crucible-setup.exe", env!("CARGO_PKG_VERSION"));
    embed(&resources.names("Crucible", "Crucible Setup", "Crucible"))
}
