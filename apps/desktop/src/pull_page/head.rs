//! What stands above the tabs: whose pull request it is, its name, and where it goes.

use crucible_kit::{Button, Kind, Look, Size};
use crucible_proto::{MergeAct, MergeBox, MergeState, Pull, PullDetail, PullState};
use crucible_theme::{font, icons, size};
use rune::{Color, Cursor, El, TextStyle, Tx, col, icon, row, spacer, text};
use rune_kit::{Placement, Popover};

use super::{SIDE, actions, named, small, stands, summary, who};
use crate::app::App;
use crate::desk::{Field, On, words};
use crate::overview;
use crate::pull::signs;
use crate::pull_list::filters::face;
use crate::pull_list::quick::Place;
use crate::pull_list::row::headline;
use crate::pull_list::{hints, order};

/// What the parts of the line below the name are further apart than lines of it.
const APART: f32 = 10.0;
const CODE: TextStyle = TextStyle::new(12.0, 400.0).mono().lh(16.0);

pub fn head(
    app: &App,
    pull: &Pull,
    detail: Option<&PullDetail>,
    look: &Look,
    wide: f32,
    layer: &mut Vec<El>,
) -> El {
    let above = row()
        .key("crumbs")
        .w_full()
        .h(28.0)
        .px(SIDE)
        .gap(8.0)
        .center_y()
        .child(if app.pulls.scrolled { short(pull, look) } else { crumbs(pull, look) })
        .child(spacer())
        .child(actions::actions(app, pull, detail, look, wide, layer));
    let body = if app.pulls.scrolled {
        condensed(app, pull, detail, look)
    } else {
        let editing = matches!(&app.pulls.desk.writing, Some((Field::Title, _)));
        let title = if editing {
            words::title(app, On::Pull, look.texts.pull_title, look)
        } else {
            title(pull, detail, look)
        };
        // What stands at the right says it otherwise.
        let warns = !summary::has_rail(app, wide);
        let facts = row()
            .key("facts")
            .w_full()
            .min_h(20.0)
            .gap(6.0)
            .center_y()
            .flex_wrap()
            .child(meta(app, pull, look).mr(APART))
            .children(branches(app, pull, detail.filter(|_| warns), look, layer).map(|it| it.mr(APART)))
            .child(size_of(app, pull, detail.filter(|_| warns), look));
        col().key("about").w_full().pt(8.0).px(SIDE).pb(12.0).gap(10.0).children([
            title,
            facts,
            stands::stands(app, pull, detail, look, wide),
        ])
    };
    col().key("head").w_full().child(above).child(body)
}

/// The colour of what the pull request has come to.
fn ink(pull: &Pull, look: &Look) -> Color {
    signs(pull, look).1
}

fn crumbs(pull: &Pull, look: &Look) -> El {
    let t = &look.theme.t;
    let words = |said: String, key: &str, color| {
        text(said).key(key.to_owned()).font(font::SMALL_MEDIUM).color(color).truncate().shrink()
    };
    let link = |key: &str, said: String, url: String| {
        row()
            .key(key.to_owned())
            .h(size::TARGET)
            .min_w(size::TARGET)
            .shrink()
            .gap(2.0)
            .center_y()
            .radius(size::SMALL_RADIUS)
            .cursor(Cursor::Pointer)
            .role("link")
            .label(said)
            .focusable(true)
            .focus_ring(2.0, 0.0, look.focus)
            .hover_group()
            .on_press(move |_: &mut App, tx: &mut Tx| drop(tx.open_url(&url)))
    };
    let color = ink(pull, look);
    let place = order::place(&pull.url).1.to_owned();
    let home = pull.url.split_once(place.as_str()).map(|(host, _)| format!("{host}{place}"));
    let repository = words(place.clone(), "name", t.muted_foreground).group_color(t.foreground);
    let repository = link("repository", place, home.unwrap_or_else(|| pull.url.clone())).child(repository);
    let said = look.texts.open_number.replacen("{}", &pull.number.to_string(), 1);
    let number = link("number", said, pull.url.clone())
        .child(words(format!("#{}", pull.number), "name", color))
        .child(icon(&icons::EXTERNAL_LINK, 10.0).color(color).a11y_hidden());
    row().key("where").min_w(0.0).shrink().gap(4.0).center_y().child(repository).child(number)
}

/// What stands there once the name is out of sight.
fn short(pull: &Pull, look: &Look) -> El {
    let number = text(format!("#{}", pull.number)).key("number").font(font::SMALL_MEDIUM);
    let title = headline(&pull.title, font::SMALL_MEDIUM, look).key("title");
    row()
        .key("where")
        .min_w(0.0)
        .shrink()
        .gap(6.0)
        .center_y()
        .role("heading")
        .label(named(pull))
        .child(number.color(ink(pull, look)))
        .child(title.truncate().shrink())
}

fn title(pull: &Pull, detail: Option<&PullDetail>, look: &Look) -> El {
    let name = headline(&pull.title, font::HEADLINE, look).key("name").role("heading");
    let whole = pull.title.clone();
    let edit = detail.is_some_and(|it| it.can.edit).then(|| {
        words::pencil(look, look.texts.edit_title, move |app: &mut App, tx: &mut Tx| {
            app.pulls.desk.write(Field::Title, &whole);
            tx.focus_when_shown(words::TITLE, tx.focus_visible());
        })
    });
    row()
        .key("title")
        .w_full()
        .gap(4.0)
        .items_start()
        .hover_group()
        .child(name.wrap().wrap_anywhere().selectable(true).shrink())
        .children(edit.map(|it| it.mt(2.0)))
}

fn dot(look: &Look) -> El {
    let muted = look.theme.t.muted_foreground;
    small("·", muted.alpha(muted.a * 0.5)).a11y_hidden()
}

fn meta(app: &App, pull: &Pull, look: &Look) -> El {
    let t = &look.theme.t;
    let author = who(&pull.author);
    let name = text(author.to_owned()).key("author").font(font::SMALL_MEDIUM).color(t.foreground);
    let when = look.texts.pull_updated.replacen("{}", &overview::ago(pull.updated, app.now, look.texts), 1);
    row()
        .key("meta")
        .gap(6.0)
        .center_y()
        .child(face(look, author, 16.0))
        .child(name.truncate().shrink())
        .child(dot(look))
        .child(small(when, t.muted_foreground).key("updated"))
}

/// The command that brings the branch of the pull request into a folder.
pub fn command(pull: &Pull) -> Option<String> {
    let number = pull.number;
    let of = |part: &str| pull.url.contains(part);
    if of("/-/merge_requests/") {
        Some(format!("glab mr checkout {number}"))
    } else if of("/pullrequest/") {
        Some(format!("az repos pr checkout --id {number}"))
    } else {
        of("/pull/").then(|| format!("gh pr checkout {number}"))
    }
}

/// Code that a press copies.
pub fn copied(app: &App, look: &Look, key: &str, whole: &str, said: &str, color: Color) -> El {
    let just = app.pull_copied(whole);
    let words = if just { look.texts.copied.to_owned() } else { whole.to_owned() };
    let shown = text(words).key("code").font(CODE).color(color).truncate().shrink();
    let accent = look.theme.t.accent;
    let copy = whole.to_owned();
    row()
        .key(key.to_owned())
        .h(size::TARGET)
        .my(-2.0)
        .min_w(size::TARGET)
        .px(4.0)
        .center_y()
        .radius(size::SMALL_RADIUS)
        .hover_fill(accent.alpha(accent.a * 0.45))
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{said}: {whole}"))
        .help(said.to_owned())
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
        .child(shown)
        .on_press(move |app: &mut App, tx: &mut Tx| app.copy_from_pull(copy.clone(), tx))
}

/// Where it goes, and where it comes from.
fn branches(
    app: &App,
    pull: &Pull,
    detail: Option<&PullDetail>,
    look: &Look,
    layer: &mut Vec<El>,
) -> Option<El> {
    if pull.branch.is_empty() {
        return None;
    }
    let muted = look.theme.t.muted_foreground;
    let base = text(pull.base.clone()).key("base").font(CODE).color(muted).truncate().max_w(240.0);
    let arrow = icon(&icons::ARROW_LEFT, 14.0).color(muted.alpha(muted.a * 0.6));
    let head = copied(app, look, "head", &pull.branch, look.texts.copy_branch, muted).mx(-4.0).shrink();
    let sign = icon(&icons::TRIANGLE_ALERT, 14.0).color(look.theme.t.warning).a11y_hidden();
    let warning = row().size(size::TARGET, size::TARGET).my(-2.0).center().child(sign);
    Some(
        row()
            .key("branches")
            .min_w(0.0)
            .gap(6.0)
            .center_y()
            .child(base.help(pull.base.clone()))
            .children(detail.and_then(|it| behind(app, pull, it, look, warning, layer)))
            .child(arrow.key("arrow").label(look.texts.receives_from))
            .child(head),
    )
}

/// How many files and lines it changes.
fn size_of(app: &App, pull: &Pull, detail: Option<&PullDetail>, look: &Look) -> El {
    let (theme, muted) = (&look.theme, look.theme.t.muted_foreground);
    let files = detail.map(|it| it.files).filter(|it| *it > 0).map(|it| {
        let said = (look.texts.files_changed_in)(usize::try_from(it).unwrap_or(usize::MAX));
        row()
            .key("files")
            .gap(6.0)
            .center_y()
            .child(icon(&icons::FILE_DIFF, 14.0).color(muted).a11y_hidden())
            .child(text(said).font(font::even(font::SMALL)).color(muted))
    });
    let count = |sign: &str, lines: u64, color| {
        text(format!("{sign}{lines}")).key(sign.to_owned()).font(CODE).color(color)
    };
    let lines = row().gap(4.0).center_y().child(count("+", pull.added, super::grown(look))).child(count(
        "−",
        pull.removed,
        theme.diff_dots.1,
    ));
    let lines = match app.pulls.viewing {
        Some(of) => hints::counted(lines, Place::Page, of, pull),
        None => lines.key("lines"),
    };
    row().key("size").gap(8.0).center_y().children(files).child(lines)
}

/// Says that the base went on since, and brings the branch up to it once `trigger` is pressed.
pub fn behind(
    app: &App,
    pull: &Pull,
    detail: &PullDetail,
    look: &Look,
    trigger: El,
    layer: &mut Vec<El>,
) -> Option<El> {
    let lags = |it: &&MergeBox| match it.state {
        // Conflicts are said elsewhere.
        MergeState::Conflicts | MergeState::Unknown => false,
        MergeState::Behind => true,
        _ => it.behind.is_some_and(|it| it > 0),
    };
    let merge = detail.merge.as_deref().filter(lags)?;
    if !matches!(pull.state, PullState::Open | PullState::Draft) {
        return None;
    }
    let (t, texts) = (&look.theme.t, look.texts);
    let said = match merge.behind.and_then(|it| usize::try_from(it).ok()) {
        Some(commits) if commits > 0 => (texts.merge_behind_by)(commits),
        _ => texts.merge_behind.to_owned(),
    };
    let said = said.replacen("{base}", &pull.base, 1);
    let trigger = trigger
        .key("behind")
        .radius(size::SMALL_RADIUS)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(said.clone())
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
        .on_press(|app: &mut App| app.pulls.behind = !app.pulls.behind);
    let busy = app.pulls.merging.is_some();
    let way = |words, key: &'static str, act| {
        let update = Button::new(words).glyph(&icons::GIT_MERGE).sign_size(12.0);
        let update = update.kind(Kind::Outline).size(Size::Xs).enabled(!busy);
        update
            .build(look, move |app: &mut App| {
                app.pulls.behind = false;
                app.merge_on_page(act);
            })
            .key(key)
    };
    let update = merge.can_update.then(|| way(texts.update_branch, "update", MergeAct::Update));
    let rebase =
        merge.can_rebase.then(|| way(texts.update_by_rebase, "update-by-rebase", MergeAct::UpdateByRebase));
    let can = update.is_some() || rebase.is_some();
    let ways = can
        .then(|| row().key("ways").w_full().gap(6.0).flex_wrap().mt(8.0).children(update).children(rebase));
    let clean = small(texts.merges_cleanly, t.muted_foreground).wrap();
    let body = col()
        .key("behind-body")
        .w_full()
        .gap(2.0)
        .items_start()
        .child(small(said, t.foreground).wrap())
        .child(clean)
        .children(ways);
    let popover = Popover::new("pull-behind")
        .trigger(trigger)
        .open(app.pulls.behind)
        .on_close(|app: &mut App| app.pulls.behind = false)
        .close_on_escape(true)
        .placement(Placement::BottomStart)
        .width(320.0)
        .padding(12.0);
    let popover = if app.pulls.behind { popover.child(body) } else { popover };
    Some(popover.build(&look.theme.kit, layer))
}

/// All of it in one line, while the page is scrolled.
fn condensed(app: &App, pull: &Pull, detail: Option<&PullDetail>, look: &Look) -> El {
    let t = &look.theme.t;
    let when = overview::ago(pull.updated, app.now, look.texts);
    let faint = t.muted_foreground.alpha(t.muted_foreground.a * 0.7);
    let small_code = TextStyle::new(11.0, 400.0).mono().lh(16.0);
    let branch = |key: &str, name: &str| {
        text(name.to_owned()).key(key.to_owned()).font(small_code).color(faint).truncate().shrink()
    };
    let arrow = icon(&icons::ARROW_LEFT, 12.0).color(faint).label(look.texts.receives_from);
    row()
        .key("condensed")
        .w_full()
        .px(SIDE)
        .pt(4.0)
        .pb(8.0)
        .gap(6.0)
        .center_y()
        .child(face(look, who(&pull.author), 16.0))
        .child(dot(look).key("first-dot"))
        .child(small(when, t.muted_foreground).key("updated"))
        .child(dot(look).key("second-dot"))
        .child(branch("base", &pull.base))
        .child(arrow.key("arrow"))
        .child(branch("head", &pull.branch))
        .child(spacer())
        .child(size_of(app, pull, detail, look))
}
