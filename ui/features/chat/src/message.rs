//! What the user and the agent said, and what can be done with it.

use crucible_kit::{Button, Kind, Size, clock};
use crucible_proto::{
    Item, ItemId, ItemKind, Quote, Sender, TurnId, cited_quotes, file_quotes_apart, models_in, quotes_in,
    sender_of,
};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Icon, Tx, col, el, row, text};

mod long;
pub mod sender;

use crate::Chat;
use crate::attached::{GAP, TIGHT};
use crate::named::names_any;
use crate::prose::Names;
use crate::rows::Row;
use crate::view::Rows;
use sender::sent_by_crucible;

/// How much of the column a message of the user may take, and the room around its words.
const WIDEST: f32 = 0.8;
const PADDING: f32 = 12.0;

/// How wide a line of a message of the user may be, in a column that is `wide`.
pub(crate) fn line_width(wide: f32) -> f32 {
    wide * WIDEST - 2.0 * PADDING
}
/// Around a quote.
const QUOTE_GAP: f32 = 8.0;
/// The line at the side of a quote, and how round its other side is.
const QUOTE_LINE: f32 = 2.0;
const QUOTE_ROUND: f32 = 9.0;
/// Between a bubble and what is beside it.
const BESIDE: f32 = 8.0;
/// Above the card of an excerpt.
const BELOW: f32 = 10.0;
/// Between a quote and what the user says about it.
const COMMENT_GAP: f32 = 6.0;

impl<S: 'static> Rows<'_, S> {
    /// `joined` says whether another message of the user is directly above and below it.
    pub(crate) fn user(&self, state: &S, id: ItemId, joined: [bool; 2]) -> El {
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
        let [above, next] = joined;
        let attached = self.attached(state, attachments, widest, !said.is_empty() || next);
        let below = attached.is_some() || above;
        let bubble = (!said.is_empty()).then(|| {
            col()
                .key("bubble")
                .max_w(widest)
                .padding(PADDING)
                .corners([
                    size::MESSAGE_RADIUS,
                    if below { TIGHT } else { size::MESSAGE_RADIUS },
                    if next { TIGHT } else { size::MESSAGE_RADIUS },
                    size::MESSAGE_RADIUS,
                ])
                .fill(theme.t.message)
                .child(self.folded(id, said, line_width(self.wide), self.parts(state, id, said)))
        });
        let bubble = self.waiting(id, bubble);
        let words = cited_quotes(said);
        let copy = (!words.is_empty()).then(|| {
            self.tool(&icons::COPY, self.look.texts.copy_message, "copy")
                .on_press(move |_: &mut S, tx: &mut Tx| tx.copy(words.clone()))
        });
        let tools = row().key("tools").gap(2.0).children(self.edit(state, id, *turn)).children(copy);
        let about = row()
            .key("about")
            .gap(8.0)
            .center_y()
            .group_opacity(0.0, 1.0)
            .children(self.when(id))
            .child(tools);
        let all = col().hover_group().items_end().children(own.then(|| sent_by_crucible(self.look)));
        if !next {
            return all
                .children(attached.map(|it| it.mb(if said.is_empty() { 0.0 } else { GAP })))
                .children(bubble)
                .child(about.h(24.0).pr(4.0).mt(4.0));
        }
        // Between two bubbles there is no room, so it stands beside this one.
        let about = about.shrink().min_w(0.0).flex_wrap().justify_end();
        let beside =
            |it: El| row().key("beside").w_full().justify_end().center_y().gap(BESIDE).child(about).child(it);
        match (attached, bubble) {
            (Some(attached), Some(bubble)) => all.child(attached.mb(GAP)).child(beside(bubble)),
            (attached, bubble) => all.children(attached.or(bubble).map(beside)),
        }
    }

    /// Whether the user wrote it, and neither another agent nor Crucible.
    pub(crate) fn is_own(&self, shown: Option<&Row>) -> bool {
        let Some(Row::User(id)) = shown else { return false };
        let kind = self.chat.item(*id).map(|it| &it.kind);
        matches!(kind, Some(ItemKind::User { text, .. }) if sender_of(text).is_none())
    }

    /// The bubble, with a sign beside it as long as the agent has not read it.
    fn waiting(&self, id: ItemId, bubble: Option<El>) -> Option<El> {
        match (self.unread(id), bubble) {
            (Some(dots), Some(bubble)) => {
                Some(row().key("waits").items_end().gap(8.0).child(dots).child(bubble.shrink()))
            }
            (dots, bubble) => bubble.or(dots),
        }
    }

    /// Three dots beside what was added to a turn under way, until the agent has read it.
    fn unread(&self, id: ItemId) -> Option<El> {
        let items = self.chat.items();
        let at = items.iter().position(|it| it.id == id)?;
        let turn = items[at].turn;
        let asked = |it: &Item| it.turn == turn && matches!(it.kind, ItemKind::User { .. });
        let own = || self.chat.turns().iter().any(|it| it.id == turn && it.on_its_own);
        if !items[at].unread() || !(items[..at].iter().any(asked) || own()) {
            return None;
        }
        let texts = self.look.texts;
        let dot = |_| el().size(4.0, 4.0).radius(2.0).fill(self.look.theme.muted.alpha(0.7));
        let dots = row().key("unread").h(44.0).gap(3.0).center_y().children((0..3).map(dot));
        Some(dots.role("img").label(texts.steer_unread).help(texts.steer_unread_detail))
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

    /// The words, with a line for each part of an answer they refer to.
    fn worded(&self, state: &S, id: ItemId, said: &str) -> El {
        let quotes = quotes_in(said);
        if quotes.is_empty() {
            return self.said(state, &id.to_string(), id, said);
        }
        let mut parts = col().gap(QUOTE_GAP);
        let mut from = 0;
        for (at, (range, quote)) in quotes.into_iter().enumerate() {
            let before = said[from..range.start].trim();
            let before = (!before.is_empty()).then(|| {
                let key = format!("{id}-{at}");
                self.said(state, &key, id, before).key(key.clone())
            });
            let line = self.quoted(state, at, &quote);
            let comment = (!quote.comment.is_empty()).then(|| self.bare(id, &quote.comment).key("comment"));
            let cited =
                col().key(format!("cited-{at}")).w_full().gap(COMMENT_GAP).child(line).children(comment);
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
        let words =
            text(quote.line()).font(font::LINE.lh(19.0)).color(t.muted_foreground).wrap().wrap_anywhere();
        let words = col().grow(1.0).min_w(0.0).pl(11.0).pr(8.0).py(3.0).child(words.max_lines(2));
        let side = el().key("side").w(QUOTE_LINE).fill(t.foreground.alpha(0.18));
        let line = row()
            .key(format!("quote-{at}"))
            .w_full()
            .items_stretch()
            .corners([0.0, QUOTE_ROUND, QUOTE_ROUND, 0.0])
            .child(side)
            .child(words);
        if !(access.has_answer)(state, item) {
            return line;
        }
        line.hover_fill(t.foreground.alpha(0.05))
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
        if is_marked(said) || names_any(said, &skills, self.numbers) {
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
