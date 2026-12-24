//! Gathers whose work is in the program, and gives the Windows one its icon, its version and what it says about itself.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow};
use rune_update::win_install::resources::{Resources, embed};

fn main() -> Result<()> {
    println!("cargo:rerun-if-changed=build.rs");
    licenses()?;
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
    embed(&resources.names("Crucible", "Crucible", "Crucible")).map_err(|it| anyhow!(it))
}

/// What the page about licenses shows. See `tools/licenses.toml`.
fn licenses() -> Result<()> {
    let own = |name: &str| std::env::var_os(name).map(PathBuf::from).with_context(|| format!("no {name}"));
    let folder = own("CARGO_MANIFEST_DIR")?;
    let root = folder.ancestors().nth(2).context("not in the repository")?;
    let target = std::env::var("TARGET")?;
    let gathered = crucible_licenses::gather(root, &own("CARGO")?, &target)?;
    for path in &gathered.read {
        println!("cargo:rerun-if-changed={}", path.display());
    }
    std::fs::write(own("OUT_DIR")?.join("licenses.json"), serde_json::to_vec(&gathered.notices)?)?;
    Ok(())
}
