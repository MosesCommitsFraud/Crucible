use rune::{Cursor, El, Icon, IntoPressHandler, icon, row, spacer, text};

use crate::{Look, shimmer};
use crucible_theme::{font, icons, size};

/// One line for something the agent did, which may open to show more. It reads like a sentence.
pub struct Step<'a> {
    /// Only in a list of steps, where it tells them apart.
    pub glyph: Option<&'static Icon>,
    /// What it is, unless the detail says enough.
    pub title: &'a str,
    pub detail: &'a str,
    /// The detail is code, such as a command.
    pub code: bool,
    pub running: bool,
    pub failed: bool,
    /// How long it took, or has taken so far.
    pub time: Option<String>,
    /// Whether it is open; `None` if there is nothing to open.
    pub open: Option<bool>,
}

impl Step<'_> {
    pub fn build<M>(self, look: &Look, on_press: impl IntoPressHandler<M>) -> El {
        let theme = &look.theme;
        let color = if self.failed { theme.error } else { theme.muted };
        let title = (!self.title.is_empty()).then(|| {
            if self.running {
                shimmer(look, self.title, font::CHAT).key("title")
            } else {
                // In a list it stands out from what it was done to.
                let color = if self.glyph.is_some() && !self.failed { theme.text } else { color };
                text(self.title.to_owned()).key("title").font(font::CHAT).color(color)
            }
        });
        let detail = (!self.detail.is_empty()).then(|| {
            let font = if self.code { font::CODE } else { font::CHAT };
            text(self.detail.to_owned()).key("detail").font(font).color(theme.muted).truncate().shrink()
        });
        let (glyph, opens) = (self.glyph, self.open.is_some());
        let glyph = glyph.map(|it| icon(it, size::ICON).key("sign").color(color).a11y_hidden());
        let chevron = if self.open == Some(true) { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_RIGHT };
        // It belongs to the words, so it does not stand at the far end.
        let chevron = opens.then(|| {
            let rest = if self.open == Some(true) { 1.0 } else { 0.0 };
            icon(chevron, 14.0).key("chevron").color(theme.muted).group_opacity(rest, 1.0).a11y_hidden()
        });
        let line = row()
            .w_full()
            .h(size::STEP)
            .gap(7.0)
            .center_y()
            .hover_group()
            .children(glyph)
            .children(title)
            .children(detail)
            .children(chevron)
            .child(spacer())
            .children(self.time.map(|it| {
                // How long it took is for whoever asks.
                let rest = if self.running { 1.0 } else { 0.0 };
                text(it).key("time").font(font::SMALL).color(theme.muted).group_opacity(rest, 1.0)
            }));
        let failed = if self.failed { look.texts.status_failed } else { "" };
        let label = [failed, self.title, self.detail].map(str::trim).join(" ").trim().to_owned();
        let Some(open) = self.open else { return line };
        line.role("button")
            .label(label)
            .expanded(open)
            .focusable(true)
            .cursor(Cursor::Pointer)
            .on_press(on_press)
    }
}
