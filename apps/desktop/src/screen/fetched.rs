//! Files that were copied on a desktop over RDP. Few come right away, like text. Many wait above the picture until the
//! user fetches them.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crucible_client::Profile;
use crucible_kit::{Button, Kind, Look, Size};
use crucible_rdp::{Desktop, Offer};
use crucible_theme::{font, icons};
use rune::{El, Tx, row, text};

use super::remote::Remote;
use super::view::sign;
use super::{Screen, Shows, lock};
use crate::storage::bytes;

/// The most that comes without being asked for.
const LITTLE: u64 = 100_000_000;
/// How long what was fetched can still be pasted.
const KEPT: Duration = Duration::from_secs(24 * 60 * 60);

/// What is said of the files that were copied there last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Files {
    pub offer: Offer,
    pub now: Now,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Now {
    Waiting,
    /// So many bytes are here.
    Coming(u64),
    Here,
    Failed,
}

impl Files {
    fn is_coming(self) -> bool {
        matches!(self.now, Now::Coming(_))
    }

    fn is_little(self) -> bool {
        self.offer.is_sure && self.offer.bytes <= LITTLE
    }
}

impl Remote {
    /// Files were copied there, or can no longer be fetched. True if they are to be fetched right away.
    pub(super) fn offered(&mut self, offer: Option<Offer>) -> bool {
        let files = offer.map(|offer| Files { offer, now: Now::Waiting });
        // What comes already is not given up for something new.
        if self.files.is_some_and(Files::is_coming) {
            self.next = files;
            return false;
        }
        self.files = files;
        files.is_some_and(Files::is_little)
    }

    pub(super) fn came(&mut self, bytes: u64) {
        if let Some(files) = self.files.as_mut().filter(|it| it.is_coming()) {
            files.now = Now::Coming(bytes);
        }
    }

    /// All are here, or they could not be fetched. True if the next are to be fetched right away.
    pub(super) fn done(&mut self, is_here: bool) -> bool {
        let Some(files) = self.files.as_mut().filter(|it| it.is_coming()) else { return false };
        files.now = if is_here { Now::Here } else { Now::Failed };
        if is_here && files.is_little() {
            self.files = None;
        }
        self.next.take().is_some_and(|it| self.offered(Some(it.offer)))
    }

    pub(super) fn fetch(&mut self) {
        let (Some(desktop), Some(files)) = (&self.desktop, &mut self.files) else { return };
        match Profile::from_environment() {
            Ok(profile) => {
                desktop.fetch(folder(profile.data()).join(unused()));
                files.now = Now::Coming(0);
            }
            Err(error) => {
                eprintln!("no folder for copied files: {error}");
                files.now = Now::Failed;
            }
        }
    }

    fn stop(&mut self) {
        self.desktop.iter().for_each(Desktop::stop_fetching);
        (self.files, self.next) = (None, None);
    }
}

fn folder(data: &Path) -> PathBuf {
    data.join("copied")
}

/// A name that nothing in the folder has.
fn unused() -> String {
    let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
    format!("{}-{}", since.as_micros(), std::process::id())
}

/// Deletes what was fetched long ago.
pub fn tidy(data: &Path) {
    let Ok(all) = fs::read_dir(folder(data)) else { return };
    for it in all.flatten() {
        let changed = it.metadata().and_then(|it| it.modified());
        let is_old = |it| SystemTime::now().duration_since(it).is_ok_and(|it| it > KEPT);
        if changed.is_ok_and(is_old)
            && let Err(error) = fs::remove_dir_all(it.path())
        {
            eprintln!("files that were copied stay: {error}");
        }
    }
}

impl Screen {
    fn fetch(&mut self) {
        lock(&self.live).remote.fetch();
    }

    fn stop_fetching(&mut self) {
        lock(&self.live).remote.stop();
    }
}

/// What is said of them above the picture, with what can be done.
pub fn part<S: Shows>(files: Files, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let Files { offer, now } = files;
    let size = bytes(offer.bytes, texts);
    let said = |it: String, color| text(it).key("files").role("status").font(font::SMALL).color(color);
    let on = |act: fn(&mut Screen)| {
        move |it: &mut S, _: &mut Tx| {
            if let Some(screen) = it.screen() {
                act(screen);
            }
        }
    };
    match now {
        Now::Waiting => {
            let files = (texts.files)(offer.files);
            let what = if offer.is_sure { format!("{files}, {size}") } else { files };
            Button::new(&texts.screen_fetch.replacen("{}", &what, 1))
                .kind(Kind::Outline)
                .size(Size::Compact)
                .build(look, on(Screen::fetch))
                .key("fetch")
        }
        Now::Coming(here) => {
            let here = bytes(here, texts);
            let much = if offer.is_sure {
                texts.screen_fetching.replacen("{}", &here, 1).replacen("{}", &size, 1)
            } else {
                here
            };
            let stop = sign(&icons::X, texts.cancel).build(look, on(Screen::stop_fetching)).key("stop");
            row().key("fetching").gap(4.0).center_y().child(said(much, t.muted_foreground)).child(stop)
        }
        Now::Here => said(texts.screen_fetched.to_owned(), t.muted_foreground),
        Now::Failed => said(texts.screen_not_fetched.to_owned(), t.destructive_foreground),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offer(bytes: u64) -> Option<Offer> {
        Some(Offer { files: 2, bytes, is_sure: true })
    }

    #[test]
    fn little_comes_by_itself_and_much_waits() {
        let mut it = Remote::default();
        assert!(it.offered(offer(LITTLE)));
        assert!(!it.offered(offer(LITTLE + 1)));
        assert!(!it.offered(Some(Offer { files: 1, bytes: 0, is_sure: false })), "it may be anything");
        assert_eq!(it.files.map(|it| it.now), Some(Now::Waiting));
        assert!(!it.offered(None) && it.files.is_none());
    }

    #[test]
    fn what_comes_is_not_given_up_for_something_new() {
        let mut it = Remote::default();
        it.offered(offer(LITTLE + 1));
        it.files.as_mut().unwrap().now = Now::Coming(0);
        assert!(!it.offered(offer(5)));
        it.came(7);
        assert_eq!(it.files.map(|it| (it.offer.bytes, it.now)), Some((LITTLE + 1, Now::Coming(7))));
        assert!(it.done(true), "the new ones are few");
        assert_eq!(it.files.map(|it| it.offer.bytes), Some(5));
        // Nobody has to hear that little is here.
        it.files.as_mut().unwrap().now = Now::Coming(0);
        assert!(!it.done(true) && it.files.is_none());
        it.offered(offer(5));
        it.files.as_mut().unwrap().now = Now::Coming(0);
        assert!(!it.done(false));
        assert_eq!(it.files.map(|it| it.now), Some(Now::Failed));
    }

    #[test]
    fn only_what_is_old_is_deleted() {
        let data = tempfile::tempdir().unwrap();
        let place = folder(data.path()).join("a");
        fs::create_dir_all(&place).unwrap();
        fs::write(place.join("b"), "c").unwrap();
        tidy(data.path());
        assert!(place.join("b").exists());
    }
}
