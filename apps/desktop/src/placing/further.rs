//! The other repositories of a project that goes to another computer: where each of them comes to lie there, and the
//! list in which the user leaves some of them here.

use std::collections::HashSet;

use crucible_kit::Look;
use crucible_proto::{Cloning, Failure, FolderState, ProjectFolder, ProjectId, Reason};
use crucible_theme::{font, size};
use rune::{Cursor, El, ScrollSpec, col, row, text};
use rune_kit::Checkbox;

use super::Placing;
use super::address::over;
use super::view::{HIGH, PATH};
use crate::app::App;
use crate::link::copy::Beside;
use crate::palette::adding::split;
use crate::reason::said;
use crate::toasts::Tone;
use crate::tracked::short;

pub struct Further {
    /// Where it is now.
    pub path: String,
    pub name: String,
    /// Without one, no other computer can get it.
    pub address: Option<String>,
    /// Where it will be.
    pub folder: String,
}

/// The folder next to this one.
fn beside(folder: &str, name: &str) -> String {
    let folder = folder.trim_end_matches(['/', '\\']);
    let above = folder.rfind(['/', '\\']).map_or(folder, |at| &folder[..at]);
    format!("{above}/{name}")
}

impl Placing {
    pub(super) fn takes(&self, it: &Further) -> bool {
        it.address.is_some() && !self.left.contains(&it.path)
    }

    fn leave(&mut self, path: &str) {
        if !self.left.remove(path) {
            self.left.insert(path.to_owned());
        }
    }
}

impl App {
    pub fn clonable_known(&mut self, project: ProjectId, folders: Vec<ProjectFolder>) {
        if let Some(placing) = self.placing.as_mut().filter(|it| it.project == project) {
            placing.more = Some(folders);
        }
    }

    /// Those in the project's folder come to lie there again, the others next to it.
    pub(super) fn further(&self) -> Vec<Further> {
        let Some(placing) = &self.placing else { return Vec::new() };
        let Some(project) = self.state.projects.get(&placing.project) else { return Vec::new() };
        let whole = placing.folder.text.trim().trim_end_matches(['/', '\\']);
        let within = self.repositories.get(&placing.project).and_then(|it| it.as_ref()?.within.as_deref());
        let root = within.filter(|it| !it.is_empty()).map_or(whole.to_owned(), |it| format!("{whole}/{it}"));
        let by_host = self.defaults_at(&placing.to).by_host;
        let all = placing.more.iter().flatten().filter(|it| it.state == FolderState::Git);
        let place = |it: &ProjectFolder| {
            let inner = short(&it.path, project);
            let folder = match &it.address {
                _ if inner != it.path => format!("{root}/{}", inner.replace('\\', "/")),
                Some(address) if by_host => self.usual_place_of(address, &placing.to),
                _ => beside(whole, split(it.path.trim_end_matches(['/', '\\'])).1),
            };
            let address = it.address.clone();
            let address = address.map(|it| placing.way.and_then(|way| over(&it, way)).unwrap_or(it));
            Further { path: it.path.clone(), name: it.name.clone(), address, folder }
        };
        let mut taken = HashSet::from([whole.to_lowercase()]);
        let apart = |mut it: Further| {
            let (folder, mut next) = (it.folder.clone(), 2);
            while !taken.insert(it.folder.to_lowercase()) {
                it.folder = format!("{folder}-{next}");
                next += 1;
            }
            it
        };
        all.map(place).map(apart).collect()
    }

    /// What is cloned besides the project itself.
    pub(super) fn chosen_further(&self) -> Vec<Beside> {
        let Some(placing) = &self.placing else { return Vec::new() };
        let all = self.further().into_iter().filter(|it| placing.takes(it));
        all.filter_map(|it| {
            let (clone, name, folder) = (ProjectId::new(), it.name, it.folder);
            Some(Beside { clone, name, address: it.address?, folder })
        })
        .collect()
    }

    /// They are shown like the project before, now that it is there.
    pub(super) fn begin_beside(&mut self, begun: Vec<Cloning>) {
        self.placed.beside.extend(begun.iter().map(|it| it.project));
        self.clones.extend(begun);
    }

    /// One of them belongs to the project there, or it will not.
    pub fn cloned_beside(&mut self, clone: ProjectId, name: &str, result: Result<(), Failure>) {
        self.cloned.insert(clone);
        self.placed.beside.remove(&clone);
        self.clones.retain(|it| it.project != clone);
        if let Err(problem) = result
            && problem.reason != Some(Reason::Stopped)
        {
            let texts = self.texts(self.language.as_deref());
            let title = texts.place_further_failed.replacen("{}", name, 1);
            self.say(title, Some(said(&problem, texts)), Tone::Warning);
        }
    }
}

/// `None` for a project that has no other one.
pub(super) fn list(app: &App, placing: &Placing, look: &Look) -> Option<El> {
    let all = app.further();
    let (t, texts) = (&look.theme.t, look.texts);
    let title = text(texts.place_further).font(font::UI_MEDIUM).color(t.foreground);
    let lines = all.iter().enumerate().map(|(at, it)| line(it, placing.takes(it), at > 0, look));
    let lines = col()
        .key("repositories")
        .w_full()
        .max_h(HIGH)
        .radius(size::CONTROL_RADIUS)
        .border(1.0, t.border)
        .padding(1.0)
        .scroll(ScrollSpec::default())
        .children(lines);
    let why = text(texts.place_further_why).key("why").font(font::SMALL).color(t.muted_foreground).wrap();
    (!all.is_empty()).then(|| col().key("further").w_full().gap(6.0).child(title).child(lines).child(why))
}

fn line(it: &Further, on: bool, below: bool, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let off = it.address.is_none();
    let path = it.path.clone();
    let take = move |app: &mut App| {
        if let Some(placing) = &mut app.placing {
            placing.leave(&path);
        }
    };
    let check = Checkbox::new(on)
        .label(it.name.clone())
        .hide_label()
        .disabled(off)
        .on_toggle(take.clone())
        .build(&look.theme.kit)
        .key("take")
        .padding(4.0)
        .mx(-4.0)
        .my(-4.0);
    let place = if off { texts.place_no_address.to_owned() } else { it.folder.clone() };
    let place = text(place).key("place").font(if off { font::SMALL } else { PATH }).color(t.muted_foreground);
    let line = row()
        .key(it.path.replace(['/', '\\'], "-"))
        .w_full()
        .min_h(size::TARGET + 4.0)
        .px(10.0)
        .gap(8.0)
        .center_y()
        .border_sides([if below { 1.0 } else { 0.0 }, 0.0, 0.0, 0.0], t.border)
        .child(check)
        .child(
            text(it.name.clone())
                .key("name")
                .font(font::UI)
                .color(t.foreground)
                .truncate()
                .min_w(0.0)
                .grow(1.0)
                .shrink(),
        )
        .child(place.truncate_middle().min_w(0.0).max_w(300.0).shrink())
        .help(it.address.clone().unwrap_or_default());
    if off { line.opacity(size::OFF) } else { line.cursor(Cursor::Pointer).on_press(take) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_repositories_with_the_same_name_get_a_folder_each() {
        let mut app = App::new();
        (crate::demo::SCENES.iter().find(|it| it.0 == "place-menu").unwrap().1)(&mut app);
        let project = app.project().unwrap();
        app.ask_to_place(project, &mut rune::Tx::default());
        let folder = |path: &str| ProjectFolder {
            path: path.into(),
            name: "docs".into(),
            found: false,
            state: FolderState::Git,
            address: Some(format!("https://github.com{path}.git")),
        };
        let placing = app.placing.as_mut().unwrap();
        placing.folder = rune::TextEdit::new("~/app");
        placing.more = Some(vec![folder("/a/docs"), folder("/b/docs"), folder("/c/app")]);
        let folders: Vec<_> = app.further().into_iter().map(|it| it.folder).collect();
        assert_eq!(folders, ["~/docs", "~/docs-2", "~/app-2"]);
    }

    #[test]
    fn a_folder_next_to_another_one_is_written_like_it() {
        for (folder, there) in [
            ("~/code/app/", "~/code/docs"),
            ("C:\\work\\app", "C:\\work/docs"),
            ("~", "~/docs"),
            ("/app", "/docs"),
        ] {
            assert_eq!(beside(folder, "docs"), there);
        }
    }
}
