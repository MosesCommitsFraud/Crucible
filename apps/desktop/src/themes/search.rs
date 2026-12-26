//! Looks for themes other people have shared as extensions on Open VSX, and installs them. Nothing is asked for before
//! the user writes something. How a search follows what is written is that of DevBench, see tools/licenses.toml.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use crucible_kit::Texts;
use rune::{Image, ImageCache, TextEdit, Tx, Waker};

use super::file::Theme;
use super::{Own, Themes};
use crate::app::App;

mod market;
mod package;
#[cfg(test)]
pub mod tests;
mod view;
mod web;

pub use market::Extension;
use market::Sort;
pub use view::{FIELD, fault, or_a_file, question, section};
pub use web::{Curl, Stop, Web};

/// How long the user has to stop writing before it searches.
const PAUSE: Duration = Duration::from_millis(350);
/// How large the picture of an extension is.
const ICON: f32 = 40.0;

#[derive(Clone, Debug, PartialEq)]
pub enum Fault {
    /// A program of the system is missing.
    Program(String),
    Unavailable,
    Slow,
    Unreadable,
    /// It found some, but nothing about them.
    Details,
    Download,
    TooLarge,
    /// The package is not the one Open VSX has.
    Hash,
    Package,
    Other,
    License,
    NoThemes,
    TooMany,
    /// One of the themes cannot be read.
    Theme,
    /// The user has changed the installed ones meanwhile.
    Changed,
    /// Another theme has the key of this one.
    Taken(String),
}

impl Fault {
    pub fn said(&self, texts: &Texts) -> String {
        let said = match self {
            Self::Program(it) => return texts.program_missing.replace("{}", it),
            Self::Taken(it) => return texts.theme_is_installed.replace("{}", it),
            Self::Unavailable => texts.market_unavailable,
            Self::Slow => texts.market_slow,
            Self::Unreadable => texts.market_unreadable,
            Self::Details => texts.market_no_details,
            Self::Download => texts.extension_not_loaded,
            Self::TooLarge => texts.extension_too_large,
            Self::Hash => texts.extension_not_intact,
            Self::Package => texts.extension_not_opened,
            Self::Other => texts.extension_is_other,
            Self::License => texts.extension_license,
            Self::NoThemes => texts.extension_without_themes,
            Self::TooMany => texts.extension_too_many,
            Self::Theme => texts.extension_bad_theme,
            Self::Changed => texts.extension_changed,
        };
        said.to_owned()
    }
}

enum News {
    Found(Result<Vec<Extension>, Fault>),
    /// The picture of the extension with this name.
    Icon(String, Vec<u8>),
    Fetched(Result<Vec<Theme>, Fault>),
}

/// News of the work with this number.
type Numbered = (u64, News);

/// What brings news from other threads into the window.
pub struct Port {
    start: Option<(ImageCache, Waker)>,
    web: Arc<dyn Web>,
    news: (Sender<Numbered>, Receiver<Numbered>),
    count: u64,
}

impl Default for Port {
    fn default() -> Self {
        Self { start: None, web: Arc::new(Curl), news: channel(), count: 0 }
    }
}

impl Port {
    pub fn start(&mut self, waker: Waker) {
        self.start = Some((ImageCache::new(waker.clone()), waker));
    }

    #[cfg(test)]
    pub fn ask(&mut self, web: impl Web + 'static) {
        self.web = Arc::new(web);
    }

    /// Does something away from the window's thread. It ends when what this gives is dropped.
    fn work(&mut self, work: impl FnOnce(&dyn Web, &Stop, &dyn Fn(News)) + Send + 'static) -> Work {
        self.count += 1;
        let (number, stop) = (self.count, Stop::default());
        let (web, news, other) = (self.web.clone(), self.news.0.clone(), stop.clone());
        let waker = self.start.as_ref().map(|it| it.1.clone());
        std::thread::spawn(move || {
            let say = |it| {
                let _ = news.send((number, it));
                if let Some(waker) = &waker {
                    waker();
                }
            };
            work(&*web, &other, &say);
        });
        Work { number, stop }
    }
}

struct Work {
    number: u64,
    stop: Stop,
}

impl Drop for Work {
    fn drop(&mut self) {
        self.stop.set();
    }
}

/// What is looked for, in which order.
type Asked = (String, Sort);

#[derive(Default)]
pub struct Search {
    words: TextEdit,
    sort: Sort,
    found: Option<Vec<Extension>>,
    icons: HashMap<String, Image>,
    fault: Option<Fault>,
    /// The search under way, and the one that brings the pictures of what was found.
    asking: Option<Work>,
    /// When what was written is looked for.
    due: Option<Instant>,
    /// What was looked for last, and what is shown.
    asked: Option<Asked>,
    shown: Option<Asked>,
    searching: bool,
    installing: Option<Installing>,
    /// It is there already. What it replaces may have been changed by the user.
    updating: Option<Extension>,
    /// An installation has ended a search, which goes on after it.
    cut_off: bool,
}

struct Installing {
    of: Extension,
    /// What was there when it began.
    before: Vec<Theme>,
    work: Work,
}

impl Search {
    /// As if it had found these.
    #[cfg(debug_assertions)]
    pub fn still(words: &str, found: Vec<Extension>) -> Self {
        Self { words: TextEdit::new(words), found: Some(found), ..Self::default() }
    }

    fn wanted(&self) -> Asked {
        (self.words.text.trim().to_owned(), self.sort)
    }

    fn is_empty(&self) -> bool {
        self.words.text.trim().is_empty()
    }

    fn is_installing(&self, id: &str) -> bool {
        self.installing.as_ref().is_some_and(|it| it.of.id == id)
    }

    /// Forgets what it knew, but not what is being installed.
    fn clear(&mut self) {
        let (words, sort) = (std::mem::take(&mut self.words), self.sort);
        *self = Self { words, sort, installing: self.installing.take(), ..Self::default() };
    }

    /// The words are others.
    fn write(&mut self, tx: &mut Tx) {
        let known = self.asked.as_ref().is_some_and(|it| it.0 == self.words.text.trim());
        if known && self.due.is_none() {
            return;
        }
        self.due = None;
        if !self.is_empty() {
            self.due = Some(Instant::now() + PAUSE);
            tx.wake_after(PAUSE);
        } else if self.installing.is_none() {
            self.clear();
        }
    }

    /// Looks for what is written unless that is what is shown. What an installation said stays until then.
    fn settle(&mut self, port: &mut Port) {
        if self.installing.is_some() || self.is_empty() {
            return;
        }
        let wanted = Some(self.wanted());
        let other = self.asked != wanted;
        if !other && !self.cut_off {
            return;
        }
        let asks = self.shown != wanted;
        (self.asked, self.cut_off) = (wanted, false);
        if asks || other {
            self.fault = None;
        }
        match asks {
            true => self.ask(port),
            false => (self.asking, self.searching) = (None, false),
        }
    }

    /// Looks for it even if it is shown.
    fn now(&mut self, port: &mut Port) {
        if self.installing.is_some() || self.is_empty() {
            return;
        }
        (self.due, self.fault, self.cut_off) = (None, None, false);
        self.asked = Some(self.wanted());
        self.ask(port);
    }

    fn ask(&mut self, port: &mut Port) {
        let (words, sort) = self.wanted();
        self.searching = true;
        self.asking = Some(port.work(move |web, stop, say| {
            let found = market::search(web, &words, sort, stop);
            let shown = found.clone().unwrap_or_default();
            say(News::Found(found));
            for it in shown {
                let icon = it.icon.as_deref().filter(|_| !stop.is_set());
                if let Some(bytes) = icon.and_then(|url| market::icon(web, url, stop)) {
                    say(News::Icon(it.id, bytes));
                }
            }
        }));
    }
}

impl App {
    fn searching(&mut self) -> Option<(&mut Search, &mut Port)> {
        Some((&mut self.themes.adding.as_mut()?.search, &mut self.theme_port))
    }

    fn write_theme_search(&mut self, tx: &mut Tx) {
        if let Some((search, _)) = self.searching() {
            search.write(tx);
        }
    }

    fn sort_themes(&mut self, at: usize) {
        let Some((search, port)) = self.searching() else { return };
        search.sort = Sort::ALL.get(at).copied().unwrap_or_default();
        if search.due.is_none() {
            search.settle(port);
        }
    }

    /// Looks for one of the words that are offered, again if they are there already.
    fn suggest_themes(&mut self, words: &str, tx: &mut Tx) {
        let Some((search, port)) = self.searching() else { return };
        if search.words.text.trim() == words {
            return search.now(port);
        }
        search.words = TextEdit::new(words);
        search.write(tx);
    }

    /// Enter in the field.
    fn search_themes_now(&mut self) {
        if let Some((search, port)) = self.searching().filter(|it| !it.0.searching) {
            search.now(port);
        }
    }

    /// Takes what has come from other threads, and searches when the user has stopped writing. Whether something is
    /// new.
    pub fn hear_of_themes(&mut self, tx: &mut Tx) -> bool {
        let mut heard = false;
        while let Ok((number, news)) = self.theme_port.news.1.try_recv() {
            heard = true;
            self.hear_theme_news(number, news);
        }
        let Some((search, port)) = self.searching() else { return heard };
        let Some(due) = search.due else { return heard };
        let left = due.saturating_duration_since(Instant::now());
        if !left.is_zero() {
            tx.wake_after(left);
            return heard;
        }
        search.due = None;
        search.settle(port);
        true
    }

    fn hear_theme_news(&mut self, number: u64, news: News) {
        let Some((search, port)) = self.searching() else { return };
        let is = |work: Option<&Work>| work.is_some_and(|it| it.number == number);
        match news {
            News::Found(found) if is(search.asking.as_ref()) => {
                search.searching = false;
                (search.found, search.shown, search.fault) = match found {
                    Ok(found) => (Some(found), search.asked.clone(), search.fault.take()),
                    Err(fault) => (None, None, Some(fault)),
                };
            }
            News::Icon(id, bytes) if is(search.asking.as_ref()) => {
                if let Some((cache, _)) = &port.start {
                    search.icons.insert(id, cache.load_scaled(bytes, ICON, 2.0));
                }
            }
            News::Fetched(fetched) if is(search.installing.as_ref().map(|it| &it.work)) => {
                self.installed_themes(fetched);
            }
            _ => {}
        }
    }

    /// Asks first if it is there already, unless that is what the user has said yes to.
    fn install_themes(&mut self, extension: Extension, again: bool) {
        let collection = extension.collection();
        let before = self.themes.of_collection(&collection);
        let Some((search, port)) = self.searching() else { return };
        search.updating = None;
        search.fault = None;
        if !before.is_empty() && !again {
            search.updating = Some(extension);
            return;
        }
        (search.asking, search.searching, search.cut_off) = (None, false, true);
        let of = extension.clone();
        let work = port.work(move |web, stop, say| say(News::Fetched(package::fetch(web, &extension, stop))));
        search.installing = Some(Installing { of, before, work });
    }

    fn installed_themes(&mut self, fetched: Result<Vec<Theme>, Fault>) {
        let Some(installing) = self.searching().and_then(|it| it.0.installing.take()) else { return };
        let put = |themes: Vec<Theme>| {
            let names: Vec<_> = themes.iter().map(|it| it.name.clone()).collect();
            self.themes.replace(&installing.of.collection(), &installing.before, themes).map(|()| names)
        };
        match fetched.and_then(put) {
            Ok(names) => {
                self.say_themes(&names, !installing.before.is_empty());
                self.settle_halves();
                self.themes.adding = None;
            }
            Err(fault) => {
                let Some((search, port)) = self.searching() else { return };
                if search.is_empty() {
                    search.clear();
                    search.fault = Some(fault);
                    return;
                }
                search.fault = Some(fault);
                if search.due.is_none() {
                    search.settle(port);
                }
            }
        }
    }
}

impl Themes {
    fn of_collection(&self, id: &str) -> Vec<Theme> {
        let of = |it: &&Own| it.theme.collection.as_ref().is_some_and(|it| it.id == id);
        self.own.iter().filter(of).map(|it| it.theme.clone()).collect()
    }

    /// Puts the themes of a collection in the place of those it had, if they are still as they were `before`. One
    /// with the same key stays the same theme, so that it stays in use.
    fn replace(&mut self, collection: &str, before: &[Theme], themes: Vec<Theme>) -> Result<(), Fault> {
        if self.of_collection(collection) != before {
            return Err(Fault::Changed);
        }
        let is_in = |it: &Own| it.theme.collection.as_ref().is_some_and(|it| it.id == collection);
        let other = |theme: &&Theme| self.own.iter().any(|it| !is_in(it) && it.theme.key == theme.key);
        if let Some(theme) = themes.iter().find(other) {
            return Err(Fault::Taken(theme.name.clone()));
        }
        let place = self.own.iter().position(is_in).unwrap_or(self.own.len());
        let (gone, kept): (Vec<Own>, Vec<Own>) = std::mem::take(&mut self.own).into_iter().partition(is_in);
        let highest = gone.iter().chain(&kept).map(|it| it.id).max().unwrap_or(0);
        self.own = kept;
        let mut next = highest;
        let new = themes.into_iter().map(|theme| {
            let id = gone.iter().find(|it| it.theme.key == theme.key).map(|it| it.id);
            let id = id.unwrap_or_else(|| {
                next = next.saturating_add(1);
                next
            });
            Own { id, theme }
        });
        let new: Vec<Own> = new.collect();
        self.own.splice(place..place, new);
        Ok(())
    }
}
