//! A folder for one more login of Codex that shares everything else with another one: all in it but the login leads
//! to the shared folder.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::path::{Path, PathBuf, absolute};
use std::{fs, io};

use anyhow::{Context, Result, bail};

/// Made in the shared folder, so that Codex does not make them apart.
const SHARED: [&str; 11] = [
    "sessions",
    "archived_sessions",
    "sqlite",
    "shell_snapshots",
    "worktrees",
    "skills",
    "plugins",
    "cache",
    "logs",
    "mcp-oauth-locks",
    WRITERS,
];
const WRITERS: &str = "thread-writer-locks";
/// Codex may have made these before they were shared. They guard what is shared, so they have to be too.
const LOCKS: [&str; 3] = ["mcp-oauth-locks", WRITERS, ".sqlite-maintenance.lock"];
const LOGIN: &str = "auth.json";

/// The login, and the models it offers.
fn private(name: &str) -> bool {
    let models = || name.strip_prefix("models_cache.")?.strip_suffix(".json");
    [LOGIN, "auth.lock", "models_cache.json"].contains(&name)
        || models().is_some_and(|it| !it.is_empty() && !it.contains('.'))
}

/// What each folder has of its own.
fn local(name: &str) -> bool {
    ["log", "memories", "tmp", ".DS_Store"].contains(&name)
}

/// Makes `folder` one, or brings it up to date.
pub fn lay_out(shared: &Path, folder: &Path) -> Result<()> {
    let (shared, folder) = (absolute(shared)?, absolute(folder)?);
    fs::create_dir_all(&folder).with_context(|| format!("{} cannot be made", folder.display()))?;
    for it in SHARED {
        let it = shared.join(it);
        fs::create_dir_all(&it).with_context(|| format!("{} cannot be made", it.display()))?;
    }
    // Links into itself would never end.
    let (from, to) = (shared.canonicalize()?, folder.canonicalize()?);
    if from == to || from.starts_with(&to) || to.starts_with(from.join("sessions")) {
        bail!("the shadow home has to be another folder than CODEX_HOME");
    }
    for name in names(&folder)?.iter().filter(|it| private(it)) {
        let own = folder.join(name);
        if target(&own)?.is_none() {
            continue;
        }
        if name == LOGIN {
            bail!("{} has to be a file of its own, not a link", own.display());
        }
        unlink(&own)?;
    }
    let mut all: BTreeSet<String> = SHARED.map(str::to_owned).into();
    all.extend(names(&shared)?.into_iter().filter(|it| !private(it) && !local(it)));
    all.iter().try_for_each(|it| share(it, &shared.join(it), &folder.join(it)))
}

fn names(folder: &Path) -> Result<Vec<String>> {
    let read = fs::read_dir(folder).with_context(|| format!("{} cannot be read", folder.display()))?;
    let names = read.map(|it| Ok(it?.file_name()));
    let names: io::Result<Vec<_>> = names.collect();
    Ok(names?.iter().filter_map(|it| OsStr::to_str(it).map(str::to_owned)).collect())
}

/// Where a link leads, or `None` for anything else that is there.
fn target(path: &Path) -> io::Result<Option<PathBuf>> {
    match fs::symlink_metadata(path) {
        Ok(it) if it.is_symlink() => fs::read_link(path).map(Some),
        Ok(_) => Ok(None),
        Err(error) => Err(error),
    }
}

fn share(name: &str, from: &Path, to: &Path) -> Result<()> {
    match target(to) {
        Ok(Some(now)) if same(&now, from) => return Ok(()),
        Ok(Some(_)) => unlink(to)?,
        Ok(None) if !LOCKS.contains(&name) => {
            bail!("{} is there already and is no link to {}", to.display(), from.display());
        }
        Ok(None) => {
            // Codex removes the lock of a thread when it is done with it, so one that is left may still be held.
            let held = |it: &String| it.ends_with(".lock") && it != ".coordination.lock";
            if name == WRITERS && names(to)?.iter().any(held) {
                log::warn!("{} still has locks and is shared later", to.display());
                return Ok(());
            }
            if to.is_dir() { fs::remove_dir_all(to)? } else { fs::remove_file(to)? }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error).with_context(|| format!("{} cannot be read", to.display())),
    }
    link(from, to).with_context(|| format!("{} cannot be linked to {}", to.display(), from.display()))
}

fn same(one: &Path, other: &Path) -> bool {
    one == other || one.canonicalize().ok().zip(other.canonicalize().ok()).is_some_and(|it| it.0 == it.1)
}

/// Takes the link away, not what it leads to.
fn unlink(link: &Path) -> io::Result<()> {
    // Windows has links to folders that are folders themselves.
    fs::remove_file(link).or_else(|error| fs::remove_dir(link).map_err(|_| error))
}

#[cfg(unix)]
fn link(from: &Path, to: &Path) -> Result<()> {
    Ok(std::os::unix::fs::symlink(from, to)?)
}

/// Every user may make junctions, but links to files only in the developer mode of Windows.
#[cfg(windows)]
fn link(from: &Path, to: &Path) -> Result<()> {
    const NOT_ALLOWED: i32 = 1314;
    if !from.is_dir() {
        return std::os::windows::fs::symlink_file(from, to).map_err(|error| {
            let refused = error.raw_os_error() == Some(NOT_ALLOWED);
            let error = anyhow::Error::from(error);
            if refused {
                error.context("Windows only allows links to files in its developer mode")
            } else {
                error
            }
        });
    }
    // Through the environment, where no character of a path means anything to the shell.
    let mut command = std::process::Command::new("cmd");
    std::os::windows::process::CommandExt::raw_arg(
        &mut command,
        r#"/d /v:on /c mklink /J "!LINK!" "!TARGET!""#,
    );
    command.env("LINK", to).env("TARGET", from);
    crucible_agent::process::quiet(&mut command);
    let output = command.output()?;
    if !output.status.success() {
        bail!("{}", String::from_utf8_lossy(&output.stderr).trim());
    }
    Ok(())
}

/// Codex only takes its own plugins from below its folder, and the shared settings name the other one.
pub fn arguments(folder: &Path) -> [String; 2] {
    let source = folder.join(".tmp").join("bundled-marketplaces").join("openai-bundled");
    let source = toml::Value::String(source.to_string_lossy().into_owned());
    ["-c".to_owned(), format!("marketplaces.openai-bundled.source={source}")]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether this system lets the test make links to files.
    fn links(dir: &Path) -> bool {
        fs::write(dir.join("probe"), "").unwrap();
        let can = link(&dir.join("probe"), &dir.join("probe-link")).is_ok();
        fs::remove_file(dir.join("probe")).unwrap();
        can
    }

    #[test]
    fn everything_but_the_login_is_shared() {
        let dir = tempfile::tempdir().unwrap();
        let (shared, folder) = (dir.path().join("a b & c"), dir.path().join("own!"));
        fs::create_dir_all(shared.join("sessions")).unwrap();
        fs::create_dir_all(shared.join("prompts")).unwrap();
        fs::create_dir_all(shared.join("log")).unwrap();
        fs::write(shared.join("auth.json"), "one").unwrap();
        fs::write(shared.join("sessions/thread"), "said").unwrap();
        fs::create_dir_all(folder.join(WRITERS)).unwrap();
        fs::write(folder.join("auth.json"), "two").unwrap();
        for _ in 0..2 {
            lay_out(&shared, &folder).unwrap();
        }
        assert_eq!(fs::read_to_string(folder.join("sessions/thread")).unwrap(), "said");
        assert_eq!(fs::read_to_string(folder.join("auth.json")).unwrap(), "two");
        assert!(folder.join("prompts").is_dir() && !folder.join("log").exists());
        assert!(target(&folder.join(WRITERS)).unwrap().is_some());

        // Shared with another folder, the links follow. What they led to stays.
        let other = dir.path().join("other");
        lay_out(&other, &folder).unwrap();
        assert!(!folder.join("sessions/thread").exists());
        assert!(shared.join("sessions/thread").exists());

        if links(dir.path()) {
            fs::write(other.join("config.toml"), "").unwrap();
            lay_out(&other, &folder).unwrap();
            assert!(target(&folder.join("config.toml")).unwrap().is_some());
        }
    }

    #[test]
    fn nothing_of_the_user_is_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let (shared, folder) = (dir.path().join("shared"), dir.path().join("own"));
        assert!(lay_out(&shared, &shared).is_err());
        fs::create_dir_all(folder.join("sessions")).unwrap();
        fs::write(folder.join("sessions/thread"), "mine").unwrap();
        assert!(lay_out(&shared, &folder).is_err());
        assert_eq!(fs::read_to_string(folder.join("sessions/thread")).unwrap(), "mine");
    }

    #[test]
    fn a_lock_that_may_be_held_stays() {
        let dir = tempfile::tempdir().unwrap();
        let (shared, folder) = (dir.path().join("shared"), dir.path().join("own"));
        fs::create_dir_all(folder.join(WRITERS)).unwrap();
        fs::write(folder.join(WRITERS).join("thread.lock"), "").unwrap();
        lay_out(&shared, &folder).unwrap();
        assert!(target(&folder.join(WRITERS)).unwrap().is_none());
    }
}
