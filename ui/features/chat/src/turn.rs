//! What is said about a whole turn: how long it took and how it ended.

use crucible_kit::{Dots, Look, button, clock, duration, shimmer, so_far};
use crucible_proto::{COMPACTS_IDLE, Item, ItemId, ItemKind, Time, Turn, TurnId, TurnState};
use crucible_theme::{font, icons, size};
use rune::{Color, Cursor, El, Icon, col, el, icon, row, spacer, text};

use crate::view::Rows;

impl<S: 'static> Rows<'_, S> {
    fn turn(&self, id: TurnId) -> Option<&Turn> {
        self.chat.conversation.as_ref()?.1.turns.iter().find(|it| it.id == id)
    }

    /// Opens what a turn did.
    pub(crate) fn worked(&self, key: String, turn: TurnId) -> El {
        let open = self.chat.is_open(&key, false);
        let ended = self.turn(turn).and_then(|it| it.ended);
        let updates = self.updates(turn);
        let more = match updates {
            0 => String::new(),
            1 => format!(" · {}", self.look.texts.one_update),
            many => format!(" · {}", self.look.texts.many_updates.replace("{}", &many.to_string())),
        };
        let line = self.disclosure(key, self.worked_for(turn) + &more, open);
        match ended {
            Some(at) => line.help(clock(self.look.texts, at, self.now)),
            None => line,
        }
    }

    /// How often the agent said something in a turn before its answer.
    fn updates(&self, turn: TurnId) -> usize {
        let items: Vec<_> = self.chat.items().iter().filter(|it| it.turn == turn).collect();
        let is_said = |it: &&&Item| matches!(it.kind, ItemKind::Text { .. });
        let end = items.iter().rposition(|it| is_said(&it)).map_or(0, |it| it + 1);
        let answer = items[..end].iter().rposition(|it| !is_said(&it)).unwrap_or(0);
        items[..answer].iter().filter(is_said).count()
    }

    /// One thing the agent said on the way, by its first line and with the time.
    pub(crate) fn update(&self, key: String, id: ItemId) -> El {
        let Some(Item { kind: ItemKind::Text { text: said }, turn, .. }) = self.chat.item(id) else {
            return col();
        };
        let (theme, write) = (&self.look.theme, self.access.write);
        let open = self.chat.is_open(&key, false);
        let first = said.lines().map(plain).find(|it| !it.is_empty()).unwrap_or_default();
        let small = |it: String| text(it).font(font::even(font::SMALL)).color(theme.muted);
        // Only what the agent did has a time of its own, so it is that of the step before it.
        let before = self.chat.items().iter().take_while(|it| it.id != id).filter(|it| it.turn == *turn);
        let when = before.filter_map(|it| it.ended.or(it.started)).last();
        let when = when.or_else(|| self.turn(*turn).map(|it| it.started));
        let when = when.map(|it| small(clock(self.look.texts, it, self.now)).key("when"));
        let words = small(if open { String::new() } else { first.clone() }).key("words").truncate().shrink();
        let chevron = if open { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_RIGHT };
        row()
            .key("update")
            .w_full()
            .h(size::TARGET)
            .px(4.0)
            .gap(8.0)
            .center_y()
            .radius(size::SMALL_ROW_RADIUS)
            .hover_group()
            .hover(theme.calm.rest)
            .role("button")
            .label(first)
            .expanded(open)
            .focusable(true)
            .cursor(Cursor::Pointer)
            .children(when)
            .child(words.group_color(theme.text))
            .child(icon(chevron, 12.0).key("chevron").color(theme.muted).a11y_hidden())
            .on_press(move |state: &mut S| write(state).toggle(&key, false))
    }

    /// A small quiet line that shows more once it is pressed.
    pub(crate) fn disclosure(&self, key: String, said: String, open: bool) -> El {
        let (theme, write) = (&self.look.theme, self.access.write);
        let chevron = if open { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_RIGHT };
        let words = text(said.clone()).key("words").font(font::even(font::SMALL)).color(theme.muted);
        let line = row()
            .key("line")
            .h(size::TARGET)
            .px(4.0)
            .gap(4.0)
            .center_y()
            .radius(size::SMALL_ROW_RADIUS)
            .hover_group()
            .hover(theme.calm.rest)
            .role("button")
            .label(said)
            .expanded(open)
            .focusable(true)
            .cursor(Cursor::Pointer)
            .child(words.group_color(theme.text))
            .child(icon(chevron, 12.0).key("chevron").color(theme.muted).a11y_hidden())
            .on_press(move |state: &mut S| write(state).toggle(&key, false));
        row().w_full().child(line)
    }

    fn worked_for(&self, id: TurnId) -> String {
        let texts = self.look.texts;
        let turn = self.turn(id);
        let took = turn.and_then(|it| Some(it.ended?.saturating_sub(it.started))).filter(|it| *it > 0);
        let (with, without) = match turn.map(|it| it.state) {
            Some(TurnState::Stopped) => (texts.you_stopped_after, texts.you_stopped),
            _ => (texts.worked_for, texts.worked),
        };
        took.map_or_else(|| without.to_owned(), |it| with.replace("{}", &duration(texts, it)))
    }

    /// How long the turn under way has lasted.
    pub(crate) fn since(&self, id: TurnId) -> El {
        let started = self.turn(id).map_or(self.now, |it| it.started);
        let took = so_far(self.look.texts, self.now.saturating_sub(started));
        let said = self.look.texts.working_for.replace("{}", &took);
        let words = text(said).key("words").font(font::even(font::SMALL)).color(self.look.theme.muted);
        row().w_full().h(size::TARGET).px(4.0).center_y().child(words)
    }

    pub(crate) fn working(&self) -> El {
        let words = shimmer(self.look, self.look.texts.thinking, font::CHAT);
        let sign = Dots::Think.live(size::ICON, self.look.theme.text);
        row().h(size::STEP).pl(6.0).gap(10.0).center_y().child(sign).child(words)
    }

    pub(crate) fn ended(&self, id: TurnId) -> El {
        let Some(turn) = self.turn(id) else { return col() };
        let texts = self.look.texts;
        let reason = turn.error.as_deref().filter(|it| !it.is_empty());
        match (turn.state, reason) {
            (_, Some(crucible_proto::SETUP_FAILED)) => {
                let last = self.chat.last_turn().is_some_and(|it| it.id == id);
                let retry = self.access.retry;
                let again =
                    button(self.look, texts.try_again, false, true, move |app: &mut S| retry(app, id, false));
                let without =
                    button(self.look, texts.go_on_without_setup, false, true, move |app: &mut S| {
                        retry(app, id, true)
                    });
                let ways = row().key("ways").w_full().flex_wrap().gap(8.0).pl(32.0).pb(4.0);
                col()
                    .w_full()
                    .child(self.failure(texts.setup_failed, None, turn.ended))
                    .children(last.then(|| ways.child(again.key("again")).child(without.key("without"))))
            }
            (TurnState::Failed, reason) => self.failure(texts.provider_error, reason, turn.ended),
            (TurnState::Interrupted, reason) => {
                let said = reason.map_or_else(String::new, |it| format!(": {it}"));
                self.line(Some(&icons::ALERT_CIRCLE), &format!("{}{said}", texts.turn_interrupted))
            }
            _ => self.line(None, &self.worked_for(id)),
        }
    }

    /// How far the summary is that nobody asked for.
    pub(crate) fn compacts(&self, id: TurnId) -> El {
        let Some(turn) = self.turn(id) else { return col() };
        let texts = self.look.texts;
        let idle = |it: &&Item| matches!(&it.kind, ItemKind::Notice { text } if text == COMPACTS_IDLE);
        let idle = self.chat.items().iter().filter(|it| it.turn == id).any(|it| idle(&it));
        match (turn.state, idle) {
            (TurnState::Finished, true) => self.compacted(texts.compacted_idle, None),
            (TurnState::Finished, false) => self.compacted(texts.compacted_first, None),
            (TurnState::Stopped, _) => self.compacted(texts.compacting_stopped, None),
            (TurnState::Failed | TurnState::Interrupted, _) => {
                self.compacted(texts.compacting_failed, Some(turn.error.as_deref().unwrap_or_default()))
            }
            (_, true) => self.compacted(texts.compacting_idle, None),
            (_, false) => self.compacted(texts.compacting, None),
        }
    }

    /// A line across the conversation. With `failed`, it says why there is no summary.
    pub(crate) fn compacted(&self, said: &str, failed: Option<&str>) -> El {
        let t = &self.look.theme.t;
        let (ink, edge, sign) = match failed {
            Some(_) => (t.destructive, t.destructive.alpha(0.3), &icons::ALERT_CIRCLE),
            None => (t.muted_foreground, t.border.alpha(t.border.a * 0.7), &icons::MINIMIZE_2),
        };
        let said = match failed.filter(|it| !it.is_empty()) {
            Some(why) => format!("{said} · {why}"),
            None => said.to_owned(),
        };
        across(sign, said, ink, edge)
    }

    /// Something went wrong that the agent could not help, and what was said about it.
    fn failure(&self, title: &str, reason: Option<&str>, at: Option<Time>) -> El {
        let theme = &self.look.theme;
        let words = |said: &str, font, color| {
            text(said.to_owned()).font(font).color(color).wrap().wrap_anywhere().selectable(true)
        };
        let sign = icon(&icons::ALERT_CIRCLE, size::ICON).color(theme.t.destructive).a11y_hidden();
        let head = row()
            .key("head")
            .w_full()
            .h(size::STEP)
            .gap(10.0)
            .center_y()
            .child(sign)
            .child(words(title, font::UI_MEDIUM, theme.t.destructive_foreground).key("title").shrink())
            .child(spacer())
            .children(at.map(|it| self.time(it)));
        let said = reason.map(|it| {
            let said = words(it, font::CHAT, theme.text.alpha(theme.text.a * 0.8));
            row().key("reason").w_full().pl(26.0).child(said.shrink())
        });
        col().w_full().pl(6.0).pr(8.0).pb(8.0).role("alert").child(head).children(said)
    }

    fn time(&self, at: Time) -> El {
        let said = clock(self.look.texts, at, self.now);
        text(said).key("when").font(font::SMALL).color(self.look.theme.muted).truncate()
    }

    /// Something that is only said.
    pub(crate) fn line(&self, glyph: Option<&'static Icon>, said: &str) -> El {
        let color = self.look.theme.muted;
        let sign = |it| row().key("sign").h(22.75).center_y().child(icon(it, size::ICON).color(color));
        let said = text(said.to_owned()).key("said").font(font::CHAT).color(color).wrap().wrap_anywhere();
        row()
            .w_full()
            .px(if glyph.is_some() { 6.0 } else { 4.0 })
            .py(3.0)
            .gap(10.0)
            .children(glyph.map(sign))
            .child(said.grow(1.0).shrink().selectable(true))
    }
}

/// Says above the conversation that it goes on from another computer.
pub fn moved_from(look: &Look, from: &str) -> El {
    let t = &look.theme.t;
    let said = look.texts.thread_moved_from.replacen("{}", from, 1);
    across(&icons::HAND_OVER, said, t.muted_foreground, t.border.alpha(t.border.a * 0.7)).key("moved")
}

/// Words in the middle of a line.
fn across(sign: &'static Icon, said: String, ink: Color, edge: Color) -> El {
    let line = |key: &str| el().key(key.to_owned()).grow(1.0).min_w(24.0).h(1.0).fill(edge);
    let words = text(said.clone()).key("said").font(font::SMALL).color(ink).truncate().selectable(true);
    let middle = row()
        .key("middle")
        .min_w(0.0)
        .shrink()
        .gap(6.0)
        .center_y()
        .child(icon(sign, 12.0).key("sign").color(ink).a11y_hidden())
        .child(words.shrink());
    row()
        .w_full()
        .py(4.0)
        .gap(12.0)
        .center_y()
        .role("separator")
        .label(said)
        .child(line("before"))
        .child(middle)
        .child(line("after"))
}

/// A line without the marks of Markdown.
fn plain(line: &str) -> String {
    let line = line.trim().trim_start_matches(['#', '>', '-', '*', ' ']);
    line.chars().filter(|it| !"*`".contains(*it)).collect()
}
