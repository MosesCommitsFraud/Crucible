//! What tools gave back at length does not come with the conversation, only its end. The rest is fetched for a step that
//! is open.

use crucible_kit::{Button, Kind, Size};
use crucible_proto::{Conversation, ItemId, ItemKind, ThreadId};
use crucible_theme::font;
use rune::{El, row, text};

use crate::Chat;
use crate::view::Rows;

/// How far the rest is that was asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Rest {
    Coming,
    /// Why it does not come.
    Failed(String),
}

impl Chat {
    /// Of which open steps the rest has to be asked for now. Each is named once, until [`Self::ask_again`].
    pub fn wants(&mut self) -> Vec<(ThreadId, ItemId)> {
        let Some((thread, conversation)) = &self.conversation else { return Vec::new() };
        if conversation.left_out.is_empty() {
            return Vec::new();
        }
        let open = self.toggled.iter().filter(|it| *it.1).filter_map(|it| it.0.strip_prefix("step-"));
        let wanted = open.filter_map(|it| it.parse::<ItemId>().ok()).filter(|it| {
            // A change is shown instead of what the tool said about it.
            conversation.left_out.contains_key(it)
                && !self.rests.contains_key(it)
                && self.tool(*it).is_some_and(|it| it.diff.is_none())
        });
        let wanted: Vec<_> = wanted.map(|it| (*thread, it)).collect();
        self.rests.extend(wanted.iter().map(|it| (it.1, Rest::Coming)));
        wanted
    }

    /// All that a tool gave back is there, or not and why. It may have come another way since it was asked for.
    pub fn fetched(&mut self, thread: ThreadId, item: ItemId, output: Result<&str, String>) {
        let Some((_, conversation)) = self.conversation.as_mut().filter(|it| it.0 == thread) else { return };
        if !conversation.left_out.contains_key(&item) {
            return;
        }
        match output {
            Ok(output) => {
                let place = self.places.get(&item).and_then(|it| conversation.items.get_mut(*it));
                if let Some(ItemKind::Tool(tool)) = place.map(|it| &mut it.kind) {
                    output.clone_into(&mut tool.output);
                    conversation.left_out.remove(&item);
                }
                self.rests.remove(&item);
            }
            Err(why) => _ = self.rests.insert(item, Rest::Failed(why)),
        }
    }

    /// What could not be fetched is asked for once more.
    pub fn ask_again(&mut self) {
        self.rests.retain(|_, it| *it == Rest::Coming);
    }

    /// Takes over what was fetched before from the conversation that `next` replaces.
    pub(crate) fn keep_fetched(&mut self, next: &mut Conversation) {
        let Some((_, before)) = &mut self.conversation else { return };
        for item in &mut next.items {
            let Some(whole) = next.left_out.get(&item.id).copied() else { continue };
            if before.left_out.contains_key(&item.id) {
                continue;
            }
            let known = self.places.get(&item.id).and_then(|it| before.items.get_mut(*it));
            if let (Some(ItemKind::Tool(known)), ItemKind::Tool(tool)) =
                (known.map(|it| &mut it.kind), &mut item.kind)
                && known.output.len() as u64 == whole
                && known.output.ends_with(&tool.output)
            {
                tool.output = std::mem::take(&mut known.output);
                next.left_out.remove(&item.id);
            }
        }
        self.rests.retain(|it, _| next.left_out.contains_key(it));
    }
}

impl<S: 'static> Rows<'_, S> {
    /// Says above the end of an output that the rest is still to come.
    pub(crate) fn rest_comes(&self, id: ItemId) -> Option<El> {
        let left_out = self.chat.conversation.as_ref()?.1.left_out.contains_key(&id);
        let failed = matches!(self.chat.rests.get(&id), Some(Rest::Failed(_)));
        let said = text(self.look.texts.output_loading).font(font::SMALL).color(self.look.theme.muted);
        (left_out && !failed).then(|| said.key("rest"))
    }

    /// Says why only the end is there.
    pub(crate) fn rest_failed(&self, id: ItemId) -> Option<El> {
        let Some(Rest::Failed(why)) = self.chat.rests.get(&id) else { return None };
        let (texts, write) = (self.look.texts, self.access.write);
        let again = Button::new(texts.try_again).kind(Kind::GhostMuted).size(Size::Xs);
        let again = again.build(self.look, move |state: &mut S| _ = write(state).rests.remove(&id));
        let said = text(texts.output_not_loaded.replacen("{}", why, 1)).key("why").font(font::SMALL);
        let said = said.color(self.look.theme.t.destructive_foreground).wrap().shrink().grow(1.0);
        let line = row().key("failed").w_full().pl(12.0).pr(6.0).py(4.0).gap(8.0).center_y().role("alert");
        Some(line.child(said).child(again.key("again")))
    }
}
