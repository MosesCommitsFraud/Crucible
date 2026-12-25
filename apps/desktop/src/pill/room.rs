//! The room between the conversation and the field that is kept free for the pill.

use std::cell::Cell;

use crucible_proto::ThreadId;
use rune::{El, Live, col};

use super::GROWS;

/// Its height outlives the drawings. With `animated_height` the framework forgets a new height when the window is
/// drawn once more before its next frame, as happens when the conversation changes as well. The room of a question then
/// stayed empty for good.
pub struct Room {
    high: Live<f32>,
    thread: Cell<Option<ThreadId>>,
}

impl Default for Room {
    fn default() -> Self {
        Self { high: Live::new(0.0), thread: Cell::new(None) }
    }
}

impl Room {
    /// It moves to this height, but is there at once in another thread.
    pub fn kept(&self, thread: Option<ThreadId>, high: f32) -> El {
        if self.thread.replace(thread) == thread {
            self.high.set(high);
        } else {
            self.high.snap(high);
        }
        col().key("pill-room").w_full().live_height(self.high.smooth_with(GROWS))
    }
}
