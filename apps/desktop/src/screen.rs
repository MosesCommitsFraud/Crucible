//! The screen of a virtual machine, through the daemon of its computer. Only watched at first: the user takes over
//! the pointer and the keys on purpose.

use std::sync::{Arc, Mutex, PoisonError};

use crucible_client::rfb::{Seen, Session, keysym};
use crucible_client::{ScreenBytes, Screening};
use crucible_kit::{Look, button};
use crucible_theme::font;
use rune::{
    El, ImageCache, Key, KeyEvent, Pixels, SurfaceFit, SurfacePlace, Tx, Waker, col, row, spacer, text,
};
use rune_kit::Dialog;

use crate::app::App;
use crate::vms::Home;

/// What the screen sent so far, shared with the thread that receives it.
#[derive(Default)]
pub struct Live {
    session: Session,
    pub name: String,
    /// Why it is not shown, once it ended.
    pub ended: Option<String>,
}

pub struct Screen {
    pub home: Home,
    pub vm: String,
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
    pub fn still(home: Home, vm: &str, name: &str, pixels: Pixels) -> Self {
        let live = Live { name: name.to_owned(), ..Live::default() };
        let (live, screening) = (Arc::new(Mutex::new(live)), Arc::new(Mutex::new(None)));
        Self { home, vm: vm.to_owned(), live, screening, pixels, control: false, at: (0, 0), held: 0 }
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
        match it {
            Seen::Size { name, .. } if !name.is_empty() => live.name = name,
            Seen::Refused(said) => live.ended = Some(said),
            _ => {}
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
    pub fn open_screen(&mut self, home: Home, vm: String) {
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
        link.screen(home.as_deref(), &vm, sink);
        self.screen = Some(Screen { home, vm, live, screening, pixels, control: false, at: (0, 0), held: 0 });
    }

    /// The link started it.
    pub fn screening(&mut self, vm: &str, screening: Screening) {
        if let Some(screen) = self.screen.as_ref().filter(|it| it.vm == vm) {
            *screen.screening.lock().unwrap_or_else(PoisonError::into_inner) = Some(screening);
        }
    }

    fn close_screen(&mut self) {
        self.screen = None;
    }

    fn take_control(&mut self, tx: &mut Tx) {
        if let Some(screen) = &mut self.screen {
            screen.control = !screen.control;
            if screen.control {
                tx.focus("screen", true);
            }
        }
    }

    /// Sends the pointer, where the picture shows it on the element.
    fn point_on_screen(&mut self, x: f32, y: f32, size: [f32; 2], buttons: Option<u8>) {
        let Some(screen) = self.screen.as_mut().filter(|it| it.control) else { return };
        let image = screen.pixels.size();
        if image.0 > 0 && size[0] > 0.0 {
            let fit = SurfaceFit::Fit.source_point_clamped(SurfacePlace::default(), size, image, [x, y]);
            if let Some([x, y]) = fit {
                screen.at = (x as u16, y as u16);
            }
        }
        if let Some(buttons) = buttons {
            screen.held = buttons;
        }
        let mut live = lock(&screen.live);
        live.session.pointer(screen.at.0, screen.at.1, screen.held);
        flush(&mut live, &screen.screening);
    }

    /// A press of a mouse button and its release, where the pointer is.
    fn click_screen(&mut self, button: u8) {
        let Some(screen) = self.screen.as_mut().filter(|it| it.control) else { return };
        let mut live = lock(&screen.live);
        live.session.pointer(screen.at.0, screen.at.1, screen.held | button);
        live.session.pointer(screen.at.0, screen.at.1, screen.held);
        flush(&mut live, &screen.screening);
    }

    fn type_on_screen(&mut self, key: &KeyEvent) -> bool {
        let Some(screen) = self.screen.as_mut().filter(|it| it.control) else { return false };
        let Some(pressed) = keys(key) else { return false };
        let mut live = lock(&screen.live);
        for (symbol, down) in pressed {
            live.session.key(symbol, down);
        }
        flush(&mut live, &screen.screening);
        true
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

pub fn dialog(app: &App, look: &Look, layer: &mut Vec<El>) {
    let Some(screen) = &app.screen else { return };
    let (theme, texts) = (&look.theme, look.texts);
    let live = lock(&screen.live);
    let place = screen.home.as_deref().unwrap_or(texts.this_machine);
    let title = format!("{}: {} ({place})", texts.vm_screen, screen.vm);
    let picture = match &live.ended {
        Some(said) => {
            let said = if said.is_empty() {
                texts.vm_screen_gone.to_owned()
            } else {
                format!("{}: {said}", texts.vm_screen_gone)
            };
            text(said).key("ended").font(font::UI).color(theme.muted).wrap()
        }
        None if screen.pixels.size().0 == 0 => {
            text(texts.vm_screen_connecting).key("connecting").font(font::UI).color(theme.muted)
        }
        None => {
            let shown = rune::el()
                .key("screen")
                .w_full()
                .h(560.0)
                .pixels_fit(&screen.pixels, SurfaceFit::Fit)
                .role("image")
                .label(title.clone());
            if screen.control {
                shown
                    .border(2.0, theme.accent)
                    .focusable(true)
                    .on_pointer_move_local(|app: &mut App, at: rune::PointerEvent, _: &mut Tx| {
                        app.point_on_screen(at.x, at.y, [at.w, at.h], None);
                    })
                    .on_pressing_change(|app: &mut App, down: bool, _: &mut Tx| {
                        app.point_on_screen(-1.0, -1.0, [0.0, 0.0], Some(u8::from(down)))
                    })
                    .on_secondary_press(|app: &mut App, _, _: &mut Tx| app.click_screen(4))
                    .on_key(|app: &mut App, key: &KeyEvent, _: &mut Tx| app.type_on_screen(key))
            } else {
                shown
            }
        }
    };
    let control = if screen.control { texts.vm_give_control } else { texts.vm_take_control };
    let running = live.ended.is_none() && screen.pixels.size().0 > 0;
    let buttons = row()
        .key("buttons")
        .w_full()
        .gap(8.0)
        .center_y()
        .child(
            text(if screen.control { texts.vm_control_taken.to_owned() } else { live.name.clone() })
                .key("name")
                .font(font::SMALL)
                .color(if screen.control { theme.accent } else { theme.muted })
                .truncate()
                .shrink(),
        )
        .child(spacer())
        .child(button(look, texts.close, false, true, App::close_screen).key("close"))
        .child(button(look, control, !screen.control, running, App::take_control).key("control"));
    Dialog::new("screen", &title)
        .layer_margin(crucible_theme::size::DIALOG_MARGIN)
        .open(true)
        .width(960.0)
        .fit()
        .body_padded(true)
        .on_close(App::close_screen)
        .child(col().w_full().gap(12.0).child(picture).child(buttons))
        .build(&theme.kit, layer);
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
        assert_eq!(lock(&live).name, "builder");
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
