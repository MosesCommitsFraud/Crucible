//! Below the field: where the work is done, and at the right which model does it and what it may do.

use crucible_kit::Look;
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Icon, Tx, el, icon, row, spacer, text};

use crate::app::App;
use crate::environments::balance::Spread;
use crate::modes::{mode, modes};
use crate::picker::picker;
use crate::settings::Page;
use crate::{picker, run_on, work_on, workspace};

/// The words go before the signs do. `wide` is how wide the field above it is.
pub fn strip(app: &App, look: &Look, wide: f32, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let room = wide - 2.0 * SIDE;
    let words = |said: &str| CHIP + rune::text::measure(said, &[], font::SMALL, None).0.ceil();
    let chosen = run_on::chosen(app, texts).map(|it| it.1);
    let chooses_server = chosen.is_some();
    let server = app.elsewhere().filter(|_| !chooses_server).map(|it| Some(it.address.clone()));
    let named_server = chosen.or_else(|| server.as_ref().map(|it| app.name_of(it)));
    let chooses = workspace::has_choice(app);
    // Its sign and the name of the branch say where, as one.
    let folder = if chooses { ICON_ONLY } else { 0.0 };
    // The branch may lose its end.
    let named = |said: String| words(&said) - CHIP + BESIDE + 8.0 - GAP;
    let branch = if chooses { named(workspace::branch_words(app, look)).min(BRANCH) } else { 0.0 };
    let mode = words(mode(app.setup().mode, texts).0);
    let how = |worded| picker::wide(app, look, worded) + if worded { mode } else { ICON_ONLY };
    // The effort and what the agent may do have signs that say as much, so their words go before the branch does.
    let least = if chooses { ICON_ONLY } else { 0.0 } + branch.min(BRANCH) + 6.0 * GAP;
    let worded = room >= size::CHAT_TIGHTER && how(true) + least <= room;
    let rest = room - 5.0 * GAP - branch - how(worded);
    // What does not fit with its words keeps only its sign, the server first.
    let both = named_server.as_ref().map_or(0.0, |it| words(it)) + folder > rest;
    // Unless Crucible chooses the server, as that says how it goes.
    let tells = chooses_server && app.environments.spread != Spread::No;
    let short =
        named_server.as_ref().is_some_and(|it| if tells { words(it) + ICON_ONLY > rest } else { both });
    let place = work_on::chosen(app, look).map(|it| words(&it.0));
    let named = |it: Option<f32>, short| it.map_or(0.0, |wide| if short { ICON_ONLY } else { wide });
    // The place of the work comes first to lose its words, as it is seldom changed.
    let server_wide = named(named_server.as_deref().map(words), short);
    let before = server_wide + folder + GAP;
    let small = before + named(place, false) > rest;
    // The branch gets all that the others leave.
    let left = (rest + branch - before - named(place, small)).max(BRANCH);
    let run_on = run_on::button(app, look, short, layer);
    // What cannot be chosen is still said, and leads to what can be set about it.
    let server = server.map(|home| {
        let name = app.name_of(&home);
        quiet(app.picture_of(&home), &name, short, look)
            .key("machine")
            .help(format!("{name}\n{}", texts.environments))
            .on_press(|app: &mut App| app.page = Some(Page::Environments))
    });
    let side = |key: &str| row().key(key.to_owned()).min_w(0.0).shrink().gap(GAP).center_y();
    let place = side("where")
        .children(run_on)
        .children(server)
        .children((chooses_server && chooses).then(|| rule(look)))
        .children(work_on::button(app, look, small, layer))
        .children(workspace::folder(app, look, layer))
        .children(workspace::branch(app, look, room < TIGHTEST, layer).map(|it| it.max_w(left)));
    let how = side("how").children(picker(app, look, worded, layer)).child(modes(app, look, worded, layer));
    let line = row().key("around").w_full().h(HIGH).px(SIDE).gap(GAP).center_y();
    line.child(place).child(spacer()).child(how)
}

/// How high it is.
const HIGH: f32 = 35.0;
/// Below this, the branch has no room for its name.
const TIGHTEST: f32 = 380.0;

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
/// Between the sign of the folder and the branch in it.
const BESIDE: f32 = 2.0;
/// What the branch gets at least, if its name is that long.
const BRANCH: f32 = 120.0;

/// A button in that line. `short` leaves out its words, which it then says on hover.
pub fn quiet(glyph: impl Into<Option<&'static Icon>>, said: &str, short: bool, look: &Look) -> El {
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
        .hover_fill(look.theme.calm.rest)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(said.to_owned())
        .focusable(true)
        .children(glyph.into().map(|glyph| {
            icon(glyph, 12.0).key("sign").color(t.muted_foreground).group_color(t.foreground).a11y_hidden()
        }))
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
pub fn fixed(glyph: impl Into<Option<&'static Icon>>, said: &str, short: bool, look: &Look) -> El {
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
        .children(
            glyph.into().map(|glyph| icon(glyph, 12.0).key("sign").color(t.muted_foreground).a11y_hidden()),
        )
        .children((!short).then(|| {
            let words = text(said.to_owned()).key("said").font(font::SMALL).color(t.muted_foreground);
            words.truncate().shrink()
        }))
}

/// A branch right behind the folder it is in, whose sign is enough for both. Where there is no room for its name it
/// has one of its own.
pub fn beside(
    said: &str,
    short: bool,
    look: &Look,
    looks: fn(Option<&'static Icon>, &str, bool, &Look) -> El,
) -> El {
    match short {
        true => looks(Some(&icons::GIT_BRANCH), said, true, look),
        false => looks(None, said, false, look).pl(BESIDE).ml(-GAP),
    }
}

/// The branch of a thread with a worktree of its own.
pub fn own_branch(branch: &str, short: bool, look: &Look) -> El {
    let name = branch.to_owned();
    beside(branch, short, look, quiet)
        .key("own-branch")
        .label(look.texts.branch_is.replacen("{}", branch, 1))
        .help(format!("{branch}\n{}", look.texts.copy_branch))
        .on_press(move |_: &mut App, tx: &mut Tx| tx.copy(name.clone()))
}
