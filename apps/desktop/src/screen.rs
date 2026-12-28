//! The screen of a machine or a virtual one, through the daemon that reaches it. Only watched at first: the user takes
//! over the pointer and the keys on purpose.

use std::sync::{Arc, Mutex, PoisonError};

use crucible_client::rfb::{Seen, Session, keysym};
use crucible_client::{ScreenBytes, Screening};
use crucible_proto::Failure;
use crucible_proto::machine::Desktop;
use rune::{ImageCache, Key, KeyEvent, Pixels, SurfaceFit, SurfacePlace, Tx, Waker};

use self::remote::{Remote, Then};
use crate::app::App;
use crate::link::News;
use crate::vms::Home;

mod fetched;
mod own;
mod remote;
mod view;
mod wishes;

pub use fetched::tidy;
pub use own::OwnScreens;
pub use remote::{offer, put};
pub use view::dialog;
pub use wishes::{Wishes, group_of};

/// The picture of the screen, which gets the keys.
const PICTURE: &str = "machine-picture";

/// Whose screen it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shown {
    /// Of a virtual machine that runs on the computer itself.
    Vm(String),
    /// Of a machine that the computer looks after, or of one of its virtual ones. `name` is what the user calls it.
    Host { machine: String, vm: Option<String>, name: String },
}

impl Shown {
    pub fn name(&self) -> &str {
        match self {
            Self::Vm(name) | Self::Host { name, .. } => name,
        }
    }

    /// Tells it apart from all others, also once the user calls it something else.
    fn key(&self, home: &Home) -> String {
        let home = home.as_deref().unwrap_or_default();
        match self {
            Self::Vm(name) => format!("{home}|vm|{name}"),
            Self::Host { machine, vm, .. } => {
                format!("{home}|host|{machine}|{}", vm.as_deref().unwrap_or_default())
            }
        }
    }
}

/// What the link says of a screen that it opens.
pub enum Heard {
    /// It is one over RDP, and this is how to sign in. Said before anything else.
    Desktop(Desktop),
    /// The password for it could not be read.
    NoPassword(Failure),
    Bytes(ScreenBytes),
}

/// The way to a screen. What is said before the link has started it waits.
#[derive(Default)]
pub struct Way {
    screening: Option<Screening>,
    early: Vec<Vec<u8>>,
}

pub type Line = Mutex<Way>;

/// What the screen sent so far, shared with the thread that receives it.
#[derive(Default)]
pub struct Live {
    session: Session,
    /// The same if it comes over RDP.
    remote: Remote,
    /// Whether it does.
    pub is_remote: bool,
    /// Why it is not shown, once it ended.
    pub ended: Option<String>,
    /// Why it does not come over RDP, although somebody could sign in there.
    pub no_rdp: Option<String>,
}

pub struct Screen {
    pub home: Home,
    pub shown: Shown,
    pub live: Arc<Mutex<Live>>,
    /// Filled once the daemon's link has started it. Dropping it stops the screen.
    pub line: Arc<Line>,
    pub pixels: Pixels,
    /// Whether the pointer and keys go to the machine.
    pub control: bool,
    /// Where the pointer was last, in the machine's pixels.
    at: (u16, u16),
    held: u8,
    /// The desktop was given the keyboard once in this window.
    had_keys: bool,
}

impl Screen {
    /// A picture that does not change, for the scenes.
    pub fn still(home: Home, shown: Shown, pixels: Pixels) -> Self {
        Self::new(home, shown, Arc::default(), Arc::default(), pixels)
    }

    /// The same for a desktop over RDP.
    pub fn still_remote(home: Home, shown: Shown, pixels: Pixels) -> Self {
        let it = Self::still(home, shown, pixels);
        lock(&it.live).is_remote = true;
        it
    }

    /// The same after files were copied there.
    pub fn with_files(self, files: usize, bytes: u64) -> Self {
        lock(&self.live).remote.offered(Some(crucible_rdp::Offer { files, bytes, is_sure: true }));
        self
    }

    /// The same after nobody could sign in over RDP.
    pub fn without_rdp(self, why: &str) -> Self {
        lock(&self.live).no_rdp = Some(why.to_owned());
        self
    }

    fn new(home: Home, shown: Shown, live: Arc<Mutex<Live>>, line: Arc<Line>, pixels: Pixels) -> Self {
        Self { home, shown, live, line, pixels, control: false, at: (0, 0), held: 0, had_keys: false }
    }

    /// The same one, for whoever connects it again.
    fn again(&self) -> Self {
        let (live, line) = (Arc::clone(&self.live), Arc::clone(&self.line));
        Self::new(self.home.clone(), self.shown.clone(), live, line, self.pixels.clone())
    }

    fn take_control(&mut self, tx: &mut Tx) {
        self.control = !self.control;
        if let Some(it) = &way(&self.line).screening {
            it.hold(self.control);
        }
        if self.control {
            tx.focus_when_shown(PICTURE, false);
        }
    }

    /// Sends the pointer, where the picture shows it on the element.
    fn point(&mut self, x: f32, y: f32, size: [f32; 2], buttons: Option<u8>) {
        if !self.control {
            return;
        }
        self.place(x, y, size);
        if let Some(buttons) = buttons {
            self.held = buttons;
        }
        self.say(|session, at, held| session.pointer(at.0, at.1, held));
    }

    /// Notes where the pointer is, in pixels of the picture.
    fn place(&mut self, x: f32, y: f32, size: [f32; 2]) {
        let image = self.pixels.size();
        if image.0 > 0 && size[0] > 0.0 {
            let fit = SurfaceFit::Fit.source_point_clamped(SurfacePlace::default(), size, image, [x, y]);
            if let Some([x, y]) = fit {
                self.at = (x as u16, y as u16);
            }
        }
    }

    /// A press of a mouse button and its release, where the pointer is.
    fn click(&mut self, button: u8) {
        self.say(|session, at, held| {
            session.pointer(at.0, at.1, held | button);
            session.pointer(at.0, at.1, held);
        });
    }

    /// What no window gets to see, since the system itself takes it.
    fn press_ctrl_alt_del(&mut self) {
        self.secure_there();
        let held = [0xffe3, 0xffe9, 0xffff];
        self.say(|session, _, _| {
            held.iter().for_each(|it| session.key(*it, true));
            held.iter().rev().for_each(|it| session.key(*it, false));
        });
    }

    /// Whether the machine takes the key.
    fn press(&mut self, key: &KeyEvent) -> bool {
        let Some(pressed) = keys(key).filter(|_| self.control) else { return false };
        self.say(|session, _, _| pressed.iter().for_each(|(symbol, down)| session.key(*symbol, *down)));
        true
    }

    /// Tells the machine something, with where the pointer is and what it holds. Only the user in control may.
    fn say(&self, what: impl FnOnce(&mut Session, (u16, u16), u8)) {
        if self.control {
            let mut live = lock(&self.live);
            what(&mut live.session, self.at, self.held);
            flush(&mut live, &self.line);
        }
    }
}

/// A window that shows a screen.
pub trait Shows: 'static {
    fn screen(&mut self) -> Option<&mut Screen>;
}

impl Shows for App {
    fn screen(&mut self) -> Option<&mut Screen> {
        self.screen.as_mut()
    }
}

/// The cache that turns pixels into pictures, once the window gave a waker.
#[derive(Default)]
pub struct Screens {
    cache: Option<Arc<ImageCache>>,
}

impl Screens {
    pub fn start(&mut self, waker: Waker) {
        self.cache = Some(Arc::new(ImageCache::new(waker)));
    }
}

fn lock<T>(live: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    live.lock().unwrap_or_else(PoisonError::into_inner)
}

fn way(line: &Line) -> std::sync::MutexGuard<'_, Way> {
    line.lock().unwrap_or_else(PoisonError::into_inner)
}

fn send(line: &Line, bytes: Vec<u8>) {
    let mut way = way(line);
    match &way.screening {
        Some(it) => it.send(bytes),
        None => way.early.push(bytes),
    }
}

/// What the machine is sent now.
fn flush(live: &mut Live, line: &Line) {
    send(line, live.session.take_out());
}

/// Takes what came from the screen, away from the window's thread. Says whether the window must draw again.
pub fn take(
    bytes: ScreenBytes,
    live: &Mutex<Live>,
    line: &std::sync::Weak<Line>,
    show: impl Fn(u32, u32, Vec<u8>),
) -> bool {
    let mut live = lock(live);
    let seen = match bytes {
        ScreenBytes::Start => {
            (live.session, live.ended) = (Session::default(), None);
            return true;
        }
        ScreenBytes::End(said) => {
            live.ended = Some(said.unwrap_or_default());
            return true;
        }
        ScreenBytes::Bytes(bytes) => live.session.feed(&bytes),
    };
    if let Some(line) = line.upgrade() {
        flush(&mut live, &line);
    }
    let mut draw = false;
    for it in seen {
        if let Seen::Refused(said) = it {
            live.ended = Some(said);
        }
        draw = true;
    }
    if draw && live.ended.is_none() {
        let (width, height) = live.session.size();
        show(width.into(), height.into(), live.session.pixels().to_vec());
    }
    draw
}

impl App {
    /// Whether an agent does something on this screen right now.
    fn agent_uses(&self, home: &Home, shown: &Shown) -> bool {
        let Shown::Host { machine, vm, .. } = shown else { return false };
        self.host(home, machine).is_some_and(|it| it.agent_uses.contains(vm))
    }

    /// What a screen is called, with the computer that reaches it if that is another one.
    fn name_of_screen(&self, home: &Home, shown: &Shown) -> String {
        let name = shown.name();
        if home.is_some() { format!("{name} ({})", self.name_of(home)) } else { name.to_owned() }
    }

    pub fn open_screen(&mut self, home: Home, shown: Shown) {
        if self.show_own_screen(&home, &shown) {
            return;
        }
        let screen = Screen::new(home, shown, Arc::default(), Arc::default(), Pixels::new());
        lock(&screen.live).remote.wishes = self.settings.screens;
        if self.reach_screen(&screen, false) {
            // It would lie on the picture.
            self.hosts.shown = false;
            self.screen = Some(screen);
        }
    }

    /// Has the link open it. `plain` is without RDP. False if there is no link.
    fn reach_screen(&self, screen: &Screen, plain: bool) -> bool {
        let (Some(link), Some(cache)) = (&self.link, self.screens.cache.clone()) else { return false };
        let (live, line) = (Arc::clone(&screen.live), Arc::downgrade(&screen.line));
        let (pixels, report) = (screen.pixels.clone(), Arc::new(link.reporter()));
        let (home, shown) = (screen.home.clone(), screen.shown.clone());
        let then: Arc<dyn Fn(Then) + Send + Sync> = {
            let (cache, pixels, report) = (Arc::clone(&cache), pixels.clone(), Arc::clone(&report));
            Arc::new(move |it| match it {
                Then::Show(width, height, rgba) => {
                    cache.rgba_into(&pixels, width, height, rgba);
                    report(News::Drawn);
                }
                Then::Copied(copied) => report(News::Copied(copied)),
                Then::Over | Then::Said => report(News::Drawn),
                Then::Never => report(News::NoDesktop(home.clone(), shown.clone())),
            })
        };
        let (mut login, texts) = (None, self.texts(self.language.as_deref()));
        let sink = move |heard| match (heard, &login) {
            (Heard::Desktop(it), _) => {
                lock(&live).is_remote = true;
                login = Some(it);
            }
            (Heard::NoPassword(it), _) => lock(&live).no_rdp = Some(crate::reason::said(&it, texts)),
            (Heard::Bytes(bytes), Some(login)) => remote::take(bytes, login, &live, &line, &then),
            (Heard::Bytes(bytes), None) => {
                let show = |width, height, rgba: Vec<u8>| cache.rgba_into(&pixels, width, height, rgba);
                if take(bytes, &live, &line, show) {
                    report(News::Drawn);
                }
            }
        };
        link.screen(screen.home.as_deref(), screen.shown.clone(), plain, sink);
        true
    }

    /// Nobody could sign in there over RDP, or nothing was shown. The same window goes on with the plain screen.
    pub fn no_desktop(&mut self, home: &Home, shown: &Shown) {
        let own = self.own_screens.all.iter().map(|it| it.screen());
        let all = self.screen.iter().map(|it| it.again()).chain(own);
        for screen in all.filter(|it| it.home == *home && it.shown == *shown).collect::<Vec<_>>() {
            let mut live = lock(&screen.live);
            if live.is_remote && !live.remote.drew {
                *live = Live { no_rdp: live.no_rdp.take(), ..Live::default() };
                drop(live);
                *way(&screen.line) = Way::default();
                self.reach_screen(&screen, true);
            }
        }
    }

    /// The link started it.
    pub fn screening(&mut self, shown: &Shown, screening: Screening) {
        let own = self.own_screens.all.iter().map(|it| (&it.shown, &it.live, &it.line));
        let mut all = self.screen.iter().map(|it| (&it.shown, &it.live, &it.line)).chain(own);
        let Some((_, live, line)) = all.find(|it| it.0 == shown && way(it.2).screening.is_none()) else {
            return;
        };
        // A Windows has only one desktop, so nobody else gets anything from its screen meanwhile.
        let alone = matches!(shown, Shown::Host { vm: Some(_), .. }) && lock(live).is_remote;
        screening.hold(alone);
        let mut way = way(line);
        way.early.drain(..).for_each(|it| screening.send(it));
        way.screening = Some(screening);
    }

    fn close_screen(&mut self) {
        self.screen = None;
    }
}

/// What the machine gets for a key: the modifiers that are held around it, each pressed and let go again.
fn keys(event: &KeyEvent) -> Option<Vec<(u32, bool)>> {
    let named = |key: &Key| {
        Some(match key {
            Key::Enter => 0xff0d,
            Key::Backspace => 0xff08,
            Key::Delete => 0xffff,
            Key::Tab => 0xff09,
            Key::Escape => 0xff1b,
            Key::Left => 0xff51,
            Key::Up => 0xff52,
            Key::Right => 0xff53,
            Key::Down => 0xff54,
            Key::Home => 0xff50,
            Key::End => 0xff57,
            Key::PageUp => 0xff55,
            Key::PageDown => 0xff56,
            Key::Insert => 0xff63,
            Key::Function(number @ 1..=12) => 0xffbd + u32::from(*number),
            Key::Command(character) => keysym(*character),
            _ => return None,
        })
    };
    let mods = event.mods;
    let mut held = Vec::new();
    if let Key::Text(written) = &event.key {
        // Shift is already in the characters.
        let mut all = Vec::new();
        for character in written.chars() {
            all.extend([(keysym(character), true), (keysym(character), false)]);
        }
        return Some(all);
    }
    let key = named(&event.key)?;
    for (on, symbol) in [(mods.ctrl, 0xffe3), (mods.alt, 0xffe9), (mods.shift, 0xffe1), (mods.logo, 0xffeb)] {
        if on {
            held.push(symbol);
        }
    }
    let mut all: Vec<(u32, bool)> = held.iter().map(|it| (*it, true)).collect();
    all.extend([(key, true), (key, false)]);
    all.extend(held.iter().rev().map(|it| (*it, false)));
    Some(all)
}

#[cfg(test)]
mod tests {
    use rune::Mods;

    use super::*;

    #[test]
    fn a_picture_is_shown_once_it_is_whole_and_an_end_is_said() {
        let live = Mutex::new(Live::default());
        let nobody = std::sync::Weak::new();
        let shown = std::cell::RefCell::new(Vec::new());
        let show = |width, height, rgba: Vec<u8>| shown.borrow_mut().push((width, height, rgba.len()));
        assert!(take(ScreenBytes::Start, &live, &nobody, show));
        assert!(!take(ScreenBytes::Bytes(b"RFB 003.008\n".to_vec()), &live, &nobody, show));
        take(ScreenBytes::Bytes(vec![1, 1, 0, 0, 0, 0]), &live, &nobody, show);
        let mut init = vec![0, 2, 0, 1];
        init.extend_from_slice(&[0; 16]);
        init.extend_from_slice(&[0, 0, 0, 7]);
        init.extend_from_slice(b"builder");
        assert!(take(ScreenBytes::Bytes(init), &live, &nobody, show));
        assert_eq!(shown.borrow().last(), Some(&(2, 1, 8)));
        assert!(take(ScreenBytes::End(Some("gone".into())), &live, &nobody, show));
        assert_eq!(lock(&live).ended.as_deref(), Some("gone"));
    }

    #[test]
    fn keys_are_pressed_with_what_is_held_and_let_go() {
        let typed = KeyEvent { key: Key::Text("aB".into()), mods: Mods::default() };
        assert_eq!(keys(&typed), Some(vec![(0x61, true), (0x61, false), (0x42, true), (0x42, false)]));
        let copy =
            KeyEvent { key: Key::Command('c'), mods: Mods { ctrl: true, cmd: true, ..Mods::default() } };
        let copy = keys(&copy).unwrap();
        assert_eq!(copy, [(0xffe3, true), (0x63, true), (0x63, false), (0xffe3, false)]);
        let f5 = KeyEvent { key: Key::Function(5), mods: Mods::default() };
        assert_eq!(keys(&f5), Some(vec![(0xffc2, true), (0xffc2, false)]));
        assert_eq!(keys(&KeyEvent { key: Key::CapsLock, mods: Mods::default() }), None);
    }
}
