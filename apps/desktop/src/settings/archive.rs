//! The page about archived threads: each group of them belongs to a project, and from here they come back or go for
//! good. It follows `ArchivedThreadsPanel.tsx` of DevBench, see THIRD_PARTY_NOTICES.md.

use std::cmp::Reverse;

use crucible_kit::{Button, Kind, Look, Size, Texts, empty_page, well};
use crucible_proto::{ProjectId, Thread, ThreadId, ThreadState};
use crucible_theme::{font, icons, size};
use rune::{El, Icon, PointerPress, TextEdit, Tx, col, el, icon, row, text};
use rune_kit::{MenuItem, TextInput, context_menu};

use super::lines::{card, headed, line};
use super::scope;
use crate::app::App;
use crate::emblem::emblem;
use crate::others::Thing;
use crate::overview::{self, ago};
use crate::palette::rank::{Class, Field, Query};

/// So many are shown at first, and so many more at a time.
const PORTION: usize = 50;

/// What of the window is not for the page while there is nothing in it.
const AROUND: f32 = 264.0;

/// What the page keeps while it is open.
#[derive(Default)]
pub struct Archive {
    /// The thread whose menu is open, and where.
    pub menu: Option<(ThreadId, PointerPress)>,
    /// How many portions there are beyond the first.
    more: usize,
    search: TextEdit,
}

type Act = fn(&mut App, ThreadId);

fn bring_back(app: &mut App, thread: ThreadId) {
    app.settle(thread, false);
}

fn delete(app: &mut App, thread: ThreadId) {
    app.ask_to_delete(vec![thread]);
}

fn when(it: &Thread) -> crucible_proto::Time {
    it.settled.unwrap_or(it.updated)
}

/// Those of each project, the newest first. Those without a project come last.
fn sorted(app: &App) -> Vec<(Option<ProjectId>, Vec<&Thread>)> {
    let scope = app.scope();
    let projects = overview::projects(app).into_iter().map(|it| Some(it.id));
    let of = |project: Option<ProjectId>| {
        let mine = |it: &&Thread| it.state == ThreadState::Archived && it.project == project;
        let mut threads: Vec<_> = app.state.threads.values().filter(mine).collect();
        threads.sort_by_key(|it| (Reverse(when(it)), Reverse(it.id)));
        (project, threads)
    };
    let all = projects.chain([None]).filter(|it| scope.is_none() || *it == scope);
    all.map(of).filter(|it| !it.1.is_empty()).collect()
}

/// Those that have the words. The name of a project stands for all of its threads. Mistakes in writing are only
/// overlooked in a project where nothing else fits.
fn matching<'a>(
    app: &App,
    texts: &Texts,
    search: &str,
    project: Option<ProjectId>,
    threads: &[&'a Thread],
) -> Vec<&'a Thread> {
    let project = project.and_then(|it| app.state.projects.get(&it));
    let name = project.map_or(texts.without_project, |it| it.name.as_str());
    let has = |it: &str| it.to_lowercase().contains(&search.to_lowercase());
    if has(name) || project.is_some_and(|it| has(&it.root)) {
        return threads.to_vec();
    }
    let query = Query::new(search);
    let fit = |it: &Thread, query: &Query| {
        let machine = app.machine_of(Thing::Thread(it.id)).unwrap_or_default();
        let branch = it.branch.as_deref().unwrap_or_default();
        let fields = [
            Field { inside: true, ..Field::new(&it.title, 1.0) },
            Field::new(name, 0.5),
            Field { inside: true, ..Field::new(branch, 0.5) },
            Field::new(machine, 0.5),
        ];
        query.fit(&fields).map(|it| it.class)
    };
    let fine: Vec<_> = threads.iter().copied().filter(|it| fit(it, &query).is_some()).collect();
    if fine.iter().any(|it| fit(it, &query) > Some(Class::Loose)) {
        return fine;
    }
    let query = query.overlooking_typos();
    threads.iter().copied().filter(|it| fit(it, &query).is_some()).collect()
}

/// `high` is how high the window is.
pub fn page(app: &App, look: &Look, high: f32, layer: &mut Vec<El>) -> Vec<El> {
    let texts = look.texts;
    let mut page = vec![scope::sentence(app, look, layer)];
    let mut groups = sorted(app);
    if groups.is_empty() {
        page.push(nothing(look).min_h((high - AROUND).max(0.0)));
        return page;
    }
    let machine = |it: &Thread| app.machine_of(Thing::Thread(it.id));
    let first = machine(groups[0].1[0]);
    let several = groups.iter().flat_map(|it| &it.1).any(|it| machine(it) != first);
    page.push(col().key("searched").w_full().pb(32.0).child(search(app, look)));
    let search = app.archive.search.text.trim();
    if !search.is_empty() {
        for (project, threads) in &mut groups {
            *threads = matching(app, texts, search, *project, threads);
        }
        groups.retain(|it| !it.1.is_empty());
    }
    if groups.is_empty() {
        let (title, words) = (texts.no_archived_found, texts.no_archived_found_detail);
        page.push(empty_page(look, &icons::SEARCH, title, words, None).key("no-match").py(48.0));
        return page;
    }
    let count: usize = groups.iter().map(|it| it.1.len()).sum();
    let mut room = PORTION * (app.archive.more + 1);
    for (at, (project, threads)) in groups.into_iter().enumerate() {
        let shown = threads.len().min(room);
        room -= shown;
        if shown == 0 {
            break;
        }
        let rows = threads[..shown].iter().map(|it| {
            let place = several.then(|| machine(it).unwrap_or(texts.this_machine));
            entry(app, it, place, look)
        });
        let project = project.and_then(|it| app.state.projects.get(&it));
        let name = project.map_or(texts.without_project, |it| it.name.as_str()).to_owned();
        let name =
            text(name).key("title").font(font::SECTION).color(look.theme.t.foreground).truncate().shrink();
        let sign = project.map(|it| emblem(app, it, look, 16.0));
        let head = row().key("head").w_full().min_h(28.0).px(16.0).gap(8.0).center_y().children(sign);
        // The search of the settings leads to the first.
        let key = if at == 0 { "archive".to_owned() } else { format!("archive-{at}") };
        page.push(headed(&key, head.child(name), card(look, rows.collect())));
    }
    if count > PORTION * (app.archive.more + 1) {
        let hidden = (count - PORTION * (app.archive.more + 1)).min(PORTION);
        let words = (texts.show_more)(hidden);
        let more = Button::new(&words).kind(Kind::Outline).size(Size::Sm);
        let more = more.build(look, |app: &mut App, _: &mut Tx| app.archive.more += 1);
        page.push(row().key("more").w_full().justify_center().child(more.key("show")));
    }
    menu(app, look, layer);
    page
}

/// What the page is for, while there is nothing in it.
fn nothing(look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let tile = |key: &'static str, glyph: &'static Icon, name: &'static str, words: &'static str| {
        let sign = icon(glyph, 14.0).color(t.muted_foreground).a11y_hidden();
        let name = text(name).key("name").font(font::UI).color(t.foreground).truncate().shrink();
        let words = text(words).key("words").font(font::SMALL).color(t.muted_foreground).wrap();
        col()
            .key(key)
            .w(0.0)
            .grow(1.0)
            .padding(12.0)
            .gap(4.0)
            .radius(size::CARD_RADIUS)
            .fill(t.card.alpha(t.card.a * 0.4))
            .border(1.0, t.border.alpha(t.border.a * 0.6))
            .child(row().w_full().gap(8.0).center_y().child(sign).child(name))
            .child(words)
    };
    let how = tile("how", &icons::ARCHIVE, texts.archive_a_thread, texts.archive_a_thread_detail);
    let settled = tile("settled", &icons::CHECK_CHECK, texts.settled_threads, texts.archive_settled_detail);
    let tiles = row().key("tiles").w_full().max_w(420.0).gap(12.0).items_stretch().child(how).child(settled);
    empty_page(look, &icons::ARCHIVE, texts.no_archived, texts.no_archived_detail, Some(tiles))
        .key("archive")
        .pt(80.0)
}

fn search(app: &App, look: &Look) -> El {
    let (t, texts, typed) = (&look.theme.t, look.texts, &app.archive.search);
    let clear = |app: &mut App, tx: &mut Tx| {
        app.archive.search = TextEdit::new("");
        app.archive.more = 0;
        tx.focus("archive-search", false);
    };
    let field = TextInput::new(typed)
        .plain()
        .label(texts.search_archived)
        .placeholder(texts.search_archived)
        .text_style(font::UI)
        .width(None)
        .on_edit(|app: &mut App| {
            app.archive.more = 0;
            &mut app.archive.search
        })
        .build(&look.theme.kit)
        .key("archive-search");
    let glass =
        icon(&icons::SEARCH, size::ICON).color(t.foreground.alpha(t.foreground.a * 0.8)).a11y_hidden();
    let well = well(look)
        .key("search")
        .w_full()
        .h(32.0)
        .pl(9.0)
        .pr(4.0)
        .focus_within_ring(3.0, 0.0, t.ring.alpha(t.ring.a * 0.24))
        .child(glass)
        .child(row().key("text").ml(-3.0).grow(1.0).min_w(0.0).child(field));
    if typed.text.is_empty() {
        return well;
    }
    let button =
        Button::sign(&icons::X, texts.clear_search).kind(Kind::GhostMuted).size(Size::Micro).sign_size(12.0);
    well.child(button.build(look, clear).key("clear")).on_escape(clear)
}

fn entry(app: &App, thread: &Thread, place: Option<&str>, look: &Look) -> El {
    let (texts, id) = (look.texts, thread.id);
    let name = if thread.title.is_empty() { texts.new_thread } else { &thread.title };
    let mut said = place.map(|it| format!("{it} · ")).unwrap_or_default();
    said += &texts.archived_when.replace("{}", &ago(when(thread), app.now, texts));
    if let Some(made) = thread.id.made() {
        said += " · ";
        said += &texts.created_when.replace("{}", &ago(made, app.now, texts));
    }
    let gone = app.doomed.contains_key(&id);
    let button = |key: &'static str, sign, kind, words: &str, act: Act| {
        Button::sign(sign, &words.replace("{}", name))
            .kind(kind)
            .size(Size::Sm)
            .sign_size(14.0)
            .enabled(!gone)
            .build(look, move |app: &mut App, _: &mut Tx| act(app, id))
            .key(key)
    };
    let back = button("back", &icons::ARCHIVE_X, Kind::Outline, texts.unarchive_named, bring_back);
    let delete =
        button("delete", &icons::TRASH_2, Kind::DestructiveOutline, texts.delete_thread_named, delete);
    line(look, name, Some(&said))
        .key(format!("thread-{id}"))
        .on_secondary_press(move |app: &mut App, at, _| app.archive.menu = (!gone).then_some((id, at)))
        .child(row().key("acts").gap(8.0).center_y().child(back).child(delete))
}

fn menu(app: &App, look: &Look, layer: &mut Vec<El>) {
    let Some((id, at)) = app.archive.menu.filter(|it| app.state.threads.contains_key(&it.0)) else { return };
    let does = move |item: MenuItem, act: Act| {
        item.on_select(move |app: &mut App| {
            app.archive.menu = None;
            act(app, id);
        })
    };
    let texts = look.texts;
    let back = MenuItem::new(texts.unarchive).key("back").icon(&icons::ARCHIVE_X);
    let gone = MenuItem::new(texts.delete).key("delete").icon(&icons::TRASH_2).danger(true);
    context_menu("archive-menu", el(), Some(at))
        .label(texts.more)
        .on_close(|app: &mut App| app.archive.menu = None)
        .item(does(back, bring_back))
        .item(does(gone, delete))
        .build_overlay(&look.theme.kit, layer);
}
