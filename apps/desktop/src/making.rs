//! New projects that are not on this computer yet: copies of a repository, and empty ones.

use std::path::PathBuf;

use crucible_kit::{KeepsFocus, Look, button};
use crucible_proto::{Cloning, Failure, ProjectId, Reason};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, FileDialogOptions, TextEdit, Tx, col, el, icon, row, spacer, text};
use rune_kit::{Dialog, MenuItem, TextInput, context_menu};

use crate::app::App;
use crate::defaults::by_host;
use crate::others::Reach;
use crate::reason::own;
use crate::sidebar::pick_project;

const FIELD: &str = "making-field";

/// A project that the user describes.
pub struct Making {
    pub kind: Kind,
    /// The address or the name.
    pub said: TextEdit,
    /// The folder it will be in.
    pub parent: PathBuf,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Clone,
    Empty,
}

impl Making {
    /// What its folder will be called, once that is clear.
    fn name(&self) -> Option<&str> {
        let said = self.said.text.trim();
        let name = match self.kind {
            Kind::Empty => said,
            Kind::Clone => {
                let path = said.trim_end_matches(['/', '\\']);
                let last = path.rsplit(['/', '\\', ':']).next()?;
                last.strip_suffix(".git").unwrap_or(last)
            }
        };
        let usable = !name.is_empty() && !matches!(name, "." | "..") && !name.contains(['/', '\\', ':']);
        usable.then_some(name)
    }
}

impl App {
    pub fn add_project_from(&mut self, tx: &Tx) {
        self.list.adding = Some(crate::sidebar::pressed(tx));
    }

    pub fn make_project(&mut self, kind: Kind, tx: &mut Tx) {
        let parent = self.projects_folder();
        self.making = Some(Making { kind, said: TextEdit::new(""), parent });
        tx.focus_when_shown(FIELD, false);
    }

    fn pick_parent(&mut self, tx: &mut Tx) {
        let directory = self.making.as_ref().map(|it| it.parent.clone());
        let options = FileDialogOptions { directory, ..FileDialogOptions::default() };
        tx.open_folder(options, |app: &mut App, chosen, _| match (chosen, &mut app.making) {
            (Ok(Some(folder)), Some(making)) => making.parent = folder,
            (Err(error), _) => app.problem = Some(own(&error)),
            _ => {}
        });
    }

    fn make(&mut self) {
        let (Some(making), Some(link)) = (&self.making, &self.link) else { return };
        let Some(name) = making.name() else { return };
        let hosts = (making.kind == Kind::Clone && self.state.defaults.by_host)
            .then(|| by_host(&making.said.text))
            .flatten();
        let folder = making.parent.join(hosts.unwrap_or_else(|| name.into()));
        let (project, folder) = (ProjectId::new(), folder.to_string_lossy().into_owned());
        match making.kind {
            Kind::Empty => link.create_project(project, folder),
            Kind::Clone => {
                // The daemon's own list comes a little later.
                let name = name.to_owned();
                self.clones.push(Cloning { project, name, folder: folder.clone(), percent: 0 });
                link.clone_project(project, making.said.text.trim().to_owned(), folder);
            }
        }
        self.making = None;
    }

    pub fn clones_known(&mut self, clones: Vec<Cloning>) {
        self.clones = clones;
        self.clones.retain(|it| !self.cloned.contains(&it.project));
    }

    /// The project is there, or it will not be.
    pub fn made(&mut self, project: ProjectId, result: Result<(), Failure>) {
        self.cloned.insert(project);
        self.clones.retain(|it| it.project != project);
        match result {
            // Whoever works in a thread by now stays there.
            Ok(()) if self.open.is_none() => self.choose_project(Some(project)),
            Ok(()) => {}
            Err(problem) if problem.reason == Some(Reason::Stopped) => {}
            Err(problem) => self.problem = Some(problem),
        }
    }

    /// Asks how far they are, as long as there are any.
    pub fn watch_clones(&self) {
        if let Some(link) = self.link.as_ref().filter(|_| !self.clones.is_empty()) {
            link.clones();
        }
    }
}

/// The ways to a project, where the button for them was pressed.
pub fn menu(app: &App, look: &Look, layer: &mut Vec<El>) {
    let Some(at) = app.list.adding else { return };
    let texts = look.texts;
    let making = |label: &str, key: &str, kind| {
        MenuItem::new(label).key(key).on_select_tx(move |app: &mut App, tx: &mut Tx| {
            app.list.adding = None;
            app.make_project(kind, tx);
        })
    };
    let others = app.others.all.iter().filter(|it| it.reach == Reach::Connected).enumerate();
    let others = others.map(|(at, it)| {
        let address = it.address.clone();
        MenuItem::new(texts.project_on.replacen("{}", &app.name_of(&Some(it.address.clone())), 1))
            .key(format!("other-{at}"))
            .on_select(move |app: &mut App| {
                app.list.adding = None;
                app.browse(address.clone(), String::new());
            })
    });
    let menu = context_menu("add-project", el(), Some(at))
        .label(texts.add_project)
        .on_close(|app: &mut App| app.list.adding = None)
        .item(MenuItem::new(texts.choose_folder).key("folder").on_select_tx(|app: &mut App, tx: &mut Tx| {
            app.list.adding = None;
            pick_project(tx);
        }))
        .item(making(texts.clone_project, "clone", Kind::Clone))
        .item(making(texts.create_project, "empty", Kind::Empty));
    others.fold(menu, |menu, it| menu.item(it)).build_overlay(&look.theme.kit, layer);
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

pub fn dialog(app: &App, look: &Look, layer: &mut Vec<El>) {
    let Some(making) = &app.making else { return };
    let (theme, texts) = (&look.theme, look.texts);
    let (title, wanted, act) = match making.kind {
        Kind::Clone => (texts.clone_project, texts.clone_address, texts.clone),
        Kind::Empty => (texts.create_project, texts.project_name, texts.create),
    };
    let field = TextInput::new(&making.said)
        .label(wanted)
        .placeholder(wanted)
        .width(None)
        .on_edit(|app: &mut App| match &mut app.making {
            Some(making) => &mut making.said,
            None => &mut app.list.search,
        })
        .on_submit(|app: &mut App, _| app.make())
        .build(&theme.kit)
        .key(FIELD);
    let name = making.name();
    let place = making.parent.join(name.unwrap_or_default());
    let place = row()
        .key("place")
        .w_full()
        .gap(12.0)
        .center_y()
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(text(texts.made_in).font(font::SMALL).color(theme.muted))
                .child(
                    text(place.to_string_lossy().into_owned())
                        .key("path")
                        .font(font::UI)
                        .color(theme.text)
                        .wrap()
                        .wrap_anywhere(),
                ),
        )
        .child(
            button(look, texts.change, false, true, |app: &mut App, tx: &mut Tx| app.pick_parent(tx))
                .key("change"),
        );
    let close = |app: &mut App| app.making = None;
    let buttons = row()
        .key("buttons")
        .w_full()
        .gap(8.0)
        .child(spacer())
        .child(button(look, texts.cancel, false, true, close).key("cancel"))
        .child(button(look, act, true, name.is_some(), App::make).key("act"));
    Dialog::new("making", title)
        .layer_margin(size::DIALOG_MARGIN)
        .open(true)
        .width(480.0)
        .fit()
        .body_padded(true)
        .on_close(close)
        .child(col().w_full().gap(16.0).child(field).child(place).child(buttons))
        .build(&theme.kit, layer);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clone_is_named_after_its_address() {
        let name = |kind, said: &str| {
            let making = Making { kind, said: TextEdit::new(said), parent: PathBuf::new() };
            making.name().map(str::to_owned)
        };
        for address in [
            "https://example.org/team/tool.git",
            " https://example.org/team/tool/ ",
            "git@example.org:team/tool.git",
            "example.org:tool",
            "/srv/git/tool.git",
        ] {
            assert_eq!(name(Kind::Clone, address).as_deref(), Some("tool"), "{address}");
        }
        assert_eq!(name(Kind::Clone, "  "), None);
        assert_eq!(name(Kind::Clone, "https://example.org/.."), None);
        assert_eq!(name(Kind::Empty, " my tool ").as_deref(), Some("my tool"));
        assert_eq!(name(Kind::Empty, "a/b"), None);
        assert_eq!(name(Kind::Empty, ".."), None);
    }
}
