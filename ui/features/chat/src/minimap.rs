//! The user's messages as marks at the side of the conversation. They show where in it one is and lead there.

use std::ops::Range;

use crucible_kit::{Button, KeepsFocus, Kind, Look, Size};
use crucible_proto::{ItemId, ItemKind, with_key_names, without_quotes, without_sender};
use crucible_theme::{font, icons, size};
use rune::{Cursor, Curve, El, Key, KeyEvent, Shadow, Tx, col, el, row, text};

use crate::rows::Row;
use crate::table::bare;
use crate::{Access, Chat};

/// From this much room beside the conversation on, the marks are always there, and otherwise only under the pointer.
const ALWAYS: f32 = 48.0;
/// From the edge of the conversation. The words begin well after the longest mark.
const LEFT: f32 = 14.0;
const WIDEST: f32 = 40.0;
/// With less room beside the marks than this, there are no buttons above and below them.
const REACH: f32 = 14.0;
/// Between two marks where there is room, and where there is none before several share one.
const APART: f32 = 9.0;
const CLOSEST: f32 = 5.0;
/// What stays above a message that is gone to.
const ABOVE: f32 = 24.0;
/// What the marks leave free of the window above and below them.
const FREE: f32 = 118.0;
const MARK: [f32; 2] = [28.0, 1.5];
/// How wide a mark is by how far it is from the pointer.
const BULGE: [f32; 4] = [1.0, 0.75, 0.55, 0.45];
/// The same of one whose message is in sight, at least.
const SEEN: f32 = 0.75;
const SWELL: Curve = Curve::ease_in_out(0.15);

/// What the marks know of the conversation as it is drawn.
#[derive(Default)]
pub(crate) struct Marks {
    /// The rows that are in sight.
    seen: Range<usize>,
    /// The message under the pointer, or the one the keyboard is at.
    pointed: Option<usize>,
    /// How high the marks are together.
    high: f32,
}

/// Where the marks are, and how wide what reacts to the pointer is.
fn place(side: f32) -> (f32, f32) {
    if side < LEFT + REACH { (0.0, side.clamp(0.0, 8.0)) } else { (LEFT, (side - LEFT).min(WIDEST)) }
}

/// How many marks there is room for.
fn room(messages: usize, high: f32) -> usize {
    if high <= 0.0 { messages } else { messages.min((high / CLOSEST) as usize + 1).max(2) }
}

/// The mark that stands for a message.
fn mark_of(message: usize, messages: usize, marks: usize) -> usize {
    if marks >= messages {
        return message;
    }
    (message as f32 / (messages - 1) as f32 * (marks - 1) as f32).round() as usize
}

/// The message at a height.
fn message_at(y: f32, high: f32, messages: usize) -> usize {
    ((y / high.max(1.0)).clamp(0.0, 1.0) * (messages - 1) as f32).round() as usize
}

/// The first message in sight, or the one above it.
fn current(rows: &[usize], seen: &Range<usize>) -> Option<usize> {
    let next = rows.partition_point(|it| *it < seen.start);
    if rows.get(next).is_some_and(|it| seen.contains(it)) { Some(next) } else { next.checked_sub(1) }
}

impl Chat {
    /// The rows with what the user wrote.
    fn mine(&self) -> Vec<(ItemId, usize)> {
        let rows = self.rows.iter().enumerate();
        rows.filter_map(|(at, row)| match row {
            Row::User(item) => Some((*item, at)),
            _ => None,
        })
        .collect()
    }

    /// Takes in which rows are in sight. Returns whether that is new.
    pub(crate) fn sees(&mut self, rows: Range<usize>) -> bool {
        let new = self.marks.seen != rows;
        self.marks.seen = rows;
        new
    }

    fn here(&self) -> Option<usize> {
        current(&self.mine().iter().map(|it| it.1).collect::<Vec<_>>(), &self.marks.seen)
    }

    /// Goes to the message that is pointed at, or stays with the current one.
    fn go_to_mark(&mut self, tx: &mut Tx) {
        let at = self.marks.pointed.or(self.here()).unwrap_or(0);
        self.go_to(at, tx);
    }

    fn go_to(&self, message: usize, tx: &mut Tx) {
        if let Some((item, _)) = self.mine().get(message) {
            tx.scroll_key_to(format!("{}/{item}", self.place()), ABOVE);
        }
    }

    fn mark_key(&mut self, key: &KeyEvent) -> bool {
        let last = self.mine().len().saturating_sub(1);
        let at = self.marks.pointed.or(self.here()).unwrap_or(0);
        let next = match key.key {
            Key::Up => Some(at.saturating_sub(1)),
            Key::Down => Some((at + 1).min(last)),
            Key::Home => Some(0),
            Key::End => Some(last),
            Key::Escape if self.marks.pointed.is_some() => None,
            _ => return false,
        };
        self.marks.pointed = next;
        true
    }

    /// What the user wrote and what was answered in the end.
    fn told(&self, message: usize) -> Option<(String, Option<&str>)> {
        let mine = self.mine();
        let (item, row) = *mine.get(message)?;
        let ItemKind::User { text, .. } = &self.item(item)?.kind else { return None };
        let end = mine.get(message + 1).map_or(self.rows.len(), |it| it.1);
        let answer = self.rows[row..end].iter().rev().find_map(|it| match it {
            Row::Answer(id) => match &self.item(*id)?.kind {
                ItemKind::Text { text } if !text.trim().is_empty() => Some(text.as_str()),
                _ => None,
            },
            _ => None,
        });
        Some((with_key_names(&without_quotes(without_sender(text))), answer))
    }
}

/// The marks beside a conversation of `width` points, for the area under the top bar.
pub fn minimap<S: 'static>(chat: &Chat, look: &Look, width: f32, access: Access<S>) -> Option<El> {
    let mine = chat.mine();
    if mine.len() < 2 {
        return None;
    }
    let (t, texts, write) = (&look.theme.t, look.texts, access.write);
    let side = ((width - look.chat) / 2.0).max(crate::GUTTER);
    let (left, wide) = place(side);
    let count = mine.len();
    let natural = (count - 1) as f32 * APART;
    let high = if chat.marks.high > 0.0 { chat.marks.high } else { natural };
    let marks = room(count, high);
    let pointed = chat.marks.pointed.filter(|it| *it < count);
    let under = pointed.map(|it| mark_of(it, count, marks));
    let here = chat.here();
    let seen = |message: usize| {
        let next = mine.get(message + 1).map_or(usize::MAX, |it| it.1);
        mine[message].1 < chat.marks.seen.end && next > chat.marks.seen.start
    };
    let shown = |mark: usize| {
        let away = under.map_or(BULGE.len(), |it| it.abs_diff(mark));
        let share = BULGE[away.min(BULGE.len() - 1)];
        let is_seen = (0..count).any(|it| mark_of(it, count, marks) == mark && seen(it));
        let y = mark as f32 / (marks - 1) as f32 * high - MARK[1] / 2.0;
        let share = if is_seen { share.max(SEEN) } else { share };
        let ink = if is_seen || away == 0 { t.foreground.alpha(0.85) } else { t.muted_foreground.alpha(0.5) };
        el().key(format!("mark-{mark}"))
            .absolute(0.0, y)
            .h(MARK[1])
            .animated_width(MARK[0] * share, SWELL)
            .radius(MARK[1] / 2.0)
            .fill(ink)
    };
    let told = pointed.and_then(|it| Some((it, chat.told(it)?)));
    let said = told.as_ref().map_or(texts.user_message, |it| it.1.0.as_str());
    // Few marks are lower than what a finger or an unsteady hand hits.
    let over = ((size::TARGET - high) / 2.0).max(4.0);
    let strip = el()
        .key("turns")
        .absolute(0.0, -over)
        .w(wide)
        .h(high + 2.0 * over)
        .role("button")
        .label(texts.go_to_message.replace("{}", said))
        .focusable(true)
        .keeps_focus()
        .cursor(Cursor::Pointer)
        .on_key(move |state: &mut S, key: &KeyEvent, _: &mut Tx| write(state).mark_key(key))
        .on_pointer_move_local(move |state: &mut S, at, _: &mut Tx| {
            write(state).marks.pointed = Some(message_at(at.y - over, at.h - 2.0 * over, count));
        })
        .on_hover_change(move |state: &mut S, inside, _: &mut Tx| {
            if !inside {
                write(state).marks.pointed = None;
            }
        })
        .on_press(move |state: &mut S, tx: &mut Tx| write(state).go_to_mark(tx));
    let button = |key: &'static str, glyph, name, to: Option<usize>, y| {
        let button = Button::sign(glyph, name).kind(Kind::GhostMuted).size(Size::Xs).sign_size(size::ICON);
        let button = button.help(name).enabled(to.is_some());
        let button = button.build(look, move |state: &mut S, tx: &mut Tx| {
            if let Some(to) = to {
                write(state).go_to(to, tx);
            }
        });
        row().key(key).absolute(-8.0, y).hover_group().child(button.group_opacity(0.0, 1.0))
    };
    let ways = (wide >= REACH).then(|| {
        let before = here.and_then(|it| it.checked_sub(1));
        let after = here.map(|it| it + 1).filter(|it| *it < count && chat.far);
        [
            button("before", &icons::CHEVRON_UP, texts.previous_turn, before, -28.0),
            button("after", &icons::CHEVRON_DOWN, texts.next_turn, after, high + 4.0),
        ]
    });
    let card = told.as_ref().map(|(message, said)| {
        let y = *message as f32 / (count - 1) as f32 * high;
        row().key("told").absolute(MARK[0] + 10.0, y).h(0.0).center_y().child(card(look, said))
    });
    let rail = col()
        .key("rail")
        .w(wide)
        .h(natural)
        .min_h(natural.min(64.0))
        .shrink()
        .children((0..marks).map(shown))
        .child(strip)
        .children(ways.into_iter().flatten())
        .children(card)
        .on_layout_tx(move |state: &mut S, [_, _, _, high], tx| {
            let marks = &mut write(state).marks;
            if std::mem::replace(&mut marks.high, high) == high {
                tx.live_only();
            }
        });
    let rail =
        if side >= ALWAYS || pointed.is_some() { rail } else { rail.hover_group().group_opacity(0.0, 1.0) };
    let place = col().key("minimap").absolute(left, 0.0).h_full().justify_center();
    Some(place.pt((FREE - look.bar).max(0.0)).pb(FREE).child(rail))
}

/// What was said there, without the marks of Markdown.
fn card(look: &Look, (said, answer): &(String, Option<&str>)) -> El {
    let t = &look.theme.t;
    let title = if said.trim().is_empty() { look.texts.user_message } else { said };
    let answer = answer.map(|it| {
        let words = plain(it);
        text(words).key("answer").font(font::UI).color(t.muted_foreground).wrap().max_lines(3).mt(4.0)
    });
    col()
        .key("card")
        .w(320.0)
        .px(12.0)
        .py(12.0)
        .radius(size::CARD_RADIUS)
        .fill(t.popover)
        .backdrop_blur(12.0)
        .border(1.0, t.border)
        .box_shadow(Shadow {
            y: 20.0,
            blur: 25.0,
            spread: -5.0,
            color: rune::Color::BLACK.alpha(0.25),
            ..Shadow::default()
        })
        .child(text(one_line(title)).key("title").font(font::UI_MEDIUM).color(t.foreground).truncate())
        .children(answer)
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// So many letters of an answer say which one is meant.
const OPENING: usize = 300;

/// The first words of an answer.
pub fn opening(answer: &str) -> String {
    plain(answer).chars().take(OPENING).collect::<String>().trim_end().to_owned()
}

/// The beginning of an answer as it reads.
fn plain(answer: &str) -> String {
    let end = answer.char_indices().nth(600).map_or(answer.len(), |it| it.0);
    let shown = rune_kit::markdown::Rendered::new(&answer[..end]);
    one_line(&bare(&shown.texts().collect::<Vec<_>>().join(" ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_marks_share_the_room_there_is() {
        assert_eq!(room(10, 72.0), 10);
        assert_eq!(room(100, 200.0), 41);
        assert_eq!(room(3, 0.0), 3);
        assert_eq!((mark_of(0, 100, 41), mark_of(99, 100, 41), mark_of(50, 100, 41)), (0, 40, 20));
        assert_eq!(
            (message_at(-3.0, 80.0, 11), message_at(41.0, 80.0, 11), message_at(90.0, 80.0, 11)),
            (0, 5, 10)
        );
        assert_eq!((place(200.0), place(50.0), place(12.0)), ((14.0, 40.0), (14.0, 36.0), (0.0, 8.0)));
    }

    #[test]
    fn the_current_message_is_the_first_in_sight() {
        let rows = [0, 4, 9];
        assert_eq!(current(&rows, &(3..6)), Some(1));
        assert_eq!(current(&rows, &(5..8)), Some(1));
        assert_eq!(current(&rows, &(0..2)), Some(0));
        assert_eq!(current(&[2], &(0..1)), None);
    }
}
