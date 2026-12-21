//! What an agent may do without asking the user, where it leaves that to Crucible.

use std::path::{Component, Path, PathBuf};

use crucible_proto::{Mode, ToolClass};
use serde_json::Value;

/// The files a call changes, as far as it says so.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Touched {
    paths: Vec<String>,
    /// It said something about them that cannot be read.
    unclear: bool,
}

impl Touched {
    pub fn add(&mut self, call: &Value) {
        let mut paths = Vec::new();
        let places = call["locations"].as_array().into_iter().flatten().map(|it| &it["path"]);
        paths.extend(places);
        for part in call["content"].as_array().into_iter().flatten().filter(|it| it["type"] == "diff") {
            match part["changes"].as_array() {
                None => paths.push(&part["path"]),
                Some(changes) => {
                    for change in changes {
                        paths.push(&change["path"]);
                        if change["operation"] == "move" {
                            paths.push(&change["oldPath"]);
                        }
                    }
                }
            }
        }
        let named = ["path", "filePath", "file_path"].map(|it| &call["rawInput"][it]);
        paths.extend(named.into_iter().filter(|it| !it.is_null()));
        for path in paths {
            match path.as_str().filter(|it| !it.trim().is_empty()) {
                Some(path) => self.paths.push(local(path).to_owned()),
                None => self.unclear = true,
            }
        }
    }

    /// Whether all of it is in this folder, wherever links lead.
    fn inside(&self, folder: &Path) -> bool {
        let Ok(folder) = folder.canonicalize() else { return false };
        let inside = |path: &String| real(&folder.join(path)).is_some_and(|it| it.starts_with(&folder));
        !self.unclear && !self.paths.is_empty() && self.paths.iter().all(inside)
    }
}

/// Some agents name files as addresses.
pub fn local(path: &str) -> &str {
    let Some(rest) = path.strip_prefix("file://") else { return path };
    let drive = rest.strip_prefix('/').filter(|it| it.as_bytes().get(1) == Some(&b':'));
    drive.unwrap_or(rest)
}

/// Where a file is or would be.
fn real(path: &Path) -> Option<PathBuf> {
    // What is not there yet cannot go back up through a link either.
    if path.components().any(|it| it == Component::ParentDir) {
        return None;
    }
    let mut there = path;
    while !there.symlink_metadata().is_ok() {
        there = there.parent()?;
    }
    let rest = path.strip_prefix(there).ok()?;
    Some(there.canonicalize().ok()?.join(rest))
}

pub fn allowed(mode: Mode, class: ToolClass, touched: &Touched, workdir: &Path) -> bool {
    match mode {
        Mode::Full => true,
        Mode::AcceptEdits => class == ToolClass::Edit && touched.inside(workdir),
        Mode::ReadOnly | Mode::Supervised | Mode::Automatic => false,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn edit(folder: &Path, path: &str) -> bool {
        let mut touched = Touched::default();
        touched.add(&json!({ "rawInput": { "path": path } }));
        allowed(Mode::AcceptEdits, ToolClass::Edit, &touched, folder)
    }

    #[test]
    fn only_changes_in_the_folder_go_unasked() {
        let folder = tempfile::tempdir().unwrap();
        let (work, other) = (folder.path().join("work"), folder.path().join("other"));
        for folder in [&work, &other] {
            std::fs::create_dir(folder).unwrap();
        }
        assert!(edit(&work, "new/file.txt"));
        assert!(edit(&work, &work.join("a").to_string_lossy()));
        for path in ["../other/a", "", &other.join("a").to_string_lossy()] {
            assert!(!edit(&work, path), "{path}");
        }
        let nothing = Touched::default();
        assert!(!allowed(Mode::AcceptEdits, ToolClass::Edit, &nothing, &work), "it does not say what");
        assert!(!allowed(Mode::Supervised, ToolClass::Edit, &nothing, &work));
        assert!(allowed(Mode::Full, ToolClass::Command, &nothing, &work));

        let mut both = Touched::default();
        both.add(&json!({ "content": [{ "type": "diff", "changes": [
            { "operation": "move", "path": "a", "oldPath": other.join("b") }] }] }));
        assert!(!allowed(Mode::AcceptEdits, ToolClass::Edit, &both, &work));
    }

    #[cfg(unix)]
    #[test]
    fn a_link_out_of_the_folder_is_outside() {
        let folder = tempfile::tempdir().unwrap();
        let (work, other) = (folder.path().join("work"), folder.path().join("other"));
        for folder in [&work, &other] {
            std::fs::create_dir(folder).unwrap();
        }
        std::os::unix::fs::symlink(&other, work.join("link")).unwrap();
        assert!(!edit(&work, "link/a"));
    }

    #[test]
    fn addresses_are_paths() {
        assert_eq!(local("file:///srv/a"), "/srv/a");
        assert_eq!(local("file:///C:/a"), "C:/a");
        assert_eq!(local("a/b"), "a/b");
    }
}
