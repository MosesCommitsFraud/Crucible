//! The first tab: who reviews it, what it says, how its checks went, and what was said about it.

use crucible_kit::Look;
use crucible_proto::{Check, Pull, PullDetail};
use crucible_theme::icons;
use rune::{Cursor, El, Icon, Tx, col, icon, row, spacer};

use super::activity::activity;
use super::{SIDE, Stand, asks, compose, ordered, people, quiet, scrolls, small};
use crate::app::App;
use crate::desk::panel::section;
use crate::desk::{Field, On, rail, words};
use crate::pulls::{PullTab, Start};

const DESCRIPTION: &str = "description";
const CHECKS: &str = "checks";

/// How wide what stands at the right of it is, if it is in sight.
fn rail_wide(app: &App, wide: f32) -> Option<f32> {
    let shown = app.pulls.tab == PullTab::Summary && app.pulls.known().is_some();
    rail::width(wide).filter(|_| shown)
}

pub fn has_rail(app: &App, wide: f32) -> bool {
    rail_wide(app, wide).is_some()
}

pub fn summary(
    app: &App,
    pull: &Pull,
    detail: &PullDetail,
    look: &Look,
    wide: f32,
    layer: &mut Vec<El>,
) -> El {
    let said = description(app, detail, look);
    let bar =
        |layer: &mut Vec<El>| compose::is_docked(app).then(|| compose::bar(app, pull, detail, look, layer));
    if let Some(wide) = rail_wide(app, wide) {
        let talk = scrolls("summary", [said, activity(app, pull, detail, look, layer)]);
        let main = std::iter::once(talk).chain(bar(layer));
        let parts = super::rail::parts(app, pull, detail, look, layer);
        return rail::beside(main, wide, parts);
    }
    let about = col()
        .key("about")
        .w_full()
        .px(SIDE)
        .pt(4.0)
        .pb(4.0)
        .gap(8.0)
        .children(people::rows(app, pull, detail, look, layer));
    let checks = checks(app, detail, look);
    let talk = scrolls("summary", [about, said, checks, activity(app, pull, detail, look, layer)]);
    col().key("sides").w_full().grow(1.0).min_h(0.0).child(talk).children(bar(layer))
}

fn description(app: &App, detail: &PullDetail, look: &Look) -> El {
    let texts = look.texts;
    let writing = words::is_writing(app, On::Pull, &Field::Body);
    let now = detail.body.clone();
    let edit = (detail.can.edit && !writing).then(|| {
        words::pencil(look, texts.edit_description, move |app: &mut App, tx: &mut Tx| {
            if !app.pulls.desk.is_open(DESCRIPTION, true) {
                app.pulls.desk.turn(DESCRIPTION);
            }
            words::write(app, On::Pull, Field::Body, &now, tx);
        })
    });
    section(app, (On::Pull, DESCRIPTION, true), texts.pull_body, look, edit.into_iter().collect(), || {
        if writing {
            return vec![words::editor(
                app,
                On::Pull,
                &Field::Body,
                look,
                texts.edit_description,
                texts.describe_pull,
            )];
        }
        let said = detail.body.trim();
        let said = if said.is_empty() { format!("_{}_", texts.pull_no_description) } else { said.to_owned() };
        let said = match detail.can.edit {
            true => words::tasks(app, "description", &said, look),
            false => words::body(app, On::Pull, "description", &said, look),
        };
        vec![col().w_full().min_h(24.0).child(said)]
    })
}

fn checks(app: &App, detail: &PullDetail, look: &Look) -> El {
    let texts = look.texts;
    let checks = ordered(&detail.checks);
    section(app, (On::Pull, CHECKS, false), texts.checks, look, Vec::new(), || {
        if checks.is_empty() {
            return vec![small(texts.checks_none_said, look.theme.t.muted_foreground)];
        }
        checks.into_iter().enumerate().map(|(at, it)| check(app, at, it, look)).collect()
    })
}

fn check(app: &App, at: usize, it: &Check, look: &Look) -> El {
    let (t, stand) = (&look.theme.t, Stand::of(it));
    let name = it.name.clone();
    let show = row()
        .key("show")
        .grow(1.0)
        .min_w(0.0)
        .min_h(36.0)
        .px(8.0)
        .py(8.0)
        .gap(8.0)
        .center_y()
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{}: {}", it.name, stand.words(look)))
        .radius(6.0)
        .focusable(true)
        .focus_ring(2.0, -2.0, look.focus)
        .child(stand.sign(look))
        .child(small(it.name.clone(), t.foreground).key("name").truncate().shrink())
        .child(spacer())
        .child(small(stand.words(look), t.muted_foreground).key("stand"))
        .on_press(move |app: &mut App| app.show_check(name.clone()));
    let fix = stand.failed().then(|| {
        let (it, busy) = (it.clone(), app.pulls.starting.is_some());
        let words = if app.pull_beside_chat() { look.texts.fix_here } else { look.texts.fix_it };
        let fix = quiet(words, &icons::HAMMER).enabled(!busy);
        fix.build(look, move |app: &mut App, tx: &mut Tx| {
            app.hand_pull_over(Start::Work, |about| asks::check(about, &it, None), tx);
        })
        .key("fix")
    });
    row()
        .key(format!("check-{at}"))
        .w_full()
        .pr(4.0)
        .gap(8.0)
        .center_y()
        .radius(6.0)
        .hover(t.foreground.alpha(0.06))
        .child(show)
        .children(fix)
}

/// What stands there without anything to list.
pub fn nothing(glyph: &'static Icon, said: &str, look: &Look) -> El {
    let muted = look.theme.t.muted_foreground;
    col()
        .key("nothing")
        .w_full()
        .py(64.0)
        .gap(8.0)
        .items_center()
        .child(icon(glyph, 20.0).color(muted).a11y_hidden())
        .child(small(said.to_owned(), muted))
}
