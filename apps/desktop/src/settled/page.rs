use crucible_kit::{Button, Kind, Look, Size, empty, spinner, well};
use crucible_proto::{Project, SaidLine};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Icon, ScrollSpec, Tx, col, icon, row, spacer, text};
use rune_kit::{Menu, MenuItem, TextInput};

use super::{Hit, Machine, Period, Settled, at, listed, month};
use crate::app::App;
use crate::emblem::emblem;
use crate::others::Thing;
use crate::overview;
use crate::said;
use crate::sidebar::{MENU_LEAD, menu_item};
use crate::way::Board;

/// Between the page and the edges of its place, and how wide it gets.
const SIDE: f32 = 30.0;
const WIDEST: f32 = 1164.0;

/// The filters whose menus open.
const PROJECT: usize = 0;
const PERIOD: usize = 1;
const PULL: usize = 2;
const MACHINE: usize = 3;

pub fn page(app: &App, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    if app.board != Some(Board::Settled) {
        return None;
    }
    let (texts, page) = (look.texts, &app.settled);
    let (hits, more) = listed(app);
    let searching = !page.search.text.trim().is_empty();
    let body = if hits.is_empty() && searching && app.settled.asked {
        vec![row().key("busy").w_full().py(48.0).justify_center().child(spinner(
            look,
            16.0,
            look.theme.muted,
        ))]
    } else if hits.is_empty() {
        vec![nothing(app, look)]
    } else if searching {
        vec![col().key("found").w_full().gap(4.0).children(hits.iter().map(|it| line(app, it, look)))]
    } else {
        by_month(app, &hits, look)
    };
    let more = more.then(|| {
        let more = Button::new(texts.more_of_them).kind(Kind::GhostMuted).size(Size::Sm);
        row().w_full().child(more.build(look, |app: &mut App| app.settled.more += 1).key("more"))
    });
    let body = col()
        .key("middle")
        .w_full()
        .max_w(WIDEST)
        .px(SIDE)
        .pt(24.0)
        .pb(48.0)
        .gap(16.0)
        .child(filters(app, look, layer))
        .children(body)
        .children(more);
    let page = col().key("settled-page").w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec::default());
    Some(page.child(row().key("center").w_full().justify_center().child(body)))
}

fn by_month(app: &App, hits: &[Hit], look: &Look) -> Vec<El> {
    let of = |it: &Hit| month(at(it.thread));
    let months = hits.chunk_by(|a, b| of(a) == of(b)).map(|hits| {
        let (year, month) = of(&hits[0]);
        let name = look.texts.months_long.split(' ').nth(month).unwrap_or_default();
        let heading = text(format!("{name} {year}")).key("name").font(font::SMALL_MEDIUM);
        let heading = row().px(12.0).child(heading.color(look.theme.t.muted_foreground));
        let lines = hits.iter().map(|it| line(app, it, look));
        col().key(format!("{year}-{month}")).w_full().gap(4.0).child(heading).children(lines)
    });
    months.collect()
}

fn filters(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let (t, texts, page) = (&look.theme.t, look.texts, &app.settled);
    let field = TextInput::new(&page.search)
        .plain()
        .label(texts.search_settled)
        .placeholder(texts.search_titles)
        .text_style(font::UI)
        .width(None)
        .on_edit(|app: &mut App| &mut app.settled.search)
        .on_change(|app: &mut App, _| app.search_settled())
        .build(&look.theme.kit)
        .key("settled-search");
    let glass = icon(&icons::SEARCH, size::ICON).color(t.foreground.alpha(0.8)).a11y_hidden();
    let search = well(look)
        .key("search")
        .h(34.0)
        .pl(9.0)
        .grow(1.0)
        .min_w(192.0)
        .child(glass)
        .child(row().key("text").ml(-3.0).grow(1.0).min_w(0.0).child(field));
    let search = if page.search.text.is_empty() {
        search
    } else {
        search.on_escape(|app: &mut App, _| {
            app.settled.search = Default::default();
            app.search_settled();
        })
    };
    let bar = row().key("filters").w_full().gap(8.0).center_y().flex_wrap().child(search);
    let bar =
        bar.child(projects(app, look, layer)).child(periods(app, look, layer)).child(pulls(app, look, layer));
    bar.children((!app.others.all.is_empty()).then(|| machines(app, look, layer)))
}

type Change = Box<dyn Fn(&mut Settled)>;

/// One of the filters: what is chosen, and what there is to choose, with a picture each.
fn filter(
    app: &App,
    look: &Look,
    layer: &mut Vec<El>,
    (at, label): (usize, &'static str),
    options: Vec<(MenuItem, String, bool, Change)>,
) -> El {
    let chosen = options.iter().find(|it| it.2).map_or("", |it| it.1.as_str());
    let muted = look.theme.t.muted_foreground;
    let arrow = icon(&icons::CHEVRON_DOWN, 12.0).color(muted.alpha(muted.a * 0.7)).a11y_hidden();
    let face = Button::new(chosen).kind(Kind::Outline).said(&format!("{label}: {chosen}")).face(look);
    let face = face.max_w(224.0).pr(10.0).gap(6.0).child(arrow);
    let menu = Menu::new(format!("settled-by-{at}"))
        .label(label)
        .trigger(face)
        .open_state(&app.settled.menus[at], move |app: &mut App| &mut app.settled.menus[at]);
    let items = options.into_iter().map(|(item, _, on, change)| {
        let item = if on { item.a11y_description(look.texts.marked) } else { item };
        item.selected(on).on_select(move |app: &mut App| app.limit_settled(&*change))
    });
    items.fold(menu, Menu::item).build(&look.theme.kit, layer)
}

fn projects(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let (texts, chosen) = (look.texts, app.settled.project);
    let of = |project: &Project| {
        let (id, name) = (project.id, app.told_apart(project));
        let item = MenuItem::new(name.clone()).key(id.to_string());
        let item = item.lead(emblem(app, project, look, size::ICON).ml(MENU_LEAD));
        let change: Change = Box::new(move |page| page.project = Some(id));
        (item, name, chosen == Some(id), change)
    };
    let all: Change = Box::new(|page| page.project = None);
    let all = (
        menu_item(look, &icons::FOLDER_GIT_2, texts.all_projects, "all"),
        texts.all_projects.to_owned(),
        chosen.is_none(),
        all,
    );
    let options = std::iter::once(all).chain(overview::projects(app).into_iter().map(of)).collect();
    filter(app, look, layer, (PROJECT, texts.filter_project), options)
}

fn periods(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let options = Period::ALL.iter().enumerate().map(|(at, period)| {
        let period = *period;
        let name = match period {
            Period::Any => texts.any_time.to_owned(),
            Period::Last(days) => (texts.last_days)(days.into()),
            Period::Older(days) => (texts.before_days)(days.into()),
        };
        let item = menu_item(look, &icons::CALENDAR, name.clone(), &at.to_string());
        let change: Change = Box::new(move |page| page.period = period);
        (item, name, app.settled.period == period, change)
    });
    filter(app, look, layer, (PERIOD, texts.filter_period), options.collect())
}

fn pulls(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let all: [(&'static Icon, _, _); 3] = [
        (&icons::LAYERS, texts.any_pull, None),
        (&icons::GIT_PULL_REQUEST_ARROW, texts.with_pull, Some(true)),
        (&icons::CIRCLE_SLASH, texts.without_pull, Some(false)),
    ];
    let options = all.into_iter().enumerate().map(|(at, (glyph, name, with))| {
        let item = menu_item(look, glyph, name, &at.to_string());
        let change: Change = Box::new(move |page| page.pull = with);
        (item, name.to_owned(), app.settled.pull == with, change)
    });
    filter(app, look, layer, (PULL, texts.filter_pull), options.collect())
}

fn machines(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let others = app.others.all.iter().map(|it| {
        let home = Some(it.address.clone());
        (app.picture_of(&home), app.name_of(&home), Machine::Other(it.address.to_string()))
    });
    let all: [(&'static Icon, String, Machine); 2] = [
        (&icons::MONITOR, texts.all_machines.to_owned(), Machine::Any),
        (app.picture_of(&None), app.name_of(&None), Machine::Here),
    ];
    let options = all.into_iter().chain(others).enumerate().map(|(at, (glyph, name, machine))| {
        let on = app.settled.machine == machine;
        let item = menu_item(look, glyph, name.clone(), &at.to_string());
        let change: Change = Box::new(move |page| page.machine = machine.clone());
        (item, name, on, change)
    });
    filter(app, look, layer, (MACHINE, texts.filter_machine), options.collect())
}

fn nothing(app: &App, look: &Look) -> El {
    let (texts, page) = (look.texts, &app.settled);
    let filtered = !page.search.text.trim().is_empty()
        || page.project.is_some()
        || page.pull.is_some()
        || page.machine != Machine::Any
        || page.period != Period::Any;
    if !filtered {
        return empty(look, &icons::HISTORY, texts.none_settled, texts.none_settled_yet, None);
    }
    let clear = Button::new(texts.clear_filters).kind(Kind::Outline).build(look, |app: &mut App| {
        app.settled.search = Default::default();
        app.limit_settled(|page| {
            (page.project, page.machine, page.period, page.pull) = Default::default();
        });
    });
    empty(look, &icons::HISTORY, texts.none_match, "", Some(clear.key("clear")))
}

/// A thread with its project, its computer and its branch, and what can be done with it under the pointer.
fn line(app: &App, hit: &Hit, look: &Look) -> El {
    let (t, texts, thread) = (&look.theme.t, look.texts, hit.thread);
    let (id, item) = (thread.id, hit.said.map(|it| it.item));
    let project = overview::project(app, thread);
    let small = |said: String| text(said).font(font::TINY).color(t.muted_foreground);
    let machine = (!app.others.all.is_empty()).then(|| app.name_of(&app.home_of(Thing::Thread(id))));
    let branch = thread.branch.clone().map(|it| {
        let sign = icon(&icons::GIT_BRANCH, 12.0).color(t.muted_foreground).a11y_hidden();
        let name = small(it).font(font::TINY.mono()).truncate().shrink();
        row().key("branch").min_w(0.0).shrink().gap(4.0).center_y().child(sign).child(name)
    });
    let pull = app.list.pulls.get(&id).map(|it| {
        let sign = icon(&icons::GIT_PULL_REQUEST_ARROW, 12.0).color(t.muted_foreground).a11y_hidden();
        row().key("pull").gap(4.0).center_y().child(sign).child(small(format!("#{}", it.number)))
    });
    let when = overview::ago(at(thread), app.now, texts);
    let meta = row()
        .key("about")
        .w_full()
        .gap(6.0)
        .center_y()
        .children(project.map(|it| small(it.name.clone()).key("project").truncate().shrink()))
        .children(machine.map(|it| small(it).key("machine").truncate().shrink()))
        .children(branch)
        .children(pull)
        .child(spacer())
        .child(small(when).key("time"));
    let title = if thread.title.is_empty() { texts.new_thread } else { &thread.title };
    let words = col()
        .key("words")
        .grow(1.0)
        .min_w(0.0)
        .child(text(title.to_owned()).key("title").font(font::UI).color(t.foreground).truncate())
        .child(meta)
        .children(hit.said.map(|it| excerpt(app, it, look)));
    let sign = project.map(|it| emblem(app, it, look, size::ICON));
    let sign = sign.unwrap_or_else(|| row().size(size::ICON, size::ICON));
    row()
        .key(id.to_string())
        .w_full()
        .px(12.0)
        .py(10.0)
        .gap(12.0)
        .center_y()
        .radius(6.0)
        .hover(t.foreground.alpha(0.06))
        .hover_group()
        .cursor(Cursor::Pointer)
        .role("button")
        .label(title.to_owned())
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
        .child(sign)
        .child(words)
        .child(acts(id, look))
        .on_press(move |app: &mut App, tx: &mut Tx| app.open_settled(id, item, tx))
}

fn excerpt(app: &App, hit: &SaidLine, look: &Look) -> El {
    let t = &look.theme.t;
    let words = app.settled.search.text.trim();
    text(hit.text.clone())
        .key("said")
        .font(font::SMALL)
        .color(t.muted_foreground.alpha(t.muted_foreground.a * 0.85))
        .truncate()
        .text_highlights(
            said::marks(words, &hit.text).into_iter().map(|it| look.theme.found.highlight(it, false)),
        )
}

fn acts(id: crucible_proto::ThreadId, look: &Look) -> El {
    let texts = look.texts;
    let act = |glyph, name, key: &str, act: fn(&mut App, crucible_proto::ThreadId)| {
        let sign = Button::sign(glyph, name).kind(Kind::GhostMuted).size(Size::Xs).help(name);
        sign.build(look, move |app: &mut App| act(app, id)).key(key.to_owned())
    };
    row()
        .key("acts")
        .pin(None, Some(4.0), Some(8.0), None)
        .radius(6.0)
        .fill(look.theme.t.accent)
        .group_opacity(0.0, 1.0)
        .child(act(&icons::UNDO_2, texts.unsettle, "back", |app, id| app.settle(id, false)))
        .child(act(&icons::ARCHIVE, texts.archive_thread, "archive", App::archive))
        .child(act(&icons::TRASH, texts.delete_thread, "delete", |app, id| app.ask_to_delete(vec![id])))
}
