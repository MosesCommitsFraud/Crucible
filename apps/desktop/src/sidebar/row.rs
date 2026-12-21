//! A thread in the list: below its project, as a card that says its project itself, or as a low line.

use std::time::Duration;

use crucible_kit::{Button, Kind, Look, Size};
use crucible_proto::{Terminal, TerminalPlace, Thread, ThreadId};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Icon, Tx, col, el, icon, row, spacer, text};
use rune_kit::TextInput;

use super::{RING, menu, state};
use crate::app::App;
use crate::emblem::{self, emblem};
use crate::others::Thing;
use crate::overview::{self, Below, Shelf, Status};
use crate::{pull, snooze};

/// Where the title starts, below the name of its project.
const NESTED: f32 = 36.0;

/// How long the pointer rests on a thread before its card comes, and how long that stays without it.
const CARD_AFTER: Duration = Duration::from_millis(500);
const CARD_FOR: Duration = Duration::from_millis(80);

/// What the card of a thread stands beside.
pub fn anchor(thread: ThreadId) -> String {
    format!("row-of-{thread}")
}

/// How high the row of a thread below its project is.
pub fn high(app: &App) -> f32 {
    if app.settings.below == Below::Nothing { size::THREAD_LOW } else { size::THREAD }
}

/// Whether nothing asks for a look at it, so that it steps back behind the others.
fn recedes(app: &App, thread: &Thread) -> bool {
    if app.open == Some(thread.id) || app.list.marks.has(thread.id) {
        return false;
    }
    match overview::status(app, thread) {
        Status::Working(_) => true,
        Status::Question | Status::Plan | Status::Failed => false,
        Status::Permission | Status::Idle(_) => !thread.unread && !overview::woke(app, thread),
    }
}

/// The surface of a row with all that a press on it does.
fn surface(app: &App, thread: &Thread, face: El, look: &Look) -> El {
    let (t, id) = (&look.theme.t, thread.id);
    let open = app.open == Some(id);
    let marked = app.list.marks.has(id);
    let said = state::describe(overview::status(app, thread), thread.unread, app.now, look);
    let face = face.key(id.to_string()).w_full().radius(size::SMALL_ROW_RADIUS);
    // A press belongs to the field now.
    if app.list.renaming.as_ref().is_some_and(|it| it.0 == id) {
        return if open { face.fill(t.row_active) } else { face };
    }
    let face = face
        .cursor(Cursor::Pointer)
        .a11y_selected(open || marked)
        .focusable(true)
        .focus_ring(RING.0, RING.1, look.focus)
        .hover_group()
        .role("treeitem")
        .label(format!("{}, {said}", titled(thread, look)))
        .hover_delays(CARD_AFTER, CARD_FOR)
        .on_hover_change(move |app: &mut App, inside, _| app.point_at_thread(id, inside))
        .on_press(move |app: &mut App, tx: &mut Tx| app.press_thread(id, tx.mods()))
        .on_secondary_press(move |app: &mut App, at, _| app.list.menu = Some((id, at)));
    let face = match (open, marked) {
        (true, _) => face.fill(t.row_active),
        (false, true) => face.fill(t.row_selected),
        (false, false) => face.hover(t.row_hover),
    };
    // White on almost white needs an edge.
    let face = if (open || marked) && !look.theme.dark {
        face.border(1.0, t.sidebar_border.alpha(t.sidebar_border.a * 0.7))
    } else {
        face
    };
    let works = recedes(app, thread) && matches!(overview::status(app, thread), Status::Working(_));
    let face = if works { face.group_opacity(0.7, 1.0) } else { face };
    face.child(el().key(anchor(id)).absolute(0.0, 0.0).w_full().h_full())
}

fn titled<'a>(thread: &'a Thread, look: &Look) -> &'a str {
    if thread.title.is_empty() { look.texts.new_thread } else { &thread.title }
}

fn title(app: &App, thread: &Thread, look: &Look) -> El {
    if let Some(field) = rename(app, thread, look) {
        return field;
    }
    let ink = look.theme.t.sidebar_foreground;
    let title = text(titled(thread, look).to_owned()).key("title").truncate().grow(1.0).shrink();
    if recedes(app, thread) {
        title.font(font::UI).color(ink.alpha(0.75)).group_color(ink)
    } else {
        title.font(font::UI_MEDIUM).color(ink)
    }
}

fn pin(look: &Look) -> El {
    let color = look.theme.t.sidebar_muted.alpha(0.65);
    icon(&icons::PIN, 12.0).key("pinned").color(color).label(look.texts.pin)
}

/// What a row shows at its right end, and what takes its place under the pointer.
fn end(app: &App, thread: &Thread, shown: El, look: &Look) -> El {
    let id = thread.id;
    let place = row().key("end").h(24.0).min_w(32.0).justify_end().center_y();
    let number = app.list.numbered.iter().position(|it| *it == id);
    if let Some(at) = number {
        let number = text((at + 1).to_string()).key("number").font(font::SMALL_MEDIUM);
        return place.child(number.color(look.theme.t.sidebar_foreground).a11y_hidden());
    }
    let renamed = app.list.renaming.as_ref().is_some_and(|it| it.0 == id);
    let Some((glyph, side, label, act)) = action(app, thread, look).filter(|_| !renamed) else {
        return place.child(shown);
    };
    // The menu of the row holds what it does, so Tab passes it by.
    let button = Button::sign(glyph, label)
        .kind(Kind::GhostMuted)
        .size(Size::Xs)
        .sign_size(side)
        .build(look, move |app: &mut App| act(app, id))
        .key("aside")
        .tab_index(-1);
    let over = row()
        .key("over")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .justify_end()
        .center_y()
        .group_opacity(0.0, 1.0)
        .child(button.mr(-6.0));
    place.child(shown.group_opacity(1.0, 0.0)).child(over)
}

type Act = (&'static Icon, f32, &'static str, fn(&mut App, ThreadId));

/// The one thing that is done most with a thread that lies there.
fn action(app: &App, thread: &Thread, look: &Look) -> Option<Act> {
    let texts = look.texts;
    match overview::shelf(app, thread) {
        Shelf::Active if app.state.active_turn(thread.id).is_some() => None,
        Shelf::Active => Some((&icons::CHECK, 12.0, texts.settle, |app, id| app.settle(id, true))),
        Shelf::Snoozed => Some((&icons::ALARM_CLOCK_OFF, 12.0, texts.wake, |app, id| app.wake_thread(id))),
        Shelf::Settled => Some((&icons::UNDO_2, 14.0, texts.unsettle, |app, id| app.settle(id, false))),
        Shelf::Archived => Some((&icons::UNDO_2, 14.0, texts.bring_back, |app, id| app.settle(id, false))),
    }
}

/// Below its project.
pub fn nested(app: &App, thread: &Thread, look: &Look) -> El {
    let first =
        row().key("top").w_full().h(24.0).gap(10.0).center_y().child(title(app, thread, look)).child(end(
            app,
            thread,
            state::slot(app, thread, 12.0, false, look),
            look,
        ));
    let face = col().h(high(app)).pl(NESTED).pr(10.0).justify_center().gap(2.0);
    surface(app, thread, face, look).child(first).children(about(app, thread, look))
}

/// With its project, for a place that does not say it.
pub fn card(app: &App, thread: &Thread, look: &Look) -> El {
    let t = &look.theme.t;
    let project = overview::project(app, thread);
    let first = row()
        .key("top")
        .w_full()
        .h(16.0)
        .gap(6.0)
        .center_y()
        .child(sign(app, thread, 16.0, look))
        .children(thread.pinned.then(|| pin(look)))
        .children(project.map(|it| {
            text(it.name.clone())
                .key("project")
                .font(font::SMALL)
                .color(t.secondary_label)
                .truncate()
                .shrink()
        }))
        .child(spacer())
        .child(end(app, thread, state::slot(app, thread, 14.0, true, look), look));
    let face = col().h(size::THREAD_CARD).px(10.0).pt(10.0).pb(8.0);
    surface(app, thread, face, look)
        .child(first)
        .child(row().key("second").w_full().h(20.0).mt(6.0).child(title(app, thread, look)))
        .children(about(app, thread, look).map(|it| it.mt(2.0)))
}

/// One line for what was put away or found.
pub fn slim(app: &App, thread: &Thread, look: &Look) -> El {
    let t = &look.theme.t;
    let shelf = overview::shelf(app, thread);
    let away = shelf != Shelf::Active && app.open != Some(thread.id);
    let sign = sign(app, thread, 16.0, look);
    let sign = if away { sign.grayscale(1.0).group_opacity(0.4, 1.0) } else { sign };
    let title = if let Some(field) = rename(app, thread, look) {
        field
    } else if away {
        let title = text(titled(thread, look).to_owned()).key("title").font(font::UI);
        title.color(t.secondary_label).group_color(t.sidebar_foreground).truncate().grow(1.0).shrink()
    } else {
        title(app, thread, look)
    };
    let shown = match thread.snoozed_until.filter(|_| shelf == Shelf::Snoozed) {
        Some(until) => {
            let left = snooze::left(until, app.now);
            row()
                .key("state")
                .gap(4.0)
                .center_y()
                .a11y_hidden()
                .child(icon(&icons::ALARM_CLOCK, 12.0).color(t.info_foreground))
                .child(text(left).key("time").font(font::SMALL).color(t.info_foreground))
        }
        None => state::slot(app, thread, 12.0, false, look),
    };
    surface(app, thread, row().h(size::THREAD_LOW).px(10.0).gap(10.0).center_y(), look)
        .child(sign)
        .child(title)
        .children(thread.pinned.then(|| pin(look)))
        .child(end(app, thread, shown, look))
}

/// What the project of a thread is recognised by.
fn sign(app: &App, thread: &Thread, side: f32, look: &Look) -> El {
    match overview::project(app, thread) {
        Some(project) => emblem(app, project, look, side),
        None => icon(&icons::FOLDER, side).color(super::quiet(look)).a11y_hidden(),
    }
}

/// The line below the title: where it works, or what the user wants there instead, and what belongs to it.
fn about(app: &App, thread: &Thread, look: &Look) -> Option<El> {
    let t = &look.theme.t;
    if app.settings.below == Below::Nothing {
        return None;
    }
    let machine = || match app.machine_of(Thing::Thread(thread.id)) {
        Some(other) => (&icons::SERVER, other),
        None => (&icons::MONITOR, app.here.as_str()),
    };
    let place = || match thread.branch.as_deref() {
        Some(branch) => (&icons::GIT_BRANCH, branch),
        None => machine(),
    };
    let (glyph, said) = match app.settings.below {
        Below::Nothing | Below::Machine => machine(),
        Below::Branch => place(),
        Below::Step => match app.list.steps.get(&thread.id) {
            Some(step) => (&icons::LIST_DETAILS, step.as_str()),
            None => place(),
        },
    };
    let small = |said: String| text(said).font(font::SMALL).color(t.secondary_label);
    let here = |it: &&Terminal| it.place == TerminalPlace::Thread { thread: thread.id } && !it.ended;
    let running = app.terminals.iter().filter(here).count();
    let terminals = (running > 0).then(|| {
        let sign = icon(&icons::SQUARE_TERMINAL, 14.0).color(t.success_foreground);
        row().key("terminals").center_y().label(look.texts.terminal).child(sign)
    });
    let helpers =
        app.tasks.iter().filter(|(of, giver)| **giver == thread.id && app.state.active_turn(**of).is_some());
    let helpers = helpers.count();
    let helpers = (helpers > 0).then(|| {
        let sign = icon(&icons::BOT, 14.0).color(t.muted_foreground).a11y_hidden();
        row().key("helpers").gap(4.0).center_y().child(sign).child(small(helpers.to_string()))
    });
    let pull = app.list.pulls.get(&thread.id).map(|it| {
        let (glyph, color, _, label) = pull::signs(it, look);
        let number = text(it.number.to_string()).font(font::SMALL).color(color).a11y_hidden();
        let sign = icon(glyph, 12.0).color(color).a11y_hidden();
        row().key("pull").gap(2.0).center_y().label(label).child(sign).child(number)
    });
    let agent =
        app.account_of(thread).map(|it| emblem::agent_in(&it.provider, t.secondary_label, 14.0).opacity(0.6));
    Some(
        row()
            .key("about")
            .w_full()
            .h(16.0)
            .gap(6.0)
            .center_y()
            .child(icon(glyph, 14.0).key("sign").color(t.muted_foreground).a11y_hidden())
            .child(small(said.to_owned()).key("below").truncate().shrink())
            .child(spacer())
            .children(terminals)
            .children(helpers)
            .children(pull)
            .children(agent),
    )
}

/// The field for another name, in the place of the title. The rest of the row stays as it was.
fn rename(app: &App, thread: &Thread, look: &Look) -> Option<El> {
    let (_, title) = app.list.renaming.as_ref().filter(|it| it.0 == thread.id)?;
    let t = &look.theme.t;
    let field = TextInput::new(title)
        .plain()
        .label(look.texts.rename_thread)
        .text_style(font::UI_MEDIUM)
        .height(20.0)
        .width(None)
        .select_all_on_focus(true)
        .on_edit(|app: &mut App| match &mut app.list.renaming {
            Some((_, title)) => title,
            None => &mut app.list.search,
        })
        .on_submit(|app: &mut App, _| app.rename())
        .on_focus_change(|app: &mut App, inside, _| {
            if !inside {
                app.rename();
            }
        })
        .build(&look.theme.kit)
        .key(menu::RENAME)
        .ml(-7.0)
        .mr(-7.0);
    Some(
        row()
            .key("rename")
            .h(20.0)
            .mx(-4.0)
            .grow(1.0)
            .min_w(0.0)
            .center_y()
            .radius(size::SMALL_RADIUS)
            .fill(t.background)
            .border(1.0, t.sidebar_foreground)
            .clip_rounded(size::SMALL_RADIUS)
            .child(field)
            .on_escape(|app: &mut App, _| app.list.renaming = None),
    )
}

impl App {
    fn point_at_thread(&mut self, thread: ThreadId, inside: bool) {
        if inside {
            self.list.pointed = Some(thread);
        } else if self.list.pointed == Some(thread) {
            self.list.pointed = None;
        }
    }
}
