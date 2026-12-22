//! What stands above the tabs: whose pull request it is, its name, and where it goes.

use crucible_kit::{Button, Kind, Look, Size};
use crucible_proto::{MergeAct, MergeState, Pull, PullAct, PullDetail};
use crucible_theme::{font, icons, size};
use rune::{Color, Cursor, El, Key, KeyEvent, TextStyle, Tx, col, icon, row, spacer, text};
use rune_kit::{Placement, Popover, TextInput};

use super::{SIDE, actions, named, small, who};
use crate::app::App;
use crate::overview;
use crate::pull::signs;
use crate::pull_list::filters::face;
use crate::pull_list::order;
use crate::pulls::Field;

const NAME: TextStyle = TextStyle::new(16.0, 600.0).lh(22.0);
const CODE: TextStyle = TextStyle::new(12.0, 400.0).mono().lh(16.0);
const TITLE: &str = "pull-title-field";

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
        let editing = matches!(&app.pulls.writing, Some((Field::Title, _)));
        let title = if editing { editor(app, look) } else { title(pull, detail, look) };
        col()
            .key("about")
            .w_full()
            .pt(4.0)
            .px(SIDE)
            .pb(SIDE)
            .child(title)
            .child(meta(app, pull, look).mt(8.0))
            .child(branches(app, pull, detail, look, layer).mt(SIDE))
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
    let t = &look.theme.t;
    let number = text(format!("#{}", pull.number)).key("number").font(font::SMALL_MEDIUM);
    let title = text(pull.title.clone()).key("title").font(font::SMALL_MEDIUM).color(t.foreground);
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
    let name = text(pull.title.clone()).key("name").font(NAME).color(look.theme.t.foreground);
    let whole = pull.title.clone();
    let edit = detail.is_some_and(|it| it.can.edit).then(|| {
        super::remarks::pencil(look, look.texts.edit_title, move |app: &mut App, tx: &mut Tx| {
            app.write_on_pull(Field::Title, &whole);
            tx.focus_when_shown(TITLE, true);
        })
    });
    row()
        .key("title")
        .w_full()
        .min_h(24.0)
        .gap(4.0)
        .center_y()
        .hover_group()
        .child(name.role("heading").truncate().shrink())
        .children(edit)
}

fn editor(app: &App, look: &Look) -> El {
    let texts = look.texts;
    let Some((_, words)) = &app.pulls.writing else { return row() };
    let saving = matches!(app.pulls.acting, Some(PullAct::Rename { .. }));
    let field = TextInput::new(words)
        .label(texts.pull_title)
        .height(28.0)
        .width(None)
        .on_edit(App::pull_writing)
        .on_submit(|app: &mut App, _| app.save_pull_writing())
        .on_key_preview(|app: &mut App, key: &KeyEvent, _: &mut Tx| {
            key.key == Key::Escape && app.pulls.acting.is_none() && app.pulls.writing.take().is_some()
        })
        .build(&look.theme.kit)
        .key(TITLE);
    let cancel = Button::new(texts.cancel).kind(Kind::Ghost).size(Size::Xs).enabled(!saving);
    let words = if saving { texts.saving } else { texts.save };
    let save = Button::new(words).size(Size::Xs).enabled(!saving && app.can_save_pull_writing());
    row()
        .key("title")
        .w_full()
        .gap(6.0)
        .center_y()
        .child(row().key("field").w(0.0).grow(1.0).child(field.grow(1.0)))
        .child(cancel.build(look, |app: &mut App| app.pulls.writing = None).key("cancel"))
        .child(save.build(look, App::save_pull_writing).key("save"))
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
    let command = command(pull)
        .map(|it| copied(app, look, "command", &it, look.texts.copy_checkout, t.muted_foreground).shrink());
    row()
        .key("meta")
        .w_full()
        .min_h(20.0)
        .gap(6.0)
        .center_y()
        .child(face(look, author, 16.0))
        .child(name.truncate().shrink())
        .child(dot(look))
        .child(small(when, t.muted_foreground).key("updated"))
        .child(spacer())
        .children(command)
}

/// The command that brings the branch of the pull request into a folder.
fn command(pull: &Pull) -> Option<String> {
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

fn branches(app: &App, pull: &Pull, detail: Option<&PullDetail>, look: &Look, layer: &mut Vec<El>) -> El {
    let t = &look.theme.t;
    let faint = |share: f32| t.muted_foreground.alpha(t.muted_foreground.a * share);
    let known = !pull.branch.is_empty();
    let base = text(pull.base.clone()).key("base").font(CODE).color(faint(0.7)).truncate().max_w(240.0);
    let arrow = icon(&icons::ARROW_LEFT, 14.0).color(faint(0.42)).label(look.texts.receives_from);
    let head = copied(app, look, "head", &pull.branch, look.texts.copy_branch, faint(0.7)).ml(-0.5).shrink();
    row()
        .key("branches")
        .w_full()
        .min_h(20.0)
        .gap(6.0)
        .center_y()
        .children(known.then_some(base.help(pull.base.clone())))
        .children(behind(app, pull, detail, look, layer))
        .children(known.then_some(arrow.key("arrow")))
        .children(known.then_some(head))
        .child(spacer())
        .child(size_of(pull, detail, look))
}

/// How many files and lines it changes.
fn size_of(pull: &Pull, detail: Option<&PullDetail>, look: &Look) -> El {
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
    let lines = row()
        .key("lines")
        .gap(4.0)
        .center_y()
        .child(count("+", pull.added, super::grown(look)))
        .child(count("−", pull.removed, theme.diff_dots.1));
    row().key("size").gap(8.0).center_y().children(files).child(lines)
}

/// Says that the base went on since, and brings the branch up to it.
fn behind(
    app: &App,
    pull: &Pull,
    detail: Option<&PullDetail>,
    look: &Look,
    layer: &mut Vec<El>,
) -> Option<El> {
    let merge = detail?.merge.as_ref().filter(|it| it.state == MergeState::Behind)?;
    let (t, texts) = (&look.theme.t, look.texts);
    let said = texts.merge_behind.replacen("{}", &pull.base, 1);
    let trigger = row()
        .key("behind")
        .size(size::TARGET, size::TARGET)
        .my(-2.0)
        .center()
        .radius(size::SMALL_RADIUS)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(said.clone())
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
        .child(icon(&icons::TRIANGLE_ALERT, 14.0).color(t.warning).a11y_hidden())
        .on_press(|app: &mut App| app.pulls.behind = !app.pulls.behind);
    let busy = app.pulls.merging.is_some();
    let update = merge.can_update.then(|| {
        let update = Button::new(texts.update_branch).size(Size::Xs).enabled(!busy);
        update.build(look, |app: &mut App| {
            app.pulls.behind = false;
            app.merge_on_page(MergeAct::Update);
        })
    });
    let body = col()
        .key("behind-body")
        .w_full()
        .gap(8.0)
        .items_start()
        .child(small(said, t.foreground).wrap())
        .children(update.map(|it| it.key("update")));
    let popover = Popover::new("pull-behind")
        .trigger(trigger)
        .open(app.pulls.behind)
        .on_close(|app: &mut App| app.pulls.behind = false)
        .close_on_escape(true)
        .placement(Placement::BottomStart)
        .width(280.0)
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
        .child(size_of(pull, detail, look))
}
