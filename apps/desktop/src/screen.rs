//! The screen of a machine or a virtual one, through the daemon that reaches it. Only watched at first: the user takes
//! over the pointer and the keys on purpose.

use std::sync::{Arc, Mutex, PoisonError};

use crucible_client::rfb::{Seen, Session, keysym};
use crucible_client::{ScreenBytes, Screening};
use rune::{ImageCache, Key, KeyEvent, Pixels, SurfaceFit, SurfacePlace, Tx, Waker};

use crate::app::App;
use crate::vms::Home;

mod own;
mod view;

pub use own::OwnScreens;
pub use view::dialog;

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
    fn name(&self) -> &str {
        match self {
            Self::Vm(name) | Self::Host { name, .. } => name,
        }
    }
}

/// What the screen sent so far, shared with the thread that receives it.
#[derive(Default)]
pub struct Live {
    session: Session,
    /// Why it is not shown, once it ended.
    pub ended: Option<String>,
}

pub struct Screen {
    pub home: Home,
    pub shown: Shown,
    pub live: Arc<Mutex<Live>>,
    /// Filled once the daemon's link has started it. Dropping it stops the screen.
    pub screening: Arc<Mutex<Option<Screening>>>,
    pub pixels: Pixels,
    /// Whether the pointer and keys go to the machine.
    pub control: bool,
    /// Where the pointer was last, in the machine's pixels.
    at: (u16, u16),
    held: u8,
}

impl Screen {
    /// A picture that does not change, for the scenes.
    pub fn still(home: Home, shown: Shown, pixels: Pixels) -> Self {
        let (live, screening) = (Arc::default(), Arc::new(Mutex::new(None)));
        Self { home, shown, live, screening, pixels, control: false, at: (0, 0), held: 0 }
    }

    fn take_control(&mut self, tx: &mut Tx) {
        self.control = !self.control;
        if let Some(it) = &*self.screening.lock().unwrap_or_else(PoisonError::into_inner) {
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
        let image = self.pixels.size();
        if image.0 > 0 && size[0] > 0.0 {
            let fit = SurfaceFit::Fit.source_point_clamped(SurfacePlace::default(), size, image, [x, y]);
            if let Some([x, y]) = fit {
                self.at = (x as u16, y as u16);
            }
        }
        if let Some(buttons) = buttons {
            self.held = buttons;
        }
        self.say(|session, at, held| session.pointer(at.0, at.1, held));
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
            flush(&mut live, &self.screening);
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

fn lock(live: &Mutex<Live>) -> std::sync::MutexGuard<'_, Live> {
    live.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the machine is sent now, if the link is there.
fn flush(live: &mut Live, screening: &Mutex<Option<Screening>>) {
    let out = live.session.take_out();
    if let Some(screening) = screening.lock().unwrap_or_else(PoisonError::into_inner).as_ref() {
        screening.send(out);
    }
}

/// Takes what came from the screen, away from the window's thread. Says whether the window must draw again.
pub fn take(
    bytes: ScreenBytes,
    live: &Mutex<Live>,
    screening: &std::sync::Weak<Mutex<Option<Screening>>>,
    show: impl Fn(u32, u32, Vec<u8>),
) -> bool {
    let mut live = lock(live);
    let seen = match bytes {
        ScreenBytes::Start => {
            *live = Live::default();
            return true;
        }
        ScreenBytes::End(said) => {
            live.ended = Some(said.unwrap_or_default());
            return true;
        }
        ScreenBytes::Bytes(bytes) => live.session.feed(&bytes),
    };
    if let Some(screening) = screening.upgrade() {
        flush(&mut live, &screening);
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
        let Some(link) = &self.link else { return };
        let Some(cache) = self.screens.cache.clone() else { return };
        let (live, screening, pixels) = (Arc::default(), Arc::new(Mutex::new(None)), Pixels::new());
        let (shared, weak, target, report) =
            (Arc::clone(&live), Arc::downgrade(&screening), pixels.clone(), link.reporter());
        let sink = move |bytes: ScreenBytes| {
            let show = |width, height, rgba: Vec<u8>| cache.rgba_into(&target, width, height, rgba);
            if take(bytes, &shared, &weak, show) {
                report(crate::link::News::Drawn);
            }
        };
        link.screen(home.as_deref(), shown.clone(), sink);
        self.screen =
            Some(Screen { home, shown, live, screening, pixels, control: false, at: (0, 0), held: 0 });
    }

    /// The link started it.
    pub fn screening(&mut self, shown: &Shown, screening: Screening) {
        let own = self.own_screens.all.iter().map(|it| (&it.shown, &it.screening));
        let all = self.screen.iter().map(|it| (&it.shown, &it.screening)).chain(own);
        let slots =
            all.filter(|it| it.0 == shown).map(|it| it.1.lock().unwrap_or_else(PoisonError::into_inner));
        if let Some(mut slot) = slots.into_iter().find(|it| it.is_none()) {
            screening.hold(false);
            *slot = Some(screening);
        }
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
