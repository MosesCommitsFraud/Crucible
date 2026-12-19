//! Starting the daemon that belongs to this program.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result};

use crate::Profile;

/// Starts the daemon that came with this program, on its own: it outlives the program that started it. A second
/// one for the same profile ends by itself.
pub fn launch(profile: &Profile) -> Result<()> {
    let program = program()?;
    let (variable, data) = profile.variable();
    let mut command = Command::new(&program);
    command.env(variable, data).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    detach(&mut command);
    let mut child = command.spawn().with_context(|| format!("could not start {}", program.display()))?;
    // Collect the exit status if it ends while we still run.
    std::thread::spawn(move || child.wait());
    Ok(())
}

fn program() -> Result<PathBuf> {
    let name = format!("crucibled{}", std::env::consts::EXE_SUFFIX);
    // A package may have put a link to this program elsewhere.
    let own = std::env::current_exe()?;
    Ok(beside(&own.canonicalize().unwrap_or(own), &name))
}

/// Where packages have it: next to this program, or with what else belongs to the app.
fn beside(own: &Path, name: &str) -> PathBuf {
    let near = own.with_file_name(name);
    let around = own.parent().and_then(Path::parent);
    let shared =
        ["share/crucible-desktop", "Resources"].map(|it| around.map(|around| around.join(it).join(name)));
    std::iter::once(near.clone()).chain(shared.into_iter().flatten()).find(|it| it.is_file()).unwrap_or(near)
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
}
