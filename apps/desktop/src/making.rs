//! New projects that are not on this computer yet: copies of a repository, and empty ones.

use std::collections::BTreeSet;
use std::path::PathBuf;

use crucible_client::ClientError;
use crucible_kit::{KeepsFocus, Look};
use crucible_proto::{Cloning, Failure, ProjectId, Publish, Reason};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, col, icon, row, text};

use crate::app::App;
use crate::defaults::by_host;
use crate::handing::Home;
use crate::others::Thing;
use crate::reason::said;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Clone,
    Empty,
}

/// What the folder will be called for a name or an address, once that is clear.
pub fn name_of(kind: Kind, said: &str) -> Option<String> {
    let said = said.trim();
    let name = match kind {
        Kind::Empty => said,
        Kind::Clone => {
            let path = said.trim_end_matches(['/', '\\']);
            let last = path.rsplit(['/', '\\', ':']).next()?;
            last.strip_suffix(".git").unwrap_or(last)
        }
    };
    let usable = !name.is_empty() && !matches!(name, "." | "..") && !name.contains(['/', '\\', ':']);
    usable.then(|| name.to_owned())
}

/// Where a copy of the repository goes, unless the user wants it elsewhere.
pub fn folder_of(app: &App, address: &str) -> PathBuf {
    let host = by_host(address).filter(|_| app.state.defaults.by_host);
    let name = host.unwrap_or_else(|| name_of(Kind::Clone, address).unwrap_or_default().into());
    app.projects_folder().join(name)
}

/// Where a copy comes from and where it goes, to begin it again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Copying {
    pub address: String,
    pub folder: String,
}

/// How a copy ended that the user may not have looked at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ended {
    There(ProjectId),
    Stopped,
    Failed(String),
}

impl App {
    /// Copies the repository into the folder, or starts an empty one there and on a server.
    pub fn make(&mut self, address: Option<String>, folder: String, hosted: Option<Publish>) {
        let Some(link) = &self.link else { return };
        let project = ProjectId::new();
        match address {
            None => {
                link.create_project(project, folder);
                self.hosting.extend(hosted.map(|it| (project, it)));
            }
            Some(address) => {
                // The daemon's own list comes a little later.
                let name = name_of(Kind::Empty, folder.rsplit(['/', '\\']).next().unwrap_or_default());
                let name = name.unwrap_or_else(|| folder.clone());
                self.clones.push(Cloning { project, name, folder: folder.clone(), percent: 0 });
                link.clone_project(project, address.clone(), folder.clone());
                self.copying.insert(project, Copying { address, folder });
            }
        }
    }

    /// The list of one computer. Those of the others stay, and so do those that it was not told about yet.
    pub fn clones_known(&mut self, of: &Home, mut clones: Vec<Cloning>) {
        clones.retain(|it| !self.cloned.contains(&it.project));
        let listed: Vec<_> = clones.iter().map(|it| it.project).collect();
        if let Some(address) = of {
            listed.iter().for_each(|it| self.others.homes.put(Thing::Project(*it), address));
        }
        let mut stay = std::mem::take(&mut self.clones);
        stay.retain(|it| {
            let elsewhere = self.home_of(Thing::Project(it.project)) != *of;
            !listed.contains(&it.project) && (elsewhere || self.placed.contains(it.project))
        });
        self.clones = clones;
        self.clones.extend(stay);
    }

    /// The project is there, or it will not be.
    pub fn made(&mut self, project: ProjectId, result: Result<(), Failure>) {
        self.cloned.insert(project);
        self.clones.retain(|it| it.project != project);
        if result.is_ok() {
            self.host_project(project);
        }
        self.hosting.remove(&project);
        if let Some(copying) = self.copying.remove(&project) {
            return self.copied(project, copying, result);
        }
        match result {
            // Whoever works in a thread by now stays there.
            Ok(()) if self.open.is_none() => self.choose_project(Some(project)),
            Ok(()) => {}
            Err(problem) if problem.reason == Some(Reason::Stopped) => {}
            Err(problem) => self.problem = Some(problem),
        }
    }

    /// Says how it ended, unless the user sees that anyway.
    fn copied(&mut self, project: ProjectId, copying: Copying, result: Result<(), Failure>) {
        let texts = self.texts(self.language.as_deref());
        let ended = match result {
            // Whoever works in a thread by now stays there.
            Ok(()) if self.open.is_none() => return self.choose_project(Some(project)),
            Ok(()) => Ended::There(project),
            Err(problem) if problem.reason == Some(Reason::Stopped) => Ended::Stopped,
            // The copy itself may well go on without this window.
            Err(problem) if problem == Failure::from(ClientError::Disconnected) => {
                self.problem = Some(problem);
                return;
            }
            Err(problem) => Ended::Failed(said(&problem, texts)),
        };
        self.say_of_copy(copying, ended);
    }

    /// Asks how far they are, as long as there are any.
    pub fn watch_clones(&self) {
        let homes: BTreeSet<Home> =
            self.clones.iter().map(|it| self.home_of(Thing::Project(it.project))).collect();
        if let Some(link) = &self.link {
            homes.iter().for_each(|it| link.clones(it.as_deref()));
        }
    }
}

/// Those that are being cloned, below the projects.
pub fn clones(app: &App, look: &Look) -> Option<El> {
    let theme = &look.theme;
    let line = |clone: &Cloning| {
        let project = clone.project;
        let stop = row()
            .key("stop")
            .size(24.0, 24.0)
            .center()
            .radius(size::CONTROL_RADIUS)
            .hover(theme.frame_hover)
            .cursor(Cursor::Pointer)
            .role("button")
            .label(look.texts.stop_clone)
            .help(look.texts.stop_clone)
            .keeps_focus()
            .child(icon(&icons::X, 14.0).color(theme.frame_text).a11y_hidden())
            .on_press(move |app: &mut App| {
                if let Some(link) = &app.link {
                    link.stop_clone(project);
                }
            });
        row()
            .key(project.to_string())
            .w_full()
            .h(size::ROW)
            .pl(10.0)
            .pr(4.0)
            .gap(8.0)
            .center_y()
            .child(crucible_kit::working(look, theme.frame_text))
            .child(
                text(clone.name.clone()).font(font::UI).color(theme.frame_text).truncate().grow(1.0).shrink(),
            )
            .child(
                text(format!("{} %", clone.percent))
                    .key("percent")
                    .font(font::SMALL)
                    .color(theme.frame_muted),
            )
            .child(stop)
    };
    (!app.clones.is_empty())
        .then(|| col().key("clones").w_full().gap(1.0).children(app.clones.iter().map(line)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clone_is_named_after_its_address() {
        for address in [
            "https://example.org/team/tool.git",
            " https://example.org/team/tool/ ",
            "git@example.org:team/tool.git",
            "example.org:tool",
            "/srv/git/tool.git",
        ] {
            assert_eq!(name_of(Kind::Clone, address).as_deref(), Some("tool"), "{address}");
        }
        assert_eq!(name_of(Kind::Clone, "  "), None);
        assert_eq!(name_of(Kind::Clone, "https://example.org/.."), None);
        assert_eq!(name_of(Kind::Empty, " my tool ").as_deref(), Some("my tool"));
        assert_eq!(name_of(Kind::Empty, "a/b"), None);
        assert_eq!(name_of(Kind::Empty, ".."), None);
    }
}
