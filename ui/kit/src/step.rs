use rune::{Cursor, El, IntoPressHandler, icon, row, text};

use crate::{Look, shimmer};
use crucible_theme::{font, icons, size};

/// Between the words of a step and what stands behind them.
const GAP: f32 = 10.0;

/// One line for something the agent did, or for several things together, which may open to show more. It has no sign:
/// its words say what it is, and light goes through them while it runs.
pub struct Step<'a> {
    pub words: &'a str,
    /// It goes on right now.
    pub running: bool,
    /// What is said behind the words if it failed.
    pub failed: Option<String>,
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
    /// From the edge of a step to its words, and to what opens below it.
    pub const EDGE: f32 = 4.0;
    pub const INNER_EDGE: f32 = 4.0;

    pub fn build<M>(self, look: &Look, on_press: impl IntoPressHandler<M>) -> El {
        let theme = &look.theme;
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
        let label = match &self.failed {
            Some(_) => look.texts.tool_failed.replace("{}", self.words),
            None => self.words.into(),
        };
        let failed = self.failed.map(|it| {
            text(it).key("failed").font(font::SMALL).color(theme.t.destructive_foreground).a11y_hidden()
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
            .child(
                row()
                    .key("line")
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(GAP)
                    .center_y()
                    .child(words.truncate().shrink())
                    .children(failed),
            )
            .children(when)
            .children(chevron.map(El::a11y_hidden));
        let Some(open) = self.open else { return line.label(label) };
        line.role("button")
            .label(label)
            .expanded(open)
            .focusable(true)
            .cursor(Cursor::Pointer)
            .on_press(on_press)
    }
}
