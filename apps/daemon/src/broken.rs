//! What the daemon does while it cannot use its database: it says so, and puts a backup in its place if asked to.

use std::sync::Arc;

use crucible_client::Profile;
use crucible_client::connection::{ConnectionError, greet};
use crucible_client::transport::{Listener, Server};
use crucible_proto::message::Outcome;
use crucible_proto::{
    Broken, BrokenBy, Call, ClientMessage, Failure, FailureKind, Frame, Hello, Reason, Reply, ServerMessage,
    Time,
};
use crucible_store::StoreError;
use tokio::sync::Mutex;
use tokio::task::JoinSet;

use crate::{backups, logfile};

/// How it goes on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    Restored,
    Stop,
}

/// `None` if the database is not the problem.
pub fn broken(error: &StoreError, profile: &Profile) -> Option<Broken> {
    let (cause, backups) = match error {
        StoreError::Newer { .. } => (BrokenBy::NewerVersion, Vec::new()),
        error if error.is_damage() => (BrokenBy::Damage, backups::usable(profile)),
        _ => return None,
    };
    Some(Broken { cause, detail: error.to_string(), backups })
}

/// Serves clients until the database can be used again or nobody wants that.
pub async fn wait(listener: &mut Listener, profile: &Profile, broken: Broken) -> Next {
    let shared = Arc::new((profile.clone(), broken, Mutex::new(())));
    let mut connections = JoinSet::new();
    let terminated = crate::terminated();
    tokio::pin!(terminated);
    let next = loop {
        tokio::select! {
            stream = listener.accept() => match stream {
                Ok(stream) => {
                    let shared = shared.clone();
                    connections.spawn(async move { serve(stream, &shared).await });
                }
                Err(error) => {
                    log::error!("could not accept a connection: {error}");
                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                }
            },
            Some(ended) = connections.join_next() => match ended {
                Ok(Ok(Some(next))) => break next,
                Ok(Err(error)) => log::warn!("a connection ended: {error}"),
                _ => {}
            },
            () = &mut terminated => break Next::Stop,
        }
    };
    // The others connect again and then see the database.
    connections.shutdown().await;
    next
}

async fn serve(
    stream: Server,
    shared: &(Profile, Broken, Mutex<()>),
) -> Result<Option<Next>, ConnectionError> {
    let (profile, broken, restoring) = shared;
    let hello = Hello::new("crucibled", env!("CARGO_PKG_VERSION"));
    let (mut reader, mut writer, ..) = greet(stream, &hello, false).await?;
    while let Some(frame) = reader.next().await? {
        // What this version does not know is not possible now either.
        let Ok(ClientMessage { id, call }) = frame.parse() else { continue };
        let mut next = None;
        // Nobody else starts while one does. It ends with this connection, which `wait` then notices.
        let _alone;
        let result = match call {
            Call::Subscribe { .. } => Ok(Reply::Broken(broken.clone())),
            Call::Logs { lines } => {
                let lines = logfile::tail(&profile.log(), lines as usize);
                lines.map(|lines| Reply::Logs { lines }).map_err(|it| internal(&it.into()))
            }
            Call::RestoreDatabase { backup } if broken.cause == BrokenBy::Damage => {
                _alone = restoring.lock().await;
                let restored = restore(profile.clone(), backup).await;
                next = restored.is_ok().then_some(Next::Restored);
                restored.map(|()| Reply::RestoredDatabase)
            }
            Call::Shutdown => {
                next = Some(Next::Stop);
                Ok(Reply::ShuttingDown)
            }
            _ => Err(Failure { message: broken.detail.clone(), ..Failure::from(Reason::Broken) }),
        };
        let result = match result {
            Ok(reply) => Outcome::Ok(reply),
            Err(failure) => Outcome::Err(failure),
        };
        let sent = writer.send(&Frame::control(&ServerMessage::Response { id, result })?).await;
        if next.is_some() {
            return Ok(next);
        }
        sent?;
    }
    Ok(None)
}

async fn restore(profile: Profile, backup: Option<Time>) -> Result<(), Failure> {
    let restored = tokio::task::spawn_blocking(move || backups::restore(&profile, backup)).await;
    restored.map_err(|it| internal(&it.into()))?.map_err(|it| internal(&it))
}

fn internal(error: &anyhow::Error) -> Failure {
    Failure::new(FailureKind::Internal, format!("{error:#}"))
}
