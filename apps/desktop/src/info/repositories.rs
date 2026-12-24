//! The other repositories of the project that the thread changed or the user added to it. Each unfolds to what Git can
//! do there.

use crucible_kit::Look;
use crucible_proto::TrackedFolder;
use crucible_theme::{icons, size};
use rune::{El, TextStyle, col, icon, row, spacer, text};
use rune_kit::{Menu, MenuItem, Placement};

use super::git;
use super::lines::{LABEL, NOTE, bare, ink, pressed, sign, wide};
use crate::app::App;
use crate::beyond::{SHOWN, Shown};

const COUNT: TextStyle = TextStyle::new(13.0, 500.0).mono().lh(20.0);
/// How far what a repository unfolds to is moved in.
const INDENT: f32 = 16.0;

pub fn part(app: &App, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let texts = look.texts;
    if !app.reaches_beyond() {
        return Vec::new();
    }
    let all = app.beyond();
    let muted = look.theme.t.muted_foreground;
    let mut lines = Vec::new();
    if all.is_empty() && app.lacks_repository().is_some() {
        let said = text(texts.repositories_appear).font(crucible_theme::font::SMALL).color(muted).wrap();
        lines.push(row().key("empty").w_full().px(10.0).py(8.0).child(said.grow(1.0).shrink().min_w(0.0)));
    }
    let shown = if app.beyond.all { all.len() } else { SHOWN };
    lines.extend(all.iter().take(shown).map(|it| repository(app, it, look, layer)));
    if all.len() > SHOWN {
        let said =
            if app.beyond.all { texts.show_fewer.to_owned() } else { (texts.show_more)(all.len() - SHOWN) };
        let place = row().size(size::ICON, size::ICON);
        let face = bare(place).child(text(said.clone()).font(LABEL).color(muted));
        lines.push(pressed(face, said, look).key("rest").expanded(app.beyond.all).on_press(
            |app: &mut App| {
                app.beyond.all = !app.beyond.all;
                app.look_beyond();
            },
        ));
    }
    lines.push(others(app, look, layer));
    lines
}

/// What the name of a key may hold.
fn key(path: &str) -> String {
    format!("repository-{}", path.replace('/', "|"))
}

fn repository(app: &App, shown: &Shown, look: &Look, layer: &mut Vec<El>) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let muted = theme.t.muted_foreground;
    let open = app.beyond.is_open(&shown.path);
    let side = app.side(Some(&shown.path));
    let found = side.leaving.map(|it| &it.found);
    let branch = found.map(|it| it.branch.as_deref().unwrap_or(texts.detached_head));
    let count = |sign: &str, count: usize, color| text(format!("{sign}{count}")).font(COUNT).color(color);
    let counts = app.beyond.lines(&shown.path).filter(|it| *it != (0, 0));
    let name = text(shown.name.clone()).font(LABEL).color(ink(look));
    let chevron = if open { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_RIGHT };
    let words = row()
        .key("words")
        .w(0.0)
        .grow(1.0)
        .min_w(0.0)
        .gap(6.0)
        .center_y()
        .child(row().key("name").max_w(wide(look) * 0.5).child(name.truncate()))
        .children(branch.map(|it| {
            text(it.to_owned()).key("branch").font(NOTE).color(muted).truncate().shrink().min_w(0.0)
        }))
        .child(spacer())
        .children(side.pull.map(|it| text(format!("#{}", it.number)).key("pull").font(NOTE).color(muted)))
        .children(counts.into_iter().flat_map(|(added, removed)| {
            [count("+", added, theme.added).key("added"), count("-", removed, theme.removed).key("removed")]
        }));
    let path = shown.path.clone();
    let head = pressed(bare(sign(chevron, look)), shown.name.clone(), look)
        .key("head")
        .expanded(open)
        .help(shown.path.clone())
        .child(words)
        .on_press(move |app: &mut App| app.unfold_repository(&path));
    let body = open.then(|| {
        let pull = side.pull.map(|it| super::pull::row_of(side, it, look, layer));
        let steps = git::actions(side, false, look, layer);
        let path = shown.path.clone();
        let leave = shown.pinned.then(|| {
            let mark = icon(&icons::PIN_OFF, size::ICON).color(muted).a11y_hidden();
            let words = text(texts.repository_unpin).font(LABEL).color(muted).truncate().shrink();
            pressed(bare(mark).child(words), texts.repository_unpin.to_owned(), look)
                .key("unpin")
                .on_press(move |app: &mut App| app.unpin_repository(&path))
        });
        col().key("body").w_full().pl(INDENT).children(pull).children(steps).children(leave)
    });
    col()
        .key(key(&shown.path))
        .w_full()
        .role("group")
        .label(texts.repository_named.replacen("{}", &shown.name, 1))
        .child(head)
        .children(body)
}

/// Adds one that the thread did not change.
fn others(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let nothing = |said: &str| MenuItem::new(said).key("nothing").aria_disabled(true);
    let one = |it: TrackedFolder| {
        let sign = icon(&icons::FOLDER_GIT, size::ICON).color(look.theme.t.muted_foreground);
        MenuItem::new(&it.name)
            .key(key(&it.path))
            .lead(sign)
            .help(it.path.clone())
            .on_select(move |app: &mut App| app.pin_repository(it.clone()))
    };
    let items = match app.more_beyond() {
        None => vec![nothing(texts.repositories_loading)],
        Some(more) if more.is_empty() => vec![nothing(texts.repositories_no_other)],
        Some(more) => more.into_iter().map(one).collect(),
    };
    let said = text(texts.repositories_other).font(LABEL).color(look.theme.t.muted_foreground);
    let face = bare(sign(&icons::PLUS, look)).child(said.truncate().shrink());
    let menu = Menu::new("other-repositories")
        .label(texts.repositories_other)
        .trigger(pressed(face, texts.repositories_other.to_owned(), look))
        .open_state(&app.beyond.picking, |app: &mut App| &mut app.beyond.picking)
        .placement(Placement::BottomStart)
        .gutter(4.0);
    let menu = items.into_iter().fold(menu, Menu::item);
    row().key("others").w_full().child(menu.build(&look.theme.kit, layer).grow(1.0))
}
