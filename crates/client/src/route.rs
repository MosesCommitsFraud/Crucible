//! How a daemon is reached: through the socket of this computer, or through a program that leads to another one.

use std::ffi::OsString;
use std::io;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt, Join, join};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::task::JoinHandle;

use crate::ssh::{Host, OWN_TROUBLE, SHELL};
use crate::{Profile, launch, transport};

/// What [`relay`] says first. Whatever a shell says before it when it starts is not for us.
const MARK: &[u8] = b"crucible relay 1\n";
/// More than that is no greeting of a shell.
const NOISE: usize = 64 * 1024;
/// How long a daemon that was just started may take until it listens.
const PATIENCE: Duration = Duration::from_secs(15);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Route {
    /// The socket, or the name of the pipe.
    Here(PathBuf),
    /// A program with its arguments. What it reads and writes goes to a daemon and comes from it.
    Through(Vec<OsString>),
    /// Another computer over SSH, with the file of the keys that were confirmed.
    There(Host, PathBuf),
}

impl From<&Profile> for Route {
    fn from(profile: &Profile) -> Self {
        Self::Here(profile.endpoint())
    }
}

impl Route {
    /// The longest time between two attempts to connect. Every attempt over a network costs both ends something.
    pub(crate) fn pause(&self) -> Duration {
        Duration::from_secs(if matches!(self, Self::Here(_)) { 2 } else { 30 })
    }
}

/// A program that leads to a daemon. It ends when this is dropped.
pub(crate) struct Lead {
    child: Child,
    complaints: JoinHandle<String>,
}

pub(crate) type Stream = Join<ChildStdout, ChildStdin>;

/// Why a program does not lead to a daemon.
pub(crate) struct Refused {
    pub error: io::Error,
    /// It ran elsewhere, and no shell there read the line.
    pub unread: bool,
}

impl From<io::Error> for Refused {
    fn from(error: io::Error) -> Self {
        Self { error, unread: false }
    }
}

impl Lead {
    pub async fn start(program: &[OsString]) -> io::Result<(Self, Stream)> {
        Self::open(program).await.map_err(|it| it.error)
    }

    pub async fn open(program: &[OsString]) -> Result<(Self, Stream), Refused> {
        let (program, arguments) =
            program.split_first().ok_or(io::Error::from(io::ErrorKind::InvalidInput))?;
        let mut child = quiet(Command::new(program).args(arguments))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()?;
        let pipes = (child.stdout.take(), child.stdin.take(), child.stderr.take());
        let (Some(output), Some(input), Some(errors)) = pipes else {
            return Err(io::Error::from(io::ErrorKind::BrokenPipe).into());
        };
        let mut lead = Self { child, complaints: tokio::spawn(ending(errors)) };
        let mut stream = join(output, input);
        let mut noise = Vec::new();
        match past_noise(&mut stream, &mut noise).await {
            Ok(()) => Ok((lead, stream)),
            Err(error) => {
                let status = tokio::time::timeout(Duration::from_secs(1), lead.child.wait()).await;
                let code = status.ok().and_then(Result::ok).and_then(|it| it.code());
                let read = String::from_utf8_lossy(&noise).contains(SHELL);
                let unread = !read && code.is_some_and(|it| it != 0 && it != OWN_TROUBLE);
                Err(Refused { error: lead.why().await.map_or(error, io::Error::other), unread })
            }
        }
    }

    /// What the program said about its end, if it did.
    pub async fn why(&mut self) -> Option<String> {
        let said = tokio::time::timeout(Duration::from_secs(1), &mut self.complaints).await;
        said.ok()?.ok().filter(|it| !it.is_empty())
    }
}

/// Without a console window of its own.
pub(crate) fn quiet(command: &mut Command) -> &mut Command {
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    command
}

/// The last lines of what a program complains about.
async fn ending(mut errors: impl AsyncRead + Unpin) -> String {
    const KEPT: usize = 4096;
    let (mut said, mut bytes) = (Vec::new(), [0; 1024]);
    while let Ok(read @ 1..) = errors.read(&mut bytes).await {
        said.extend_from_slice(&bytes[..read]);
        let from = said.len().saturating_sub(KEPT);
        said.drain(..from);
    }
    String::from_utf8_lossy(&said).trim().to_owned()
}

async fn past_noise(stream: &mut (impl AsyncRead + Unpin), seen: &mut Vec<u8>) -> io::Result<()> {
    while !seen.ends_with(MARK) {
        if seen.len() == NOISE {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "the other end is no daemon"));
        }
        seen.push(stream.read_u8().await?);
    }
    Ok(())
}

/// The other end of [`Route::Through`]: connects what this program reads and writes with the daemon of the
/// profile, and starts one if none runs.
pub async fn relay(profile: &Profile) -> anyhow::Result<()> {
    let endpoint = profile.endpoint();
    let daemon = if let Ok(daemon) = transport::connect(&endpoint).await {
        daemon
    } else {
        let found = login_path().await;
        launch::start(profile, found.as_deref())?;
        let reached = async {
            loop {
                tokio::time::sleep(Duration::from_millis(50)).await;
                if let Ok(daemon) = transport::connect(&endpoint).await {
                    return daemon;
                }
            }
        };
        let late = || anyhow::anyhow!("the daemon did not start, see {}", profile.log().display());
        tokio::time::timeout(PATIENCE, reached).await.map_err(|_| late())?
    };
    let mut client = join(tokio::io::stdin(), tokio::io::stdout());
    client.write_all(MARK).await?;
    client.flush().await?;
    // Once one end is gone, nobody waits for the rest. The daemon would not hear of it on Windows: a pipe there cannot
    // be closed in one direction, and this program would stay for good.
    let (mut from_client, mut to_client) = tokio::io::split(client);
    let (mut from_daemon, mut to_daemon) = tokio::io::split(daemon);
    tokio::select! {
        done = tokio::io::copy(&mut from_client, &mut to_daemon) => done?,
        done = tokio::io::copy(&mut from_daemon, &mut to_client) => done?,
    };
    Ok(())
}

/// Where programs are for someone who signs in. A command over SSH does not get that, and the agents would not be
/// found.
async fn login_path() -> Option<OsString> {
    const BEFORE: &str = "crucible-path:";
    if cfg!(windows) {
        return None;
    }
    let shell = std::env::var_os("SHELL").filter(|it| !it.is_empty())?;
    // `env` says it the same way in every shell.
    let line = format!("echo; echo {BEFORE}; env");
    let mut command = Command::new(shell);
    command.args(["-l", "-i", "-c", &line]).stdin(Stdio::null()).stderr(Stdio::null()).kill_on_drop(true);
    let said = tokio::time::timeout(Duration::from_secs(5), command.output()).await.ok()?.ok()?;
    path_in(&String::from_utf8(said.stdout).ok()?, BEFORE).map(Into::into)
}

fn path_in<'a>(said: &'a str, after: &str) -> Option<&'a str> {
    said.split_once(after)?.1.lines().find_map(|it| it.strip_prefix("PATH=")).filter(|it| !it.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn what_a_shell_says_first_is_skipped() {
        let mut said: &[u8] = b"Welcome!\ncrucible relay?\ncrucible relay 1\nrest";
        past_noise(&mut said, &mut Vec::new()).await.unwrap();
        assert_eq!(said, b"rest");
        assert!(past_noise(&mut &b"Welcome!"[..], &mut Vec::new()).await.is_err());
        assert!(past_noise(&mut &vec![b'x'; NOISE * 2][..], &mut Vec::new()).await.is_err());
    }

    #[tokio::test]
    async fn a_program_that_is_missing_is_an_error() {
        assert!(Lead::start(&["crucible-no-such-program".into()]).await.is_err());
        assert!(Lead::start(&[]).await.is_err());
    }

    #[test]
    fn the_path_is_read_from_a_login_shell() {
        let said = "Hello\nPATH=/wrong\n\ncrucible-path:\nHOME=/opt/a\nPATH=/opt/a/.local/bin:/usr/bin\n";
        assert_eq!(path_in(said, "crucible-path:"), Some("/opt/a/.local/bin:/usr/bin"));
        assert_eq!(path_in("nothing", "crucible-path:"), None);
    }
}
