//! A screen in a window of its own, which can also fill the display. The main window opens it, tells it what the user
//! set and what is known of the machine, and closes it when it goes itself, since the connection runs through there.

use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crucible_kit::Look;
use crucible_theme::{Tokens, icons, size};
use rune::{
    App as Window, AppHandle, AppSpec, Cx, El, Pixels, Titlebar, Tx, WindowPlacement, WindowSpec, col,
    open_window,
};

use super::fetched::Files;
use super::remote::offer;
use super::view::{Part, bar, ground, sign};
use super::{Line, Live, Screen, Shown, Shows, lock};
use crate::app::App;
use crate::link::News;
use crate::place::Place;
use crate::reason::own;
use crate::settings::Settings;
use crate::vms::Home;
use crate::{fonts, typefaces};

const SIZE: (f32, f32) = (1280.0, 800.0);
const SMALLEST: (f32, f32) = (480.0, 320.0);

/// What the main window knows and this one draws with.
#[derive(Clone, PartialEq)]
struct Told {
    settings: Settings,
    /// For a system that is light, and for one that is dark.
    themes: [(Tokens, bool); 2],
    families: (&'static str, &'static str),
    label: String,
    agent_uses: bool,
    ended: bool,
    no_rdp: bool,
    /// What is said of files that were copied there.
    files: Option<Files>,
    /// Of the picture, which only the main window hears of.
    size: (u32, u32),
}

pub struct Own {
    screen: Option<Screen>,
    told: Told,
    closed: Arc<AtomicBool>,
    /// Where it stands, for the main window to keep.
    place: Arc<Mutex<Option<Place>>>,
    /// Tells the main window that the system gave no window.
    failed: Box<dyn Fn() + Send>,
}

impl Shows for Own {
    fn screen(&mut self) -> Option<&mut Screen> {
        self.screen.as_mut()
    }
}

/// Those that are open.
#[derive(Default)]
pub struct OwnScreens {
    pub(super) all: Vec<Opened>,
    /// How many there were, for a name that no other window has.
    count: u32,
}

/// One of them, as the main window knows it.
pub struct Opened {
    home: Home,
    pub(super) shown: Shown,
    pub(super) live: Arc<Mutex<Live>>,
    pub(super) line: Arc<Line>,
    pixels: Pixels,
    handle: AppHandle<Own>,
    told: Told,
    closed: Arc<AtomicBool>,
    place: Arc<Mutex<Option<Place>>>,
}

impl Own {
    fn hear(&mut self, told: Told, tx: &mut Tx) {
        self.told = told;
        let has_keys = self.screen.as_ref().is_some_and(|it| lock(&it.live).remote.has_keys);
        tx.set_inhibit_shortcuts(has_keys && self.told.settings.screens.keys);
        self.dress(tx);
    }

    fn dress(&self, tx: &mut Tx) {
        tx.set_color_scheme(self.told.settings.scheme());
        typefaces::apply(self.told.families, &self.told.settings, tx);
    }

    fn placed(&mut self, now: WindowPlacement, _: &mut Tx) -> bool {
        let mut place = lock(&self.place);
        *place = Place::after(*place, &now);
        false
    }

    fn close(&mut self, _: &mut Tx) {
        self.screen = None;
        self.closed.store(true, Ordering::Release);
    }
}

impl Opened {
    /// What it shows, for whoever connects it again.
    pub(super) fn screen(&self) -> Screen {
        let (live, line) = (Arc::clone(&self.live), Arc::clone(&self.line));
        Screen::new(self.home.clone(), self.shown.clone(), live, line, self.pixels.clone())
    }

    fn is_closed(&self) -> bool {
        self.closed.load(Ordering::Acquire)
    }
}

fn window(key: String, title: String, own: Own) -> WindowSpec<Own> {
    let place = *lock(&own.place);
    let spec = AppSpec {
        min_size: Some(SMALLEST),
        fonts: fonts::FILES,
        families: fonts::FAMILIES,
        ..AppSpec::new(title, SIZE, || unreachable!("the window is given what it shows"), view)
    };
    let window = Window::new(spec).init(move || own);
    let handle = window.handle();
    let window = match place {
        Some(it) => window.window_placement(it.opened()),
        None => window,
    };
    let window = window
        .on_placement(Own::placed)
        .on_ready(move |_| handle.update(|own, tx| own.dress(tx)))
        .on_open_failed(|own, _, _| (own.failed)())
        .on_close(Own::close)
        .on_quit(Own::close);
    WindowSpec::from_app(key, window).titlebar(Titlebar::new(size::BAR).traffic_lights(16.0, 19.0))
}

fn view(own: &Own, cx: &mut Cx<Own>) -> El {
    let Some(screen) = &own.screen else { return col() };
    let settings = &own.told.settings;
    let zoom = settings.zoom();
    cx.zoom(zoom);
    cx.press_on_return();
    let high = if cfg!(windows) { size::BAR_WINDOWS } else { size::BAR };
    cx.titlebar_height(high * zoom);
    let (tokens, dark) = &own.told.themes[usize::from(cx.system_dark())];
    let (theme, focus) = crate::view::dressed(cx, (tokens, *dark), None, settings.wishes());
    let look = Look {
        theme: Rc::new(theme),
        texts: settings.texts(cx.locale()),
        chat: settings.chat(),
        info: settings.face.wide(),
        wrap: settings.wrap,
        math: settings.math,
        focus,
        bar: high,
        fixed: None,
    };
    cx.caption_color(look.theme.text);
    let (taken, (wide, tall)) = (cx.chrome_insets(), cx.window_size());
    let live = lock(&screen.live);
    let title = look.texts.host_show_screen.replacen("{}", screen.shown.name(), 1);
    let part = Part {
        screen,
        live: &live,
        label: &own.told.label,
        title: &title,
        agent_uses: own.told.agent_uses,
        look: &look,
    };
    let fills = cx.is_full_screen();
    let fill = sign(&icons::MAXIMIZE, look.texts.full_screen);
    let fill =
        fill.build(&look, move |_: &mut Own, tx: &mut Tx| tx.set_full_screen(!fills)).key("full-screen");
    let bar =
        bar::<Own>(&part, fill).h(high).pl(12.0 + taken.leading).pr(12.0 + taken.trailing).window_drag();
    let ground = ground::<Own>(&part, [wide, tall - high]);
    let window = col().key("window").w_full().h_full().fill(look.theme.t.background).child(bar).child(ground);
    window.on_window_focus(|own: &mut Own, focused, tx| {
        if focused {
            offer(own, tx);
        }
    })
}

impl App {
    fn told(&self, home: &Home, shown: &Shown, live: &Mutex<Live>, pixels: &Pixels) -> Told {
        let (ended, no_rdp, files) = {
            let live = lock(live);
            (live.ended.is_some(), live.no_rdp.is_some(), live.remote.files)
        };
        Told {
            settings: self.settings,
            themes: [self.seen(false), self.seen(true)],
            families: self.families(),
            label: self.name_of_screen(home, shown),
            agent_uses: self.agent_uses(home, shown),
            ended,
            no_rdp,
            files,
            size: pixels.size(),
        }
    }

    /// Whether the screen has a window of its own already, which then comes to the front.
    pub(super) fn show_own_screen(&mut self, home: &Home, shown: &Shown) -> bool {
        let open =
            self.own_screens.all.iter().find(|it| it.home == *home && it.shown == *shown && !it.is_closed());
        if let Some(it) = open {
            it.handle.focus();
        }
        open.is_some()
    }

    /// Moves the screen from the dialog into a window of its own. The connection goes with it.
    pub(super) fn pop_screen_out(&mut self) {
        if let Some(window) = self.taken_out() {
            open_window(window);
        }
    }

    /// Where the window of a screen opens: where its last one stood, or else that of any, unless one is there now.
    fn place_of_screen(&self, key: &str) -> Option<Place> {
        let last = || self.screen_places.last().filter(|_| self.own_screens.all.is_empty());
        self.screen_places.of(key).or_else(last)
    }

    /// Keeps where the windows of screens stand, and forgets those that were closed.
    fn keep_screen_places(&mut self) {
        for it in &self.own_screens.all {
            let place = *lock(&it.place);
            let key = it.shown.key(&it.home);
            if let Some(place) = place.filter(|it| self.screen_places.of(&key) != Some(*it)) {
                self.screen_places.put(&key, place);
            }
        }
        self.own_screens.all.retain(|it| !it.is_closed());
    }

    fn taken_out(&mut self) -> Option<WindowSpec<Own>> {
        self.keep_screen_places();
        let mut screen = self.screen.take()?;
        screen.had_keys = false;
        let (home, shown) = (screen.home.clone(), screen.shown.clone());
        let (live, line, pixels) =
            (Arc::clone(&screen.live), Arc::clone(&screen.line), screen.pixels.clone());
        let (told, closed) = (self.told(&home, &shown, &live, &pixels), Arc::new(AtomicBool::new(false)));
        let place = Arc::new(Mutex::new(self.place_of_screen(&shown.key(&home))));
        let report = self.link.as_ref().map(|it| it.reporter());
        let failed = move || {
            if let Some(report) = &report {
                report(News::NoWindow);
            }
        };
        self.own_screens.count += 1;
        let (key, title) = (format!("screen-{}", self.own_screens.count), told.label.clone());
        let own = Own {
            screen: Some(screen),
            told: told.clone(),
            closed: Arc::clone(&closed),
            place: Arc::clone(&place),
            failed: Box::new(failed),
        };
        let window = window(key, title, own);
        let handle = window.app.handle();
        self.own_screens.all.push(Opened { home, shown, live, line, pixels, handle, told, closed, place });
        Some(window)
    }

    /// Tells the windows of screens what changed since they last heard.
    pub fn tell_own_screens(&mut self) {
        self.keep_screen_places();
        for at in 0..self.own_screens.all.len() {
            let it = &self.own_screens.all[at];
            let told = self.told(&it.home, &it.shown, &it.live, &it.pixels);
            if told != it.told {
                self.own_screens.all[at].told = told.clone();
                self.own_screens.all[at].handle.update(move |own, tx| own.hear(told, tx));
            }
        }
    }

    /// The system gave no window for a screen.
    pub fn no_window(&mut self) {
        let texts = self.texts(self.language.as_deref());
        self.problem = Some(own(&texts.window_not_opened));
    }

    /// The window is closed. A screen cannot be shown without it.
    pub fn window_closed(&mut self) {
        self.keep_screen_places();
        self.save();
        for it in self.own_screens.all.drain(..) {
            it.handle.close();
        }
    }
}

#[cfg(test)]
mod tests {
    use rune::{Env, Runtime};

    use super::*;

    fn shown() -> Shown {
        Shown::Host { machine: "atlas".into(), vm: None, name: "Atlas".into() }
    }

    /// The main window with a screen that has just gone into a window of its own.
    fn out() -> (App, Runtime<Own>) {
        let mut app = App::new();
        app.screen = Some(Screen::still(None, shown(), Pixels::from_rgba(2, 1, vec![9; 8])));
        let mut own = app.taken_out().unwrap().app.headless_runtime(SIZE, Env::new(true, 1.0));
        own.frame(1.0 / 60.0);
        (app, own)
    }

    fn has(own: &Runtime<Own>, end: &str) -> bool {
        own.elements().iter().any(|it| it.path.ends_with(end))
    }

    #[test]
    fn a_screen_goes_into_its_own_window_and_is_not_opened_twice() {
        let (mut app, own) = out();
        assert!(app.screen.is_none() && app.own_screens.all.len() == 1);
        assert!(has(&own, "/machine-picture") && has(&own, "bar/full-screen") && !has(&own, "/own-window"));
        assert!(app.show_own_screen(&None, &shown()));
        assert!(!app.show_own_screen(&Some("anna@server".into()), &shown()), "another one is not open");
    }

    #[test]
    fn its_window_hears_what_changes() {
        let (mut app, mut own) = out();
        lock(&app.own_screens.all[0].live).ended = Some("gone".into());
        app.settings.brightness = crate::settings::Brightness::Light;
        app.tell_own_screens();
        own.frame(1.0 / 60.0);
        assert!(has(&own, "trouble/ended") || own.elements().iter().any(|it| it.path.contains("/ended")));
        assert_eq!(own.state.told.settings.brightness, crate::settings::Brightness::Light);
    }

    #[test]
    fn its_window_follows_a_picture_of_another_size() {
        let (mut app, mut own) = out();
        let picture = |own: &Runtime<Own>| {
            own.elements().iter().find(|it| it.path.ends_with("/machine-picture")).map(|it| it.rect[2])
        };
        assert_eq!(picture(&own), Some(2.0));
        let cache = rune::ImageCache::new(Arc::new(|| {}));
        cache.rgba_into(&app.own_screens.all[0].pixels, 4, 1, vec![9u8; 16]);
        app.tell_own_screens();
        own.frame(1.0 / 60.0);
        assert_eq!(picture(&own), Some(4.0));
    }

    #[test]
    fn what_was_copied_here_is_offered_there_and_the_other_way_round() {
        let (app, mut own) = out();
        let frame = |own: &mut Runtime<Own>| {
            own.frame(1.0 / 60.0);
            own.take_clipboard_read_requests().len()
        };
        let come_back = |own: &mut Runtime<Own>| {
            own.window_focus(false);
            frame(own);
            own.window_focus(true);
            frame(own)
        };
        assert_eq!(come_back(&mut own), 0, "a plain screen has no clipboard");
        let live = &app.own_screens.all[0].live;
        let login =
            crucible_proto::machine::Desktop { user: "bob".into(), password: "word".into(), port: 3389 };
        let start = crucible_client::ScreenBytes::Start;
        super::super::remote::take(start, &login, live, &std::sync::Weak::new(), &(Arc::new(|_| {}) as _));
        lock(live).is_remote = true;
        own.update(|_, _| {});
        let first = frame(&mut own) + frame(&mut own);
        assert_eq!(first, 1, "it has the keyboard from now on");
        assert_eq!(come_back(&mut own), 1);
        assert_eq!(frame(&mut own), 0, "once is enough");
        let copied = crucible_rdp::Copied { text: "from there".into(), ..Default::default() };
        own.update(|_, tx| super::super::put(copied, tx));
        assert_eq!(own.take_copy_request().as_deref(), Some("from there"));
    }

    #[test]
    fn a_desktop_has_the_keys_until_they_are_taken_back() {
        use rune::{Mods, PhysicalInput, PhysicalKeyCode};
        let mut app = App::new();
        app.screen = Some(Screen::still_remote(None, shown(), Pixels::from_rgba(2, 1, vec![9; 8])));
        let mut own = app.taken_out().unwrap().app.headless_runtime(SIZE, Env::new(true, 1.0));
        own.frame(1.0 / 60.0);
        own.frame(1.0 / 60.0);
        assert!(lock(&app.own_screens.all[0].live).remote.has_keys, "it has them at once");
        assert!(own.inhibits_shortcuts());
        app.settings.screens.keys = false;
        app.tell_own_screens();
        own.frame(1.0 / 60.0);
        assert!(!own.inhibits_shortcuts(), "it follows the setting at once");
        let mods = Mods { ctrl: true, alt: true, ..Mods::default() };
        let key = PhysicalKeyCode::Home;
        let consumed_mods = Mods::default();
        own.physical_input(PhysicalInput::Key {
            key,
            mods,
            pressed: true,
            repeat: false,
            text: None,
            consumed_mods,
        });
        own.frame(1.0 / 60.0);
        own.frame(1.0 / 60.0);
        assert!(!lock(&app.own_screens.all[0].live).remote.has_keys);
        own.update(|_, tx| assert!(tx.focus_within("ctrl-alt-del"), "the keys go to the button above it"));
    }

    #[test]
    fn its_window_opens_where_it_stood() {
        let (mut app, mut own) = out();
        let at = |x| WindowPlacement {
            position: (x, 60),
            content_size: (900, 700),
            scale: 1.0,
            ..WindowPlacement::default()
        };
        own.update(|own, tx| assert!(!own.placed(at(40), tx)));
        own.update(|own, tx| own.close(tx));
        let screen = |vm: Option<&str>, name: &str| {
            let vm = vm.map(str::to_owned);
            Shown::Host { machine: "atlas".into(), vm, name: name.into() }
        };
        let opens = |app: &mut App, shown| {
            app.screen = Some(Screen::still(None, shown, Pixels::from_rgba(2, 1, vec![9; 8])));
            app.taken_out().unwrap();
            lock(&app.own_screens.all.last().unwrap().place).map(Place::opened)
        };
        // One that was never open takes the place of the last one, also after a new start.
        app.screen_places = app_places(&mut app);
        assert_eq!(opens(&mut app, screen(Some("rob"), "Rob")), Some(at(40)));
        // The next would cover that, but the first has a place of its own, whatever it is called now.
        assert_eq!(opens(&mut app, screen(Some("robin"), "Robin")), None);
        assert_eq!(opens(&mut app, screen(None, "Another name")), Some(at(40)));
    }

    fn app_places(app: &mut App) -> crate::place::Places {
        app.tell_own_screens();
        assert!(app.own_screens.all.is_empty());
        serde_json::from_value(serde_json::to_value(&app.screen_places).unwrap()).unwrap()
    }

    #[test]
    fn a_closed_window_ends_the_screen() {
        let (mut app, mut own) = out();
        own.update(|own, tx| own.close(tx));
        app.tell_own_screens();
        assert!(own.state.screen.is_none() && app.own_screens.all.is_empty());
        assert!(!app.show_own_screen(&None, &shown()), "it can be opened again");
    }
}
