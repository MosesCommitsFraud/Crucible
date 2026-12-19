//! One client. Reading and writing take turns, so a slow reader never keeps its own commands waiting.

use std::path::{Path, PathBuf};
use std::pin::Pin;

use crucible_client::connection::{ConnectionError, Reader, Writer, greet};
use crucible_client::transport::Server;
use crucible_proto::message::Outcome;
use crucible_proto::{Call, ClientMessage, Failure, FailureKind, Frame, Hello, Reply, ServerMessage};
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::mpsc;

use crate::engine::{Engine, Subscription};
use crate::logfile;

/// Messages waiting for a slow client before its requests have to wait too.
const OUTGOING: usize = 256;

/// Why a client stopped asking.
enum End {
    Left,
    /// It wants the daemon to stop, and has been told that it will.
    ShutDown,
}

/// Everything about the connection happens in this one future: once it is gone, so is the connection.
pub async fn serve(stream: Server, engine: Engine, log: PathBuf) -> Result<(), ConnectionError> {
    let hello = Hello::new("crucibled", env!("CARGO_PKG_VERSION"));
    let (reader, writer, client, _) = greet(stream, &hello, false).await?;
    log::info!("{} {} connected", client.program, client.version);
    let (outgoing, queue) = mpsc::channel(OUTGOING);
    let reading = read(reader, &engine, &log, outgoing);
    let writing = write(writer, queue);
    tokio::pin!(writing);
    let end = tokio::select! {
        end = reading => end?,
        written = &mut writing => return written,
    };
    if let End::ShutDown = end {
        // Ends once everything is sent, because `read` has let go of the queue.
        let _ = writing.await;
        engine.shut_down().await;
    }
    Ok(())
}

async fn write(
    mut writer: Writer<Server>,
    mut queue: mpsc::Receiver<ServerMessage>,
) -> Result<(), ConnectionError> {
    while let Some(message) = queue.recv().await {
        writer.send(&Frame::control(&message)?).await?;
    }
    Ok(())
}

async fn read(
    mut reader: Reader<Server>,
    engine: &Engine,
    log: &Path,
    outgoing: mpsc::Sender<ServerMessage>,
) -> Result<End, ConnectionError> {
    let mut forwarding: Option<Pin<Box<dyn Future<Output = ()> + Send>>> = None;
    loop {
        let forwarded = async {
            match &mut forwarding {
                Some(forwarding) => forwarding.await,
                None => std::future::pending().await,
            }
        };
        let frame = tokio::select! {
            frame = reader.next() => match frame? {
                Some(frame) => frame,
                None => return Ok(End::Left),
            },
            () = forwarded => {
                forwarding = None;
                continue;
            }
        };
        let message: ClientMessage = match frame.parse() {
            Ok(message) => message,
            Err(error) => {
                // A newer client may ask for something this version does not know. Tell it, if it can be
                // told which request failed.
                let Some(id) = request_id(&frame) else { return Err(error.into()) };
                let failure = Failure::new(FailureKind::Invalid, error.to_string());
                let _ = outgoing.send(ServerMessage::Response { id, result: Outcome::Err(failure) }).await;
                continue;
            }
        };
        let mut subscription = None;
        let mut end = None;
        let result = match message.call {
            Call::Commit { thread, message: text } => {
                let engine = engine.clone();
                later(message.id, &outgoing, async move { engine.commit(thread, &text).await });
                continue;
            }
            Call::Storage => {
                let engine = engine.clone();
                later(message.id, &outgoing, async move { engine.storage().await });
                continue;
            }
            Call::CleanStorage { path } => {
                let engine = engine.clone();
                later(message.id, &outgoing, async move { engine.clean_storage(path.into()).await });
                continue;
            }
            Call::Push { thread } => {
                let engine = engine.clone();
                later(message.id, &outgoing, async move { engine.push(thread).await });
                continue;
            }
            Call::Subscribe { after } => engine.subscribe(after).await.map(|(reply, stream)| {
                subscription = Some(stream);
                reply
            }),
            Call::Run { command, body } => engine.run(command, body).await,
            Call::Conversation { thread } => engine.conversation(thread).await,
            Call::Accounts => engine.accounts().await,
            Call::Repository { project } => engine.repository(project).await,
            Call::Changes { thread, span, ignore_space } => engine.changes(thread, span, ignore_space).await,
            Call::ChangesSince { thread, since } => engine.changes_since(thread, since).await,
            Call::Restore { thread, to } => engine.restore(thread, to).await,
            Call::Discard { thread, since, paths, section } => {
                engine.discard(thread, since, &paths, section).await
            }
            Call::Outgoing { thread } => engine.outgoing(thread).await,
            Call::RemoveWorktree { thread, discard } => engine.remove_worktree(thread, discard).await,
            Call::LastStorage => engine.last_storage().await,
            Call::Status => engine.status().await,
            Call::Logs { lines } => match logfile::tail(log, lines as usize) {
                Ok(lines) => Ok(Reply::Logs { lines }),
                Err(error) => Err(Failure::new(FailureKind::Internal, error.to_string())),
            },
            Call::Shutdown => {
                end = Some(End::ShutDown);
                Ok(Reply::ShuttingDown)
            }
        };
        if result.is_err() && engine.has_stopped() {
            // Not an answer: the client repeats its command to the next daemon.
            return Ok(End::Left);
        }
        let result = match result {
            Ok(reply) => Outcome::Ok(reply),
            Err(failure) => Outcome::Err(failure),
        };
        if outgoing.send(ServerMessage::Response { id: message.id, result }).await.is_err() {
            return Ok(End::Left);
        }
        if let Some(end) = end {
            return Ok(end);
        }
        // Only now, so that events follow the answer they belong to.
        if let Some(stream) = subscription {
            forwarding = Some(Box::pin(forward(stream, outgoing.clone())));
        }
    }
}

/// Answers once it is done, while other requests go on. It is also finished if the client leaves, and does not
/// keep the connection open.
fn later(
    id: u64,
    outgoing: &mpsc::Sender<ServerMessage>,
    work: impl Future<Output = Result<Reply, Failure>> + Send + 'static,
) {
    let outgoing = outgoing.downgrade();
    tokio::spawn(async move {
        let result = match work.await {
            Ok(reply) => Outcome::Ok(reply),
            Err(failure) => Outcome::Err(failure),
        };
        if let Some(outgoing) = outgoing.upgrade() {
            let _ = outgoing.send(ServerMessage::Response { id, result }).await;
        }
    });
}

fn request_id(frame: &Frame) -> Option<u64> {
    #[derive(serde::Deserialize)]
    struct Id {
        id: u64,
    }
    frame.parse::<Id>().ok().map(|it| it.id)
}

async fn forward(mut stream: Subscription, outgoing: mpsc::Sender<ServerMessage>) {
    for (seq, event) in stream.backlog {
        if outgoing.send(ServerMessage::Event { seq, event }).await.is_err() {
            return;
        }
    }
    loop {
        let message = match stream.live.recv().await {
            Ok((seq, event)) => ServerMessage::Event { seq, event },
            // The client subscribes again and catches up from the store.
            Err(RecvError::Lagged(_)) => {
                let _ = outgoing.send(ServerMessage::Lagged).await;
                return;
            }
            Err(RecvError::Closed) => return,
        };
        if outgoing.send(message).await.is_err() {
            return;
        }
    }
}
