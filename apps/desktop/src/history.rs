//! The commits behind what a project has checked out, on its page: a list, and the changes of the chosen one on a
//! page of its own.

use crucible_diff::Review;
use crucible_kit::{KeepsFocus, Look, button, placeholder};
use crucible_proto::{Changes, Failure, Logged, ProjectId};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, col, icon, row, text};

use crate::app::App;
use crate::limits::ago;
use crate::project::{Listed, hint};
use crate::reason;

/// What is known of one project's history.
#[derive(Default)]
pub struct History {
    of: Option<ProjectId>,
    pub commits: Vec<Logged>,
    /// Whether there are older ones than those known.
    pub more: bool,
    pub failed: Option<Failure>,
    asking: bool,
    /// Whether anything was answered yet.
    pub known: bool,
    /// The commit shown on a page of its own, and what it changed.
    pub viewing: Option<String>,
    pub files: Review,
    /// `Some(None)` if the commit is gone.
    pub files_known: Option<Option<Failure>>,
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
};

impl App {
    /// Asks for the newest commits if the list is in sight. What is known of another project is gone then.
    pub fn look_at_history(&mut self) {
        let project = self.project();
        if self.listed != Listed::History || self.open.is_some() {
            return;
        }
        if self.history.of != project {
            self.history = History { of: project, ..History::default() };
        }
        if let (Some(project), Some(link)) = (project, &self.link)
            && !self.history.asking
        {
            self.history.asking = true;
            link.history(project, 0);
        }
    }

    /// Asks for the next page.
    pub fn older_commits(&mut self) {
        if let (Some(project), Some(link)) = (self.history.of, &self.link)
            && !self.history.asking
        {
            self.history.asking = true;
            link.history(project, self.history.commits.len());
        }
    }

    pub fn history_known(
        &mut self,
        project: ProjectId,
        skip: usize,
        found: Result<(Vec<Logged>, bool), Failure>,
    ) {
        if self.history.of != Some(project) {
            return;
        }
        self.history.asking = false;
        self.history.known = true;
        match found {
            Ok((commits, more)) => {
                // A first page starts over, as something may have been committed meanwhile.
                self.history.commits.truncate(skip);
                self.history.commits.extend(commits);
                (self.history.more, self.history.failed) = (more, None);
            }
            Err(failure) => self.history.failed = Some(failure),
        }
    }

    /// Shows what a commit changed on a page of its own.
    pub fn view_commit(&mut self, commit: String) {
        let Some(project) = self.history.of else { return };
        (self.history.files, self.history.files_known) = (Review::default(), None);
        self.history.viewing = Some(commit.clone());
        if let Some(link) = &self.link {
            link.commit_changes(project, commit);
        }
    }

    pub fn leave_commit(&mut self) {
        self.history.viewing = None;
    }

    pub fn commit_changes_known(
        &mut self,
        project: ProjectId,
        commit: &str,
        found: Result<Option<Changes>, Failure>,
    ) {
        if self.history.of != Some(project) || self.history.viewing.as_deref() != Some(commit) {
            return;
        }
        match found {
            Ok(Some(changes)) => {
                self.history.files.show(Some(changes));
                self.history.files_known = Some(None);
            }
            Ok(None) => self.history.files_known = Some(Some(crucible_proto::Reason::Unknown.into())),
            Err(failure) => self.history.files_known = Some(Some(failure)),
        }
    }
}

/// The list on the project's page.
pub fn list(app: &App, look: &Look) -> El {
    let (history, texts) = (&app.history, look.texts);
    let list = col().key("history").w_full().gap(1.0);
    if let Some(failure) = &history.failed {
        return list.child(hint(&reason::said(failure, texts), look));
    }
    if !history.known {
        return list.child(hint(texts.history_loading, look));
    }
    if history.commits.is_empty() {
        return list.child(hint(texts.history_empty, look));
    }
    let older = history.more.then(|| {
        row().key("older").w_full().py(8.0).justify_center().child(button(
            look,
            texts.history_older,
            false,
            !history.asking,
            App::older_commits,
        ))
    });
    list.children(history.commits.iter().map(|it| entry(app, it, look))).children(older)
}

fn entry(app: &App, commit: &Logged, look: &Look) -> El {
    let theme = &look.theme;
    let id = commit.id.clone();
    let when = ago(u64::try_from(commit.time).unwrap_or(0) * 1000, app.now, look);
    let short: String = commit.id.chars().take(7).collect();
    let about = format!("{} · {when}", commit.author);
    row()
        .key(commit.id.clone())
        .w_full()
        .h(size::THREAD)
        .px(10.0)
        .gap(10.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .hover_fill(theme.raised)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{}, {about}", commit.title))
        .focusable(true)
        .child(icon(&icons::GIT_COMMIT, size::ICON).color(theme.muted).a11y_hidden())
        .child(
            col()
                .key("text")
                .grow(1.0)
                .shrink()
                .min_w(0.0)
                .child(text(commit.title.clone()).key("title").font(font::UI).color(theme.text).truncate())
                .child(text(about).key("about").font(font::SMALL).color(theme.muted).truncate()),
        )
        .child(text(short).key("id").font(font::CODE).color(theme.muted))
        .on_press(move |app: &mut App| app.view_commit(id.clone()))
}

/// The changes of the chosen commit, instead of the project's page.
pub fn page(app: &App, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    let viewing =
        app.history.viewing.as_ref().filter(|_| app.open.is_none() && app.listed == Listed::History)?;
    let (theme, texts) = (&look.theme, look.texts);
    let commit = app.history.commits.iter().find(|it| &it.id == viewing);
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
        .keeps_focus()
        .child(icon(&icons::ARROW_LEFT, 14.0).color(theme.muted).a11y_hidden())
        .child(text(texts.history).font(font::UI).color(theme.muted))
        .on_press(App::leave_commit);
    let title = commit.map_or_else(String::new, |it| it.title.clone());
    let short: String = viewing.chars().take(7).collect();
    let about = commit.map(|it| {
        let when = ago(u64::try_from(it.time).unwrap_or(0) * 1000, app.now, look);
        text(format!("{} · {when} · {short}", it.author)).key("about").font(font::UI).color(theme.muted)
    });
    let head = col()
        .key("head")
        .w_full()
        .gap(10.0)
        .px(24.0)
        .pt(12.0)
        .pb(8.0)
        .child(back)
        .child(text(title).key("title").font(font::QUESTION).color(theme.text).wrap())
        .children(about);
    let body = match &app.history.files_known {
        None => placeholder(look, texts.changes_loading),
        Some(Some(failure)) => placeholder(look, &reason::said(failure, texts)),
        Some(None) => crucible_diff::review(app, look, FILES, layer).grow(1.0).min_h(0.0),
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
