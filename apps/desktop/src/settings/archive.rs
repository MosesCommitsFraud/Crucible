//! The page about archived threads: each group of them belongs to a project, and from here they come back or go for
//! good. It follows `ArchivedThreadsPanel.tsx` of DevBench, see THIRD_PARTY_NOTICES.md.

use std::cmp::Reverse;

use crucible_kit::{Button, Kind, Look, Size};
use crucible_proto::{ProjectId, Thread, ThreadId, ThreadState};
use crucible_theme::{font, icons};
use rune::{El, PointerPress, TextStyle, Tx, col, el, icon, row, text};
use rune_kit::{MenuItem, context_menu};

use super::lines::{card, headed, line};
use super::scope;
use crate::app::App;
use crate::emblem::emblem;
use crate::others::Thing;
use crate::overview::{self, ago};

/// So many are shown at first, and so many more at a time.
const PORTION: usize = 50;

/// What the page keeps while it is open.
#[derive(Default)]
pub struct Archive {
    /// The thread whose menu is open, and where.
    pub menu: Option<(ThreadId, PointerPress)>,
    /// How many portions there are beyond the first.
    more: usize,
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

pub fn page(app: &App, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let texts = look.texts;
    let mut page = vec![scope::sentence(app, look, layer)];
    let groups = sorted(app);
    if groups.is_empty() {
        page.push(super::group(look, "archive", Some(texts.archived_threads), vec![nothing(look)]));
        return page;
    }
    let machine = |it: &Thread| app.machine_of(Thing::Thread(it.id));
    let first = machine(groups[0].1[0]);
    let several = groups.iter().flat_map(|it| &it.1).any(|it| machine(it) != first);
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

fn nothing(look: &Look) -> El {
    /// As below the name of a line.
    const DETAIL: TextStyle = TextStyle { line_height: 18.0, ..font::SMALL };
    let (t, texts) = (&look.theme.t, look.texts);
    let sign = icon(&icons::ARCHIVE, 14.0).color(t.muted_foreground).a11y_hidden();
    let name = text(texts.no_archived).key("name").font(font::UI_MEDIUM).color(t.foreground);
    let detail = text(texts.no_archived_detail).key("detail").font(DETAIL).color(t.muted_foreground).wrap();
    let head = row().h(20.0).gap(8.0).center_y().child(sign).child(name);
    col().key("nothing").w_full().px(16.0).py(12.0).gap(6.0).child(head).child(detail)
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
