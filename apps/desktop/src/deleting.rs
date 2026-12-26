//! Threads that go for good, and with the last one in it their worktree.

use std::collections::VecDeque;

use crucible_kit::Look;
use crucible_proto::{Command, ThreadId};
use rune::El;

use crate::app::App;
use crate::confirm::Confirm;
use crate::worktree::Tree;

/// What the user is asked before.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Deleting {
    Threads(Vec<ThreadId>),
    /// They are the last ones in their worktrees. The first is asked about.
    Trees(VecDeque<ThreadId>),
}

/// How far a thread is on its way out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Doom {
    /// Its agent stops first, and whether the worktree goes, too.
    Stops { tree: bool },
    /// Its worktree goes first, as only the thread says where that is.
    LosesTree,
}

impl App {
    pub fn ask_to_delete(&mut self, threads: Vec<ThreadId>) {
        self.deleting = (!threads.is_empty()).then_some(Deleting::Threads(threads));
        if !self.settings.sure.delete {
            self.delete_asked();
        }
    }

    fn delete_asked(&mut self) {
        let Some(Deleting::Threads(threads)) = self.deleting.take() else { return };
        self.list.marks.clear();
        self.move_on(&threads);
        let (last, others): (Vec<_>, Vec<_>) = threads
            .iter()
            .copied()
            .partition(|it| !self.clears_deleted(*it) && self.is_last_in_worktree(*it, &threads));
        for thread in others {
            self.delete(thread, false);
        }
        self.deleting = (!last.is_empty()).then(|| Deleting::Trees(last.into()));
    }

    /// Whether the daemon removes the worktree of a thread on its own, so that nobody has to be asked.
    fn clears_deleted(&self, thread: ThreadId) -> bool {
        let project = self.state.threads.get(&thread).and_then(|it| it.project);
        let here = self.home_of(crate::others::Thing::Thread(thread)).is_none();
        here && self.state.trees.of(project).2.deleted
    }

    /// Whether the thread has a worktree in which nobody works but it and those that go with it.
    fn is_last_in_worktree(&self, thread: ThreadId, going: &[ThreadId]) -> bool {
        let Some(it) = self.state.threads.get(&thread).filter(|it| it.branch.is_some()) else { return false };
        // Among those that go together, the first stands for all of them.
        let before = |other| going.iter().take_while(|it| **it != thread).any(|it| *it == other);
        let home = self.home_of(crate::others::Thing::Thread(thread));
        let shares = |other: &&crucible_proto::Thread| {
            other.id != thread
                && other.workdir == it.workdir
                && self.home_of(crate::others::Thing::Thread(other.id)) == home
                && (!going.contains(&other.id) || before(other.id))
        };
        !self.state.threads.values().any(|it| shares(&it))
    }

    fn answer_for_tree(&mut self, tree: bool) {
        let Some(Deleting::Trees(asked)) = &mut self.deleting else { return };
        let thread = asked.pop_front();
        if asked.is_empty() {
            self.deleting = None;
        }
        if let Some(thread) = thread {
            self.delete(thread, tree);
        }
    }

    fn delete(&mut self, thread: ThreadId, tree: bool) {
        if self.state.active_turn(thread).is_some() {
            self.doomed.insert(thread, Doom::Stops { tree });
            self.run(Command::Stop { thread });
        } else if tree {
            self.doomed.insert(thread, Doom::LosesTree);
            self.remove_tree(Tree::Of(thread), false);
        } else {
            self.doomed.remove(&thread);
            self.run(Command::DeleteThread { thread });
        }
    }

    /// Its agent does not work any more.
    pub fn came_to_rest(&mut self, thread: ThreadId) {
        if let Some(Doom::Stops { tree }) = self.doomed.get(&thread).copied() {
            self.delete(thread, tree);
        }
    }

    /// The worktree is gone, or stays after all. A thread that was only waiting for that goes now.
    pub fn done_with_tree(&mut self, tree: &Tree) {
        if let Tree::Of(thread) = tree
            && self.doomed.get(thread) == Some(&Doom::LosesTree)
        {
            self.delete(*thread, false);
        }
    }

    /// Nothing here goes on about a thread that is gone. It may have been deleted in another window.
    pub fn thread_is_gone(&mut self, thread: ThreadId) {
        self.move_on(&[thread]);
        self.doomed.remove(&thread);
        // Those behind it still wait to be asked about.
        self.deleting.take_if(|it| match it {
            Deleting::Threads(all) => {
                all.retain(|it| *it != thread);
                all.is_empty()
            }
            Deleting::Trees(all) => {
                all.retain(|it| *it != thread);
                all.is_empty()
            }
        });
        self.forget_draft(thread);
        let list = &mut self.list;
        list.pins.retain(|it| *it != thread);
        list.steps.remove(&thread);
        list.pulls.remove(&thread);
        list.marks.forget(thread);
        list.pointed.take_if(|it| *it == thread);
        list.menu.take_if(|it| it.0 == thread);
        list.renaming.take_if(|it| it.0 == thread);
        list.notice.take_if(|it| it.is_about(thread));
    }
}

pub fn dialog(app: &App, look: &Look, layer: &mut Vec<El>) {
    let texts = look.texts;
    let named = |thread: &ThreadId| app.state.threads.get(thread);
    match &app.deleting {
        None => {}
        Some(Deleting::Threads(threads)) => {
            let one = threads.first().filter(|_| threads.len() == 1).and_then(named);
            let title = match one {
                Some(it) if it.title.is_empty() => texts.delete_named.replace("{}", texts.new_thread),
                Some(it) => texts.delete_named.replace("{}", &it.title),
                None => (texts.delete_threads)(threads.len()),
            };
            Confirm {
                key: "delete",
                title: &title,
                why: if threads.len() == 1 { texts.delete_why } else { texts.delete_all_why },
                lines: Vec::new(),
                cancel: (texts.cancel, |app: &mut App| app.deleting = None),
                act: Some((texts.delete, App::delete_asked)),
                harmless: false,
            }
            .show(look, layer);
        }
        Some(Deleting::Trees(threads)) => {
            let Some(thread) = threads.front().and_then(named) else { return };
            let folder = thread.workdir.rsplit(['/', '\\']).find(|it| !it.is_empty());
            Confirm {
                key: "delete-tree",
                title: texts.delete_tree,
                why: &format!("{}\n\n{}", folder.unwrap_or(&thread.workdir), texts.delete_tree_too),
                lines: Vec::new(),
                cancel: (texts.cancel, |app: &mut App| app.answer_for_tree(false)),
                act: Some((texts.delete, |app: &mut App| app.answer_for_tree(true))),
                harmless: false,
            }
            .show(look, layer);
        }
    }
}
