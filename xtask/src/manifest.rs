//! The signed `latest.json` that tells installed programs which version is the newest. It is only written, never
//! published.

use std::path::Path;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use toml::Table;

use crate::pakete::{finish, path, run_in, rune};
use crate::root;

/// The secret half of a key in `apps/desktop/update-keys.txt`, as `rune-update-sign keygen` writes it.
pub(crate) const SEED: &str = "CRUCIBLE_UPDATE_SEED";

pub fn run(track: &str) -> Result<()> {
    if !["stable", "preview"].contains(&track) {
        bail!("there is no track `{track}`: stable or preview");
    }
    if std::env::var_os(SEED).is_none() {
        bail!("{SEED} holds the secret key, and it is not set");
    }
    let root = root();
    let manifest: Table = std::fs::read_to_string(root.join("Cargo.toml"))?.parse()?;
    let package = manifest.get("workspace").and_then(|it| it.get("package"));
    let field = |name: &str| {
        let found = package.and_then(|it| it.get(name)?.as_str());
        found.with_context(|| format!("Cargo.toml does not name the {name}"))
    };
    let (version, home) = (field("version")?, field("repository")?);
    let folder = crate::target().join("pakete");
    let mut targets = Vec::new();
    let files = std::fs::read_dir(&folder).context("build the packages first: cargo xtask pakete")?;
    for file in files {
        let file = file?.path();
        let name = file.file_name().and_then(|it| it.to_str()).unwrap_or_default();
        if let Some(target) = target(name) {
            let file = path(&file)?;
            targets.push(format!("{target}={file}@{home}/releases/download/v{version}/{name}"));
        }
    }
    if targets.is_empty() {
        bail!("{} holds nothing that updates itself", folder.display());
    }
    targets.sort();

    let (url, rev) = rune(&manifest).context("Cargo.toml does not name Rune's commit")?;
    let tools = crate::target().join("tools");
    let install = ["install", "--git", url, "--rev", rev, "--locked", "--root", path(&tools)?];
    let what = ["rune-update", "--features", "manifest-sign", "--bin", "rune-update-sign"];
    run_in(&root, "cargo", &[&install[..], &what].concat())?;
    let tool = tools.join("bin").join(format!("rune-update-sign{}", std::env::consts::EXE_SUFFIX));
    // Programs refuse what has a lower number than the last one they saw.
    let sequence = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs().to_string();
    let out = folder.join("latest.json");
    let mut args = vec!["manifest", "--app", "crucible", "--artifact", "desktop", "--channel", track];
    args.extend(["--version", version, "--sequence", &sequence, "--key-env", SEED, "--out", path(&out)?]);
    args.extend(targets.iter().flat_map(|it| ["--target", it.as_str()]));
    finish(path(&tool)?, Command::new(&tool).args(&args).current_dir(&root))?;
    println!("manifest: {}", path(Path::new(&out))?);
    Ok(())
}

/// What the manifest calls the system a package is for. Only one package of each system can be in it: the one that
/// replaces itself, and on macOS the one the page of the release offers.
fn target(name: &str) -> Option<&'static str> {
    let arm = ["aarch64", "arm64"].iter().any(|it| name.contains(it));
    let of = |other, for_arm| Some(if arm { for_arm } else { other });
    if name.ends_with("-setup.exe") {
        of("windows-x86_64", "windows-aarch64")
    } else if name.ends_with(".AppImage") {
        of("linux-x86_64", "linux-aarch64")
    } else if name.ends_with(".app.zip") {
        of("darwin-x86_64", "darwin-aarch64")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_system_has_the_package_that_replaces_itself() {
        assert_eq!(target("Crucible-0.1.0-windows-x86_64-setup.exe"), Some("windows-x86_64"));
        assert_eq!(target("Crucible-0.1.0-linux-x86_64.AppImage"), Some("linux-x86_64"));
        assert_eq!(target("Crucible-0.1.0-macos-aarch64.app.zip"), Some("darwin-aarch64"));
        for other in ["crucible_0.1.0_amd64.deb", "Crucible-0.1.0.zip", "SHA256SUMS", "latest.json"] {
            assert_eq!(target(other), None, "{other}");
        }
    }
}
