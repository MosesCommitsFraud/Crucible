//! Below the field: where the work is done, and at the right the branch. In a new thread also what the agent may do.

use crucible_chat::GUTTER;
use crucible_kit::Look;
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Icon, Tx, el, icon, row, spacer, text};

use crate::app::App;
use crate::modes::{mode, modes};
use crate::others::Thing;
use crate::settings::Page;
use crate::{run_on, work_on, workspace};

/// Whether it stands there: always in a new thread, later only if the user wants that.
fn stays(app: &App) -> bool {
    let Some(thread) = app.thread() else { return app.open.is_none() };
    let known = thread.branch.is_some() || app.repository_in_front().is_some() || app.elsewhere().is_some();
    app.settings.keeps_context && thread.project.is_some() && known
}

/// The words go before the signs do. `width` is that of the page around it.
pub fn strip(app: &App, look: &Look, width: f32, layer: &mut Vec<El>) -> Option<El> {
    if !stays(app) {
        return None;
    }
    let texts = look.texts;
    let side = if app.open.is_some() { GUTTER } else { size::PAGE_SIDE };
    let room = (width - 2.0 * side).min(look.chat) - 2.0 * SIDE;
    let words = |said: &str| CHIP + rune::text::measure(said, &[], font::SMALL, None).0.ceil();
    let worded = room >= size::CHAT_TIGHTER;
    let chosen = app.project().filter(|_| !run_on::places(app).is_empty());
    let chosen = chosen.map(|it| app.home_of(Thing::Project(it)));
    let chooses_server = chosen.is_some();
    let server = chosen.or_else(|| app.elsewhere().map(|it| Some(it.address.clone())));
    let chooses = workspace::has_choice(app);
    let folder = if chooses { words(&workspace::folder_words(app, look)) } else { 0.0 };
    // The branch may lose its end.
    let branch = if chooses { words(&workspace::branch_words(app, look)).min(BRANCH) } else { 0.0 };
    let mode = match app.open {
        Some(_) => 0.0,
        None if worded => words(mode(app.setup().mode, texts).0),
        None => ICON_ONLY,
    };
    let rest = room - 4.0 * GAP - branch - mode;
    // What does not fit with its words keeps only its sign, the server first.
    let short = server.as_ref().is_some_and(|it| words(&app.name_of(it)) + folder > rest);
    let tight = if server.is_some() { ICON_ONLY } else { 0.0 } + folder > rest;
    let place = work_on::chosen(app, look).map(|it| words(&it.0));
    let named = |it: Option<f32>, short| it.map_or(0.0, |wide| if short { ICON_ONLY } else { wide });
    // The place of the work comes first to lose its words, as it is seldom changed.
    let server_wide = named(server.as_ref().map(|it| words(&app.name_of(it))), short);
    let small = server_wide + if tight { ICON_ONLY } else { folder } + GAP + named(place, false) > rest;
    let run_on = run_on::button(app, look, short, layer);
    // What cannot be chosen is still said, and leads to what can be set about it.
    let server = server.filter(|_| !chooses_server).map(|home| {
        let name = app.name_of(&home);
        quiet(app.picture_of(&home), &name, short, look)
            .key("machine")
            .help(format!("{name}\n{}", texts.environments))
            .on_press(|app: &mut App| app.page = Some(Page::Environments))
    });
    let side = |key: &str| row().key(key.to_owned()).min_w(0.0).shrink().gap(GAP).center_y();
    let modes = app.open.is_none().then(|| modes(app, look, worded, layer));
    let line = row()
        .key("around")
        .w_full()
        .h(32.0)
        .px(SIDE)
        .pt(8.0)
        .gap(GAP)
        .center_y()
        .child(
            side("where")
                .children(run_on)
                .children(server)
                .children((chooses_server && chooses).then(|| rule(look)))
                .children(workspace::folder(app, look, tight, layer))
                .children(work_on::button(app, look, small, layer)),
        )
        .child(spacer())
        .child(side("how").children(workspace::branch(app, look, !worded, layer)).children(modes));
    Some(line)
}

/// Between the computer and the folder on it.
fn rule(look: &Look) -> El {
    el().key("rule").w(1.0).h(14.0).fill(look.theme.t.border).a11y_hidden()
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

/// The same for what is as it is.
pub fn fixed(glyph: &'static Icon, said: &str, short: bool, look: &Look) -> El {
    let t = &look.theme.t;
    row()
        .h(size::TARGET)
        .px(8.0)
        .gap(6.0)
        .min_w(0.0)
        .shrink()
        .center_y()
        .role("group")
        .label(said.to_owned())
        .child(icon(glyph, 12.0).key("sign").color(t.muted_foreground).a11y_hidden())
        .children((!short).then(|| {
            let words = text(said.to_owned()).key("said").font(font::SMALL).color(t.muted_foreground);
            words.truncate().shrink()
        }))
}

/// The branch of a thread with a worktree of its own.
pub fn own_branch(branch: &str, short: bool, look: &Look) -> El {
    let name = branch.to_owned();
    quiet(&icons::GIT_BRANCH, branch, short, look)
        .key("own-branch")
        .label(look.texts.branch_is.replacen("{}", branch, 1))
        .help(format!("{branch}\n{}", look.texts.copy_branch))
        .on_press(move |_: &mut App, tx: &mut Tx| tx.copy(name.clone()))
}
