//! Brings a file of a thread here from the computer the thread works on, part by part.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use crucible_proto::{Call, Failure, FilePart, Reason, Reply, ThreadId};
use tempfile::NamedTempFile;
use tokio::sync::Semaphore;

use super::{News, Report};
use crate::reason::own;

/// How often the window hears how far it is.
const PACE: Duration = Duration::from_millis(250);
/// A file that changes meanwhile is begun again, but not without end.
const TRIES: usize = 3;

pub struct Fetch {
    /// Says which one it is in the answer.
    pub number: u64,
    pub thread: ThreadId,
    pub path: String,
    /// Where it is put, once all of it is here.
    pub to: PathBuf,
    /// A larger one is not brought, in bytes.
    pub most: u64,
    /// It is given up as soon as nobody has this any more.
    pub way: Weak<Way>,
    /// Those that wait for each other.
    pub turns: Option<Arc<Semaphore>>,
}

/// How far it is, in bytes.
#[derive(Debug, Default)]
pub struct Way {
    got: AtomicU64,
    all: AtomicU64,
}

impl Way {
    pub fn far(&self) -> (u64, u64) {
        (self.got.load(Ordering::Relaxed), self.all.load(Ordering::Relaxed))
    }

    pub fn went(&self, got: u64, all: u64) {
        self.got.store(got, Ordering::Relaxed);
        self.all.store(all, Ordering::Relaxed);
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Unfetched {
    /// With its size.
    Large(u64),
    Failed(Failure),
}

impl From<Failure> for Unfetched {
    fn from(failure: Failure) -> Self {
        Self::Failed(failure)
    }
}

impl From<std::io::Error> for Unfetched {
    fn from(error: std::io::Error) -> Self {
        Self::Failed(own(&error))
    }
}

pub(super) async fn fetch(it: Fetch, ask: impl AsyncFn(Call) -> Result<Reply, Failure>, report: Report) {
    let _turn = match &it.turns {
        Some(turns) => turns.acquire().await.ok(),
        None => None,
    };
    if let Some(result) = bring(&it, ask, &report).await {
        report(News::Fetched(it.number, result));
    }
}

/// How large it is. `None` if nobody wants it any more.
async fn bring(
    it: &Fetch,
    ask: impl AsyncFn(Call) -> Result<Reply, Failure>,
    report: &Report,
) -> Option<Result<u64, Unfetched>> {
    let mut told = Instant::now();
    'again: for _ in 0..TRIES {
        let mut file = match beside(&it.to) {
            Ok(file) => file,
            Err(error) => return Some(Err(error.into())),
        };
        let (mut got, mut version) = (0, None);
        loop {
            it.way.upgrade()?;
            let part = match ask(Call::FilePart { thread: it.thread, path: it.path.clone(), from: got }).await
            {
                Ok(Reply::FilePart(part)) => part,
                Ok(_) => return Some(Err(Failure::from(Reason::Unknown).into())),
                Err(failure) => return Some(Err(failure.into())),
            };
            let FilePart { data, bytes, version: now } = part;
            if bytes > it.most {
                return Some(Err(Unfetched::Large(bytes)));
            }
            if *version.get_or_insert_with(|| now.clone()) != now {
                continue 'again;
            }
            if let Err(error) = file.write_all(&data.0) {
                return Some(Err(error.into()));
            }
            got += data.0.len() as u64;
            if got > bytes || (data.0.is_empty() && got < bytes) {
                continue 'again;
            }
            it.way.upgrade()?.went(got, bytes);
            if got == bytes {
                return Some(file.persist(&it.to).map(|_| got).map_err(|error| error.error.into()));
            }
            if told.elapsed() >= PACE {
                told = Instant::now();
                report(News::Fetching(it.number));
            }
        }
    }
    Some(Err(Failure::from(Reason::Moved).into()))
}

/// So that there is never half a file in its place.
fn beside(to: &Path) -> std::io::Result<NamedTempFile> {
    let folder = to.parent().unwrap_or(Path::new("."));
    let mut file = tempfile::Builder::new();
    file.prefix(".crucible-");
    // Like any file the user saves. What only this window needs lies in a folder that nobody else reads.
    #[cfg(unix)]
    file.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o666));
    file.tempfile_in(folder)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::cell::{Cell, RefCell};
    use std::sync::Mutex;

    use crucible_proto::Blob;

    use super::*;

    type Heard = Arc<Mutex<Vec<Result<u64, Unfetched>>>>;

    fn wanted(to: &Path, most: u64) -> (Fetch, Arc<Way>, Report, Heard) {
        let (way, heard) = (Arc::new(Way::default()), Heard::default());
        let it = Fetch {
            number: 1,
            thread: ThreadId::new(),
            path: "a.png".into(),
            to: to.join("a.png"),
            most,
            way: Arc::downgrade(&way),
            turns: Some(Arc::new(Semaphore::new(1))),
        };
        let all = heard.clone();
        let report: Report = Arc::new(move |news| {
            if let News::Fetched(1, result) = news {
                all.lock().unwrap().push(result);
            }
        });
        (it, way, report, heard)
    }

    /// A computer that gives three bytes at a time of what `holds` says, with its version.
    fn there(call: &Call, holds: &[u8], version: &str) -> Result<Reply, Failure> {
        let Call::FilePart { from, .. } = call else { panic!("{call:?}") };
        let rest = holds.get(*from as usize..).unwrap_or_default();
        let data = Blob(rest[..rest.len().min(3)].to_vec());
        Ok(Reply::FilePart(FilePart { data, bytes: holds.len() as u64, version: version.into() }))
    }

    fn left(folder: &Path) -> usize {
        folder.read_dir().unwrap().count()
    }

    #[tokio::test]
    async fn the_parts_become_one_file() {
        let folder = tempfile::tempdir().unwrap();
        let (it, way, report, heard) = wanted(folder.path(), 8);
        fetch(it, async |call| there(&call, b"12345678", "1"), report).await;
        assert_eq!(*heard.lock().unwrap(), [Ok(8)]);
        assert_eq!(std::fs::read(folder.path().join("a.png")).unwrap(), b"12345678");
        assert_eq!((way.far(), left(folder.path())), ((8, 8), 1));
        // An empty one is a file as well.
        let (it, _way, report, heard) = wanted(folder.path(), 8);
        fetch(it, async |call| there(&call, b"", "1"), report).await;
        assert_eq!(*heard.lock().unwrap(), [Ok(0)]);
    }

    #[tokio::test]
    async fn a_file_that_changes_meanwhile_is_begun_again() {
        let folder = tempfile::tempdir().unwrap();
        let (it, _way, report, heard) = wanted(folder.path(), 8);
        let asked = Cell::new(0);
        let changes = async |call: Call| {
            asked.set(asked.get() + 1);
            if asked.get() < 3 { there(&call, b"old one", "1") } else { there(&call, b"newer", "2") }
        };
        fetch(it, changes, report).await;
        assert_eq!(*heard.lock().unwrap(), [Ok(5)]);
        assert_eq!(std::fs::read(folder.path().join("a.png")).unwrap(), b"newer");

        let (it, _way, report, heard) = wanted(folder.path(), 8);
        let always = async |call: Call| {
            asked.set(asked.get() + 1);
            there(&call, b"12345678", &asked.get().to_string())
        };
        fetch(it, always, report).await;
        assert_eq!(*heard.lock().unwrap(), [Err(Failure::from(Reason::Moved).into())]);
        assert_eq!(left(folder.path()), 1, "nothing is left of what was given up");
    }

    #[tokio::test]
    async fn neither_a_large_one_nor_one_that_nobody_waits_for_is_brought() {
        let folder = tempfile::tempdir().unwrap();
        let (it, _way, report, heard) = wanted(folder.path(), 7);
        fetch(it, async |call| there(&call, b"12345678", "1"), report).await;
        assert_eq!(*heard.lock().unwrap(), [Err(Unfetched::Large(8))]);

        let (it, way, report, heard) = wanted(folder.path(), 8);
        let (way, asked) = (RefCell::new(Some(way)), Cell::new(0));
        let leaves = async |call: Call| {
            asked.set(asked.get() + 1);
            way.borrow_mut().take();
            there(&call, b"12345678", "1")
        };
        fetch(it, leaves, report).await;
        assert!(heard.lock().unwrap().is_empty());
        assert_eq!((asked.get(), left(folder.path())), (1, 0));
    }
}
