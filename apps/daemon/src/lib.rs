//! The Crucible daemon. One engine owns the state; connections and providers only send it messages.

mod connection;
mod engine;
mod expiry;
pub mod logfile;
mod storage;

use std::collections::BTreeMap;
use std::fs::{self, File, TryLockError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use crucible_agent::Provider;
use crucible_client::Profile;
use crucible_client::transport::Listener;
use crucible_store::Store;
use tokio::task::JoinSet;

/// How long the last daemon's lock may outlive it. A program it started just before its end holds the lock too,
/// until that program really runs.
const PATIENCE: Duration = Duration::from_millis(500);

pub type Providers = BTreeMap<String, Arc<dyn Provider>>;

/// The profile's data folder, locked: one daemon at a time.
pub struct Home {
    profile: Profile,
    _lock: File,
}

impl Home {
    pub fn claim(profile: Profile) -> Result<Self> {
        let data = profile.data();
        fs::create_dir_all(data).with_context(|| format!("could not create {}", data.display()))?;
        #[cfg(unix)]
        fs::set_permissions(data, std::os::unix::fs::PermissionsExt::from_mode(0o700))?;
        let lock = File::options().create(true).truncate(false).write(true).open(profile.lock())?;
        let start = Instant::now();
        loop {
            match lock.try_lock() {
                Ok(()) => return Ok(Self { profile, _lock: lock }),
                Err(TryLockError::WouldBlock) if start.elapsed() < PATIENCE => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(TryLockError::WouldBlock) => bail!("a daemon already runs for {}", data.display()),
                Err(TryLockError::Error(error)) => {
                    return Err(error).context("could not lock the data folder");
                }
            }
        }
    }
}

/// Serves clients until one asks for a shutdown or the system does.
pub async fn serve(home: Home, providers: Providers) -> Result<()> {
    let store = Store::open(&home.profile.database())?;
    let mut listener = Listener::bind(&home.profile.endpoint()).context("could not open the local socket")?;
    let (engine, mut stopped) = engine::start(store, providers, home.profile.worktrees())?;
    log::info!("version {} is ready", env!("CARGO_PKG_VERSION"));
    let log = home.profile.log();
    let mut connections = JoinSet::new();
    let terminated = terminated();
    tokio::pin!(terminated);
    let mut stopping = false;
    loop {
        tokio::select! {
            stream = listener.accept() => match stream {
                Ok(stream) => {
                    let (engine, log) = (engine.clone(), log.clone());
                    connections.spawn(async move {
                        if let Err(error) = connection::serve(stream, engine, log).await {
                            log::warn!("a connection ended: {error}");
                        }
                    });
                }
                Err(error) => {
                    log::error!("could not accept a connection: {error}");
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
            },
            Some(_) = connections.join_next() => {}
            () = &mut terminated, if !stopping => {
                stopping = true;
                engine.shut_down().await;
            }
            _ = &mut stopped => break,
        }
    }
    // An open connection keeps the pipe's name on Windows, and the next daemon needs it.
    connections.shutdown().await;
    #[cfg(unix)]
    let _ = fs::remove_file(home.profile.endpoint());
    log::info!("stopped");
    Ok(())
}

/// Resolves when the system asks this process to end.
async fn terminated() {
    let interrupt = async {
        if tokio::signal::ctrl_c().await.is_err() {
            std::future::pending::<()>().await;
        }
    };
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        if let Ok(mut terminate) = signal(SignalKind::terminate()) {
            tokio::select! {
                () = interrupt => {}
                _ = terminate.recv() => {}
            }
            return;
        }
    }
    interrupt.await;
}
