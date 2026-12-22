//! How the sidebar puts the threads together.

use crucible_kit::Look;
use rune::{El, col, el, row};

use super::{Settings, pick, setting};
use crate::app::App;
use crate::overview::{Below, Grouping, Order};

/// What can stand in the second line.
const BELOW: [Below; 3] = [Below::Machine, Below::Branch, Below::Step];

pub fn rows(app: &App, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let (texts, now, usual) = (look.texts, app.settings, Settings::default());
    let switch = [texts.off, texts.on];
    let folders = app.list.grouping == Grouping::Project;
    let boring = setting(
        look,
        "grouping",
        texts.boring_sidebar,
        Some(texts.boring_sidebar_detail),
        &switch,
        (Some(folders.into()), None),
        |app, at, _| app.list.grouping = if at == 1 { Grouping::Project } else { Grouping::Flat },
    );
    let inner = if folders { second_line(app, look, layer) } else { Vec::new() };
    let boring = nested(look, boring, inner);
    let order = pick(
        app,
        look,
        layer,
        "order",
        (texts.project_order, Some(texts.project_order_detail)),
        (
            &[texts.last_message, texts.created_at, texts.manual],
            Order::ALL.iter().position(|it| *it == app.list.order),
            0,
        ),
        |app, at, _| app.order_projects(Order::ALL[at.min(Order::ALL.len() - 1)]),
    );
    let working = setting(
        look,
        "working",
        texts.working_section,
        Some(texts.working_section_detail),
        &switch,
        (Some(now.folds_working.into()), Some(usual.folds_working.into())),
        |app, at, _| app.settings.folds_working = at == 1,
    );
    vec![boring, order, working]
}

/// Whether the threads of a folder have one, and what stands in it.
fn second_line(app: &App, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let (texts, below) = (look.texts, app.settings.below);
    let two = setting(
        look,
        "two-lines",
        texts.two_lines,
        Some(texts.two_lines_detail),
        &[texts.off, texts.on],
        (Some((below != Below::Nothing).into()), None),
        |app, at, _| app.settings.below = if at == 1 { Below::Machine } else { Below::Nothing },
    );
    let what = BELOW.iter().position(|it| *it == below).map(|at| {
        pick(
            app,
            look,
            layer,
            "below",
            (texts.second_line, None),
            (&[texts.machine_below, texts.branch_below, texts.last_step], Some(at), 0),
            |app, at, _| app.settings.below = BELOW[at.min(BELOW.len() - 1)],
        )
    });
    std::iter::once(two).chain(what).collect()
}

/// A row with others below it that only count while it is on.
fn nested(look: &Look, row_: El, inner: Vec<El>) -> El {
    let t = &look.theme.t;
    let edge = el().key("edge").w(2.0).fill(t.border.alpha(t.border.a * 0.6)).a11y_hidden();
    // They stand in line with the end of the row above.
    let inner = (!inner.is_empty()).then(|| {
        let inner = inner.into_iter().map(|it| it.px(0.0).py(8.0));
        let inner = col().key("inner").w(0.0).grow(1.0).pl(12.0).children(inner);
        row().key("nested").w_full().px(16.0).pb(12.0).child(edge).child(inner)
    });
    let row_ = if inner.is_some() { row_.pb(8.0) } else { row_ };
    col().key("folders").w_full().child(row_).children(inner)
}
