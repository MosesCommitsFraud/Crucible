//! A project in the list, with its threads below it.

use std::f32::consts::FRAC_PI_2;

use crucible_kit::{Button, Kind, Look, Size};
use crucible_proto::{Project, ProjectId};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Key, KeyEvent, Tx, col, el, icon, row, text};

use super::{RING, list, row as thread, state};
use crate::app::App;
use crate::emblem::emblem;
use crate::others::Thing;
use crate::overview::{self, Folder};
use crate::sorting::{Row, sortable};

pub fn folder(app: &App, project: &Project, look: &Look) -> El {
    let id = project.id;
    let folder = overview::folder(app, id);
    let heading = sortable(app, Row::Top(id), heading(app, project, &folder, look), look);
    let more = more(app, id, &folder, look);
    let empty = folder.shown.is_empty() && folder.hidden.is_empty() && !app.list.closed.contains(&id);
    let empty = empty.then(|| {
        let said = look.texts.no_threads_in.replacen("{}", &project.name, 1);
        super::hint(&said, look).key("none").pl(36.0)
    });
    let threads = list::on_demand(folder.shown, thread::high(app), look, |app, it, look| {
        list::movable(app, it, thread::nested(app, it, look), look)
    });
    let group = col()
        .key(id.to_string())
        .w_full()
        .gap(1.0)
        .child(heading)
        .children(empty)
        .children(threads)
        .children(more);
    sortable(app, Row::Project(id), group, look)
}

fn heading(app: &App, project: &Project, folder: &Folder, look: &Look) -> El {
    let (t, id) = (&look.theme.t, project.id);
    let open = !app.list.closed.contains(&id);
    let dot = state::dot(app, &folder.hidden, look);
    let label = match dot {
        Some((_, said)) => format!("{}, {said}", project.name),
        None => project.name.clone(),
    };
    let dot = dot.map(|(color, _)| el().key("dot").size(6.0, 6.0).radius(3.0).fill(color).a11y_hidden());
    let count = (!open && !folder.hidden.is_empty()).then(|| {
        let count = text(folder.hidden.len().to_string()).key("count").font(font::SMALL);
        count.color(t.sidebar_muted).group_opacity(1.0, 0.0)
    });
    let turned = if open { 0.0 } else { -FRAC_PI_2 };
    let chevron = icon(&icons::CHEVRON_DOWN, 12.0).key("fold").color(t.sidebar_muted).rotate(turned);
    let name = text(project.name.clone()).key("name").font(font::UI_MEDIUM);
    // The name says which project it is, and this that it is not here.
    let machine = app.place_of(Thing::Project(id)).map(|it| {
        let sign = icon(app.picture_of(&app.home_of(Thing::Project(id))), 12.0).color(t.sidebar_muted);
        row().key("machine").center_y().label(it.clone()).help(it).child(sign)
    });
    let new = look.texts.new_thread_in.replacen("{}", &project.name, 1);
    let new = Button::sign(&icons::SQUARE_PEN, &new).kind(Kind::GhostMuted).size(Size::Xs).build(
        look,
        move |app: &mut App, tx: &mut Tx| {
            app.new_thread(Some(id));
            app.write(tx);
        },
    );
    // It lies over the count and left of the chevron.
    let over = row()
        .key("over")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .pr(24.0)
        .justify_end()
        .center_y()
        .group_opacity(0.0, 1.0)
        .child(new.key("new").tab_index(-1));
    row()
        .key("heading")
        .w_full()
        .h(size::FOLDER)
        .px(10.0)
        .gap(10.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .hover(t.row_hover)
        .hover_group()
        .cursor(Cursor::Pointer)
        .role("treeitem")
        .label(label)
        .expanded(open)
        .focusable(true)
        .focus_ring(RING.0, RING.1, look.focus)
        .child(emblem(app, project, look, 16.0))
        .child(name.color(t.sidebar_foreground.alpha(0.9)).truncate().grow(1.0).shrink())
        .children(machine)
        .children(dot)
        .children(count)
        .child(chevron.a11y_hidden())
        .child(over)
        .on_press(move |app: &mut App| app.fold_project(id, open))
        // As a tree is walked: to the left it folds, to the right it unfolds.
        .on_key(move |app: &mut App, key: &KeyEvent, _: &mut Tx| {
            let folds = match key.key {
                Key::Left if open => true,
                Key::Right if !open => false,
                _ => return false,
            };
            app.fold_project(id, folds);
            true
        })
        .on_secondary_press(move |app: &mut App, at, _| app.list.project_menu = Some((id, at)))
}

/// Shows what a long folder holds back, and hides it again.
fn more(app: &App, id: ProjectId, folder: &Folder, look: &Look) -> Option<El> {
    if app.list.closed.contains(&id) || !folder.long {
        return None;
    }
    let whole = app.list.whole_folders.contains(&id);
    if !whole && folder.hidden.is_empty() {
        return None;
    }
    let said =
        if whole { look.texts.show_less.to_owned() } else { (look.texts.show_more)(folder.hidden.len()) };
    Some(list::step(&icons::CHEVRON_DOWN, whole, &said, look).key("more").on_press(move |app: &mut App| {
        if !app.list.whole_folders.remove(&id) {
            app.list.whole_folders.insert(id);
        }
    }))
}

impl App {
    pub fn fold_project(&mut self, project: ProjectId, folds: bool) {
        if folds {
            self.list.closed.insert(project);
        } else {
            self.list.closed.remove(&project);
        }
    }
}
