//! The user's own `ssh`, which does the talking with their settings and keys. Nothing here asks for a password.

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::process::{Child, Command};

use super::ways::Way;

/// What a command there said.
#[derive(Debug, Default)]
pub struct Said {
    /// `None` if it took too long.
    pub code: Option<i32>,
    pub out: Vec<u8>,
    pub err: Vec<u8>,
}

impl Said {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.out).into_owned()
    }

    pub fn complaint(&self) -> String {
        String::from_utf8_lossy(&self.err).into_owned()
    }
}

/// What `ssh` itself ends with when it could not reach or enter the machine.
pub const NO_WAY: i32 = 255;

fn command(program: &str, arguments: &[String]) -> Command {
    let mut command = Command::new(program);
    command.args(arguments).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    command.kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    command
}

/// Runs `line` there and gives it `input`. Fails only if there is no `ssh` here.
pub async fn run(
    way: &Way,
    line: &str,
    input: Option<&[u8]>,
    patience: Duration,
    most: usize,
) -> std::io::Result<Said> {
    let child = command("ssh", &way.call(&[], Some(line))).spawn()?;
    Ok(said(child, input, patience, most).await)
}

/// Sends `files` of the folder `from` to the folder `to` there, with their times.
pub async fn send(
    way: &Way,
    from: &Path,
    files: &[&str],
    to: &str,
    patience: Duration,
) -> std::io::Result<Said> {
    // Named from their folder, or the colon of a drive would be taken for the name of a computer.
    let child = command("scp", &way.send(files, to)).current_dir(from).spawn()?;
    Ok(said(child, None, patience, 64 * 1024).await)
}

async fn said(mut child: Child, input: Option<&[u8]>, patience: Duration, most: usize) -> Said {
    let mut said = Said::default();
    let (stdin, out, err) = (child.stdin.take(), child.stdout.take(), child.stderr.take());
    let all = async {
        let write = async {
            if let (Some(mut stdin), Some(input)) = (stdin, input) {
                // A command may end without reading all of it.
                let _ = stdin.write_all(input).await;
                let _ = stdin.shutdown().await;
            }
        };
        tokio::join!(write, take(out, &mut said.out, most), take(err, &mut said.err, most));
        child.wait().await.ok().map(|it| it.code().unwrap_or(-1))
    };
    let code = tokio::time::timeout(patience, all).await.ok().flatten();
    Said { code, ..said }
}

/// Keeps at most `most` bytes and reads the rest, so that the command there can go on.
async fn take(from: Option<impl AsyncRead + Unpin>, to: &mut Vec<u8>, most: usize) {
    let Some(mut from) = from else { return };
    let mut buffer = vec![0; 16 * 1024];
    while let Ok(count @ 1..) = from.read(&mut buffer).await {
        let room = most.saturating_sub(to.len()).min(count);
        to.extend_from_slice(&buffer[..room]);
    }
}

/// A connection to `host` and `port` as the machine sees them. No port is opened for it here.
pub fn through(way: &Way, host: &str, port: u16) -> std::io::Result<Child> {
    command("ssh", &way.call(&["-W", &format!("{host}:{port}")], None)).spawn()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_long_answer_is_cut_and_read_to_its_end() {
        let mut to = Vec::new();
        take(Some(&[7u8; 40_000][..]), &mut to, 10).await;
        assert_eq!(to, [7; 10]);
    }

    /// What is asked of a machine, asked of this one. There is no telling what it says, but it has to say it.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_shell_understands_what_is_asked() {
        use super::super::{seen, ways};
        let machine = crucible_proto::machine::Machine::default();
        let script = ways::look(&machine, &[]);
        let child = Command::new("sh")
            .arg("-s")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let said = said(child, Some(script.as_bytes()), Duration::from_secs(60), 256 * 1024).await;
        assert_eq!(said.code, Some(0), "{}", said.complaint());
        let read = seen::read(&machine, &said.text());
        assert!(!read.host.name.is_empty() && !read.host.system.is_empty());
    }

    /// With a `virsh` that writes what QEMU does.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_picture_of_a_virtual_machine_comes_back_whole_and_leaves_nothing_there() {
        use std::os::unix::fs::PermissionsExt;

        use super::super::{sight, ways};
        use crucible_proto::machine::{Machine, MachineVm};
        let folder = tempfile::tempdir().unwrap();
        let virsh = folder.path().join("virsh");
        let does = r#"#!/bin/sh
[ "$4" = "my vm" ] || { echo "error: no domain" >&2; exit 1; }
printf 'P6\n1 1\n255\n\001\012\377' > "$6"; echo "Screenshot saved""#;
        std::fs::write(&virsh, does).unwrap();
        std::fs::set_permissions(&virsh, std::fs::Permissions::from_mode(0o755)).unwrap();
        let take = async |domain: &str| {
            let vm = MachineVm { domain: domain.into(), ..MachineVm::default() };
            let path = format!("{}:{}", folder.path().display(), std::env::var("PATH").unwrap());
            let mut shell = Command::new("sh");
            shell.arg("-c").arg(ways::picture(&Machine::default(), &vm));
            shell.env("PATH", path).env("TMPDIR", folder.path());
            shell.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
            said(shell.spawn().unwrap(), None, Duration::from_secs(60), 1024).await
        };
        let taken = take("my vm").await;
        assert_eq!(taken.code, Some(0), "{}", taken.complaint());
        assert!(sight::taken(&taken.out).is_some(), "{:?}", taken.out);
        let none = take("another").await;
        assert_eq!((none.code, none.complaint().trim()), (Some(3), "error: no domain"));
        assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 1, "only virsh is left");
    }
}
