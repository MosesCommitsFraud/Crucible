//! Files of a thread on another computer, as far as they are shown here. They lie in a folder of this window,
//! and are gone once the user leaves the thread.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crucible_proto::{Failure, ThreadId};
use tokio::sync::Semaphore;

use crate::app::App;
use crate::link::Link;
use crate::link::fetch::{Fetch, Unfetched, Way};
use crate::toasts::Tone;

const MB: u64 = 1024 * 1024;
/// The largest that is brought without being asked for: a picture, and what plays in the conversation.
pub const PICTURE: u64 = 32 * MB;
pub const PLAYED: u64 = 64 * MB;
/// The largest one that the user has opened.
pub const OPENED: u64 = 512 * MB;
/// Once there is more than this, those that are out of sight go.
const KEPT: u64 = 512 * MB;
/// So many at a time. The others wait, so that the agent's words still get through.
const AT_ONCE: usize = 3;
/// Something that is saved within this time needs no words before.
const SOON: Duration = Duration::from_secs(1);

/// What there is of a file.
#[derive(Clone, Debug, PartialEq)]
pub enum Here {
    /// It can be read there.
    At(PathBuf),
    /// So much of so much. Neither is known at first.
    Coming(u64, u64),
    Large,
    Failed(Failure),
}

enum State {
    Coming(u64, Arc<Way>),
    There,
    Large,
    Failed(Failure),
}

struct Kept {
    /// The version it was asked for in, if that was known.
    version: Option<String>,
    most: u64,
    state: State,
    /// Also while a newer one is on its way, with its size.
    file: Option<(PathBuf, u64)>,
    /// When it was drawn last.
    seen: u64,
}

/// A copy the user has asked for. It is made although the user leaves the thread.
struct Saving {
    name: String,
    begun: Option<Instant>,
    _way: Arc<Way>,
}

pub struct Afar {
    /// Without one nothing is brought here.
    folder: Option<PathBuf>,
    /// By their whole paths there. Filled while drawing, since only then is known what is needed.
    kept: RefCell<HashMap<String, Kept>>,
    saving: HashMap<u64, Saving>,
    number: Cell<u64>,
    turns: Arc<Semaphore>,
    /// Counts how often the window was drawn.
    drawn: Cell<u64>,
    /// What a player still held when it was to go.
    held: Vec<PathBuf>,
}

impl Default for Afar {
    fn default() -> Self {
        Self {
            folder: None,
            kept: RefCell::default(),
            saving: HashMap::new(),
            number: Cell::default(),
            turns: Arc::new(Semaphore::new(AT_ONCE)),
            drawn: Cell::default(),
            held: Vec::new(),
        }
    }
}

impl Afar {
    /// Also throws away what an earlier window has left there.
    pub fn start(&mut self, data: &Path) {
        let folder = data.join("fetched");
        let _ = std::fs::remove_dir_all(&folder);
        self.folder = Some(folder);
    }

    /// Before everything is drawn.
    pub fn begin(&self) {
        self.drawn.set(self.drawn.get() + 1);
    }

    fn next(&self) -> u64 {
        self.number.set(self.number.get() + 1);
        self.number.get()
    }

    /// Asks for it unless that was done already. `path` is the whole one, `inside` the one in the thread's folder.
    fn get(
        &self,
        link: Option<&Link>,
        thread: ThreadId,
        [path, inside]: [&str; 2],
        version: Option<&str>,
        most: u64,
    ) -> Option<Here> {
        let folder = self.folder.as_ref()?;
        let mut kept = self.kept.borrow_mut();
        let begin = || {
            let (number, way) = (self.next(), Arc::new(Way::default()));
            if let Some(link) = link {
                make(folder);
                link.fetch(Fetch {
                    number,
                    thread,
                    path: inside.to_owned(),
                    to: folder.join(named(number, path)),
                    most,
                    way: Arc::downgrade(&way),
                    turns: Some(self.turns.clone()),
                });
            }
            State::Coming(number, way)
        };
        let version = version.map(str::to_owned);
        if let Some(it) = kept.get_mut(path) {
            let changed = version.is_some() && it.version != version;
            if changed || (matches!(it.state, State::Large) && most > it.most) {
                (it.state, it.most) = (begin(), most);
                it.version = version.or(it.version.take());
            }
        } else {
            let state = begin();
            kept.insert(path.to_owned(), Kept { version, most, state, file: None, seen: 0 });
        }
        let it = kept.get_mut(path)?;
        it.seen = self.drawn.get();
        Some(match (&it.state, &it.file) {
            (State::Large, _) => Here::Large,
            (State::Failed(failure), _) => Here::Failed(failure.clone()),
            (_, Some((file, _))) => Here::At(file.clone()),
            (State::Coming(_, way), None) => {
                let (got, all) = way.far();
                Here::Coming(got, all)
            }
            (State::There, None) => return None,
        })
    }

    /// Whether it was one of these, and not a copy the user has asked for.
    fn arrived(&mut self, number: u64, result: &Result<u64, Unfetched>) -> bool {
        let Some(folder) = &self.folder else { return false };
        let kept = self.kept.get_mut();
        let Some((path, it)) =
            kept.iter_mut().find(|(_, it)| matches!(it.state, State::Coming(at, _) if at == number))
        else {
            return false;
        };
        match result {
            Ok(size) => {
                let old = it.file.replace((folder.join(named(number, path)), *size));
                it.state = State::There;
                self.held.extend(old.map(|it| it.0));
            }
            Err(Unfetched::Large(_)) => it.state = State::Large,
            Err(Unfetched::Failed(failure)) => it.state = State::Failed(failure.clone()),
        }
        self.make_room(KEPT);
        true
    }

    /// Those that were not drawn for the longest time go first, and what is in sight stays in any case.
    fn make_room(&mut self, most: u64) {
        let now = self.drawn.get();
        let kept = self.kept.get_mut();
        let size = |it: &Kept| it.file.as_ref().map_or(0, |it| it.1);
        let mut all: u64 = kept.values().map(size).sum();
        while all > most {
            let unseen = kept.iter().filter(|(_, it)| it.seen < now && it.file.is_some());
            let Some(path) = unseen.min_by_key(|it| it.1.seen).map(|it| it.0.clone()) else { break };
            if let Some(it) = kept.remove(&path) {
                all -= size(&it);
                self.held.extend(it.file.map(|it| it.0));
            }
        }
        self.drop_held();
    }

    /// Windows does not remove a file that something still reads. It is tried again the next time.
    fn drop_held(&mut self) {
        self.held.retain(|it| std::fs::remove_file(it).is_err() && it.exists());
    }

    /// Nothing stays of what was shown.
    pub fn clear(&mut self) {
        for (path, it) in std::mem::take(self.kept.get_mut()) {
            // One may have arrived just now, before the window has heard of it.
            if let (State::Coming(number, _), Some(folder)) = (&it.state, &self.folder) {
                self.held.push(folder.join(named(*number, &path)));
            }
            self.held.extend(it.file.map(|it| it.0));
        }
        self.drop_held();
    }

    /// Asks once more for what did not come.
    pub fn try_again(&self) {
        self.kept.borrow_mut().retain(|_, it| !matches!(it.state, State::Failed(_)));
    }

    /// As if this were what the last question brought.
    #[cfg(any(test, debug_assertions))]
    pub fn bring(&mut self, path: &str, result: Result<&[u8], Unfetched>) {
        let folder = self.folder.clone().expect("it was started");
        let number = match self.kept.get_mut().get(path).expect("it was asked for").state {
            State::Coming(number, _) => number,
            _ => panic!("it is here already"),
        };
        let result = result.map(|data| {
            make(&folder);
            std::fs::write(folder.join(named(number, path)), data).expect("it is written");
            data.len() as u64
        });
        assert!(self.arrived(number, &result));
    }

    /// Says how far one is, for a still.
    #[cfg(any(test, debug_assertions))]
    pub fn went(&self, path: &str, got: u64, all: u64) {
        if let Some(State::Coming(_, way)) = self.kept.borrow().get(path).map(|it| &it.state) {
            way.went(got, all);
        }
    }
}

impl Drop for Afar {
    fn drop(&mut self) {
        if let Some(folder) = &self.folder {
            let _ = std::fs::remove_dir_all(folder);
        }
    }
}

/// Nobody else may read what comes from a project.
fn make(folder: &Path) {
    let mut make = std::fs::DirBuilder::new();
    make.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut make, 0o700);
    // Without it, the file says why it could not be put there.
    let _ = make.create(folder);
}

/// Its name there may be none that this system allows. Only its end says something about what is in it.
fn named(number: u64, path: &str) -> String {
    let end = path.rsplit(['/', '\\']).next().and_then(|it| it.rsplit_once('.')).map_or("", |it| it.1);
    let plain = end.len() <= 8 && end.chars().all(|it| it.is_ascii_alphanumeric());
    if plain && !end.is_empty() { format!("{number}.{end}") } else { number.to_string() }
}

/// The path in the folder `root` of another computer, whose signs between folders may be others than here.
/// `None` if it is not in there.
fn within(root: &str, path: &str) -> Option<String> {
    let plain = |it: &str| it.replace('\\', "/");
    // Only on Windows a backslash is no part of a name.
    let foreign = root.contains('\\') || root.get(1..2) == Some(":");
    let (root, path) = if foreign { (plain(root), plain(path)) } else { (root.to_owned(), path.to_owned()) };
    let rest = path.strip_prefix(root.trim_end_matches('/'))?.strip_prefix('/')?;
    let parts: Vec<_> = rest.split('/').filter(|it| !matches!(*it, "" | ".")).collect();
    (!parts.is_empty() && !parts.contains(&"..")).then(|| parts.join("/"))
}

/// What `path` in the folder `root` is on another computer, in whose way of writing.
pub fn joined(root: &str, path: &str) -> String {
    let foreign = root.contains('\\') || root.get(1..2) == Some(":");
    let whole = path.starts_with('/') || path.get(1..2) == Some(":");
    let path = path.strip_prefix("./").unwrap_or(path);
    let path = if foreign { path.replace('/', "\\") } else { path.to_owned() };
    let between = if foreign { '\\' } else { '/' };
    if whole { path } else { format!("{}{between}{path}", root.trim_end_matches(['/', '\\'])) }
}

impl App {
    /// The thread in front of the user that has this file in its folder, and its path there. `None` for what no
    /// thread may give away.
    pub fn whose_file(&self, path: &str) -> Option<(ThreadId, String)> {
        let threads = [self.thread(), self.aside()];
        threads.into_iter().flatten().find_map(|it| Some((it.id, within(&it.workdir, path)?)))
    }

    /// Where a file can be read, by its whole path. One of another computer is brought here first.
    pub fn here(&self, path: &str, version: Option<&str>, most: u64) -> Option<Here> {
        if self.elsewhere().is_none() {
            return Some(Here::At(path.into()));
        }
        let (thread, inside) = self.whose_file(path)?;
        self.afar.get(self.link.as_ref(), thread, [path, &inside], version, most)
    }

    /// The same, as long as nothing has to be said about why it is not there.
    pub fn file_here(&self, path: &str, version: Option<&str>, most: u64) -> Option<PathBuf> {
        match self.here(path, version, most)? {
            Here::At(file) => Some(file),
            _ => None,
        }
    }

    /// Copies a file of another computer to a place that the user has chosen.
    pub fn bring_copy(&mut self, thread: ThreadId, inside: String, to: PathBuf) {
        let Some(link) = &self.link else { return };
        let (number, way) = (self.afar.next(), Arc::new(Way::default()));
        let name = to.file_name().unwrap_or(to.as_os_str()).to_string_lossy().into_owned();
        link.fetch(Fetch {
            number,
            thread,
            path: inside,
            to,
            most: u64::MAX,
            way: Arc::downgrade(&way),
            turns: None,
        });
        self.afar.saving.insert(number, Saving { name, begun: Some(Instant::now()), _way: way });
    }

    /// Something is still on its way.
    pub fn fetching(&mut self, number: u64) {
        let begun = |it: &&mut Saving| it.begun.is_some_and(|it| it.elapsed() >= SOON);
        let Some(it) = self.afar.saving.get_mut(&number).filter(begun) else { return };
        it.begun = None;
        let said = it.name.clone();
        self.say(self.spoken().copy_begun.replacen("{}", &said, 1), None, Tone::Good);
    }

    pub fn fetched(&mut self, number: u64, result: Result<u64, Unfetched>) {
        if self.afar.arrived(number, &result) {
            return;
        }
        match (self.afar.saving.remove(&number), result) {
            (Some(it), Ok(_)) => {
                self.say(self.spoken().copy_saved.replacen("{}", &it.name, 1), None, Tone::Good);
            }
            (Some(_), Err(Unfetched::Failed(failure))) => self.problem = Some(failure),
            // The user may have left the thread meanwhile.
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn only_what_lies_in_the_folder_is_named() {
        let of = |root, path| within(root, path);
        assert_eq!(of("/work/app", "/work/app/a/./b.png").as_deref(), Some("a/b.png"));
        assert_eq!(of("/work/app/", "/work/app/a\\b.png").as_deref(), Some("a\\b.png"));
        assert_eq!(of("C:\\work\\app", "C:/work/app\\a\\b.png").as_deref(), Some("a/b.png"));
        for path in ["/work/apps/b.png", "/work/app/../b.png", "/etc/passwd", "/work/app", "a/b.png"] {
            assert_eq!(of("/work/app", path), None, "{path}");
        }
        assert_eq!(joined("/work/app", "./a/b.png"), "/work/app/a/b.png");
        assert_eq!(joined("C:\\work", "a/b.png"), "C:\\work\\a\\b.png");
        assert_eq!(joined("/work/app", "/tmp/b.png"), "/tmp/b.png");
        assert_eq!(named(3, "/work/a.PNG"), "3.PNG");
        assert_eq!(named(3, "/work.d/a"), "3");
        assert_eq!(named(3, "/work/a.p:g"), "3");
    }

    #[test]
    fn what_is_out_of_sight_makes_room_and_nothing_stays() {
        let data = tempfile::tempdir().unwrap();
        let mut afar = Afar::default();
        let thread = ThreadId::new();
        let get = |it: &Afar, path: &str, version| it.get(None, thread, [path, path], version, 10);
        assert_eq!(get(&afar, "a", None), None, "without a folder nothing is brought");
        afar.start(data.path());
        assert_eq!(get(&afar, "a", None), Some(Here::Coming(0, 0)));
        afar.bring("a", Ok(b"one"));
        let Some(Here::At(first)) = get(&afar, "a", None) else { panic!("it is there") };
        assert_eq!(std::fs::read(&first).unwrap(), b"one");
        // The old one is shown until the new one is there.
        assert_eq!(get(&afar, "a", Some("2")), Some(Here::At(first.clone())));
        afar.bring("a", Ok(b"two"));
        let Some(Here::At(second)) = get(&afar, "a", Some("2")) else { panic!("it is there") };
        assert_eq!((first.exists(), std::fs::read(&second).unwrap()), (false, b"two".to_vec()));

        get(&afar, "b", None);
        afar.bring("b", Ok(b"four"));
        afar.make_room(5);
        assert!(second.exists(), "both are in sight");
        afar.begin();
        get(&afar, "b", None);
        afar.make_room(5);
        assert!(!second.exists() && matches!(get(&afar, "b", None), Some(Here::At(_))));

        get(&afar, "c.png", None);
        let State::Coming(number, _) = afar.kept.borrow()["c.png"].state else { panic!("it is asked for") };
        std::fs::write(data.path().join("fetched").join(named(number, "c.png")), b"late").unwrap();
        afar.clear();
        assert_eq!(data.path().join("fetched").read_dir().unwrap().count(), 0);
        drop(afar);
        assert!(!data.path().join("fetched").exists());
    }

    #[test]
    fn what_did_not_come_is_asked_for_again() {
        let data = tempfile::tempdir().unwrap();
        let mut afar = Afar::default();
        afar.start(data.path());
        let get = |it: &Afar, most| it.get(None, ThreadId::new(), ["a", "a"], None, most);
        get(&afar, 10);
        afar.bring("a", Err(Unfetched::Large(20)));
        assert_eq!(get(&afar, 10), Some(Here::Large));
        assert_eq!(get(&afar, 30), Some(Here::Coming(0, 0)), "opened by itself it may be larger");
        let gone = Failure::from(crucible_proto::Reason::NoFile);
        afar.bring("a", Err(gone.clone().into()));
        assert_eq!(get(&afar, 30), Some(Here::Failed(gone)));
        afar.try_again();
        assert_eq!(get(&afar, 30), Some(Here::Coming(0, 0)));
    }
}
