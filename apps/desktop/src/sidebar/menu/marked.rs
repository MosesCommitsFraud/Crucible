//! What the menu of a marked thread does with all that are marked.

use crucible_kit::Look;
use crucible_proto::{ThreadId, ThreadState};
use crucible_theme::icons;
use rune_kit::MenuItem;

use super::{harmful, item, snooze};
use crate::app::App;
use crate::picker::Wish;

fn counted(name: &str, count: usize) -> String {
    format!("{name} ({count})")
}

pub fn lines(app: &App, look: &Look) -> Vec<MenuItem> {
    let texts = look.texts;
    let all = app.marked();
    let does = |item: MenuItem, threads: Vec<ThreadId>, act: fn(&mut App, Vec<ThreadId>)| {
        item.on_select(move |app: &mut App| {
            app.close_menu();
            app.list.marks.clear();
            act(app, threads.clone());
        })
    };
    let those = |wanted: &dyn Fn(ThreadId) -> bool| -> Vec<_> {
        all.iter().copied().filter(|it| wanted(*it)).collect()
    };
    let mut lines = Vec::new();
    let pinned = those(&|it| app.state.threads[&it].pinned);
    if !pinned.is_empty() {
        let unpin = item(look, &icons::PIN_OFF, counted(texts.unpin, pinned.len()), "unpin");
        lines.push(does(unpin, pinned, App::unpin_all));
    }
    let (settling, back) = (app.movable(ThreadState::Settled), app.movable(ThreadState::Active));
    if settling.is_empty() && !back.is_empty() {
        let back_line = item(look, &icons::UNDO_2, counted(texts.bring_back, back.len()), "back");
        lines.push(does(back_line, back, |app, all| all.into_iter().for_each(|it| app.settle(it, false))));
    } else {
        let settle = item(look, &icons::CIRCLE_CHECK, counted(texts.settle_them, settling.len()), "settle");
        lines.push(does(settle.aria_disabled(settling.is_empty()), settling, App::settle_all));
    }
    if all.iter().all(|it| app.can_snooze(*it)) {
        lines.push(snooze(app, look, counted(texts.snooze, all.len()), all.clone()));
    }
    if app.writer(Wish::Writer).is_some() {
        let ready = those(&|it| !app.retitling.contains(&it));
        let (name, count) = match ready.len() {
            0 => (texts.new_title_comes, all.len()),
            some => (texts.new_titles, some),
        };
        let retitle = item(look, &icons::REFRESH, counted(name, count), "retitle").disabled(ready.is_empty());
        lines.push(does(retitle, ready, |app, all| all.into_iter().for_each(|it| app.write_title(it))));
    }
    let unread = those(&|it| app.can_mark_unread(it));
    if !unread.is_empty() {
        let mark = item(look, &icons::MAIL_OPEN, counted(texts.mark_unread, unread.len()), "unread");
        lines.push(does(mark, unread, |app, all| all.into_iter().for_each(|it| app.mark_unread(it))));
    }
    let archived = app.movable(ThreadState::Archived);
    if !archived.is_empty() {
        let archive = item(look, &icons::ARCHIVE, counted(texts.archive, archived.len()), "archive");
        lines.push(does(archive, archived, App::archive_all));
    }
    let delete = harmful(look, &icons::TRASH, counted(texts.delete, all.len()), "delete");
    // The marks stay until the user said yes.
    lines.push(delete.on_select(move |app: &mut App| {
        app.close_menu();
        app.ask_to_delete(app.marked());
    }));
    lines
}
