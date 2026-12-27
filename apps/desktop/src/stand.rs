//! The files of a project as a branch, tag or commit has them, on a page of their own. They are only read.

use std::path::Path;
use std::sync::Arc;

use crucible_files::{Access, Browser, browser};
use crucible_kit::{KeepsFocus, Link, Look, placeholder};
use crucible_proto::{Blob, Content, Failure, Files, NameKind, Named, ProjectId, Reason};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Tx, col, icon, row, text};

use crate::app::App;
use crate::attach::can_show;
use crate::field::chips;
use crate::project::{Listed, hint};
use crate::reason::said;

/// The branches and tags of a project, and the files of the one that is looked at.
#[derive(Default)]
pub struct Stand {
    of: Option<ProjectId>,
    pub names: Option<Result<Vec<Named>, Failure>>,
    asking: bool,
    /// What it was asked as: a name or the id of a commit.
    pub viewing: Option<String>,
    /// Which commit that is, `Ok(None)` if there is none by that name. `None` while it is asked for.
    pub commit: Option<Result<Option<String>, Failure>>,
    pub files: Browser,
    /// The bytes of the open file if it is no text, by its path.
    data: Option<(String, Arc<[u8]>)>,
}

const FILES: Access<App> = Access {
    read: |app| &app.stand.files,
    write: |app| &mut app.stand.files,
    open: App::open_stand_file,
    folder: |app, path, tx| app.stand.files.go_to_folder(path, tx),
    search: |_| {},
    project: |app| {
        let project = app.stand.of.and_then(|it| app.state.projects.get(&it));
        project.map(|it| it.name.clone()).unwrap_or_default()
    },
    refresh: None,
    keep_copy: None,
    open_with: |_, _, _, _| {},
    reveal: |_, _, _| {},
    full_path: |_, path| path.to_owned(),
    root: |_| None,
    mention: chips::file,
    add_to_chat: |_, _, _| {},
    change: |_, _| {},
    trash: |_, _, _| {},
    picture: |app, path, _| {
        let (shown, bytes) = app.stand.data.as_ref()?;
        let commit = app.stand.commit.as_ref()?.as_ref().ok()?.as_ref()?;
        (shown == path && can_show(Path::new(path)))
            .then(|| app.pictures.held(&format!("{commit}:{path}"), bytes))
            .flatten()
    },
    pictured: |_, _| None,
    offer_picture: None,
    inline: |_, _, _| None,
    enlarge: |_, _| {},
    preview: |_, _, _, _, _| None,
    browse: None,
    follow: App::follow_link,
    // The file it leads to is one of another time.
    offer_link: |app, link, at| {
        if matches!(link, Link::Web(_)) {
            app.offer_link(link, at);
        }
    },
    enlarge_diagram: |app, source| app.enlarged_diagram = Some(source),
    said,
    writable: false,
};

impl App {
    /// Asks for the branches and tags if their list is in sight. What is known of another project is gone then.
    pub fn look_at_names(&mut self) {
        let project = self.project();
        if self.listed != Some(Listed::Names) || self.open.is_some() {
            return;
        }
        if self.stand.of != project {
            self.stand = Stand { of: project, ..Stand::default() };
        }
        if let (Some(project), Some(link)) = (project, &self.link)
            && !self.stand.asking
        {
            self.stand.asking = true;
            link.names(project);
        }
    }

    pub fn names_known(&mut self, project: ProjectId, found: Result<Vec<Named>, Failure>) {
        if self.stand.of == Some(project) {
            (self.stand.asking, self.stand.names) = (false, Some(found));
        }
    }

    /// Shows the files as a name or a commit has them.
    pub fn view_stand(&mut self, at: String) {
        let Some(project) = self.project() else { return };
        if self.stand.of != Some(project) {
            self.stand = Stand { of: Some(project), ..Stand::default() };
        }
        (self.stand.commit, self.stand.files, self.stand.data) = (None, Browser::default(), None);
        self.stand.viewing = Some(at.clone());
        if let Some(link) = &self.link {
            link.files_at(project, at);
        }
    }

    pub fn leave_stand(&mut self) {
        self.stand.viewing = None;
    }

    pub fn stand_known(
        &mut self,
        project: ProjectId,
        at: &str,
        found: Result<(Option<String>, Files), Failure>,
    ) {
        if self.stand.of != Some(project) || self.stand.viewing.as_deref() != Some(at) {
            return;
        }
        self.stand.commit = Some(found.map(|(commit, files)| {
            self.stand.files.list(files);
            commit
        }));
    }

    pub fn open_stand_file(&mut self, path: &str, line: Option<usize>, tx: &mut Tx) {
        self.stand.files.open(path, line, tx);
        self.stand.data = None;
        let commit = self.stand.commit.as_ref().and_then(|it| it.as_ref().ok()).and_then(Option::as_ref);
        if let (Some(project), Some(commit), Some(link)) = (self.stand.of, commit, &self.link) {
            link.file_at(project, commit.clone(), path.to_owned());
        }
    }

    pub fn stand_file_known(
        &mut self,
        project: ProjectId,
        commit: &str,
        path: &str,
        found: Result<(Option<Content>, Option<Blob>), Failure>,
    ) {
        let shown = self.stand.commit.as_ref().and_then(|it| it.as_ref().ok()).and_then(Option::as_deref);
        if self.stand.of != Some(project) || shown != Some(commit) {
            return;
        }
        let content = found.and_then(|(content, data)| {
            if let Some(data) = data {
                self.stand.data = Some((path.to_owned(), data.0.into()));
            }
            content.ok_or_else(|| Reason::Unknown.into())
        });
        self.stand.files.read(path, content);
    }
}

/// The branches and tags, on the project's page.
pub fn list(app: &App, look: &Look) -> El {
    let texts = look.texts;
    let list = col().key("names").w_full().gap(1.0);
    let names = match &app.stand.names {
        None => return list.child(hint(texts.names_loading, look)),
        Some(Err(failure)) => return list.child(hint(&said(failure, texts), look)),
        Some(Ok(names)) if names.is_empty() => return list.child(hint(texts.names_none, look)),
        Some(Ok(names)) => names,
    };
    list.children(names.iter().map(|it| entry(it, look)))
}

fn entry(named: &Named, look: &Look) -> El {
    let theme = &look.theme;
    let (glyph, kind) = match named.kind {
        NameKind::Branch => (&icons::GIT_BRANCH, look.texts.name_branch),
        NameKind::Remote => (&icons::GIT_BRANCH, look.texts.name_remote),
        NameKind::Tag => (&icons::TAG, look.texts.name_tag),
    };
    let name = named.name.clone();
    row()
        .key(format!("{:?}-{}", named.kind, named.name))
        .w_full()
        .h(size::ROW)
        .px(10.0)
        .gap(10.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .hover_fill(theme.calm.rest)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{}, {kind}", named.name))
        .focusable(true)
        .child(icon(glyph, size::ICON).color(theme.muted).a11y_hidden())
        .child(
            text(named.name.clone())
                .key("name")
                .font(font::UI)
                .color(theme.text)
                .grow(1.0)
                .shrink()
                .truncate(),
        )
        .child(text(kind).key("kind").font(font::SMALL).color(theme.muted))
        .on_press(move |app: &mut App| app.view_stand(name.clone()))
}

/// The files of what is looked at, instead of the project's page.
pub fn page(app: &App, look: &Look, width: f32, layer: &mut Vec<El>) -> Option<El> {
    let viewing = app.stand.viewing.as_ref().filter(|_| app.open.is_none())?;
    let (theme, texts) = (&look.theme, look.texts);
    // Back to where it was chosen.
    let from = if app.history.viewing.is_some() { texts.history } else { texts.names };
    let back = row()
        .key("back")
        .h(size::ROW)
        .px(8.0)
        .gap(6.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .hover_fill(theme.calm.rest)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{}: {from}", texts.back))
        .keeps_focus()
        .child(icon(&icons::ARROW_LEFT, 14.0).color(theme.muted).a11y_hidden())
        .child(text(from).font(font::UI).color(theme.muted))
        .on_press(App::leave_stand);
    let short = |it: &str| if it.len() == 40 { it.chars().take(7).collect() } else { it.to_owned() };
    let commit = app.stand.commit.as_ref().and_then(|it| it.as_ref().ok()).and_then(Option::as_deref);
    let about = commit.filter(|it| *it != viewing).map(|it| {
        text(format!("{} {}", texts.stand_at, short(it))).key("commit").font(font::UI).color(theme.muted)
    });
    let title = row()
        .key("title")
        .w_full()
        .gap(10.0)
        .center_y()
        .child(text(short(viewing)).key("name").font(font::QUESTION).color(theme.text).shrink().truncate())
        .children(about);
    let head = col().key("head").w_full().gap(10.0).px(24.0).pt(12.0).pb(8.0).child(back).child(title);
    let body = match &app.stand.commit {
        None => placeholder(look, texts.files_loading),
        Some(Err(failure)) => placeholder(look, &said(failure, texts)),
        Some(Ok(None)) => placeholder(look, texts.stand_gone),
        Some(Ok(Some(_))) => browser(app, look, FILES, width, None, layer),
    };
    Some(
        col()
            .key("stand-page")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .child(head)
            .child(row().key("rule").w_full().h(1.0).fill(theme.line))
            .child(body.key("body")),
    )
}
