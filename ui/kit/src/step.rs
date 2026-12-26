use rune::{Cursor, El, IntoPressHandler, icon, row, text};

use crate::{Dots, Look, shimmer};
use crucible_theme::{font, icons, size};

/// Between the sign of a step and its words.
const GAP: f32 = 10.0;

/// One line for something the agent did, or for several things together, which may open to show more.
pub struct Step<'a> {
    /// Which kind of work it is. Its light goes out once the step is over.
    pub does: Dots,
    pub words: &'a str,
    /// It goes on right now.
    pub running: bool,
    pub failed: bool,
    /// When it was, for whoever asks.
    pub when: Option<String>,
    /// It is brighter than the others, because it is what matters now.
    pub bright: bool,
    /// It stands among the parts of another step.
    pub inner: bool,
    /// Whether it is open; `None` if there is nothing to open.
    pub open: Option<bool>,
}

impl Step<'_> {
    /// From the edge of a step to its sign, and to what opens below it.
    pub const EDGE: f32 = 4.0;
    pub const INNER_EDGE: f32 = 4.0;

    pub fn build<M>(self, look: &Look, on_press: impl IntoPressHandler<M>) -> El {
        let theme = &look.theme;
        let (does, ink) = match (self.failed, self.running) {
            (true, _) => (Dots::Failed, theme.t.destructive),
            (_, true) => (self.does, theme.text),
            _ => (self.does, theme.muted),
        };
        let sign = if self.running && !self.failed {
            does.live(size::ICON, ink)
        } else {
            does.still(size::ICON, ink)
        };
        let words = if self.running {
            shimmer(look, self.words, font::CHAT).key("words")
        } else {
            let words = text(self.words.to_owned()).key("words").font(font::CHAT).color(if self.bright {
                theme.text.alpha(theme.text.a * 0.8)
            } else {
                theme.muted
            });
            if self.open.is_some() { words.group_color(theme.text) } else { words }
        };
        let opens = self.open.is_some();
        // What it is about is read first. That it opens is only shown where the pointer is.
        let chevron = opens.then(|| {
            let open = self.open == Some(true);
            let glyph = if open { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_RIGHT };
            icon(glyph, 12.0).key("chevron").color(theme.muted).group_opacity(f32::from(u8::from(open)), 1.0)
        });
        let when = self.when.map(|it| {
            text(it).key("when").font(font::SMALL).color(theme.muted).group_opacity(0.0, 1.0).a11y_hidden()
        });
        let line = row()
            .w_full()
            .h(if self.inner { size::STEP - 4.0 } else { size::STEP })
            .pl(if self.inner { Self::INNER_EDGE } else { Self::EDGE })
            .pr(8.0)
            .gap(GAP)
            .center_y()
            .radius(6.0)
            .hover_group()
            .child(sign.key("sign"))
            .child(row().key("line").grow(1.0).min_w(0.0).child(words.truncate().shrink()))
            .children(when)
            .children(chevron.map(El::a11y_hidden));
        let label =
            if self.failed { look.texts.tool_failed.replace("{}", self.words) } else { self.words.into() };
        let Some(open) = self.open else { return line.label(label) };
        line.role("button")
            .label(label)
            .expanded(open)
            .focusable(true)
            .cursor(Cursor::Pointer)
            .on_press(on_press)
    }
}
