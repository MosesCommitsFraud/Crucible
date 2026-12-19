//! Which checkpoints are no longer needed.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Result;
use crucible_core::State;
use crucible_git::Checkpoint;
use crucible_proto::{SavedStates, ThreadId, ThreadState, TurnId};
use tokio::sync::Mutex;

/// Where all checkpoints are, below that by thread.
pub const PREFIX: &str = "refs/crucible/";

/// What there is to tidy up, as of now.
pub struct Tidying {
    /// One folder for each repository that may have checkpoints.
    folders: HashSet<PathBuf>,
    threads: HashMap<ThreadId, Rest>,
    /// Turns whose checkpoints the user wants to keep.
    turns: HashSet<TurnId>,
    /// How long a checkpoint is kept, in seconds. `None` is forever.
    kept: Option<u64>,
}

/// How much of a thread has to stay.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Rest {
    /// A turn is running.
    Everything,
    /// The thread is not done, so its user may want to see how it all began.
    First,
    Nothing,
}

impl Tidying {
    pub fn new(state: &State) -> Self {
        let mut folders = HashSet::new();
        let mut threads = HashMap::new();
        let mut turns = HashSet::new();
        for thread in state.threads.values() {
            // Worktrees share their checkpoints with the project they belong to.
            let project = thread.project.and_then(|it| state.projects.get(&it));
            folders.insert(PathBuf::from(project.map_or(&thread.workdir, |it| &it.root)));
            let rest = if state.active_turn(thread.id).is_some() {
                Rest::Everything
            } else if thread.state == ThreadState::Active {
                Rest::First
            } else {
                Rest::Nothing
            };
            threads.insert(thread.id, rest);
            turns.extend(thread.kept.iter().copied());
        }
        let kept = (state.terms.forget > 0).then(|| u64::from(state.terms.forget) * 24 * 60 * 60);
        Self { folders, threads, turns, kept }
    }

    fn is_kept(&self, checkpoint: &Checkpoint) -> bool {
        let turn = checkpoint.name.strip_prefix(PREFIX).and_then(|it| it.split('/').nth(1)?.parse().ok());
        turn.is_some_and(|it: TurnId| self.turns.contains(&it))
    }

    /// `placing` is held meanwhile, so that nobody goes back to a checkpoint that is just being removed.
    pub async fn run(self, now: u64, placing: Arc<Mutex<()>>) {
        if self.kept.is_none() {
            return;
        }
        for folder in &self.folders {
            if !folder.exists() || !crucible_git::in_repository(folder) {
                continue;
            }
            let _held = placing.lock().await;
            match self.tidy(folder, now).await {
                Ok(0) => {}
                Ok(count) => log::info!("removed {count} old checkpoints"),
                Err(error) => log::warn!("old checkpoints stay: {error:#}"),
            }
        }
    }

    /// How many there are, also those of threads that are gone.
    pub async fn count(self) -> SavedStates {
        let mut states = SavedStates::default();
        for folder in &self.folders {
            if !folder.exists() || !crucible_git::in_repository(folder) {
                continue;
            }
            let oldest = match crucible_git::checkpoints(folder, PREFIX).await {
                Ok(found) => {
                    states.count += found.len();
                    states.kept += found.iter().filter(|it| self.is_kept(it)).count();
                    let Some(first) = found.first() else { continue };
                    let made = first.made * 1000;
                    states.oldest = Some(states.oldest.map_or(made, |it| it.min(made)));
                    first.made
                }
                Err(error) => {
                    log::warn!("cannot count the checkpoints: {error:#}");
                    continue;
                }
            };
            match crucible_git::checkpoints_size(folder, PREFIX, oldest).await {
                Ok(bytes) => states.bytes += bytes,
                Err(error) => log::warn!("cannot measure the checkpoints: {error:#}"),
            }
        }
        states
    }

    async fn tidy(&self, folder: &std::path::Path, now: u64) -> Result<usize> {
        let found = crucible_git::checkpoints(folder, PREFIX).await?;
        let old = self.old(&found, now);
        crucible_git::forget(folder, &old).await?;
        Ok(old.len())
    }

    /// `found` has the oldest first. What belongs to a thread that is not known here stays, since another
    /// Crucible may need it.
    fn old(&self, found: &[Checkpoint], now: u64) -> Vec<Checkpoint> {
        let mut seen = HashSet::new();
        let old = found.iter().filter(|it| {
            let thread = it.name.strip_prefix(PREFIX).and_then(|it| it.split('/').next()?.parse().ok());
            let Some((thread, rest)) = thread.and_then(|it: ThreadId| Some((it, *self.threads.get(&it)?)))
            else {
                return false;
            };
            let first = seen.insert(thread);
            let needed = match rest {
                Rest::Everything => true,
                Rest::First => first,
                Rest::Nothing => false,
            };
            !needed && !self.is_kept(it) && self.kept.is_some_and(|kept| now.saturating_sub(it.made) > kept)
        });
        old.cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEPT: u64 = 30 * 24 * 60 * 60;

    #[test]
    fn only_old_checkpoints_that_nobody_needs_go() {
        let [running, active, done, unknown] = [(); 4].map(|()| ThreadId::new());
        let threads = [(running, Rest::Everything), (active, Rest::First), (done, Rest::Nothing)];
        let pinned = TurnId::new();
        let mut tidying = Tidying {
            folders: HashSet::new(),
            threads: threads.into(),
            turns: HashSet::from([pinned]),
            kept: Some(KEPT),
        };
        let now = 10 * KEPT;
        let mut found = Vec::new();
        for (name, age) in [("one", 3 * KEPT), ("two", 2 * KEPT), ("three", KEPT / 2)] {
            for thread in [running, active, done, unknown] {
                let name = format!("{PREFIX}{thread}/{name}/start");
                found.push(Checkpoint { name, commit: String::new(), made: now - age });
            }
        }
        found.push(Checkpoint { name: format!("{PREFIX}something/else"), commit: String::new(), made: 0 });
        let name = format!("{PREFIX}{done}/{pinned}/start");
        found.push(Checkpoint { name, commit: String::new(), made: 0 });
        let old: Vec<String> = tidying.old(&found, now).into_iter().map(|it| it.name).collect();
        let name = |thread: ThreadId, name: &str| format!("{PREFIX}{thread}/{name}/start");
        assert_eq!(old, [name(done, "one"), name(active, "two"), name(done, "two")]);
        tidying.kept = None;
        assert!(tidying.old(&found, now).is_empty());
    }
}
