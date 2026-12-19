//! A client that reconnects. Commands are repeated with their id until the daemon confirmed them; the
//! daemon's receipts make sure each is carried out once. Everything else fails when the connection does.

use std::collections::BTreeMap;
use std::time::Duration;

use crucible_proto::message::Outcome;
use crucible_proto::{
    Call, ClientMessage, Command, CommandId, Event, Failure, FailureKind, Frame, Hello, Overview, Reply,
    ServerMessage,
};
use tokio::sync::{mpsc, oneshot};

use crate::connection::{ConnectionError, Reader, Writer, greet};
use crate::{Profile, transport};

const FIRST_PAUSE: Duration = Duration::from_millis(50);
const LONGEST_PAUSE: Duration = Duration::from_secs(2);

/// What happened to the connection and to the daemon's state.
#[expect(clippy::large_enum_variant, reason = "each one is handled at once, none are collected")]
#[derive(Clone, Debug, PartialEq)]
pub enum Update {
    /// The complete state. Replaces everything received before.
    Snapshot {
        seq: u64,
        overview: Overview,
    },
    /// Connected again without having missed anything that does not follow now.
    Resumed,
    Event {
        seq: u64,
        event: Event,
    },
    Disconnected {
        reason: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ClientError {
    #[error(transparent)]
    Refused(#[from] Failure),
    #[error("the connection to the daemon was lost")]
    Disconnected,
}

impl From<ClientError> for Failure {
    fn from(error: ClientError) -> Self {
        match error {
            ClientError::Refused(failure) => failure,
            ClientError::Disconnected => Self::new(FailureKind::Internal, error.to_string()),
        }
    }
}

struct Ask {
    call: Call,
    reply: oneshot::Sender<Result<Reply, ClientError>>,
}

/// Cheap to clone. The connection ends when the last clone is dropped.
#[derive(Clone)]
pub struct Client {
    asks: mpsc::UnboundedSender<Ask>,
}

impl Client {
    /// Connects in the background and keeps trying. Must be called inside a Tokio runtime.
    pub fn start(profile: &Profile, program: &str) -> (Self, mpsc::UnboundedReceiver<Update>) {
        let (asks, inbox) = mpsc::unbounded_channel();
        let (updates, outbox) = mpsc::unbounded_channel();
        let task = Task {
            endpoint: profile.endpoint(),
            hello: Hello::new(program, env!("CARGO_PKG_VERSION")),
            asks: inbox,
            updates,
            waiting: BTreeMap::new(),
            next: 0,
            seq: None,
        };
        tokio::spawn(task.run());
        (Self { asks }, outbox)
    }

    /// Carries out a command once, however often the connection breaks meanwhile.
    pub async fn run(&self, body: Command) -> Result<u64, ClientError> {
        match self.call(Call::Run { command: CommandId::new(), body }).await? {
            Reply::Accepted { seq } => Ok(seq),
            _ => Err(unexpected()),
        }
    }

    pub async fn call(&self, call: Call) -> Result<Reply, ClientError> {
        let (reply, answer) = oneshot::channel();
        self.asks.send(Ask { call, reply }).map_err(|_| ClientError::Disconnected)?;
        answer.await.map_err(|_| ClientError::Disconnected)?
    }
}

fn unexpected() -> ClientError {
    Failure::new(FailureKind::Internal, "the daemon gave an unexpected answer").into()
}

struct Task {
    endpoint: std::path::PathBuf,
    hello: Hello,
    asks: mpsc::UnboundedReceiver<Ask>,
    updates: mpsc::UnboundedSender<Update>,
    /// Sent and not answered yet. An entry without `Ask` is our own subscription.
    waiting: BTreeMap<u64, Option<Ask>>,
    next: u64,
    /// The last event seen.
    seq: Option<u64>,
}

impl Task {
    async fn run(mut self) {
        let mut pause = FIRST_PAUSE;
        loop {
            let before = self.seq;
            let reason = match self.connected().await {
                Ok(()) => return,
                Err(error) => error.to_string(),
            };
            self.waiting.retain(|_, ask| matches!(ask, Some(Ask { call: Call::Run { .. }, .. })));
            if self.updates.send(Update::Disconnected { reason }).is_err() {
                return;
            }
            pause = if self.seq == before { (pause * 2).min(LONGEST_PAUSE) } else { FIRST_PAUSE };
            let retry = tokio::time::sleep(pause);
            tokio::pin!(retry);
            loop {
                tokio::select! {
                    () = &mut retry => break,
                    ask = self.asks.recv() => match ask {
                        Some(ask) if matches!(ask.call, Call::Run { .. }) => {
                            self.next += 1;
                            self.waiting.insert(self.next, Some(ask));
                        }
                        // Dropping the ask reports the lost connection.
                        Some(_) => {}
                        None => return,
                    }
                }
            }
        }
    }

    /// Serves one connection. Returns `Ok` once nobody needs the client any more.
    async fn connected(&mut self) -> Result<(), ConnectionError> {
        let stream = transport::connect(&self.endpoint).await?;
        let (mut reader, mut writer, ..) = greet(stream, &self.hello, true).await?;
        self.subscribe(&mut writer).await?;
        for (id, ask) in &self.waiting {
            if let Some(ask) = ask {
                writer.send(&Frame::control(&ClientMessage { id: *id, call: ask.call.clone() })?).await?;
            }
        }
        loop {
            tokio::select! {
                message = receive(&mut reader) => self.receive(message?, &mut writer).await?,
                ask = self.asks.recv() => {
                    let Some(ask) = ask else { return Ok(()) };
                    self.next += 1;
                    let message = Frame::control(&ClientMessage { id: self.next, call: ask.call.clone() })?;
                    self.waiting.insert(self.next, Some(ask));
                    writer.send(&message).await?;
                }
            }
        }
    }

    async fn subscribe<S: tokio::io::AsyncWrite>(
        &mut self,
        writer: &mut Writer<S>,
    ) -> Result<(), ConnectionError> {
        self.next += 1;
        self.waiting.insert(self.next, None);
        let call = Call::Subscribe { after: self.seq };
        writer.send(&Frame::control(&ClientMessage { id: self.next, call })?).await
    }

    async fn receive<S: tokio::io::AsyncWrite>(
        &mut self,
        message: ServerMessage,
        writer: &mut Writer<S>,
    ) -> Result<(), ConnectionError> {
        let update = match message {
            ServerMessage::Response { id, result } => match self.waiting.remove(&id) {
                Some(Some(ask)) => {
                    let result = match result {
                        Outcome::Ok(reply) => Ok(reply),
                        Outcome::Err(failure) => Err(failure.into()),
                    };
                    let _ = ask.reply.send(result);
                    return Ok(());
                }
                Some(None) => match result {
                    Outcome::Ok(Reply::Snapshot { seq, overview }) => {
                        self.seq = Some(seq);
                        Update::Snapshot { seq, overview }
                    }
                    Outcome::Ok(_) => Update::Resumed,
                    Outcome::Err(failure) => return Err(std::io::Error::other(failure).into()),
                },
                None => return Ok(()),
            },
            ServerMessage::Event { seq, event } => {
                if self.seq.is_some_and(|last| seq <= last) {
                    return Ok(());
                }
                self.seq = Some(seq);
                Update::Event { seq, event }
            }
            ServerMessage::Lagged => return self.subscribe(writer).await,
        };
        let _ = self.updates.send(update);
        Ok(())
    }
}

async fn receive<S: tokio::io::AsyncRead>(reader: &mut Reader<S>) -> Result<ServerMessage, ConnectionError> {
    match reader.next().await? {
        Some(frame) => Ok(frame.parse()?),
        None => Err(std::io::Error::from(std::io::ErrorKind::UnexpectedEof).into()),
    }
}
