//! Merges pull requests one after another, also while no window is open. Each waits for its checks, and what is not
//! as it should be stops the queue until the user has looked at it.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use crucible_client::Profile;
use crucible_proto::{
    CheckEnd, CheckState, Failure, FailureKind, MergeAct, MergeQueue, MergeState, ProjectId, PullDetail,
    PullState, QueueAct, QueueStep, QueueStop, QueuedPull, Reason, Time,
};
use serde::{Deserialize, Serialize};
use tokio::sync::Notify;

use crate::engine::{Engine, now};

const FILE: &str = "merging.json";

/// So often the server is asked while checks run, and while it only works out whether a merge is possible.
const PACE: Time = 30_000;
const SOON: Time = 5_000;
/// So long a server may take to begin checks, or to say that nothing blocks a merge any more.
const PATIENCE: Time = 120_000;
/// So many times in a row the server may not answer.
const MISSES: u32 = 5;
/// So many are in one queue.
const MOST: usize = 100;

/// A queue with what only the daemon needs to know.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Kept {
    #[serde(flatten)]
    queue: MergeQueue,
    /// The commits that the one at work had before the queue brought it up to date.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    had: Option<Vec<String>>,
    /// It had checks when it was last looked at, so it will have some again.
    #[serde(default)]
    checked: bool,
}

/// How a queue lies in the file.
#[derive(Serialize, Deserialize)]
struct Row {
    project: ProjectId,
    #[serde(flatten)]
    kept: Kept,
}

/// What comes next for the one at work.
#[derive(Debug, PartialEq)]
enum Next {
    /// Look again after so long.
    Wait(QueueStep, Time),
    Update,
    Merge,
    Merged,
    Stop(QueueStop),
}

/// Whether the commits are those from before with nothing but the base merged into them, or the same put onto it.
fn is_ours(had: &[String], has: &[String]) -> bool {
    let merged = |last: &String| last.starts_with("Merge ");
    match has.strip_prefix(had) {
        Some([]) => true,
        Some([last]) => merged(last),
        _ => false,
    }
}

fn titles(detail: &PullDetail) -> Vec<String> {
    detail.commits.iter().map(|it| it.title.clone()).collect()
}

/// `it` is changed only where the server shows what the queue itself did.
fn next(it: &mut QueuedPull, kept: &mut Kept, detail: &PullDetail, now: Time) -> Next {
    let Some(pull) = &detail.pull else { return Next::Wait(it.step, PACE) };
    match pull.state {
        PullState::Merged => return Next::Merged,
        PullState::Closed => return Next::Stop(QueueStop::Closed),
        PullState::Draft => return Next::Stop(QueueStop::Draft),
        PullState::Open => {}
    }
    let updated = it.step == QueueStep::Updates;
    if pull.head != it.head {
        if !kept.had.as_ref().is_some_and(|had| is_ours(had, &titles(detail))) {
            return Next::Stop(QueueStop::Changed);
        }
        it.head.clone_from(&pull.head);
        (it.step, it.since) = (QueueStep::Checks, now);
        kept.had = None;
    } else if updated && now.saturating_sub(it.since) < PATIENCE {
        return Next::Wait(QueueStep::Updates, SOON);
    }
    it.commits = detail.commits.len() as u64;
    let Some(merge) = &detail.merge else { return Next::Wait(QueueStep::Checks, PACE) };
    if pull.conflicts || merge.state == MergeState::Conflicts {
        return Next::Stop(QueueStop::Conflicts);
    }
    // The server merges it by itself already.
    if merge.queued || merge.auto.is_some() {
        return Next::Wait(QueueStep::Checks, PACE);
    }
    let lacks = merge.behind.is_some_and(|it| it > 0);
    if merge.state == MergeState::Behind || kept.queue.fresh && lacks {
        // Nothing came of it the last time.
        let again = updated && it.step == QueueStep::Updates;
        return if again || !merge.can_update { Next::Stop(QueueStop::Behind) } else { Next::Update };
    }
    let begun = if it.step == QueueStep::Checks { it.since } else { now };
    let young = now.saturating_sub(begun) < PATIENCE;
    if detail.checks.iter().any(|it| it.state == CheckState::Failed) {
        return Next::Stop(QueueStop::Checks);
    }
    // One that waits for somebody would never end.
    let runs =
        |it: &crucible_proto::Check| it.state == CheckState::Pending && it.exact != Some(CheckEnd::Waits);
    if detail.checks.iter().any(runs) || detail.checks.is_empty() && kept.checked && young {
        return Next::Wait(QueueStep::Checks, PACE);
    }
    match merge.state {
        MergeState::Clean | MergeState::Unstable => Next::Merge,
        MergeState::Blocked if !young => Next::Stop(QueueStop::Blocked),
        MergeState::Draft => Next::Stop(QueueStop::Draft),
        MergeState::Unknown if young => Next::Wait(QueueStep::Checks, SOON),
        _ => Next::Wait(QueueStep::Checks, PACE),
    }
}

impl Kept {
    /// The one that is worked on, unless the queue is stopped or done.
    fn at_work(&self) -> Option<&QueuedPull> {
        let first = self.queue.pulls.iter().find(|it| it.step != QueueStep::Merged)?;
        (first.step != QueueStep::Stopped).then_some(first)
    }

    fn change(&mut self, act: QueueAct, now: Time) -> Result<(), Failure> {
        let gone = || Failure::new(FailureKind::NotFound, "this pull request is not in the queue");
        let place = |all: &[QueuedPull], number| all.iter().position(|it| it.number == number);
        let worked = self.at_work().map(|it| it.number);
        let pulls = &mut self.queue.pulls;
        match act {
            QueueAct::Add { pull, how, commits } => {
                if pull.state != PullState::Open || pull.head.is_empty() {
                    return Err(Failure::new(
                        FailureKind::Conflict,
                        "only an open pull request can be merged",
                    ));
                }
                if pulls.iter().all(|it| it.step == QueueStep::Merged) {
                    pulls.clear();
                }
                pulls.retain(|it| it.number != pull.number || it.step != QueueStep::Merged);
                if place(pulls, pull.number).is_some() {
                    return Ok(());
                }
                if pulls.len() >= MOST {
                    return Err(Failure::new(FailureKind::Conflict, "the queue is full"));
                }
                pulls.push(QueuedPull {
                    number: pull.number,
                    title: pull.title,
                    branch: pull.branch,
                    base: pull.base,
                    head: pull.head,
                    how,
                    added: pull.added,
                    removed: pull.removed,
                    commits,
                    step: QueueStep::Waits,
                    since: now,
                    stop: None,
                    failure: None,
                });
            }
            QueueAct::Remove { number } => {
                let at = place(pulls, number).ok_or_else(gone)?;
                if pulls[at].step == QueueStep::Merges {
                    return Err(Reason::Merging.into());
                }
                pulls.remove(at);
            }
            QueueAct::Move { number, to } => {
                let at = place(pulls, number).ok_or_else(gone)?;
                if pulls.iter().any(|it| it.step == QueueStep::Merges) {
                    return Err(Reason::Merging.into());
                }
                let it = pulls.remove(at);
                // Those that are merged stay before all others.
                let first = pulls.iter().take_while(|it| it.step == QueueStep::Merged).count();
                pulls.insert(to.clamp(first, pulls.len()), it);
            }
            QueueAct::Retry { number, head } => {
                let at = place(pulls, number).ok_or_else(gone)?;
                if pulls[at].step == QueueStep::Stopped && !head.is_empty() {
                    let it = &mut pulls[at];
                    (it.head, it.step, it.since) = (head, QueueStep::Waits, now);
                    (it.stop, it.failure) = (None, None);
                }
            }
            QueueAct::Fresh { on } => self.queue.fresh = on,
            QueueAct::Clear => pulls.retain(|it| it.step != QueueStep::Merged),
        }
        // Whoever had to make way begins anew.
        let works = self.at_work().map(|it| it.number);
        if works != worked {
            (self.had, self.checked) = (None, false);
            for it in &mut self.queue.pulls {
                if Some(it.number) != works && matches!(it.step, QueueStep::Updates | QueueStep::Checks) {
                    (it.step, it.since) = (QueueStep::Waits, now);
                }
            }
        }
        Ok(())
    }
}

pub struct Queues {
    path: PathBuf,
    all: Mutex<BTreeMap<ProjectId, Kept>>,
    /// Something was changed, so there may be something to do.
    news: Notify,
}

impl Queues {
    pub fn open(profile: &Profile) -> Self {
        Self::at(profile.data().join(FILE))
    }

    fn at(path: PathBuf) -> Self {
        let rows: Vec<Row> = crate::private::load(&path).unwrap_or_default();
        let mut all: BTreeMap<_, _> = rows.into_iter().map(|it| (it.project, it.kept)).collect();
        // Whether a merge that was under way came through, the server says.
        for it in all.values_mut().flat_map(|it| &mut it.queue.pulls) {
            if it.step == QueueStep::Merges {
                it.step = QueueStep::Checks;
            }
        }
        Self { path, all: Mutex::new(all), news: Notify::new() }
    }

    fn all(&self) -> MutexGuard<'_, BTreeMap<ProjectId, Kept>> {
        self.all.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn of(&self, project: ProjectId) -> MergeQueue {
        self.all().get(&project).map(|it| it.queue.clone()).unwrap_or_default()
    }

    fn keep(&self, all: &BTreeMap<ProjectId, Kept>) -> Result<(), Failure> {
        let failed = |error: String| Failure::new(FailureKind::Internal, error);
        let rows: Vec<_> = all.iter().map(|(id, it)| Row { project: *id, kept: it.clone() }).collect();
        let written = serde_json::to_vec_pretty(&rows).map_err(|error| failed(error.to_string()))?;
        crate::private::write(&self.path, &written).map_err(|error| failed(error.to_string()))
    }

    /// Changes it and keeps it, or neither.
    pub fn change(&self, project: ProjectId, act: QueueAct, now: Time) -> Result<MergeQueue, Failure> {
        let mut all = self.all();
        let mut kept = all.get(&project).cloned().unwrap_or_default();
        kept.change(act, now)?;
        let queue = kept.queue.clone();
        let mut changed = all.clone();
        changed.insert(project, kept);
        changed.retain(|_, it| !it.queue.pulls.is_empty() || it.queue.fresh);
        self.keep(&changed)?;
        *all = changed;
        drop(all);
        self.news.notify_one();
        Ok(queue)
    }

    /// Changes the one at work, if it is still `number` with this commit.
    fn note(
        &self,
        project: ProjectId,
        was: &QueuedPull,
        how: impl FnOnce(&mut QueuedPull, &mut Kept),
    ) -> bool {
        let mut all = self.all();
        let Some(kept) = all.get_mut(&project) else { return false };
        if kept.at_work().is_none_or(|it| (it.number, &it.head) != (was.number, &was.head)) {
            return false;
        }
        let Some(at) = kept.queue.pulls.iter().position(|it| it.number == was.number) else { return false };
        let mut it = kept.queue.pulls[at].clone();
        how(&mut it, kept);
        kept.queue.pulls[at] = it;
        if let Err(failure) = self.keep(&all) {
            log::warn!("the merge queue was not kept: {failure}");
        }
        true
    }

    fn stop(
        &self,
        project: ProjectId,
        was: &QueuedPull,
        why: QueueStop,
        failure: Option<Failure>,
        now: Time,
    ) {
        self.note(project, was, |it, _| {
            (it.step, it.since) = (QueueStep::Stopped, now);
            (it.stop, it.failure) = (Some(why), failure);
        });
    }

    /// Does what is next in the queue of a project, and says after how long to look again.
    async fn step(&self, project: ProjectId, engine: &Engine, misses: &mut u32) -> Time {
        let Some(was) = self.all().get(&project).and_then(|it| it.at_work().cloned()) else { return PACE };
        let (folder, strip) = match engine.merges_in(project).await {
            Ok(it) => it,
            Err(failure) => {
                if failure.reason == Some(Reason::NoProject) {
                    let mut all = self.all();
                    all.remove(&project);
                    let _ = self.keep(&all);
                }
                return PACE;
            }
        };
        let detail = match crate::forge::detail(&folder, was.number).await {
            Ok(it) => it,
            Err(failure) => {
                *misses += 1;
                if *misses >= MISSES {
                    self.stop(project, &was, QueueStop::Refused, Some(failure), now());
                }
                return PACE;
            }
        };
        *misses = 0;
        let mut wanted = None;
        let still = self.note(project, &was, |it, kept| {
            let next = next(it, kept, &detail, now());
            kept.checked |= !detail.checks.is_empty();
            let step = match &next {
                Next::Wait(step, _) => *step,
                Next::Update => {
                    kept.had = Some(titles(&detail));
                    QueueStep::Updates
                }
                Next::Merge => QueueStep::Merges,
                Next::Merged => {
                    (kept.had, kept.checked) = (None, false);
                    QueueStep::Merged
                }
                Next::Stop(why) => {
                    it.stop = Some(*why);
                    QueueStep::Stopped
                }
            };
            if it.step != step {
                (it.step, it.since) = (step, now());
            }
            wanted = Some((next, it.clone()));
        });
        let Some((next, it)) = wanted.filter(|_| still) else { return 0 };
        let act = match next {
            Next::Wait(_, after) => return after,
            Next::Merged | Next::Stop(_) => return 0,
            Next::Update => MergeAct::Update,
            Next::Merge => MergeAct::Merge { how: it.how, delete: false },
        };
        let done = crate::forge::merge_on_page(&folder, it.number, &it.head, act, strip).await;
        match done {
            Ok(()) if act == MergeAct::Update => SOON,
            Ok(()) => {
                self.note(project, &it, |it, kept| {
                    (it.step, it.since) = (QueueStep::Merged, now());
                    (kept.had, kept.checked) = (None, false);
                });
                log::info!("#{} was merged from the queue", it.number);
                0
            }
            Err(failure) => {
                let moved = failure.reason == Some(Reason::PullMoved);
                let why = if moved { QueueStop::Changed } else { QueueStop::Refused };
                self.stop(project, &it, why, Some(failure), now());
                0
            }
        }
    }

    /// Works on all queues until the daemon ends. Those of different projects do not wait for each other.
    pub async fn go_on(self: Arc<Self>, engine: Engine) {
        let mut due: HashMap<ProjectId, (u64, Time)> = HashMap::new();
        let mut misses: HashMap<ProjectId, u32> = HashMap::new();
        let mut busy: HashSet<ProjectId> = HashSet::new();
        let mut steps = tokio::task::JoinSet::new();
        loop {
            let at_work: Vec<_> =
                self.all().iter().filter_map(|(id, it)| Some((*id, it.at_work()?.number))).collect();
            due.retain(|id, _| at_work.iter().any(|it| it.0 == *id));
            let mut rest = PACE;
            for (project, number) in at_work {
                if busy.contains(&project) {
                    continue;
                }
                // Another one than last time is looked at right away.
                let left = due.get(&project).filter(|it| it.0 == number).map_or(0, |it| it.1);
                let left = left.saturating_sub(now());
                if left > 0 {
                    rest = rest.min(left);
                    continue;
                }
                busy.insert(project);
                let (queues, engine) = (self.clone(), engine.clone());
                let mut missed = misses.remove(&project).unwrap_or_default();
                steps.spawn(async move {
                    let after = queues.step(project, &engine, &mut missed).await;
                    (project, number, after, missed)
                });
            }
            tokio::select! {
                () = tokio::time::sleep(Duration::from_millis(rest)) => {}
                () = self.news.notified() => {}
                Some(done) = steps.join_next() => {
                    if let Ok((project, number, after, missed)) = done {
                        busy.remove(&project);
                        due.insert(project, (number, now() + after));
                        misses.insert(project, missed);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use crucible_proto::{Check, MergeBox, Merging, Pull, PullCommit};

    use super::*;

    const NOW: Time = 1_000_000;

    fn pull(number: u64) -> Pull {
        Pull { number, head: "a".into(), branch: format!("b{number}"), ..open() }
    }

    fn open() -> Pull {
        serde_json::from_str(r#"{"number":1,"title":"It","url":"","state":"Open","base":"main"}"#).unwrap()
    }

    fn detail(state: MergeState, checks: &[CheckState]) -> PullDetail {
        let check = |it: &CheckState| Check { name: "c".into(), state: *it, url: None, exact: None };
        PullDetail {
            pull: Some(Box::new(pull(1))),
            checks: checks.iter().map(check).collect(),
            merge: Some(Box::new(MergeBox { state, can_update: true, ..MergeBox::default() })),
            commits: commits(&["One"]),
            ..PullDetail::default()
        }
    }

    fn commits(titles: &[&str]) -> Vec<PullCommit> {
        titles.iter().map(|it| PullCommit { title: (*it).into(), ..PullCommit::default() }).collect()
    }

    fn queue(numbers: &[u64]) -> Kept {
        let mut kept = Kept::default();
        for it in numbers {
            let add = QueueAct::Add { pull: Box::new(pull(*it)), how: Merging::Squash, commits: 0 };
            kept.change(add, NOW).unwrap();
        }
        kept
    }

    /// What comes next for the first one, at `step` since then.
    fn after(kept: &mut Kept, step: QueueStep, since: Time, detail: &PullDetail) -> (Next, QueuedPull) {
        let mut it = QueuedPull { step, since, ..kept.queue.pulls[0].clone() };
        (next(&mut it, kept, detail, NOW), it)
    }

    #[test]
    fn it_is_merged_once_nothing_stands_in_the_way() {
        use CheckState::{Failed, Passed, Pending};
        let next = |detail: &PullDetail| after(&mut queue(&[1]), QueueStep::Checks, 0, detail).0;
        assert_eq!(next(&detail(MergeState::Clean, &[Passed])), Next::Merge);
        assert_eq!(next(&detail(MergeState::Unstable, &[])), Next::Merge);
        assert_eq!(
            next(&detail(MergeState::Unstable, &[Passed, Pending])),
            Next::Wait(QueueStep::Checks, PACE)
        );
        assert_eq!(next(&detail(MergeState::Unstable, &[Failed, Pending])), Next::Stop(QueueStop::Checks));
        assert_eq!(next(&detail(MergeState::Conflicts, &[Passed])), Next::Stop(QueueStop::Conflicts));
        assert_eq!(next(&detail(MergeState::Unknown, &[Passed])), Next::Wait(QueueStep::Checks, PACE));
        assert_eq!(next(&detail(MergeState::Blocked, &[Passed])), Next::Stop(QueueStop::Blocked));
        assert_eq!(next(&detail(MergeState::Behind, &[Pending])), Next::Update);
        for (state, expected) in [
            (PullState::Merged, Next::Merged),
            (PullState::Closed, Next::Stop(QueueStop::Closed)),
            (PullState::Draft, Next::Stop(QueueStop::Draft)),
        ] {
            let mut detail = detail(MergeState::Clean, &[Passed]);
            detail.pull.as_mut().unwrap().state = state;
            assert_eq!(next(&detail), expected);
        }
    }

    #[test]
    fn a_server_gets_time_to_begin_checks() {
        let blocked = detail(MergeState::Blocked, &[]);
        let young = |detail: &PullDetail, checked: bool| {
            let mut kept = Kept { checked, ..queue(&[1]) };
            after(&mut kept, QueueStep::Checks, NOW - 1000, detail).0
        };
        assert_eq!(young(&blocked, false), Next::Wait(QueueStep::Checks, PACE));
        assert_eq!(young(&detail(MergeState::Unknown, &[]), false), Next::Wait(QueueStep::Checks, SOON));
        assert_eq!(young(&detail(MergeState::Clean, &[]), true), Next::Wait(QueueStep::Checks, PACE));
        assert_eq!(young(&detail(MergeState::Clean, &[]), false), Next::Merge);
    }

    #[test]
    fn only_the_commit_that_was_seen_is_merged() {
        let mut changed = detail(MergeState::Clean, &[]);
        changed.pull.as_mut().unwrap().head = "b".into();
        changed.commits = commits(&["One", "Merge branch 'main' into b1"]);
        // Nobody asked for that.
        assert_eq!(after(&mut queue(&[1]), QueueStep::Checks, 0, &changed).0, Next::Stop(QueueStop::Changed));
        let had = |titles: &[&str]| Kept {
            had: Some(titles.iter().map(|it| (*it).to_owned()).collect()),
            ..queue(&[1])
        };
        let (next, it) = after(&mut had(&["One"]), QueueStep::Updates, NOW - 1000, &changed);
        assert_eq!((next, it.head.as_str(), it.commits), (Next::Merge, "b", 2));
        changed.commits = commits(&["One", "Two"]);
        let (next, it) = after(&mut had(&["One"]), QueueStep::Updates, NOW - 1000, &changed);
        assert_eq!((next, it.head.as_str()), (Next::Stop(QueueStop::Changed), "a"));
        // Put onto the base, they are the same with other names.
        changed.commits = commits(&["One"]);
        assert_eq!(after(&mut had(&["One"]), QueueStep::Updates, NOW - 1000, &changed).0, Next::Merge);
    }

    #[test]
    fn a_branch_is_brought_up_to_date_once() {
        let behind = detail(MergeState::Behind, &[]);
        let next = |since| after(&mut queue(&[1]), QueueStep::Updates, since, &behind).0;
        assert_eq!(next(NOW - 1000), Next::Wait(QueueStep::Updates, SOON));
        assert_eq!(next(0), Next::Stop(QueueStop::Behind));
        // The server does not ask for it, but the user may.
        let mut lacks = detail(MergeState::Clean, &[]);
        lacks.merge.as_mut().unwrap().behind = Some(2);
        let mut kept = queue(&[1]);
        assert_eq!(after(&mut kept, QueueStep::Checks, 0, &lacks).0, Next::Merge);
        kept.queue.fresh = true;
        assert_eq!(after(&mut kept, QueueStep::Checks, 0, &lacks).0, Next::Update);
    }

    #[test]
    fn the_user_changes_the_order() {
        let mut kept = queue(&[1, 2, 3, 2]);
        let order = |kept: &Kept| kept.queue.pulls.iter().map(|it| it.number).collect::<Vec<_>>();
        assert_eq!(order(&kept), [1, 2, 3]);
        kept.queue.pulls[0].step = QueueStep::Checks;
        kept.checked = true;
        kept.change(QueueAct::Move { number: 3, to: 0 }, NOW).unwrap();
        assert_eq!(order(&kept), [3, 1, 2]);
        assert_eq!((kept.queue.pulls[1].step, kept.checked), (QueueStep::Waits, false));
        // Nothing passes one that is merged, and nothing is taken away under a merge.
        kept.queue.pulls[0].step = QueueStep::Merged;
        kept.change(QueueAct::Move { number: 2, to: 0 }, NOW).unwrap();
        assert_eq!(order(&kept), [3, 2, 1]);
        kept.queue.pulls[1].step = QueueStep::Merges;
        assert!(kept.change(QueueAct::Remove { number: 2 }, NOW).is_err());
        assert!(kept.change(QueueAct::Move { number: 1, to: 1 }, NOW).is_err());
        kept.change(QueueAct::Clear, NOW).unwrap();
        assert_eq!(order(&kept), [2, 1]);
    }

    #[test]
    fn a_stopped_one_holds_up_the_others_until_the_user_goes_on() {
        let mut kept = queue(&[1, 2]);
        kept.queue.pulls[0].step = QueueStep::Stopped;
        kept.queue.pulls[0].stop = Some(QueueStop::Changed);
        assert!(kept.at_work().is_none());
        kept.change(QueueAct::Retry { number: 1, head: "new".into() }, NOW).unwrap();
        let it = kept.at_work().unwrap();
        assert_eq!((it.number, it.head.as_str(), it.stop), (1, "new", None));
        // One that is done makes room for a new round.
        kept.queue.pulls.iter_mut().for_each(|it| it.step = QueueStep::Merged);
        assert!(kept.at_work().is_none());
        let add = QueueAct::Add { pull: Box::new(pull(4)), how: Merging::Squash, commits: 3 };
        kept.change(add, NOW).unwrap();
        assert_eq!(kept.queue.pulls.iter().map(|it| it.number).collect::<Vec<_>>(), [4]);
    }

    #[test]
    fn it_is_still_there_after_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        let queues = Queues::at(path.clone());
        let project = ProjectId::new();
        let add = QueueAct::Add { pull: Box::new(pull(1)), how: Merging::Rebase, commits: 3 };
        let queue = queues.change(project, add, NOW).unwrap();
        assert!(queues.note(project, &queue.pulls[0], |it, _| it.step = QueueStep::Merges));
        let again = Queues::at(path).of(project);
        assert_eq!((again.pulls[0].step, again.pulls[0].commits), (QueueStep::Checks, 3));
        // What is no longer at work is left alone.
        let other = QueuedPull { head: "x".into(), ..queue.pulls[0].clone() };
        assert!(!queues.note(project, &other, |_, _| panic!("it is another one")));
    }
}
