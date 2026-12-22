//! Below the field of a new thread: where the work will be done, and at the right the branch and what the agent may
//! do.

use crucible_kit::Look;
use crucible_theme::{font, size};
use rune::{Cursor, El, Icon, icon, row, spacer, text};

use crate::app::App;
use crate::modes::{mode, modes};
use crate::settings::Page;
use crate::{work_on, workspace};

/// The words go before the signs do. `width` is that of the page around it.
pub fn strip(app: &App, look: &Look, width: f32, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let room = (width - 2.0 * size::PAGE_SIDE).min(look.chat) - 2.0 * SIDE;
    let words = |said: &str| CHIP + rune::text::measure(said, &[], font::SMALL, None).0.ceil();
    let worded = room >= size::CHAT_TIGHTER;
    let server = app.elsewhere().map(|it| Some(it.address.clone()));
    let chooses = workspace::has_choice(app);
    let folder = if chooses { words(workspace::folder_words(app, look)) } else { 0.0 };
    // The branch may lose its end.
    let branch = if chooses { words(&workspace::branch_words(app, look)).min(BRANCH) } else { 0.0 };
    let mode = if worded { words(mode(app.setup().mode, texts).0) } else { ICON_ONLY };
    let rest = room - 4.0 * GAP - branch - mode;
    // What does not fit with its words keeps only its sign, the server first.
    let short = server.as_ref().is_some_and(|it| words(&app.name_of(it)) + folder > rest);
    let tight = if server.is_some() { ICON_ONLY } else { 0.0 } + folder > rest;
    let place = work_on::chosen(app, look).map(|it| words(&it.0));
    let named = |it: Option<f32>, short| it.map_or(0.0, |wide| if short { ICON_ONLY } else { wide });
    // The place of the work comes first to lose its words, as it is seldom changed.
    let server_wide = named(server.as_ref().map(|it| words(&app.name_of(it))), short);
    let small = server_wide + if tight { ICON_ONLY } else { folder } + GAP + named(place, false) > rest;
    let server = server.map(|home| {
        let name = app.name_of(&home);
        quiet(app.picture_of(&home), &name, short, look)
            .key("machine")
            .help(format!("{name}\n{}", texts.environments))
            .on_press(|app: &mut App| app.page = Some(Page::Environments))
    });
    let side = |key: &str| row().key(key.to_owned()).min_w(0.0).shrink().gap(GAP).center_y();
    row()
        .key("around")
        .w_full()
        .h(32.0)
        .px(SIDE)
        .pt(8.0)
        .gap(GAP)
        .center_y()
        .child(
            side("where")
                .children(server)
                .children(workspace::folder(app, look, tight, layer))
                .children(work_on::button(app, look, small, layer)),
        )
        .child(spacer())
        .child(
            side("how")
                .children(workspace::branch(app, look, !worded, layer))
                .child(modes(app, look, worded, layer)),
        )
}

const SIDE: f32 = 8.0;
const GAP: f32 = 4.0;
/// What a button in that line takes besides its words: room on both sides, its sign and the gap.
const CHIP: f32 = 8.0 + 12.0 + 6.0 + 8.0;
/// A button in that line with only its sign.
const ICON_ONLY: f32 = 8.0 + 12.0 + 8.0;
/// What the branch gets at least, if its name is that long.
const BRANCH: f32 = 120.0;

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
