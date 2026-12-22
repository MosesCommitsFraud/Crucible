//! The repositories that belong to a project besides its own folder, and the dialog that adds one.

use std::collections::HashMap;
use std::path::Path;

use crucible_proto::{Command, Failure, Folder, Project, ProjectFolder, ProjectId, TrackedFolder};
use rune::{TextEdit, Tx};

use crate::app::App;
use crate::others::{Thing, below};
use crate::palette::adding::{is_path, split};

/// The field of the dialog.
pub const PATH: &str = "tracked-path";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Listed {
    pub folders: Vec<ProjectFolder>,
    /// What an editor's list names besides.
    pub offered: Vec<TrackedFolder>,
}

#[derive(Default)]
pub struct Tracked {
    known: HashMap<ProjectId, Listed>,
    pub adding: Option<Adding>,
}

impl Tracked {
    pub fn of(&self, project: ProjectId) -> Option<&Listed> {
        self.known.get(&project)
    }
}

pub struct Adding {
    pub project: ProjectId,
    pub path: TextEdit,
    /// The folder that is listed.
    asked: Option<String>,
    found: Option<Result<Folder, Failure>>,
}

impl Adding {
    /// The listed folder, if it is the one that is written.
    pub fn folder(&self) -> Option<&Result<Folder, Failure>> {
        self.found.as_ref().filter(|_| self.asked.as_deref() == Some(split(&self.path.text).0))
    }

    /// The folders that go on like what is written.
    pub fn folders(&self) -> Vec<&str> {
        let Some(Ok(folder)) = self.folder() else { return Vec::new() };
        let begun = split(&self.path.text).1.to_lowercase();
        folder.folders.iter().map(String::as_str).filter(|it| it.to_lowercase().starts_with(&begun)).collect()
    }

    /// What would be added.
    pub fn chosen(&self) -> Option<TrackedFolder> {
        let typed = self.path.text.trim();
        let path = match (self.folder(), split(typed).1) {
            (Some(Ok(folder)), "") => folder.path.clone(),
            (Some(Ok(folder)), name) => below(&folder.path, name),
            (_, _) if is_path(typed) && !typed.starts_with('~') => typed.to_owned(),
            _ => return None,
        };
        let path = path.trim_end_matches(['/', '\\']).to_owned();
        let name = split(&path).1.trim().chars().take(128).collect::<String>();
        (!name.is_empty()).then_some(TrackedFolder { path, name })
    }
}

/// From the project's folder on for what lies in it.
pub fn short<'a>(path: &'a str, project: &Project) -> &'a str {
    let rest = path.strip_prefix(project.root.trim_end_matches(['/', '\\']));
    rest.and_then(|it| it.strip_prefix(['/', '\\'])).filter(|it| !it.is_empty()).unwrap_or(path)
}

impl App {
    /// They are looked up on disk, so what is known may be old.
    pub fn look_at_tracked(&mut self, project: ProjectId) {
        if let Some(link) = &self.link {
            link.project_folders(project);
        }
    }

    pub fn tracked_known(&mut self, project: ProjectId, listed: Listed) {
        self.tracked.known.insert(project, listed);
        if self.thread().is_some_and(|it| it.project == Some(project)) {
            self.look_beyond();
        }
    }

    pub fn track(&mut self, project: ProjectId, folder: TrackedFolder) {
        let Some(known) = self.state.projects.get(&project) else { return };
        let mut folders = known.tracked.clone();
        if folders.iter().all(|it| it.path != folder.path) {
            folders.push(folder);
            self.run(Command::TrackFolders { project, folders });
        }
    }

    pub fn untrack(&mut self, project: ProjectId, path: &str) {
        let Some(known) = self.state.projects.get(&project) else { return };
        let folders = known.tracked.iter().filter(|it| it.path != path).cloned().collect();
        self.run(Command::TrackFolders { project, folders });
    }

    /// Those next to the project's folder are the likely ones.
    pub fn add_tracked(&mut self, project: ProjectId, tx: &mut Tx) {
        let Some(known) = self.state.projects.get(&project) else { return };
        let above = Path::new(&known.root).parent().map(|it| it.to_string_lossy().into_owned());
        let begin = below(above.as_deref().unwrap_or(&known.root), "");
        self.tracked.adding = Some(Adding { project, path: TextEdit::default(), asked: None, found: None });
        self.write_tracked(begin, tx);
    }

    pub fn write_tracked(&mut self, path: String, tx: &mut Tx) {
        let Some(adding) = &mut self.tracked.adding else { return };
        adding.path = TextEdit::new(path);
        adding.path.set_caret(adding.path.text.len());
        self.look_for_tracked();
        tx.focus(PATH, false);
    }

    /// Asks what is in the folder that is written, once for each.
    pub fn look_for_tracked(&mut self) {
        let Some(adding) = &mut self.tracked.adding else { return };
        let of = split(&adding.path.text).0;
        if of.is_empty() || adding.asked.as_deref() == Some(of) {
            return;
        }
        let of = of.to_owned();
        let machine = self.others.homes.of(Thing::Project(adding.project));
        if let Some(link) = &self.link {
            link.folder(machine.as_deref(), of.clone());
        }
        (adding.asked, adding.found) = (Some(of), None);
    }

    pub fn tracked_folder_known(&mut self, path: &str, found: &Result<Folder, Failure>) {
        if let Some(adding) = self.tracked.adding.as_mut().filter(|it| it.asked.as_deref() == Some(path)) {
            adding.found = Some(found.clone());
        }
    }

    pub fn take_tracked(&mut self) {
        let Some((project, folder)) =
            self.tracked.adding.as_ref().and_then(|it| Some((it.project, it.chosen()?)))
        else {
            return;
        };
        self.tracked.adding = None;
        self.track(project, folder);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_is_the_listed_folder_or_one_in_it() {
        let found = Folder {
            path: "/work".into(),
            above: Some("/".into()),
            folders: vec!["app".into(), "Apples".into(), "tool".into()],
        };
        let of = |typed: &str| Adding {
            project: ProjectId::new(),
            path: TextEdit::new(typed),
            asked: Some("~/".into()),
            found: Some(Ok(found.clone())),
        };
        let chosen = |typed: &str| of(typed).chosen().map(|it| (it.path, it.name));
        assert_eq!(of("~/ap").folders(), ["app", "Apples"]);
        assert_eq!(chosen("~/app"), Some(("/work/app".into(), "app".into())));
        assert_eq!(chosen("~/"), Some(("/work".into(), "work".into())));
        // Nobody knows yet where that is.
        assert_eq!(chosen("~/app/"), None);
        assert_eq!(chosen(""), None);
    }
}
