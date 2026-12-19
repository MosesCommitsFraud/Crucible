//! Starting the daemon that belongs to this program.

use std::path::PathBuf;
use std::process::{Command, Stdio};

use anyhow::{Context, Result};

use crate::Profile;

/// Starts the daemon next to this program, on its own: it outlives the program that started it. A second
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
    Ok(std::env::current_exe()?.with_file_name(name))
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
