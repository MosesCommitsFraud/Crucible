//! How the sidebar puts the threads together.

use crucible_kit::{Look, field};
use rune::{El, col, el, row};
use rune_kit::{Menu, MenuItem, Placement};

use super::lines::{FIELD, line_with, put_back};
use super::{Settings, pick, setting};
use crate::app::App;
use crate::overview::{Grouping, Order};
use crate::sidebar::{Way, Ways};

pub fn rows(app: &App, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let (texts, now, usual) = (look.texts, app.settings, Settings::default());
    let switch = [texts.off, texts.on];
    let rail = setting(
        look,
        "rail",
        texts.rail,
        Some(texts.rail_detail),
        &switch,
        (Some(now.rail.into()), Some(usual.rail.into())),
        |app, at, _| app.settings.rail = at == 1,
    );
    let folders = app.list.grouping == Grouping::Project;
    let boring = setting(
        look,
        "grouping",
        texts.boring_sidebar,
        Some(texts.boring_sidebar_detail),
        &switch,
        (Some(folders.into()), None),
        |app, at, _| app.list.grouping = if at == 1 { Grouping::Project } else { Grouping::State },
    );
    let two_lines = folders.then(|| {
        setting(
            look,
            "two-lines",
            texts.two_lines,
            Some(texts.two_lines_detail),
            &switch,
            (Some(now.two_lines.into()), Some(usual.two_lines.into())),
            |app, at, _| app.settings.two_lines = at == 1,
        )
    });
    let boring = nested(look, boring, two_lines.into_iter().collect());
    let joined = setting(
        look,
        "joined",
        texts.project_grouping,
        Some(texts.project_grouping_detail),
        &switch,
        (Some(now.joins_projects.into()), Some(usual.joins_projects.into())),
        |app, at, _| app.settings.joins_projects = at == 1,
    );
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
    vec![rail, links(app, look, layer), boring, joined, order, working]
}

/// Which of the links at the foot of the sidebar are there.
fn links(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let (texts, ways) = (look.texts, app.settings.ways);
    let on = Way::ALL.iter().filter(|it| ways.has(**it)).count();
    let said = texts.ways_count.replacen("{}", &on.to_string(), 1);
    let said = said.replacen("{}", &Way::ALL.len().to_string(), 1);
    let face = field(look, &said, FIELD, app.way_menu.is_open());
    let menu = Menu::new("ways-shown")
        .label(texts.ways_shown)
        .trigger(face)
        .placement(Placement::BottomEnd)
        .open_state(&app.way_menu, |app: &mut App| &mut app.way_menu);
    let menu = Way::ALL.into_iter().fold(menu, |menu, way| {
        let has = ways.has(way);
        let item = MenuItem::new(way.name(texts)).key(format!("{way:?}").to_lowercase()).icon(way.glyph());
        let item = item.checked(has).close_on_select(false);
        menu.item(item.on_select(move |app: &mut App| app.settings.ways.set(way, !has)))
    });
    let reset = (on < Way::ALL.len()).then(|| put_back(look, |app, _| app.settings.ways = Ways::default()));
    line_with(look, texts.ways_shown, Some(texts.ways_shown_detail), reset)
        .key("ways")
        .child(menu.build(&look.theme.kit, layer))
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
