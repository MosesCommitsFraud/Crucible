//! The folder of the project is on another branch than when the open thread last worked there.

use std::cell::RefCell;
use std::collections::HashSet;

use crucible_kit::{Button, Kind, Look, Size};
use crucible_proto::{Thread, ThreadId};
use crucible_theme::{font, icons};
use rune::{El, row, text};

use crate::app::App;
use crate::banner::line;

/// The thread, what it ran on and what the folder is on now.
type Drift = (ThreadId, String, String);

/// Until the window closes.
#[derive(Default)]
pub struct Drifts {
    dismissed: HashSet<Drift>,
    /// What was said once stays, also when nothing is written any more.
    said: RefCell<Option<Drift>>,
}

impl App {
    /// The branch that `thread` ran on, if the folder of its project, where it works, is on `now` by now.
    fn left_branch<'a>(&self, thread: &'a Thread, now: &str) -> Option<&'a str> {
        let project = self.state.projects.get(&thread.project?)?;
        let here = thread.branch.is_none() && project.root == thread.workdir;
        thread.ran_on.as_deref().filter(|it| here && *it != now)
    }

    /// Whether the folder that a thread shares with others is on another branch than when it last worked there.
    pub fn has_drifted(&self, thread: &Thread) -> bool {
        let repository = thread.project.and_then(|it| self.repositories.get(&it)?.as_ref());
        let now = repository.and_then(|it| it.branch.as_deref());
        now.is_some_and(|now| self.left_branch(thread, now).is_some())
    }

    fn drift(&self) -> Option<Drift> {
        let thread = self.thread()?;
        let now = self.repository_in_front()?.branch.clone()?;
        let was = self.left_branch(thread, &now)?.to_owned();
        Some((thread.id, was, now)).filter(|it| !self.drifts.dismissed.contains(it))
    }

    /// It matters once a message is written, not to somebody who only reads.
    fn said_drift(&self) -> Option<Drift> {
        let drift = self.drift().filter(|_| !self.chat.working());
        let mut said = self.drifts.said.borrow_mut();
        if *said != drift {
            *said = drift.filter(|_| !self.draft().text.is_empty());
        }
        said.clone()
    }

    fn dismiss_drift(&mut self) {
        let drift = self.drift();
        self.drifts.dismissed.extend(drift);
    }

    fn go_back_to_branch(&mut self) {
        if let Some((_, was, _)) = self.drift() {
            self.switch_branch(was, false);
        }
    }
}

pub fn bar(app: &App, look: &Look) -> Option<El> {
    let (_, was, now) = app.said_drift()?;
    let (t, texts) = (&look.theme.t, look.texts);
    let about = texts.branch_drifted_help.replacen("{was}", &was, 1).replacen("{now}", &now, 1);
    let says = row()
        .key("said")
        .w(0.0)
        .grow(1.0)
        .gap(6.0)
        .center_y()
        .child(text(texts.branch_drifted).key("says").font(font::SMALL).color(t.muted_foreground))
        .child(text(was).key("branch").font(font::CODE).color(t.foreground).truncate().shrink().help(about));
    let back = Button::new(texts.branch_restore).kind(Kind::Ghost).size(Size::Xs);
    let close = Button::sign(&icons::X, texts.branch_drift_dismiss).kind(Kind::GhostMuted).size(Size::Xs);
    let acts = vec![
        back.build(look, App::go_back_to_branch).key("back"),
        close.build(look, App::dismiss_drift).key("dismiss"),
    ];
    Some(line((&icons::GIT_BRANCH, t.info_foreground), vec![says], acts).key("drifted"))
}
