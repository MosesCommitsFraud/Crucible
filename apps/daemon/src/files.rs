//! The files in a folder, for someone who wants to look at them or change a little.

use std::collections::VecDeque;
use std::fs;
use std::hash::{Hash, Hasher};
use std::io::{ErrorKind, Write};
use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;

use anyhow::{Context, Result};
use crucible_proto::{Content, Failure, FailureKind, Files, Found, FoundLine, Reason, Reply};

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
/// So much is shown of a line, in characters, and so much of it before the words.
const SHOWN: (usize, usize) = (200, 40);

pub async fn search(folder: PathBuf, words: &str) -> Result<Reply, Failure> {
    let (most, each) = MOST_FOUND;
    let (lines, cut) =
        crucible_git::search(&folder, words, most, each).await.map_err(|error| internal(&error))?;
    let words = words.to_lowercase();
    let line =
        |it: crucible_git::Line| FoundLine { path: it.path, line: it.number, text: around(&it.text, &words) };
    Ok(Reply::Found(Found { lines: lines.into_iter().map(line).collect(), cut }))
}

/// A line as it is shown. What is left out of a long one is marked.
fn around(line: &str, words: &str) -> String {
    let line = line.trim();
    let (shown, before) = SHOWN;
    if line.chars().count() <= shown {
        return line.to_owned();
    }
    let lower = line.to_lowercase();
    let at = lower.find(words).map_or(0, |at| lower[..at].chars().count());
    let start = if at + words.chars().count() <= shown { 0 } else { at.saturating_sub(before) };
    let mut rest = line.chars().skip(start);
    let part: String = rest.by_ref().take(shown).collect();
    let (first, last) = (if start > 0 { "…" } else { "" }, if rest.next().is_some() { "…" } else { "" });
    format!("{first}{part}{last}")
}

pub async fn read(folder: PathBuf, path: String) -> Result<Reply, Failure> {
    blocking(move || {
        let path = inside(&folder, &path)?;
        let known = fs::metadata(&path).map_err(gone)?;
        let size = known.len();
        if size > LARGEST {
            // Not worth reading it only to know that.
            let changed = known.modified().ok().and_then(|it| it.duration_since(UNIX_EPOCH).ok());
            let version = format!("{size}-{}", changed.unwrap_or_default().as_nanos());
            return Ok(Reply::File(Content::Large { bytes: size, version }));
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

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, Failure> + Send + 'static,
) -> Result<T, Failure> {
    tokio::task::spawn_blocking(work).await.map_err(|error| internal(&error.into()))?
}

fn internal(error: &anyhow::Error) -> Failure {
    Failure::new(FailureKind::Internal, format!("{error:#}"))
}

fn gone(error: std::io::Error) -> Failure {
    match error.kind() {
        ErrorKind::NotFound | ErrorKind::NotADirectory => Reason::NoFile.into(),
        _ => internal(&error.into()),
    }
}

/// Where a file really is. One that a link leads to outside of the folder does not belong to it.
fn inside(folder: &Path, path: &str) -> Result<PathBuf, Failure> {
    let own = |it: Component| matches!(it, Component::Normal(_));
    if !Path::new(path).components().all(own) {
        return Err(Reason::NoFile.into());
    }
    let folder = folder.canonicalize().map_err(|_| Failure::from(Reason::NoFolder))?;
    let found = folder.join(path).canonicalize().map_err(gone)?;
    if found.starts_with(&folder) && found.is_file() { Ok(found) } else { Err(Reason::NoFile.into()) }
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
    file.persist(path)?;
    Ok(())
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
        // Without links, that one is missing as well.
        let paths = ["../secret", &absolute, "missing", "", "own/x", "link"];
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(around.path().join("secret"), folder.join("link")).unwrap();
            std::os::unix::fs::symlink("own", folder.join("near")).unwrap();
            assert_eq!(text(&folder, "near").await.0, "o");
        }
        for path in paths {
            assert_eq!(reason(read(folder.clone(), path.to_owned()).await), Some(Reason::NoFile), "{path}");
        }
    }

    #[test]
    fn a_long_line_is_shown_around_the_words() {
        assert_eq!(around("  short \t", "short"), "short");
        let long = format!("{}Wort{}", "ä".repeat(1000), "ö".repeat(1000));
        assert_eq!(around(&long, "wort"), format!("…{}Wort{}…", "ä".repeat(40), "ö".repeat(156)));
        let early = format!("Wort{}", "ö".repeat(1000));
        assert_eq!(around(&early, "wort"), format!("Wort{}…", "ö".repeat(196)));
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
