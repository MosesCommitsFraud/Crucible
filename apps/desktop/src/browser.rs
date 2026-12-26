//! The browser beside the chat: Chromium without a window in the daemon of the computer the thread works on, one
//! for each project. The tab shows its pictures and sends back what the user does there, so `localhost` is always
//! where the agent runs.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crucible_client::{ScreenBytes, Screening};
use crucible_proto::{
    BrowserAct, BrowserAsk, BrowserChoices, BrowserColors, BrowserDownload, BrowserInput, BrowserPage,
    BrowserSaid, BrowserSeen, BrowserTab, BrowserWish, Cookies, FilePiece, PointerButton, Time,
};
use rune::{ImageCache, Key, KeyEvent, Mods, Pixels, TextEdit, Tx, Waker};
use rune_kit::MenuState;
use serde::{Deserialize, Serialize};

use crate::app::App;
use crate::link::Whose;
use crate::others::Thing;
use crate::vms::Home;

mod address;
pub use address::file_address;
mod asks;
mod bar;
mod devices;
mod edges;
mod find;
pub mod icons;
mod pages;
mod pane;
mod pointer;
mod servers;
pub mod size;
mod start;
mod taken;
pub mod visits;
pub mod wishes;
mod zoom;

pub use devices::{DeviceMenu, device_name, side_field, turn_button};
pub use pane::{browser, floating};
pub use pointer::Agent;
use size::Size;
use taken::{NotTaken, Taken};

/// The address bar.
pub const ADDRESS: &str = "browser-address";
/// The picture of the page, which takes the keys once it was pressed.
pub const PAGE: &str = "browser-page";
/// At most so many lines of a page's console are kept, the newest.
const MOST_SAID: usize = 200;
/// The zooms offered, in percent of the page's own size.
pub const ZOOMS: [u16; 17] = [25, 33, 50, 67, 75, 80, 90, 100, 110, 125, 150, 175, 200, 250, 300, 400, 500];

/// How the page of a tab is looked at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct View {
    /// In percent, one of [`ZOOMS`].
    pub zoom: u16,
    /// `None` as large as its place.
    pub size: Option<Size>,
    /// The colors the page is asked for; `None` as the system has them.
    pub dark: Option<bool>,
}

impl View {
    fn times(self) -> f32 {
        f32::from(self.zoom) / 100.0
    }

    /// One step larger or smaller.
    fn zoomed(self, larger: bool) -> Self {
        let next = if larger {
            ZOOMS.into_iter().find(|it| *it > self.zoom)
        } else {
            ZOOMS.into_iter().rev().find(|it| *it < self.zoom)
        };
        Self { zoom: next.unwrap_or(self.zoom), ..self }
    }
}

impl Default for View {
    fn default() -> Self {
        Self { zoom: 100, size: None, dark: None }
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
    /// What the page waits for.
    pub ask: Option<BrowserAsk>,
    /// A menu of the page that is open.
    pub choices: Option<BrowserChoices>,
    pub agent: Option<pointer::Agent>,
    /// Files the page gave that the user did not save or refuse yet.
    pub downloaded: Vec<BrowserDownload>,
    /// Pictures and recordings of the page that the user did not take or refuse yet.
    pub taken: Vec<Taken>,
    /// The page is being recorded for the user.
    pub films: bool,
    /// What the daemon was asked for and did not answer yet.
    takes: Option<NotTaken>,
    /// One of them could not be made, and why.
    not_taken: Option<(NotTaken, String)>,
    saving: Option<asks::Saving>,
    /// What is saved after it, by its name there. The pieces do not say which file they are of.
    waiting: VecDeque<(String, asks::Saving)>,
    /// The file that could not be saved.
    lost: Option<String>,
    /// A picture that came from another computer.
    came: Option<taken::Came>,
    pub copied: Option<String>,
    /// The tab the page opened.
    opened: Option<String>,
    /// How often the words that are looked for are in the page, and at which of them it is, or 0.
    found: Option<(u32, u32)>,
    /// How an agent wants the page to look.
    wish: Option<BrowserWish>,
    /// Of a site, until the window takes it.
    icon: Option<(String, Pixels)>,
}

impl Live {
    /// Says which file is to be asked for now, if none is on its way.
    fn keep(&mut self, id: &str, saving: asks::Saving) -> Option<String> {
        self.waiting.push_back((id.to_owned(), saving));
        self.keep_next()
    }

    fn keep_next(&mut self) -> Option<String> {
        if self.saving.is_some() {
            return None;
        }
        let (id, saving) = self.waiting.pop_front()?;
        self.saving = Some(saving);
        Some(id)
    }

    /// The names of what did not come whole yet.
    fn unsaved(&self) -> Vec<&str> {
        self.saving.iter().chain(self.waiting.iter().map(|it| &it.1)).map(|it| it.name.as_str()).collect()
    }
}

/// The room for a page before one was laid out.
const BEFORE: (f32, f32, f32) = (800.0, 600.0, 1.0);

pub struct Browsing {
    cache: Option<Arc<ImageCache>>,
    pub icons: icons::Icons,
    /// The computer and the project whose browser is shown.
    pub place: Option<(Home, Whose)>,
    pub tabs: Vec<BrowserTab>,
    pub shown: Option<String>,
    /// The browser told its tabs.
    listed: bool,
    /// The tab that is shown while the browser did not name it yet.
    fresh: Option<String>,
    /// Those the user closed, until the browser did it.
    closing: HashSet<String>,
    /// How the tab is looked at that opens next.
    pub next: Option<View>,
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
    /// The page that was noted last as one the user looked at.
    visited: Option<String>,
    pub live: Arc<Mutex<Live>>,
    /// Filled once the daemon's link has started it. Dropping it stops the pictures.
    pub screening: Arc<Mutex<Option<Screening>>>,
    pub pixels: Pixels,
    /// Points wide and high of the page, and pixels a point of its pictures.
    pub size: (u32, u32, f32),
    /// Of the shown tab.
    pub view: View,
    /// Of the tabs that are looked at differently than a new one.
    views: HashMap<String, View>,
    pub menu: MenuState,
    /// The colors to choose from are open beside the menu.
    colors: bool,
    /// The same for the profiles.
    profiles: bool,
    pub devices: MenuState,
    /// A side of the page's size while it is written, and what the other one stays in proportion to.
    side: Option<(size::Side, TextEdit)>,
    keeps_shape: bool,
    /// The size of the page when the drag of one of its edges began, and how large a point of it was on the screen.
    dragged: Option<(size::Size, f32)>,
    /// What can be tried is shown where a page did not come.
    details: bool,
    /// The page's console is open below it.
    pub console: bool,
    answering: asks::Answering,
    /// What is looked for in the page, while the field for it is open.
    finding: Option<TextEdit>,
    /// Points wide and high of the picture's place, and pixels a point of the window.
    room: (f32, f32, f32),
    /// How wide the page is drawn above the chat. It keeps its size there.
    floats: Option<f32>,
    at: (f32, f32),
    held: PointerButton,
    /// When and where the last press was, of which button, and how many came quickly there.
    pressed: Option<(Instant, (f32, f32), PointerButton, u8)>,
    /// When the page was made larger or smaller, while that is said.
    zoomed: Option<Time>,
    /// The page that had opened the one that was shown and is gone.
    back_to: Option<String>,
}

impl Default for Browsing {
    fn default() -> Self {
        Self {
            cache: None,
            icons: icons::Icons::default(),
            place: None,
            tabs: Vec::new(),
            shown: None,
            listed: false,
            fresh: None,
            closing: HashSet::new(),
            next: None,
            failed: None,
            missing: false,
            installing: false,
            controlled: false,
            address: TextEdit::new(""),
            editing: false,
            visited: None,
            live: Arc::default(),
            screening: Arc::default(),
            pixels: Pixels::new(),
            size: (800, 600, 1.0),
            view: View::default(),
            views: HashMap::new(),
            menu: MenuState::default(),
            colors: false,
            profiles: false,
            devices: MenuState::default(),
            side: None,
            keeps_shape: false,
            dragged: None,
            details: false,
            console: false,
            answering: asks::Answering::default(),
            finding: None,
            room: BEFORE,
            floats: None,
            at: (0.0, 0.0),
            held: PointerButton::None,
            pressed: None,
            zoomed: None,
            back_to: None,
        }
    }
}

impl View {
    fn with(self, wish: BrowserWish) -> Self {
        let size = match wish.size {
            Some((width, height)) => Some(Size::free(width as f32, height as f32)),
            None => self.size.filter(|_| !wish.fill),
        };
        let dark = match wish.colors {
            Some(BrowserColors::Light) => Some(false),
            Some(BrowserColors::Dark) => Some(true),
            Some(BrowserColors::System) => None,
            None => self.dark,
        };
        Self { size, dark, ..self }
    }
}

impl Browsing {
    /// A page that does not change, for the scenes.
    pub fn still(place: (Home, Whose), tabs: Vec<BrowserTab>, page: BrowserPage, pixels: Pixels) -> Self {
        let address = TextEdit::new(page.url.clone());
        let shown = tabs.last().map(|it| it.id.clone());
        let live = Arc::new(Mutex::new(Live { page, ..Live::default() }));
        let (wide, high) = pixels.size();
        let (size, room) = ((wide, high, 1.0), (wide as f32, high as f32, 1.0));
        Self {
            place: Some(place),
            tabs,
            shown,
            listed: true,
            address,
            live,
            pixels,
            size,
            room,
            ..Self::default()
        }
    }

    pub fn start(&mut self, waker: Waker) {
        self.cache = Some(Arc::new(ImageCache::new(waker)));
    }

    /// How many points of the window a point of the page takes. One of its own size fills its place as far as its
    /// shape lets it.
    fn shown_at(&self) -> f32 {
        if let Some(wide) = self.floats {
            return wide / self.size.0.max(1) as f32;
        }
        let fit = self.view.size.map_or(1.0, |it| {
            let room = self.room_of_page();
            (room.0 / f32::from(it.width)).min(room.1 / f32::from(it.height)).clamp(0.05, 1.0)
        });
        fit * self.view.times()
    }

    /// Where the page begins in its place: one that is smaller stands in the middle.
    fn corner(&self) -> (f32, f32) {
        if self.floats.is_some() {
            return (0.0, 0.0);
        }
        let times = self.shown_at();
        let before = |room: f32, points: u32| ((room - points as f32 * times) / 2.0).max(0.0);
        let room = self.room_of_page();
        ((self.room.0 - room.0) / 2.0 + before(room.0, self.size.0), before(room.1, self.size.1))
    }

    /// The place without what a page of its own size is dragged by.
    fn room_of_page(&self) -> (f32, f32) {
        let rail = if self.view.size.is_some() { edges::RAIL } else { 0.0 };
        ((self.room.0 - 2.0 * rail).max(1.0), (self.room.1 - rail).max(1.0))
    }

    fn place_wide(&self) -> f32 {
        self.floats.unwrap_or(self.room.0)
    }

    /// The shape of what is shown.
    pub fn page_size(&self) -> (f32, f32) {
        (self.size.0.max(1) as f32, self.size.1.max(1) as f32)
    }

    #[cfg(test)]
    pub fn keep_shape(&mut self, keeps: bool) {
        self.keeps_shape = keeps;
    }

    /// Whether there is something to look at.
    pub fn has_page(&self) -> bool {
        let live = lock(&self.live);
        self.failed.is_none() && live.ended.is_none() && live.page.shows()
    }

    /// The page as large as its place or of its own size, in points of the page at the zoom.
    fn size_page(&mut self, always: bool) {
        let ((wide, high, scale), view) = (self.room, self.view);
        let (wide, high) = view.size.map_or((wide, high), |it| (it.width.into(), it.height.into()));
        let times = view.times();
        // Chromium draws no sharper than this.
        let drawn = (scale * self.shown_at()).clamp(0.5, 2.0);
        let points = |it: f32| (it / times).round().max(1.0) as u32;
        let size = (points(wide), points(high), drawn);
        if always || size != self.size {
            self.size = size;
            let mobile = view.size.is_some_and(|it| it.device.is_some());
            self.send(&BrowserInput::Size { width: size.0, height: size.1, scale: drawn, mobile });
        }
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
            live.found = None;
            had
        }
        Some(BrowserSeen::Asks(ask)) => {
            lock(live).ask = ask;
            true
        }
        Some(BrowserSeen::Choices(choices)) => {
            lock(live).choices = choices;
            true
        }
        Some(BrowserSeen::Copied(words)) => {
            lock(live).copied = Some(words);
            true
        }
        Some(BrowserSeen::Downloaded(given)) => {
            lock(live).downloaded.push(given);
            true
        }
        Some(BrowserSeen::Taken(taken)) => {
            lock(live).hear_taken(taken);
            true
        }
        Some(BrowserSeen::Opened(tab)) => {
            lock(live).opened = Some(tab);
            true
        }
        Some(BrowserSeen::Found(count)) => {
            lock(live).found = Some((count, 0));
            true
        }
        Some(BrowserSeen::FoundAt(at)) => {
            if let Some(found) = &mut lock(live).found {
                found.1 = at;
            }
            true
        }
        Some(BrowserSeen::Wish(wish)) => {
            lock(live).wish.get_or_insert_default().add(wish);
            true
        }
        Some(BrowserSeen::Icon(icon)) => {
            let read = icons::read(&icon);
            let came = read.is_some();
            lock(live).icon = read;
            came
        }
        Some(BrowserSeen::Agent(at)) => {
            let mut live = lock(live);
            let count = live.agent.map_or(0, |it| it.count + 1);
            live.agent = Some(pointer::Agent { at, since: Instant::now(), count });
            true
        }
        Some(BrowserSeen::Piece(piece)) => {
            let mut live = lock(live);
            let Some(saving) = &mut live.saving else { return false };
            let written = match piece {
                FilePiece::More(bytes) if saving.write(&bytes).is_ok() => return false,
                FilePiece::End => true,
                _ => false,
            };
            saving.whole = written;
            let Some(mut saving) = live.saving.take() else { return false };
            if written {
                live.came = saving.came();
                return live.came.is_some() || !live.waiting.is_empty();
            }
            live.lost = Some(saving.name.clone());
            true
        }
        None => false,
    }
}

impl App {
    /// Where the browser of the open thread runs.
    pub(crate) fn browser_place(&self) -> Option<(Home, Whose)> {
        let thread = self.thread()?;
        // Started by another agent, it has an empty one of its own, unless the user shares the logins.
        let shared =
            self.machine.groups_off.as_ref().is_some_and(|off| !off.iter().any(|it| it == "browser-logins"));
        let own = self.tasks.contains_key(&thread.id) && !shared;
        let profile = self.profiles.get(&thread.id).copied();
        Some((self.home_of(Thing::Thread(thread.id)), (thread.project, own.then_some(thread.id), profile)))
    }

    /// The profile that is used beside the open thread.
    pub(crate) fn profile_beside(&self) -> Cookies {
        let chosen = self.thread().and_then(|it| self.profiles.get(&it.id)).copied();
        chosen.unwrap_or_else(|| self.usual_profile())
    }

    /// Shows the browser with another profile beside the open thread.
    pub fn profiles_offered(&self) -> Vec<Cookies> {
        let made = self.state.defaults.profiles.iter().map(|it| Cookies::Named(it.id));
        std::iter::once(Cookies::Usual).chain(made).chain([Cookies::Incognito]).collect()
    }

    pub fn browse_as(&mut self, profile: Cookies) {
        let Some(thread) = self.thread().map(|it| it.id) else { return };
        if profile == self.usual_profile() {
            self.profiles.remove(&thread);
        } else {
            self.profiles.insert(thread, profile);
        }
        self.open_browser();
    }

    /// What the profile kept is deleted and its browser ended. Where it was shown, an empty one starts, or another if
    /// the profile is gone too.
    pub fn browser_profile_emptied(&mut self, profile: Cookies, removed: bool) {
        let shown = self.profile_beside() == profile;
        if removed {
            self.profiles.retain(|_, it| *it != profile);
        }
        if shown {
            self.browse_anew();
        }
    }

    /// The browser that is shown is another one from now on.
    pub fn browse_anew(&mut self) {
        self.browser.place = None;
        if self.beside() && self.panel.shown.is_browser() {
            self.open_browser();
        }
    }

    /// Shows the browser of the open thread's project, started if it is not yet.
    pub fn open_browser(&mut self) {
        let place = self.browser_place();
        if place == self.browser.place && self.browser.failed.is_none() {
            return;
        }
        let (cache, icons) = (self.browser.cache.take(), std::mem::take(&mut self.browser.icons));
        let (size, room, views) =
            (self.browser.size, self.browser.room, std::mem::take(&mut self.browser.views));
        let view = self.settings.browsing.view();
        self.browser =
            Browsing { cache, icons, place: place.clone(), size, view, views, room, ..Browsing::default() };
        if let (Some(link), Some((home, project))) = (&self.link, place) {
            link.browse(home.as_deref(), project, BrowserAct::List);
        }
        self.look_at_programs();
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
        browsing.take_tabs(tabs);
        let begun = !std::mem::replace(&mut browsing.listed, true);
        let ours = self.browser_place() == self.browser.place;
        let browsing = &mut self.browser;
        let asked = match self.panel.shown {
            crate::tabs::Tab::Page(id) if ours => browsing.tabs.iter().find(|it| it.id == id.text()),
            _ => None,
        };
        let wanted = match (&opened, &browsing.shown) {
            (Some(opened), _) => Some(opened.clone()),
            (None, Some(_)) => None,
            (None, None) => asked.or(browsing.next_page()).map(|it| it.id.clone()),
        };
        if let Some((tab, view)) = opened.zip(browsing.next.take_if(|_| wanted.is_some())) {
            browsing.views.insert(tab, view);
        }
        if let Some(tab) = wanted {
            self.show_browser_tab(tab);
        }
        self.follow_pages(begun);
    }

    fn show_browser_tab(&mut self, tab: String) {
        let Some((home, project)) = self.browser.place.clone() else { return };
        let Some(cache) = self.browser.cache.clone().filter(|_| self.link.is_some()) else { return };
        // What is still on its way ends with the page it came from.
        let lost = lock(&self.browser.live).unsaved().join(", ");
        if !lost.is_empty() {
            self.not_saved(&lost);
        }
        let Some(link) = &self.link else { return };
        let browsing = &mut self.browser;
        (browsing.live, browsing.screening, browsing.pixels) =
            (Arc::default(), Arc::default(), Pixels::new());
        (browsing.shown, browsing.editing, browsing.address) = (Some(tab.clone()), false, TextEdit::new(""));
        (browsing.zoomed, browsing.back_to) = (None, None);
        browsing.view = browsing.views.get(&tab).copied().unwrap_or(self.settings.browsing.view());
        browsing.side = None;
        browsing.size_page(false);
        let (live, target, report) = (Arc::clone(&browsing.live), browsing.pixels.clone(), link.reporter());
        let sink = move |bytes: ScreenBytes| {
            let show = |width, height, rgba: Vec<u8>| cache.rgba_into(&target, width, height, rgba);
            if take(bytes, &live, show) {
                report(crate::link::News::Drawn);
            }
        };
        link.browser_tab(home.as_deref(), project, &tab, browsing.size, sink);
        self.turn_to_page(&tab);
    }

    /// The link started it.
    pub fn browser_shown(&mut self, tab: &str, screening: Screening) {
        if self.browser.shown.as_deref() == Some(tab) {
            *self.browser.screening.lock().unwrap_or_else(PoisonError::into_inner) = Some(screening);
            // A tab begins as large as its place and in the system's colors.
            let view = self.browser.view;
            if view.size.is_some() {
                self.browser.size_page(true);
            }
            if view.dark.is_some() {
                self.browser.send(&BrowserInput::Scheme { dark: view.dark });
            }
        }
    }

    /// Something new came from the tab: the address follows the page unless the user writes there.
    pub fn browser_seen(&mut self) {
        let (page, tabs, wish, icon) = {
            let mut live = lock(&self.browser.live);
            (live.page.clone(), live.tabs.take(), live.wish.take(), live.icon.take())
        };
        if let Some(icon) = icon {
            self.keep_icon(icon);
        }
        if let Some(wish) = wish {
            self.view_browser(self.browser.view.with(wish));
        }
        self.note_visit(&page);
        // The empty tab waits for an address.
        let url = if page.url == "about:blank" { String::new() } else { page.url };
        if let Some(tabs) = tabs {
            self.browser.take_tabs(tabs);
            if let Some(tab) = self.browser.next_page().filter(|_| self.browser.shown.is_none()) {
                self.show_browser_tab(tab.id.clone());
            }
            self.follow_pages(false);
        }
        if !self.browser.editing && self.browser.address.text != url {
            self.browser.address = TextEdit::new(url);
        }
    }

    /// A page that came is offered again in an empty tab. Not what an agent does in a browser of its own, and not
    /// what is to leave no trace.
    fn note_visit(&mut self, page: &BrowserPage) {
        let Some((_, (project, own, _))) = self.browser.place else { return };
        if page.loading
            || page.failed.is_some()
            || own.is_some()
            || self.profile_beside() == Cookies::Incognito
        {
            return;
        }
        if self.browser.visited.as_ref() != Some(&page.url) {
            self.browser.visited = Some(page.url.clone());
            self.visits.note(project, &page.url, &page.title, self.now);
        } else {
            self.visits.name(project, &page.url, &page.title);
        }
    }

    /// Goes to `url` in the tab that is shown, or in a new one where there is none.
    fn go_in_browser(&mut self, url: String) {
        if self.browser.shown.is_some() {
            self.browser.send(&BrowserInput::Go { url });
        } else {
            self.act_on_browser(BrowserAct::Open { url });
        }
    }

    pub fn act_on_browser(&mut self, act: BrowserAct) {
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
        self.show_tab(self.page_tab(), tx);
        self.act_on_browser(BrowserAct::Open { url });
    }

    fn go_to_address(&mut self, tx: &mut Tx) {
        let written = self.browser.address.text.trim().to_owned();
        if written.is_empty() {
            return;
        }
        let Some(url) = address::resolve(&written, self.settings.browsing.searches()) else {
            let said = self.texts(self.language.as_deref()).browser_no_address;
            self.problem = Some(crate::reason::own(&said));
            return;
        };
        self.browser.editing = false;
        self.go_in_browser(url);
        tx.focus(PAGE, false);
    }

    /// The keyboard came to the address bar or left it. What was written there and not gone to is given up.
    fn at_address(&mut self, inside: bool) {
        self.browser.editing = inside;
        if !inside {
            self.browser_seen();
        }
    }

    /// The place of the picture changed: the page gets the same size.
    fn browser_laid_out(&mut self, width: f32, height: f32, scale: f32) {
        (self.browser.room, self.browser.floats) = ((width, height, scale), None);
        self.browser.size_page(false);
    }

    /// The same above the chat, where the page stays as large as it was. One that was not shown before gets the size
    /// of a usual window.
    fn browser_floated(&mut self, width: f32, scale: f32) {
        self.browser.floats = Some(width);
        if self.browser.room == BEFORE {
            self.browser.room = (1280.0, 800.0, scale);
            self.browser.floats = None;
            self.browser.size_page(false);
            self.browser.floats = Some(width);
        }
    }

    pub fn view_browser(&mut self, view: View) {
        let was = self.browser.view;
        self.browser.view = view;
        if let Some(tab) = self.browser.shown.clone() {
            self.browser.views.insert(tab, view);
        }
        self.browser.side = None;
        if view.dark != was.dark {
            self.browser.send(&BrowserInput::Scheme { dark: view.dark });
        }
        self.browser.size_page(view.size != was.size);
    }

    /// From points of the picture's place to points of the page.
    pub(crate) fn in_page(&self, x: f32, y: f32) -> (f32, f32) {
        let ((left, above), times) = (self.browser.corner(), self.browser.shown_at());
        ((x - left) / times, (y - above) / times)
    }

    fn point_in_page(&mut self, x: f32, y: f32) {
        let (x, y) = self.in_page(x, y);
        self.browser.at = (x, y);
        self.browser.send(&BrowserInput::Move { x, y });
    }

    /// Pressed and let go.
    fn click_in_page(&mut self, button: PointerButton, mods: Mods) {
        self.press_in_page(true, button, mods);
        self.press_in_page(false, button, mods);
    }

    /// The buttons at the side of a mouse go through the pages of a tab.
    fn step_in_pages(&mut self, forward: bool) {
        let goes = {
            let live = lock(&self.browser.live);
            if forward { live.page.forward } else { live.page.back }
        };
        if goes {
            self.browser.send(if forward { &BrowserInput::Forward } else { &BrowserInput::Back });
        }
    }

    fn press_in_page(&mut self, down: bool, button: PointerButton, mods: Mods) {
        let modifiers = held(mods);
        let browsing = &mut self.browser;
        let (x, y) = browsing.at;
        let clicks = if down {
            let now = Instant::now();
            let near = |(was, (px, py), last, _): &(Instant, (f32, f32), PointerButton, u8)| {
                *last == button
                    && now.duration_since(*was) < Duration::from_millis(500)
                    && (px - x).abs() < 4.0
                    && (py - y).abs() < 4.0
            };
            let clicks = browsing.pressed.filter(near).map_or(1, |it| it.3 % 3 + 1);
            browsing.pressed = Some((now, (x, y), button, clicks));
            browsing.held = button;
            clicks
        } else {
            browsing.held = PointerButton::None;
            browsing.pressed.map_or(1, |it| it.3)
        };
        let input = if down {
            BrowserInput::Press { x, y, button, clicks, modifiers }
        } else {
            BrowserInput::Release { x, y, button, clicks, modifiers }
        };
        browsing.send(&input);
    }

    fn type_in_page(&mut self, key: &KeyEvent, tx: &mut Tx) -> bool {
        // The page takes Tab as well, so there has to be another way out of it.
        if key.key == Key::Escape && key.mods.shift {
            tx.focus(ADDRESS, true);
            return true;
        }
        let Some(input) = input_of(key) else { return false };
        // The clipboard where the browser runs is not the user's.
        if matches!(&input, BrowserInput::Key { key, modifiers: 2 | 4, .. } if key.eq_ignore_ascii_case("v"))
        {
            tx.read_clipboard(|app: &mut App, found, _| {
                let text = found.text().to_owned();
                if !text.is_empty() {
                    app.browser.send(&BrowserInput::Write { text });
                }
            });
            return true;
        }
        self.browser.send(&input);
        true
    }
}

/// The modifiers as the web counts them.
fn held(mods: Mods) -> u8 {
    let meta = mods.logo || (cfg!(target_os = "macos") && mods.cmd);
    u8::from(mods.alt) | u8::from(mods.ctrl) << 1 | u8::from(meta) << 2 | u8::from(mods.shift) << 3
}

/// What the page gets for a key: text as it is written, other keys by their names on the web.
pub fn input_of(event: &KeyEvent) -> Option<BrowserInput> {
    let mods = event.mods;
    let meta = mods.logo || (cfg!(target_os = "macos") && mods.cmd);
    // On Windows, AltGr arrives as Ctrl and Alt together, and writes.
    let shortcut = (mods.ctrl && !mods.alt) || meta;
    let modifiers = held(mods);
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
    fn what_an_agent_wishes_changes_only_what_it_said() {
        let view = View { zoom: 150, size: Size::of(0), dark: None };
        let dark = view.with(BrowserWish { colors: Some(BrowserColors::Dark), ..Default::default() });
        assert_eq!((dark.zoom, dark.size, dark.dark), (150, view.size, Some(true)));
        let small = dark.with(BrowserWish { size: Some((400, 300)), ..Default::default() });
        assert_eq!((small.size, small.dark), (Some(Size::free(400.0, 300.0)), Some(true)));
        assert_eq!(small.with(BrowserWish { fill: true, ..Default::default() }).size, None);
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

    #[test]
    fn a_download_goes_where_the_user_wants_it_or_leaves_nothing() {
        let folder = tempfile::tempdir().unwrap();
        let live = Mutex::new(Live::default());
        let come = |piece| take(ScreenBytes::Bytes(BrowserSeen::Piece(piece).encode()), &live, |_, _, _| {});
        // Nobody wants it.
        assert!(!come(FilePiece::End));
        for (end, left) in [(FilePiece::End, Some("one two")), (FilePiece::Failed, None)] {
            let path = folder.path().join("a.txt");
            lock(&live).saving = Some(asks::Saving::new("a.txt", asks::Goal::file(path.clone()).unwrap()));
            come(FilePiece::More(b"one ".to_vec()));
            come(FilePiece::More(b"two".to_vec()));
            assert_eq!(come(end), left.is_none());
            assert_eq!(std::fs::read_to_string(path).ok().as_deref(), left);
            assert_eq!(lock(&live).lost.take().is_some(), left.is_none());
        }
    }

    #[test]
    fn a_second_download_waits_until_the_first_is_whole() {
        let folder = tempfile::tempdir().unwrap();
        let live = Mutex::new(Live::default());
        let come = |piece| take(ScreenBytes::Bytes(BrowserSeen::Piece(piece).encode()), &live, |_, _, _| {});
        let path = |name: &str| folder.path().join(name);
        let saving = |name: &str| asks::Saving::new(name, asks::Goal::file(path(name)).unwrap());
        assert_eq!(lock(&live).keep("1", saving("a")), Some("1".to_owned()));
        come(FilePiece::More(b"one".to_vec()));
        // Its pieces do not say which file they are of.
        assert_eq!(lock(&live).keep("2", saving("b")), None);
        come(FilePiece::More(b" more".to_vec()));
        assert!(come(FilePiece::End), "the window asks for the next");
        assert_eq!(lock(&live).keep_next(), Some("2".to_owned()));
        come(FilePiece::More(b"two".to_vec()));
        assert!(!come(FilePiece::End));
        assert_eq!(lock(&live).keep_next(), None);
        assert_eq!(["a", "b"].map(|it| std::fs::read_to_string(path(it)).unwrap()), ["one more", "two"]);
        // What is still on its way is lost with the page.
        lock(&live).keep("3", saving("c"));
        lock(&live).keep("4", saving("d"));
        assert_eq!(lock(&live).unsaved(), ["c", "d"]);
    }
}
