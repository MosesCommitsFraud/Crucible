//! What can be done with a part of an answer that is selected: writing about it, or asking about it beside the chat.

pub mod comment;

use crucible_kit::{Button, Kind, Look, Size};
use crucible_proto::{ItemId, LONGEST_QUOTE, NamedThread, Quote, ThreadId};
use crucible_theme::icons;
use rune::{Color, Cx, El, Shadow, Tx, row};

use crucible_chat::{Chat, End, Selected};

use crate::app::App;
use crate::field::chips;
use crate::toasts::Tone;

mod file;

/// Between the selection and the bar, and between the bar and the edge of the chat.
const GAP: f32 = 6.0;
const EDGE: f32 = 8.0;
/// Where the pointer is in the bar: on its first button.
const INSET: [f32; 2] = [16.0, 14.0];
/// Until it was drawn once.
const FIRST: [f32; 2] = [230.0, 38.0];

/// Which conversation the words are from, and whether that is the open thread.
fn from(app: &App) -> Option<(&Chat, bool)> {
    let shown = |it: &&Chat| it.selected().is_some();
    let main = Some(&app.chat).filter(shown).map(|it| (it, true));
    main.or_else(|| {
        Some(&app.aside.chat).filter(shown).filter(|_| app.aside().is_some()).map(|it| (it, false))
    })
}

impl App {
    /// Whether an answer is in the open conversation.
    pub fn has_answer(&self, item: ItemId) -> bool {
        self.chat.thread() == self.open && self.chat.items().iter().any(|it| it.id == item)
    }

    pub fn show_answer(&mut self, item: ItemId, tx: &mut Tx) {
        let Some(thread) = self.open.filter(|_| self.has_answer(item)) else { return };
        self.chat.seek(thread, item);
        self.chat.arrive(tx);
    }

    /// Shows a thread that a message names: a side chat beside the one it belongs to, any other in its place.
    pub fn open_named(&mut self, thread: Option<ThreadId>, tx: &mut Tx) {
        let Some(found) = thread.and_then(|it| self.state.threads.get(&it)) else {
            return self.say(self.texts(self.language.as_deref()).thread_gone.into(), None, Tone::Warning);
        };
        let (id, beside) = (found.id, self.is_side_chat(found) && found.side == self.open);
        if beside {
            self.show_aside(id);
        } else {
            self.open(id);
        }
        self.write(tx);
    }

    /// Names the side chat in the message for the thread it belongs to.
    pub fn add_side_chat(&mut self, thread: ThreadId, tx: &mut Tx) {
        let Some(found) = self.state.threads.get(&thread).filter(|it| !it.title.is_empty()) else { return };
        let named = NamedThread { thread, title: found.title.clone() }.written();
        self.add_to_draft(&(named + " "), tx);
        self.save();
    }

    fn unselect(&mut self, tx: &mut Tx) {
        self.chat.unselect();
        self.aside.chat.unselect();
        tx.clear_text_selection();
    }

    pub fn can_cite(&self) -> bool {
        let chosen = from(self).filter(|(_, main)| !main || self.question().is_none());
        chosen.and_then(|it| it.0.selected()).is_some_and(|it| it.text.len() <= LONGEST_QUOTE)
    }

    /// Puts what is selected into the message that is written in the same place.
    pub fn cite(&mut self, tx: &mut Tx) {
        if !self.can_cite() {
            return;
        }
        let Some((chat, main)) = from(self) else { return };
        let Some(quote) = chat.selected().and_then(quote) else { return };
        let written = quote.written() + " ";
        if main {
            let before = self.written_text();
            self.add_to_draft(&written, tx);
            self.comment_on_new(self.open, before, tx);
        } else if let Some(thread) = self.aside().map(|it| it.id) {
            let before = self.drafts.get(&Some(thread)).map(chips::source).unwrap_or_default();
            let apart = if before.is_empty() || before.ends_with(char::is_whitespace) { "" } else { " " };
            let edit = self.editing(format!("{before}{apart}{written}"));
            self.drafts.insert(Some(thread), edit);
            self.comment_on_new(Some(thread), before, tx);
        }
        self.save();
    }

    fn ask_about_selected(&mut self, tx: &mut Tx) {
        let Some(quote) = self.chat.selected().and_then(quote) else { return };
        self.ask_aside_about(&quote);
        self.unselect(tx);
    }
}

fn quote(it: &Selected) -> Option<Quote> {
    (it.text.len() <= LONGEST_QUOTE).then(|| Quote::new(it.item, it.text.clone()))
}

/// The bar beside the selected words.
pub fn tools(app: &App, look: &Look, cx: &Cx<App>, layer: &mut Vec<El>) {
    if app.comments_on_selected() {
        return;
    }
    let Some((chat, main)) = from(app) else { return file::tools(app, look, cx, layer) };
    // An answer to a question of the agent is given in plain words.
    let writes = !main || app.question().is_none();
    let asks = main && app.can_ask_aside();
    let Some(it) = chat.selected().filter(|_| writes || asks) else { return };
    let lines = cx.selection_rects();
    let (Some(first), Some(last)) = (lines.first(), lines.last()) else { return };
    let Some(room) = cx.layout(chat.place()) else { return };
    // Scrolled away with the words.
    if last[1] + last[3] <= room[1] || first[1] >= room[1] + room[3] {
        return;
    }
    let sized = cx.layout("cite").map_or(FIRST, |it| [it[2], it[3]]);
    let left = lines.iter().map(|it| it[0]).fold(f32::INFINITY, f32::min);
    let released = it.released.map(|end| match end {
        End::Start => [first[0], first[1] + first[3] / 2.0],
        End::End => [last[0] + last[2], last[1] + last[3] / 2.0],
    });
    let [x, y] = place(room, sized, [first[1], last[1] + last[3]], left, released);

    let texts = look.texts;
    let fits = it.text.len() <= LONGEST_QUOTE;
    let button = |glyph, name: &'static str| {
        Button::new(name).glyph(glyph).kind(Kind::Ghost).size(Size::Sm).enabled(fits)
    };
    let cite = writes.then(|| {
        let (name, says) =
            if fits { (texts.cite, texts.cite_selection) } else { (texts.cite_shorter, texts.cite_too_long) };
        let cite = button(&icons::QUOTE, name).help(says);
        cite.build(look, |app: &mut App, tx: &mut Tx| app.cite(tx)).key("words")
    });
    let ask = asks.then(|| {
        let ask = button(&icons::MESSAGES_SQUARE, texts.ask_aside);
        ask.build(look, |app: &mut App, tx: &mut Tx| app.ask_about_selected(tx)).key("aside")
    });
    layer.push(bar(look, [x, y]).children(cite).children(ask));
}

/// How round the bar is.
const BAR_ROUND: f32 = 12.0;

fn shadow(y: f32, blur: f32, spread: f32, dark: f32) -> Shadow {
    Shadow { y, blur, spread, color: Color::BLACK.alpha(dark), ..Shadow::default() }
}

fn bar(look: &Look, [x, y]: [f32; 2]) -> El {
    let t = &look.theme.t;
    row()
        .key("cite")
        .absolute(x, y)
        .role("toolbar")
        .label(look.texts.selection_actions)
        .padding(4.0)
        .gap(2.0)
        .radius(BAR_ROUND)
        .fill(t.popover)
        .border(1.0, t.foreground.alpha(0.08))
        .box_shadow(shadow(10.0, 28.0, -10.0, 0.45))
        .box_shadow(shadow(2.0, 6.0, -2.0, 0.2))
        .keeps_text_selection()
}

/// Under the pointer that let the words go, or above them, and always within the conversation.
fn place(
    room: [f32; 4],
    sized: [f32; 2],
    words: [f32; 2],
    left: f32,
    released: Option<[f32; 2]>,
) -> [f32; 2] {
    let min = [room[0] + EDGE, room[1] + EDGE];
    let max = [room[0] + room[2] - EDGE - sized[0], room[1] + room[3] - EDGE - sized[1]];
    let within = |x: f32| x.min(max[0]).max(min[0]);
    if let Some([x, y]) = released {
        let (x, on) = (x - INSET[0], y - INSET[1]);
        if x <= max[0] && (min[1]..=max[1]).contains(&on) {
            return [within(x), on];
        }
        // Not under the pointer, where another button would be.
        let below = y + GAP;
        let y = if below <= max[1] { below } else { y - GAP - sized[1] };
        return [within(x), y.min(max[1]).max(min[1])];
    }
    let above = words[0].max(room[1]) - GAP - sized[1];
    let below = words[1].min(room[1] + room[3]) + GAP;
    let y = if above >= min[1] {
        above
    } else if below <= max[1] {
        below
    } else {
        min[1]
    };
    [within(left), y]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bar_stays_within_the_chat_and_clear_of_the_words() {
        let (room, sized) = ([100.0, 50.0, 600.0, 400.0], [200.0, 38.0]);
        assert_eq!(place(room, sized, [200.0, 220.0], 150.0, None), [150.0, 156.0]);
        assert_eq!(place(room, sized, [60.0, 80.0], 150.0, None), [150.0, 86.0]);
        assert_eq!(place(room, sized, [0.0, 900.0], 150.0, None), [150.0, 58.0]);
        assert_eq!(place(room, sized, [200.0, 220.0], 150.0, Some([300.0, 210.0])), [284.0, 196.0]);
        assert_eq!(place(room, sized, [200.0, 220.0], 150.0, Some([690.0, 210.0])), [492.0, 216.0]);
    }
}
