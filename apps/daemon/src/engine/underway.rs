//! What the commits and pushes of threads are at right now, for a window that asks meanwhile.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use crucible_git::Heard;
use crucible_proto::{Reply, ThreadId, Underway};

use super::{Engine, now};

#[derive(Clone, Default)]
pub struct Ways(Arc<Mutex<HashMap<ThreadId, Underway>>>);

/// One of them, until it is dropped.
pub struct Way {
    ways: Ways,
    thread: ThreadId,
}

impl Ways {
    pub fn begin(&self, thread: ThreadId) -> Way {
        self.change(|all| _ = all.insert(thread, Underway::default()));
        Way { ways: self.clone(), thread }
    }

    fn change<T>(&self, how: impl FnOnce(&mut HashMap<ThreadId, Underway>) -> T) -> T {
        how(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

impl Way {
    pub fn writes(&self, writing: bool) {
        self.change(|it| it.writing = writing);
    }

    pub fn hear(&self, heard: Heard) {
        self.change(|it| match heard {
            Heard::Hook(name) => (it.hook, it.said) = (Some((name, now())), None),
            Heard::HookEnded => (it.hook, it.said) = (None, None),
            Heard::Said(line) => it.said = Some(line),
        });
    }

    fn change(&self, how: impl FnOnce(&mut Underway)) {
        self.ways.change(|all| all.get_mut(&self.thread).map(how));
    }
}

impl Drop for Way {
    fn drop(&mut self) {
        self.ways.change(|all| _ = all.remove(&self.thread));
    }
}

impl Engine {
    pub fn underway(&self, thread: ThreadId) -> Reply {
        Reply::Underway { underway: self.ways.change(|all| all.get(&thread).cloned()) }
    }
}
