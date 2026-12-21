//! Tasks that the agent of one thread gave to a new thread, its subagent. Kept apart from the threads, by child.

use std::collections::BTreeMap;
use std::path::PathBuf;

use crucible_client::Profile;
use crucible_proto::{Failure, FailureKind, ThreadId};

const FILE: &str = "tasks.json";
/// How deep tasks may go: a subagent may give one task more, and that one none.
pub const DEPTH: usize = 2;
/// How many subagents of one thread may be busy at once.
pub const CHILDREN: usize = 6;

#[derive(Default)]
pub struct Tasks {
    path: Option<PathBuf>,
    /// The thread that gave each task.
    parent: BTreeMap<ThreadId, ThreadId>,
}

impl Tasks {
    /// Every task, by the thread it runs in and the one that gave it.
    pub fn links(&self) -> Vec<(ThreadId, ThreadId)> {
        self.parent.iter().map(|(child, parent)| (*child, *parent)).collect()
    }

    /// What was kept. A file that cannot be read counts as no tasks.
    pub fn open(profile: &Profile) -> Self {
        let path = profile.data().join(FILE);
        let parent =
            std::fs::read(&path).ok().and_then(|it| serde_json::from_slice(&it).ok()).unwrap_or_default();
        Self { path: Some(path), parent }
    }

    pub fn parent_of(&self, child: ThreadId) -> Option<ThreadId> {
        self.parent.get(&child).copied()
    }

    pub fn children(&self, parent: ThreadId) -> Vec<ThreadId> {
        self.parent.iter().filter(|(_, it)| **it == parent).map(|(child, _)| *child).collect()
    }

    /// The thread's children, theirs, and so on.
    pub fn descendants(&self, thread: ThreadId) -> Vec<ThreadId> {
        let mut found = self.children(thread);
        let mut at = 0;
        while at < found.len() {
            let more = self.children(found[at]);
            found.extend(more.into_iter().filter(|it| *it != thread));
            at += 1;
        }
        found
    }

    /// How many tasks lie above the thread.
    fn depth(&self, mut thread: ThreadId) -> usize {
        let mut depth = 0;
        while let Some(parent) = self.parent_of(thread) {
            (thread, depth) = (parent, depth + 1);
            if depth > DEPTH {
                break;
            }
        }
        depth
    }

    /// Whether the thread may give one task more, with `busy` saying which of its children still work.
    pub fn may_start(&self, parent: ThreadId, busy: impl Fn(ThreadId) -> bool) -> Result<(), Failure> {
        if self.depth(parent) + 1 > DEPTH {
            let said = format!("tasks go at most {DEPTH} deep: do this one yourself");
            return Err(Failure::new(FailureKind::NotAllowed, said));
        }
        if self.children(parent).into_iter().filter(|it| busy(*it)).count() >= CHILDREN {
            let said =
                format!("{CHILDREN} tasks of this thread are still busy: wait for a report or cancel one");
            return Err(Failure::new(FailureKind::NotAllowed, said));
        }
        Ok(())
    }

    pub fn add(&mut self, parent: ThreadId, child: ThreadId) -> Result<(), Failure> {
        self.parent.insert(child, parent);
        let Some(path) = &self.path else { return Ok(()) };
        let internal = |error: String| Failure::new(FailureKind::Internal, error);
        let written = serde_json::to_vec_pretty(&self.parent).map_err(|error| internal(error.to_string()))?;
        std::fs::write(path, written).map_err(|error| internal(error.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tasks_go_two_deep_and_six_wide() {
        let mut tasks = Tasks::default();
        let top = ThreadId::new();
        let children: Vec<_> = (0..CHILDREN).map(|_| ThreadId::new()).collect();
        for child in &children {
            tasks.may_start(top, |_| true).unwrap();
            tasks.add(top, *child).unwrap();
        }
        assert_eq!(tasks.may_start(top, |_| true).unwrap_err().kind, FailureKind::NotAllowed);
        // Children that are done make room again.
        tasks.may_start(top, |it| it != children[0]).unwrap();
        let grandchild = ThreadId::new();
        tasks.may_start(children[0], |_| true).unwrap();
        tasks.add(children[0], grandchild).unwrap();
        assert!(tasks.may_start(grandchild, |_| true).is_err(), "no third level");
        assert_eq!(tasks.parent_of(grandchild), Some(children[0]));
        let below = tasks.descendants(top);
        assert_eq!(below.len(), CHILDREN + 1);
        assert!(below.contains(&grandchild));
    }
}
