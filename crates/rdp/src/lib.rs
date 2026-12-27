//! The desktop of another computer over RDP. Whoever starts it carries the bytes, so nothing here knows where the
//! computer is: Crucible's daemon reaches it through SSH, which has made sure that it is the right one.

use std::net::{Ipv4Addr, TcpListener};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use ironrdp_client::config::{Config, ConfigBuilder, Destination};
use ironrdp_client::output_channel::{OutputEventReceiver, output_channel};
use ironrdp_client::rdp::{RdpClient, RdpInputEvent, RdpInputSender, RdpOutputEvent};
use ironrdp_input::{Database, MouseButton, MousePosition, Operation, Scancode, WheelRotations};
use ironrdp_pdu::rdp::capability_sets::MajorPlatformType;
use ironrdp_tls::CertificateValidation;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::{mpsc, watch};

pub use copied::Copied;
use copied::{Ends, Shelf};
pub use files::Offer;

mod copied;
mod files;
mod sound;

/// How many events may wait for whoever shows the desktop. Pictures do not count, only the newest is kept.
const WAITING: usize = 256;
/// What RDP allows for the edge of a desktop. The width is also even.
const EDGES: std::ops::RangeInclusive<u16> = 200..=8192;
const SCALES: std::ops::RangeInclusive<u32> = 100..=500;
/// How long the room for the desktop has to stay the same before it is asked for another size, which takes a moment.
const SETTLED: Duration = Duration::from_millis(250);
/// Servers decide by the build of Windows what a client can do. This one stands for all that the library knows.
const BUILD: u32 = 22_631;

/// Who signs in.
#[derive(Clone, PartialEq, Eq)]
pub struct Login {
    pub user: String,
    pub password: String,
}

impl std::fmt::Debug for Login {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Login").field("user", &self.user).finish_non_exhaustive()
    }
}

/// How large a desktop is to be, in pixels, and how many percent of their usual size things have on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Room {
    pub width: u16,
    pub height: u16,
    pub scale: u32,
}

/// What the desktop showed.
#[derive(Debug, PartialEq, Eq)]
pub enum Seen {
    /// All of it, four bytes for each pixel in red, green, blue and alpha.
    Picture { width: u32, height: u32, rgba: Vec<u8> },
    /// Somebody copied this there.
    Copied(Copied),
    /// Somebody copied files there, which can be fetched with [`Desktop::fetch`], or they are gone again.
    Files(Option<Offer>),
    /// So many bytes of them are here. [`Seen::Copied`] says when all are.
    Fetched(u64),
    /// They could not be fetched.
    NotFetched(String),
    /// It is over. Why, unless it was asked to end.
    Ended(Option<String>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Middle,
    Right,
}

/// A desktop that is shown, until this is dropped.
pub struct Desktop {
    input: RdpInputSender,
    bytes: mpsc::UnboundedSender<Vec<u8>>,
    /// What is held down, so that it can be let go again.
    held: Mutex<Database>,
    room: watch::Sender<Room>,
    shelf: Shelf,
    came: mpsc::UnboundedSender<Seen>,
    is_muted: Arc<AtomicBool>,
}

impl Desktop {
    /// Signs in on a thread of its own. `send` gets the bytes for the other computer, `show` what is seen.
    pub fn start(
        login: &Login,
        room: Room,
        send: impl Fn(Vec<u8>) + Send + 'static,
        show: impl FnMut(Seen) + Send + 'static,
    ) -> anyhow::Result<Self> {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
        // The library only speaks through a socket. This one takes a single connection, from here.
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        listener.set_nonblocking(true)?;
        let room = sized(room);
        let is_muted = Arc::default();
        let config = config(login, room, listener.local_addr()?.port(), &is_muted)?;
        let (events, seen) = output_channel(WAITING);
        let client = RdpClient::new(config, events).with_desktop_updates();
        let input = client.input_sender();
        let (shelf, (came, copied)) = (Shelf::default(), mpsc::unbounded_channel());
        let ends = Ends { shelf: shelf.clone(), to: input.clone(), came: came.clone() };
        let client = client.with_cliprdr_backend_factory(Box::new(ends));
        let (bytes, taken) = mpsc::unbounded_channel();
        let ((room, rooms), sizes) = (watch::channel(room), input.clone());
        let (began, first) = watch::channel(None);
        std::thread::Builder::new().name("rdp".into()).spawn(move || {
            runtime.block_on(async {
                let run = async {
                    tokio::join!(
                        client.run(),
                        carry(listener, taken, send),
                        watch(seen, copied, began, show)
                    );
                };
                tokio::select! { () = run => {}, () = follow(rooms, first, &sizes) => {} }
            });
        })?;
        Ok(Self { input, bytes, held: Mutex::new(Database::new()), room, shelf, came, is_muted })
    }

    /// What the other computer sent.
    pub fn feed(&self, bytes: Vec<u8>) {
        let _ = self.bytes.send(bytes);
    }

    fn say(&self, what: impl IntoIterator<Item = Operation>) {
        let events = self.held.lock().unwrap_or_else(PoisonError::into_inner).apply(what);
        self.post(RdpInputEvent::FastPath(events));
    }

    fn post(&self, event: RdpInputEvent) {
        // Full only while the connection stands still. What is typed then must not arrive much later.
        if let Err(error) = self.input.try_send(event) {
            log::debug!("the remote desktop did not take an input: {error}");
        }
    }

    /// A key by its place on the keyboard, so that every shortcut means there what it means here.
    pub fn key(&self, scancode: u16, down: bool) {
        let key = Scancode::from_u16(scancode);
        self.say([if down { Operation::KeyPressed(key) } else { Operation::KeyReleased(key) }]);
    }

    pub fn pointer(&self, x: u16, y: u16) {
        self.say([Operation::MouseMove(MousePosition { x, y })]);
    }

    pub fn button(&self, button: Button, down: bool) {
        let button = match button {
            Button::Left => MouseButton::Left,
            Button::Middle => MouseButton::Middle,
            Button::Right => MouseButton::Right,
        };
        self.say([if down {
            Operation::MouseButtonPressed(button)
        } else {
            Operation::MouseButtonReleased(button)
        }]);
    }

    /// Up or right with a positive amount. A notch of a wheel is 120.
    pub fn wheel(&self, amount: i16, sideways: bool) {
        self.say([Operation::WheelRotations(WheelRotations {
            is_vertical: !sideways,
            rotation_units: amount,
        })]);
    }

    /// Lets go of everything, for when the keyboard goes elsewhere.
    pub fn release(&self) {
        let events = self.held.lock().unwrap_or_else(PoisonError::into_inner).release_all();
        self.post(RdpInputEvent::FastPath(events));
    }

    /// Offers there what is on the clipboard here. The same again does nothing.
    pub fn offer(&self, copied: Copied) {
        self.shelf.offer(copied, &self.input);
    }

    /// Fetches the files of the last [`Seen::Files`] into this folder, which must not be there yet. It is gone again if that
    /// fails or is stopped.
    pub fn fetch(&self, into: PathBuf) {
        self.shelf.fetch(into, &self.input, &self.came);
    }

    pub fn stop_fetching(&self) {
        self.shelf.stop();
    }

    /// Whether nothing is heard of what is played there.
    pub fn mute(&self, is_muted: bool) {
        self.is_muted.store(is_muted, Ordering::Relaxed);
    }

    /// Whether what is copied stays where it was copied.
    pub fn keep_apart(&self, is_apart: bool) {
        self.shelf.keep_apart(is_apart);
    }

    /// Makes the desktop fit in there, once that stays the same for a moment.
    pub fn fit(&self, room: Room) {
        let room = sized(room);
        self.room.send_if_modified(|it| std::mem::replace(it, room) != room);
    }
}

impl Drop for Desktop {
    fn drop(&mut self) {
        self.input.request_close();
    }
}

fn sized(room: Room) -> Room {
    let within = |it: u16| it.clamp(*EDGES.start(), *EDGES.end());
    let scale = room.scale.clamp(*SCALES.start(), *SCALES.end());
    Room { width: within(room.width) & !1, height: within(room.height), scale }
}

/// Asks for another size once there is a picture. Some servers begin with one of their own, and only take ours then. What
/// is there already is never asked for: nothing would answer, and the library gives up after a while.
async fn follow(
    mut rooms: watch::Receiver<Room>,
    mut first: watch::Receiver<Option<(u16, u16)>>,
    sizes: &RdpInputSender,
) {
    let mut scaled = rooms.borrow().scale;
    let Ok(mut has) = first.wait_for(Option::is_some).await.map(|it| *it) else { return };
    loop {
        while tokio::time::timeout(SETTLED, rooms.changed()).await.is_ok_and(|it| it.is_ok()) {}
        let Room { width, height, scale } = *rooms.borrow_and_update();
        // Another scale alone would be the same size again, so the desktop gets a little narrower or wider with it.
        let width = if scale != scaled && has == Some((width, height)) { width - 2 } else { width };
        if has != Some((width, height)) {
            (has, scaled) = (Some((width, height)), scale);
            let size = RdpInputEvent::Resize { width, height, scale_factor: scale, physical_size: None };
            let _ = sizes.try_send(size);
        }
        if rooms.changed().await.is_err() {
            return std::future::pending().await;
        }
    }
}

/// The keyboard that the user has, as Windows numbers them, or none for the one that is set there.
fn keyboard() -> u32 {
    #[cfg(windows)]
    {
        let first = windows_registry::CURRENT_USER.open(r"Keyboard Layout\Preload");
        let first = first.and_then(|it| it.get_string("1")).unwrap_or_default();
        u32::from_str_radix(&first, 16).unwrap_or(0)
    }
    #[cfg(not(windows))]
    0
}

fn config(login: &Login, room: Room, port: u16, is_muted: &Arc<AtomicBool>) -> anyhow::Result<Config> {
    let (fixed, dynamic) = (Arc::clone(is_muted), Arc::clone(is_muted));
    ConfigBuilder::new()
        .with_destination(Destination::from_parts(Ipv4Addr::LOCALHOST.to_string(), port))
        .with_username(&login.user)
        .with_password(&login.password)
        .with_autologon(true)
        .with_client_name("Crucible")
        .with_client_build(BUILD)
        .with_client_dir("C:\\Windows\\System32\\mstscax.dll")
        .with_platform(MajorPlatformType::WINDOWS)
        .with_keyboard_layout(keyboard())
        .with_desktop_width(room.width)
        .with_desktop_height(room.height)
        .with_desktop_scale_factor(room.scale)
        // Such computers sign their certificate themselves, and Windows makes a new one twice a year. That this is the
        // right computer is known from its SSH key.
        .with_certificate_validation(CertificateValidation::DangerouslyAcceptInvalidCertificate)
        .with_pointer_software_rendering(true)
        .with_static_channel(move |_| Some(sound::fixed(&fixed)))
        // Windows only sends sound to who also takes this channel. Nothing of this computer is shared there.
        .with_rdpdr(true)
        .with_dvc(move |_| Some(sound::dynamic(&dynamic)))
        .build()
}

/// Between the socket of the library and whoever carries the bytes.
async fn carry(listener: TcpListener, mut taken: mpsc::UnboundedReceiver<Vec<u8>>, send: impl Fn(Vec<u8>)) {
    let Ok(listener) = tokio::net::TcpListener::from_std(listener) else { return };
    let Ok((mut socket, _)) = listener.accept().await else { return };
    drop(listener);
    let _ = socket.set_nodelay(true);
    let (mut from, mut to) = socket.split();
    let mut buffer = vec![0; 64 * 1024];
    loop {
        tokio::select! {
            read = from.read(&mut buffer) => match read {
                Ok(count @ 1..) => send(buffer[..count].to_vec()),
                _ => return,
            },
            bytes = taken.recv() => match bytes {
                Some(bytes) if to.write_all(&bytes).await.is_ok() => {}
                _ => return,
            },
        }
    }
}

async fn watch(
    mut events: OutputEventReceiver,
    mut copied: mpsc::UnboundedReceiver<Seen>,
    began: watch::Sender<Option<(u16, u16)>>,
    mut show: impl FnMut(Seen),
) {
    let mut canvas = Canvas::default();
    loop {
        let first = tokio::select! {
            it = events.recv() => it,
            Some(it) = copied.recv() => {
                show(it);
                continue;
            }
        };
        let Some(first) = first else { break };
        let mut next = Some(first);
        // Everything that is there already becomes one picture.
        while let Some(event) = next {
            match event {
                RdpOutputEvent::Image { buffer, width, height } => {
                    let (width, height) = (width.get().into(), height.get().into());
                    canvas.draw((width, height), (0, 0, width), &buffer);
                }
                RdpOutputEvent::DesktopUpdate(update) => {
                    let (at, size) = (update.region(), (update.width().get(), update.height().get()));
                    let wide = usize::from(at.right - at.left) + 1;
                    let at = (at.left.into(), at.top.into(), wide);
                    canvas.draw((size.0.into(), size.1.into()), at, update.buffer());
                }
                RdpOutputEvent::ConnectionFailure(error) => return show(Seen::Ended(Some(why(&error)))),
                RdpOutputEvent::Terminated(Ok(_)) => return show(Seen::Ended(None)),
                RdpOutputEvent::Terminated(Err(error)) => return show(Seen::Ended(Some(why(&error)))),
                _ => {}
            }
            next = tokio::select! { biased; it = events.recv() => it, () = std::future::ready(()) => None };
        }
        if let Some(picture) = canvas.taken() {
            began.send_if_modified(|it| {
                let is_first = it.is_none();
                it.get_or_insert((canvas.size.0 as u16, canvas.size.1 as u16));
                is_first
            });
            show(picture);
        }
    }
    show(Seen::Ended(None));
}

/// What is on the desktop now.
#[derive(Default)]
struct Canvas {
    size: (usize, usize),
    rgba: Vec<u8>,
    changed: bool,
}

impl Canvas {
    /// Puts pixels there, in rows of `wide`, each as `0x00RRGGBB`.
    fn draw(&mut self, size: (usize, usize), (left, top, wide): (usize, usize, usize), pixels: &[u32]) {
        if self.size != size {
            (self.size, self.rgba) = (size, [0, 0, 0, 255].repeat(size.0 * size.1));
        }
        let rows = self.rgba.chunks_exact_mut(size.0.max(1) * 4).skip(top);
        for (row, from) in rows.zip(pixels.chunks_exact(wide.max(1))) {
            let Some(row) = row.get_mut(left * 4..(left + wide) * 4) else { return };
            for (to, from) in row.as_chunks_mut::<4>().0.iter_mut().zip(from) {
                *to = (from << 8 | 0xff).to_be_bytes();
            }
        }
        self.changed = true;
    }

    fn taken(&mut self) -> Option<Seen> {
        let (width, height) = (self.size.0 as u32, self.size.1 as u32);
        std::mem::take(&mut self.changed).then(|| Seen::Picture { width, height, rgba: self.rgba.clone() })
    }
}

/// The error with all that led to it, since the outermost only says in which step it happened.
fn why(error: &dyn std::error::Error) -> String {
    let mut said = error.to_string();
    let mut next = error.source();
    while let Some(it) = next {
        let more = it.to_string();
        if !said.contains(&more) {
            said = format!("{said}: {more}");
        }
        next = it.source();
    }
    said
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_are_put_into_the_picture() {
        let mut canvas = Canvas::default();
        canvas.draw((3, 2), (0, 0, 3), &[0; 6]);
        canvas.draw((3, 2), (1, 1, 2), &[0x0011_2233, 0x0044_5566]);
        let rgba = [[0, 0, 0, 255].repeat(4), vec![0x11, 0x22, 0x33, 255, 0x44, 0x55, 0x66, 255]].concat();
        assert_eq!(canvas.taken(), Some(Seen::Picture { width: 3, height: 2, rgba }));
        assert_eq!(canvas.taken(), None, "nothing changed since");
        // One that does not fit is left out rather than put elsewhere.
        canvas.draw((3, 2), (2, 0, 2), &[1, 1]);
        canvas.draw((1, 1), (0, 0, 1), &[0x00ff_ffff]);
        assert_eq!(canvas.taken(), Some(Seen::Picture { width: 1, height: 1, rgba: vec![255; 4] }));
    }

    #[test]
    fn a_desktop_has_a_size_that_servers_take() {
        let room = |width, height, scale| Room { width, height, scale };
        assert_eq!(sized(room(1601, 901, 150)), room(1600, 901, 150));
        assert_eq!(sized(room(10, 9000, 0)), room(200, 8192, 100));
    }

    #[test]
    fn a_password_is_not_written_down() {
        let login = Login { user: "bob".into(), password: "s3cret".into() };
        assert!(!format!("{login:?}").contains("s3cret"));
    }

    #[test]
    fn a_server_that_hangs_up_ends_the_desktop() {
        let (told, heard) = std::sync::mpsc::channel();
        let (said, sent) = std::sync::mpsc::channel();
        let login = Login { user: "bob".into(), password: "s3cret".into() };
        let send = move |bytes: Vec<u8>| drop(said.send(bytes));
        let desktop = Desktop::start(&login, Room { width: 800, height: 600, scale: 100 }, send, move |it| {
            drop(told.send(it))
        })
        .unwrap();
        let patience = std::time::Duration::from_secs(20);
        // A connection request in a TPKT, which asks for more than the old way to sign in.
        assert_eq!(sent.recv_timeout(patience).unwrap()[0], 3);
        desktop.feed(b"SSH-2.0-OpenSSH_9.9\r\n".to_vec());
        assert!(matches!(heard.recv_timeout(patience), Ok(Seen::Ended(Some(_)))));
    }
}
