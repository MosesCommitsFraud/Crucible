//! The pictures in the folder of a project, to choose its icon from.

use std::path::Path;

use crucible_proto::{Command, ProjectIcon, ProjectId, TerminalPlace};
use crucible_theme::{file_icon, icons};
use rune::{FileDialogOptions, Tx};

use super::View;
use super::files::{found, name};
use super::items::{Group, Item, Sign};
use crate::app::App;
use crate::reason::own;

const KINDS: [&str; 7] = ["svg", "png", "ico", "jpg", "jpeg", "webp", "gif"];

fn is_picture(path: &str) -> bool {
    let kind = path.rsplit_once('.').map(|it| it.1.to_ascii_lowercase());
    kind.is_some_and(|it| KINDS.contains(&it.as_str()))
}

impl App {
    pub fn choose_picture(&mut self, project: ProjectId, tx: &mut Tx) {
        self.open_palette(Some(View::Pictures(project)), tx);
    }

    /// Which project one is chosen for.
    fn pictures_for(&self) -> Option<ProjectId> {
        match self.palette.as_ref()?.view()? {
            View::Pictures(project) => Some(project),
            _ => None,
        }
    }

    pub(super) fn look_for_pictures(&self, project: ProjectId) {
        if let Some(link) = &self.link {
            link.mentionable(TerminalPlace::Project { project });
        }
    }

    /// The files of a project are known.
    pub fn pictures_known(&mut self, place: TerminalPlace, paths: &[String]) {
        let project = self.pictures_for();
        if project.is_none_or(|project| place != TerminalPlace::Project { project }) {
            return;
        }
        if let Some(palette) = &mut self.palette {
            palette.pictures = Some(paths.iter().filter(|it| is_picture(it)).cloned().collect());
        }
        self.load_pictures();
    }

    /// Those that are listed now.
    pub(super) fn load_pictures(&self) {
        let Some(project) = self.pictures_for().and_then(|it| self.state.projects.get(&it)) else { return };
        let Some(palette) = &self.palette else { return };
        let listed = found(palette.pictures.as_deref().unwrap_or_default(), &palette.search.text);
        self.emblems.load(listed.into_iter().map(|it| Path::new(&project.root).join(it.0)).collect());
    }

    /// The same with the dialog of the system, where also files outside of the project can be chosen.
    pub(super) fn choose_picture_in_system(&mut self, kinds: &str, tx: &mut Tx) {
        let Some(project) = self.pictures_for() else { return };
        let Some(root) = self.state.projects.get(&project).map(|it| std::path::PathBuf::from(&it.root))
        else {
            return;
        };
        let options = FileDialogOptions {
            directory: Some(root.clone()),
            filters: vec![(kinds.to_owned(), KINDS.map(str::to_owned).to_vec())],
            ..FileDialogOptions::default()
        };
        tx.open_file(options, move |app: &mut App, chosen, _| match chosen {
            Ok(Some(path)) => {
                let path = path.strip_prefix(&root).unwrap_or(&path).to_string_lossy().into_owned();
                app.palette = None;
                app.run(Command::SetIcon { project, icon: Some(ProjectIcon::File { path }) });
            }
            Ok(None) => {}
            Err(error) => app.problem = Some(own(&error)),
        });
    }
}

pub fn group(app: &App, project: ProjectId) -> Group {
    let palette = app.palette.as_ref();
    let word = palette.map_or("", |it| it.search.text.as_str());
    let written = !word.trim().is_empty();
    let all = palette.and_then(|it| it.pictures.as_deref()).unwrap_or_default();
    let items = found(all, word).into_iter().map(|(path, marks)| {
        let of = path.to_owned();
        let mut item = Item::act(path, &icons::FILE, name(path), move |app: &mut App, _, _| {
            app.run(Command::SetIcon { project, icon: Some(ProjectIcon::File { path: of.clone() }) });
        });
        item.sign = Sign::Picture(project, file_icon(path));
        item.marks = written.then_some(marks);
        item.about(path)
    });
    let items = items.collect();
    let name = app.state.projects.get(&project).map(|it| it.name.clone());
    Group { name: name.unwrap_or_default().into(), items }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_known_by_the_end_of_its_name() {
        assert!(["logo.svg", "assets/Icon.PNG"].into_iter().all(is_picture));
        assert!(["logo.svg.txt", "png", "src/main.rs"].into_iter().all(|it| !is_picture(it)));
    }
}
