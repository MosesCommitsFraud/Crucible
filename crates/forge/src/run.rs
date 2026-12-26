//! Runs the program of a server. It brings its own sign-in, so Crucible keeps no token.

use std::io::ErrorKind;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use tokio::io::AsyncWriteExt;
use tokio::process::Command;

/// It asks a server, which may be slow, but not this slow.
const PATIENCE: Duration = Duration::from_secs(20);

/// `CREATE_NO_WINDOW` and `ABOVE_NORMAL_PRIORITY_CLASS`. Somebody waits for the answer, and the program does little but
/// wait for a server. While agents build something, it would take several times as long to start.
#[cfg(windows)]
pub const AT_ONCE: u32 = 0x0800_0000 | 0x0000_8000;

pub struct Said {
    pub fine: bool,
    pub out: String,
    pub error: String,
}

pub enum Trouble {
    /// The program is not installed.
    Missing,
    Failed(String),
}

pub async fn run(command: Command, folder: &Path, input: &str) -> Result<Said, Trouble> {
    run_for(command, folder, input, PATIENCE).await
}

pub async fn run_for(
    mut command: Command,
    folder: &Path,
    input: &str,
    patience: Duration,
) -> Result<Said, Trouble> {
    command
        .current_dir(folder)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(AT_ONCE);
    let name = Path::new(command.as_std().get_program()).to_string_lossy().into_owned();
    let failed = |error: std::io::Error| match error.kind() {
        // A folder that is gone is told in the same way.
        ErrorKind::NotFound if folder.exists() => Trouble::Missing,
        _ => Trouble::Failed(format!("{name}: {error}")),
    };
    let mut child = command.spawn().map_err(failed)?;
    let writer = child.stdin.take();
    let answer = async {
        if let Some(mut writer) = writer {
            // One that does not read it says why in its answer.
            let _ = writer.write_all(input.as_bytes()).await;
        }
        child.wait_with_output().await
    };
    let output = tokio::time::timeout(patience, answer)
        .await
        .map_err(|_| Trouble::Failed(format!("{name} did not answer")))?
        .map_err(failed)?;
    let read = |it: &[u8]| String::from_utf8_lossy(it).into_owned();
    Ok(Said { fine: output.status.success(), out: read(&output.stdout), error: read(&output.stderr) })
}
