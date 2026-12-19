use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Icon, IntoPressHandler, icon, row, spacer, text};

use crate::{Look, shimmer};

/// One line for something the agent did, which may open to show more.
pub struct Step<'a> {
    pub icon: &'static Icon,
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
        let title = if self.running {
            shimmer(look, self.title, font::UI_MEDIUM).key("title")
        } else {
            let color = if self.failed { theme.error } else { theme.muted };
            text(self.title.to_owned()).key("title").font(font::UI_MEDIUM).color(color)
        };
        let detail_font = if self.code { font::CODE } else { font::UI };
        let chevron = if self.open == Some(true) { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_RIGHT };
        let line = row()
            .w_full()
            .h(size::STEP)
            .gap(8.0)
            .center_y()
            .child(
                icon(self.icon, size::ICON)
                    .color(if self.failed { theme.error } else { theme.muted })
                    .a11y_hidden(),
            )
            .child(title)
            .child(
                text(self.detail.to_owned())
                    .key("detail")
                    .font(detail_font)
                    .color(theme.muted)
                    .truncate()
                    .shrink(),
            )
            .child(spacer())
            .children(self.time.map(|it| text(it).key("time").font(font::SMALL).color(theme.muted)));
        // Times stand below one another, whether or not a step opens.
        let Some(open) = self.open else { return line.pr(size::ICON + 8.0) };
        line.hover_group()
            .child(
                icon(chevron, size::ICON)
                    .color(theme.muted)
                    .group_opacity(if open { 1.0 } else { 0.0 }, 1.0)
                    .a11y_hidden(),
            )
            .role("button")
            .label(format!("{} {}", self.title, self.detail))
            .expanded(open)
            .focusable(true)
            .cursor(Cursor::Pointer)
            .on_press(on_press)
    }
}
