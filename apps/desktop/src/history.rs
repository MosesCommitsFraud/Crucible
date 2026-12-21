//! The commits of a project, on its page, and what one of them changed.

use crucible_diff::Review;
use crucible_kit::{Look, button, icon_button, working};
use crucible_proto::{Changes, Failure, Logged, ProjectId};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, TextEdit, Tx, col, icon, row, spacer, text};
use rune_kit::TextInput;

use crate::app::App;
use crate::overview;
use crate::project::{Listed, hint};
use crate::reason;

/// How long a commit's id is when it is shown.
const SHORT: usize = 7;

/// What is known of the history of the project in sight.
#[derive(Default)]
pub struct History {
    of: Option<ProjectId>,
    pub known: Option<Result<Vec<Logged>, Failure>>,
    asking: bool,
    /// The commit on a page of its own, and what it changed.
    pub viewing: Option<String>,
    pub files: Review,
    pub failed: Option<Failure>,
    /// Words that the title, the author, the id or a branch must contain.
    pub search: TextEdit,
    /// Only the commits that changed this file.
    pub file: Option<String>,
}

/// Whether the commit is one of those sought. Every word must be found somewhere, whatever the case.
fn sought(commit: &Logged, search: &str) -> bool {
    let all =
        format!("{} {} {} {}", commit.title, commit.author, commit.id, commit.refs.join(" ")).to_lowercase();
    search.to_lowercase().split_whitespace().all(|word| all.contains(word))
}

const FILES: crucible_diff::Access<App> = crucible_diff::Access {
    read: |app| &app.history.files,
    write: |app| &mut app.history.files,
    choose: |_, _| {},
    ignore_space: |app, ignore| app.history.files.ignore_space(ignore),
    shared: |_| false,
    can_discard: |_| false,
    discard: |_, _, _| {},
    open_file: |_, _, _, _| {},
    send: |_, _| {},
    thread: false,
    file_history: Some(|app, path| app.history_of_file(Some(path.to_owned()))),
};

impl App {
    /// Asks for the history if it is in sight. What is known of another project is gone then.
    pub fn look_at_history(&mut self) {
        let project = self.project();
        if self.listed != Listed::History || self.open.is_some() {
            return;
        }
        if self.history.of != project {
            let search = std::mem::take(&mut self.history.search);
            self.history = History { of: project, search, ..History::default() };
        }
        if let (Some(project), Some(link)) = (project, &self.link)
            && !self.history.asking
        {
            self.history.asking = true;
            link.history(project, self.history.file.clone());
        }
    }

    pub fn history_known(
        &mut self,
        project: ProjectId,
        file: Option<&str>,
        found: Result<Vec<Logged>, Failure>,
    ) {
        // An answer for another file, or for all of them, came late.
        if self.history.of == Some(project) && self.history.file.as_deref() == file {
            self.history.asking = false;
            self.history.known = Some(found);
        }
    }

    /// The commits that changed one file, or all of them again, in the list.
    pub fn history_of_file(&mut self, file: Option<String>) {
        if self.history.file == file {
            self.history.viewing = None;
            return;
        }
        (self.history.file, self.history.known, self.history.viewing) = (file, None, None);
        self.history.asking = false;
        self.look_at_history();
    }

    pub fn view_commit(&mut self, id: String) {
        let Some(project) = self.history.of else { return };
        self.history.files = Review::default();
        self.history.failed = None;
        if let Some(link) = &self.link {
            link.commit_diff(project, id.clone());
        }
        self.history.viewing = Some(id);
    }

    fn leave_commit(&mut self) {
        self.history.viewing = None;
    }

    pub fn commit_diff_known(&mut self, project: ProjectId, id: &str, found: Result<Changes, Failure>) {
        if self.history.of != Some(project) || self.history.viewing.as_deref() != Some(id) {
            return;
        }
        match found {
            Ok(changes) => self.history.files.show(Some(changes)),
            Err(failure) => self.history.failed = Some(failure),
        }
    }
}

pub fn list(app: &App, look: &Look) -> El {
    let texts = look.texts;
    let again =
        icon_button(look, &icons::REFRESH, texts.look_again).key("again").on_press(|app: &mut App| {
            app.history.asking = false;
            app.look_at_history();
        });
    let field = TextInput::new(&app.history.search)
        .plain()
        .label(texts.search_history)
        .placeholder(texts.search_history)
        .width(None)
        .on_edit(|app: &mut App| &mut app.history.search)
        .build(&look.theme.kit)
        .key("search-field");
    let search = row()
        .key("search")
        .grow(1.0)
        .min_w(0.0)
        .gap(8.0)
        .center_y()
        .child(icon(&icons::SEARCH, 14.0).color(look.theme.muted).a11y_hidden())
        .child(row().key("text").grow(1.0).min_w(0.0).child(field));
    let controls = row()
        .key("controls")
        .w_full()
        .px(10.0)
        .py(4.0)
        .gap(8.0)
        .center_y()
        .child(search)
        .children(app.history.asking.then(|| working(look, look.theme.muted)))
        .child(again);
    // The file the list is limited to, with the way back to all commits.
    let file = app.history.file.as_ref().map(|path| {
        let whole = button(look, texts.whole_history, false, true, |app: &mut App| app.history_of_file(None))
            .key("whole");
        row()
            .key("file")
            .w_full()
            .px(10.0)
            .py(4.0)
            .gap(8.0)
            .center_y()
            .child(icon(&icons::HISTORY, 14.0).color(look.theme.muted).a11y_hidden())
            .child(text(path.clone()).key("path").font(font::CODE).color(look.theme.text).truncate().shrink())
            .child(spacer())
            .child(whole)
    });
    let rows = match &app.history.known {
        None => Vec::new(),
        Some(Err(failure)) => vec![hint(&reason::said(failure, texts), look)],
        Some(Ok(all)) if all.is_empty() => vec![hint(texts.no_history, look)],
        Some(Ok(all)) => {
            let search = app.history.search.text.trim();
            let found: Vec<El> =
                all.iter().filter(|it| sought(it, search)).map(|it| line(app, it, look)).collect();
            if found.is_empty() { vec![hint(texts.nothing_found, look)] } else { found }
        }
    };
    col().key("history").w_full().gap(1.0).child(controls).children(file).children(rows)
}

fn short(id: &str) -> &str {
    id.get(..SHORT).unwrap_or(id)
}

/// The branches and tags at a commit, each as a small pill.
fn refs(commit: &Logged, look: &Look) -> impl Iterator<Item = El> {
    let theme = &look.theme;
    commit.refs.iter().enumerate().map(move |(at, name)| {
        row()
            .key(format!("ref-{at}"))
            .h(20.0)
            .px(6.0)
            .center_y()
            .radius(10.0)
            .fill(theme.raised)
            .child(text(name.clone()).font(font::SMALL).color(theme.muted).truncate())
            .max_w(160.0)
    })
}

fn line(app: &App, commit: &Logged, look: &Look) -> El {
    let theme = &look.theme;
    let small = |it: String| text(it).font(font::SMALL).color(theme.muted);
    let about = format!("{} · {}", short(&commit.id), commit.author);
    let words = col()
        .key("words")
        .grow(1.0)
        .min_w(0.0)
        .gap(2.0)
        .child(text(commit.title.clone()).key("title").font(font::UI).color(theme.text).truncate())
        .child(small(about).key("about").truncate());
    let id = commit.id.clone();
    row()
        .key(format!("commit-{}", short(&commit.id)))
        .w_full()
        .px(10.0)
        .py(7.0)
        .gap(10.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .hover(theme.raised)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(commit.title.clone())
        .focusable(true)
        .on_press(move |app: &mut App| app.view_commit(id.clone()))
        .child(icon(&icons::GIT_COMMIT, size::ICON).color(theme.muted).a11y_hidden())
        .child(words)
        .children(refs(commit, look))
        .children(overview::span(commit.at, app.now).map(|it| small(it).key("when")))
}

/// The page of a commit, with what it changed.
pub fn page(app: &App, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    let id =
        app.history.viewing.as_deref().filter(|_| app.open.is_none() && app.listed == Listed::History)?;
    let commit = app.history.known.as_ref()?.as_ref().ok()?.iter().find(|it| it.id == id)?;
    let (theme, texts) = (&look.theme, look.texts);
    let back = row()
        .key("back")
        .h(size::ROW)
        .px(8.0)
        .gap(6.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .hover_fill(theme.raised)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{}: {}", texts.back, texts.history))
        .focusable(true)
        .child(icon(&icons::ARROW_LEFT, 14.0).color(theme.muted).a11y_hidden())
        .child(text(texts.history).font(font::UI).color(theme.muted))
        .on_press(App::leave_commit);
    let title = row()
        .key("title")
        .w_full()
        .gap(10.0)
        .child(text(commit.title.clone()).key("name").font(font::QUESTION).color(theme.text).shrink())
        .child(text(short(&commit.id).to_owned()).key("id").font(font::QUESTION).color(theme.muted));
    let (whole, id) = (commit.id.clone(), commit.id.clone());
    let copy = icon_button(look, &icons::COPY, texts.copy_id)
        .key("copy")
        .on_press(move |_: &mut App, tx: &mut Tx| tx.copy(whole.clone()));
    let (added, removed) = app.history.files.totals().unwrap_or_default();
    let mut about = vec![commit.author.clone()];
    about.extend(overview::span(commit.at, app.now));
    let meta = row()
        .key("meta")
        .w_full()
        .gap(10.0)
        .center_y()
        .flex_wrap()
        .child(text(about.join(" · ")).key("about").font(font::SMALL).color(theme.muted))
        .children(refs(commit, look))
        .children(
            app.history
                .files
                .totals()
                .map(|_| text(format!("+{added}")).key("added").font(font::SMALL_MEDIUM).color(theme.added)),
        )
        .children(app.history.files.totals().map(|_| {
            text(format!("−{removed}")).key("removed").font(font::SMALL_MEDIUM).color(theme.removed)
        }))
        .child(spacer())
        .child(
            button(look, texts.stand_files, false, true, move |app: &mut App| app.view_stand(id.clone()))
                .key("files"),
        )
        .child(copy);
    let head =
        col().key("head").w_full().gap(10.0).px(24.0).pt(12.0).pb(8.0).child(back).child(title).child(meta);
    let body = match (&app.history.failed, app.history.files.totals()) {
        (Some(failure), _) => {
            col().key("failed").px(24.0).child(hint(&reason::said(failure, texts), look).px(0.0))
        }
        (None, None) => row().key("waiting").px(24.0).py(24.0).child(working(look, theme.muted)),
        (None, Some(_)) => {
            let changes = crucible_diff::review(app, look, FILES, layer).grow(1.0).min_h(0.0);
            col().key("files").w_full().grow(1.0).min_h(0.0).child(changes)
        }
    };
    Some(
        col()
            .key("commit-page")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .child(head)
            .child(row().key("rule").w_full().h(1.0).fill(theme.line))
            .child(body.key("body")),
    )
}
