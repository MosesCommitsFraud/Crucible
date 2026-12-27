//! Pull requests that the daemon merges one after another. They are seen above the list that they come from, and
//! go on without the window.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use crucible_proto::{
    Failure, MergeQueue, Merging, ProjectId, PullDetail, PullState, QueueAct, QueueStep, QueuedPull, Reason,
    Time,
};
use rune::Tx;
use rune_kit::MenuState;

use crate::app::App;
use crate::pull_list::quick::Of;
use crate::way::Board;

mod card;
mod track;

pub use card::cards;

/// How often a queue in sight is asked for, while something goes on in it and else.
const SOON: Time = 5_000;
const PACE: Time = 30_000;

/// The queue of a project, as it was last heard of.
#[derive(Default)]
struct Known {
    queue: MergeQueue,
    /// Counts what was done, as an answer from before that is old.
    turn: u64,
    asking: bool,
    asked: Option<Time>,
}

#[derive(Default)]
pub struct Merges {
    queues: HashMap<ProjectId, Known>,
    /// The menus of the queues and of their lines.
    menus: HashMap<(ProjectId, Option<u64>), MenuState>,
    /// The queues of which all lines are shown.
    whole: HashSet<ProjectId>,
}

/// Whether something goes on in it without the user.
fn at_work(queue: &MergeQueue) -> bool {
    let first = queue.pulls.iter().find(|it| it.step != QueueStep::Merged);
    first.is_some_and(|it| it.step != QueueStep::Stopped)
}

impl Merges {
    pub fn of(&self, project: ProjectId) -> Option<&MergeQueue> {
        self.queues.get(&project).map(|it| &it.queue)
    }

    /// The pull request in its queue, unless it is merged.
    pub fn waiting(&self, of: Of) -> Option<&QueuedPull> {
        let mut pulls = self.of(of.0)?.pulls.iter();
        pulls.find(|it| it.number == of.1 && it.step != QueueStep::Merged)
    }

    /// Whether the queue merges it without the user, as far as anybody knows.
    pub fn goes_on(&self, of: Of) -> bool {
        self.waiting(of).is_some_and(|it| it.step != QueueStep::Stopped)
    }
}

impl App {
    /// The projects whose queues are in sight.
    fn queue_places(&self) -> Vec<ProjectId> {
        let viewed = self.pulls.viewing.map(|it| it.0).filter(|_| self.board.is_none());
        let listed = (self.board == Some(Board::Pulls)).then(|| self.pull_places());
        let live = self.history_project().filter(|_| self.sees_live());
        listed.into_iter().flatten().chain(viewed).chain(live).collect()
    }

    /// Asks for the queues in sight again and again.
    pub fn keep_queues(&mut self, now: Time, tx: &mut Tx) {
        let Some(link) = &self.link else { return };
        let mut rest = None;
        for project in self.queue_places() {
            let known = self.merges.queues.entry(project).or_default();
            if known.asking {
                continue;
            }
            let pace = if at_work(&known.queue) { SOON } else { PACE };
            let left = known.asked.map_or(0, |it| (it + pace).saturating_sub(now));
            if left == 0 {
                (known.asking, known.asked) = (true, Some(now));
                link.merge_queue(project, known.turn, None);
            } else {
                rest = Some(rest.map_or(left, |it: Time| it.min(left)));
            }
        }
        if let Some(rest) = rest {
            tx.wake_after(Duration::from_millis(rest));
        }
    }

    pub fn act_on_queue(&mut self, project: ProjectId, act: QueueAct) {
        let Some(link) = &self.link else { return };
        let known = self.merges.queues.entry(project).or_default();
        known.turn += 1;
        link.merge_queue(project, known.turn, Some(act));
    }

    /// `act` is what was done, if anything was.
    pub fn queue_known(
        &mut self,
        project: ProjectId,
        turn: u64,
        act: Option<&QueueAct>,
        found: Result<MergeQueue, Failure>,
    ) {
        if let Some(QueueAct::Add { pull, .. }) = act {
            self.queued_quickly((project, pull.number));
        }
        if let Some(QueueAct::Retry { number, .. }) = act {
            self.queued_quickly((project, *number));
        }
        let now = (self.clock)();
        let known = self.merges.queues.entry(project).or_default();
        if act.is_none() {
            known.asking = false;
        }
        let queue = match found {
            Ok(queue) if known.turn == turn => queue,
            Ok(_) => return,
            Err(failure) => {
                // One from before does not know of queues. That is only said to whoever wants one.
                if act.is_some() {
                    self.problem = Some(failure);
                }
                return;
            }
        };
        known.asked = Some(now);
        let is_merged = |it: &&QueuedPull| it.step == QueueStep::Merged;
        let before: HashSet<u64> = known.queue.pulls.iter().filter(is_merged).map(|it| it.number).collect();
        let merged = queue.pulls.iter().filter(is_merged).map(|it| it.number);
        let merged: Vec<u64> = merged.filter(|it| !before.contains(it)).collect();
        known.queue = queue;
        for number in &merged {
            self.pull_list.change(project, *number, |it| it.state = PullState::Merged);
        }
        if merged.is_empty() {
            return;
        }
        if self.pulls.viewing.is_some_and(|it| it.0 == project && merged.contains(&it.1)) {
            self.refresh_pull();
        } else {
            self.look_at_pulls();
        }
    }

    /// Puts one into the queue as its page shows it now, or goes on with it if it was stopped there.
    pub fn enqueue(&mut self, of: Of, detail: &PullDetail, how: Option<Merging>) -> Result<(), Failure> {
        let ways = detail.merge.as_ref().map(|it| it.ways.as_slice()).unwrap_or_default();
        let how = how.or_else(|| self.usual_merge(Some(of.0))).filter(|it| ways.contains(it));
        let pull = detail.pull.as_deref().or_else(|| self.pull_list.pull(of.0, of.1)).cloned();
        let (Some(how), Some(pull)) = (how.or(ways.first().copied()), pull) else {
            return Err(Reason::NotOffered.into());
        };
        let act = match self.merges.waiting(of) {
            Some(_) => QueueAct::Retry { number: of.1, head: pull.head },
            None => QueueAct::Add { pull: Box::new(pull), how, commits: detail.commits.len() as u64 },
        };
        self.act_on_queue(of.0, act);
        Ok(())
    }
}
