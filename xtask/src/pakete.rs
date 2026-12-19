//! Packages to install, made by Rune's own bundler from a release build. Nothing is published.

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use toml::{Table, Value};

use crate::{output, root};

/// What comes with the window.
const PROGRAMS: [&str; 2] = ["crucibled", "crucible"];

/// What this system's packages are.
struct Kind {
    formats: &'static str,
    icon: &'static str,
    category: &'static str,
}

const KIND: Kind = if cfg!(windows) {
    Kind { formats: "win-setup,win-zip", icon: "crucible.ico", category: "Development" }
} else if cfg!(target_os = "macos") {
    Kind { formats: "app-zip", icon: "crucible-512.png", category: "public.app-category.developer-tools" }
} else {
    Kind { formats: "deb,appimage,tar-gz", icon: "crucible-256.png", category: "Development" }
};

/// `formats` replaces the usual ones of this system.
pub fn run(formats: Option<&str>) -> Result<()> {
    let root = root();
    let target = root.join("target");
    let built = target.join("release");
    run_in(
        &root,
        "cargo",
        &[
            "build",
            "--release",
            "--locked",
            "-p",
            "crucible-desktop",
            "-p",
            "crucibled",
            "-p",
            "crucible-cli",
        ],
    )?;

    let manifest: Table = std::fs::read_to_string(root.join("Cargo.toml"))?.parse()?;
    let (url, rev) = rune(&manifest).context("Cargo.toml does not name Rune's commit")?;
    let tools = target.join("tools");
    let install = ["install", "--git", url, "--rev", rev, "--locked", "--root"];
    run_in(&root, "cargo", &[&install[..], &[path(&tools)?, "rune-cli"]].concat())?;

    let program = |name: &str| built.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
    let mut bundle = Command::new(tools.join("bin").join(format!("rune{}", std::env::consts::EXE_SUFFIX)));
    bundle.args(["bundle", "--package", "crucible-desktop", "--bin-path"]).arg(program("crucible-desktop"));
    bundle.args(["--format", formats.unwrap_or(KIND.formats), "--category", KIND.category]);
    bundle.arg("--icon").arg(root.join("design/final/icons").join(KIND.icon));
    for name in PROGRAMS {
        bundle.args(["--resource", path(&program(name))?]);
    }
    if formats.unwrap_or(KIND.formats).contains("appimage") {
        let versions: Table = std::fs::read_to_string(root.join("tools/versions.toml"))?.parse()?;
        bundle.arg("--appimagetool").arg(fetch(&versions, "appimagetool", &tools)?);
        bundle.arg("--appimage-runtime-file").arg(fetch(&versions, "appimage-runtime", &tools)?);
        // It is an AppImage itself, and not every system can mount one.
        bundle.env("APPIMAGE_EXTRACT_AND_RUN", "1");
    }
    for name in ["LICENSE", "THIRD_PARTY_NOTICES.md"] {
        bundle.args(["--resource", path(&root.join(name))?]);
    }
    let out = target.join("pakete");
    bundle.arg("--out-dir").arg(&out).current_dir(&root);
    finish("rune bundle", &mut bundle)?;
    println!("packages: {}", out.display());
    Ok(())
}

/// Downloads a tool for Linux, unless it is there, and checks that it is the one that was meant.
fn fetch(versions: &Table, name: &str, folder: &Path) -> Result<PathBuf> {
    let tools = versions.get("tool").and_then(Value::as_array).into_iter().flatten();
    let tool = tools.into_iter().find(|it| it.get("name").and_then(Value::as_str) == Some(name));
    let artifact = tool.and_then(|it| it.get("artifact")?.as_array()?.first());
    let field = |key: &str| artifact.and_then(|it| it.get(key)?.as_str());
    let (url, hash) =
        field("url").zip(field("sha256")).with_context(|| format!("tools/versions.toml lacks {name}"))?;
    let file = folder.join(format!("{name}-{}", &hash[..12]));
    if !file.is_file() {
        let part = file.with_extension("part");
        run_in(folder, "curl", &["-fsSL", "--retry", "3", "-o", path(&part)?, url])?;
        let found = output(folder, "sha256sum", &[path(&part)?])?;
        if found.split_whitespace().next() != Some(hash) {
            bail!("{url} is not what tools/versions.toml says");
        }
        run_in(folder, "chmod", &["+x", path(&part)?])?;
        std::fs::rename(&part, &file)?;
    }
    Ok(file)
}

/// Where Rune comes from, and at which commit.
fn rune(manifest: &Table) -> Option<(&str, &str)> {
    let rune = manifest.get("workspace")?.get("dependencies")?.get("rune")?;
    Some((rune.get("git").and_then(Value::as_str)?, rune.get("rev").and_then(Value::as_str)?))
}

fn path(path: &Path) -> Result<&str> {
    path.to_str().with_context(|| format!("{} is not readable text", path.display()))
}

fn run_in(dir: &Path, program: &str, args: &[&str]) -> Result<()> {
    finish(program, Command::new(program).args(args).current_dir(dir))
}

fn finish(name: &str, command: &mut Command) -> Result<()> {
    let status = command.status().with_context(|| format!("could not start {name}"))?;
    if !status.success() {
        bail!("{name} failed: {status}");
    }
    Ok(())
}
