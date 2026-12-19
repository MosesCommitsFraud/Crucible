//! The local socket: a Unix socket, or a named pipe on Windows. Only the user can open it.

use std::io;
use std::path::Path;

#[cfg(unix)]
mod platform {
    use std::os::unix::fs::PermissionsExt;

    use tokio::net::{UnixListener, UnixStream};

    use super::{Path, io};

    pub type Client = UnixStream;
    pub type Server = UnixStream;

    pub async fn connect(endpoint: &Path) -> io::Result<Client> {
        UnixStream::connect(endpoint).await
    }

    pub struct Listener(UnixListener);

    impl Listener {
        /// The caller holds the profile's lock, so a socket already there was left by a crash.
        pub fn bind(endpoint: &Path) -> io::Result<Self> {
            match std::fs::remove_file(endpoint) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
                _ => {}
            }
            let listener = UnixListener::bind(endpoint)?;
            std::fs::set_permissions(endpoint, std::fs::Permissions::from_mode(0o600))?;
            Ok(Self(listener))
        }

        pub async fn accept(&mut self) -> io::Result<Server> {
            Ok(self.0.accept().await?.0)
        }
    }
}

#[cfg(windows)]
mod platform {
    use std::time::Duration;

    use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeClient, NamedPipeServer, ServerOptions};

    use super::{Path, io};
    use crate::owner;

    const ERROR_PIPE_BUSY: i32 = 231;

    pub type Client = NamedPipeClient;
    pub type Server = NamedPipeServer;

    pub async fn connect(endpoint: &Path) -> io::Result<Client> {
        for _ in 0..50 {
            match ClientOptions::new().open(endpoint) {
                // Every instance is taken until the daemon offers the next one.
                Err(error) if error.raw_os_error() == Some(ERROR_PIPE_BUSY) => {}
                result => {
                    let client = result?;
                    owner::check(&client)?;
                    return Ok(client);
                }
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        Err(io::ErrorKind::TimedOut.into())
    }

    pub struct Listener {
        endpoint: std::path::PathBuf,
        next: NamedPipeServer,
    }

    impl Listener {
        /// Fails if another process already offers this pipe.
        pub fn bind(endpoint: &Path) -> io::Result<Self> {
            let next = owner::create(ServerOptions::new().first_pipe_instance(true), endpoint.as_os_str())?;
            Ok(Self { endpoint: endpoint.into(), next })
        }

        pub async fn accept(&mut self) -> io::Result<Server> {
            let connected = self.next.connect().await;
            // Also after a failure, which would otherwise repeat itself forever.
            let next = owner::create(&ServerOptions::new(), self.endpoint.as_os_str())?;
            let stream = std::mem::replace(&mut self.next, next);
            connected.map(|()| stream)
        }
    }
}

pub use platform::{Client, Listener, Server, connect};
