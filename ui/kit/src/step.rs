use crucible_theme::{font, icons, size};
use rune::{Cursor, El, IntoPressHandler, icon, row, spacer, text};

use crate::{Look, shimmer, working};

/// One line for something the agent did, which may open to show more. It reads like a sentence, and only what
/// works or failed has a symbol.
pub struct Step<'a> {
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
                shimmer(look, self.title, font::UI).key("title")
            } else {
                text(self.title.to_owned()).key("title").font(font::UI).color(color)
            }
        });
        let detail_font = if self.code { font::CODE } else { font::UI };
        let chevron = if self.open == Some(true) { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_RIGHT };
        let line = row()
            .w_full()
            .h(size::STEP)
            .gap(8.0)
            .center_y()
            .hover_group()
            .children(self.running.then(|| working(look, theme.accent).key("sign")))
            .children(
                self.failed
                    .then(|| icon(&icons::ALERT_CIRCLE, size::ICON).key("sign").color(color).a11y_hidden()),
            )
            .children(title)
            .child(
                text(self.detail.to_owned()).key("detail").font(detail_font).color(color).truncate().shrink(),
            )
            .child(spacer())
            .children(self.time.map(|it| {
                // How long it took is for whoever asks.
                let rest = if self.running { 1.0 } else { 0.0 };
                text(it).key("time").font(font::SMALL).color(theme.muted).group_opacity(rest, 1.0)
            }));
        // Times stand below one another, whether or not a step opens.
        let failed = if self.failed { look.texts.status_failed } else { "" };
        let label = [failed, self.title, self.detail].map(str::trim).join(" ").trim().to_owned();
        let Some(open) = self.open else { return line.pr(size::ICON + 8.0) };
        line.child(
            icon(chevron, size::ICON)
                .color(theme.muted)
                .group_opacity(if open { 1.0 } else { 0.0 }, 1.0)
                .a11y_hidden(),
        )
        .role("button")
        .label(label)
        .expanded(open)
        .focusable(true)
        .cursor(Cursor::Pointer)
        .on_press(on_press)
    }
}
