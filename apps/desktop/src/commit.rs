//! Committing and pushing what the open thread did, below its changes.

use crucible_kit::{Look, button, working};
use crucible_proto::{Failure, Outgoing, ThreadId};
use crucible_theme::{font, size};
use rune::{El, TextEdit, Tx, col, row, spacer, text};
use rune_kit::TextArea;

use crate::app::App;
use crate::tabs::Tab;

const FIELD: &str = "commit-message";

/// What has not left the open thread's folder, and the message that is being written for it.
#[derive(Default)]
pub struct Leaving {
    pub found: Outgoing,
    pub message: Option<TextEdit>,
    /// A commit or a push is under way.
    pub busy: bool,
    pub nothing: TextEdit,
}

impl App {
    pub fn outgoing(&mut self, thread: ThreadId, found: Option<Outgoing>) {
        if self.open != Some(thread) {
            return;
        }
        self.review.offer(found.as_ref().map_or(&[], |it| &it.commits));
        match found {
            Some(found) => {
                let leaving = self.leaving.get_or_insert_default();
                if !found.uncommitted {
                    leaving.message = None;
                }
                leaving.found = found;
            }
            None => self.leaving = None,
        }
    }

    /// A commit or a push ended.
    pub fn left(&mut self, thread: ThreadId, result: Result<Option<Outgoing>, Failure>) {
        if self.open == Some(thread)
            && let Some(leaving) = &mut self.leaving
        {
            leaving.busy = false;
        }
        // A push may have opened its pull request or run its checks again.
        if result.is_ok() {
            self.look_at_pull();
        }
        match result {
            Ok(found) => self.outgoing(thread, found),
            Err(problem) => self.problem = Some(problem),
        }
        if self.open == Some(thread) {
            self.look_at_changes();
        }
    }

    /// Starts with the thread's title, which says what it was about.
    fn write_message(&mut self, tx: &mut Tx) {
        let title = self.thread().map(|it| it.title.clone()).unwrap_or_default();
        if let Some(leaving) = &mut self.leaving {
            leaving.message = Some(TextEdit::new(&title));
            tx.focus_when_shown(FIELD, false);
        }
    }

    fn commit(&mut self, push: bool) {
        let ready = self.can_commit();
        let (Some(thread), Some(link), Some(leaving)) = (self.open, &self.link, &mut self.leaving) else {
            return;
        };
        let Some(message) = leaving.message.as_ref().map(|it| it.text.trim()).filter(|it| !it.is_empty())
        else {
            return;
        };
        if ready {
            link.commit(thread, message.to_owned(), push);
            leaving.busy = true;
        }
    }

    /// Shows the changes with the field for the message below them.
    pub fn start_commit(&mut self, tx: &mut Tx) {
        self.info = false;
        if !self.reviewing {
            self.toggle_review();
        }
        self.turn_to(Tab::Changes);
        self.write_message(tx);
    }

    pub fn push(&mut self) {
        if let (Some(thread), Some(link), Some(leaving)) = (self.open, &self.link, &mut self.leaving)
            && !leaving.busy
        {
            link.push(thread);
            leaving.busy = true;
        }
    }

    /// Nothing half done is committed.
    pub fn can_commit(&self) -> bool {
        let rests = self.open.is_some_and(|it| self.state.active_turn(it).is_none());
        rests && self.leaving.as_ref().is_some_and(|it| !it.busy)
    }

    fn message(&mut self) -> &mut TextEdit {
        let leaving = self.leaving.get_or_insert_default();
        leaving.message.as_mut().unwrap_or(&mut leaving.nothing)
    }
}

/// Says what has not left yet and what can be done about it. `None` if everything has.
pub fn bar(app: &App, look: &Look) -> Option<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let leaving = app.leaving.as_ref()?;
    let found = &leaving.found;
    found.branch.as_ref()?;
    let unpushed = if found.remote.is_some() { found.commits.len() } else { 0 };
    if !found.uncommitted && unpushed == 0 {
        return None;
    }
    let signed = found.commits.iter().find(|it| it.credits_agent);
    let bar = col().key("commit").w_full().px(16.0).py(8.0).gap(8.0);
    let note = signed.filter(|_| unpushed > 0).map(|it| {
        text(format!("{} {}", texts.commit_signed, it.title))
            .key("signed")
            .font(font::SMALL)
            .color(theme.muted)
            .wrap()
    });
    let can_commit = app.can_commit();
    if let Some(message) = &leaving.message {
        let written = can_commit && !message.text.trim().is_empty();
        let input = TextArea::new(message)
            .plain()
            .label(texts.commit_message)
            .placeholder(texts.commit_message)
            .auto_grow(1, 8)
            .width(None)
            .on_edit(App::message)
            .on_submit(|app: &mut App, _| app.commit(false))
            .build(&theme.kit)
            .key(FIELD);
        let cancel = |app: &mut App| {
            if let Some(leaving) = &mut app.leaving {
                leaving.message = None;
            }
        };
        let push = found.remote.is_some() && signed.is_none();
        let actions = row()
            .key("actions")
            .w_full()
            .gap(8.0)
            .center_y()
            .children(leaving.busy.then(|| working(look, theme.muted)))
            .child(spacer())
            .child(button(look, texts.cancel, false, !leaving.busy, cancel).key("cancel"))
            .child(button(look, texts.commit, !push, written, |app: &mut App| app.commit(false)).key("only"))
            .children(push.then(|| {
                button(look, texts.commit_and_push, true, written, |app: &mut App| app.commit(true))
                    .key("both")
            }));
        let field = row()
            .w_full()
            .px(8.0)
            .py(4.0)
            .radius(size::CONTROL_RADIUS)
            .border(1.0, theme.line)
            .child(input.grow(1.0));
        return Some(
            bar.children(note).child(field).child(actions).on_escape(move |app: &mut App, _| cancel(app)),
        );
    }
    let uncommitted = found.uncommitted.then(|| texts.uncommitted.to_owned());
    let status = uncommitted.into_iter().chain((unpushed > 0).then(|| (texts.unpushed)(unpushed)));
    let status = status.collect::<Vec<_>>().join(" · ");
    let line = row()
        .key("status")
        .w_full()
        .gap(8.0)
        .center_y()
        .child(text(status).font(font::UI).color(theme.text).truncate().shrink())
        .children(leaving.busy.then(|| working(look, theme.muted)))
        .child(spacer())
        .children((unpushed > 0).then(|| {
            let ready = signed.is_none() && !leaving.busy;
            button(look, texts.push, !found.uncommitted, ready, App::push).key("push")
        }))
        .children(
            found
                .uncommitted
                .then(|| button(look, texts.commit, true, can_commit, App::write_message).key("write")),
        );
    Some(bar.child(line).children(note))
}
