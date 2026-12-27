//! Where the user was in the threads that were open: going back to one leads there again.

use std::collections::HashMap;

use crucible_chat::Bookmark;
use crucible_proto::ThreadId;
use rune::Tx;

use crate::app::App;

#[derive(Default)]
pub struct Bookmarks {
    left: HashMap<ThreadId, Bookmark>,
    /// It was left a moment ago and is still drawn.
    leaving: Option<(ThreadId, Bookmark)>,
}

impl App {
    /// The open thread is about to go.
    pub(crate) fn leave_bookmark(&mut self) {
        self.bookmarks.leaving = self.open.zip(self.chat.bookmark());
    }

    /// Asks how far down the one was that has just been left. To be called before anything new is drawn.
    pub(crate) fn keep_bookmark(&mut self, tx: &mut Tx) {
        let Some((thread, mut mark)) = self.bookmarks.leaving.take() else { return };
        if !mark.away || mark.row.is_some() {
            self.bookmarks.left.insert(thread, mark);
            return;
        }
        tx.read_anchor(crucible_chat::ROWS, move |app: &mut App, row, _| {
            mark.row = row;
            app.bookmarks.left.insert(thread, mark);
        });
    }

    /// The conversation of `thread` is there and has not been drawn yet.
    pub(crate) fn return_to_bookmark(&mut self, thread: ThreadId) {
        let before = self.bookmarks.left.remove(&thread);
        self.chat.begin_at(before, self.settings.opens_at_mine);
    }
}
