//! Messages that did not come from the user. Those of agents are folded to a line, so that the user's own stay easy
//! to find.

use crucible_kit::{Button, Kind, Link, Look, Size};
use crucible_proto::{ItemId, ThreadId, cited_quotes};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, ScrollSpec, Tx, col, icon, row, spacer, text};

use crate::view::Rows;

/// How high the words of an unfolded one get before they scroll.
pub const TALLEST: f32 = 384.0;

/// Who sent it, by the name its thread has now or else had then.
pub fn sender_name(now: Option<&str>, then: &str) -> Option<String> {
    let known = |it: &&str| !it.trim().is_empty() && *it != "(no title)";
    now.filter(known).or(Some(then).filter(known)).map(str::to_owned)
}

/// The line that stands for a message of an agent: who sent it and how it begins.
pub fn sender_line(look: &Look, widest: f32, name: Option<&str>, said: &str, open: bool) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let begins = said.lines().map(str::trim).find(|it| !it.is_empty()).unwrap_or_default();
    let label = text(name.unwrap_or(texts.agent_sender).to_owned()).font(font::UI).color(t.muted_foreground);
    // A name of a thread gives way to the words, "Agent" is short enough to stay.
    let label = if name.is_some() { label.truncate().max_w(widest / 2.0) } else { label };
    let turned = if open { &icons::CHEVRON_UP } else { &icons::CHEVRON_DOWN };
    row()
        .key("sender")
        .w_full()
        .min_w(0.0)
        .px(12.0)
        .py(8.0)
        .gap(6.0)
        .center_y()
        .radius(size::MESSAGE_RADIUS)
        .cursor(Cursor::Pointer)
        .role("button")
        .focusable(true)
        .label(format!("{}: {begins}", name.unwrap_or(texts.agent_sender)))
        .expanded(open)
        .child(icon(&icons::MESSAGES_SQUARE, size::ICON).color(t.muted_foreground).a11y_hidden())
        .child(label.key("name"))
        .child(
            text(begins.to_owned())
                .key("begins")
                .font(font::UI)
                .color(look.theme.text)
                .truncate()
                .min_w(0.0)
                .shrink(),
        )
        .child(spacer())
        .child(icon(turned, 14.0).color(t.muted_foreground).a11y_hidden())
}

pub fn sent_by_crucible(look: &Look) -> El {
    text(look.texts.sent_by_crucible)
        .key("sent-by")
        .mr(4.0)
        .mb(4.0)
        .font(font::TINY)
        .color(look.theme.muted.alpha(0.7))
}

impl<S: 'static> Rows<'_, S> {
    pub(super) fn sent(&self, state: &S, id: ItemId, sender: (ThreadId, &str), said: &str) -> El {
        let (look, access, (thread, then)) = (self.look, self.access, sender);
        let widest = self.wide * super::WIDEST;
        let key = format!("sent-{id}");
        let open = self.chat.is_open(&key, false) || self.chat.found_in(id).is_some();
        let now = (access.title_of)(state, thread);
        let name = sender_name(now, then);
        let line = sender_line(look, widest, name.as_deref(), said, open)
            .on_press(move |state: &mut S| (access.write)(state).toggle(&key, false));
        let words = open.then(|| {
            let words = col().key("words").w_full().max_h(TALLEST).px(12.0).pb(12.0);
            words.scroll(ScrollSpec::default()).child(self.parts(state, id, said))
        });
        let bubble = col()
            .key("bubble")
            .max_w(widest)
            .radius(size::MESSAGE_RADIUS)
            .fill(look.theme.t.message)
            .child(line)
            .children(words);
        let bubble = if open { bubble.w(widest) } else { bubble };
        let words = cited_quotes(said);
        let copy = self
            .tool(&icons::COPY, look.texts.copy_message, "copy")
            .on_press(move |_: &mut S, tx: &mut Tx| tx.copy(words.clone()));
        let leads = now.is_some().then(|| {
            Button::new(look.texts.open_thread)
                .kind(Kind::GhostMuted)
                .size(Size::Xs)
                .build(look, move |state: &mut S, tx: &mut Tx| {
                    (access.follow)(state, Link::Thread(thread.to_string()), tx);
                })
                .key("open")
        });
        let about = row()
            .key("about")
            .h(24.0)
            .mt(4.0)
            .pr(4.0)
            .gap(8.0)
            .center_y()
            .group_opacity(0.0, 1.0)
            .children(leads)
            .children(self.when(id))
            .child(copy);
        col()
            .hover_group()
            .items_end()
            .children(self.steered(id))
            .child(bubble)
            .children(open.then_some(about))
    }
}
