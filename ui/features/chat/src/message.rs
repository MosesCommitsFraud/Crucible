//! What the user and the agent said, and what can be done with it.

use crucible_kit::{Button, Kind, Size, clock};
use crucible_proto::{
    Item, ItemId, ItemKind, Quote, Sender, TurnId, cited_quotes, file_quotes_apart, models_in, quotes_in,
    sender_of,
};
use crucible_theme::{font, icons, size};
use rune::{Color, Cursor, El, Icon, Tx, col, icon, row, text};

mod long;
pub mod sender;

use crate::Chat;
use crate::attached::{GAP, TIGHT};
use crate::named::names_any;
use crate::prose::Names;
use crate::view::Rows;
use sender::sent_by_crucible;

/// How much of the column a message of the user may take.
const WIDEST: f32 = 0.8;
/// Around the card of a quote.
const CARD_GAP: f32 = 9.0;
/// Above the card of an excerpt.
const BELOW: f32 = 10.0;
/// Between the card and what the user says about it.
const COMMENT_GAP: f32 = 6.0;

impl<S: 'static> Rows<'_, S> {
    pub(crate) fn user(&self, state: &S, id: ItemId) -> El {
        let Some(Item { kind: ItemKind::User { text: said, attachments }, turn, .. }) = self.chat.item(id)
        else {
            return col();
        };
        let sender = sender_of(said);
        if let Some((Sender::Agent { thread, title }, said)) = &sender {
            return self.sent(state, id, (*thread, title), said);
        }
        let own = sender.is_some();
        let said = sender.map_or(said.as_str(), |it| it.1);
        let theme = &self.look.theme;
        let widest = self.wide * WIDEST;
        let attached = self.attached(state, attachments, widest, !said.is_empty());
        let below = attached.is_some();
        let bubble = (!said.is_empty()).then(|| {
            col()
                .key("bubble")
                .max_w(widest)
                .padding(12.0)
                .corners([
                    size::MESSAGE_RADIUS,
                    if below { TIGHT } else { size::MESSAGE_RADIUS },
                    size::MESSAGE_RADIUS,
                    size::MESSAGE_RADIUS,
                ])
                .fill(theme.t.message)
                .child(self.folded(id, said, widest - 24.0, self.parts(state, id, said)))
        });
        let words = cited_quotes(said);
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
            .children(own.then(|| sent_by_crucible(self.look)))
            .children(self.steered(id))
            .children(attached.map(|it| it.mb(if said.is_empty() { 0.0 } else { GAP })))
            .children(bubble)
            .child(about.mt(4.0))
    }

    /// Says that it was added to a turn under way, and until the agent has read it, that it waits for that. Of
    /// several in a row only the first one says so.
    fn steered(&self, id: ItemId) -> Option<El> {
        let items = self.chat.items();
        let at = items.iter().position(|it| it.id == id)?;
        let steers = |at: usize| {
            let turn = items[at].turn;
            let asked = |it: &&Item| it.turn == turn && matches!(it.kind, ItemKind::User { .. });
            let own = || self.chat.turns().iter().any(|it| it.id == turn && it.on_its_own);
            asked(&&items[at]) && (items[..at].iter().any(|it| asked(&it)) || own())
        };
        if !steers(at) || at.checked_sub(1).is_some_and(steers) {
            return None;
        }
        let (texts, muted) = (self.look.texts, self.look.theme.muted);
        let unread = items[at].unread();
        let says = if unread { texts.steer_unread } else { texts.steered };
        let why = if unread { texts.steer_unread_detail } else { texts.steered_detail };
        let marker = row()
            .key("steered")
            .mr(4.0)
            .mb(4.0)
            .gap(4.0)
            .center_y()
            .help(why)
            .child(icon(&icons::REDO_2, 12.0).color(muted).a11y_hidden())
            .child(text(says).font(font::even(font::SMALL)).color(muted));
        Some(marker)
    }

    /// What the user wrote, and below it a card for each excerpt of a file.
    fn parts(&self, state: &S, id: ItemId, said: &str) -> El {
        let (rest, files) = file_quotes_apart(said);
        if files.is_empty() {
            return self.worded(state, id, said);
        }
        let words = (!rest.trim().is_empty()).then(|| self.worded(state, id, rest.trim()));
        let files = files.iter().enumerate().map(|(at, it)| self.excerpt(at, it));
        col().gap(BELOW).children(words).children(files)
    }

    /// The words, with a card for each part of an answer they refer to.
    fn worded(&self, state: &S, id: ItemId, said: &str) -> El {
        let quotes = quotes_in(said);
        if quotes.is_empty() {
            return self.said(state, &id.to_string(), id, said);
        }
        let mut parts = col().gap(CARD_GAP);
        let mut from = 0;
        for (at, (range, quote)) in quotes.into_iter().enumerate() {
            let before = said[from..range.start].trim();
            let before = (!before.is_empty()).then(|| {
                let key = format!("{id}-{at}");
                self.said(state, &key, id, before).key(key.clone())
            });
            let card = self.quoted(state, at, &quote);
            let comment = (!quote.comment.is_empty()).then(|| self.bare(id, &quote.comment).key("comment"));
            let cited =
                col().key(format!("cited-{at}")).w_full().gap(COMMENT_GAP).child(card).children(comment);
            parts = parts.children(before).child(cited);
            from = range.end;
        }
        let rest = said[from..].trim();
        let key = format!("{id}-rest");
        parts.children((!rest.is_empty()).then(|| self.said(state, &key, id, rest).key(key.clone())))
    }

    /// Leads to the answer it is from.
    fn quoted(&self, state: &S, at: usize, quote: &Quote) -> El {
        let t = &self.look.theme.t;
        let (access, item) = (self.access, quote.item);
        let (rest, over) = if self.look.theme.dark { (0.35, 0.5) } else { (0.1, 0.14) };
        let words = text(quote.line()).font(font::UI).color(t.muted_foreground).wrap().wrap_anywhere();
        let card = col()
            .key(format!("quote-{at}"))
            .px(10.0)
            .py(6.0)
            .radius(size::CONTROL_RADIUS)
            .fill(Color::BLACK.alpha(rest))
            .child(words.max_lines(2));
        if !(access.has_answer)(state, item) {
            return card;
        }
        card.hover_fill(Color::BLACK.alpha(over))
            .cursor(Cursor::Pointer)
            .focusable(true)
            .role("button")
            .label(format!("{}: {}", self.look.texts.to_quoted, quote.line()))
            .on_press(move |state: &mut S, tx: &mut Tx| (access.show_answer)(state, item, tx))
    }

    /// What the user wrote, as they wrote it. Only where it has marks of Markdown it is more than text.
    fn said(&self, state: &S, key: &str, id: ItemId, said: &str) -> El {
        let theme = &self.look.theme;
        let found = self.chat.found_in(id);
        let skills = (self.access.skills)(state).iter();
        let skills = skills.filter(|it| said.contains(&format!("${}", it.name)));
        let skills: Vec<_> = skills.map(|it| (it.name.clone(), it.detail.clone())).collect();
        if is_marked(said) || names_any(said, &skills) {
            let style = theme.markdown().text(theme.text);
            let accounts = models_in(said).into_iter().map(|it| it.1.account);
            let logos = accounts.filter_map(|it| Some(((self.access.logo)(state, &it)?, it)));
            let names = Names { skills, logos: logos.map(|(logo, it)| (it, logo)).collect() };
            let shown = self.written(key, said, false, style, Some(names), found);
            return shown.hard_breaks(true).build(&theme.kit);
        }
        self.bare(id, said)
    }

    /// Words of the user without any marks.
    fn bare(&self, id: ItemId, said: &str) -> El {
        let theme = &self.look.theme;
        let found = self.chat.found_in(id).map(|(words, current)| {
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
        let (style, found) = (self.look.theme.markdown(), self.chat.found_in(id));
        let shown = self.written(&id.to_string(), seen, streaming, style, None, found);
        let shown = self.pictured(state, seen, shown).build(&self.look.theme.kit);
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
        let reply = (!streaming && (access.can_reply)(state) && !text.trim().is_empty()).then(|| {
            self.tool(&icons::REPLY, self.look.texts.reply_to_answer, "reply")
                .on_press(move |state: &mut S, tx: &mut Tx| (access.reply)(state, id, tx))
        });
        let about = row()
            .key("about")
            .h(24.0)
            .gap(8.0)
            .center_y()
            .group_opacity(0.0, 1.0)
            .child(row().key("tools").gap(2.0).child(copy).children(fork).children(reply))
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
