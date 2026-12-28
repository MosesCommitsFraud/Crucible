//! The end of a long conversation comes first. What was before it comes part by part and stands above it then.

use crucible_core::Parts;
use crucible_kit::{Button, Kind, Look, Size};
use crucible_proto::{Conversation, ItemKind, ThreadId};
use crucible_theme::font;
use rune::{El, row, text};

use crate::rows::Row;
use crate::{Access, Chat, GUTTER};

/// What is still to come, and whether it was asked for.
pub(crate) struct Earlier {
    pub(crate) parts: Parts,
    asked: Asked,
}

#[derive(PartialEq)]
enum Asked {
    NotYet,
    Coming,
    /// Why it does not come.
    Failed(String),
}

impl Earlier {
    pub(crate) fn new(parts: Parts) -> Self {
        Self { parts, asked: Asked::NotYet }
    }
}

impl Chat {
    /// Whether nothing of the conversation is still to come.
    pub fn is_whole(&self) -> bool {
        self.earlier.as_ref().is_none_or(|it| it.parts.before().is_none())
    }

    /// Whether more of it is on its way, as far as is known.
    pub(crate) fn is_coming(&self) -> bool {
        let failed = |it: &Earlier| matches!(it.asked, Asked::Failed(_));
        !self.is_whole() && !self.earlier.as_ref().is_some_and(failed)
    }

    /// Before which place the next part has to be asked for now. It is named once, until [`Self::ask_earlier_again`].
    pub fn wants_earlier(&mut self) -> Option<(ThreadId, u64)> {
        let thread = self.thread()?;
        let earlier = self.earlier.as_mut().filter(|it| it.asked == Asked::NotYet)?;
        let before = earlier.parts.before()?;
        earlier.asked = Asked::Coming;
        Some((thread, before))
    }

    /// The answer was lost, or is to be tried once more.
    pub fn ask_earlier_again(&mut self) {
        if let Some(earlier) = &mut self.earlier {
            earlier.asked = Asked::NotYet;
        }
    }

    /// Whether what is before this place is waited for.
    pub fn awaits(&self, thread: ThreadId, before: u64) -> bool {
        let asks = |it: &Earlier| it.asked == Asked::Coming && it.parts.before() == Some(before);
        self.thread() == Some(thread) && self.earlier.as_ref().is_some_and(asks)
    }

    /// Puts what was before that place above what is there, or says why it does not come.
    pub fn earlier_came(&mut self, before: u64, part: Result<Conversation, String>) {
        let (Some((thread, conversation)), Some(earlier)) = (&mut self.conversation, &mut self.earlier)
        else {
            return;
        };
        let part = match part {
            Ok(part) => part,
            Err(why) => return earlier.asked = Asked::Failed(why),
        };
        if !earlier.parts.take(conversation, before, part, *thread) {
            return;
        }
        earlier.asked = Asked::NotYet;
        self.forget_parts();
        // Steps that belong together get the name of the first, which may only have come now.
        let begins = self.rows.iter().find(|it| !matches!(it, Row::Since(_)));
        let steps = begins.and_then(|it| match it {
            Row::Steps(ids) => self.toggled.get(&it.key()).map(|open| (ids[0], *open)),
            _ => None,
        });
        let places = std::mem::take(&mut self.places);
        let new = self.items().iter().filter(|it| !places.contains_key(&it.id));
        let new: Vec<_> = new.filter(|it| matches!(it.kind, ItemKind::Tool(_))).map(|it| it.id).collect();
        self.place_items();
        self.read_diffs(&new);
        self.arrange();
        if let Some((first, open)) = steps
            && let Some(key) = self.rows.iter().find(|it| it.holds(first)).map(Row::key)
        {
            self.toggled.insert(key, open);
        }
        // To look through all of it with every part would take longer than to load it.
        if self.is_whole() {
            self.search();
        }
        self.uncover();
    }

    /// Once all is there and heard of, there is nothing to mind.
    pub(crate) fn forget_parts(&mut self) {
        self.earlier.take_if(|it| it.parts.is_over());
    }
}

/// The room above the first line there is. It says that more comes, or why it does not, and stays when all is there, so
/// that nothing moves then.
pub(crate) fn above<S: 'static>(chat: &Chat, look: &Look, access: Access<S>) -> El {
    let texts = look.texts;
    let line = row().key("earlier").w_full().px(GUTTER).gap(8.0).center_y().justify_center();
    let Some(earlier) = chat.earlier.as_ref().filter(|_| !chat.is_whole()) else { return line };
    let Asked::Failed(why) = &earlier.asked else {
        let says = text(texts.earlier_loading).font(font::SMALL).color(look.theme.muted);
        return line.role("status").child(says);
    };
    let write = access.write;
    let again = Button::new(texts.try_again).kind(Kind::GhostMuted).size(Size::Xs);
    let again = again.build(look, move |state: &mut S| write(state).ask_earlier_again());
    let says = text(texts.earlier_not_loaded.replacen("{}", why, 1)).font(font::SMALL);
    let says = says.color(look.theme.t.destructive_foreground).wrap().shrink();
    line.role("alert").child(says).child(again.key("again"))
}
