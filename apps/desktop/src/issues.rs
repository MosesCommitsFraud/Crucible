//! The issues of a project on its forge: a list on its page, one on a page of its own with what was said about it,
//! and a form for a new one. Work on one starts as a thread with a worktree of its own.

use crucible_kit::{KeepsFocus, Look, button, chips, icon_button, placeholder, working};
use crucible_proto::{
    Command, Failure, Issue, IssueAct, IssueDetail, IssueLink, IssuePlace, IssueSource, IssueTemplate,
    ProjectId,
};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, TextEdit, Tx, col, icon, row, spacer, text};
use rune_kit::{TextArea, TextInput};

use crate::app::App;
use crate::link::IssuesOf;
use crate::overview;
use crate::project::{Listed, hint};
use crate::reason::said;
use crate::settings::Pick;

/// What is known of the issues of the project in sight, and what the user writes about them.
#[derive(Default)]
pub struct Issues {
    of: Option<ProjectId>,
    /// Where they are, if not at the server of the repository, and where else they could be.
    source: Option<IssueSource>,
    places: Vec<IssuePlace>,
    /// Those that were closed, instead of those that are open.
    pub closed: bool,
    pub search: TextEdit,
    pub known: Option<Result<Vec<Issue>, Failure>>,
    asking: bool,
    pub viewing: Option<u64>,
    pub detail: Option<(u64, Result<IssueDetail, Failure>)>,
    pub comment: TextEdit,
    /// The new title, while it is being written.
    pub renaming: Option<TextEdit>,
    /// A new one, while it is being written.
    pub writing: Option<(TextEdit, TextEdit)>,
    pub busy: bool,
    pub failed: Option<Failure>,
    /// Those of the project, once asked for.
    pub templates: Vec<IssueTemplate>,
    /// A test fills in what the forge would say, since it cannot be reached from there.
    #[cfg(test)]
    held: bool,
}

impl App {
    /// Asks for the list if it is in sight. What is known of another project is gone then.
    pub fn look_at_issues(&mut self) {
        let project = self.project();
        if self.listed != Some(Listed::Issues) || self.open.is_some() {
            return;
        }
        let source = project.and_then(|it| self.state.projects.get(&it)).and_then(|it| it.issues.clone());
        if self.issues.of != project || self.issues.source != source {
            let same = self.issues.of == project;
            let places = if same { std::mem::take(&mut self.issues.places) } else { Vec::new() };
            let closed = self.issues.closed;
            self.issues = Issues {
                of: project,
                source,
                places,
                closed,
                #[cfg(test)]
                held: self.issues.held,
                ..Issues::default()
            };
            self.ask_for_places();
        }
        self.ask_for_issues();
    }

    /// Whose issues are shown now.
    fn shown_issues(&self) -> Option<IssuesOf> {
        Some(IssuesOf { project: self.issues.of?, source: self.issues.source.clone() })
    }

    /// Whether an answer still fits. It may come after the project took its issues from elsewhere.
    pub fn issues_are_of(&self, asked: &IssuesOf) -> bool {
        self.shown_issues().as_ref() == Some(asked)
    }

    pub fn ask_for_places(&self) {
        if let (Some(project), Some(link)) = (self.issues.of, &self.link)
            && self.reaches_forge()
        {
            link.issue_places(project);
        }
    }

    pub fn issue_places_known(&mut self, project: ProjectId, places: Vec<IssuePlace>) {
        self.services.places.clone_from(&places);
        if self.issues.of == Some(project) {
            self.issues.places = places;
        }
    }

    /// Then the numbers at the server of the repository mean others than those shown here.
    pub fn has_issues_elsewhere(&self, project: ProjectId) -> bool {
        self.state.projects.get(&project).is_some_and(|it| it.issues.is_some())
    }

    fn ask_for_issues(&mut self) {
        if let (Some(of), Some(link)) = (self.shown_issues(), &self.link)
            && self.reaches_forge()
        {
            self.issues.asking = true;
            link.issues(of, self.issues.closed, self.issues.search.text.clone());
        }
    }

    /// Shows the list of the project without asking the forge, which a test cannot reach.
    #[cfg(test)]
    pub fn issues_of(&mut self, project: ProjectId) {
        self.listed = Some(Listed::Issues);
        self.issues = Issues { of: Some(project), held: true, ..Issues::default() };
    }

    /// Whether the forge may be asked. Templates come from the project's folder instead.
    #[cfg(test)]
    fn reaches_forge(&self) -> bool {
        !self.issues.held && !self.inbox.held
    }

    #[cfg(not(test))]
    fn reaches_forge(&self) -> bool {
        true
    }

    fn turn_issues(&mut self, closed: bool) {
        if self.issues.closed != closed {
            (self.issues.closed, self.issues.known) = (closed, None);
            self.ask_for_issues();
        }
    }

    fn search_issues(&mut self) -> &mut TextEdit {
        &mut self.issues.search
    }

    /// Only the answer to what is asked now counts, since an older one may come later.
    pub fn issues_known(
        &mut self,
        project: ProjectId,
        closed: bool,
        search: &str,
        found: Result<Vec<Issue>, Failure>,
    ) {
        let issues = &mut self.issues;
        if issues.of == Some(project) && issues.closed == closed && issues.search.text == search {
            (issues.asking, issues.known) = (false, Some(found));
        }
    }

    pub fn view_issue(&mut self, number: u64) {
        let Some(of) = self.shown_issues() else { return };
        let issues = &mut self.issues;
        (issues.detail, issues.renaming, issues.failed) = (None, None, None);
        issues.comment = TextEdit::default();
        issues.viewing = Some(number);
        if let Some(link) = &self.link
            && self.reaches_forge()
        {
            link.issue_detail(of, number);
        }
    }

    fn leave_issue(&mut self) {
        (self.issues.viewing, self.issues.writing) = (None, None);
    }

    pub fn issue_detail_known(
        &mut self,
        project: ProjectId,
        number: u64,
        found: Result<IssueDetail, Failure>,
    ) {
        if self.issues.of == Some(project) && self.issues.viewing == Some(number) {
            self.issues.detail = Some((number, found));
        }
    }

    fn issue_comment(&mut self) -> &mut TextEdit {
        &mut self.issues.comment
    }

    fn issue_title(&mut self) -> &mut TextEdit {
        match &mut self.issues.renaming {
            Some(title) => title,
            None => match &mut self.issues.writing {
                Some((title, _)) => title,
                None => &mut self.issues.comment,
            },
        }
    }

    fn issue_body(&mut self) -> &mut TextEdit {
        match &mut self.issues.writing {
            Some((_, body)) => body,
            None => &mut self.issues.comment,
        }
    }

    fn act_on_issue(&mut self, act: IssueAct) {
        if let (Some(of), Some(number), Some(link)) = (self.shown_issues(), self.issues.viewing, &self.link)
            && self.reaches_forge()
            && !self.issues.busy
        {
            (self.issues.busy, self.issues.failed) = (true, None);
            link.act_on_issue(of, number, act);
        }
    }

    fn send_issue_comment(&mut self) {
        let body = self.issues.comment.text.trim().to_owned();
        if !body.is_empty() {
            self.act_on_issue(IssueAct::Comment { body });
        }
    }

    fn rename_issue(&mut self) {
        let title = self.issues.renaming.as_ref().map(|it| it.text.trim().to_owned()).unwrap_or_default();
        if !title.is_empty() {
            self.act_on_issue(IssueAct::Rename { title });
        }
    }

    /// After a change, what is shown is asked for again.
    pub fn issue_changed(&mut self, project: ProjectId, number: u64, done: Result<(), Failure>) {
        if self.issues.of != Some(project) {
            return;
        }
        self.issues.busy = false;
        if let Err(failure) = done {
            self.issues.failed = Some(failure);
            return;
        }
        (self.issues.renaming, self.issues.writing, self.issues.comment) = (None, None, TextEdit::default());
        self.ask_for_issues();
        self.view_issue(number);
    }

    pub fn issue_created(&mut self, project: ProjectId, found: Result<u64, Failure>) {
        if self.issues.of != Some(project) {
            return;
        }
        self.issues.busy = false;
        match found {
            Ok(number) => {
                self.issues.writing = None;
                (self.issues.closed, self.issues.known) = (false, None);
                self.ask_for_issues();
                self.view_issue(number);
            }
            Err(failure) => self.issues.failed = Some(failure),
        }
    }

    pub fn write_issue(&mut self) {
        self.issues.writing = Some((TextEdit::default(), TextEdit::default()));
        (self.issues.viewing, self.issues.failed) = (None, None);
        if let (Some(of), Some(link)) = (self.shown_issues(), &self.link) {
            link.issue_templates(of);
        }
    }

    pub fn issue_templates_known(&mut self, project: ProjectId, templates: Vec<IssueTemplate>) {
        if self.issues.of == Some(project) {
            self.issues.templates = templates;
        }
    }

    /// What was written so far gives way to the template.
    fn use_template(&mut self, at: usize) {
        let Some(template) = self.issues.templates.get(at) else { return };
        let (title, body) = (TextEdit::new(template.title.clone()), TextEdit::new(template.body.clone()));
        if let Some(writing) = &mut self.issues.writing {
            *writing = (title, body);
        }
    }

    fn create_issue(&mut self) {
        let Some((title, body)) = &self.issues.writing else { return };
        let title = title.text.trim().to_owned();
        if let (Some(of), Some(link)) = (self.shown_issues(), &self.link)
            && self.reaches_forge()
            && !title.is_empty()
            && !self.issues.busy
        {
            (self.issues.busy, self.issues.failed) = (true, None);
            link.create_issue(of, title, body.text.clone());
        }
    }

    /// Starts a thread about the issue, in a worktree of its own. It is sent only when the user sends it.
    fn work_on_issue(&mut self, tx: &mut Tx) {
        let Some(issue) = self.shown_issue().cloned() else { return };
        let body =
            self.issues.detail.as_ref().and_then(|it| it.1.as_ref().ok()).map(|it| it.body.trim().to_owned());
        // The branch is named after the first line, and so a pull request from it knows which issue it closes.
        let mut said = format!("Issue {}: {}", issue.called(), issue.title);
        if let Some(body) = body.filter(|it| !it.is_empty()) {
            said.push_str(&format!("\n\n{body}"));
        }
        self.leave_issue();
        self.listed = None;
        self.new_thread(self.issues.of);
        (self.apart, self.wished) = (true, true);
        self.rewrite(said);
        tx.focus_when_shown("write", true);
    }

    fn shown_issue(&self) -> Option<&Issue> {
        let number = self.issues.viewing?;
        let listed = self.issues.known.as_ref().and_then(|it| it.as_ref().ok());
        let listed = listed.and_then(|it| it.iter().find(|it| it.number == number));
        let detail = self.issues.detail.as_ref().filter(|it| it.0 == number);
        listed.or_else(|| detail?.1.as_ref().ok()?.issue.as_deref())
    }
}

/// Lets the user choose where the issues of the project are, once there is a choice.
fn source(app: &App, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    let issues = &app.issues;
    let (project, own) = (issues.of?, issues.source.as_ref());
    if issues.places.is_empty() && own.is_none() {
        return None;
    }
    let named = |it: &IssueSource, name: &str| format!("{} · {name}", crate::services::name(it.service));
    let mut choices = vec![(None, look.texts.issue_source_own.to_owned())];
    choices.extend(issues.places.iter().map(|it| (Some(it.source.clone()), named(&it.source, &it.name))));
    // The service may not say so any more, or not yet.
    if let Some(own) = own.filter(|own| issues.places.iter().all(|it| it.source != **own)) {
        choices.push((Some(own.clone()), named(own, &own.place)));
    }
    let (sources, names): (Vec<_>, Vec<_>) = choices.into_iter().unzip();
    let chosen = sources.iter().position(|it| it.as_ref() == own);
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let pick = Pick {
        key: "issue-source",
        name: look.texts.issue_source,
        detail: None,
        choices: &names,
        chosen,
        usual: 0,
        wide: 0.0,
        picture: None,
    };
    let choose = move |app: &mut App, at: usize, _: &mut Tx| {
        if let Some(from) = sources.get(at) {
            app.run(Command::TakeIssues { project, from: from.clone() });
        }
    };
    Some(pick.field(app, look, layer, choose))
}

pub fn list(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let issues = &app.issues;
    let shown = issues.known.as_ref().and_then(|it| it.as_ref().ok()).map(Vec::len);
    let counted = |closed: bool| shown.filter(|_| issues.closed == closed);
    let options = [(texts.pulls_open, counted(false)), (texts.issues_closed, counted(true))];
    let state = chips(look, texts.issues, &options, issues.closed as usize, |at| {
        move |app: &mut App| app.turn_issues(at == 1)
    })
    .key("state");
    // Only the server of a repository knows words such as `label:`.
    let what = if issues.source.is_some() { texts.search } else { texts.issues_search };
    let search = TextInput::new(&issues.search)
        .plain()
        .label(what)
        .placeholder(what)
        .width(None)
        .on_edit(App::search_issues)
        .on_submit(|app: &mut App, _| app.ask_for_issues())
        .build(&theme.kit)
        .key("search");
    let search = row()
        .key("search-frame")
        .grow(1.0)
        .min_w(80.0)
        .h(size::AROUND)
        .px(8.0)
        .gap(6.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .border(1.0, theme.line)
        .child(icon(&icons::SEARCH, 14.0).color(theme.muted).a11y_hidden())
        .child(search.grow(1.0).min_w(0.0));
    let controls = row()
        .key("controls")
        .w_full()
        .px(10.0)
        .py(4.0)
        .gap(8.0)
        .center_y()
        .flex_wrap()
        .child(state)
        .children(source(app, look, layer))
        .child(search)
        .children(issues.asking.then(|| working(look, theme.muted)))
        .child(
            icon_button(look, &icons::REFRESH, texts.look_again).key("again").on_press(App::ask_for_issues),
        )
        .child(button(look, texts.issue_new, false, true, App::write_issue).key("new"));
    let rows = match &issues.known {
        None => Vec::new(),
        Some(Err(failure)) => vec![hint(&said(failure, texts), look)],
        Some(Ok(all)) if all.is_empty() => vec![hint(texts.issues_none, look)],
        Some(Ok(all)) => all.iter().map(|it| entry(app, it, look)).collect(),
    };
    col().key("issues").w_full().gap(1.0).child(controls).children(rows)
}

fn sign(issue: &Issue, look: &Look) -> El {
    let theme = &look.theme;
    let (glyph, color) = match (issue.closed, issue.not_planned) {
        (false, _) => (&icons::CIRCLE_DOT, theme.added),
        (true, false) => (&icons::CHECK, theme.accent),
        (true, true) => (&icons::X, theme.muted),
    };
    icon(glyph, size::ICON).key("sign").color(color).a11y_hidden()
}

fn labels(issue: &Issue, look: &Look) -> impl Iterator<Item = El> {
    let theme = &look.theme;
    issue.labels.iter().take(3).map(|it| {
        row()
            .key(format!("label-{it}"))
            .h(20.0)
            .px(7.0)
            .center_y()
            .radius(10.0)
            .fill(theme.raised)
            .child(text(it.clone()).font(font::SMALL).color(theme.muted))
    })
}

fn entry(app: &App, issue: &Issue, look: &Look) -> El {
    let theme = &look.theme;
    let number = issue.number;
    let when = issue.updated.and_then(|at| overview::span(at, app.now));
    row()
        .key(format!("issue-{number}"))
        .w_full()
        .h(size::ROW)
        .px(10.0)
        .gap(10.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .hover_fill(theme.raised)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{} {}", issue.called(), issue.title))
        .focusable(true)
        .child(sign(issue, look))
        .children(
            issue.pinned.then(|| icon(&icons::PIN, 14.0).key("pinned").color(theme.muted).a11y_hidden()),
        )
        .child(text(issue.title.clone()).key("title").font(font::UI).color(theme.text).shrink().truncate())
        .child(text(issue.called()).key("number").font(font::SMALL).color(theme.muted))
        .children(labels(issue, look))
        .child(spacer())
        .children((issue.comments > 0).then(|| {
            text(format!("{} {}", issue.comments, look.texts.issue_comments))
                .key("comments")
                .font(font::SMALL)
                .color(theme.muted)
        }))
        .children(when.map(|it| text(it).key("when").font(font::SMALL).color(theme.muted)))
        .on_press(move |app: &mut App| app.view_issue(number))
}

/// An issue, or the form for a new one, instead of the project's page.
/// A `low` window gets a smaller title.
pub fn page(app: &App, look: &Look, low: bool) -> Option<El> {
    let issues = &app.issues;
    let shown = app.open.is_none() && app.listed == Some(Listed::Issues);
    if !shown || (issues.viewing.is_none() && issues.writing.is_none()) {
        return None;
    }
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
        .label(format!("{}: {}", texts.back, texts.issues))
        .keeps_focus()
        .child(icon(&icons::ARROW_LEFT, 14.0).color(theme.muted).a11y_hidden())
        .child(text(texts.issues).font(font::UI).color(theme.muted))
        .on_press(App::leave_issue);
    let failed = issues
        .failed
        .as_ref()
        .map(|failure| text(said(failure, texts)).key("failed").font(font::SMALL).color(theme.error).wrap());
    let body = match &issues.writing {
        Some(writing) => form(app, writing, look),
        None => shown_issue(app, look, low)?,
    };
    let body = col()
        .key("middle")
        .w_full()
        .max_w(look.chat)
        .px(24.0)
        .py(12.0)
        .gap(12.0)
        .children(failed)
        .child(body);
    Some(
        col()
            .key("issue-page")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .child(row().key("head").w_full().px(24.0).pt(12.0).pb(8.0).child(back))
            .child(row().key("rule").w_full().h(1.0).fill(theme.line))
            .child(
                col()
                    .key("scroll")
                    .w_full()
                    .grow(1.0)
                    .min_h(0.0)
                    .scroll(rune::ScrollSpec::default())
                    .child(row().key("center").w_full().justify_center().child(body)),
            ),
    )
}

fn framed(key: &str, input: El, look: &Look) -> El {
    let frame = row().key(key.to_owned()).w_full().px(8.0).py(4.0).radius(size::CONTROL_RADIUS);
    frame.border(1.0, look.theme.line).child(input.grow(1.0))
}

fn field(edit: &TextEdit, label: &str) -> TextArea {
    TextArea::new(edit).plain().label(label).placeholder(label).width(None)
}

fn shown_issue(app: &App, look: &Look, low: bool) -> Option<El> {
    let big = if low { font::TITLE } else { font::QUESTION };
    let (theme, texts) = (&look.theme, look.texts);
    let issues = &app.issues;
    let issue = app.shown_issue()?;
    let busy = issues.busy;
    let title = match &issues.renaming {
        Some(title) => {
            let input = field(title, texts.issue_title)
                .auto_grow(1, 3)
                .on_edit(App::issue_title)
                .on_submit(|app: &mut App, _| app.rename_issue())
                .build(&theme.kit)
                .key("rename");
            row()
                .key("title")
                .w_full()
                .gap(8.0)
                .center_y()
                .child(framed("rename-frame", input, look).grow(1.0))
                .child(
                    button(look, texts.cancel, false, true, |app: &mut App| app.issues.renaming = None)
                        .key("cancel"),
                )
                .child(button(look, texts.save, true, !busy, App::rename_issue).key("save"))
        }
        None => row()
            .key("title")
            .w_full()
            .gap(10.0)
            .child(text(issue.title.clone()).key("name").font(big).color(theme.text).wrap().shrink())
            .child(text(issue.called()).key("number").font(big).color(theme.muted)),
    };
    let state = match (issue.closed, issue.not_planned) {
        (false, _) => texts.pulls_open,
        (true, false) => texts.issue_done,
        (true, true) => texts.issue_not_planned,
    };
    let mut about = vec![state.to_owned()];
    about.extend((!issue.author.is_empty()).then(|| issue.author.clone()));
    about.extend(issue.updated.and_then(|at| overview::span(at, app.now)));
    let url = issue.url.clone();
    let browse = (!url.is_empty()).then(|| {
        button(look, texts.in_browser, false, true, move |_: &mut App, tx: &mut Tx| drop(tx.open_url(&url)))
            .key("browse")
    });
    let title_text = issue.title.clone();
    let rename = issues.renaming.is_none().then(|| {
        button(look, texts.rename, false, !busy, move |app: &mut App| {
            app.issues.renaming = Some(TextEdit::new(title_text.clone()));
        })
        .key("rename-button")
    });
    let meta = row()
        .key("meta")
        .w_full()
        .gap(8.0)
        .center_y()
        .flex_wrap()
        .child(sign(issue, look))
        .child(text(about.join(" · ")).key("about").font(font::SMALL).color(theme.muted))
        .children(labels(issue, look))
        .child(spacer())
        .children(browse)
        .children(rename)
        .children(
            (!issue.closed)
                .then(|| button(look, texts.issue_work, true, !busy, App::work_on_issue).key("work")),
        );
    let detail = issues.detail.as_ref().filter(|it| it.0 == issue.number).map(|it| &it.1);
    let body: Vec<El> = match detail {
        None => vec![placeholder(look, texts.issues_loading)],
        Some(Err(failure)) => vec![placeholder(look, &said(failure, texts))],
        Some(Ok(detail)) => {
            let body = (!detail.body.trim().is_empty())
                .then(|| crate::pulls::written("issue-body", &detail.body, look));
            let remarks =
                detail.remarks.iter().enumerate().map(|(at, it)| crate::pulls::remark(app, at, it, look));
            linked(app, detail, look).into_iter().chain(body).chain(remarks).collect()
        }
    };
    let comment = field(&issues.comment, texts.issue_comment)
        .auto_grow(2, 10)
        .on_edit(App::issue_comment)
        .build(&theme.kit)
        .key("comment");
    let written = !issues.comment.text.trim().is_empty();
    let close = |not_planned: bool, label: &'static str, key: &str| {
        button(look, label, false, !busy, move |app: &mut App| {
            app.act_on_issue(IssueAct::Close { not_planned, duplicate: false })
        })
        .key(key.to_owned())
    };
    let ends: Vec<El> = if issue.closed {
        vec![
            button(look, texts.issue_reopen, false, !busy, |app: &mut App| {
                app.act_on_issue(IssueAct::Reopen)
            })
            .key("reopen"),
        ]
    } else {
        vec![
            close(true, texts.issue_close_not_planned, "not-planned"),
            close(false, texts.issue_close_done, "close"),
        ]
    };
    let actions = row()
        .key("actions")
        .w_full()
        .gap(8.0)
        .center_y()
        .flex_wrap()
        .children(ends)
        .child(spacer())
        .child(button(look, texts.comment, true, written && !busy, App::send_issue_comment).key("send"));
    Some(
        col()
            .key("issue")
            .w_full()
            .gap(12.0)
            .child(title)
            .child(meta)
            .child(col().key("said").w_full().gap(16.0).children(body))
            .child(framed("comment-frame", comment, look))
            .child(actions),
    )
}

/// Its type, and the issues it is linked with. One in the same repository opens here, others on the web.
fn linked(app: &App, detail: &IssueDetail, look: &Look) -> Option<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let own = app.issues.known.as_ref().and_then(|it| it.as_ref().ok()).and_then(|it| it.first());
    let own = own.map(|it| it.url.rsplitn(3, '/').nth(2).unwrap_or_default().to_owned()).unwrap_or_default();
    let link = |key: String, it: &IssueLink| {
        let number = it.number;
        let here = own.ends_with(&format!("/{}", it.repository)) || it.repository.is_empty();
        let usual = || format!("https://github.com/{}/issues/{number}", it.repository);
        let url = if it.url.starts_with("https://") { it.url.clone() } else { usual() };
        let glyph = if it.closed { &icons::CHECK } else { &icons::CIRCLE_DOT };
        let color = if it.closed { theme.accent } else { theme.added };
        let called = if here && it.key.is_empty() { format!("#{number}") } else { it.called() };
        let named = format!("{called} {}", it.title);
        row()
            .key(key)
            .h(size::ROW)
            .px(6.0)
            .gap(6.0)
            .center_y()
            .radius(size::CONTROL_RADIUS)
            .hover_fill(theme.raised)
            .cursor(Cursor::Pointer)
            .role("button")
            .label(named.clone())
            .focusable(true)
            .child(icon(glyph, 14.0).color(color).a11y_hidden())
            .child(text(named).font(font::SMALL).color(theme.text).truncate())
            .on_press(move |app: &mut App, tx: &mut Tx| {
                if here {
                    app.view_issue(number);
                } else {
                    drop(tx.open_url(&url));
                }
            })
    };
    let group = |key: &str, name: &str, all: &[IssueLink]| {
        (!all.is_empty()).then(|| {
            let links = all.iter().map(|it| link(format!("{key}-{}", it.number), it));
            col()
                .key(key.to_owned())
                .w_full()
                .gap(2.0)
                .child(text(name.to_owned()).font(font::SMALL_MEDIUM).color(theme.muted))
                .children(links)
        })
    };
    let kind = detail.kind.as_ref().map(|it| {
        row()
            .key("kind")
            .gap(6.0)
            .center_y()
            .child(text(texts.issue_kind).font(font::SMALL_MEDIUM).color(theme.muted))
            .child(text(it.clone()).font(font::SMALL).color(theme.text))
    });
    let parent = detail.parent.as_slice();
    let groups: Vec<El> = [
        group("parent", texts.issue_parent, parent),
        group("parts", texts.issue_parts, &detail.parts),
        group("blocked-by", texts.issue_blocked_by, &detail.blocked_by),
        group("blocking", texts.issue_blocking, &detail.blocking),
    ]
    .into_iter()
    .flatten()
    .collect();
    if kind.is_none() && groups.is_empty() {
        return None;
    }
    Some(
        col()
            .key("linked")
            .w_full()
            .px(12.0)
            .py(12.0)
            .gap(10.0)
            .radius(size::CONTROL_RADIUS)
            .border(1.0, theme.line)
            .children(kind)
            .children(groups),
    )
}

fn form(app: &App, (title, body): &(TextEdit, TextEdit), look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let title = field(title, texts.issue_title)
        .auto_grow(1, 3)
        .on_edit(App::issue_title)
        .build(&theme.kit)
        .key("title");
    let body =
        field(body, texts.issue_body).auto_grow(6, 20).on_edit(App::issue_body).build(&theme.kit).key("body");
    let ready =
        app.issues.writing.as_ref().is_some_and(|it| !it.0.text.trim().is_empty()) && !app.issues.busy;
    let actions = row()
        .key("actions")
        .w_full()
        .gap(8.0)
        .child(spacer())
        .child(button(look, texts.cancel, false, true, App::leave_issue).key("cancel"))
        .child(button(look, texts.create, true, ready, App::create_issue).key("create"));
    let templates = app.issues.templates.iter().enumerate().map(|(at, it)| {
        let chip = button(look, &it.name, false, true, move |app: &mut App| app.use_template(at))
            .key(format!("template-{at}"));
        if it.about.is_empty() { chip } else { chip.help(it.about.clone()) }
    });
    let templates = (!app.issues.templates.is_empty()).then(|| {
        row()
            .key("templates")
            .w_full()
            .gap(6.0)
            .center_y()
            .flex_wrap()
            .child(text(texts.issue_templates).font(font::SMALL).color(theme.muted))
            .children(templates)
    });
    col()
        .key("form")
        .w_full()
        .gap(10.0)
        .child(text(texts.issue_new).key("heading").font(font::QUESTION).color(theme.text))
        .children(templates)
        .child(framed("title-frame", title, look))
        .child(framed("body-frame", body, look))
        .child(actions)
        .on_escape(|app: &mut App, _| app.leave_issue())
}
