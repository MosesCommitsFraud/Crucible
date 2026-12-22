//! The user's own `ssh`, which does the talking with their settings and keys. Nothing here asks for a password.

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

fn command(arguments: &[String]) -> Command {
    let mut command = Command::new("ssh");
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
    let child = command(&way.call(&[], Some(line))).spawn()?;
    Ok(said(child, input, patience, most).await)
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
    command(&way.call(&["-W", &format!("{host}:{port}")], None)).spawn()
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
}
