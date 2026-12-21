//! Below the field of a new thread: where the work will be done, and at the right the computer, the branch and what
//! the agent may do.

use crucible_kit::Look;
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Icon, icon, row, spacer, text};

use crate::app::App;
use crate::modes::{mode, modes};
use crate::project;
use crate::settings::Page;

/// The words go before the signs do. `width` is that of the page around it.
pub fn strip(app: &App, look: &Look, width: f32, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let width = (width - 2.0 * size::PAGE_SIDE).min(look.chat);
    let machine = match app.elsewhere() {
        Some(other) => other.address.to_string(),
        None => texts.this_machine.to_owned(),
    };
    // What does not fit with its words keeps only its sign, the computer first, then the branch.
    let words = |said: &str| CHIP + rune::text::measure(said, &[], font::SMALL, None).0.ceil();
    let worded = width >= size::CHAT_TIGHTER;
    let mode_room = if worded { words(mode(app.setup().mode, texts).0) } else { ICON_ONLY };
    // A little to spare, since the words are measured before the line is laid out.
    let room = width - 16.0 - 8.0 - 4.0 - 16.0 - mode_room - PROJECT;
    let place = project::place_words(app, look);
    let short = words(&machine) + place > room;
    let tight = ICON_ONLY + place > room;
    let glyph = if app.elsewhere().is_some() { &icons::SERVER } else { &icons::DEVICE_DESKTOP };
    let machine = quiet(glyph, &machine, short, look)
        .key("machine")
        .help(format!("{machine}\n{}", texts.environments))
        .on_press(|app: &mut App| app.page = Some(Page::Environments));
    let (folder, branch) = project::place(app, look, tight, layer);
    let side = |key: &str| row().key(key.to_owned()).min_w(0.0).gap(4.0).center_y();
    row()
        .key("around")
        .w_full()
        .h(32.0)
        .px(8.0)
        .pt(8.0)
        .gap(8.0)
        .center_y()
        .child(side("where").shrink().children(folder))
        .child(spacer())
        .child(side("how").shrink().child(machine).children(branch).child(modes(app, look, worded, layer)))
}

/// What a button in that line takes besides its words: room on both sides, its sign and the gap.
const CHIP: f32 = 8.0 + 14.0 + 6.0 + 8.0;
/// A button in that line with only its sign.
const ICON_ONLY: f32 = 8.0 + 14.0 + 8.0;
/// What the project's name gets at least.
const PROJECT: f32 = 120.0;

/// A button in that line. `short` leaves out its words, which it then says on hover.
pub fn quiet(glyph: &'static Icon, said: &str, short: bool, look: &Look) -> El {
    let t = &look.theme.t;
    row()
        .h(size::TARGET)
        .px(8.0)
        .gap(6.0)
        .min_w(0.0)
        .shrink()
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .hover_group()
        .hover_fill(t.accent)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(said.to_owned())
        .focusable(true)
        .child(
            icon(glyph, 12.0).key("sign").color(t.muted_foreground).group_color(t.foreground).a11y_hidden(),
        )
        .children((!short).then(|| {
            text(said.to_owned())
                .key("said")
                .font(font::SMALL)
                .color(t.muted_foreground)
                .group_color(t.foreground)
                .truncate()
                .shrink()
        }))
}
