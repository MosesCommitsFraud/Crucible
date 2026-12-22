//! The pictures of the people who write pull requests and issues. The server of a project has one at the name of each.
//! They are asked for when they are first drawn, away from the window's thread.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};

use crucible_proto::{Failure, Issue, IssueDetail, ProjectId, Pull, PullDetail, PullOptions, Remark};
use rune::{Image, ImageCache, Waker};

use crate::app::App;
use crate::themes::search::{Curl, Stop, Web};

/// How large a picture is kept, in points, and how large it is asked for, in pixels.
const KEPT: f32 = 24.0;
const ASKED: u32 = 64;
const BYTES: usize = 1 << 20;
const SECONDS: u32 = 15;
/// How many are asked for at a time.
const HANDS: usize = 4;

/// The address of a picture and what was there.
type Found = (String, Vec<u8>);

#[derive(Default)]
struct Faces {
    cache: Option<ImageCache>,
    asks: Option<Sender<String>>,
    found: Option<Receiver<Found>>,
    /// The address of each one's picture, by the name in small letters.
    places: HashMap<String, String>,
    /// By address. `None` while it is asked for, and for good if there is none.
    images: HashMap<String, Option<Image>>,
    ready: usize,
}

thread_local! {
    /// Every part of the window draws the same ones, and only its thread draws.
    static FACES: RefCell<Faces> = RefCell::default();
}

/// Tests ask nobody.
pub fn start(waker: Waker) {
    if cfg!(test) {
        return;
    }
    let (asks, asked) = channel::<String>();
    let (news, found) = channel();
    let asked = Arc::new(Mutex::new(asked));
    for _ in 0..HANDS {
        let (asked, news, waker) = (asked.clone(), news.clone(), waker.clone());
        std::thread::spawn(move || {
            loop {
                let next = asked.lock().unwrap_or_else(PoisonError::into_inner).recv();
                let Ok(url) = next else { return };
                let bytes = Curl.get(&url, BYTES, SECONDS, &Stop::default());
                let bytes = bytes.ok().filter(|it| is_picture(it));
                if bytes.is_some_and(|it| news.send((url, it)).is_ok()) {
                    waker();
                }
            }
        });
    }
    FACES.with_borrow_mut(|it| {
        (it.cache, it.asks, it.found) = (Some(ImageCache::new(waker)), Some(asks), Some(found));
    });
}

impl App {
    pub fn seen_in<'a>(&self, project: ProjectId, people: impl IntoIterator<Item = &'a String>) {
        let home = self.repositories.get(&project).and_then(Option::as_ref).and_then(|it| it.home.as_deref());
        let home = home.map(|it| format!("https://{it}")).unwrap_or_default();
        learn(&home, people.into_iter().map(String::as_str));
    }

    pub fn saw_pulls(&self, pulls: &[Pull]) {
        pulls.iter().for_each(|it| learn(&it.url, [it.author.as_str()]));
    }

    pub fn saw_pull(&self, project: ProjectId, found: &Result<PullDetail, Failure>) {
        let Ok(it) = found else { return };
        self.saw_pulls(it.pull.as_deref().map_or(&[], std::slice::from_ref));
        self.saw_remarks(project, it.remarks.iter().chain(it.discussions.iter().flat_map(|it| &it.remarks)));
        self.seen_in(project, it.reviewers.iter().chain(&it.assignees));
    }

    pub fn saw_issues(&self, project: ProjectId, issues: &[Issue]) {
        issues.iter().for_each(|it| self.seen_in(project, it.assignees.iter().chain([&it.author])));
    }

    pub fn saw_issue(&self, project: ProjectId, found: &Result<IssueDetail, Failure>) {
        let Ok(it) = found else { return };
        self.saw_issues(project, it.issue.as_deref().map_or(&[], std::slice::from_ref));
        self.saw_remarks(project, it.remarks.iter());
    }

    pub fn saw_people(&self, project: ProjectId, found: &Result<PullOptions, Failure>) {
        self.seen_in(project, found.iter().flat_map(|it| &it.people));
    }

    fn saw_remarks<'a>(&self, project: ProjectId, remarks: impl Iterator<Item = &'a Remark>) {
        self.seen_in(project, remarks.map(|it| &it.author));
    }
}

/// These people were seen at `url`, which is that of a repository or something in it.
fn learn<'a>(url: &str, people: impl IntoIterator<Item = &'a str>) {
    let Some(host) = host(url) else { return };
    FACES.with_borrow_mut(|faces| {
        for login in people.into_iter().filter(|it| is_name(it)) {
            let known = faces.places.entry(login.to_lowercase());
            known.or_insert_with(|| format!("https://{host}/{login}.png?size={ASKED}"));
        }
    });
}

/// The picture of somebody, once it is there.
pub fn of(login: &str) -> Option<Image> {
    FACES.with_borrow_mut(|faces| {
        let asks = faces.asks.as_ref()?;
        let url = faces.places.get(&login.to_lowercase())?;
        if !faces.images.contains_key(url) {
            faces.images.insert(url.clone(), None);
            let _ = asks.send(url.clone());
        }
        let image = faces.images.get(url)?.as_ref()?;
        (image.is_ready() && image.error().is_none()).then(|| image.clone())
    })
}

/// Whether there is one more to show.
pub fn arrived() -> bool {
    FACES.with_borrow_mut(|faces| {
        let (Some(cache), Some(found)) = (&faces.cache, &faces.found) else { return false };
        for (url, bytes) in found.try_iter() {
            faces.images.insert(url, Some(cache.load_scaled(bytes, KEPT, 2.0)));
        }
        let ready = faces.images.values().flatten().filter(|it| it.is_ready()).count();
        std::mem::replace(&mut faces.ready, ready) != ready
    })
}

fn host(url: &str) -> Option<&str> {
    let host = url.strip_prefix("https://")?.split(['/', '?', '#']).next()?;
    let fine = |it: char| it.is_ascii_alphanumeric() || matches!(it, '.' | '-' | ':');
    (!host.is_empty() && host.chars().all(fine)).then_some(host)
}

/// Robots have a name with brackets, and another picture than the person without them.
fn is_name(login: &str) -> bool {
    let fine = |it: char| it.is_ascii_alphanumeric() || matches!(it, '.' | '-' | '_');
    !login.is_empty() && login != "ghost" && login.chars().all(fine) && !login.starts_with('.')
}

/// A server that wants a login first answers with a page.
fn is_picture(bytes: &[u8]) -> bool {
    let starts: [&[u8]; 4] = [b"\x89PNG", b"\xff\xd8\xff", b"GIF8", b"RIFF"];
    starts.iter().any(|it| bytes.starts_with(it))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_at_the_name_on_the_server_of_the_project() {
        learn("https://github.com/acme/web/pull/3", ["Mona", "renovate[bot]", "a b", ""]);
        learn("https://code.example.org:3000/x/y/issues/1", ["mona", "kai"]);
        let places = FACES.with_borrow(|it| it.places.clone());
        assert_eq!(places.len(), 2);
        assert_eq!(places["mona"], "https://github.com/Mona.png?size=64");
        assert_eq!(places["kai"], "https://code.example.org:3000/kai.png?size=64");
    }

    #[test]
    fn nothing_is_asked_of_a_server_without_encryption_or_with_a_user_in_its_address() {
        assert_eq!(host("http://github.com/a"), None);
        assert_eq!(host("https://me:secret@github.com/a"), None);
        assert_eq!(host("https:///a"), None);
    }

    #[test]
    fn the_page_to_sign_in_is_no_picture() {
        assert!(is_picture(b"\x89PNG\r\n"));
        assert!(!is_picture(b"<!DOCTYPE html>"));
    }

    #[test]
    fn tests_ask_nobody() {
        learn("https://github.com/acme/web/pull/3", ["mona"]);
        assert!(of("mona").is_none());
        assert!(!arrived());
    }
}
