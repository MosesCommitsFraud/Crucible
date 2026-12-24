//! What the tab of a side chat or a subagent shows: its conversation and a place to write in.

use crucible_chat::{Access, Around, GUTTER, transcript};
use crucible_kit::{Button, Kind, Link, Look, Size, duration, word};
use crucible_proto::{Delivery, RequestKind, Thread};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, KeyEvent, TextEdit, Tx, auto_grow, col, icon, row, spacer, text};

use crate::app::App;
use crate::emblem::account_sign;
use crate::overview::{Status, status};
use crate::picker::{effort_name, short_name};
use crate::picture_menu::image_at;
use crate::tabs::Tab;
use crate::usage::model_name;
use crate::view::CHAT;
use crate::{approval, composer, field, queue, sidebar};

/// The key of the place to write in.
pub const FIELD: &str = "aside-field";
const HEAD: f32 = 36.0;
const LINES: (usize, usize) = (2, 7);

/// Going back and branching off belong to the thread in the middle.
const ASIDE: Access<App> = Access {
    says_status: true,
    read: |app| &app.aside.chat,
    write: |app| &mut app.aside.chat,
    can_go_back: |_| false,
    can_branch_off: |_| false,
    can_rewind: |_, _| false,
    can_fork: |_, _| false,
    can_reply: |_| false,
    shows_changes: |_| false,
    image_at: |app, source| image_at(app, &app.aside()?.workdir, source),
    clip: |app, look, source| crate::previews::in_talk(app, look, &app.aside()?.workdir, source),
    has_answer: App::has_answer,
    show_answer: App::show_answer,
    follow,
    offer_link: |app, link, at| {
        if let Some(root) = app.aside().map(|it| it.workdir.clone()) {
            app.offer_link_in(&root, link, at);
        }
    },
    retry: App::retry_aside,
    run: |app, command, tx| {
        settle_in(app, tx);
        app.run_in_terminal(command, tx);
    },
    sign_in: |app, server| {
        if let Some((project, account)) = app.aside().map(|it| (it.project, it.account.clone())) {
            app.sign_in_as(server, project, &account);
        }
    },
    ..CHAT
};

/// Files and terminals are those of the open thread, so one that works elsewhere has to be opened first.
fn settle_in(app: &mut App, _: &mut Tx) {
    let Some(aside) = app.aside() else { return };
    if app.thread().is_some_and(|it| it.workdir != aside.workdir) {
        app.open(aside.id);
    }
}

fn follow(app: &mut App, link: Link, tx: &mut Tx) {
    if matches!(link, Link::File(_)) {
        settle_in(app, tx);
    }
    app.follow_link(link, tx);
}

pub fn pane(app: &App, look: &Look) -> El {
    let page = col().key("aside").w_full().grow(1.0).min_h(0.0);
    let Some(thread) = app.aside() else {
        return page.child(text(look.texts.side_chat_gone).key("gone").font(font::UI).padding(16.0));
    };
    let wide = app.panel_width();
    let around = Around { before: from(app, look, thread), after: Some(waiting) };
    page.child(head(app, look, thread))
        .child(transcript(&app.aside.chat, look, app.now, wide, ASIDE, around))
        .child(composer(app, look, thread))
}

fn head(app: &App, look: &Look, thread: &Thread) -> El {
    let (t, texts, id) = (&look.theme.t, look.texts, thread.id);
    let side = app.is_side_chat(thread);
    let title = title(app, thread, look);
    let button = |glyph, name: &'static str| {
        let kind = if side { Kind::Ghost } else { Kind::GhostMuted };
        Button::sign(glyph, name).kind(kind).size(Size::Xs).help(name)
    };
    let small = |it: String| text(it).font(font::TINY);
    let state = (!side).then(|| {
        let (said, ink, since) = match status(app, thread) {
            Status::Working(since) => (texts.says_working, t.info, Some(since)),
            Status::Failed => (texts.failed, t.destructive, None),
            Status::Permission | Status::Question | Status::Plan => (texts.awaits_answer, t.warning, None),
            Status::Limited | Status::Idle(_) => (texts.todo_done, t.muted_foreground, None),
        };
        let took = since.map(|it| small(format!("· {}", duration(texts, app.now.saturating_sub(it)))));
        row()
            .key("state")
            .gap(4.0)
            .center_y()
            .child(small(said.to_owned()).color(ink))
            .children(took.map(|it| it.key("took").color(t.muted_foreground)))
    });
    let main = (!side).then(|| {
        let main = button(&icons::ARROW_UP_RIGHT, texts.open_in_main);
        main.build(look, move |app: &mut App| app.open(id)).key("main")
    });
    let delete = side.then(|| {
        let delete = button(&icons::TRASH, texts.delete_side_chat);
        delete.build(look, move |app: &mut App| app.ask_to_delete(vec![id])).key("delete")
    });
    let add = side.then(|| {
        let said = !thread.title.is_empty();
        let help = if said { texts.adds_side_chat } else { texts.adds_once_said };
        let add = Button::new(texts.add_to_chat).kind(Kind::Ghost).size(Size::Xs).enabled(said).help(help);
        add.build(look, move |app: &mut App, tx: &mut Tx| app.add_side_chat(id, tx)).key("add")
    });
    let close = button(&icons::X, if side { texts.close_side_chat } else { texts.close });
    let close = close.build(look, move |app: &mut App| app.close_tabs(vec![Tab::Thread(id)])).key("close");
    row()
        .key("head")
        .w_full()
        .h(HEAD)
        .pl(12.0)
        .pr(4.0)
        .gap(4.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border)
        .child(
            text(title.to_owned())
                .key("title")
                .font(font::SMALL_MEDIUM)
                .color(t.foreground)
                .truncate()
                .shrink(),
        )
        .child(spacer())
        .children(state)
        .children(main)
        .children(add)
        .children(delete)
        .child(close)
}

/// What the agent of the tab waits for.
fn waiting(app: &App, look: &Look) -> Vec<El> {
    let Some(thread) = app.aside() else { return Vec::new() };
    let id = thread.id;
    let asks = |it: &crucible_proto::Request| matches!(it.kind, RequestKind::Question { .. });
    let question = app.state.requests_of(id).any(asks).then(|| {
        let said = text(look.texts.awaits_answer).key("said").font(font::UI);
        let open =
            word(look, look.texts.open_in_main).key("answer").on_press(move |app: &mut App| app.open(id));
        row()
            .key("question")
            .w_full()
            .gap(8.0)
            .center_y()
            .child(icon(&icons::MESSAGE_CIRCLE, size::ICON).color(look.theme.t.warning).a11y_hidden())
            .child(said.color(look.theme.t.muted_foreground))
            .child(open)
    });
    let queued = queue::waiting(app, thread, None, app.steers_aside(), look);
    approval::cards(app, look, id).chain(question).chain(queued).collect()
}

/// The menus of those cards.
pub fn menus(app: &App, look: &Look, layer: &mut Vec<El>) {
    if let Some(id) = app.aside().map(|it| it.id) {
        approval::menus_beside(app, look, id, layer);
    }
}

fn composer(app: &App, look: &Look, thread: &Thread) -> El {
    let (texts, t, id) = (look.texts, &look.theme.t, thread.id);
    let blank = TextEdit::new("");
    let edit = app.drafts.get(&Some(id)).unwrap_or(&blank);
    let input = field::plain(app, edit, "aside", look)
        .label(texts.message)
        .placeholder(texts.message_aside, t.muted_foreground)
        .on_edit(move |app: &mut App| app.drafts.entry(Some(id)).or_insert_with(|| TextEdit::new("")))
        .on_pill_press(|app: &mut App, id, _, tx| {
            if let Some(named) = field::chips::thread(id) {
                app.open_named(Some(named.thread), tx);
                return true;
            }
            let Some(quote) = field::chips::quote(id) else { return false };
            app.show_answer(quote.item, tx);
            true
        })
        .on_submit(|app: &mut App, _| app.send_aside(app.delivery_aside(false)));
    let input = col()
        .key("write")
        .w_full()
        .px(16.0 - field::EDGE)
        .pt(17.0)
        .pb(8.0)
        .role("textbox")
        .child(auto_grow(input, LINES.0, LINES.1))
        .on_key_preview(|app: &mut App, key: &KeyEvent, _| app.enter_aside(key));
    let works = app.state.active_turn(id).is_some();
    let model = model(app, look, thread);
    let changing = app.changing(id).is_some();
    let button = if works && !changing && !app.can_send_aside() {
        composer::stop(look, size::SEND, move |app: &mut App| app.stop_thread(id))
    } else {
        let says = match app.delivery_aside(false) {
            _ if changing => (texts.update_queued, &icons::CHECK),
            _ if !works => (texts.send, &icons::ARROW_UP),
            Delivery::Steer => (texts.steer, &icons::CORNER_UP_RIGHT),
            Delivery::Queue | Delivery::Fresh => (texts.queue, &icons::LIST_PLUS),
        };
        composer::send(look, size::SEND, says, app.can_send_aside(), |app: &mut App| {
            app.send_aside(app.delivery_aside(false));
        })
    };
    let foot = row()
        .key("foot")
        .w_full()
        .h(size::SEND)
        .px(9.0)
        .mb(9.0)
        .gap(8.0)
        .center_y()
        .child(spacer())
        .child(model)
        .child(button);
    let field = composer::face(look, false).key(FIELD).cursor(Cursor::Text).child(input).child(foot);
    row().key("dock").w_full().px(GUTTER).pb(20.0).justify_center().child(field.max_w(look.chat).shrink())
}

/// Which model answers here. It is the one of the thread the side chat came from.
fn model(app: &App, look: &Look, thread: &Thread) -> El {
    let t = &look.theme.t;
    let account = app.accounts.iter().find(|it| it.id == thread.account);
    // Without one of its own it is the first, which is the agent's choice.
    let models = account.map(|it| &it.models);
    let first = models.and_then(|it| it.first()).filter(|_| thread.model.is_none());
    let known = models.and_then(|it| it.iter().find(|it| Some(&it.id) == thread.model.as_ref())).or(first);
    let name = known.map(|it| short_name(&it.name).to_owned());
    let name = name.unwrap_or_else(|| model_name(account, thread.model.as_deref(), look.texts));
    let effort = thread.effort.as_deref().map(|it| effort_name(Some(it), look.texts));
    let word = |it: String, ink| text(it).font(font::UI_MEDIUM).color(ink);
    row()
        .key("model")
        .min_w(0.0)
        .shrink()
        .gap(6.0)
        .center_y()
        .children(account.map(|it| account_sign(app, it, t.background, look, 16.0)))
        .child(word(name, t.foreground.alpha(0.8)).truncate().shrink())
        .children(effort.map(|it| word(it, t.muted_foreground).ml(-2.0)))
}

/// Where it came from, as its first line.
fn from(app: &App, look: &Look, thread: &Thread) -> Option<El> {
    let side = app.is_side_chat(thread);
    let of = if side { thread.side } else { app.tasks.get(&thread.id).copied() };
    let of = app.state.threads.get(&of?)?;
    let (t, texts) = (&look.theme.t, look.texts);
    let (sign, says) =
        if side { (&icons::MESSAGES_SQUARE, texts.context_from) } else { (&icons::AGENT, texts.subagent_of) };
    let word = |it: &str, ink| text(it.to_owned()).font(font::CHAT).color(ink);
    let line = row().key("from").w_full().px(6.0).py(6.0).gap(10.0).center_y();
    let line = line.child(icon(sign, size::ICON).color(t.icon_muted).a11y_hidden());
    let title = word(sidebar::title_of(of, look), t.muted_foreground.alpha(0.7)).truncate().shrink();
    Some(line.child(row().min_w(0.0).shrink().gap(6.0).child(word(says, t.muted_foreground)).child(title)))
}

/// A side chat has no name until something was asked in it.
pub fn title<'a>(app: &App, thread: &'a Thread, look: &Look) -> &'a str {
    if app.is_side_chat(thread) && thread.title.is_empty() {
        look.texts.side_chat
    } else {
        sidebar::title_of(thread, look)
    }
}
