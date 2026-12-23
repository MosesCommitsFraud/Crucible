//! A port of another computer that programs on this one reach as if it were here. It listens on `127.0.0.1` alone, and
//! every connection to it goes through an `ssh` of its own. Nothing is left of it once it is dropped.

use std::ffi::OsString;
use std::hash::{BuildHasher, Hasher, RandomState};
use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::process::Stdio;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt, copy};
use tokio::net::{TcpListener, TcpSocket, TcpStream};
use tokio::process::{Child, Command};
use tokio::task::{JoinHandle, JoinSet};

use crate::route::quiet;
use crate::ssh::Trouble;

/// A page that asks without end does not start a program each time.
const MOST: usize = 64;
/// How long the other end may still speak after this one has said everything.
const REST: Duration = Duration::from_secs(60);
const PATIENCE: Duration = Duration::from_secs(30);
/// So many ports are tried for one that nothing else here answers on.
const TRIES: usize = 8;

/// Why a port is not reached from here.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Refusal {
    /// The way leads back to this computer, where a port would only lead to itself.
    #[error("it is this computer")]
    Here,
    #[error("the computer does not allow it")]
    Forbidden,
    #[error(transparent)]
    Trouble(#[from] Trouble),
}

/// It ends, with all its connections, when this is dropped.
#[derive(Debug)]
pub struct Forward {
    port: u16,
    serving: JoinHandle<()>,
}

impl Drop for Forward {
    fn drop(&mut self) {
        self.serving.abort();
    }
}

impl Forward {
    /// Forwards `remote`. `dial` says how to call `ssh` for a port there, see [`crate::ssh::Host::dial`].
    pub async fn open(
        dial: impl Fn(u16) -> Vec<OsString> + Send + 'static,
        remote: u16,
    ) -> Result<Self, Refusal> {
        if leads_here(&dial).await? {
            return Err(Refusal::Here);
        }
        let failed = |error: io::Error| Trouble::Other(error.to_string());
        let listener = listen(remote).await.map_err(failed)?;
        let port = listener.local_addr().map_err(failed)?.port();
        Ok(Self { port, serving: tokio::spawn(serve(listener, dial(remote))) })
    }

    /// Where it is on this computer: the same port, unless something here has it already.
    pub fn port(&self) -> u16 {
        self.port
    }
}

async fn serve(listener: TcpListener, call: Vec<OsString>) {
    let mut open = JoinSet::new();
    loop {
        tokio::select! {
            accepted = listener.accept() => match accepted {
                Ok((stream, _)) if open.len() < MOST => {
                    let call = call.clone();
                    open.spawn(async move { drop(carry(stream, &call).await) });
                }
                Ok(_) => {}
                // There may be too many files open. It would say so again at once.
                Err(_) => tokio::time::sleep(Duration::from_millis(200)).await,
            },
            Some(_) = open.join_next() => {}
        }
    }
}

async fn carry(stream: TcpStream, call: &[OsString]) -> io::Result<()> {
    let mut child = start(call, Stdio::null())?;
    let (Some(mut input), Some(mut output)) = (child.stdin.take(), child.stdout.take()) else {
        return Err(io::ErrorKind::BrokenPipe.into());
    };
    let (mut from, mut into) = stream.into_split();
    let up = async {
        let _ = copy(&mut from, &mut input).await;
        drop(input);
        tokio::time::sleep(REST).await;
    };
    let down = async {
        let _ = copy(&mut output, &mut into).await;
        let _ = into.shutdown().await;
    };
    tokio::select! { () = up => {}, () = down => {} }
    Ok(())
}

fn start(call: &[OsString], errors: Stdio) -> io::Result<Child> {
    let (program, arguments) = call.split_first().ok_or(io::ErrorKind::InvalidInput)?;
    let mut command = Command::new(program);
    command.args(arguments).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(errors).kill_on_drop(true);
    quiet(&mut command).spawn()
}

/// Whether a port that listens here is reached over `ssh`. That nothing answers there shows that the way is open.
async fn leads_here(dial: &impl Fn(u16) -> Vec<OsString>) -> Result<bool, Refusal> {
    let failed = |error: io::Error| match error.kind() {
        io::ErrorKind::NotFound => Trouble::NoSsh,
        _ => Trouble::Other(error.to_string()),
    };
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.map_err(failed)?;
    let port = listener.local_addr().map_err(failed)?.port();
    let mut child = start(&dial(port), Stdio::piped()).map_err(failed)?;
    let pipes = (child.stdin.take(), child.stdout.take(), child.stderr.take());
    let (Some(mut input), Some(mut output), Some(mut errors)) = pipes else {
        return Err(Trouble::Other("ssh has no pipes".into()).into());
    };
    let mark = RandomState::new().build_hasher().finish().to_be_bytes();
    // If it is not read, the program says why.
    let _ = input.write_all(&mark).await;
    let _ = input.flush().await;
    let arrives = async {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else { return };
            let mut said = [0; 8];
            // On a slow line it comes well after the connection, and giving up early would mean a way into itself.
            let read = tokio::time::timeout(Duration::from_secs(10), stream.read_exact(&mut said)).await;
            if matches!(read, Ok(Ok(_))) && said == mark {
                return;
            }
        }
    };
    let ends = async {
        let mut said = [0; 64];
        if let Ok(1..) = output.read(&mut said).await {
            return Ok(false);
        }
        let mut complaint = Vec::new();
        let _ = errors.read_to_end(&mut complaint).await;
        answer(&String::from_utf8_lossy(&complaint))
    };
    tokio::select! {
        () = arrives => Ok(true),
        there = ends => there,
        () = tokio::time::sleep(PATIENCE) => Err(Trouble::Other("no answer in time".into()).into()),
    }
}

/// From what `ssh` said before it ended without a word from the other side.
fn answer(complaint: &str) -> Result<bool, Refusal> {
    if complaint.contains("administratively prohibited") {
        Err(Refusal::Forbidden)
    } else if complaint.trim().is_empty() || complaint.contains("open failed: connect failed") {
        Ok(false)
    } else {
        Err(Trouble::said(complaint).into())
    }
}

/// `localhost` is also `::1` for a browser. What answers there would stand before the port that is meant.
async fn listen(wanted: u16) -> io::Result<TcpListener> {
    let everywhere: [IpAddr; 3] =
        [Ipv4Addr::UNSPECIFIED.into(), Ipv6Addr::UNSPECIFIED.into(), Ipv6Addr::LOCALHOST.into()];
    if everywhere.into_iter().all(|it| is_free(it, wanted))
        && let Ok(listener) = TcpListener::bind((Ipv4Addr::LOCALHOST, wanted)).await
    {
        return Ok(listener);
    }
    // Those that do not fit are kept meanwhile, so that they are not offered again.
    let mut kept = Vec::new();
    for _ in 0..TRIES {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
        if is_free(Ipv6Addr::LOCALHOST.into(), listener.local_addr()?.port()) {
            return Ok(listener);
        }
        kept.push(listener);
    }
    Err(io::ErrorKind::AddrInUse.into())
}

/// Only taken for a moment, and without listening.
fn is_free(at: IpAddr, port: u16) -> bool {
    let socket = if at.is_ipv4() { TcpSocket::new_v4() } else { TcpSocket::new_v6() };
    // A computer without addresses of this kind has nothing on them.
    let Ok(socket) = socket else { return true };
    #[cfg(unix)]
    let _ = socket.set_reuseaddr(true);
    let taken = [io::ErrorKind::AddrInUse, io::ErrorKind::PermissionDenied];
    socket.bind(SocketAddr::new(at, port)).err().is_none_or(|it| !taken.contains(&it.kind()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_ssh_says_tells_whether_the_way_is_open() {
        let refused = "channel 0: open failed: connect failed: Connection refused\nstdio forwarding failed\n";
        assert_eq!(answer(refused), Ok(false));
        assert_eq!(answer(""), Ok(false));
        let forbidden =
            "channel 0: open failed: administratively prohibited: open failed\nstdio forwarding failed";
        assert_eq!(answer(forbidden), Err(Refusal::Forbidden));
        assert_eq!(answer("a@b: Permission denied (publickey)."), Err(Trouble::Denied.into()));
    }

    #[tokio::test]
    async fn a_port_that_is_taken_here_gets_another() {
        let taken = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let port = taken.local_addr().unwrap().port();
        let other = listen(port).await.unwrap().local_addr().unwrap();
        assert!(other.port() != port && other.ip().is_loopback());
        drop(taken);
        // Without listening, or the firewall of Windows asks the user about every new build of this test.
        let everywhere = TcpSocket::new_v4().unwrap();
        if everywhere.bind((Ipv4Addr::UNSPECIFIED, port).into()).is_ok() {
            assert_ne!(listen(port).await.unwrap().local_addr().unwrap().port(), port);
        }
    }
}
