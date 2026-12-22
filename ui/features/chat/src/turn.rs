//! What is said about a whole turn: how long it took and how it ended.

use crucible_kit::{Look, button, clock, duration, shimmer};
use crucible_proto::{COMPACTS_IDLE, Item, ItemId, ItemKind, Time, Turn, TurnId, TurnState};
use crucible_theme::{font, icons, size};
use rune::{Color, Cursor, El, Icon, col, el, icon, row, spacer, text};

use crate::view::Rows;

impl<S: 'static> Rows<'_, S> {
    fn turn(&self, id: TurnId) -> Option<&Turn> {
        self.chat.conversation.as_ref()?.1.turns.iter().find(|it| it.id == id)
    }

    /// Opens what a turn did, as a whole or from a message on that came in between.
    pub(crate) fn worked(&self, key: String, turn: TurnId, after: Option<ItemId>) -> El {
        let open = self.chat.is_open(&key, false);
        let (theme, write) = (&self.look.theme, self.access.write);
        let said = self.worked_for(turn, after);
        let chevron = if open { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_RIGHT };
        let when = after.map_or_else(|| self.turn(turn).and_then(|it| it.ended), |_| None);
        let when = when.map(|it| self.time(it).group_opacity(0.0, 1.0).a11y_hidden());
        self.about(&said, open)
            .hover_group()
            .role("button")
            .label(said.clone())
            .expanded(open)
            .focusable(true)
            .cursor(Cursor::Pointer)
            .child(icon(chevron, 14.0).key("chevron").color(theme.muted).a11y_hidden())
            .child(spacer())
            .children(when)
            .on_press(move |state: &mut S| write(state).toggle(&key, false))
    }

    fn worked_for(&self, id: TurnId, after: Option<ItemId>) -> String {
        let texts = self.look.texts;
        let turn = self.turn(id);
        let ended = turn.and_then(|it| it.ended);
        let took = |from: Option<Time>, to: Option<Time>| {
            Some(to?.saturating_sub(from?)).filter(|it| *it > 0).map(|it| duration(texts, it))
        };
        let said = |took: Option<String>, with: &str, without: &str| {
            took.map_or_else(|| without.to_owned(), |it| with.replace("{}", &it))
        };
        if let Some(after) = after {
            let is_next =
                |it: &&Item| it.turn == id && it.id > after && matches!(it.kind, ItemKind::User { .. });
            let next = self.chat.items().iter().find(is_next).and_then(|it| it.id.made());
            return said(took(after.made(), next.or(ended)), texts.went_on_for, texts.went_on);
        }
        let took = took(turn.map(|it| it.started), ended);
        match turn.map(|it| it.state) {
            Some(TurnState::Stopped) => said(took, texts.you_stopped_after, texts.you_stopped),
            _ => said(took, texts.worked_for, texts.worked),
        }
    }

    /// How long the turn under way has lasted.
    pub(crate) fn since(&self, id: TurnId) -> El {
        let started = self.turn(id).map_or(self.now, |it| it.started);
        // Whole seconds, so that it does not jitter.
        let took = (self.now.saturating_sub(started) / 1000).max(1) * 1000;
        self.about(&self.look.texts.working_for.replace("{}", &duration(self.look.texts, took)), false)
            .h(37.0)
    }

    /// A line above what a turn did.
    fn about(&self, said: &str, bright: bool) -> El {
        let theme = &self.look.theme;
        let line = theme.t.border;
        let words = text(said.to_owned()).key("words").font(font::CHAT).color(if bright {
            theme.text
        } else {
            theme.muted
        });
        row()
            .w_full()
            .h(35.75)
            .pt(4.0)
            .pb(8.0)
            .px(4.0)
            .gap(4.0)
            .center_y()
            .border_sides([0.0, 0.0, 1.0, 0.0], line.alpha(line.a * 0.6))
            .child(words.group_color(theme.text))
    }

    pub(crate) fn working(&self) -> El {
        let words = shimmer(self.look, self.look.texts.thinking, font::CHAT);
        let sign = icon(&icons::BRAIN, size::ICON).color(self.look.theme.muted.alpha(0.7)).a11y_hidden();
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
            _ => self.line(None, &self.worked_for(id, None)),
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
    across(&icons::MONITOR_UP, said, t.muted_foreground, t.border.alpha(t.border.a * 0.7)).key("moved")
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
