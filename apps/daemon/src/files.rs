//! The files in a folder, for someone who wants to look at them or change a little.

use std::collections::VecDeque;
use std::fs;
use std::hash::{Hash, Hasher};
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::ops::Range;
use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;

use anyhow::{Context, Result};
use crucible_proto::{
    Blob, Content, Failure, FailureKind, FilePart, Files, Found, FoundLine, IgnoredFile, Reason, Reply,
    Strictly,
};
use crucible_store::plain;

/// Nobody looks through more.
const MOST: usize = 50_000;
/// Nobody reads more than that, and the window has to draw it.
const LARGEST: u64 = 2 * 1024 * 1024;

/// In a repository those that Git does not ignore, and elsewhere all of them.
pub async fn list(folder: PathBuf) -> Result<Reply, Failure> {
    let mut paths = match crucible_git::files(&folder).await.map_err(|error| internal(&error))? {
        Some(paths) => paths,
        None => blocking(move || Ok(walk(&folder))).await?,
    };
    let cut = paths.len() > MOST;
    paths.truncate(MOST);
    Ok(Reply::Files(Files { paths, cut }))
}

/// Nobody looks through more lines with the same words, and not through more of the same file.
const MOST_FOUND: (usize, usize) = (500, 50);
const SHOWN: Part = Part { most: 200, front: 200, before: 40 };

pub async fn search(folder: PathBuf, words: &str, how: Strictly) -> Result<Reply, Failure> {
    let (most, each) = MOST_FOUND;
    let how = crucible_git::Strictly { case: how.case, whole: how.whole, pattern: how.pattern };
    let found =
        crucible_git::search(&folder, words, how, most, each).await.map_err(|error| internal(&error))?;
    let Some((lines, cut)) = found else {
        return Ok(Reply::Found(Found { invalid: true, ..Found::default() }));
    };
    let line = |it: crucible_git::Line| {
        let (text, marks) = marked(&it.text, &it.marks, SHOWN);
        FoundLine { path: it.path, line: it.number, text, marks }
    };
    Ok(Reply::Found(Found { lines: lines.into_iter().map(line).collect(), cut, invalid: false }))
}

/// The part of a line with what was found first, and where what was found is in that part.
fn marked(line: &str, marks: &[Range<usize>], part: Part) -> (String, Vec<Range<usize>>) {
    let front = line.len() - line.trim_start().len();
    let line = line.trim();
    // Spaces at the edges may have been found as well.
    let within = |it: &Range<usize>| {
        let edge = |at: usize| at.saturating_sub(front).min(line.len());
        edge(it.start)..edge(it.end)
    };
    let marks: Vec<_> = marks.iter().map(within).filter(|it| !it.is_empty()).collect();
    let first = marks.first().cloned().unwrap_or(0..0);
    let count = |to: usize| line[..to].chars().count();
    let (text, left) = shortened(line, count(first.start), count(first.end) - count(first.start), part);
    let ahead = if left > 0 { "…".len() } else { 0 };
    let end = text.len() - if left + part.most < line.chars().count() { "…".len() } else { 0 };
    let skipped: usize = line.chars().take(left).map(char::len_utf8).sum();
    let moved = |it: usize| (it + ahead).saturating_sub(skipped).clamp(ahead, end);
    let marks = marks.iter().map(|it| moved(it.start)..moved(it.end)).filter(|it| !it.is_empty());
    let marks = marks.collect();
    (text, marks)
}

/// What is shown of a line, in characters.
#[derive(Clone, Copy)]
pub(crate) struct Part {
    pub most: usize,
    /// The words are at least this far in front. Otherwise the line begins `before` characters ahead of them.
    pub front: usize,
    pub before: usize,
}

/// The part of a line with the words, which are [`plain`]. What is left out is marked.
pub(crate) fn around(line: &str, words: &str, part: Part) -> String {
    let line = line.trim();
    let lower = plain(line);
    let at = lower.find(words).map_or(0, |at| lower[..at].chars().count());
    shortened(line, at, words.chars().count(), part).0
}

/// The part of a line around so many characters from there on, and how many are left out before it.
fn shortened(line: &str, at: usize, count: usize, part: Part) -> (String, usize) {
    let start = if at + count <= part.front { 0 } else { at.saturating_sub(part.before) };
    let mut rest = line.chars().skip(start);
    let shown: String = rest.by_ref().take(part.most).collect();
    let (first, last) = (if start > 0 { "…" } else { "" }, if rest.next().is_some() { "…" } else { "" });
    (format!("{first}{shown}{last}"), start)
}

pub async fn read(folder: PathBuf, path: String) -> Result<Reply, Failure> {
    blocking(move || {
        let path = inside(&folder, &path)?;
        let known = fs::metadata(&path).map_err(gone)?;
        let size = known.len();
        if size > LARGEST {
            // Not worth reading it only to know that.
            return Ok(Reply::File(Content::Large { bytes: size, version: written(&known) }));
        }
        let bytes = fs::read(&path).map_err(gone)?;
        let version = version(&bytes);
        Ok(Reply::File(match String::from_utf8(bytes) {
            Ok(text) if !text.contains('\0') => Content::Text { text, version },
            _ => Content::Binary { bytes: size, version },
        }))
    })
    .await
}

/// What stands in a file from there on, as much of it as goes into one answer.
pub async fn part(folder: PathBuf, path: String, from: u64) -> Result<Reply, Failure> {
    blocking(move || {
        let mut file = fs::File::open(inside(&folder, &path)?).map_err(gone)?;
        let known = file.metadata().map_err(gone)?;
        file.seek(SeekFrom::Start(from)).map_err(gone)?;
        let mut data = Vec::new();
        file.take(FilePart::LARGEST as u64).read_to_end(&mut data).map_err(gone)?;
        Ok(Reply::FilePart(FilePart { data: Blob(data), bytes: known.len(), version: written(&known) }))
    })
    .await
}

/// The version of a file without reading it.
fn written(known: &fs::Metadata) -> String {
    let changed = known.modified().ok().and_then(|it| it.duration_since(UNIX_EPOCH).ok());
    format!("{}-{}", known.len(), changed.unwrap_or_default().as_nanos())
}

/// The small ones that Git ignores, with their size. What is in them is not read.
pub async fn ignored(folder: PathBuf, words: &str) -> Result<Reply, Failure> {
    let paths = crucible_git::ignored_files(&folder).await.map_err(|error| internal(&error))?;
    let words = words.trim().to_lowercase();
    blocking(move || {
        let mut files = Vec::new();
        for path in paths.into_iter().filter(|it| it.to_lowercase().contains(&words)) {
            // A link may lead to what is no part of the project.
            let Ok(known) = fs::symlink_metadata(folder.join(&path)) else { continue };
            if !known.is_file() {
                continue;
            }
            if files.len() == IgnoredFile::MOST {
                return Ok(Reply::Ignored { files, cut: true });
            }
            files.push(IgnoredFile { path, bytes: known.len() });
        }
        Ok(Reply::Ignored { files, cut: false })
    })
    .await
}

/// All of a small file, to copy it.
pub async fn take(folder: PathBuf, path: String) -> Result<Reply, Failure> {
    blocking(move || {
        let path = inside(&folder, &path)?;
        let mut data = Vec::new();
        let file = fs::File::open(&path).map_err(gone)?;
        file.take(IgnoredFile::LARGEST + 1).read_to_end(&mut data).map_err(gone)?;
        if data.len() as u64 > IgnoredFile::LARGEST {
            return Err(Reason::TooLargeToCopy.into());
        }
        Ok(Reply::Taken { data: Blob(data) })
    })
    .await
}

/// A copy from another computer. It takes the place of nothing.
pub async fn put(folder: PathBuf, path: String, data: Vec<u8>) -> Result<Reply, Failure> {
    blocking(move || {
        if data.len() as u64 > IgnoredFile::LARGEST {
            return Err(Reason::TooLargeToCopy.into());
        }
        let path = place(&folder, &path)?;
        make_room(&path)?;
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        // It may hold passwords.
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(&path).map_err(taken)?;
        if let Err(error) = file.write_all(&data) {
            drop(file);
            let _ = fs::remove_file(&path);
            return Err(internal(&error.into()));
        }
        Ok(Reply::Done)
    })
    .await
}

/// Only over the version that was read, so that nobody's work is lost.
pub async fn save(folder: PathBuf, path: String, text: String, known: String) -> Result<Reply, Failure> {
    blocking(move || {
        let path = inside(&folder, &path)?;
        if version(&fs::read(&path).map_err(gone)?) != known {
            return Err(Reason::Moved.into());
        }
        replace(&path, text.as_bytes()).map_err(|error| internal(&error))?;
        Ok(Reply::Saved { version: version(text.as_bytes()) })
    })
    .await
}

pub async fn create(folder: PathBuf, path: String) -> Result<Reply, Failure> {
    blocking(move || {
        let path = place(&folder, &path)?;
        make_room(&path)?;
        fs::OpenOptions::new().write(true).create_new(true).open(&path).map_err(taken)?;
        Ok(Reply::Done)
    })
    .await
}

pub async fn rename(folder: PathBuf, from: String, to: String) -> Result<Reply, Failure> {
    blocking(move || {
        let (from, to) = (place(&folder, &from)?, place(&folder, &to)?);
        // A link is moved itself and not what it leads to.
        fs::symlink_metadata(&from).map_err(gone)?;
        // Some systems take names for the same that only differ in case.
        let same = || from.canonicalize().is_ok_and(|from| to.canonicalize().is_ok_and(|to| from == to));
        if fs::symlink_metadata(&to).is_ok() && !same() {
            return Err(Reason::FileExists.into());
        }
        make_room(&to)?;
        fs::rename(&from, &to).map_err(taken)?;
        Ok(Reply::Done)
    })
    .await
}

fn make_room(path: &Path) -> Result<(), Failure> {
    path.parent().map_or(Ok(()), fs::create_dir_all).map_err(taken)
}

fn taken(error: std::io::Error) -> Failure {
    match error.kind() {
        // The latter if a file is where a folder would have to be.
        ErrorKind::AlreadyExists | ErrorKind::NotADirectory => Reason::FileExists.into(),
        _ => internal(&error.into()),
    }
}

pub(crate) async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, Failure> + Send + 'static,
) -> Result<T, Failure> {
    tokio::task::spawn_blocking(work).await.map_err(|error| internal(&error.into()))?
}

pub(crate) fn internal(error: &anyhow::Error) -> Failure {
    Failure::new(FailureKind::Internal, format!("{error:#}"))
}

fn gone(error: std::io::Error) -> Failure {
    match error.kind() {
        ErrorKind::NotFound | ErrorKind::NotADirectory => Reason::NoFile.into(),
        _ => internal(&error.into()),
    }
}

/// Whether a path has only names that go further into a folder.
fn goes_in(path: &str) -> bool {
    Path::new(path).components().all(|it| matches!(it, Component::Normal(_)))
}

/// Where a file really is. One that a link leads to outside of the folder does not belong to it.
fn inside(folder: &Path, path: &str) -> Result<PathBuf, Failure> {
    if !goes_in(path) {
        return Err(Reason::OutsideProject.into());
    }
    let folder = folder.canonicalize().map_err(|_| Failure::from(Reason::NoFolder))?;
    let found = folder.join(path).canonicalize().map_err(gone)?;
    if !found.starts_with(&folder) {
        Err(Reason::OutsideProject.into())
    } else if found.is_dir() {
        Err(Reason::IsFolder.into())
    } else if found.is_file() {
        Ok(found)
    } else {
        Err(Failure::new(FailureKind::Invalid, "this is no file that can be read"))
    }
}

/// Where a file would be, even if there is none. No link on the way there leads outside of the folder.
fn place(folder: &Path, path: &str) -> Result<PathBuf, Failure> {
    if path.is_empty() {
        return Err(Reason::NoFile.into());
    }
    if !goes_in(path) {
        return Err(Reason::OutsideProject.into());
    }
    let folder = folder.canonicalize().map_err(|_| Failure::from(Reason::NoFolder))?;
    let path = folder.join(path);
    let real = path.ancestors().skip(1).find_map(|it| it.canonicalize().ok());
    if real.is_some_and(|it| it.starts_with(&folder)) { Ok(path) } else { Err(Reason::OutsideProject.into()) }
}

/// Only this daemon compares them.
fn version(bytes: &[u8]) -> String {
    let mut hasher = std::hash::DefaultHasher::new();
    bytes.hash(&mut hasher);
    format!("{}-{:x}", bytes.len(), hasher.finish())
}

/// All at once, so that there is never half a file.
fn replace(path: &Path, bytes: &[u8]) -> Result<()> {
    let folder = path.parent().context("this file is in no folder")?;
    let mut file = tempfile::NamedTempFile::new_in(folder)?;
    file.write_all(bytes)?;
    file.as_file().set_permissions(fs::metadata(path)?.permissions())?;
    file.as_file().sync_all()?;
    // Windows does not replace a file while another program reads it: Git, a scanner, an editor. They are done
    // in a moment, so it is tried again for half a second.
    let mut tries = if cfg!(windows) { 20 } else { 0 };
    loop {
        match file.persist(path) {
            Ok(_) => return Ok(()),
            Err(failed) if tries > 0 && failed.error.kind() == ErrorKind::PermissionDenied => {
                tries -= 1;
                file = failed.file;
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
            Err(failed) => return Err(failed.error.into()),
        }
    }
}

/// Those nearest first. Links are not followed, because they may lead in circles.
fn walk(folder: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut folders = VecDeque::from([folder.to_owned()]);
    while let Some(next) = folders.pop_front() {
        for entry in next.read_dir().into_iter().flatten().flatten() {
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() {
                folders.push_back(entry.path());
            } else if kind.is_file()
                && let Ok(path) = entry.path().strip_prefix(folder)
                && let Some(path) = path.to_str()
            {
                found.push(path.replace(std::path::MAIN_SEPARATOR, "/"));
            }
            if found.len() > MOST {
                return found;
            }
        }
    }
    found.sort();
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reason<T: std::fmt::Debug>(result: Result<T, Failure>) -> Option<Reason> {
        result.unwrap_err().reason
    }

    async fn text(folder: &Path, path: &str) -> (String, String) {
        match read(folder.to_owned(), path.to_owned()).await.unwrap() {
            Reply::File(Content::Text { text, version }) => (text, version),
            other => panic!("{other:?}"),
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_file_is_replaced_once_nobody_reads_it_any_more() {
        use std::os::windows::fs::OpenOptionsExt;

        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a");
        fs::write(&path, "one").unwrap();
        // As a program that reads it and lets nobody move it meanwhile.
        const SHARE_READ: u32 = 1;
        let read = fs::File::options().read(true).share_mode(SHARE_READ).open(&path).unwrap();
        let reader = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(100));
            drop(read);
        });
        replace(&path, b"two").unwrap();
        reader.join().unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "two");
    }

    #[tokio::test]
    async fn a_file_is_read_and_saved_unless_it_changed() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        fs::create_dir(folder.join("src")).unwrap();
        let path = folder.join("src/a.sh");
        fs::write(&path, "one\r\n").unwrap();
        #[cfg(unix)]
        fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        let (words, version) = text(folder, "src/a.sh").await;
        assert_eq!(words, "one\r\n");

        let save = |words: &str, version: &str| {
            save(folder.to_owned(), "src/a.sh".into(), words.into(), version.into())
        };
        let Ok(Reply::Saved { version: next }) = save("two", &version).await else { panic!() };
        assert_eq!(text(folder, "src/a.sh").await, ("two".into(), next));
        #[cfg(unix)]
        assert_eq!(
            std::os::unix::fs::PermissionsExt::mode(&fs::metadata(&path).unwrap().permissions()) & 0o777,
            0o755
        );
        // Nothing else is left beside it.
        assert_eq!(fs::read_dir(folder.join("src")).unwrap().count(), 1);

        assert_eq!(reason(save("three", &version).await), Some(Reason::Moved));
        assert_eq!(fs::read_to_string(&path).unwrap(), "two");
        fs::remove_file(&path).unwrap();
        assert_eq!(reason(save("three", &version).await), Some(Reason::NoFile));
    }

    #[tokio::test]
    async fn a_file_is_copied_whole_and_over_nothing() {
        let (from, to) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        fs::write(from.path().join(".env"), [0xef, 0xbb, 0xbf, b'A', 0xff]).unwrap();
        fs::write(from.path().join("dump"), vec![0; IgnoredFile::LARGEST as usize + 1]).unwrap();
        let took = take(from.path().to_owned(), ".env".into()).await.unwrap();
        let Reply::Taken { data } = took else { panic!("{took:?}") };
        assert_eq!(reason(take(from.path().to_owned(), "dump".into()).await), Some(Reason::TooLargeToCopy));
        assert_eq!(reason(take(from.path().to_owned(), "../x".into()).await), Some(Reason::OutsideProject));
        let put = |path: &str, data: &[u8]| put(to.path().to_owned(), path.into(), data.to_vec());
        put("web/.env", &data.0).await.unwrap();
        assert_eq!(fs::read(to.path().join("web/.env")).unwrap(), data.0);
        assert_eq!(reason(put("web/.env", b"other").await), Some(Reason::FileExists));
        assert_eq!(fs::read(to.path().join("web/.env")).unwrap(), data.0);
        assert_eq!(reason(put("../out", b"x").await), Some(Reason::OutsideProject));
    }

    #[tokio::test]
    async fn a_large_file_comes_in_parts() {
        let around = tempfile::tempdir().unwrap();
        let folder = around.path().join("project");
        fs::create_dir(&folder).unwrap();
        let whole: Vec<u8> = (0..FilePart::LARGEST + 3).map(|it| it as u8).collect();
        fs::write(folder.join("film"), &whole).unwrap();
        fs::write(around.path().join("secret"), "x").unwrap();
        let part = async |path: &str, from| part(folder.clone(), path.into(), from).await;
        let read = async |from: usize| match part("film", from as u64).await.unwrap() {
            Reply::FilePart(it) => it,
            other => panic!("{other:?}"),
        };
        let (first, second) = (read(0).await, read(FilePart::LARGEST).await);
        assert_eq!([&*first.data.0, &*second.data.0].concat(), whole);
        assert_eq!((first.bytes, &first.version), (whole.len() as u64, &second.version));
        assert!(read(whole.len() + 5).await.data.0.is_empty());
        fs::write(folder.join("film"), "new").unwrap();
        assert_ne!(read(0).await.version, first.version);
        assert_eq!(reason(part("../secret", 0).await), Some(Reason::OutsideProject));
        let whole = around.path().join("secret").to_string_lossy().into_owned();
        assert_eq!(reason(part(&whole, 0).await), Some(Reason::OutsideProject));
    }

    #[tokio::test]
    async fn only_text_of_a_reasonable_size_is_shown() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("image"), [0xff, 0xd8, 0, 1]).unwrap();
        fs::write(folder.path().join("zeros"), [0, 0]).unwrap();
        fs::write(folder.path().join("log"), vec![b'a'; LARGEST as usize + 1]).unwrap();
        let read = async |path: &str| read(folder.path().to_owned(), path.into()).await.unwrap();
        let kind = async |path| match read(path).await {
            Reply::File(Content::Binary { bytes, version }) => (false, bytes, !version.is_empty()),
            Reply::File(Content::Large { bytes, version }) => (true, bytes, !version.is_empty()),
            other => panic!("{other:?}"),
        };
        assert_eq!(kind("image").await, (false, 4, true));
        assert_eq!(kind("zeros").await, (false, 2, true));
        assert_eq!(kind("log").await, (true, LARGEST + 1, true));
    }

    #[tokio::test]
    async fn nothing_outside_the_folder_is_read() {
        let around = tempfile::tempdir().unwrap();
        let folder = around.path().join("project");
        fs::create_dir(&folder).unwrap();
        fs::write(around.path().join("secret"), "s").unwrap();
        fs::write(folder.join("own"), "o").unwrap();
        let absolute = around.path().join("secret").to_str().unwrap().to_owned();
        // Only what is really gone is said to be. Whether there is anything outside is not looked at.
        let mut paths = vec![
            ("../secret", Reason::OutsideProject),
            ("../missing", Reason::OutsideProject),
            (&absolute, Reason::OutsideProject),
            ("missing", Reason::NoFile),
            ("own/x", Reason::NoFile),
            ("", Reason::IsFolder),
            ("sub", Reason::IsFolder),
        ];
        fs::create_dir(folder.join("sub")).unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(around.path().join("secret"), folder.join("link")).unwrap();
            std::os::unix::fs::symlink("own", folder.join("near")).unwrap();
            assert_eq!(text(&folder, "near").await.0, "o");
            paths.push(("link", Reason::OutsideProject));
        }
        #[cfg(windows)]
        {
            let link = [folder.join("way"), around.path().to_owned()];
            let made = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).args(link).output();
            assert!(made.unwrap().status.success());
            paths.push(("way/secret", Reason::OutsideProject));
        }
        for (path, why) in paths {
            assert_eq!(reason(read(folder.clone(), path.to_owned()).await), Some(why), "{path}");
        }
    }

    #[tokio::test]
    async fn files_are_made_and_moved_without_replacing_any() {
        let folder = tempfile::tempdir().unwrap();
        let folder = folder.path();
        let create = async |path: &str| create(folder.to_owned(), path.to_owned()).await;
        let rename = async |from: &str, to: &str| rename(folder.to_owned(), from.into(), to.into()).await;
        let reason = |it: Result<Reply, Failure>| it.err().and_then(|it| it.reason);
        assert_eq!(create("a/b/one").await, Ok(Reply::Done));
        fs::write(folder.join("a/b/one"), "1").unwrap();
        assert_eq!(reason(create("a/b/one").await), Some(Reason::FileExists));
        assert_eq!(reason(create("a/b/one/two").await), Some(Reason::FileExists));
        assert_eq!(fs::read_to_string(folder.join("a/b/one")).unwrap(), "1");

        assert_eq!(create("two").await, Ok(Reply::Done));
        assert_eq!(reason(rename("a/b/one", "two").await), Some(Reason::FileExists));
        assert_eq!(rename("a/b/one", "a/b/One").await, Ok(Reply::Done));
        assert_eq!(rename("a/b", "c/d").await, Ok(Reply::Done));
        assert_eq!(fs::read_to_string(folder.join("c/d/One")).unwrap(), "1");
        assert_eq!(reason(rename("a/b", "e").await), Some(Reason::NoFile));
        for (path, why) in [
            ("", Reason::NoFile),
            ("../out", Reason::OutsideProject),
            ("/out", Reason::OutsideProject),
            ("a/../../out", Reason::OutsideProject),
        ] {
            assert_eq!(reason(create(path).await), Some(why), "{path}");
            assert_eq!(reason(rename("two", path).await), Some(why), "{path}");
            assert_eq!(reason(rename(path, "three").await), Some(why), "{path}");
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn no_link_leads_outside_of_the_folder() {
        let (folder, outside) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        std::os::unix::fs::symlink(outside.path(), folder.path().join("link")).unwrap();
        for path in ["link/new", "link/sub/new"] {
            let refused = create(folder.path().to_owned(), path.to_owned()).await.unwrap_err();
            assert_eq!(refused.reason, Some(Reason::OutsideProject), "{path}");
        }
        assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
    }

    #[test]
    fn a_long_line_is_shown_around_the_words() {
        assert_eq!(around("  short \t", "short", SHOWN), "short");
        let (text, marks) = marked("  a short \t", &[4..9, 9..10], SHOWN);
        assert_eq!((&text[..], marks.len(), &text[marks[0].clone()]), ("a short", 1, "short"));
        let far = format!("{}word{}word", "ä".repeat(300), "ö".repeat(300));
        let (text, marks) = marked(&far, &[600..604, 1204..1208], SHOWN);
        assert_eq!((marks.len(), &text[marks[0].clone()]), (1, "word"));
        let long = format!("{}Wort{}", "ä".repeat(1000), "ö".repeat(1000));
        assert_eq!(around(&long, "wort", SHOWN), format!("…{}Wort{}…", "ä".repeat(40), "ö".repeat(156)));
        let early = format!("Wort{}", "ö".repeat(1000));
        assert_eq!(around(&early, "wort", SHOWN), format!("Wort{}…", "ö".repeat(196)));
    }

    #[tokio::test]
    async fn without_a_repository_all_files_are_listed() {
        let folder = tempfile::tempdir().unwrap();
        fs::create_dir_all(folder.path().join("a/b")).unwrap();
        for path in ["z", "a/b/c", "a/.d"] {
            fs::write(folder.path().join(path), "").unwrap();
        }
        let paths = ["a/.d", "a/b/c", "z"].map(str::to_owned).to_vec();
        let found = list(folder.path().to_owned()).await.unwrap();
        assert_eq!(found, Reply::Files(Files { paths, cut: false }));
    }
}
