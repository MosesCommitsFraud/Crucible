//! Brings an agent of the registry here, each version into a folder of its own. Half a download never looks like one.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use crucible_agent::process;
use crucible_browser::fetch::{hash, unpack};
use serde_json::Value;
use tokio::process::Command;

use super::{Entry, How, inside, named};

/// Larger ones than any known agent are refused.
const LARGEST: &str = "1073741824";
const PATIENCE: Duration = Duration::from_secs(600);

/// The program, fetched if it is not here yet.
pub async fn install(entry: &Entry, folder: &Path, tools: fn(&str) -> Option<PathBuf>) -> Result<PathBuf> {
    let place = match &entry.how {
        How::Binary { target, .. } => target,
        How::Npx { .. } => "npm",
        How::Uvx { .. } => "python",
    };
    let above = folder.join(&entry.listed.id).join(&entry.listed.version);
    let place = above.join(place);
    if let Ok(program) = program(entry, &place) {
        return Ok(program);
    }
    std::fs::create_dir_all(&above)?;
    let part = tempfile::tempdir_in(&above)?;
    let new = part.path().join("new");
    std::fs::create_dir_all(&new)?;
    match &entry.how {
        How::Binary { archive, program, sha256, .. } => {
            let file = part.path().join("archive");
            download(archive, &file).await?;
            let checked = file.clone();
            let found = tokio::task::spawn_blocking(move || hash(&checked)).await??;
            if sha256.as_ref().is_some_and(|it| *it != found) {
                bail!("the download is not the one expected: its SHA-256 is {found}");
            }
            match kind(archive) {
                Some(kind) => {
                    let archive = file.with_extension(kind);
                    std::fs::rename(&file, &archive)?;
                    unpack(&archive, &new).await?;
                }
                None => {
                    let program = new.join(program);
                    std::fs::create_dir_all(program.parent().unwrap_or(&new))?;
                    std::fs::rename(&file, &program)?;
                }
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let program = whole(&new, &new.join(program))?;
                std::fs::set_permissions(program, std::fs::Permissions::from_mode(0o755))?;
            }
        }
        How::Npx { package } => {
            let npm = tools("npm").context("npm is not installed")?;
            let mut command = Command::new(npm);
            command
                .args(["install", "--global", "--no-audit", "--no-fund", "--prefix"])
                .arg(&new)
                .arg(package);
            run(command).await?;
        }
        How::Uvx { package } => {
            let uv = tools("uv").context("uv is not installed")?;
            let mut command = Command::new(uv);
            command.args(["tool", "install", "--force", package]);
            // Its programs name the folder they were made in, so this one is made in place.
            let _ = std::fs::remove_dir_all(&place);
            command.env("UV_TOOL_DIR", place.join("tools")).env("UV_TOOL_BIN_DIR", place.join("bin"));
            if let Err(error) = run(command).await {
                let _ = std::fs::remove_dir_all(&place);
                return Err(error);
            }
            return program(entry, &place);
        }
    }
    program(entry, &new)?;
    if place.exists() {
        std::fs::remove_dir_all(&place)?;
    }
    std::fs::rename(&new, &place)?;
    program(entry, &place)
}

/// Where the program is below `place`.
fn program(entry: &Entry, place: &Path) -> Result<PathBuf> {
    let path = match &entry.how {
        How::Binary { program, .. } => place.join(program),
        How::Npx { package } => {
            let (name, _) = named(package).context("a package needs a version")?;
            let shared = if cfg!(windows) { place.to_owned() } else { place.join("lib") };
            let about = std::fs::read(shared.join("node_modules").join(name).join("package.json"))?;
            let bin =
                command(&serde_json::from_slice(&about)?, name).context("the package has no program")?;
            if cfg!(windows) { place.join(format!("{bin}.cmd")) } else { place.join("bin").join(bin) }
        }
        How::Uvx { package } => {
            let (name, _) = named(package).context("a package needs a version")?;
            place.join("bin").join(format!("{name}{}", std::env::consts::EXE_SUFFIX))
        }
    };
    whole(place, &path)?;
    Ok(path)
}

/// The program a package is started by: the one named like it, or the only one.
fn command(about: &Value, package: &str) -> Option<String> {
    let short = package.rsplit('/').next()?;
    let name = match &about["bin"] {
        Value::String(_) => short,
        Value::Object(all) if all.contains_key(short) => short,
        Value::Object(all) if all.len() == 1 => all.keys().next()?,
        _ => return None,
    };
    inside(name).filter(|it| it.components().count() == 1)?.into_os_string().into_string().ok()
}

/// The file itself, wherever links lead. It has to be below `place`.
fn whole(place: &Path, file: &Path) -> Result<PathBuf> {
    let found = file.canonicalize().with_context(|| format!("there is no {}", file.display()))?;
    if !found.is_file() || !found.starts_with(place.canonicalize()?) {
        bail!("{} is outside of what was fetched", file.display());
    }
    Ok(found)
}

/// What the archive at an address is, or `None` for the program itself.
fn kind(url: &str) -> Option<&'static str> {
    let path = url.split(['?', '#']).next().unwrap_or(url).to_lowercase();
    let ends =
        [(".tar.gz", "tgz"), (".tgz", "tgz"), (".tar.bz2", "tbz2"), (".tbz2", "tbz2"), (".zip", "zip")];
    ends.iter().find(|it| path.ends_with(it.0)).map(|it| it.1)
}

async fn download(url: &str, to: &Path) -> Result<()> {
    let ways = if cfg!(test) { "=http,https" } else { "=https" };
    let mut command = Command::new("curl");
    command.args(["--fail", "--location", "--silent", "--show-error", "--retry", "2"]);
    command.args(["--proto", ways, "--proto-redir", ways, "--max-filesize", LARGEST, "--output"]);
    command.arg(to).arg("--").arg(url);
    run(command).await.context("the download failed")
}

async fn run(command: Command) -> Result<()> {
    let mut command = command.into_std();
    process::quiet(&mut command);
    let mut command = Command::from(command);
    command.stdin(Stdio::null()).current_dir(std::env::temp_dir()).kill_on_drop(true);
    let name = command.as_std().get_program().to_string_lossy().into_owned();
    let done = tokio::time::timeout(PATIENCE, command.output()).await;
    let done = done.with_context(|| format!("{name} took too long"))?;
    let done = done.with_context(|| format!("{name} does not start"))?;
    if !done.status.success() {
        let said = String::from_utf8_lossy(&done.stderr);
        // What went wrong is said at the end.
        let said: Vec<&str> = said.lines().filter(|it| !it.trim().is_empty()).collect();
        bail!("{}", said[said.len().saturating_sub(3)..].join("\n"));
    }
    Ok(())
}
