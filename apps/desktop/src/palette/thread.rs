//! What can be done with the open thread: the same as from its menu in the sidebar, and what only Crucible has.

use crucible_kit::Texts;
use crucible_proto::{Thread, ThreadId, ThreadState};
use crucible_theme::icons;

use super::View;
use super::items::{End, Item};
use crate::app::App;
use crate::handing::fetch::Shown;
use crate::others::Thing;
use crate::overview::{self, Shelf, shelf};
use crate::picker::Wish;
use crate::reference::Reference;
use crate::shortcuts::Shortcut;
use crate::snooze;
use crate::tabs::Tab;

/// Something that happens to the thread and nothing else.
fn does(
    key: &str,
    glyph: &'static rune::Icon,
    name: &str,
    id: ThreadId,
    act: fn(&mut App, ThreadId),
) -> Item {
    Item::act(key, glyph, name, move |app, _, _| act(app, id))
}

/// A new thread where this one works.
pub fn share(app: &App, thread: &Thread, texts: &Texts) -> Option<Item> {
    let (id, branch) = (thread.id, app.tree_to_share(thread)?);
    let item = Item::act("new-on-branch", &icons::MESSAGE_SQUARE_PLUS, "", move |app, _, tx| {
        app.new_thread_beside(id, tx);
    });
    Some(item.naming(texts.new_thread_on, branch).also(&[texts.new_thread, "worktree"]))
}

/// What its agent reads only at the start, such as skills and tools, is read again.
pub fn restart(app: &App, thread: &Thread, texts: &Texts) -> Item {
    let id = thread.id;
    let item = Item::act("restart", &icons::ROTATE_CCW, texts.restart_session, move |app, texts, _| {
        app.restart_session(id, texts);
    });
    let busy = app.state.active_turn(id).is_some();
    item.also(&[texts.skills, texts.plugins, "MCP", "reset", "reload"]).off(busy)
}

/// What it is linked to.
pub fn links(app: &App, texts: &Texts) -> [Item; 2] {
    let link = Item::act("link-pull", &icons::LINK_2, texts.link_pull_to_thread, |app, _, tx| {
        app.ask_for_link(tx);
    });
    let show = Item::act("linked-items", &icons::LINK_2, texts.show_linked_items, |app, _, _| {
        app.show_beside(Tab::Links);
    });
    let none = app.own_links().next().is_none() && app.branch_link().is_none();
    [
        link.also(&[texts.pull_requests, "pr", "attach"]),
        show.also(&[texts.pull_requests, texts.issues, texts.linked, "prs"]).off(none),
    ]
}

/// What is said in it.
pub fn talk(app: &App, thread: &Thread, texts: &'static Texts) -> Vec<Item> {
    let mut items = Vec::new();
    // The keys take what stands beside the chat, if that has an address or a path.
    let beside = app.reference();
    if let Some(Reference::Words(what, words)) = &beside {
        let (what, copied) = (*what, words.clone());
        let copy = Item::act("copy-reference", &icons::LINK, what.said(texts).0, move |app, _, tx| {
            app.copy_words(what, copied.clone(), tx);
        });
        items.push(copy.about(&**words).keys(Shortcut::CopyThread));
    }
    if !app.chat.items().is_empty() {
        let find =
            Item::act("find", &icons::TEXT_SEARCH, texts.find_in_current, |app, _, tx| app.chat.find(tx));
        let id = thread.id;
        let copy = Item::act("copy-thread", &icons::LINK, texts.copy_this_thread, move |app, _, tx| {
            app.said_when_copied = Some(id);
            app.copy_thread(id, tx);
        });
        items.push(find.keys(Shortcut::Find).also(&[texts.find_in_thread]));
        let copy = copy.about(&*thread.title).also(&[texts.copy_thread]);
        items.push(if matches!(beside, Some(Reference::Words(..))) {
            copy
        } else {
            copy.keys(Shortcut::CopyThread)
        });
    }
    if app.chat.answer().is_some() {
        items.push(Item::act("copy-answer", &icons::COPY, texts.copy_answer, |app, _, tx| {
            if let Some(answer) = app.chat.answer() {
                tx.copy(answer);
            }
        }));
    }
    if app.state.active_turn(thread.id).is_some() {
        let stop = Item::act("stop", &icons::CIRCLE_STOP, texts.stop, |app, _, _| app.stop());
        items.push(stop.keys(Shortcut::Stop));
    }
    items
}

pub fn items(app: &App, thread: &Thread, texts: &Texts) -> Vec<Item> {
    let id = thread.id;
    let mut items = standing(app, thread, texts);
    items.push(Item::act("rename", &icons::PENCIL, texts.rename_thread, move |app, _, tx| {
        app.rename_in_sidebar(id, tx);
    }));
    if app.writer(Wish::Writer).is_some() {
        let comes = app.retitling.contains(&id);
        let name = if comes { texts.new_title_comes } else { texts.new_title };
        let retitle = does("retitle", &icons::REFRESH_CW, name, id, App::write_title);
        items.push(retitle.keys(Shortcut::Retitle).off(comes));
    }
    if app.can_mark_unread(id) {
        items.push(does("unread", &icons::MAIL_OPEN, texts.mark_unread, id, App::mark_unread));
    }
    let busy = app.state.active_turn(id).is_some();
    if !busy && app.can_move_thread(id) {
        items.push(does("move", &icons::ARROW_RIGHT_LEFT, texts.move_thread, id, App::ask_to_move));
    }
    if !busy && app.can_become_project(id) {
        items.push(does("into-project", &icons::FOLDER_PLUS, texts.into_project, id, App::become_project));
    }
    if !busy && app.can_relocate(id) {
        items.push(does("move-to", &icons::FOLDER, texts.move_to_project, id, App::ask_to_relocate));
    }
    if app.can_hand_over(id) {
        let there = Item::opens("hand-over", &icons::HAND_OVER, texts.continue_on, View::Goals(id));
        items.push(there.also(&[texts.hand_over_thread]));
    }
    if let Some(project) = overview::project(app, thread) {
        let only = app.first_of(project.id);
        let all = app.scoped() == [only];
        let name = if all {
            texts.show_all_projects.to_owned()
        } else {
            texts.filter_by.replacen("{}", &app.title_of(project), 1)
        };
        items.push(Item::act("filter", &icons::FOLDER_TREE, name, move |app, _, _| {
            app.limit_to(if all { Vec::new() } else { vec![only] });
        }));
    }
    items.push(Item::opens("settling", &icons::TIMER, texts.auto_settle, View::Settling(id)));
    items.push(Item::opens("copy", &icons::COPY, texts.copy, View::Copies(id)));
    items.extend(pulls(app, thread, texts));
    if app.shows_changes() && !app.chat.asked().is_empty() {
        let kept = app.chat.asked().last().is_some_and(|it| app.is_kept(*it));
        let name = if kept { texts.forget_files } else { texts.keep_files };
        items.push(Item::act("keep-files", &icons::PIN, name, |app, _, _| {
            if let Some(turn) = app.chat.asked().last() {
                app.keep_files(*turn);
            }
        }));
    }
    if !busy && app.can_remove_worktree(id) {
        items.push(does("worktree", &icons::FOLDER_X, texts.worktree_remove, id, App::remove_worktree));
    }
    if thread.state != ThreadState::Archived {
        items.push(does("archive", &icons::ARCHIVE, texts.archive_thread, id, App::archive).off(busy));
    }
    let delete = does("delete", &icons::TRASH_2, texts.delete, id, |app, id| app.ask_to_delete(vec![id]));
    items.push(delete.also(&[texts.delete_thread]));
    items
}

/// Where it stands in the list.
fn standing(app: &App, thread: &Thread, texts: &Texts) -> Vec<Item> {
    let id = thread.id;
    let (glyph, name) =
        if thread.pinned { (&icons::PIN_OFF, texts.unpin_thread) } else { (&icons::PIN, texts.pin_thread) };
    let mut items = vec![does("pin", glyph, name, id, App::pin).keys(Shortcut::Pin)];
    let away = shelf(app, thread);
    let back = |name| does("settle", &icons::CIRCLE_CHECK, name, id, |app, id| app.settle(id, false));
    items.push(match away {
        Shelf::Active | Shelf::Snoozed => {
            let settle =
                does("settle", &icons::CIRCLE_CHECK, texts.settle, id, |app, id| app.settle(id, true));
            settle.keys(Shortcut::Settle).off(app.state.active_turn(id).is_some())
        }
        Shelf::Settled => back(texts.unsettle).keys(Shortcut::Settle),
        Shelf::Archived => back(texts.bring_back),
    });
    if away == Shelf::Snoozed {
        items.push(does("wake", &icons::CLOCK, texts.wake, id, |app, id| app.wake_thread(id)));
    } else if app.can_snooze(id) {
        items.push(Item::opens("snooze", &icons::CLOCK, texts.snooze, View::Snooze(id)));
    }
    items
}

/// Only a branch of a project can have a pull request.
fn pulls(app: &App, thread: &Thread, texts: &Texts) -> Vec<Item> {
    if thread.project.is_none() {
        return Vec::new();
    }
    let watched = app.watches(thread.id);
    let (glyph, name) =
        if watched { (&icons::EYE_OFF, texts.unwatch_pull) } else { (&icons::EYE, texts.watch_pull) };
    let mut items = vec![does("watch", glyph, name, thread.id, App::toggle_watch)];
    if let Some(it) = app.shown_pull() {
        let open = Item::act("open-pull", &icons::GIT_PULL_REQUEST, texts.open_pull, |app, _, tx| {
            if let Some(pull) = app.shown_pull() {
                drop(tx.open_url(&pull.url));
            }
        });
        items.push(open.about(format!("#{} {}", it.number, it.title)));
    }
    if app.can_open_pull() {
        items.push(Item::act("write-pull", &icons::GIT_PULL_REQUEST, texts.write_pull, |app, _, tx| {
            app.start_pull(tx);
        }));
    }
    items
}

/// Until when it can be out of sight.
pub fn snoozes(app: &App, id: ThreadId, texts: &Texts) -> Vec<Item> {
    let presets = snooze::presets(app.now, &app.state.defaults.later, texts).into_iter().map(|it| {
        let until = it.until;
        let item = Item::act(it.key, &icons::CLOCK, it.name, move |app, _, _| app.snooze(vec![id], until));
        item.about(it.when.unwrap_or_default())
    });
    let own = Item::act("custom", &icons::CALENDAR_CLOCK, texts.custom, move |app, _, tx| {
        app.choose_snooze(vec![id], tx);
    });
    presets.chain([own]).collect()
}

pub fn settling(app: &App, id: ThreadId, texts: &Texts) -> Vec<Item> {
    let stays = app.state.threads.get(&id).is_some_and(|it| it.stays);
    let way = |key: &str, name, on: bool, chosen| {
        let item = Item::act(key, &icons::TIMER, name, move |app, _, _| app.settle_alone(id, on));
        item.end(if chosen { End::Current } else { End::Nothing })
    };
    vec![way("as-settings-say", texts.as_settings_say, true, !stays), way("never", texts.never, false, stays)]
}

/// Where it can go on.
pub fn goals(app: &App, id: ThreadId) -> Vec<Item> {
    let goals = app.goals(&app.home_of(Thing::Thread(id))).into_iter().enumerate();
    let item = |(at, it): (usize, Shown)| {
        let item = Item::act(&format!("goal-{at}"), it.picture, it.name, move |app, _, _| {
            app.open(id);
            app.continue_on(id, it.goal.clone());
        });
        it.first.into_iter().fold(item, Item::about)
    };
    goals.map(item).collect()
}

/// What can be taken from it.
pub fn copies(app: &App, id: ThreadId, texts: &Texts) -> Vec<Item> {
    let Some(thread) = app.state.threads.get(&id) else { return Vec::new() };
    let copy = |key: &str, glyph, name: &str, said: String| {
        let words = said.clone();
        Item::act(key, glyph, name, move |_, _, tx| tx.copy(words.clone())).about(said)
    };
    let shared = || app.repositories.get(&thread.project?)?.as_ref()?.branch.clone();
    let mut items = vec![copy("path", &icons::FOLDER, texts.path, thread.workdir.clone())];
    if let Some(branch) = thread.branch.clone().or_else(shared) {
        items.push(copy("branch", &icons::GIT_BRANCH, texts.branch_below, branch));
    }
    items.push(copy("id", &icons::HASH, texts.thread_id, id.to_string()));
    items
}
