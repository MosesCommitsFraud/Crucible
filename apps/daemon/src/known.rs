//! The projects that agents have worked in before Crucible.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crucible_proto::{KnownProject, Time};

/// An agent was in a folder, and when, if that was a conversation.
#[derive(Clone)]
pub struct Worked {
    pub agent: String,
    pub folder: PathBuf,
    pub at: Option<Time>,
}

/// Leaves out what is gone and what nobody would call a project. Sorted by name.
pub fn projects(worked: Vec<Worked>, home: Option<&Path>, temporary: &[PathBuf]) -> Vec<KnownProject> {
    let mut known: HashMap<PathBuf, Option<KnownProject>> = HashMap::new();
    for Worked { agent, folder, at } in worked {
        // On Windows some agents write slashes.
        let folder: PathBuf = folder.components().collect();
        // There may be thousands of conversations, but few folders.
        let project = known.entry(folder).or_insert_with_key(|it| {
            let fits = is_project(it, home) && !temporary.iter().any(|other| it.starts_with(other));
            fits.then(|| KnownProject { root: it.to_string_lossy().into(), ..KnownProject::default() })
        });
        let Some(project) = project else { continue };
        if !project.agents.contains(&agent) {
            project.agents.push(agent);
        }
        project.threads += u32::from(at.is_some());
        project.latest = project.latest.max(at);
    }
    let mut known: Vec<_> = known.into_iter().filter_map(|(folder, it)| Some((folder, it?))).collect();
    known.sort_by_cached_key(|(folder, _)| {
        (folder.file_name().map(|name| name.to_string_lossy().to_lowercase()), folder.clone())
    });
    known.into_iter().map(|it| it.1).collect()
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
        let at =
            |agent: &str, folder: &str, at| Worked { agent: agent.into(), folder: home.join(folder), at };
        let none =
            ["", "code/gone", "code/tree", "code/b/.claude/worktrees/x"].map(|it| at("One", it, Some(9)));
        let found = [at("One", "code/b", None), at("Two", "code/b/", Some(3)), at("One", "code/b", Some(7))];
        let found = found.into_iter().chain(none).chain([at("Two", "code/A", None)]).collect();
        let known = projects(found, Some(home), &[]);
        let path = |it: &str| home.join(it).components().collect::<PathBuf>().to_string_lossy().into_owned();
        assert_eq!(
            known,
            [
                KnownProject { root: path("code/A"), agents: vec!["Two".into()], ..KnownProject::default() },
                KnownProject {
                    root: path("code/b"),
                    agents: vec!["One".into(), "Two".into()],
                    threads: 2,
                    latest: Some(7),
                    ..KnownProject::default()
                },
            ]
        );
    }
}
