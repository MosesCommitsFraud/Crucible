//! Rows that few need, behind a word that opens them.

use std::f32::consts::FRAC_PI_2;

use crucible_kit::Look;
use crucible_theme::{font, icons};
use rune::{Cursor, El, col, el, icon, row, text};

use crate::app::App;
use crate::settings::lines::{heading, rule};

/// Which of them are open.
#[derive(Clone, Copy, Default)]
pub struct Folds {
    pub fonts: bool,
    pub interface: bool,
    pub composer: bool,
    pub browser: bool,
    pub writing: bool,
    pub commits: bool,
    pub creation: bool,
    pub clearing: bool,
    pub last_run: bool,
    pub space: bool,
    pub leaves: bool,
}

fn arrow(look: &Look, wide: f32, open: bool) -> El {
    let arrow = icon(&icons::CHEVRON_RIGHT, wide).key("arrow").color(look.theme.t.muted_foreground);
    let arrow = if open { arrow.rotate(FRAC_PI_2) } else { arrow };
    arrow.a11y_hidden()
}

fn opens(head: El, look: &Look, name: &str, open: bool, place: fn(&mut Folds) -> &mut bool) -> El {
    head.cursor(Cursor::Pointer)
        .role("button")
        .label(name.to_owned())
        .expanded(open)
        .focusable(true)
        .focus_ring(2.0, -2.0, look.focus)
        .on_press(move |app: &mut App| {
            let open = place(&mut app.folds);
            *open = !*open;
        })
}

/// Rows that are a group of their own behind their title, with a few words about them beside it.
pub fn folded(
    app: &App,
    look: &Look,
    (key, title, summary): (&str, &str, &str),
    rows: Vec<El>,
    place: fn(&mut Folds) -> &mut bool,
) -> El {
    let open = *place(&mut { app.folds });
    let t = &look.theme.t;
    let name = text(title.to_owned()).key("title").font(font::UI_MEDIUM).color(t.foreground);
    let about = text(summary.to_owned()).key("summary").font(font::SMALL).color(t.muted_foreground);
    let head = row().key("fold").w_full().min_h(44.0).px(16.0).gap(8.0).center_y();
    let head = head.child(arrow(look, 16.0, open)).child(name).child(about.truncate().shrink());
    let rows = open.then_some(rows).into_iter().flatten();
    super::super::group(
        look,
        key,
        None,
        [opens(head, look, title, open, place)].into_iter().chain(rows).collect(),
    )
}

/// Groups that few need, behind the title of them all.
pub fn section(
    app: &App,
    look: &Look,
    (key, title, summary): (&str, &str, &str),
    groups: impl FnOnce() -> Vec<El>,
    place: fn(&mut Folds) -> &mut bool,
) -> El {
    let open = *place(&mut { app.folds });
    let t = &look.theme.t;
    let name = heading(look, title);
    let about = text(summary.to_owned()).key("summary").font(font::SMALL).color(t.muted_foreground);
    let head = row().key("fold").min_h(28.0).min_w(0.0).shrink().ml(16.0).gap(8.0).center_y().radius(6.0);
    let head = head.child(name).child(arrow(look, 14.0, open)).child(about.truncate().shrink());
    let head = opens(head, look, title, open, place);
    let groups = if open { groups() } else { Vec::new() };
    col()
        .key(key.to_owned())
        .w_full()
        .pb(if open { 0.0 } else { 32.0 })
        .gap(4.0)
        .child(row().w_full().pr(16.0).gap(8.0).center_y().child(head).child(rule(look)))
        .children(groups)
}

/// The last row of a group. `place` says where it is kept whether it is open.
pub fn fold(app: &App, look: &Look, rows: Vec<El>, place: fn(&mut Folds) -> &mut bool) -> El {
    let open = *place(&mut { app.folds });
    let t = &look.theme.t;
    let line = |at: usize| {
        el().key(format!("line-{at}")).w_full().h(1.0).fill(t.border.alpha(t.border.a * 0.5)).a11y_hidden()
    };
    let words = text(look.texts.advanced)
        .key("words")
        .font(font::SMALL_MEDIUM)
        .color(t.muted_foreground)
        .group_color(t.foreground);
    let head = row()
        .key("head")
        .w_full()
        .h(40.0)
        .px(16.0)
        .gap(6.0)
        .center_y()
        .hover_group()
        .child(arrow(look, 14.0, open))
        .child(words);
    let head = opens(head, look, look.texts.advanced, open, place);
    let rows = open.then_some(rows).into_iter().flatten().enumerate();
    let rows = rows.flat_map(|(at, it)| [line(at), it]);
    col().key("more").w_full().child(head).children(rows)
}
