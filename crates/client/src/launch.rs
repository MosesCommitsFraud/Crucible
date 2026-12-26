//! Starting the daemon that belongs to this program.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result};

use crucible_proto::Time;

use crate::Profile;
use crate::profile::fingerprint;

/// Tells a daemon that runs from a copy in which folder all programs of its Crucible are.
pub const ORIGIN: &str = "CRUCIBLE_ORIGIN";

/// Starts the daemon that came with this program, on its own: it outlives the program that started it. A second
/// one for the same profile ends by itself.
pub fn launch(profile: &Profile) -> Result<()> {
    start(profile, None)
}

/// With `path` for finding the agents, if it is not the one of this program.
pub(crate) fn start(profile: &Profile, path: Option<&OsStr>) -> Result<()> {
    let mut program = program()?;
    let origin = program.parent().map(Path::to_path_buf);
    let mounted = std::env::var_os("APPDIR").and_then(|it| PathBuf::from(it).canonicalize().ok());
    if mounted.is_some_and(|it| program.starts_with(it)) || is_set_up(&program) {
        program = kept(&profile.programs(), &program)?;
    }
    let (variable, data) = profile.variable();
    let mut command = Command::new(&program);
    // What the agents start is not part of the AppImage.
    for name in ["APPDIR", "APPIMAGE", "ARGV0", "OWD"] {
        command.env_remove(name);
    }
    if let Some(path) = path {
        command.env("PATH", path);
    }
    if let Some(origin) = origin {
        command.env(ORIGIN, origin);
    }
    command.env(variable, data).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    detach(&mut command);
    let mut child = command.spawn().with_context(|| format!("could not start {}", program.display()))?;
    // Collect the exit status if it ends while we still run.
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// From when the daemon is that [`launch`] would start.
pub fn ours() -> Option<Time> {
    built(&program().ok()?)
}

/// From when the file of a program is.
pub fn built(program: &Path) -> Option<Time> {
    let changed = std::fs::metadata(program).ok()?.modified().ok()?;
    Time::try_from(changed.duration_since(std::time::UNIX_EPOCH).ok()?.as_millis()).ok()
}

pub(crate) fn program() -> Result<PathBuf> {
    shipped(&format!("crucibled{}", std::env::consts::EXE_SUFFIX))
}

/// Where a file is that came with this program.
pub(crate) fn shipped(name: &str) -> Result<PathBuf> {
    // A package may have put a link to this program elsewhere.
    let own = std::env::current_exe()?;
    Ok(beside(&own.canonicalize().unwrap_or(own), name))
}

/// Where packages have it: next to this program, or with what else belongs to the app.
fn beside(own: &Path, name: &str) -> PathBuf {
    let near = own.with_file_name(name);
    let around = own.parent().and_then(Path::parent);
    let shared =
        ["share/crucible-desktop", "Resources"].map(|it| around.map(|around| around.join(it).join(name)));
    std::iter::once(near.clone()).chain(shared.into_iter().flatten()).find(|it| it.is_file()).unwrap_or(near)
}

/// The setup of Windows leaves a note beside the programs. It ends whatever runs there when it brings a new version,
/// and the daemon may be at work then.
fn is_set_up(program: &Path) -> bool {
    cfg!(windows) && program.with_file_name("install.json").is_file()
}

/// An AppImage is only there as long as its window, and the daemon outlives that. So it runs from a copy in a folder
/// for each version, together with the program that serves Crucible's own tools, which the daemon looks for beside
/// itself.
fn kept(folder: &Path, program: &Path) -> Result<PathBuf> {
    let what = || format!("could not copy {} to {}", program.display(), folder.display());
    let tools = program.with_file_name(format!("crucible{}", std::env::consts::EXE_SUFFIX));
    let mut bytes = std::fs::read(program).with_context(what)?;
    if tools.is_file() {
        bytes.extend(std::fs::read(&tools).with_context(what)?);
    }
    let name = format!("{:016x}", fingerprint(&bytes));
    let own = folder.join(&name);
    std::fs::create_dir_all(&own).with_context(what)?;
    // The daemon comes last: once it is there, all is.
    let mut copy = own.join(program.file_name().with_context(what)?);
    for from in [tools.as_path(), program].into_iter().filter(|it| it.is_file()) {
        copy = own.join(from.file_name().with_context(what)?);
        if !copy.is_file() {
            // Another window may do the same right now.
            let part = copy.with_extension(format!("part-{}", std::process::id()));
            let done = std::fs::copy(from, &part).and_then(|_| std::fs::rename(&part, &copy));
            if done.is_err() && !copy.is_file() {
                done.with_context(what)?;
            }
        }
    }
    clear(folder, &name);
    Ok(copy)
}

/// Removes the copies of other versions, except the one before: its daemon may still be at work, and its agents need
/// what lies beside it.
fn clear(folder: &Path, current: &str) {
    let mut others = Vec::new();
    for other in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        if other.file_type().is_ok_and(|it| it.is_dir()) {
            if other.file_name() != current {
                others.push((other.metadata().and_then(|it| it.modified()).ok(), other.path()));
            }
        } else {
            // Before, the daemon was copied alone. One that still runs does not need its file.
            let _ = std::fs::remove_file(other.path());
        }
    }
    others.sort();
    others.pop();
    for (_, other) in others {
        let _ = std::fs::remove_dir_all(other);
    }
}

#[cfg(unix)]
fn detach(command: &mut Command) {
    use std::os::unix::process::CommandExt;
    command.process_group(0);
}

#[cfg(windows)]
fn detach(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    command.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_daemon_is_found_where_each_package_has_it() {
        for (own, daemon) in [
            ("Crucible/crucible-desktop", "Crucible/crucibled"),
            ("usr/bin/crucible-desktop", "usr/share/crucible-desktop/crucibled"),
            ("Contents/MacOS/crucible-desktop", "Contents/Resources/crucibled"),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let (own, daemon) = (dir.path().join(own), dir.path().join(daemon));
            assert_eq!(beside(&own, "crucibled"), own.with_file_name("crucibled"), "none is there");
            std::fs::create_dir_all(daemon.parent().unwrap()).unwrap();
            std::fs::write(&daemon, "").unwrap();
            assert_eq!(beside(&own, "crucibled"), daemon);
        }
    }

    #[test]
    fn a_daemon_that_goes_with_its_window_is_copied_with_its_tools() {
        let dir = tempfile::tempdir().unwrap();
        let suffix = std::env::consts::EXE_SUFFIX;
        let folder = dir.path().join("programs");
        let (daemon, tools) = (format!("crucibled{suffix}"), format!("crucible{suffix}"));
        let mounted = dir.path().join(&daemon);
        std::fs::create_dir_all(&folder).unwrap();
        let alone = folder.join("crucibled-0123");
        std::fs::write(&alone, "old").unwrap();
        let version = |said: &str| {
            std::fs::write(&mounted, said).unwrap();
            std::fs::write(dir.path().join(&tools), format!("tools of {said}")).unwrap();
            let copy = kept(&folder, &mounted).unwrap();
            assert_eq!(kept(&folder, &mounted).unwrap(), copy);
            // So that one is older than the other.
            std::thread::sleep(std::time::Duration::from_millis(20));
            copy
        };
        let first = version("one");
        assert!(!alone.exists());
        let second = version("two");
        assert!(first.exists(), "its daemon may still be at work");
        let third = version("three");
        std::fs::remove_file(&mounted).unwrap();
        assert!(!first.exists() && second.exists());
        assert_eq!(std::fs::read_to_string(&third).unwrap(), "three");
        assert_eq!(std::fs::read_to_string(third.with_file_name(&tools)).unwrap(), "tools of three");
    }

    #[test]
    fn a_daemon_without_tools_is_copied_alone() {
        let dir = tempfile::tempdir().unwrap();
        let mounted = dir.path().join("crucibled");
        std::fs::write(&mounted, "one").unwrap();
        let copy = kept(&dir.path().join("programs"), &mounted).unwrap();
        assert_eq!(std::fs::read_to_string(copy).unwrap(), "one");
    }
}
