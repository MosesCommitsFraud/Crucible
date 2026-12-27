//! What does not come with a conversation at once: what tools gave back at length comes once its step is open, see
//! [`crucible_proto::Conversation::left_out`], and what is before the end of a long one right after it.

use crucible_proto::{Conversation, Failure, ItemId, ThreadId};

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

    /// Asks for the next part of what is shown, unless all of it is asked for anyway.
    pub fn fetch_earlier(&mut self) {
        let Some(link) = &self.link else { return };
        let chats = [(&mut self.chat, &self.loading), (&mut self.aside.chat, &self.aside.loading)];
        for (chat, loading) in chats {
            if loading.is_none()
                && let Some((thread, before)) = chat.wants_earlier()
            {
                link.earlier(thread, before);
            }
        }
    }

    pub fn earlier_came(&mut self, thread: ThreadId, before: u64, part: Result<Conversation, Failure>) {
        let texts = self.settings.texts(self.language.as_deref());
        let part = part.map_err(|why| reason::said(&why, texts));
        if self.aside.chat.awaits(thread, before) {
            let part = part.clone().map(|it| {
                let mut parts = vec![it];
                self.without_copied(thread, self.aside.chat.turns().to_vec(), &mut parts);
                parts.remove(0)
            });
            self.aside.chat.earlier_came(before, part);
        }
        if self.chat.awaits(thread, before) {
            self.chat.earlier_came(before, part);
            self.look_at_helper();
        }
        self.fetch_earlier();
    }
}
