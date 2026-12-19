//! One client. Reading and writing are separate, so a slow reader never keeps its own commands waiting.

use std::path::PathBuf;

use crucible_client::connection::{ConnectionError, greet};
use crucible_client::transport::Server;
use crucible_proto::message::Outcome;
use crucible_proto::{Call, ClientMessage, Failure, FailureKind, Frame, Hello, Reply, ServerMessage};
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::mpsc;

use crate::engine::{Engine, Subscription};
use crate::logfile;

/// Messages waiting for a slow client before its requests have to wait too.
const OUTGOING: usize = 256;

pub async fn serve(stream: Server, engine: Engine, log: PathBuf) -> Result<(), ConnectionError> {
    let hello = Hello::new("crucibled", env!("CARGO_PKG_VERSION"));
    let (mut reader, mut writer, client, _) = greet(stream, &hello, false).await?;
    log::info!("{} {} connected", client.program, client.version);
    let (outgoing, mut queue) = mpsc::channel::<ServerMessage>(OUTGOING);
    let mut writing = tokio::spawn(async move {
        while let Some(message) = queue.recv().await {
            writer.send(&Frame::control(&message)?).await?;
        }
        Ok(())
    });
    let mut subscription: Option<tokio::task::JoinHandle<()>> = None;
    let result = loop {
        let frame = tokio::select! {
            frame = reader.next() => frame,
            written = &mut writing => break written.unwrap_or(Ok(())),
        };
        let message: ClientMessage = match frame {
            Ok(Some(frame)) => match frame.parse() {
                Ok(message) => message,
                Err(error) => {
                    // A newer client may ask for something this version does not know. Tell it, if it
                    // can be told which request failed.
                    let Some(id) = request_id(&frame) else { break Err(error.into()) };
                    let failure = Failure::new(FailureKind::Invalid, error.to_string());
                    let _ =
                        outgoing.send(ServerMessage::Response { id, result: Outcome::Err(failure) }).await;
                    continue;
                }
            },
            Ok(None) => break Ok(()),
            Err(error) => break Err(error),
        };
        let id = message.id;
        let result = match message.call {
            Call::Subscribe { after } => match engine.subscribe(after).await {
                Ok((reply, stream)) => {
                    if let Some(old) = subscription.take() {
                        old.abort();
                    }
                    let _ = outgoing.send(ServerMessage::Response { id, result: Outcome::Ok(reply) }).await;
                    subscription = Some(tokio::spawn(forward(stream, outgoing.clone())));
                    continue;
                }
                Err(failure) => Err(failure),
            },
            Call::Run { command, body } => engine.run(command, body).await,
            Call::Conversation { thread } => engine.conversation(thread).await,
            Call::Accounts => engine.accounts().await,
            Call::Status => engine.status().await,
            Call::Logs { lines } => match logfile::tail(&log, lines as usize) {
                Ok(lines) => Ok(Reply::Logs { lines }),
                Err(error) => Err(Failure::new(FailureKind::Internal, error.to_string())),
            },
            Call::Shutdown => {
                let _ = outgoing
                    .send(ServerMessage::Response { id, result: Outcome::Ok(Reply::ShuttingDown) })
                    .await;
                drop(outgoing);
                if let Some(subscription) = subscription.take() {
                    subscription.abort();
                }
                let _ = (&mut writing).await;
                engine.shut_down().await;
                return Ok(());
            }
        };
        if result.is_err() && engine.has_stopped() {
            // Not an answer: the client repeats its command to the next daemon.
            break Ok(());
        }
        let result = match result {
            Ok(reply) => Outcome::Ok(reply),
            Err(failure) => Outcome::Err(failure),
        };
        if outgoing.send(ServerMessage::Response { id, result }).await.is_err() {
            break Ok(());
        }
    };
    if let Some(subscription) = subscription {
        subscription.abort();
    }
    writing.abort();
    result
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
