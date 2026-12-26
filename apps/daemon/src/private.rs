//! Files that nobody else on this computer may read, and what the user set up.

use std::io::Write;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;

/// What was kept there, or nothing. A file that is there and cannot be read stays as it is, and [`write`] sets it aside
/// before something new takes its place.
pub fn load<T: DeserializeOwned>(path: &Path) -> Option<T> {
    let found = match read(path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return None,
        found => found.and_then(|it| serde_json::from_slice(&it).map_err(Into::into)),
    };
    match found {
        Ok(it) => {
            let _ = std::fs::remove_file(beside(path, UNREAD));
            Some(it)
        }
        Err(error) => {
            unread(path, &error.to_string());
            None
        }
    }
}

/// Notes that not all of the file could be read.
pub fn unread(path: &Path, why: &str) {
    log::error!("{} cannot be read, and is set aside with the next change: {why}", path.display());
    if let Err(error) = std::fs::write(beside(path, UNREAD), "") {
        log::error!("{} may be written over: {error}", path.display());
    }
}

/// Lies beside a file that could not be read.
const UNREAD: &str = "unread";

fn beside(path: &Path, what: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".");
    name.push(what);
    name.into()
}

fn set_aside(path: &Path) -> std::io::Result<()> {
    let note = beside(path, UNREAD);
    if !note.exists() {
        return Ok(());
    }
    let names = std::iter::once("unreadable".to_owned()).chain((2..).map(|it| format!("unreadable-{it}")));
    let free = names.map(|it| beside(path, &it)).find(|it| !it.exists());
    if let Some(free) = free.filter(|_| path.exists()) {
        std::fs::rename(path, free)?;
    }
    std::fs::remove_file(note)
}

/// Whole or not at all.
pub fn write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    set_aside(path)?;
    put(path, bytes)
}

fn put(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let new = path.with_extension("new");
    let _ = std::fs::remove_file(&new);
    #[cfg(windows)]
    let mut file = crucible_client::owner::file(&new)?;
    #[cfg(not(windows))]
    let mut file = {
        let mut options = std::fs::OpenOptions::new();
        std::os::unix::fs::OpenOptionsExt::mode(options.write(true).create_new(true), 0o600).open(&new)?
    };
    file.write_all(bytes)?;
    // Windows renames nothing that is open.
    drop(file);
    std::fs::rename(&new, path)
}

/// Reads one, and closes it to everyone else if an older Crucible left it open to them.
pub fn read(path: &Path) -> std::io::Result<Vec<u8>> {
    let bytes = std::fs::read(path)?;
    if let Err(error) = put(path, &bytes) {
        log::warn!("{} may be open to other users: {error}", path.display());
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn what_cannot_be_read_is_not_written_over() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("machines.json");
        let beside = |it: &str| std::fs::read_to_string(dir.path().join(format!("machines.json.{it}")));
        assert_eq!(load::<Vec<u8>>(&path), None);
        write(&path, b"[1]").unwrap();
        assert_eq!(load(&path), Some(vec![1]));
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
        for (broken, name) in [("[1", "unreadable"), ("[2", "unreadable-2")] {
            std::fs::write(&path, broken).unwrap();
            assert_eq!(load::<Vec<u8>>(&path), None);
            assert_eq!(std::fs::read_to_string(&path).unwrap(), broken, "it stays until there is a change");
            write(&path, b"[3]").unwrap();
            assert_eq!(beside(name).unwrap(), broken);
            assert_eq!(load(&path), Some(vec![3]));
        }
        // Whoever puts it right finds it again.
        std::fs::write(&path, "[4").unwrap();
        assert_eq!(load::<Vec<u8>>(&path), None);
        std::fs::write(&path, "[4]").unwrap();
        assert_eq!(load(&path), Some(vec![4]));
        write(&path, b"[5]").unwrap();
        assert!(beside("unreadable-3").is_err() && beside("unread").is_err());
    }

    #[test]
    fn a_file_is_replaced_and_read_again() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("services.json");
        // As an older Crucible left it.
        std::fs::write(&path, b"old").unwrap();
        assert_eq!(read(&path).unwrap(), b"old");
        write(&path, b"new").unwrap();
        assert_eq!(read(&path).unwrap(), b"new");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
        assert!(read(&dir.path().join("none")).is_err());
        #[cfg(unix)]
        {
            let mode =
                std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(&path).unwrap().permissions());
            assert_eq!(mode & 0o777, 0o600);
        }
    }
}
