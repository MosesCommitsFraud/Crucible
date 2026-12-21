//! The line below the card that says which keys do what is most likely wanted next.

use crucible_kit::{Look, keycaps};
use crucible_theme::{font, size};
use rune::{El, row, text};

use crate::app::App;
use crate::shortcuts::Shortcut;

/// The keys for what is in front of the user, most wanted first. The palette is always there, as it leads to
/// everything else.
pub fn wanted(app: &App) -> Vec<Shortcut> {
    if app.page.is_some() {
        return vec![Shortcut::Palette];
    }
    if app.open.is_some() && app.asked().is_some() {
        return vec![Shortcut::Allow, Shortcut::Deny, Shortcut::Palette];
    }
    if app.open.is_some() {
        return vec![Shortcut::Changes, Shortcut::Terminal, Shortcut::Palette];
    }
    vec![Shortcut::NewThread, Shortcut::Palette]
}

fn name(of: Shortcut, look: &Look) -> &'static str {
    let texts = look.texts;
    match of {
        Shortcut::Allow => texts.allow,
        Shortcut::Deny => texts.deny,
        Shortcut::Changes => texts.changes,
        Shortcut::Terminal => texts.terminal,
        Shortcut::NewThread => texts.new_thread,
        _ => texts.hint_palette,
    }
}

/// On the frame, below the card. A key the user took away is not named. Screen readers find the keys in the
/// settings and in the palette, so the line says nothing to them.
pub fn bar(app: &App, look: &Look) -> El {
    let hints = wanted(app).into_iter().filter_map(|of| {
        let caps = app.shortcuts.keycaps(of, look.texts)?;
        Some(
            row()
                .key(format!("{of:?}"))
                .gap(6.0)
                .center_y()
                .child(keycaps(look, &caps))
                .child(text(name(of, look)).font(font::SMALL).color(look.theme.frame_muted)),
        )
    });
    row()
        .key("hints")
        .w_full()
        .h(size::HINTS)
        .px(12.0)
        .gap(16.0)
        .center_y()
        // Without room for all, the least wanted at the left give way, and searching stays.
        .justify_end()
        .clip_x()
        .a11y_hidden()
        .children(hints)
}
