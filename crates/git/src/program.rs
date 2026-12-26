//! Which Git is started.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

/// The one that was found, for as long as it is there. An update may put it elsewhere.
static FOUND: Mutex<Option<PathBuf>> = Mutex::new(None);

/// The Git that a terminal would start. On Windows, the one in the path only starts another one, which takes as long
/// again, so it is that other one.
pub(crate) fn program() -> PathBuf {
    look(&mut FOUND.lock().unwrap_or_else(PoisonError::into_inner), std::env::var_os("PATH").as_deref())
}

fn look(found: &mut Option<PathBuf>, path: Option<&OsStr>) -> PathBuf {
    if !found.as_ref().is_some_and(|it| it.is_file()) {
        *found = path.and_then(|it| std::env::split_paths(it).find_map(|it| itself(&it)));
    }
    // Whoever starts it says that there is none.
    found.clone().unwrap_or_else(|| "git".into())
}

/// The Git in this folder of the path, if there is one.
fn itself(folder: &Path) -> Option<PathBuf> {
    let there = folder.join("git.exe");
    if !folder.is_absolute() || !there.is_file() {
        return None;
    }
    let inner = ["mingw64", "clangarm64", "mingw32"];
    let inner = inner.map(|it| folder.parent().map(|root| root.join(it).join("bin").join("git.exe")));
    Some(inner.into_iter().flatten().find(|it| it.is_file()).unwrap_or(there))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_one_behind_the_first_is_taken() {
        let dir = tempfile::tempdir().unwrap();
        let make = |path: &str| {
            let file = dir.path().join(path).join("git.exe");
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, "").unwrap();
            file
        };
        let found = |path: &str| itself(&dir.path().join(path));
        assert_eq!(found("Git/cmd"), None);
        let first = make("Git/cmd");
        assert_eq!(found("Git/cmd"), Some(first), "there is no other");
        let inner = make("Git/mingw64/bin");
        assert_eq!(found("Git/cmd").as_ref(), Some(&inner));
        make("Git/bin");
        assert_eq!(found("Git/bin").as_ref(), Some(&inner));
        assert_eq!(found("Git/mingw64/bin").as_ref(), Some(&inner));
        // Elsewhere it stands alone.
        let alone = make("shims");
        assert_eq!(found("shims"), Some(alone));
        assert_eq!(itself(Path::new("Git/cmd")), None, "that depends on where the daemon works");
    }

    #[test]
    fn it_is_looked_for_again_once_it_is_gone() {
        let dir = tempfile::tempdir().unwrap();
        let [one, two] = ["one", "two"].map(|it| dir.path().join(it));
        let path = std::env::join_paths([&one, &two]).unwrap();
        let mut found = None;
        let mut look = || super::look(&mut found, Some(&path));
        assert_eq!(look(), Path::new("git"), "there is none yet");
        for folder in [&one, &two] {
            std::fs::create_dir(folder).unwrap();
        }
        std::fs::write(two.join("git.exe"), "").unwrap();
        assert_eq!(look(), two.join("git.exe"), "it was installed meanwhile");
        std::fs::write(one.join("git.exe"), "").unwrap();
        assert_eq!(look(), two.join("git.exe"), "it is still there");
        std::fs::remove_file(two.join("git.exe")).unwrap();
        assert_eq!(look(), one.join("git.exe"));
    }
}
