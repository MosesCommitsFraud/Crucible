//! The repositories that belong to a project besides its own folder: those that lie in it, found on disk, and those
//! the user added from elsewhere.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crucible_proto::{Failure, FolderState, Project, ProjectFolder, Reason, Reply, TrackedFolder};
use serde_json::Value;

/// Editors keep a list of folders in a file with this ending.
const LISTED: &str = "code-workspace";

/// A linked worktree and a submodule have a file there. Both follow another repository.
fn has_history(folder: &Path) -> bool {
    folder.join(".git").is_dir()
}

fn name(folder: &Path) -> String {
    folder.file_name().unwrap_or(folder.as_os_str()).to_string_lossy().into_owned()
}

fn tracked(folder: &Path) -> TrackedFolder {
    TrackedFolder { path: folder.to_string_lossy().into_owned(), name: name(folder) }
}

fn children(folder: &Path) -> Vec<PathBuf> {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let entries = entries.filter(|it| {
        let name = it.file_name();
        !name.to_string_lossy().starts_with('.') && name != "node_modules"
    });
    let mut folders: Vec<_> = entries.map(|it| it.path()).filter(|it| it.is_dir()).collect();
    folders.sort();
    folders
}

/// The repositories in this folder. A child without one is looked into once, since many are kept in folders such as
/// `packages`.
pub fn found(root: &Path) -> Vec<TrackedFolder> {
    let mut found = Vec::new();
    for child in children(root) {
        if has_history(&child) {
            found.push(child);
        } else if !child.join(".git").exists() {
            found.extend(children(&child).into_iter().filter(|it| has_history(it)));
        }
    }
    let real = root.canonicalize().ok();
    let mut seen = HashSet::new();
    // A link may lead out of the folder, or to one that is there already.
    found.retain(|it| {
        it.canonicalize().is_ok_and(|it| {
            real.as_ref().is_some_and(|root| it.starts_with(root) && it != *root) && seen.insert(it)
        })
    });
    found.iter().map(|it| tracked(it)).collect()
}

/// What an editor's list of folders names besides this one, and the name of the file.
fn listed(root: &Path) -> Option<(String, Vec<TrackedFolder>)> {
    let entries = std::fs::read_dir(root).ok()?.flatten().map(|it| it.path());
    let file = entries.filter(|it| it.extension().is_some_and(|it| it == LISTED)).min()?;
    let said: Value = serde_json::from_str(&plain(&std::fs::read_to_string(&file).ok()?)).ok()?;
    let real = root.canonicalize().ok()?;
    let folders = said["folders"].as_array().into_iter().flatten().filter_map(|it| {
        let path = root.join(it["path"].as_str().filter(|it| !it.is_empty())?).canonicalize().ok()?;
        // Neither the project itself nor a folder it is in.
        if !path.is_dir() || real.starts_with(&path) {
            return None;
        }
        let path = unprefixed(path);
        let named = it["name"].as_str().map(str::trim).filter(|it| !it.is_empty()).map(str::to_owned);
        Some(TrackedFolder { name: named.unwrap_or_else(|| name(&path)), ..tracked(&path) })
    });
    Some((name(&file), folders.collect()))
}

/// Windows marks full paths in a way that few programs take.
fn unprefixed(path: PathBuf) -> PathBuf {
    match path.to_str().and_then(|it| it.strip_prefix(r"\\?\")) {
        Some(it) if !it.starts_with("UNC") => PathBuf::from(it),
        _ => path,
    }
}

/// JSON without the comments and the last commas that editors allow in theirs.
fn plain(written: &str) -> String {
    let mut said = String::with_capacity(written.len());
    let mut letters = written.trim_start_matches('\u{feff}').chars().peekable();
    let mut quoted = false;
    while let Some(it) = letters.next() {
        match it {
            '\\' if quoted => {
                said.push(it);
                said.extend(letters.next());
            }
            '"' => {
                quoted = !quoted;
                said.push(it);
            }
            '/' if !quoted && letters.peek() == Some(&'/') => {
                while letters.next_if(|it| *it != '\n').is_some() {}
            }
            '/' if !quoted && letters.next_if_eq(&'*').is_some() => {
                let mut last = ' ';
                for it in letters.by_ref() {
                    if last == '*' && it == '/' {
                        break;
                    }
                    last = it;
                }
            }
            ']' | '}' if !quoted => {
                let end = said.trim_end();
                said.truncate(end.strip_suffix(',').unwrap_or(end).len());
                said.push(it);
            }
            _ => said.push(it),
        }
    }
    said
}

fn state(folder: &Path) -> FolderState {
    if folder.join(".git").exists() {
        FolderState::Git
    } else if folder.is_dir() {
        FolderState::Plain
    } else {
        FolderState::Missing
    }
}

fn same(a: &str, b: &str) -> bool {
    a == b || Path::new(a).canonicalize().is_ok_and(|a| Path::new(b).canonicalize().is_ok_and(|b| a == b))
}

/// All of a project's, those that were added first, and what else could be added.
pub fn list(project: &Project) -> Result<Reply, Failure> {
    let root = Path::new(&project.root);
    if !root.is_dir() {
        return Err(Reason::NoFolder.into());
    }
    let added = &project.tracked;
    let is_added = |it: &TrackedFolder| added.iter().any(|other| same(&other.path, &it.path));
    let as_folder = |it: &TrackedFolder, found| ProjectFolder {
        path: it.path.clone(),
        name: it.name.clone(),
        found,
        state: state(Path::new(&it.path)),
        address: None,
    };
    let inner: Vec<_> = found(root).into_iter().filter(|it| !is_added(it)).collect();
    let (file, offered) = listed(root).unzip();
    let offered = offered.unwrap_or_default().into_iter();
    let offered =
        offered.filter(|it| !is_added(it) && !inner.iter().any(|other| same(&other.path, &it.path)));
    let offered = offered.collect();
    let folders =
        added.iter().map(|it| as_folder(it, false)).chain(inner.iter().map(|it| as_folder(it, true)));
    Ok(Reply::ProjectFolders { folders: folders.collect(), file, offered })
}

/// What a project tracks once this one belongs to it as well, or `None` if it does already.
pub fn with(project: &Project, folder: &Path) -> Option<Vec<TrackedFolder>> {
    // The window may have written the signs between the folders in another way.
    let folder: PathBuf = folder.components().collect();
    let new = tracked(&folder);
    let known = found(Path::new(&project.root));
    let has = known.iter().chain(&project.tracked).any(|it| same(&it.path, &new.path));
    (!has).then(|| project.tracked.iter().cloned().chain([new]).collect())
}

/// Whether the project has this one, just as it was named by [`list`].
pub fn has(root: &Path, added: &[TrackedFolder], path: &str) -> bool {
    added.iter().any(|it| it.path == path) || found(root).iter().any(|it| it.path == path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(root: &Path, tracked: Vec<TrackedFolder>) -> Project {
        let project = serde_json::json!({
            "id": crucible_proto::ProjectId::new(), "name": "tools", "root": root.to_str().unwrap(),
        });
        Project { tracked, ..serde_json::from_value(project).unwrap() }
    }

    #[test]
    fn repositories_in_the_folder_and_one_below_are_found() {
        let dir = tempfile::tempdir().unwrap();
        for it in ["app/.git", "app/inner/.git", "packages/one/.git", "packages/deep/two/.git"] {
            std::fs::create_dir_all(dir.path().join(it)).unwrap();
        }
        for it in ["node_modules/lib/.git", ".cache/.git", "plain/src", "linked"] {
            std::fs::create_dir_all(dir.path().join(it)).unwrap();
        }
        std::fs::write(dir.path().join("linked/.git"), "gitdir: elsewhere").unwrap();
        let names: Vec<_> = found(dir.path()).into_iter().map(|it| it.name).collect();
        assert_eq!(names, ["app", "one"]);
    }

    #[test]
    fn added_ones_come_first_and_an_editors_list_is_offered() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("tools");
        for it in ["tools/app/.git", "docs/.git", "notes"] {
            std::fs::create_dir_all(dir.path().join(it)).unwrap();
        }
        let list_of = "// Mine\n{ \"folders\": [ { \"path\": \".\" }, { \"path\": \"app\" }, { \"path\": \"../docs\", \
                       /* a name */ \"name\": \"Docs, all\" }, { \"path\": \"../gone\" }, ], }";
        std::fs::write(root.join("tools.code-workspace"), list_of).unwrap();
        let add = |name: &str| tracked(&dir.path().join(name));
        let said = |project: &Project| match list(project) {
            Ok(Reply::ProjectFolders { folders, file, offered }) => {
                assert_eq!(file.as_deref(), Some("tools.code-workspace"));
                let folders = folders.into_iter().map(|it| (it.name, it.found, it.state)).collect::<Vec<_>>();
                (folders, offered.into_iter().map(|it| it.name).collect::<Vec<_>>())
            }
            other => panic!("{other:?}"),
        };
        let (folders, offered) = said(&project(&root, vec![add("notes"), add("lost")]));
        assert_eq!(
            folders,
            [
                ("notes".into(), false, FolderState::Plain),
                ("lost".into(), false, FolderState::Missing),
                ("app".into(), true, FolderState::Git)
            ]
        );
        assert_eq!(offered, ["Docs, all"]);
        let (_, offered) = said(&project(&root, vec![add("docs")]));
        assert!(offered.is_empty());
    }
}
