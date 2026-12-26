//! What a button shows for a moment: that something was copied, or that it asks once more.

use std::time::Duration;

use rune::Tx;

use crate::Review;

const COPIED: f64 = 1.5;
/// An answer that takes longer is none.
const ASKS: f64 = 3.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum What {
    Copied,
    Asks,
}

pub(crate) struct Passing {
    what: What,
    pub(crate) file: usize,
    until: f64,
}

impl Review {
    fn shows(&self, what: What, file: usize) -> bool {
        self.passing.as_ref().is_some_and(|it| it.what == what && it.file == file)
    }

    pub(crate) fn has_copied(&self, file: usize) -> bool {
        self.shows(What::Copied, file)
    }

    pub(crate) fn is_armed(&self, file: usize) -> bool {
        self.shows(What::Asks, file)
    }

    fn pass(&mut self, what: What, file: usize, time: f64, tx: &mut Tx) {
        self.passing = Some(Passing { what, file, until: tx.clock() + time });
        tx.wake_after(Duration::from_secs_f64(time));
    }

    pub(crate) fn copy_path(&mut self, file: usize, tx: &mut Tx) {
        if let Some(it) = self.diff.files().get(file) {
            tx.copy(it.path().to_owned());
            self.pass(What::Copied, file, COPIED, tx);
        }
    }

    /// The first press asks, and the second one means it.
    pub(crate) fn arm(&mut self, file: usize, tx: &mut Tx) -> bool {
        let sure = self.is_armed(file);
        if sure {
            self.passing = None;
        } else {
            self.pass(What::Asks, file, ASKS, tx);
        }
        sure
    }

    /// Whether something is over now. To be asked whenever the window wakes up.
    pub fn poll(&mut self, now: f64) -> bool {
        self.passing.take_if(|it| it.until <= now + 0.01).is_some()
    }
}
