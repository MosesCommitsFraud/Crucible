//! The releases of a project on its forge: a list on its page, one on a page of its own, and a form to make or
//! change one.

use crucible_kit::{KeepsFocus, Look, button, placeholder};
use crucible_proto::{Failure, ProjectId, Release, ReleaseDetail, ReleaseDraft};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, TextEdit, Tx, col, icon, row, spacer, text};
use rune_kit::{Switch, TextArea};

use crate::app::App;
use crate::overview;
use crate::project::{Listed, hint};
use crate::reason::said;

/// What is known of the releases of the project in sight.
#[derive(Default)]
pub struct Releases {
    of: Option<ProjectId>,
    pub known: Option<Result<Vec<Release>, Failure>>,
    asking: bool,
    /// The one on a page of its own.
    pub viewing: Option<String>,
    pub detail: Option<(String, Result<ReleaseDetail, Failure>)>,
    /// Asked once whether it should really go.
    pub deleting: bool,
    /// When that was asked.
    asked: crucible_proto::Time,
    pub form: Form,
    /// What the forge said to the last change, while it is in sight.
    pub failed: Option<Failure>,
    pub busy: bool,
    /// A test fills in what the forge would say, since it cannot be reached from there.
    #[cfg(test)]
    held: bool,
}

/// A release being written. Its fields are there even while it is closed, since a field needs one.
#[derive(Default)]
pub struct Form {
    pub open: bool,
    /// The tag of the release that is changed, `None` for a new one.
    pub was: Option<String>,
    pub tag: TextEdit,
    pub name: TextEdit,
    pub body: TextEdit,
    pub target: TextEdit,
    pub draft: bool,
    pub prerelease: bool,
    /// The forge writes notes for it.
    pub generating: bool,
}

impl Form {
    fn release(&self) -> ReleaseDraft {
        ReleaseDraft {
            tag: self.tag.text.trim().to_owned(),
            name: self.name.text.trim().to_owned(),
            body: self.body.text.clone(),
            draft: self.draft,
            prerelease: self.prerelease,
            target: self.target.text.trim().to_owned(),
        }
    }
}

impl App {
    /// Asks for the list if it is in sight. What is known of another project is gone then.
    pub fn look_at_releases(&mut self) {
        let project = self.project();
        if self.listed != Some(Listed::Releases) || self.open.is_some() {
            return;
        }
        if self.releases.of != project {
            self.releases = Releases { of: project, ..Releases::default() };
        }
        if let (Some(project), Some(link)) = (project, &self.link)
            && !self.releases.asking
            && self.releases_reach_forge()
        {
            self.releases.asking = true;
            link.releases(project);
        }
    }

    /// Shows the list of the project without asking the forge, which a test cannot reach.
    #[cfg(test)]
    pub fn releases_of(&mut self, project: ProjectId) {
        self.listed = Some(Listed::Releases);
        self.releases = Releases { of: Some(project), held: true, ..Releases::default() };
    }

    /// Whether the forge may be asked.
    #[cfg(test)]
    fn releases_reach_forge(&self) -> bool {
        !self.releases.held
    }

    #[cfg(not(test))]
    fn releases_reach_forge(&self) -> bool {
        true
    }

    pub fn releases_known(&mut self, project: ProjectId, found: Result<Vec<Release>, Failure>) {
        if self.releases.of == Some(project) {
            (self.releases.asking, self.releases.known) = (false, Some(found));
        }
    }

    pub fn view_release(&mut self, tag: String) {
        let Some(project) = self.releases.of else { return };
        (self.releases.detail, self.releases.deleting, self.releases.failed) = (None, false, None);
        if let Some(link) = &self.link
            && self.releases_reach_forge()
        {
            link.release_detail(project, tag.clone());
        }
        self.releases.viewing = Some(tag);
    }

    fn leave_release(&mut self) {
        (self.releases.viewing, self.releases.form.open) = (None, false);
    }

    pub fn release_detail_known(
        &mut self,
        project: ProjectId,
        tag: String,
        found: Result<ReleaseDetail, Failure>,
    ) {
        if self.releases.of == Some(project) && self.releases.viewing.as_ref() == Some(&tag) {
            self.releases.detail = Some((tag, found));
        }
    }

    /// Opens the form, empty or with what the release that is in sight says.
    pub fn write_release(&mut self) {
        let release = self.releases.viewing.as_ref().and_then(|tag| {
            let known = self.releases.known.as_ref()?.as_ref().ok()?;
            known.iter().find(|it| &it.tag == tag)
        });
        let body = self.releases.detail.as_ref().and_then(|it| it.1.as_ref().ok()).map(|it| it.body.clone());
        self.releases.form = match release {
            Some(release) => Form {
                open: true,
                was: Some(release.tag.clone()),
                tag: TextEdit::new(release.tag.clone()),
                name: TextEdit::new(release.name.clone()),
                body: TextEdit::new(body.unwrap_or_default()),
                target: TextEdit::default(),
                draft: release.draft,
                prerelease: release.prerelease,
                generating: false,
            },
            None => Form { open: true, ..Form::default() },
        };
        self.releases.failed = None;
    }

    fn close_release_form(&mut self) {
        self.releases.form.open = false;
    }

    fn release_tag(&mut self) -> &mut TextEdit {
        &mut self.releases.form.tag
    }

    fn release_name(&mut self) -> &mut TextEdit {
        &mut self.releases.form.name
    }

    fn release_body(&mut self) -> &mut TextEdit {
        &mut self.releases.form.body
    }

    fn release_target(&mut self) -> &mut TextEdit {
        &mut self.releases.form.target
    }

    /// Asks the forge to write the notes from the pull requests since the release before.
    fn generate_release_notes(&mut self) {
        let form = &self.releases.form;
        let (tag, target) = (form.tag.text.trim().to_owned(), form.target.text.trim().to_owned());
        if let (Some(project), Some(link)) = (self.releases.of, &self.link)
            && !tag.is_empty()
            && self.releases_reach_forge()
        {
            (self.releases.busy, self.releases.form.generating) = (true, true);
            link.release_notes(project, tag, target);
        }
    }

    pub fn release_notes_known(&mut self, project: ProjectId, found: Result<(String, String), Failure>) {
        if self.releases.of != Some(project) {
            return;
        }
        self.releases.busy = false;
        // The form may be closed by now, or be for another release.
        if !std::mem::take(&mut self.releases.form.generating) || !self.releases.form.open {
            return;
        }
        match found {
            Ok((name, body)) => {
                let form = &mut self.releases.form;
                if form.name.text.trim().is_empty() {
                    form.name = TextEdit::new(name);
                }
                // What was written is kept, and what the forge says comes after it.
                let written = form.body.text.trim_end();
                let body = if written.is_empty() { body } else { format!("{written}\n\n{body}") };
                form.body = TextEdit::new(body);
                self.releases.failed = None;
            }
            Err(failure) => self.releases.failed = Some(failure),
        }
    }

    fn save_release(&mut self) {
        let release = self.releases.form.release();
        if release.tag.is_empty() || self.releases.busy {
            return;
        }
        if let (Some(project), Some(link)) = (self.releases.of, &self.link)
            && self.releases_reach_forge()
        {
            self.releases.busy = true;
            link.save_release(project, self.releases.form.was.clone(), release);
        }
    }

    fn delete_release(&mut self) {
        let now = (self.clock)();
        if !self.releases.deleting {
            (self.releases.deleting, self.releases.asked) = (true, now);
            return;
        }
        if self.releases.busy || now.saturating_sub(self.releases.asked) < crate::pulls::TWICE {
            return;
        }
        if let (Some(project), Some(tag), Some(link)) = (self.releases.of, &self.releases.viewing, &self.link)
            && self.releases_reach_forge()
        {
            self.releases.busy = true;
            link.delete_release(project, tag.clone());
        }
    }

    /// After a change the list is asked for again, and what was changed is shown.
    pub fn release_changed(&mut self, project: ProjectId, saved: Option<String>, done: Result<(), Failure>) {
        if self.releases.of != Some(project) {
            return;
        }
        self.releases.busy = false;
        if let Err(failure) = done {
            self.releases.failed = Some(failure);
            return;
        }
        (self.releases.form.open, self.releases.deleting, self.releases.failed) = (false, false, None);
        self.releases.viewing = None;
        self.releases.asking = false;
        self.look_at_releases();
        if let Some(tag) = saved {
            self.view_release(tag);
        }
    }
}

/// The list on the project's page.
pub fn list(app: &App, look: &Look) -> El {
    let texts = look.texts;
    let new = row().key("new-release").w_full().pb(4.0).child(spacer()).child(button(
        look,
        texts.release_new,
        false,
        true,
        App::write_release,
    ));
    let list = col().key("releases").w_full().gap(1.0).child(new);
    match &app.releases.known {
        None => list.child(hint(texts.releases_loading, look)),
        Some(Err(failure)) => list.child(hint(&said(failure, texts), look)),
        Some(Ok(all)) if all.is_empty() => list.child(hint(texts.releases_none, look)),
        Some(Ok(all)) => list.children(all.iter().map(|it| entry(app, it, look))),
    }
}

/// Words beside a release for what sets it apart.
fn badges(release: &Release, look: &Look) -> impl Iterator<Item = El> {
    let (theme, texts) = (&look.theme, look.texts);
    let marks = [
        (release.draft, "draft", texts.release_is_draft, theme.muted),
        (release.prerelease, "pre", texts.release_is_pre, theme.attention),
        (release.latest, "latest", texts.release_is_latest, theme.added),
    ];
    marks.into_iter().filter(|it| it.0).map(|(_, key, words, color)| {
        row()
            .key(key)
            .h(22.0)
            .px(8.0)
            .center_y()
            .radius(11.0)
            .fill(theme.raised)
            .child(text(words).font(font::SMALL_MEDIUM).color(color))
    })
}

fn entry(app: &App, release: &Release, look: &Look) -> El {
    let theme = &look.theme;
    let tag = release.tag.clone();
    let name = if release.name.is_empty() { &release.tag } else { &release.name };
    let when = release.at.map(|at| overview::ago(at, app.now, look.texts));
    row()
        .key(release.tag.clone())
        .w_full()
        .h(size::ROW)
        .px(10.0)
        .gap(10.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .hover_fill(theme.calm.rest)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(name.clone())
        .focusable(true)
        .child(icon(&icons::TAG, size::ICON).color(theme.muted).a11y_hidden())
        .child(text(name.clone()).key("name").font(font::UI).color(theme.text).shrink().truncate())
        .children(
            (name != &release.tag).then(|| {
                text(release.tag.clone()).key("tag").font(font::SMALL).color(theme.muted).truncate()
            }),
        )
        .children(badges(release, look))
        .child(spacer())
        .children(when.map(|it| text(it).key("when").font(font::SMALL).color(theme.muted)))
        .on_press(move |app: &mut App| app.view_release(tag.clone()))
}

/// A release, or the form, instead of the project's page.
pub fn page(app: &App, look: &Look) -> Option<El> {
    let releases = &app.releases;
    let shown = app.open.is_none() && app.listed == Some(Listed::Releases);
    if !shown || (releases.viewing.is_none() && !releases.form.open) {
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
        .hover_fill(theme.calm.rest)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{}: {}", texts.back, texts.releases))
        .keeps_focus()
        .child(icon(&icons::ARROW_LEFT, 14.0).color(theme.muted).a11y_hidden())
        .child(text(texts.releases).font(font::UI).color(theme.muted))
        .on_press(App::leave_release);
    let failed = releases
        .failed
        .as_ref()
        .map(|failure| text(said(failure, texts)).key("failed").font(font::SMALL).color(theme.error).wrap());
    let body = if releases.form.open { form(app, look) } else { shown_release(app, look)? };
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
            .key("release-page")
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

fn shown_release(app: &App, look: &Look) -> Option<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let releases = &app.releases;
    let tag = releases.viewing.as_ref()?;
    let release = releases.known.as_ref()?.as_ref().ok()?.iter().find(|it| &it.tag == tag)?;
    let name = if release.name.is_empty() { &release.tag } else { &release.name };
    let title = row()
        .key("title")
        .w_full()
        .gap(10.0)
        .center_y()
        .flex_wrap()
        .child(text(name.clone()).key("name").font(font::QUESTION).color(theme.text).shrink())
        .children(badges(release, look));
    let detail = releases.detail.as_ref().filter(|it| &it.0 == tag).map(|it| &it.1);
    let known = detail.is_some_and(Result::is_ok);
    let mut about = vec![release.tag.clone()];
    about.extend(
        detail.and_then(|it| it.as_ref().ok()).map(|it| it.author.clone()).filter(|it| !it.is_empty()),
    );
    about.extend(release.at.map(|at| overview::ago(at, app.now, look.texts)));
    let url = detail.and_then(|it| it.as_ref().ok()).map(|it| it.url.clone()).filter(|it| !it.is_empty());
    let browse = url.map(|url| {
        button(look, texts.in_browser, false, true, move |_: &mut App, tx: &mut Tx| drop(tx.open_url(&url)))
            .key("browse")
    });
    let delete = if releases.deleting { texts.release_delete_sure } else { texts.delete };
    let actions = row()
        .key("actions")
        .w_full()
        .gap(8.0)
        .center_y()
        .flex_wrap()
        .child(text(about.join(" · ")).key("about").font(font::SMALL).color(theme.muted))
        .child(spacer())
        .children(browse)
        // Without its notes the form would save it with none.
        .child(button(look, texts.edit, false, !releases.busy && known, App::write_release).key("edit"))
        .child(button(look, delete, releases.deleting, !releases.busy, App::delete_release).key("delete"));
    let body = match detail {
        None => placeholder(look, texts.releases_loading),
        Some(Err(failure)) => placeholder(look, &said(failure, texts)),
        Some(Ok(detail)) if detail.body.trim().is_empty() => placeholder(look, texts.release_no_notes),
        Some(Ok(detail)) => look.markdown(&detail.body).key("notes").build(&theme.kit),
    };
    Some(col().key("release").w_full().gap(12.0).child(title).child(actions).child(body))
}

fn form(app: &App, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let form = &app.releases.form;
    let framed = |key: &str, label: &str, input: El| {
        let well = crucible_kit::well(look).key(key.to_owned()).w_full().px(8.0).child(input.grow(1.0));
        let label = text(label.to_owned()).font(font::SMALL_MEDIUM).color(theme.muted).a11y_hidden();
        col().w_full().gap(4.0).child(label).child(well)
    };
    let field = |edit: &TextEdit, label: &str, example: &str| {
        TextArea::new(edit).plain().label(label).placeholder(example).width(None)
    };
    let tag = field(&form.tag, texts.release_tag, "v1.2.0")
        .auto_grow(1, 1)
        .on_edit(App::release_tag)
        .build(&theme.kit);
    let name = field(&form.name, texts.release_name, "")
        .auto_grow(1, 2)
        .on_edit(App::release_name)
        .build(&theme.kit);
    let target = field(&form.target, texts.release_target, texts.release_target_usual)
        .auto_grow(1, 1)
        .on_edit(App::release_target)
        .build(&theme.kit);
    let body = field(&form.body, texts.release_notes, "Markdown")
        .auto_grow(6, 20)
        .on_edit(App::release_body)
        .build(&theme.kit);
    let switch = |key: &str, on: bool, label: &str, flip: fn(&mut Form)| {
        Switch::new(on)
            .key(key.to_owned())
            .label(label)
            .on_toggle(move |app: &mut App| flip(&mut app.releases.form))
            .build(&theme.kit)
            .min_h(size::TARGET)
            .center_y()
    };
    let switches = row()
        .key("switches")
        .w_full()
        .gap(16.0)
        .flex_wrap()
        .child(switch("draft", form.draft, texts.as_draft, |it| it.draft = !it.draft))
        .child(switch("prerelease", form.prerelease, texts.release_is_pre, |it| {
            it.prerelease = !it.prerelease
        }));
    let busy = app.releases.busy;
    let tagged = !form.tag.text.trim().is_empty();
    let generate = button(look, texts.release_generate, false, tagged && !busy, App::generate_release_notes)
        .key("generate");
    let (heading, done) = if form.was.is_some() {
        (texts.release_edit, texts.save)
    } else {
        (texts.release_new, texts.release_create)
    };
    let actions = row()
        .key("actions")
        .w_full()
        .gap(8.0)
        .center_y()
        .child(generate)
        .child(spacer())
        .child(button(look, texts.cancel, false, true, App::close_release_form).key("cancel"))
        .child(button(look, done, true, tagged && !busy, App::save_release).key("save"));
    col()
        .key("form")
        .w_full()
        .gap(10.0)
        .child(text(heading).key("heading").font(font::QUESTION).color(theme.text))
        .child(framed("tag-frame", texts.release_tag, tag.key("tag")))
        // A tag that is already there keeps where it was made.
        .children(
            form.was.is_none().then(|| framed("target-frame", texts.release_target, target.key("target"))),
        )
        .child(framed("name-frame", texts.release_name, name.key("name")))
        .child(framed("notes-frame", texts.release_notes, body.key("notes")))
        .child(switches)
        .child(actions)
        .on_escape(|app: &mut App, _| app.close_release_form())
}
