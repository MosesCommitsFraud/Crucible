//! What the user and the agent said, and what can be done with it.

use crucible_kit::{Button, Kind, Size, clock, file, picture};
use crucible_proto::{Attachment, Item, ItemId, ItemKind, TurnId};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Icon, Tx, col, row, text};
use rune_kit::{Case, Highlight, markdown};

use crate::Chat;
use crate::view::Rows;

/// How high the images of a message are.
const PICTURE: f32 = 140.0;
/// How much of the column a message of the user may take.
const WIDEST: f32 = 0.8;

impl<S: 'static> Rows<'_, S> {
    pub(crate) fn user(&self, state: &S, id: ItemId) -> El {
        let Some(Item { kind: ItemKind::User { text: said, attachments }, turn, .. }) = self.chat.item(id)
        else {
            return col();
        };
        let theme = &self.look.theme;
        let widest = self.wide * WIDEST;
        let attached = (!attachments.is_empty()).then(|| {
            let shown = attachments.iter().map(|it| self.attachment(state, it).key(it.path.clone()));
            row().key("attached").max_w(widest).gap(8.0).flex_wrap().justify_end().children(shown)
        });
        let bubble = (!said.is_empty()).then(|| {
            col()
                .key("bubble")
                .max_w(widest)
                .padding(12.0)
                .radius(size::MESSAGE_RADIUS)
                .fill(theme.t.message)
                .child(self.said(id, said))
        });
        let words = said.clone();
        let copy = (!words.is_empty()).then(|| {
            self.tool(&icons::COPY, self.look.texts.copy_message, "copy")
                .on_press(move |_: &mut S, tx: &mut Tx| tx.copy(words.clone()))
        });
        let tools = row().key("tools").gap(2.0).children(self.edit(state, id, *turn)).children(copy);
        let about = row()
            .key("about")
            .h(24.0)
            .pr(4.0)
            .gap(8.0)
            .center_y()
            .group_opacity(0.0, 1.0)
            .children(self.when(id))
            .child(tools);
        col()
            .hover_group()
            .items_end()
            .children(attached.map(|it| it.mb(if said.is_empty() { 0.0 } else { 8.0 })))
            .children(bubble)
            .child(about.mt(4.0))
    }

    /// What the user wrote, as they wrote it. Only where it has marks of Markdown it is more than text.
    fn said(&self, id: ItemId, said: &str) -> El {
        let theme = &self.look.theme;
        let found = self.chat.found_in(id);
        if is_marked(said) {
            let style = theme.markdown().text(theme.text);
            let mut shown = self.prose(&id.to_string(), said, false, style).hard_breaks(true);
            if let Some((words, current)) = found {
                shown = shown.highlights(marks(said, words, current));
            }
            return shown.build(&theme.kit);
        }
        let found = found.map(|(words, current)| {
            Chat::found_where(words, said).into_iter().map(move |it| theme.found.highlight(it, current))
        });
        text(said.to_owned())
            .font(font::CHAT)
            .color(theme.text)
            .wrap()
            .wrap_anywhere()
            .selectable(true)
            .text_highlights(found.into_iter().flatten())
    }

    fn attachment(&self, state: &S, it: &Attachment) -> El {
        if !it.image {
            return file(self.look, &it.path);
        }
        let (enlarge, image) = (self.access.enlarge, it.clone());
        picture(self.look, &it.name, (self.access.picture)(state, &it.path).as_ref(), PICTURE)
            .cursor(Cursor::Pointer)
            .role("button")
            .focusable(true)
            .on_press(move |state: &mut S| enlarge(state, image.clone()))
    }

    /// Goes back to before this message to write it anew. How far that reaches depends on what the agent and the
    /// folder allow.
    fn edit(&self, state: &S, id: ItemId, turn: TurnId) -> Option<El> {
        let access = self.access;
        // What was added to a turn under way has no place of its own to go back to.
        let begins = self.chat.items().iter().find(|it| it.turn == turn).is_some_and(|it| it.id == id);
        if !begins {
            return None;
        }
        let pencil = || self.tool(&icons::PENCIL, self.look.texts.rewind, "rewind");
        if (access.can_rewind)(state, turn) {
            return Some(
                pencil().on_press(move |state: &mut S, tx: &mut Tx| (access.rewind)(state, turn, tx)),
            );
        }
        if (access.can_go_back)(state) {
            return Some(pencil().on_press(move |state: &mut S| (access.go_back)(state, turn)));
        }
        let off = (access.can_branch_off)(state);
        off.then(|| pencil().on_press(move |state: &mut S| (access.branch_off)(state, turn)))
    }

    /// `last` says that nothing of the same turn comes after it.
    pub(crate) fn answer(&self, state: &S, id: ItemId, last: bool) -> El {
        let Some(Item { kind: ItemKind::Text { text }, turn, .. }) = self.chat.item(id) else { return col() };
        let streaming = self.chat.working() && self.chat.items().last().is_some_and(|it| it.id == id);
        let seen = self.chat.shown_of(id, text);
        let mut shown = self.prose(&id.to_string(), seen, streaming, self.look.theme.markdown());
        if let Some((words, current)) = self.chat.found_in(id) {
            shown = shown.highlights(marks(seen, words, current));
        }
        let shown = shown.build(&self.look.theme.kit);
        if !last {
            return col().px(4.0).child(shown);
        }
        let (said, turn, access) = (text.clone(), *turn, self.access);
        let copy = self
            .tool(&icons::COPY, self.look.texts.copy_answer, "copy")
            .on_press(move |_: &mut S, tx: &mut Tx| tx.copy(said.clone()));
        let fork = (access.can_fork)(state, turn).then(|| {
            self.tool(&icons::GIT_FORK, self.look.texts.fork, "fork")
                .on_press(move |state: &mut S| (access.fork)(state, turn))
        });
        let about = row()
            .key("about")
            .h(24.0)
            .gap(8.0)
            .center_y()
            .group_opacity(0.0, 1.0)
            .child(row().key("tools").gap(2.0).child(copy).children(fork))
            .children(self.when(id));
        col().px(4.0).hover_group().child(shown).child(about.mt(6.0))
    }

    /// A small button that is only seen while the pointer is on what it belongs to.
    fn tool(&self, glyph: &'static Icon, name: &str, key: &str) -> El {
        let button =
            Button::sign(glyph, name).kind(Kind::GhostMuted).size(Size::Xs).sign_size(12.0).help(name);
        button.face(self.look).key(key.to_owned())
    }

    fn when(&self, id: ItemId) -> Option<El> {
        let said = clock(self.look.texts, id.made()?, self.now);
        Some(text(said).key("when").font(font::SMALL).color(self.look.theme.muted))
    }
}

fn marks(said: &str, words: &str, current: bool) -> Vec<(Vec<std::ops::Range<usize>>, Highlight)> {
    let paint = if current { Highlight::current() } else { Highlight::new() };
    markdown::find(said, words, Case::Insensitive).into_iter().map(|it| (it, paint.clone())).collect()
}

/// Whether what the user wrote has anything that Markdown draws in another way.
fn is_marked(said: &str) -> bool {
    let block = |line: &str| {
        let line = line.trim_start();
        let number = line.trim_start_matches(|it: char| it.is_ascii_digit());
        ["- ", "* ", "+ ", "# ", "## ", "### ", "> ", "```", "|"].iter().any(|it| line.starts_with(it))
            || (number.len() < line.len() && number.starts_with(". "))
    };
    said.contains(['`', '[']) || said.contains("**") || said.contains("://") || said.lines().any(block)
}
