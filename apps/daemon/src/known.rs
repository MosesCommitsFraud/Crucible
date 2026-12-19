//! The projects that agents have worked in before Crucible.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crucible_proto::KnownProject;

/// Leaves out what is gone and what nobody would call a project. Sorted by name.
pub fn projects(
    found: Vec<(String, Vec<PathBuf>)>,
    home: Option<&Path>,
    temporary: &[PathBuf],
) -> Vec<KnownProject> {
    let mut known: BTreeMap<PathBuf, Vec<String>> = BTreeMap::new();
    for (agent, folders) in found {
        // On Windows some agents write slashes.
        for folder in folders.iter().map(|it| it.components().collect::<PathBuf>()) {
            if is_project(&folder, home) && !temporary.iter().any(|it| folder.starts_with(it)) {
                let agents = known.entry(folder).or_default();
                if !agents.contains(&agent) {
                    agents.push(agent.clone());
                }
            }
        }
    }
    let mut known: Vec<_> = known.into_iter().collect();
    known.sort_by_cached_key(|it| it.0.file_name().map(|name| name.to_string_lossy().to_lowercase()));
    known
        .into_iter()
        .map(|(root, agents)| KnownProject { root: root.to_string_lossy().into(), agents })
        .collect()
}

fn is_project(folder: &Path, home: Option<&Path>) -> bool {
    let hidden = |it: &Path| it.components().any(|it| it.as_os_str().to_string_lossy().starts_with('.'));
    let inside = home.and_then(|it| folder.strip_prefix(it).ok()).unwrap_or(folder);
    let above_home = home.is_some_and(|it| it.starts_with(folder));
    // In a worktree `.git` is a file. It belongs to a project and is not one.
    let worktree = folder.join(".git").is_file();
    folder.is_absolute() && !above_home && !hidden(inside) && !worktree && folder.is_dir()
}

/// Where nobody keeps a project. On macOS the folders have two names.
pub fn temporary() -> Vec<PathBuf> {
    let known = ["/tmp", "/private/tmp", "/var/folders", "/private/var/folders"];
    known.iter().map(PathBuf::from).chain([std::env::temp_dir()]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_folders_that_look_like_projects_are_offered() {
        let temporary = tempfile::tempdir().unwrap();
        let home = temporary.path();
        for folder in ["code/b", "code/A", "code/tree", "code/b/.claude/worktrees/x"] {
            std::fs::create_dir_all(home.join(folder)).unwrap();
        }
        std::fs::write(home.join("code/tree/.git"), "gitdir: elsewhere").unwrap();
        let at = |it: &[&str]| it.iter().map(|it| home.join(it)).collect::<Vec<_>>();
        let found = vec![
            ("One".into(), at(&["code/b", "", "code/gone", "code/tree", "code/b/.claude/worktrees/x"])),
            ("Two".into(), at(&["code/b/", "code/A"])),
        ];
        let known = projects(found.clone(), Some(home), &[]);
        let path = |it: &str| home.join(it).components().collect::<PathBuf>().to_string_lossy().into_owned();
        assert_eq!(
            known,
            [
                KnownProject { root: path("code/A"), agents: vec!["Two".into()] },
                KnownProject { root: path("code/b"), agents: vec!["One".into(), "Two".into()] },
            ]
        );
    }
}
