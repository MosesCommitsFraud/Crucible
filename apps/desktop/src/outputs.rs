//! What tools gave back at length comes once its step is open, see [`crucible_proto::Conversation::left_out`].

use crucible_proto::{Failure, ItemId, ThreadId};

use crate::app::App;
use crate::reason;

impl App {
    pub fn fetch_outputs(&mut self) {
        let Some(link) = &self.link else { return };
        for chat in [&mut self.chat, &mut self.aside.chat, &mut self.helper.chat] {
            for (thread, item) in chat.wants() {
                link.output(thread, item);
            }
        }
    }

    pub fn output_came(&mut self, thread: ThreadId, item: ItemId, output: &Result<String, Failure>) {
        let texts = self.settings.texts(self.language.as_deref());
        for chat in [&mut self.chat, &mut self.aside.chat, &mut self.helper.chat] {
            let output = output.as_deref().map_err(|why| reason::said(why, texts));
            chat.fetched(thread, item, output);
        }
    }
}
