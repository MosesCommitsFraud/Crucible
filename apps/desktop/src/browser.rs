//! The browser beside the chat: Chromium without a window in the daemon of the computer the thread works on, one
//! for each project. The tab shows its pictures and sends back what the user does there, so `localhost` is always
//! where the agent runs.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crucible_client::{ScreenBytes, Screening};
use crucible_kit::{Look, button, icon_button};
use crucible_proto::{
    BrowserAct, BrowserInput, BrowserPage, BrowserSaid, BrowserSeen, BrowserTab, PointerButton,
};
use crucible_theme::{font, icons, size};
use rune::{
    Cursor, El, ImageCache, Key, KeyEvent, Pixels, ScrollSpec, SurfaceFit, TextEdit, Tx, Waker, col, icon,
    row, spacer, text,
};
use rune_kit::{Menu, MenuItem, MenuState, Placement, TextInput};

use crate::app::App;
use crate::link::Whose;
use crate::others::Thing;
use crate::vms::Home;

/// The address bar.
pub const ADDRESS: &str = "browser-address";
/// The picture of the page, which takes the keys once it was pressed.
pub const PAGE: &str = "browser-page";
/// At most so many lines of a page's console are kept, the newest.
const MOST_SAID: usize = 200;
/// The zooms offered, as parts of the page's own size.
pub const ZOOMS: [f32; 6] = [0.5, 0.75, 1.0, 1.25, 1.5, 2.0];

/// How wide the page takes itself to be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Width {
    /// As wide as its place.
    Fit,
    Phone,
    Tablet,
}

impl Width {
    /// Points of the page, like the common devices of each kind.
    fn points(self) -> Option<f32> {
        match self {
            Self::Fit => None,
            Self::Phone => Some(390.0),
            Self::Tablet => Some(820.0),
        }
    }
}

/// How the page is looked at. Stays while tabs change.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub zoom: f32,
    pub width: Width,
    /// The colors the page is asked for; `None` as the system has them.
    pub dark: Option<bool>,
}

impl Default for View {
    fn default() -> Self {
        Self { zoom: 1.0, width: Width::Fit, dark: None }
    }
}

/// What the shown tab sent so far, shared with the thread that receives it.
#[derive(Default)]
pub struct Live {
    pub page: BrowserPage,
    /// The tabs as the browser told them last, until the window takes them.
    pub tabs: Option<Vec<BrowserTab>>,
    /// The warnings and errors of the page since it loaded.
    pub said: Vec<BrowserSaid>,
    /// Why it is not shown, once it ended.
    pub ended: Option<String>,
}

pub struct Browsing {
    cache: Option<Arc<ImageCache>>,
    /// The computer and the project whose browser is shown.
    pub place: Option<(Home, Whose)>,
    pub tabs: Vec<BrowserTab>,
    pub shown: Option<String>,
    pub failed: Option<String>,
    /// The computer has no Chromium, and one can be downloaded.
    pub missing: bool,
    /// One is being downloaded.
    pub installing: bool,
    /// The user controls the browser, and agents wait.
    pub controlled: bool,
    pub address: TextEdit,
    /// The user writes into the address bar, which the page then does not overwrite.
    editing: bool,
    pub live: Arc<Mutex<Live>>,
    /// Filled once the daemon's link has started it. Dropping it stops the pictures.
    pub screening: Arc<Mutex<Option<Screening>>>,
    pub pixels: Pixels,
    /// Points wide and high of the page, and pixels a point of its pictures.
    pub size: (u32, u32, f32),
    pub view: View,
    pub view_menu: MenuState,
    /// The page's console is open below it.
    pub console: bool,
    /// Points wide and high of the picture's place, and pixels a point of the window.
    room: (f32, f32, f32),
    at: (f32, f32),
    held: PointerButton,
    /// When and where the last press was, and how many came quickly there.
    pressed: Option<(Instant, (f32, f32), u8)>,
}

impl Default for Browsing {
    fn default() -> Self {
        Self {
            cache: None,
            place: None,
            tabs: Vec::new(),
            shown: None,
            failed: None,
            missing: false,
            installing: false,
            controlled: false,
            address: TextEdit::new(""),
            editing: false,
            live: Arc::default(),
            screening: Arc::default(),
            pixels: Pixels::new(),
            size: (800, 600, 1.0),
            view: View::default(),
            view_menu: MenuState::default(),
            console: false,
            room: (800.0, 600.0, 1.0),
            at: (0.0, 0.0),
            held: PointerButton::None,
            pressed: None,
        }
    }
}

impl Browsing {
    /// A page that does not change, for the scenes.
    pub fn still(place: (Home, Whose), tabs: Vec<BrowserTab>, page: BrowserPage, pixels: Pixels) -> Self {
        let address = TextEdit::new(page.url.clone());
        let shown = tabs.last().map(|it| it.id.clone());
        let live = Arc::new(Mutex::new(Live { page, ..Live::default() }));
        Self { place: Some(place), tabs, shown, address, live, pixels, ..Self::default() }
    }

    pub fn start(&mut self, waker: Waker) {
        self.cache = Some(Arc::new(ImageCache::new(waker)));
    }

    pub(crate) fn send(&self, input: &BrowserInput) {
        if let Some(screening) = self.screening.lock().unwrap_or_else(PoisonError::into_inner).as_ref() {
            screening.send(input.encode());
        }
    }
}

fn lock(live: &Mutex<Live>) -> std::sync::MutexGuard<'_, Live> {
    live.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Takes what came from the tab, away from the window's thread. Says whether the window must draw again.
pub fn take(bytes: ScreenBytes, live: &Mutex<Live>, show: impl Fn(u32, u32, Vec<u8>)) -> bool {
    let seen = match bytes {
        ScreenBytes::Start => {
            *lock(live) = Live::default();
            return true;
        }
        ScreenBytes::End(said) => {
            lock(live).ended = Some(said.unwrap_or_default());
            return true;
        }
        ScreenBytes::Bytes(bytes) => BrowserSeen::decode(&bytes),
    };
    match seen {
        Some(BrowserSeen::Picture(jpeg)) => {
            let Ok(picture) = image::load_from_memory_with_format(&jpeg, image::ImageFormat::Jpeg) else {
                return false;
            };
            let picture = picture.to_rgba8();
            show(picture.width(), picture.height(), picture.into_raw());
            true
        }
        Some(BrowserSeen::Page(page)) => {
            lock(live).page = page;
            true
        }
        Some(BrowserSeen::Tabs(tabs)) => {
            lock(live).tabs = Some(tabs);
            true
        }
        Some(BrowserSeen::Said(said)) => {
            let mut live = lock(live);
            if live.said.len() >= MOST_SAID {
                live.said.remove(0);
            }
            live.said.push(said);
            true
        }
        Some(BrowserSeen::Loaded) => {
            let mut live = lock(live);
            let had = !live.said.is_empty();
            live.said.clear();
            had
        }
        None => false,
    }
}

impl App {
    /// Where the browser of the open thread runs.
    fn browser_place(&self) -> Option<(Home, Whose)> {
        let thread = self.thread()?;
        // Started by another agent, it has an empty one of its own, unless the user shares the logins.
        let shared =
            self.machine.groups_off.as_ref().is_some_and(|off| !off.iter().any(|it| it == "browser-logins"));
        let own = self.tasks.contains_key(&thread.id) && !shared;
        Some((self.home_of(Thing::Thread(thread.id)), (thread.project, own.then_some(thread.id))))
    }

    /// Shows the browser of the open thread's project, started if it is not yet.
    pub fn open_browser(&mut self) {
        let place = self.browser_place();
        if place == self.browser.place && self.browser.failed.is_none() {
            return;
        }
        let cache = self.browser.cache.take();
        let size = self.browser.size;
        self.browser = Browsing { cache, place: place.clone(), size, ..Browsing::default() };
        if let (Some(link), Some((home, project))) = (&self.link, place) {
            link.browse(home.as_deref(), project, BrowserAct::List);
        }
    }

    /// The daemon of `home` told the tabs of its browser.
    pub fn browsed(
        &mut self,
        home: Home,
        tabs: Result<(Vec<BrowserTab>, Option<String>), crucible_proto::Failure>,
    ) {
        let browsing = &mut self.browser;
        let Some((place, _)) = &browsing.place else { return };
        if *place != home {
            return;
        }
        let (tabs, opened) = match tabs {
            Ok(told) => told,
            Err(failure) => {
                browsing.missing = failure.kind == crucible_proto::FailureKind::NotFound;
                browsing.installing = false;
                browsing.failed = Some(failure.message);
                return;
            }
        };
        (browsing.failed, browsing.missing, browsing.installing) = (None, false, false);
        let wanted = match (opened, &browsing.shown) {
            (Some(opened), _) => Some(opened),
            (None, Some(shown)) if tabs.iter().any(|it| it.id == *shown) => None,
            (None, _) => tabs.last().map(|it| it.id.clone()),
        };
        browsing.tabs = tabs;
        if let Some(tab) = wanted {
            self.show_browser_tab(tab);
        }
    }

    fn show_browser_tab(&mut self, tab: String) {
        let Some(link) = &self.link else { return };
        let Some((home, project)) = self.browser.place.clone() else { return };
        let Some(cache) = self.browser.cache.clone() else { return };
        let browsing = &mut self.browser;
        (browsing.live, browsing.screening, browsing.pixels) =
            (Arc::default(), Arc::default(), Pixels::new());
        (browsing.shown, browsing.editing, browsing.address) = (Some(tab.clone()), false, TextEdit::new(""));
        let (live, target, report) = (Arc::clone(&browsing.live), browsing.pixels.clone(), link.reporter());
        let sink = move |bytes: ScreenBytes| {
            let show = |width, height, rgba: Vec<u8>| cache.rgba_into(&target, width, height, rgba);
            if take(bytes, &live, show) {
                report(crate::link::News::Drawn);
            }
        };
        link.browser_tab(home.as_deref(), project, &tab, browsing.size, sink);
    }

    /// The link started it.
    pub fn browser_shown(&mut self, tab: &str, screening: Screening) {
        if self.browser.shown.as_deref() == Some(tab) {
            *self.browser.screening.lock().unwrap_or_else(PoisonError::into_inner) = Some(screening);
            // A tab begins as wide as its place and in the system's colors.
            let view = self.browser.view;
            if view.width != Width::Fit {
                self.size_page(true);
            }
            if view.dark.is_some() {
                self.browser.send(&BrowserInput::Scheme { dark: view.dark });
            }
        }
    }

    /// Something new came from the tab: the address follows the page unless the user writes there.
    pub fn browser_seen(&mut self) {
        let (url, tabs) = {
            let mut live = lock(&self.browser.live);
            (live.page.url.clone(), live.tabs.take())
        };
        if let Some(tabs) = tabs {
            self.browser.tabs = tabs;
        }
        if !self.browser.editing && self.browser.address.text != url {
            self.browser.address = TextEdit::new(url);
        }
    }

    fn act_on_browser(&mut self, act: BrowserAct) {
        let (Some(link), Some((home, project))) = (&self.link, &self.browser.place) else { return };
        link.browse(home.as_deref(), *project, act);
    }

    fn hold_browser(&mut self) {
        self.browser.controlled = !self.browser.controlled;
        self.act_on_browser(BrowserAct::Hold { held: self.browser.controlled });
    }

    /// Downloads a Chromium for the computer of the thread, which has none.
    fn install_browser(&mut self) {
        self.browser.installing = true;
        self.act_on_browser(BrowserAct::Install);
    }

    fn new_browser_tab(&mut self) {
        self.act_on_browser(BrowserAct::Open { url: "about:blank".into() });
    }

    /// Opens `url` in a new tab of the open thread's browser, beside the chat. On the computer the thread works
    /// on, so `localhost` is where its programs listen.
    pub fn open_in_browser(&mut self, url: String, tx: &mut Tx) {
        self.show_tab(crate::tabs::Tab::Browser, tx);
        self.act_on_browser(BrowserAct::Open { url });
    }

    fn close_browser_tab(&mut self, tab: String) {
        if self.browser.shown.as_ref() == Some(&tab) {
            self.browser.shown = None;
            self.browser.screening = Arc::default();
        }
        self.act_on_browser(BrowserAct::Close { tab });
    }

    fn go_to_address(&mut self, tx: &mut Tx) {
        let url = self.browser.address.text.trim().to_owned();
        if url.is_empty() {
            return;
        }
        self.browser.editing = false;
        self.browser.send(&BrowserInput::Go { url });
        tx.focus(PAGE, false);
    }

    /// The place of the picture changed: the page gets the same size.
    fn browser_laid_out(&mut self, width: f32, height: f32, scale: f32) {
        self.browser.room = (width, height, scale);
        self.size_page(false);
    }

    /// The page as large as its place, or as a device, in points of the page at the zoom.
    fn size_page(&mut self, always: bool) {
        let browsing = &mut self.browser;
        let ((wide, high, scale), view) = (browsing.room, browsing.view);
        let wide = view.width.points().unwrap_or(wide / view.zoom);
        // Chromium draws no sharper than this.
        let drawn = (scale * view.zoom).clamp(0.5, 2.0);
        let size = (wide.round().max(1.0) as u32, (high / view.zoom).round().max(1.0) as u32, drawn);
        if always || size != browsing.size {
            browsing.size = size;
            let mobile = view.width != Width::Fit;
            browsing.send(&BrowserInput::Size { width: size.0, height: size.1, scale: drawn, mobile });
        }
    }

    pub fn view_browser(&mut self, view: View) {
        let was = self.browser.view;
        self.browser.view = view;
        if view.dark != was.dark {
            self.browser.send(&BrowserInput::Scheme { dark: view.dark });
        }
        self.size_page(view.width != was.width);
    }

    /// From points of the picture's place to points of the page.
    pub(crate) fn in_page(&self, x: f32, y: f32) -> (f32, f32) {
        let browsing = &self.browser;
        let zoom = browsing.view.zoom;
        // A page narrower than its place stands in the middle.
        let shown = browsing.size.0 as f32 * zoom;
        let left = ((browsing.room.0 - shown) / 2.0).max(0.0);
        ((x - left) / zoom, y / zoom)
    }

    fn point_in_page(&mut self, x: f32, y: f32) {
        let (x, y) = self.in_page(x, y);
        self.browser.at = (x, y);
        self.browser.send(&BrowserInput::Move { x, y });
    }

    fn press_in_page(&mut self, down: bool, button: PointerButton) {
        let browsing = &mut self.browser;
        let (x, y) = browsing.at;
        let clicks = if down {
            let now = Instant::now();
            let near = |(was, (px, py), _): &(Instant, (f32, f32), u8)| {
                now.duration_since(*was) < Duration::from_millis(500)
                    && (px - x).abs() < 4.0
                    && (py - y).abs() < 4.0
            };
            let clicks = browsing.pressed.filter(near).map_or(1, |it| it.2 % 3 + 1);
            browsing.pressed = Some((now, (x, y), clicks));
            browsing.held = button;
            clicks
        } else {
            browsing.held = PointerButton::None;
            browsing.pressed.map_or(1, |it| it.2)
        };
        let input = if down {
            BrowserInput::Press { x, y, button, clicks }
        } else {
            BrowserInput::Release { x, y, button, clicks }
        };
        browsing.send(&input);
    }

    fn type_in_page(&mut self, key: &KeyEvent) -> bool {
        let Some(input) = input_of(key) else { return false };
        self.browser.send(&input);
        true
    }
}

/// What the page gets for a key: text as it is written, other keys by their names on the web.
pub fn input_of(event: &KeyEvent) -> Option<BrowserInput> {
    let mods = event.mods;
    let meta = mods.logo || (cfg!(target_os = "macos") && mods.cmd);
    // On Windows, AltGr arrives as Ctrl and Alt together, and writes.
    let shortcut = (mods.ctrl && !mods.alt) || meta;
    let modifiers =
        u8::from(mods.alt) | u8::from(mods.ctrl) << 1 | u8::from(meta) << 2 | u8::from(mods.shift) << 3;
    let character = |character: char| {
        let upper = character.to_ascii_uppercase();
        let code = match upper {
            'A'..='Z' => format!("Key{upper}"),
            '0'..='9' => format!("Digit{upper}"),
            _ => String::new(),
        };
        BrowserInput::Key { key: character.to_string(), code, number: u32::from(upper), modifiers }
    };
    let (key, number) = match &event.key {
        Key::Text(written) if !shortcut => return Some(BrowserInput::Write { text: written.clone() }),
        Key::Text(written) => {
            let mut characters = written.chars();
            return match (characters.next(), characters.next()) {
                (Some(one), None) => Some(character(one)),
                _ => None,
            };
        }
        Key::Command(one) => return Some(character(*one)),
        Key::Enter => ("Enter", 13),
        Key::Backspace => ("Backspace", 8),
        Key::Delete => ("Delete", 46),
        Key::Tab => ("Tab", 9),
        Key::Escape => ("Escape", 27),
        Key::Left => ("ArrowLeft", 37),
        Key::Up => ("ArrowUp", 38),
        Key::Right => ("ArrowRight", 39),
        Key::Down => ("ArrowDown", 40),
        Key::Home => ("Home", 36),
        Key::End => ("End", 35),
        Key::PageUp => ("PageUp", 33),
        Key::PageDown => ("PageDown", 34),
        Key::Insert => ("Insert", 45),
        Key::Function(number @ 1..=12) => {
            let name = format!("F{number}");
            return Some(BrowserInput::Key {
                key: name.clone(),
                code: name,
                number: 111 + u32::from(*number),
                modifiers,
            });
        }
        _ => return None,
    };
    Some(BrowserInput::Key { key: key.into(), code: key.into(), number, modifiers })
}

/// The browser, beside the chat.
pub fn browser(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let browsing = &app.browser;
    let live = lock(&browsing.live);
    let page = &live.page;
    let send = |input: BrowserInput| move |app: &mut App| app.browser.send(&input);
    let shown = browsing.screening.lock().unwrap_or_else(PoisonError::into_inner).is_some();
    let back = icon_button(look, &icons::ARROW_LEFT, texts.browser_back).key("back");
    let back = if page.back { back.on_press(send(BrowserInput::Back)) } else { back.disabled(true) };
    let forward = icon_button(look, &icons::ARROW_RIGHT, texts.browser_forward).key("forward");
    let forward =
        if page.forward { forward.on_press(send(BrowserInput::Forward)) } else { forward.disabled(true) };
    let reload = icon_button(look, &icons::REFRESH, texts.browser_reload).key("reload");
    let reload = if shown { reload.on_press(send(BrowserInput::Reload)) } else { reload.disabled(true) };
    let address = TextInput::new(&browsing.address)
        .label(texts.browser_address)
        .placeholder(texts.browser_address)
        .width(None)
        .on_edit(|app: &mut App| {
            app.browser.editing = true;
            &mut app.browser.address
        })
        .on_submit(|app: &mut App, tx: &mut Tx| app.go_to_address(tx))
        .build(&look.theme.kit)
        .key(ADDRESS)
        .shrink()
        .w_full();
    let new =
        icon_button(look, &icons::PLUS, texts.browser_new_tab).key("new-tab").on_press(App::new_browser_tab);
    // Only where agents may use the browser is there something to take over from them.
    let agents = app.machine.groups_off.as_ref().is_some_and(|off| !off.iter().any(|it| it == "browser"));
    let control = (agents || browsing.controlled).then(|| {
        let name = if browsing.controlled { texts.browser_give_control } else { texts.browser_take_control };
        button(look, name, browsing.controlled, browsing.place.is_some(), App::hold_browser).key("control")
    });
    let bar = row()
        .key("browser-bar")
        .w_full()
        .px(8.0)
        .py(6.0)
        .gap(4.0)
        .center_y()
        .child(back)
        .child(forward)
        .child(reload)
        .child(address)
        .child(new)
        .children(said_button(&live.said, look))
        .child(view_menu(app, look, layer))
        .children(control);
    // A thread another agent started has a browser of its own, without the user's logins.
    let own = browsing.place.as_ref().is_some_and(|(_, (_, thread))| thread.is_some()).then(|| {
        text(texts.browser_own_profile)
            .key("own")
            .font(font::SMALL)
            .color(theme.muted)
            .px(12.0)
            .py(4.0)
            .wrap()
    });
    let held = browsing.controlled.then(|| {
        text(texts.browser_held).key("held").font(font::SMALL).color(theme.accent).px(12.0).py(4.0).wrap()
    });
    let tabs = (browsing.tabs.len() > 1).then(|| {
        let tabs = browsing.tabs.iter().enumerate().map(|(at, tab)| {
            let chosen = browsing.shown.as_ref() == Some(&tab.id);
            let name = if tab.title.is_empty() { tab.url.clone() } else { tab.title.clone() };
            let (id, closing) = (tab.id.clone(), tab.id.clone());
            let close = row()
                .key("close")
                .size(size::TARGET, size::TARGET)
                .center()
                .radius(4.0)
                .hover_fill(theme.line)
                .cursor(Cursor::Pointer)
                .role("button")
                .label(format!("{}: {name}", texts.browser_close_tab))
                .help(texts.browser_close_tab)
                .child(icon(&icons::X, 12.0).color(theme.muted).a11y_hidden())
                .on_press(move |app: &mut App| app.close_browser_tab(closing.clone()));
            let tab = row()
                .key(format!("browser-tab-{at}"))
                .h(size::ROW)
                .pl(10.0)
                .pr(2.0)
                .gap(6.0)
                .center_y()
                .radius(size::CONTROL_RADIUS)
                .cursor(Cursor::Pointer)
                .role("tab")
                .label(name.clone())
                .a11y_selected(chosen)
                .focusable(true)
                .on_press(move |app: &mut App| app.show_browser_tab(id.clone()))
                .child(text(name).font(font::SMALL).color(theme.text).truncate().max_w(180.0))
                .child(close);
            if chosen { crucible_kit::raised(look, tab) } else { tab.hover_fill(theme.raised) }
        });
        row()
            .key("browser-tabs")
            .w_full()
            .px(8.0)
            .gap(4.0)
            .center_y()
            .scroll_x()
            .role("tablist")
            .label(texts.browser_tabs)
            .children(tabs)
    });
    let said = |key: &str, said: String| {
        col()
            .key(key.to_owned())
            .w_full()
            .grow(1.0)
            .center()
            .px(16.0)
            .py(16.0)
            .child(text(said).font(font::UI).color(theme.muted).wrap())
    };
    let shown = match (&browsing.failed, &live.ended) {
        (Some(_), _) if browsing.missing => {
            let install = if browsing.installing {
                text(texts.browser_installing).key("installing").font(font::UI).color(theme.muted)
            } else {
                button(look, texts.browser_install, true, true, App::install_browser).key("install")
            };
            col()
                .key("missing")
                .w_full()
                .grow(1.0)
                .center()
                .gap(12.0)
                .px(24.0)
                .py(16.0)
                .child(text(texts.browser_missing).font(font::UI).color(theme.muted).wrap().max_w(420.0))
                .child(install)
        }
        (Some(failed), _) => said("failed", failed.clone()),
        (None, Some(ended)) if ended.is_empty() => said("ended", texts.browser_gone.to_owned()),
        (None, Some(ended)) => said("ended", format!("{}: {ended}", texts.browser_gone)),
        (None, None) => {
            let (wide, high) = browsing.pixels.size();
            let scale = browsing.size.2.max(0.5) / browsing.view.zoom;
            // At the top in the page's own size at the zoom, so that a place on it is a place in the page.
            let picture = rune::el()
                .key("picture")
                .size(wide as f32 / scale, high as f32 / scale)
                .pixels_fit(&browsing.pixels, SurfaceFit::Fit)
                .a11y_hidden();
            let picture = row().key("pictured").w_full().child(spacer()).child(picture).child(spacer());
            // Around a page narrower than its place, so that its edges show.
            let around = if browsing.view.width == Width::Fit { theme.card } else { theme.raised };
            let starting = (wide == 0).then(|| {
                text(texts.browser_starting)
                    .key("starting")
                    .font(font::UI)
                    .color(theme.muted)
                    .px(16.0)
                    .py(16.0)
            });
            col()
                .key(PAGE)
                .w_full()
                .grow(1.0)
                // The picture of the size before must not hold its place open.
                .min_h(0.0)
                .min_w(0.0)
                .clip_rounded(0.0)
                .fill(around)
                .role("image")
                .label(if page.title.is_empty() { texts.browser_page.to_owned() } else { page.title.clone() })
                .focusable(true)
                .on_layout_tx(|app: &mut App, [_, _, width, height], tx: &mut Tx| {
                    app.browser_laid_out(width, height, tx.scale());
                })
                .on_pointer_move_local(|app: &mut App, at: rune::PointerEvent, _: &mut Tx| {
                    app.point_in_page(at.x, at.y);
                })
                .on_pressing_change(|app: &mut App, down: bool, tx: &mut Tx| {
                    if down {
                        tx.focus(PAGE, false);
                    }
                    app.press_in_page(down, PointerButton::Left);
                })
                .on_secondary_press(|app: &mut App, _, _: &mut Tx| {
                    app.press_in_page(true, PointerButton::Right);
                    app.press_in_page(false, PointerButton::Right);
                })
                .on_wheel(|app: &mut App, wheel: rune::WheelEvent, _: &mut Tx| {
                    let (x, y) = app.in_page(wheel.x, wheel.y);
                    app.browser.send(&BrowserInput::Wheel { x, y, dx: -wheel.dx, dy: -wheel.dy });
                    true
                })
                .on_key(|app: &mut App, key: &KeyEvent, _: &mut Tx| app.type_in_page(key))
                .children(starting)
                .child(picture)
        }
    };
    let console = browsing.console.then(|| console(&live.said, look));
    col()
        .key("browser")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .child(bar)
        .children(own)
        .children(held)
        .children(tabs)
        .child(shown)
        .children(console)
}

/// How many warnings and errors the page has, once it has any. Opens its console.
fn said_button(said: &[BrowserSaid], look: &Look) -> Option<El> {
    let (theme, texts) = (&look.theme, look.texts);
    if said.is_empty() {
        return None;
    }
    let errors = said.iter().any(|it| it.level == "error" || it.level == "assert");
    let ink = if errors { theme.error } else { theme.attention };
    let sign = if errors { &icons::ALERT_CIRCLE } else { &icons::ALERT_TRIANGLE };
    Some(
        row()
            .key("console")
            .h(size::TARGET)
            .px(6.0)
            .gap(4.0)
            .center_y()
            .radius(size::CONTROL_RADIUS)
            .hover(theme.raised)
            .cursor(Cursor::Pointer)
            .role("button")
            .label(format!("{}: {}", texts.browser_console, said.len()))
            .help(texts.browser_console)
            .focusable(true)
            .on_press(|app: &mut App| app.browser.console = !app.browser.console)
            .child(icon(sign, 14.0).color(ink).a11y_hidden())
            .child(text(said.len().to_string()).font(font::SMALL_MEDIUM).color(ink)),
    )
}

/// The page's warnings and errors, below it.
fn console(said: &[BrowserSaid], look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let close = icon_button(look, &icons::X, texts.browser_console_close)
        .key("close-console")
        .on_press(|app: &mut App| app.browser.console = false);
    let head = row()
        .key("head")
        .w_full()
        .pl(12.0)
        .pr(4.0)
        .center_y()
        .child(text(texts.browser_console).font(font::SMALL_MEDIUM).color(theme.text))
        .child(spacer())
        .child(close);
    let lines = said.iter().enumerate().map(|(at, it)| {
        let error = it.level == "error" || it.level == "assert";
        let (sign, ink) = if error {
            (&icons::ALERT_CIRCLE, theme.error)
        } else {
            (&icons::ALERT_TRIANGLE, theme.attention)
        };
        row()
            .key(format!("said-{at}"))
            .w_full()
            .px(12.0)
            .py(4.0)
            .gap(8.0)
            .child(icon(sign, 14.0).color(ink).a11y_hidden().mt(3.0))
            .child(text(it.text.clone()).font(font::CODE).color(theme.text).wrap().shrink())
    });
    let empty = said.is_empty().then(|| {
        text(texts.browser_console_empty).key("empty").font(font::SMALL).color(theme.muted).px(12.0).py(4.0)
    });
    col()
        .key("browser-console")
        .role("log")
        .label(texts.browser_console)
        .w_full()
        .h(180.0)
        .child(row().key("rule").w_full().h(1.0).fill(theme.line))
        .child(head)
        .child(
            col()
                .key("lines")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .pb(6.0)
                .children(empty)
                .children(lines),
        )
}

/// Zoom, width and colors of the page.
fn view_menu(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let view = app.browser.view;
    let trigger = icon_button(look, &icons::DEVICE_DESKTOP, texts.browser_view).key("view");
    let mut menu = Menu::new("browser-view")
        .label(texts.browser_view)
        .trigger(trigger)
        .placement(Placement::BottomEnd)
        .boundary(crate::view::BELOW_BAR)
        .min_width(200.0)
        .open_state(&app.browser.view_menu, |app: &mut App| &mut app.browser.view_menu)
        .group_label(texts.browser_zoom);
    for zoom in ZOOMS {
        menu = menu.item(
            MenuItem::new(format!("{} %", (zoom * 100.0).round()))
                .key(format!("zoom-{}", (zoom * 100.0).round()))
                .radio((view.zoom - zoom).abs() < 0.01)
                .on_select(move |app: &mut App| app.view_browser(View { zoom, ..app.browser.view })),
        );
    }
    menu = menu.separator().group_label(texts.browser_width);
    for (width, name, sign) in [
        (Width::Fit, texts.browser_width_fit, &icons::DEVICE_DESKTOP),
        (Width::Phone, texts.browser_phone, &icons::DEVICE_MOBILE),
        (Width::Tablet, texts.browser_tablet, &icons::DEVICE_TABLET),
    ] {
        menu = menu.item(
            MenuItem::new(name)
                .key(format!("width-{width:?}").to_lowercase())
                .lead(icon(sign, size::ICON).color(theme.text))
                .radio(view.width == width)
                .on_select(move |app: &mut App| app.view_browser(View { width, ..app.browser.view })),
        );
    }
    menu = menu.separator().group_label(texts.browser_colors);
    for (dark, name, key) in [
        (None, texts.browser_colors_system, "system"),
        (Some(false), texts.browser_light, "light"),
        (Some(true), texts.browser_dark, "dark"),
    ] {
        menu = menu.item(
            MenuItem::new(name)
                .key(format!("colors-{key}"))
                .radio(view.dark == dark)
                .on_select(move |app: &mut App| app.view_browser(View { dark, ..app.browser.view })),
        );
    }
    menu.build(&theme.kit, layer)
}

#[cfg(test)]
mod tests {
    use rune::Mods;

    use super::*;

    #[test]
    fn keys_are_written_or_named_as_the_web_names_them() {
        let written = KeyEvent { key: Key::Text("aß".into()), mods: Mods::default() };
        assert_eq!(input_of(&written), Some(BrowserInput::Write { text: "aß".into() }));
        let all =
            KeyEvent { key: Key::Command('a'), mods: Mods { ctrl: true, cmd: true, ..Mods::default() } };
        let Some(BrowserInput::Key { key, code, number, modifiers }) = input_of(&all) else { panic!() };
        assert_eq!((key.as_str(), code.as_str(), number), ("a", "KeyA", 65));
        assert_eq!(modifiers & 2, 2);
        let enter = KeyEvent { key: Key::Enter, mods: Mods { shift: true, ..Mods::default() } };
        let named = BrowserInput::Key { key: "Enter".into(), code: "Enter".into(), number: 13, modifiers: 8 };
        assert_eq!(input_of(&enter), Some(named));
        let f5 = KeyEvent { key: Key::Function(5), mods: Mods::default() };
        let named = BrowserInput::Key { key: "F5".into(), code: "F5".into(), number: 116, modifiers: 0 };
        assert_eq!(input_of(&f5), Some(named));
        assert_eq!(input_of(&KeyEvent { key: Key::CapsLock, mods: Mods::default() }), None);
    }

    #[test]
    fn a_picture_and_the_page_are_taken_and_an_end_is_said() {
        let live = Mutex::new(Live::default());
        let shown = std::cell::RefCell::new(Vec::new());
        let show = |width, height, rgba: Vec<u8>| shown.borrow_mut().push((width, height, rgba.len()));
        let mut jpeg = Vec::new();
        image::RgbImage::new(4, 2)
            .write_to(&mut std::io::Cursor::new(&mut jpeg), image::ImageFormat::Jpeg)
            .unwrap();
        assert!(take(ScreenBytes::Start, &live, show));
        assert!(take(ScreenBytes::Bytes(BrowserSeen::Picture(jpeg).encode()), &live, show));
        assert_eq!(shown.borrow().last(), Some(&(4, 2, 32)));
        let page = BrowserPage {
            url: "http://localhost:3000/".into(),
            title: "App".into(),
            ..BrowserPage::default()
        };
        assert!(take(ScreenBytes::Bytes(BrowserSeen::Page(page.clone()).encode()), &live, show));
        assert_eq!(lock(&live).page, page);
        assert!(!take(ScreenBytes::Bytes(vec![7]), &live, show));
        assert!(take(ScreenBytes::End(None), &live, show));
        assert_eq!(lock(&live).ended.as_deref(), Some(""));
    }
}
