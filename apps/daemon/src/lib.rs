//! The Crucible daemon. One engine owns the state; connections and providers only send it messages.

mod attachments;
mod awake;
mod backups;
mod broken;
mod browser;
mod builds;
mod carry;
mod chores;
mod classes;
mod clones;
mod connection;
mod created;
mod declared;
mod documents;
mod drives;
mod elsewhere;
mod engine;
mod expiry;
mod files;
mod folders;
mod forge;
mod generators;
mod groups;
mod hosts;
mod html;
mod inbox;
mod installs;
mod issues;
mod known;
mod leaves;
mod leftovers;
mod listed;
mod llama;
mod load;
mod local;
pub mod logfile;
mod logins;
mod machines;
mod own;
mod past;
mod power;
mod prices;
mod private;
mod programs;
mod queue;
mod quiet;
mod quotas;
mod recalled;
mod registry;
mod releases;
mod renewing;
mod returning;
mod runs;
mod said;
mod secrets;
mod servers;
mod services;
mod setup;
mod setups;
mod signing;
mod stirs;
mod storage;
mod strain;
mod tasks;
mod templates;
mod terminals;
mod tracked;
mod tuning;
mod vm;
mod watch;
mod writing;
mod written;

use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File, TryLockError};
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use crucible_agent::Provider;
use crucible_client::Profile;
use crucible_client::transport::Listener;
use crucible_core::State;
use crucible_proto::{Event, Hello, Reply, TerminalPlace, ThreadId, ThreadState};
use crucible_store::Store;
use tokio::sync::broadcast::error::RecvError;
use tokio::task::JoinSet;

use crate::attachments::Attachments;
use crate::broken::Next;
use crate::connection::Common;
use crate::engine::Engine;
use crate::installs::Installs;
use crate::terminals::Terminals;

/// How long the last daemon's lock may outlive it. A program it started just before its end holds the lock too,
/// until that program really runs.
const PATIENCE: Duration = Duration::from_millis(500);

pub type Providers = BTreeMap<String, Arc<dyn Provider>>;

/// The profile's data folder, locked: one daemon at a time.
pub struct Home {
    profile: Profile,
    _lock: File,
    /// The program that serves Crucible's own tools to agents, if there is one.
    own_tools: Option<PathBuf>,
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
                Ok(()) => return Ok(Self { profile, _lock: lock, own_tools: beside() }),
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

impl Home {
    /// Gives agents Crucible's own tools through this program instead.
    pub fn with_own_tools(mut self, program: PathBuf) -> Self {
        self.own_tools = Some(program);
        self
    }
}

/// `crucible` beside this program, which serves Crucible's own tools to agents with `crucible mcp`.
fn beside() -> Option<PathBuf> {
    let program = std::env::current_exe().ok()?;
    let crucible = program.with_file_name(format!("crucible{}", std::env::consts::EXE_SUFFIX));
    crucible.is_file().then_some(crucible)
}

/// How often it is seen whether the agents' programs are due to be looked at.
const LOOKING: Duration = Duration::from_secs(10);

/// Serves clients until one asks for a shutdown or the system does.
pub async fn serve(home: Home, providers: Providers) -> Result<()> {
    // Read now: later an update may have put another file in its place.
    hello();
    // OpenCode is offered llama-server while it runs and has not ended.
    crucible_opencode::llama_from(|| {
        let running = llama::running().filter(|it| it.ended.is_none())?;
        Some((running.start.port, running.start.model))
    });
    let mut listener = None;
    let (store, state) = loop {
        let error = match open(&home.profile) {
            Ok(opened) => break opened,
            Err(error) => error,
        };
        let broken = error.downcast_ref().and_then(|it| broken::broken(it, &home.profile));
        let Some(broken) = broken else { return Err(error) };
        log::error!("{error:#}");
        let listener = match &mut listener {
            Some(listener) => listener,
            None => listener.insert(bind(&home.profile).await?),
        };
        if broken::wait(listener, &home.profile, broken).await == Next::Stop {
            #[cfg(unix)]
            let _ = fs::remove_file(home.profile.endpoint());
            return Ok(());
        }
    };
    let mut listener = match listener {
        Some(listener) => listener,
        None => bind(&home.profile).await?,
    };
    let attachments = Attachments::new(home.profile.attachments());
    let terminals = Terminals::new();
    terminals.bring_back(returning::read(&home.profile, |place| match place {
        TerminalPlace::Thread { thread } => {
            state.threads.get(&thread).is_some_and(|it| it.state != ThreadState::Archived)
        }
        TerminalPlace::Project { project } => state.projects.contains_key(&project),
        TerminalPlace::Machine => true,
    }));
    let (engine, mut stopped) = engine::start(
        (store, state),
        providers,
        &home.profile,
        attachments.clone(),
        terminals.clone(),
        home.own_tools.clone(),
    )?;
    log::info!("version {} is ready", env!("CARGO_PKG_VERSION"));
    if home.own_tools.is_none() {
        log::warn!("agents go without Crucible's own tools: there is no `crucible` beside this program");
    }
    let closing = tokio::spawn(close_left(engine.clone(), terminals.clone()));
    let (browsers, machines, clones) = (engine.browsers(), engine.machines(), engine.clones());
    let common = Common {
        engine,
        browsers,
        terminals,
        attachments,
        clones,
        installs: Installs::default(),
        machines,
        profile: home.profile.clone(),
    };
    let keeping = tokio::spawn(returning::keep_on(home.profile.clone(), common.terminals.clone()));
    let renewing = tokio::spawn(renewing::renew(common.engine.clone(), common.installs.clone()));
    let mut connections = JoinSet::new();
    let terminated = terminated();
    tokio::pin!(terminated);
    let mut stopping = false;
    let mut round = tokio::time::interval(LOOKING);
    round.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        tokio::select! {
            // Nobody sees how the agents are without a window, and asking them all takes some power.
            _ = round.tick(), if !connections.is_empty() => {
                let engine = common.engine.clone();
                tokio::spawn(async move { drop(engine.look_after(true).await) });
            }
            stream = listener.accept() => match stream {
                Ok(stream) => {
                    let common = common.clone();
                    connections.spawn(async move {
                        if let Err(error) = connection::serve(stream, common).await {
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
                common.engine.shut_down().await;
            }
            _ = &mut stopped => break,
        }
    }
    // An open connection keeps the pipe's name on Windows, and the next daemon needs it.
    connections.shutdown().await;
    closing.abort();
    renewing.abort();
    keeping.abort();
    returning::keep(&home.profile, &common.terminals);
    common.terminals.close_all();
    #[cfg(unix)]
    let _ = fs::remove_file(home.profile.endpoint());
    log::info!("stopped");
    Ok(())
}

/// Reads all of the state, because that also shows whether the database can be used.
fn open(profile: &Profile) -> Result<(Store, State)> {
    backups::before_upgrade(profile).context("could not back up the database before changing it")?;
    let store = Store::open(&profile.database())?;
    let state = store.load()?;
    Ok((store, state))
}

/// Windows frees the name a moment after the daemon before this one let go of its folder.
async fn bind(profile: &Profile) -> Result<Listener> {
    let until = Instant::now() + Duration::from_secs(2);
    loop {
        match Listener::bind(&profile.endpoint()) {
            Err(error) if error.kind() == ErrorKind::PermissionDenied && Instant::now() < until => {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            bound => return bound.context("could not open the local socket"),
        }
    }
}

/// Nobody can reach the terminals of an archived or deleted thread or of a removed project any more. One that is
/// done may have something to run.
async fn close_left(engine: Engine, terminals: Terminals) {
    let mut done: Option<HashSet<ThreadId>> = None;
    loop {
        let Ok((reply, mut stream)) = engine.subscribe(None).await else { return };
        if let Reply::Snapshot { overview, .. } = reply {
            let settled = overview.threads.iter().filter(|it| it.state == ThreadState::Settled);
            let settled: HashSet<_> = settled.map(|it| it.id).collect();
            // Those from before the start had their turn then.
            for thread in done.iter().flat_map(|it| settled.difference(it)) {
                engine.settled(*thread, &terminals).await;
            }
            done = Some(settled);
        }
        let done = done.get_or_insert_default();
        loop {
            match stream.live.recv().await {
                Ok((_, Event::Thread(thread))) if thread.state == ThreadState::Archived => {
                    terminals.close_in(TerminalPlace::Thread { thread: thread.id });
                }
                Ok((_, Event::Thread(thread))) if thread.state == ThreadState::Settled => {
                    if done.insert(thread.id) {
                        engine.settled(thread.id, &terminals).await;
                    }
                }
                Ok((_, Event::Thread(thread))) => {
                    done.remove(&thread.id);
                }
                Ok((_, Event::ThreadRemoved(thread))) => {
                    terminals.close_in(TerminalPlace::Thread { thread });
                }
                Ok((_, Event::ProjectRemoved(project))) => {
                    terminals.close_in(TerminalPlace::Project { project });
                }
                Ok(_) => {}
                Err(RecvError::Lagged(_)) => break,
                Err(RecvError::Closed) => return,
            }
        }
    }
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

/// What this daemon says about itself to everyone who connects.
fn hello() -> Hello {
    static BUILT: OnceLock<Option<crucible_proto::Time>> = OnceLock::new();
    let built = BUILT.get_or_init(|| crucible_client::built(&std::env::current_exe().ok()?));
    Hello { built: *built, ..Hello::new("crucibled", env!("CARGO_PKG_VERSION")) }
}
