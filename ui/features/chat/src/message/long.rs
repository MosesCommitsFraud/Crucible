//! A long message of the user is folded, so that it does not push what the agent says out of sight.

use crucible_kit::{Button, Kind, Size};
use crucible_proto::ItemId;
use crucible_theme::font;
use rune::{El, col, row};

use crate::view::Rows;

/// How high it is while folded.
const FOLDED: f32 = 176.0;
/// So much of that fades out at the end.
const FADE: f32 = 28.0;
/// How wide a letter is on average, as a part of its height. Others than Latin ones are about twice as wide.
const LETTER: f32 = 0.48;

impl<S: 'static> Rows<'_, S> {
    /// `room` is how wide its words can be.
    pub(super) fn folded(&self, id: ItemId, said: &str, room: f32, shown: El) -> El {
        if height(said, room) < FOLDED * 2.0 {
            return shown;
        }
        let (key, texts, write) = (format!("long-{id}"), self.look.texts, self.access.write);
        let whole = self.chat.is_open(&key, false);
        let shown = shown.key("words");
        let shown = if whole || self.chat.found_in(id).is_some() {
            shown
        } else {
            let part = col().key("part").w_full().max_h(FOLDED).clip_rounded(0.0).child(shown);
            part.mask_fade_y(0.0, FADE / FOLDED)
        };
        let says = if whole { texts.show_less } else { texts.show_whole_message };
        let more = Button::new(says)
            .kind(Kind::GhostMuted)
            .size(Size::Xs)
            .build(self.look, move |state: &mut S| write(state).toggle(&key, false))
            .key("whole");
        col().child(shown).child(row().w_full().mt(6.0).justify_end().child(more))
    }
}

/// About how high the words are. It only decides what is long, so it needs not be exact.
fn height(said: &str, room: f32) -> f32 {
    let style = font::CHAT;
    let wide = |it: char| if (it as u32) < 0x1100 { LETTER } else { 1.0 };
    let lines = said.lines().map(|line| {
        let long: f32 = line.chars().map(wide).sum::<f32>() * style.size;
        (long / room).ceil().max(1.0)
    });
    lines.sum::<f32>() * style.line_height
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_much_text_is_long() {
        let line = font::CHAT.line_height;
        assert_eq!(height("One\n\nTwo", 500.0), 3.0 * line);
        assert!(height(&"word ".repeat(400), 500.0) > FOLDED * 2.0);
        assert!(height("界", 500.0) == line && height(&"界".repeat(60), 500.0) == 2.0 * line);
    }
}
