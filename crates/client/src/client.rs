//! A client that reconnects. Commands are repeated with their id until the daemon confirmed them; the
//! daemon's receipts make sure each is carried out once. Everything else fails when the connection does.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use crucible_proto::message::Outcome;
use crucible_proto::{
    Broken, Call, Channel, ClientMessage, Command, CommandId, Cookies, Event, Failure, FailureKind, Frame,
    FrameError, Hello, Overview, ProjectId, Reply, ServerMessage, Terminal, TerminalData, TerminalId,
    ThreadId, Time,
};
use tokio::sync::{mpsc, oneshot};

use crate::connection::{ConnectionError, Reader, Writer, greet};
use crate::route::{Lead, Route, Stream};
use crate::transport;

const FIRST_PAUSE: Duration = Duration::from_millis(50);

/// What happened to the connection and to the daemon's state.
#[expect(clippy::large_enum_variant, reason = "each one is handled at once, none are collected")]
#[derive(Clone, Debug, PartialEq)]
pub enum Update {
    /// Reached a daemon of this version. The others follow.
    Met {
        version: String,
        /// From when its program is. Daemons from before this was said do not know.
        built: Option<Time>,
    },
    /// The complete state. Replaces everything received before.
    Snapshot {
        seq: u64,
        overview: Overview,
    },
    /// The daemon cannot use its database and only takes [`Call::RestoreDatabase`].
    Broken(Broken),
    /// Connected again without having missed anything that does not follow now.
    Resumed,
    Event {
        seq: u64,
        event: Event,
    },
    /// All terminals there are now.
    Terminals {
        terminals: Vec<Terminal>,
    },
    /// [`Call::Accounts`] has another answer now.
    AccountsChanged,
    /// The connection was lost before this was answered, or there was none. Comes before what says that it is lost, or
    /// is there again. Commands are never among these, as they are sent again.
    Unanswered {
        call: Box<Call>,
        /// Without a connection it never went out, so nothing came of it.
        sent: bool,
    },
    Disconnected {
        reason: String,
    },
}

/// Gets what a terminal shows, in order. The connection waits until it returns, so that nothing piles up.
pub type Sink = Box<dyn FnMut(TerminalData) + Send>;

/// What comes from the screen of a virtual machine or a tab of a browser.
#[derive(Debug, PartialEq, Eq)]
pub enum ScreenBytes {
    /// A new session begins, also after the connection was lost: what came before no longer counts.
    Start,
    Bytes(Vec<u8>),
    /// The screen went away, or could not be reached, in the daemon's words if it said some.
    End(Option<String>),
}

pub type ScreenSink = Box<dyn FnMut(ScreenBytes) + Send>;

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

enum Order {
    Ask(Box<Ask>),
    Watch {
        channel: u32,
        id: TerminalId,
        sink: Sink,
    },
    Send {
        channel: u32,
        data: TerminalData,
    },
    Unwatch {
        channel: u32,
    },
    Screen {
        channel: u32,
        /// What starts it, also again after the connection was lost.
        call: Box<Call>,
        sink: ScreenSink,
    },
    SendScreen {
        channel: u32,
        bytes: Vec<u8>,
    },
    Unscreen {
        channel: u32,
    },
    HoldScreen {
        channel: u32,
        held: bool,
    },
    /// Tries again at once, not only after the pause.
    Retry,
}

/// A terminal that is shown, until this is dropped.
pub struct Watching {
    channel: u32,
    orders: mpsc::UnboundedSender<Order>,
}

impl Watching {
    /// Lost without a connection. Typing into nothing must not run later.
    pub fn send(&self, data: TerminalData) {
        let _ = self.orders.send(Order::Send { channel: self.channel, data });
    }
}

impl Drop for Watching {
    fn drop(&mut self) {
        let _ = self.orders.send(Order::Unwatch { channel: self.channel });
    }
}

/// The screen of a virtual machine that is shown, until this is dropped.
pub struct Screening {
    channel: u32,
    orders: mpsc::UnboundedSender<Order>,
}

impl Screening {
    /// Lost without a connection, like typing into a terminal.
    pub fn send(&self, bytes: Vec<u8>) {
        if !bytes.is_empty() {
            let _ = self.orders.send(Order::SendScreen { channel: self.channel, bytes });
        }
    }

    /// Whether the user has its mouse and keyboard, so that agents leave it alone.
    pub fn hold(&self, held: bool) {
        let _ = self.orders.send(Order::HoldScreen { channel: self.channel, held });
    }
}

impl Drop for Screening {
    fn drop(&mut self) {
        let _ = self.orders.send(Order::Unscreen { channel: self.channel });
    }
}

/// Cheap to clone. The connection ends when the last clone is dropped.
#[derive(Clone)]
pub struct Client {
    orders: mpsc::UnboundedSender<Order>,
    channels: Arc<AtomicU32>,
}

impl Client {
    /// Connects in the background and keeps trying. Must be called inside a Tokio runtime.
    pub fn start(route: impl Into<Route>, program: &str) -> (Self, mpsc::UnboundedReceiver<Update>) {
        let (orders, inbox) = mpsc::unbounded_channel();
        let (updates, outbox) = mpsc::unbounded_channel();
        let task = Task {
            route: route.into(),
            hello: Hello::new(program, env!("CARGO_PKG_VERSION")),
            orders: inbox,
            updates,
            waiting: BTreeMap::new(),
            shown: BTreeMap::new(),
            screens: BTreeMap::new(),
            held: BTreeSet::new(),
            next: 0,
            seq: None,
        };
        tokio::spawn(task.run());
        (Self { orders, channels: Arc::new(AtomicU32::new(Channel::CONTROL.0 + 1)) }, outbox)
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
        self.orders.send(Order::Ask(Box::new(Ask { call, reply }))).map_err(|_| ClientError::Disconnected)?;
        answer.await.map_err(|_| ClientError::Disconnected)?
    }

    /// Connects again at once, if the connection is lost: the daemon may be back sooner than it would be tried again.
    pub fn retry(&self) {
        let _ = self.orders.send(Order::Retry);
    }

    /// Shows a terminal, also again after the connection was lost. `sink` first gets
    /// [`TerminalData::Start`], and whenever something was missed.
    pub fn watch(&self, id: TerminalId, sink: impl FnMut(TerminalData) + Send + 'static) -> Watching {
        let channel = self.channels.fetch_add(1, Ordering::Relaxed);
        let _ = self.orders.send(Order::Watch { channel, id, sink: Box::new(sink) });
        Watching { channel, orders: self.orders.clone() }
    }

    /// Shows the screen of a virtual machine, byte for byte as VNC sends it. Begins again with
    /// [`ScreenBytes::Start`] after the connection was lost.
    pub fn screen(&self, vm: &str, sink: impl FnMut(ScreenBytes) + Send + 'static) -> Screening {
        let channel = self.channels.fetch_add(1, Ordering::Relaxed);
        let call = Call::WatchScreen { vm: vm.to_owned(), channel };
        let _ = self.orders.send(Order::Screen { channel, call: Box::new(call), sink: Box::new(sink) });
        Screening { channel, orders: self.orders.clone() }
    }

    /// The same for a machine the daemon looks after over SSH, or for one of its virtual machines.
    pub fn machine_screen(
        &self,
        machine: &str,
        vm: Option<&str>,
        sink: impl FnMut(ScreenBytes) + Send + 'static,
    ) -> Screening {
        let channel = self.channels.fetch_add(1, Ordering::Relaxed);
        let call =
            Call::WatchMachineScreen { machine: machine.to_owned(), vm: vm.map(str::to_owned), channel };
        let _ = self.orders.send(Order::Screen { channel, call: Box::new(call), sink: Box::new(sink) });
        Screening { channel, orders: self.orders.clone() }
    }

    /// The same for the desktop of either over RDP, where a server listens on `port` for the machine itself. Whoever
    /// calls this signs in to it.
    pub fn desktop(
        &self,
        machine: &str,
        vm: Option<&str>,
        port: u16,
        sink: impl FnMut(ScreenBytes) + Send + 'static,
    ) -> Screening {
        let channel = self.channels.fetch_add(1, Ordering::Relaxed);
        let (machine, vm) = (machine.to_owned(), vm.map(str::to_owned));
        let call = Call::WatchDesktop { machine, vm, port, channel };
        let _ = self.orders.send(Order::Screen { channel, call: Box::new(call), sink: Box::new(sink) });
        Screening { channel, orders: self.orders.clone() }
    }

    /// Shows a tab of the browser of `project`, each frame a [`crucible_proto::BrowserSeen`]; what is sent is a
    /// [`crucible_proto::BrowserInput`]. Begins again with [`ScreenBytes::Start`] after the connection was lost.
    pub fn browser(
        &self,
        (project, thread, profile): (Option<ProjectId>, Option<ThreadId>, Option<Cookies>),
        tab: &str,
        (width, height, scale): (u32, u32, f32),
        sink: impl FnMut(ScreenBytes) + Send + 'static,
    ) -> Screening {
        let channel = self.channels.fetch_add(1, Ordering::Relaxed);
        let call = Call::WatchBrowser {
            project,
            thread,
            profile,
            tab: tab.to_owned(),
            channel,
            width,
            height,
            scale,
            answers: true,
        };
        let _ = self.orders.send(Order::Screen { channel, call: Box::new(call), sink: Box::new(sink) });
        Screening { channel, orders: self.orders.clone() }
    }
}

fn unexpected() -> ClientError {
    Failure::new(FailureKind::Internal, "the daemon gave an unexpected answer").into()
}

enum Sent {
    Ask(Box<Ask>),
    Subscription,
    /// Its answer changes nothing: a terminal that is gone just has no output.
    Own,
    /// Its failure ends that screen.
    Screen(u32),
}

struct Shown {
    id: TerminalId,
    sink: Sink,
    size: Option<TerminalData>,
    colors: Option<TerminalData>,
}

struct Task {
    route: Route,
    hello: Hello,
    orders: mpsc::UnboundedReceiver<Order>,
    updates: mpsc::UnboundedSender<Update>,
    /// Sent and not answered yet.
    waiting: BTreeMap<u64, Sent>,
    /// The terminals that are shown, by channel, and the last size and colors they were given.
    shown: BTreeMap<u32, Shown>,
    /// The screens that are shown, by channel.
    screens: BTreeMap<u32, (Box<Call>, ScreenSink)>,
    /// Those that the user holds.
    held: BTreeSet<u32>,
    next: u64,
    /// The last event seen.
    seq: Option<u64>,
}

enum Noted {
    Nothing,
    Show(u32),
    Send(Frame),
    Hide(u32),
    ShowScreen(u32),
    HideScreen(u32),
    HoldScreen(u32, bool),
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
            for (id, sent) in std::mem::take(&mut self.waiting) {
                match sent {
                    Sent::Ask(ask) if matches!(ask.call, Call::Run { .. }) => {
                        self.waiting.insert(id, Sent::Ask(ask));
                    }
                    Sent::Ask(ask) => self.give_up(*ask, true),
                    Sent::Subscription | Sent::Own | Sent::Screen(_) => {}
                }
            }
            if self.updates.send(Update::Disconnected { reason }).is_err() {
                return;
            }
            pause = if self.seq == before { (pause * 2).min(self.route.pause()) } else { FIRST_PAUSE };
            let retry = tokio::time::sleep(pause);
            tokio::pin!(retry);
            loop {
                tokio::select! {
                    () = &mut retry => break,
                    order = self.orders.recv() => match order {
                        Some(Order::Ask(ask)) if matches!(ask.call, Call::Run { .. }) => {
                            self.next += 1;
                            self.waiting.insert(self.next, Sent::Ask(ask));
                        }
                        Some(Order::Ask(ask)) => self.give_up(*ask, false),
                        Some(Order::Retry) => {
                            pause = FIRST_PAUSE;
                            break;
                        }
                        Some(order) => {
                            self.note(order);
                        }
                        None => return,
                    }
                }
            }
        }
    }

    /// Dropping the ask tells whoever waits for the answer that the connection is lost.
    fn give_up(&self, ask: Ask, sent: bool) {
        let _ = self.updates.send(Update::Unanswered { call: Box::new(ask.call), sent });
    }

    /// Serves one connection. Returns `Ok` once nobody needs the client any more.
    async fn connected(&mut self) -> Result<(), ConnectionError> {
        match self.route.clone() {
            Route::Here(endpoint) => self.serve(transport::connect(&endpoint).await?).await,
            Route::Through(program) => self.led(Lead::start(&program).await?).await,
            Route::There(host, known) => self.led(host.lead(&known).await?).await,
        }
    }

    async fn led(&mut self, (mut lead, stream): (Lead, Stream)) -> Result<(), ConnectionError> {
        match self.serve(stream).await {
            Ok(()) => Ok(()),
            // That the stream ended says less than why.
            Err(error) => Err(lead.why().await.map_or(error, |it| std::io::Error::other(it).into())),
        }
    }

    async fn serve<S: tokio::io::AsyncRead + tokio::io::AsyncWrite>(
        &mut self,
        stream: S,
    ) -> Result<(), ConnectionError> {
        let (mut reader, mut writer, theirs, _) = greet(stream, &self.hello, true).await?;
        let _ = self.updates.send(Update::Met { version: theirs.version, built: theirs.built });
        self.subscribe(&mut writer).await?;
        for (id, ask) in &self.waiting {
            if let Sent::Ask(ask) = ask {
                writer.send(&Frame::control(&ClientMessage { id: *id, call: ask.call.clone() })?).await?;
            }
        }
        for channel in self.shown.keys().copied().collect::<Vec<_>>() {
            self.show(channel, &mut writer).await?;
        }
        for channel in self.screens.keys().copied().collect::<Vec<_>>() {
            self.show_screen(channel, &mut writer).await?;
        }
        loop {
            tokio::select! {
                frame = receive(&mut reader) => {
                    let frame = frame?;
                    if frame.channel == Channel::CONTROL {
                        match frame.parse() {
                            Ok(message) => self.receive(message, &mut writer).await?,
                            Err(error) => self.skip(&frame, error)?,
                        }
                    } else if let Some((_, sink)) = self.screens.get_mut(&frame.channel.0) {
                        sink(if frame.payload.is_empty() {
                            ScreenBytes::End(None)
                        } else {
                            ScreenBytes::Bytes(frame.payload)
                        });
                    } else if let Some(shown) = self.shown.get_mut(&frame.channel.0)
                        && let Some(data) = TerminalData::decode(&frame.payload)
                    {
                        (shown.sink)(data);
                    }
                }
                order = self.orders.recv() => match order {
                    Some(Order::Ask(ask)) => {
                        self.next += 1;
                        let message = Frame::control(&ClientMessage { id: self.next, call: ask.call.clone() })?;
                        self.waiting.insert(self.next, Sent::Ask(ask));
                        writer.send(&message).await?;
                    }
                    Some(order) => match self.note(order) {
                        Noted::Show(channel) => self.show(channel, &mut writer).await?,
                        Noted::Send(frame) => writer.send(&frame).await?,
                        Noted::Hide(channel) => self.own(Call::UnwatchTerminal { channel }, &mut writer).await?,
                        Noted::ShowScreen(channel) => self.show_screen(channel, &mut writer).await?,
                        Noted::HideScreen(channel) => self.own(Call::UnwatchScreen { channel }, &mut writer).await?,
                        Noted::HoldScreen(channel, held) => {
                            self.own(Call::HoldScreen { channel, held }, &mut writer).await?;
                        }
                        Noted::Nothing => {}
                    },
                    None => return Ok(()),
                }
            }
        }
    }

    /// Remembers what is shown, so that it can be shown again by the next connection.
    fn note(&mut self, order: Order) -> Noted {
        match order {
            Order::Ask(_) | Order::Retry => Noted::Nothing,
            Order::Watch { channel, id, sink } => {
                self.shown.insert(channel, Shown { id, sink, size: None, colors: None });
                Noted::Show(channel)
            }
            Order::Send { channel, data } => {
                let Some(shown) = self.shown.get_mut(&channel) else { return Noted::Nothing };
                let payload = data.encode();
                match &data {
                    TerminalData::Size { .. } => shown.size = Some(data),
                    TerminalData::Colors { .. } => shown.colors = Some(data),
                    _ => {}
                }
                Noted::Send(Frame { channel: Channel(channel), payload })
            }
            Order::Unwatch { channel } => {
                self.shown.remove(&channel).map_or(Noted::Nothing, |_| Noted::Hide(channel))
            }
            Order::Screen { channel, call, sink } => {
                self.screens.insert(channel, (call, sink));
                Noted::ShowScreen(channel)
            }
            Order::SendScreen { channel, bytes } if self.screens.contains_key(&channel) => {
                Noted::Send(Frame { channel: Channel(channel), payload: bytes })
            }
            Order::SendScreen { .. } => Noted::Nothing,
            Order::HoldScreen { channel, held } if self.screens.contains_key(&channel) => {
                if held {
                    self.held.insert(channel)
                } else {
                    self.held.remove(&channel)
                };
                Noted::HoldScreen(channel, held)
            }
            Order::HoldScreen { .. } => Noted::Nothing,
            Order::Unscreen { channel } => {
                self.held.remove(&channel);
                self.screens.remove(&channel).map_or(Noted::Nothing, |_| Noted::HideScreen(channel))
            }
        }
    }

    async fn show<S: tokio::io::AsyncWrite>(
        &mut self,
        channel: u32,
        writer: &mut Writer<S>,
    ) -> Result<(), ConnectionError> {
        let Some(shown) = self.shown.get(&channel) else { return Ok(()) };
        let known = [&shown.colors, &shown.size].into_iter().flatten().map(TerminalData::encode);
        let frames: Vec<_> = known.map(|payload| Frame { channel: Channel(channel), payload }).collect();
        self.own(Call::WatchTerminal { terminal: shown.id, channel }, writer).await?;
        for frame in &frames {
            writer.send(frame).await?;
        }
        Ok(())
    }

    async fn show_screen<S: tokio::io::AsyncWrite>(
        &mut self,
        channel: u32,
        writer: &mut Writer<S>,
    ) -> Result<(), ConnectionError> {
        let Some((call, sink)) = self.screens.get_mut(&channel) else { return Ok(()) };
        sink(ScreenBytes::Start);
        let call = Call::clone(call);
        self.next += 1;
        self.waiting.insert(self.next, Sent::Screen(channel));
        writer.send(&Frame::control(&ClientMessage { id: self.next, call })?).await?;
        // After a lost connection the daemon does not know any more.
        if self.held.contains(&channel) {
            self.own(Call::HoldScreen { channel, held: true }, writer).await?;
        }
        Ok(())
    }

    async fn own<S: tokio::io::AsyncWrite>(
        &mut self,
        call: Call,
        writer: &mut Writer<S>,
    ) -> Result<(), ConnectionError> {
        self.next += 1;
        self.waiting.insert(self.next, Sent::Own);
        writer.send(&Frame::control(&ClientMessage { id: self.next, call })?).await
    }

    async fn subscribe<S: tokio::io::AsyncWrite>(
        &mut self,
        writer: &mut Writer<S>,
    ) -> Result<(), ConnectionError> {
        self.next += 1;
        self.waiting.insert(self.next, Sent::Subscription);
        let call = Call::Subscribe { after: self.seq };
        writer.send(&Frame::control(&ClientMessage { id: self.next, call })?).await
    }

    /// A newer daemon may say something that this version does not know. Everything else still works, so only the
    /// request it answers fails. Without the state itself, nothing does.
    fn skip(&mut self, frame: &Frame, error: FrameError) -> Result<(), ConnectionError> {
        #[derive(serde::Deserialize)]
        struct Known {
            id: Option<u64>,
            seq: Option<u64>,
        }
        let Ok(Known { id, seq }) = frame.parse() else { return Err(error.into()) };
        match id.and_then(|id| self.waiting.remove(&id)) {
            Some(Sent::Subscription) => return Err(error.into()),
            Some(Sent::Ask(ask)) => {
                let failure = Failure::new(FailureKind::Invalid, format!("not understood: {error}"));
                let _ = ask.reply.send(Err(failure.into()));
            }
            Some(Sent::Own | Sent::Screen(_)) | None => {
                log::warn!("the daemon said something unknown: {error}")
            }
        }
        self.seq = self.seq.max(seq.filter(|_| id.is_none()));
        Ok(())
    }

    async fn receive<S: tokio::io::AsyncWrite>(
        &mut self,
        message: ServerMessage,
        writer: &mut Writer<S>,
    ) -> Result<(), ConnectionError> {
        let update = match message {
            ServerMessage::Response { id, result } => match self.waiting.remove(&id) {
                Some(Sent::Ask(ask)) => {
                    let result = match result {
                        Outcome::Ok(reply) => Ok(reply),
                        Outcome::Err(failure) => Err(failure.into()),
                    };
                    let _ = ask.reply.send(result);
                    return Ok(());
                }
                Some(Sent::Subscription) => match result {
                    Outcome::Ok(Reply::Snapshot { seq, overview }) => {
                        self.seq = Some(seq);
                        Update::Snapshot { seq, overview }
                    }
                    Outcome::Ok(Reply::Broken(broken)) => {
                        // Afterwards it counts from where the copy was made.
                        self.seq = None;
                        Update::Broken(broken)
                    }
                    Outcome::Ok(_) => Update::Resumed,
                    Outcome::Err(failure) => return Err(std::io::Error::other(failure).into()),
                },
                Some(Sent::Screen(channel)) => {
                    if let (Outcome::Err(failure), Some((_, sink))) = (result, self.screens.get_mut(&channel))
                    {
                        sink(ScreenBytes::End(Some(failure.message)));
                    }
                    return Ok(());
                }
                Some(Sent::Own) | None => return Ok(()),
            },
            ServerMessage::Event { seq, event } => {
                if self.seq.is_some_and(|last| seq <= last) {
                    return Ok(());
                }
                self.seq = Some(seq);
                Update::Event { seq, event: *event }
            }
            ServerMessage::Terminals { terminals } => Update::Terminals { terminals },
            ServerMessage::AccountsChanged => Update::AccountsChanged,
            ServerMessage::Lagged => return self.subscribe(writer).await,
        };
        let _ = self.updates.send(update);
        Ok(())
    }
}

async fn receive<S: tokio::io::AsyncRead>(reader: &mut Reader<S>) -> Result<Frame, ConnectionError> {
    match reader.next().await? {
        Some(frame) => Ok(frame),
        None => Err(std::io::Error::from(std::io::ErrorKind::UnexpectedEof).into()),
    }
}
