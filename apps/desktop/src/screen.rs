//! The screen of a machine or a virtual one, through the daemon that reaches it. Only watched at first: the user takes
//! over the pointer and the keys on purpose.

use std::sync::{Arc, Mutex, PoisonError};

use crucible_client::rfb::{Seen, Session, keysym};
use crucible_client::{ScreenBytes, Screening};
use crucible_kit::{Button, Kind, Look, Size, working};
use crucible_theme::{font, icons, size};
use rune::{
    Color, El, ImageCache, Key, KeyEvent, Pixels, SurfaceFit, SurfacePlace, Tx, Waker, WheelEvent, col, el,
    icon, row, text,
};
use rune_kit::Dialog;

use crate::app::App;
use crate::vms::Home;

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
    fn agent_uses(&self, screen: &Screen) -> bool {
        let Shown::Host { machine, vm, .. } = &screen.shown else { return false };
        self.host(&screen.home, machine).is_some_and(|it| it.agent_uses.contains(vm))
    }

    pub fn open_screen(&mut self, home: Home, shown: Shown) {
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
        if let Some(screen) = self.screen.as_ref().filter(|it| it.shown == *shown) {
            screening.hold(screen.control);
            *screen.screening.lock().unwrap_or_else(PoisonError::into_inner) = Some(screening);
        }
    }

    fn close_screen(&mut self) {
        self.screen = None;
    }

    fn take_control(&mut self, tx: &mut Tx) {
        if let Some(screen) = &mut self.screen {
            screen.control = !screen.control;
            if let Some(it) = &*screen.screening.lock().unwrap_or_else(PoisonError::into_inner) {
                it.hold(screen.control);
            }
            if screen.control {
                tx.focus_when_shown(PICTURE, false);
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

    /// What no window gets to see, since the system itself takes it.
    fn press_ctrl_alt_del(&mut self) {
        let Some(screen) = self.screen.as_mut().filter(|it| it.control) else { return };
        let mut live = lock(&screen.live);
        let held = [0xffe3, 0xffe9, 0xffff];
        for (symbol, down) in
            held.iter().map(|it| (*it, true)).chain(held.iter().rev().map(|it| (*it, false)))
        {
            live.session.key(symbol, down);
        }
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

/// How large a picture is shown: as it is, or smaller where there is no room for it.
fn fitting(image: (u32, u32), room: [f32; 2]) -> [f32; 2] {
    let (width, height) = (image.0 as f32, image.1 as f32);
    let scale = (room[0] / width.max(1.0)).min(room[1] / height.max(1.0)).clamp(0.0, 1.0);
    [(width * scale).round(), (height * scale).round()]
}

pub fn dialog(app: &App, look: &Look, window: (f32, f32), layer: &mut Vec<El>) {
    const BAR: f32 = 36.0;
    const AROUND: f32 = 8.0;
    const SIGN: f32 = 24.0;
    let Some(screen) = &app.screen else { return };
    let (t, texts) = (&look.theme.t, look.texts);
    let live = lock(&screen.live);
    let name = screen.shown.name();
    let label = match &screen.home {
        None => name.to_owned(),
        Some(_) => format!("{name} ({})", app.name_of(&screen.home)),
    };
    let title = texts.host_show_screen.replacen("{}", name, 1);
    let (width, height) = ((window.0 * 0.95).min(1280.0).round(), (window.1 * 0.8).round());
    let room = [width - 2.0 * AROUND - 2.0, height - BAR - 2.0 * AROUND - 2.0];
    let image = screen.pixels.size();
    let is_loaded = image.0 > 0;
    let picture = is_loaded.then(|| {
        let [wide, high] = fitting(image, room);
        let shown = el()
            .key(PICTURE)
            .size(wide, high)
            .pixels_fit(&screen.pixels, SurfaceFit::Fit)
            .role("image")
            .label(title.clone());
        if !screen.control {
            return shown;
        }
        let shown = shown
            .focusable(true)
            .on_pointer_move_local(|app: &mut App, at: rune::PointerEvent, _: &mut Tx| {
                app.point_on_screen(at.x, at.y, [at.w, at.h], None);
            })
            .on_pressing_change(|app: &mut App, down: bool, _: &mut Tx| {
                app.point_on_screen(-1.0, -1.0, [0.0, 0.0], Some(u8::from(down)))
            })
            .on_secondary_press(|app: &mut App, _, _: &mut Tx| app.click_screen(4))
            .on_wheel(|app: &mut App, wheel: WheelEvent, _: &mut Tx| {
                app.click_screen(if wheel.dy > 0.0 { 8 } else { 16 });
                true
            })
            .on_key(|app: &mut App, key: &KeyEvent, _: &mut Tx| app.type_on_screen(key));
        col().key("held").padding(1.0).border(1.0, t.primary.alpha(t.primary.a * 0.6)).child(shown)
    });
    let trouble = live.ended.as_ref().map(|said| {
        let gone = texts.vm_screen_gone;
        let said = if said.is_empty() { gone.to_owned() } else { format!("{gone}: {said}") };
        let said = text(said).key("ended").w_full().font(font::SMALL).color(t.destructive_foreground).wrap();
        let ground = t.background.alpha(0.9);
        let said = said.wrap_anywhere().selectable(true).role("alert");
        let said = col().w_full().px(12.0).py(8.0).radius(size::CONTROL_RADIUS).fill(ground).child(said);
        let place = col().key("trouble").absolute(0.0, 0.0).w_full().h_full().justify_end();
        place.px(16.0).pb(16.0).child(said)
    });
    let waits = (!is_loaded && trouble.is_none()).then(|| {
        let white = Color::WHITE.alpha(0.7);
        row().key("connecting").role("status").label(texts.vm_screen_connecting).child(working(look, white))
    });
    let word = if screen.control { texts.vm_give_control } else { texts.vm_take_control };
    let status = match screen.control {
        true => Some(texts.vm_control_taken),
        false => app.agent_uses(screen).then_some(texts.screen_used_by_agent),
    };
    let bar = row()
        .key("bar")
        .w_full()
        .h(BAR)
        .pl(12.0)
        .pr(12.0 + SIGN + 4.0)
        .gap(8.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border.alpha(t.border.a * 0.6))
        .child(icon(&icons::MONITOR, 14.0).key("sign").color(t.muted_foreground).a11y_hidden())
        .child(text(label).key("name").w(0.0).grow(1.0).font(font::SMALL).color(t.foreground).truncate())
        .children(status.map(|it| text(it).key("taken").font(font::SMALL).color(t.muted_foreground)))
        .children(screen.control.then(|| {
            Button::new("Ctrl+Alt+Del")
                .kind(Kind::GhostMuted)
                .size(Size::Compact)
                .build(look, App::press_ctrl_alt_del)
                .key("ctrl-alt-del")
        }))
        .child(
            Button::new(word)
                .kind(Kind::Outline)
                .size(Size::Compact)
                .enabled(is_loaded && live.ended.is_none())
                .build(look, App::take_control)
                .key("control"),
        );
    let close = Button::sign(&icons::X, texts.close).kind(Kind::GhostMuted).size(Size::Xs);
    let close = close.build(look, App::close_screen).key("close").absolute(width - SIGN - 9.0, 7.0);
    let ground = col()
        .key("ground")
        .w_full()
        .h(0.0)
        .grow(1.0)
        .center()
        .fill(Color::BLACK)
        .children(picture)
        .children(waits)
        .children(trouble);
    // Within the edge of the dialog, which is drawn below what it holds.
    let content = col().w_full().h(height).padding(1.0).clip_rounded(size::DIALOG_RADIUS);
    let content = content.child(bar).child(ground).child(close);
    Dialog::new("screen", &title)
        .header(false)
        .layer_margin(0.0)
        .open(true)
        .width(width)
        .fit()
        .body_scrollable(false)
        .on_close(App::close_screen)
        .child(content)
        .build(&look.theme.kit, layer);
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
    fn a_picture_is_only_made_smaller() {
        assert_eq!(fitting((640, 400), [1200.0, 600.0]), [640.0, 400.0]);
        assert_eq!(fitting((1920, 1080), [960.0, 600.0]), [960.0, 540.0]);
        assert_eq!(fitting((1920, 1080), [1920.0, 540.0]), [960.0, 540.0]);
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
