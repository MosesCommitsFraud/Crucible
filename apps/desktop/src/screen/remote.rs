//! A screen over RDP. The daemon only carries the bytes, and the window signs in and draws what comes. Unlike the plain
//! screen it takes on the size of its window, and the user has the pointer and the keys right away.

use std::sync::{Arc, Mutex, Weak};

use crucible_client::ScreenBytes;
use crucible_proto::machine::Desktop as SignIn;
use crucible_rdp::{Button, Copied, Desktop, Login, Room, Seen};
use rune::{ClipboardContent, ClipboardImage, PhysicalInput, PhysicalKeyCode, Tx};

use super::fetched::Files;
use super::wishes::{Place, Wishes};
use super::{Line, Live, Screen, Shows, lock, send};

/// What a desktop is given before its window is laid out.
const FIRST: Room = Room { width: 1600, height: 900, scale: 100 };
/// A notch of a wheel in RDP, and how far Rune moves a page for one.
const NOTCH: f32 = 120.0;
const MOVED: f32 = 40.0;

/// What the window has of it.
#[derive(Default)]
pub struct Remote {
    pub(super) desktop: Option<Desktop>,
    /// Counts the connections, so that an old one says nothing any more.
    turn: u64,
    /// Something was seen, so signing in works.
    pub drew: bool,
    /// Where it is shown.
    pub place: Option<Place>,
    pub wishes: Wishes,
    /// The files that were copied there last, and those that wait until they are here.
    pub files: Option<Files>,
    pub(super) next: Option<Files>,
    /// Whether it has the keyboard, as far as its window goes.
    pub(super) has_keys: bool,
}

impl Remote {
    pub fn room(&self) -> Option<Room> {
        self.wishes.room(self.place?)
    }

    /// How many pixels of the picture a point shows.
    pub fn pixels(&self) -> f32 {
        self.place.map_or(1.0, |it| self.wishes.pixels(it))
    }
}

/// What becomes of it, for whoever draws.
pub enum Then {
    Show(u32, u32, Vec<u8>),
    /// Somebody copied this there.
    Copied(Copied),
    /// Something else is said above the picture.
    Said,
    /// It is over, and [`Live::ended`] says why.
    Over,
    /// There never was a picture. The plain screen may still have one.
    Never,
}

/// Takes what came for a desktop that `login` signs in to.
pub fn take(
    bytes: ScreenBytes,
    login: &SignIn,
    live: &Arc<Mutex<Live>>,
    line: &Weak<Line>,
    then: &Arc<dyn Fn(Then) + Send + Sync>,
) {
    let mut it = lock(live);
    match bytes {
        ScreenBytes::Bytes(bytes) => {
            if let Some(desktop) = &it.remote.desktop {
                desktop.feed(bytes);
            }
        }
        ScreenBytes::End(said) => {
            it.remote.desktop = None;
            (it.remote.files, it.remote.next) = (None, None);
            it.remote.turn += 1;
            let over = end(&mut it, said);
            drop(it);
            then(over);
        }
        ScreenBytes::Start => {
            it.ended = None;
            it.remote.turn += 1;
            let turn = it.remote.turn;
            let login = Login { user: login.user.clone(), password: login.password.clone() };
            let (weak, to, then) = (Arc::downgrade(live), line.clone(), Arc::clone(then));
            let say = move |bytes| {
                if let Some(line) = to.upgrade() {
                    send(&line, bytes);
                }
            };
            let show = move |seen| {
                let Some(live) = weak.upgrade() else { return };
                let mut it = lock(&live);
                if it.remote.turn != turn {
                    return;
                }
                let what = match seen {
                    Seen::Picture { width, height, rgba } => {
                        it.remote.drew = true;
                        Then::Show(width, height, rgba)
                    }
                    Seen::Copied(copied) => {
                        if !copied.files.is_empty() && it.remote.done(true) {
                            it.remote.fetch();
                        }
                        Then::Copied(copied)
                    }
                    Seen::Files(offer) => {
                        if it.remote.offered(offer) {
                            it.remote.fetch();
                        }
                        Then::Said
                    }
                    Seen::Fetched(bytes) => {
                        it.remote.came(bytes);
                        Then::Said
                    }
                    Seen::NotFetched(why) => {
                        eprintln!("copied files did not come: {why}");
                        if it.remote.done(false) {
                            it.remote.fetch();
                        }
                        Then::Said
                    }
                    Seen::Ended(why) => {
                        it.remote.desktop = None;
                        (it.remote.files, it.remote.next) = (None, None);
                        end(&mut it, why)
                    }
                };
                drop(it);
                then(what);
            };
            match Desktop::start(&login, it.remote.room().unwrap_or(FIRST), say, show) {
                Ok(desktop) => {
                    it.remote.wishes.tell(&desktop);
                    it.remote.desktop = Some(desktop);
                }
                Err(error) => it.ended = Some(error.to_string()),
            }
        }
    }
}

fn end(live: &mut Live, why: Option<String>) -> Then {
    if !live.remote.drew {
        let why = why.unwrap_or_default();
        eprintln!("no desktop over RDP: {why}");
        live.no_rdp = Some(why);
        return Then::Never;
    }
    live.ended = Some(why.unwrap_or_default());
    Then::Over
}

/// Puts on the clipboard here what was copied there.
pub fn put(copied: Copied, tx: &mut Tx) {
    if !copied.files.is_empty() {
        return tx.copy_rich(ClipboardContent::new(copied.text).with_files(copied.files));
    }
    match copied.png.and_then(ClipboardImage::from_png) {
        Some(image) => tx.copy_rich(ClipboardContent::new(copied.text).with_image(image)),
        None => tx.copy(copied.text),
    }
}

/// The desktop got the keyboard of its window, or lost it.
pub fn hold_keys<S: Shows>(state: &mut S, has: bool, tx: &mut Tx) {
    let wanted = state.screen().is_some_and(|it| {
        let remote = &mut lock(&it.live).remote;
        remote.has_keys = has;
        remote.wishes.keys
    });
    tx.set_inhibit_shortcuts(has && wanted);
}

/// Ctrl+Alt+Home gives the keyboard back, as in the client that Windows has. Without it, nobody could leave by keys.
pub fn is_way_out(input: &PhysicalInput) -> bool {
    matches!(input, PhysicalInput::Key { key: PhysicalKeyCode::Home, mods, pressed: true, .. } if mods.ctrl && mods.alt)
}

/// Offers there what is on the clipboard here. The user looks at the desktop from now on, so whatever was copied before
/// may be pasted there.
pub fn offer<S: Shows>(state: &mut S, tx: &mut Tx) {
    if !state.screen().is_some_and(|it| lock(&it.live).remote.desktop.is_some()) {
        return;
    }
    tx.read_clipboard(|state: &mut S, content, _| {
        let png = content.image().map(|it| it.png().into());
        let copied = Copied { text: content.text().to_owned(), png, files: content.files().to_vec() };
        if let Some(screen) = state.screen() {
            screen.with_desktop(|it, _| it.offer(copied));
        }
    });
}

impl Screen {
    fn with_desktop(&self, what: impl FnOnce(&Desktop, (u16, u16))) {
        if let Some(desktop) = &lock(&self.live).remote.desktop {
            what(desktop, self.at);
        }
    }

    /// The room for the picture, in points, where each is `scale` pixels wide.
    pub(super) fn make_room(&mut self, width: f32, height: f32, scale: f32) {
        let place = Place { size: [width, height], pixels: scale };
        let mut live = lock(&self.live);
        let Some(room) = live.remote.wishes.room(place) else { return };
        live.remote.place = Some(place);
        if let Some(desktop) = &live.remote.desktop {
            desktop.fit(room);
        }
    }

    pub(super) fn point_there(&mut self, x: f32, y: f32, size: [f32; 2]) {
        self.place(x, y, size);
        self.with_desktop(|it, at| it.pointer(at.0, at.1));
    }

    pub(super) fn hold_there(&mut self, down: bool) {
        self.with_desktop(|it, _| it.button(Button::Left, down));
    }

    pub(super) fn click_there(&mut self, button: Button) {
        self.with_desktop(|it, _| {
            it.button(button, true);
            it.button(button, false);
        });
    }

    pub(super) fn scroll_there(&mut self, dx: f32, dy: f32) {
        let units = |it: f32| (it / MOVED * NOTCH).round().clamp(-1200.0, 1200.0) as i16;
        self.with_desktop(|it, _| {
            for (amount, sideways) in [(units(dy), false), (-units(dx), true)] {
                if amount != 0 {
                    it.wheel(amount, sideways);
                }
            }
        });
    }

    /// Whether the other computer takes the key.
    pub(super) fn press_there(&mut self, input: &PhysicalInput) -> bool {
        match input {
            PhysicalInput::Key { key, pressed, .. } => {
                let Some(code) = scancode(*key) else { return false };
                self.with_desktop(|it, _| it.key(code, *pressed));
                true
            }
            PhysicalInput::FocusLost => {
                self.with_desktop(|it, _| it.release());
                false
            }
            PhysicalInput::Modifiers(_) => false,
        }
    }

    pub(super) fn secure_there(&mut self) {
        let held = [0x1d, 0x38, 0xe053];
        self.with_desktop(|it, _| {
            held.iter().for_each(|key| it.key(*key, true));
            held.iter().rev().for_each(|key| it.key(*key, false));
        });
    }
}

/// The number that a keyboard of a PC has for a key, with `0xe000` for the ones that were added later.
fn scancode(key: PhysicalKeyCode) -> Option<u16> {
    use PhysicalKeyCode as K;
    Some(match key {
        K::Escape => 0x01,
        K::Digit1 => 0x02,
        K::Digit2 => 0x03,
        K::Digit3 => 0x04,
        K::Digit4 => 0x05,
        K::Digit5 => 0x06,
        K::Digit6 => 0x07,
        K::Digit7 => 0x08,
        K::Digit8 => 0x09,
        K::Digit9 => 0x0a,
        K::Digit0 => 0x0b,
        K::Minus => 0x0c,
        K::Equal => 0x0d,
        K::Backspace => 0x0e,
        K::Tab => 0x0f,
        K::KeyQ => 0x10,
        K::KeyW => 0x11,
        K::KeyE => 0x12,
        K::KeyR => 0x13,
        K::KeyT => 0x14,
        K::KeyY => 0x15,
        K::KeyU => 0x16,
        K::KeyI => 0x17,
        K::KeyO => 0x18,
        K::KeyP => 0x19,
        K::BracketLeft => 0x1a,
        K::BracketRight => 0x1b,
        K::Enter => 0x1c,
        K::ControlLeft => 0x1d,
        K::KeyA => 0x1e,
        K::KeyS => 0x1f,
        K::KeyD => 0x20,
        K::KeyF => 0x21,
        K::KeyG => 0x22,
        K::KeyH => 0x23,
        K::KeyJ => 0x24,
        K::KeyK => 0x25,
        K::KeyL => 0x26,
        K::Semicolon => 0x27,
        K::Quote => 0x28,
        K::Backquote => 0x29,
        K::ShiftLeft => 0x2a,
        K::Backslash => 0x2b,
        K::KeyZ => 0x2c,
        K::KeyX => 0x2d,
        K::KeyC => 0x2e,
        K::KeyV => 0x2f,
        K::KeyB => 0x30,
        K::KeyN => 0x31,
        K::KeyM => 0x32,
        K::Comma => 0x33,
        K::Period => 0x34,
        K::Slash => 0x35,
        K::ShiftRight => 0x36,
        K::NumpadMultiply => 0x37,
        K::AltLeft => 0x38,
        K::Space => 0x39,
        K::CapsLock => 0x3a,
        K::F1 => 0x3b,
        K::F2 => 0x3c,
        K::F3 => 0x3d,
        K::F4 => 0x3e,
        K::F5 => 0x3f,
        K::F6 => 0x40,
        K::F7 => 0x41,
        K::F8 => 0x42,
        K::F9 => 0x43,
        K::F10 => 0x44,
        K::NumLock => 0x45,
        K::ScrollLock => 0x46,
        K::Numpad7 => 0x47,
        K::Numpad8 => 0x48,
        K::Numpad9 => 0x49,
        K::NumpadSubtract => 0x4a,
        K::Numpad4 => 0x4b,
        K::Numpad5 => 0x4c,
        K::Numpad6 => 0x4d,
        K::NumpadAdd => 0x4e,
        K::Numpad1 => 0x4f,
        K::Numpad2 => 0x50,
        K::Numpad3 => 0x51,
        K::Numpad0 => 0x52,
        K::NumpadDecimal => 0x53,
        K::IntlBackslash => 0x56,
        K::F11 => 0x57,
        K::F12 => 0x58,
        K::NumpadEnter => 0xe01c,
        K::ControlRight => 0xe01d,
        K::NumpadDivide => 0xe035,
        K::PrintScreen => 0xe037,
        K::AltRight => 0xe038,
        K::Home => 0xe047,
        K::ArrowUp => 0xe048,
        K::PageUp => 0xe049,
        K::ArrowLeft => 0xe04b,
        K::ArrowRight => 0xe04d,
        K::End => 0xe04f,
        K::ArrowDown => 0xe050,
        K::PageDown => 0xe051,
        K::Insert => 0xe052,
        K::Delete => 0xe053,
        K::SuperLeft => 0xe05b,
        K::SuperRight => 0xe05c,
        K::ContextMenu => 0xe05d,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::Duration;

    use super::*;

    #[test]
    fn keys_go_by_their_place() {
        use PhysicalKeyCode as K;
        // The one between shift and Z only some keyboards have, and the right Alt writes signs there.
        let codes = [K::KeyZ, K::IntlBackslash, K::AltRight, K::Delete, K::AudioVolumeUp].map(scancode);
        assert_eq!(codes, [Some(0x2c), Some(0x56), Some(0xe038), Some(0xe053), None]);
    }

    #[test]
    fn a_desktop_without_a_picture_leaves_it_to_the_plain_screen() {
        let live: Arc<Mutex<Live>> = Arc::default();
        let line: Arc<Line> = Arc::default();
        let (told, heard) = mpsc::channel();
        let told = Mutex::new(told);
        let then: Arc<dyn Fn(Then) + Send + Sync> = Arc::new(move |it| {
            let _ = told.lock().unwrap().send(matches!(it, Then::Never));
        });
        let login = SignIn { user: "bob".into(), password: "word".into(), port: 3389 };
        let hear = |bytes| take(bytes, &login, &live, &Arc::downgrade(&line), &then);
        hear(ScreenBytes::Start);
        assert!(lock(&live).remote.desktop.is_some());
        hear(ScreenBytes::End(None));
        assert_eq!(heard.recv_timeout(Duration::from_secs(20)), Ok(true));
        assert!(lock(&live).no_rdp.is_some(), "it is said beside the plain screen");
        // Once there was one, it is said that it is gone. The first connection has nothing to add.
        lock(&live).remote.drew = true;
        hear(ScreenBytes::Start);
        hear(ScreenBytes::End(Some("gone".into())));
        assert_eq!(heard.recv_timeout(Duration::from_secs(20)), Ok(false));
        assert_eq!(lock(&live).ended.as_deref(), Some("gone"));
        assert!(heard.recv_timeout(Duration::from_millis(500)).is_err());
    }
}
