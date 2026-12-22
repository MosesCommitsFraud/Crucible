//! The folders of this computer, for a window on another one that cannot open a dialog here.

use std::path::{Path, PathBuf};

use crucible_proto::{Failure, Folder, Reason};

/// More than anyone looks through.
const MOST: usize = 2000;

/// What is in `path`, or in the home folder if it is empty. Hidden folders are left out.
pub fn look(path: &str, home: Option<&Path>) -> Result<Folder, Failure> {
    let place = place(path, home).ok_or(Reason::NoFolder)?;
    let entries = std::fs::read_dir(&place).map_err(|_| Reason::NoFolder)?;
    let mut folders: Vec<String> = entries
        .flatten()
        .filter(|it| it.path().is_dir())
        .filter_map(|it| it.file_name().into_string().ok())
        .filter(|it| !it.starts_with('.') && !it.starts_with('$'))
        .take(MOST)
        .collect();
    folders.sort_by_cached_key(|it| it.to_lowercase());
    let written = |it: &Path| it.to_string_lossy().into_owned();
    Ok(Folder { path: written(&place), above: place.parent().map(written), folders })
}

/// The whole path that somebody wrote.
pub fn place(path: &str, home: Option<&Path>) -> Option<PathBuf> {
    let path = path.trim();
    let place = match path.strip_prefix('~') {
        _ if path.is_empty() => home?.to_owned(),
        Some(rest) if rest.is_empty() || rest.starts_with(['/', '\\']) => {
            home?.join(rest.trim_start_matches(['/', '\\']))
        }
        _ => PathBuf::from(path),
    };
    // Without a name at the end, such as `..` or a slash, it would be named after nothing.
    place.is_absolute().then(|| place.components().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_are_listed_from_the_home_folder_on() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["b", "A", ".hidden", "b/inside"] {
            std::fs::create_dir_all(dir.path().join(name)).unwrap();
        }
        std::fs::write(dir.path().join("file"), "").unwrap();
        let home = Some(dir.path());
        let found = look("", home).unwrap();
        assert_eq!(found.folders, ["A", "b"]);
        assert_eq!(found.above.as_deref(), dir.path().parent().unwrap().to_str());
        let inside = look("~/b/", home).unwrap();
        assert_eq!((inside.folders, inside.above), (vec!["inside".to_owned()], Some(found.path)));
        for missing in ["~/c", "~/file", "relative", "~else"] {
            assert_eq!(look(missing, home).unwrap_err().reason, Some(Reason::NoFolder), "{missing}");
        }
        assert!(look("", None).is_err());
    }
}
