//! What a line of the list does and tells without opening its pull request.

use std::collections::HashMap;

use crucible_diff::Kinds;
use crucible_proto::{Failure, MergeAct, ProjectId, Pull, PullAct, PullDetail, PullState, Reason, Time};

use super::need::Sure;
use super::sweep::{Batch, Sweep};
use crate::app::App;

pub type Of = (ProjectId, u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deed {
    Close,
    Merge,
    /// Puts it into the queue, or goes on with it there.
    Queue,
    Ready,
    Reopen,
}

impl Deed {
    /// What can be done with one as it stands.
    pub fn all(state: PullState) -> &'static [Self] {
        match state {
            PullState::Open => &[Self::Close, Self::Queue, Self::Merge],
            PullState::Draft => &[Self::Close, Self::Ready],
            PullState::Closed => &[Self::Reopen],
            PullState::Merged => &[],
        }
    }
}

/// Where the number of changed lines stands that the pointer is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Line,
    Page,
}

/// The checks of one, asked for when the user wants to see them.
pub struct Peek {
    pub of: Of,
    pub detail: Option<Result<PullDetail, Failure>>,
    /// Those that are done are listed too.
    pub all: bool,
}

#[derive(Default)]
pub struct Quick {
    /// Shift is held, so every line offers what can be done with it at once.
    pub held: bool,
    doing: Vec<(Of, Deed)>,
    /// Those whose merge or place in the queue was sent, which the next answer about them does not send again.
    merging: Vec<Of>,
    pub peek: Option<Peek>,
    pub pointed: Option<(Place, Of)>,
    /// What the changed lines are for, as of when the pull request was changed last. `None` while it is asked for.
    kinds: HashMap<Of, (Time, Option<Kinds>)>,
    pub sweep: Option<Sweep>,
    pub batch: Batch,
    pub sure: Sure,
}

impl Quick {
    pub fn does(&self, of: Of) -> bool {
        self.doing.iter().any(|it| it.0 == of)
    }

    pub fn merges(&self, of: Of) -> bool {
        self.doing.contains(&(of, Deed::Merge)) && !self.merging.contains(&of)
    }

    fn queues(&self, of: Of) -> bool {
        self.doing.contains(&(of, Deed::Queue)) && !self.merging.contains(&of)
    }

    pub fn kinds(&self, of: Of) -> Option<Option<Kinds>> {
        self.kinds.get(&of).map(|it| it.1)
    }

    /// Whether it was done from a line.
    fn done(&mut self, of: Of) -> bool {
        let before = self.doing.len();
        self.doing.retain(|it| it.0 != of);
        self.merging.retain(|it| *it != of);
        self.doing.len() < before
    }
}

impl App {
    pub fn do_quickly(&mut self, of: Of, deed: Deed) {
        let quick = &mut self.pull_list.quick;
        let (false, Some(link)) = (quick.does(of), &self.link) else { return };
        let body = String::new();
        match deed {
            Deed::Close => link.act_on_page(of.0, of.1, PullAct::Close { body }),
            Deed::Reopen => link.act_on_page(of.0, of.1, PullAct::Reopen { body }),
            Deed::Ready => link.act_on_page(of.0, of.1, PullAct::Ready),
            // Only its page tells how it may be merged.
            Deed::Merge | Deed::Queue => link.pull_detail(of.0, of.1),
        }
        quick.doing.push((of, deed));
    }

    /// Hears what a page is about, for the lines that wait for it.
    pub fn quick_detail_known(&mut self, of: Of, result: &Result<PullDetail, Failure>) {
        if let Some(peek) = self.pull_list.quick.peek.as_mut().filter(|it| it.of == of) {
            peek.detail = Some(result.clone());
        }
        if self.pull_list.quick.queues(of) {
            let queued = result.as_ref().map_err(Clone::clone).and_then(|it| self.enqueue(of, it, None));
            match queued {
                Ok(()) => self.pull_list.quick.merging.push(of),
                Err(failure) => {
                    self.pull_list.quick.done(of);
                    self.problem = Some(failure);
                }
            }
        }
        if self.pull_list.quick.merges(of) {
            let merged = result.as_ref().map_err(Clone::clone).and_then(|it| self.merge_quickly(of, it));
            match merged {
                Ok(()) => self.pull_list.quick.merging.push(of),
                Err(failure) => {
                    self.pull_list.quick.done(of);
                    self.problem = Some(failure);
                }
            }
        }
    }

    fn merge_quickly(&self, of: Of, detail: &PullDetail) -> Result<(), Failure> {
        let ways = detail.merge.as_ref().map(|it| it.ways.as_slice()).unwrap_or_default();
        let usual = self.usual_merge(Some(of.0)).filter(|it| ways.contains(it));
        let head = detail.pull.as_ref().map(|it| it.head.clone());
        let head = head.or_else(|| self.pull_list.pull(of.0, of.1).map(|it| it.head.clone()));
        let (Some(how), Some(head)) = (usual.or(ways.first().copied()), head) else {
            return Err(Reason::NotOffered.into());
        };
        if let Some(link) = &self.link {
            link.merge_on_page(of.0, of.1, head, MergeAct::Merge { how, delete: false });
        }
        Ok(())
    }

    /// The queue has answered.
    pub fn queued_quickly(&mut self, of: Of) {
        self.pull_list.quick.done(of);
    }

    /// `state` is what it came to. The page hears of it by itself.
    pub fn quick_done(&mut self, of: Of, state: Option<PullState>, done: &Result<(), Failure>) {
        let here = self.pull_list.quick.done(of);
        if here {
            self.swept(of, done.is_ok());
        }
        if let (Ok(()), Some(state)) = (done, state) {
            self.live_changed(of, state);
        }
        if !here || self.pulls.viewing == Some(of) {
            return;
        }
        match (done, state) {
            (Ok(()), Some(state)) => self.pull_list.change(of.0, of.1, |it| it.state = state),
            (Ok(()), None) => {}
            (Err(failure), _) => self.problem = Some(failure.clone()),
        }
    }

    pub fn peek_at_checks(&mut self, of: Of) {
        let quick = &mut self.pull_list.quick;
        if quick.peek.take().is_some_and(|it| it.of == of) {
            return;
        }
        quick.peek = Some(Peek { of, detail: None, all: false });
        if let Some(link) = &self.link {
            link.pull_detail(of.0, of.1);
        }
    }

    /// The pointer is on how many lines a pull request changes, or no longer.
    pub fn point_at_lines(&mut self, place: Place, pull: &Pull, project: ProjectId, inside: bool) {
        let of = (project, pull.number);
        let quick = &mut self.pull_list.quick;
        if !inside {
            quick.pointed = quick.pointed.filter(|it| *it != (place, of));
            return;
        }
        quick.pointed = Some((place, of));
        self.want_kinds(of, pull.updated);
    }

    /// Asks what its changed lines are for, once for each time that it was changed.
    pub fn want_kinds(&mut self, of: Of, updated: Time) {
        let quick = &mut self.pull_list.quick;
        if quick.kinds.get(&of).is_some_and(|it| it.0 == updated) {
            return;
        }
        if let Some(link) = &self.link {
            link.pull_kinds(of.0, of.1);
        }
        quick.kinds.insert(of, (updated, None));
    }

    pub fn pull_kinds_known(&mut self, of: Of, kinds: Option<Kinds>) {
        match kinds {
            Some(_) => {
                if let Some(it) = self.pull_list.quick.kinds.get_mut(&of) {
                    it.1 = kinds;
                }
            }
            // The next time it is asked for again.
            None => {
                self.pull_list.quick.kinds.remove(&of);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo::SCENES;

    fn listed(deed: Deed) -> (App, Of) {
        let mut app = App::new();
        (SCENES.iter().find(|it| it.0 == "harbor-pulls-page").unwrap().1)(&mut app);
        let project = app.state.projects.values().find(|it| it.name == "harbor").unwrap().id;
        app.pull_list.quick.doing.push(((project, 41), deed));
        (app, (project, 41))
    }

    #[test]
    fn what_was_done_from_a_line_shows_there_at_once() {
        let (mut app, of) = listed(Deed::Close);
        let act = PullAct::Close { body: String::new() };
        app.pull_acted(of.0, of.1, &act, Ok(()));
        assert_eq!(app.pull_list.pull(of.0, of.1).unwrap().state, PullState::Closed);
        assert!(!app.pull_list.quick.does(of) && app.pulls.viewing.is_none());
    }

    #[test]
    fn one_is_merged_once_however_often_its_page_is_read() {
        let (mut app, of) = listed(Deed::Merge);
        let merge =
            crucible_proto::MergeBox { ways: vec![crucible_proto::Merging::Squash], ..Default::default() };
        let pull = app.pull_list.pull(of.0, of.1).cloned().map(Box::new);
        let detail = Ok(PullDetail { merge: Some(Box::new(merge)), pull, ..PullDetail::default() });
        app.quick_detail_known(of, &detail);
        assert!(app.pull_list.quick.does(of) && app.problem.is_none());
        assert!(!app.pull_list.quick.merges(of), "it was sent");
        app.pull_list.quick.done(of);
        assert!(!app.pull_list.quick.does(of));
    }

    #[test]
    fn one_that_nobody_may_merge_says_so() {
        let (mut app, of) = listed(Deed::Merge);
        app.quick_detail_known(of, &Ok(PullDetail::default()));
        assert!(!app.pull_list.quick.does(of) && app.problem.is_some());
        assert_eq!(app.pull_list.pull(of.0, of.1).unwrap().state, PullState::Open);
    }
}
