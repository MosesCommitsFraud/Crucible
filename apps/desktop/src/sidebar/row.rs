//! A thread in the list: below its project, as a card that says its project itself, or as a low line.

use std::time::Duration;

use crucible_kit::{Button, Kind, Look, Size};
use crucible_proto::{LinkKey, LinkedItem, Thread, ThreadId};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Icon, Key, KeyEvent, Mods, Tx, col, el, icon, row, text};
use rune_kit::TextInput;

use super::facts::Facts;
use super::layout::{Layout, Part};
use super::state::{Room, Slot};
use super::{RING, entry, menu, parts, state, unsent};
use crate::app::App;
use crate::overview::{self, Shelf};
use crate::snooze;
use crate::sweep;
use crate::tabs::Tab;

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
    if app.settings.two_lines { size::THREAD } else { size::THREAD_LOW }
}

/// How wide a row of the list is.
fn wide(app: &App) -> f32 {
    super::wide(app) - 2.0 * size::INSET
}

/// The surface of a row with all that a press on it does. A `tinted` one shows by its ground that something in it was
/// not sent.
pub fn surface(app: &App, thread: &Thread, facts: &Facts, face: El, tinted: bool, look: &Look) -> El {
    let (t, id) = (&look.theme.t, thread.id);
    let open = app.open == Some(id);
    let marked = app.list.marks.has(id);
    let mut said = state::describe(facts, look);
    // A row that says no word for its state says more on its second line.
    if !tinted {
        said = format!("{said}, {}", entry::told(app, facts, look));
    }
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
        .on_double_press(move |app: &mut App, tx: &mut Tx| {
            if tx.mods() == Mods::NONE {
                app.rename_in_sidebar(id, tx);
            }
        })
        .on_key(move |app: &mut App, key: &KeyEvent, tx: &mut Tx| {
            let renames = is_rename(key) && tx.key_on_focused();
            if renames {
                app.rename_in_sidebar(id, tx);
            }
            renames
        })
        .on_pressing_change(move |app: &mut App, pressing, tx: &mut Tx| app.rest_on(id, pressing, tx))
        .on_drop_files(move |app: &mut App, files, _| app.hand_files(id, files))
        .on_secondary_press(move |app: &mut App, at, _| app.list.menu = Some((id, at)));
    let face = lit(face, facts, open, tinted, look);
    face.child(el().key(anchor(id)).absolute(0.0, 0.0).w_full().h_full())
}

/// The key that renames what is chosen, as in the lists of the system.
fn is_rename(key: &KeyEvent) -> bool {
    key.key == Key::Function(2) && key.mods == Mods::NONE
}

pub fn titled<'a>(thread: &'a Thread, look: &Look) -> &'a str {
    if thread.title.is_empty() { look.texts.new_thread } else { &thread.title }
}

/// The ground of a row, by whether its thread is open or chosen.
pub fn lit(face: El, facts: &Facts, open: bool, tinted: bool, look: &Look) -> El {
    let t = &look.theme.t;
    let face = match (open, facts.lit) {
        (true, _) => face.fill(t.row_active),
        (false, true) => face.fill(t.row_selected),
        (false, false) if tinted && facts.unsent => unsent::ground(face, look),
        (false, false) => face.hover(t.row_hover),
    };
    // White on almost white needs an edge.
    let face = if facts.lit && !look.theme.dark {
        face.border(1.0, t.sidebar_border.alpha(t.sidebar_border.a * 0.7))
    } else {
        face
    };
    if tinted && parts::faint(facts) { face.group_opacity(0.7, 1.0) } else { face }
}

/// What a row shows at its right end, unless that stands elsewhere, and what takes its place under the pointer.
pub fn end(app: &App, thread: &Thread, shown: Option<Slot>, look: &Look) -> El {
    let id = thread.id;
    let (shown, unsaid) = shown.map_or((None, None), |it| (Some(it.shown), it.unsaid));
    let number = app.list.numbered.iter().position(|it| *it == id);
    if let Some(at) = number {
        return self::number(at + 1, look);
    }
    if let Some(badge) = sweep::badge(app, id, look) {
        return place().child(badge);
    }
    let renamed = app.list.renaming.as_ref().is_some_and(|it| it.0 == id);
    let act = action(app, thread, look).filter(|_| !renamed);
    let button = act.map(|(glyph, side, label, act)| {
        // It covers the picture of the state, whose word is told here then.
        let help = unsaid.map_or_else(|| label.to_owned(), |it| format!("{it}\n{label}"));
        let button = aside(glyph, label).sign_size(side).help(&help);
        sweep::starts(id, button.build(look, move |app: &mut App| act(app, id)))
    });
    let woke = shown.is_some() && state::says_woke(&Facts::of(app, thread), look);
    let shown = shown.unwrap_or_else(|| row().key("state"));
    if woke {
        let said = look.texts.woke_dismiss;
        let seen = row().key("woke").h(24.0).center_y().radius(size::SMALL_RADIUS).cursor(Cursor::Pointer);
        let seen = seen.role("button").label(said).help(said).focusable(true).tab_index(-1).child(shown);
        let seen = seen.on_press(move |app: &mut App| app.wake_thread(id));
        // What else can be done stands beside it, as it must stay to be pressed.
        let button = button.filter(|_| app.list.pointed == Some(id));
        return place()
            .gap(4.0)
            .child(seen)
            .children(button.map(|it| it.key("aside").tab_index(-1).mr(-6.0)));
    }
    let drop = (app.open != Some(id) && app.has_unsent(id) && !renamed)
        .then(|| unsent::discard(look, move |app: &mut App| app.discard_draft_of(id)));
    let Some(drop) = drop else { return swaps(shown, button) };
    swaps(shown, Some(row().gap(2.0).child(drop.key("discard").tab_index(-1)).children(button)))
}

/// The end of a row while its number can be pressed.
pub fn number(number: usize, look: &Look) -> El {
    let number = text(number.to_string()).key("number").font(font::SMALL_MEDIUM);
    place().child(number.color(look.theme.t.sidebar_foreground).a11y_hidden())
}

/// The button that takes the place of what the end of a row shows.
pub fn aside<'a>(glyph: &'static Icon, label: &'a str) -> Button<'a> {
    Button::sign(glyph, label).kind(Kind::GhostMuted).size(Size::Xs)
}

/// The end of a row, with a button in its place under the pointer.
pub fn swaps(shown: El, button: Option<El>) -> El {
    let place = place();
    let Some(button) = button else { return place.child(shown) };
    let over = row()
        .key("over")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .justify_end()
        .center_y()
        .group_opacity(0.0, 1.0)
        // The menu of the row holds what it does, so Tab passes it by.
        .child(button.key("aside").tab_index(-1).mr(-6.0));
    place.child(shown.group_opacity(1.0, 0.0)).child(over)
}

fn place() -> El {
    row().key("end").h(24.0).min_w(32.0).justify_end().center_y()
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
    let (facts, layout) = (Facts::of(app, thread), &app.list.layout);
    let title = rename(app, thread, look).unwrap_or_else(|| parts::title(&facts, false, look));
    let first = row().key("top").w_full().h(24.0).gap(parts::APART).center_y();
    let pin = facts.pinned.then(|| parts::pin(look));
    let first = first.children(parts::unsent(&facts, look)).child(title).children(pin);
    let marks = usize::from(facts.pinned) + usize::from(facts.unsent);
    // Without the name of the project above it there is nothing to stand below.
    let start = if app.railed().is_some() { 10.0 } else { NESTED };
    let face = col().pl(start).pr(10.0).justify_center().gap(2.0);
    let left = wide(app) - start - 10.0 - parts::APART - marks as f32 * (parts::MARK + parts::APART);
    let end = |taken: f32| {
        let room = Room::beside(parts::titled(&facts, look), font::UI_MEDIUM, left - taken);
        end(app, thread, Some(state::slot(&facts, 12.0, false, room, look)), look)
    };
    let face = if app.settings.two_lines {
        let (beside, taken, below) = parts::nested(app, &facts, left, look);
        let high = if below.is_some() { size::THREAD } else { size::THREAD_LOW };
        face.h(high).child(first.children(beside).child(end(taken))).children(below)
    } else {
        let programs = programs(&facts, layout, look);
        let end = end(if programs.is_some() { 14.0 + parts::APART } else { 0.0 });
        face.h(size::THREAD_LOW).child(first.children(programs).child(end))
    };
    surface(app, thread, &facts, face, true, look)
}

/// Where a row has only one line, it still says that something runs, unless the user hid that.
fn programs(facts: &Facts, layout: &Layout, look: &Look) -> Option<El> {
    (facts.terminals && layout.has(Part::Terminals)).then(|| parts::terminals(look))
}

/// With its project, for a place that does not say it.
pub fn card(app: &App, thread: &Thread, look: &Look) -> El {
    let facts = Facts::of(app, thread);
    let end = |shown| end(app, thread, shown, look);
    let face = parts::card(app, &facts, wide(app), rename(app, thread, look), end, look);
    surface(app, thread, &facts, face, true, look)
}

/// One line for what was put away or found.
pub fn slim(app: &App, thread: &Thread, look: &Look) -> El {
    let (t, facts) = (&look.theme.t, Facts::of(app, thread));
    let shelf = overview::shelf(app, thread);
    let away = shelf != Shelf::Active && app.open != Some(thread.id);
    let sign = parts::sign(app, &facts, 16.0, look);
    let sign = if away { sign.grayscale(1.0).group_opacity(0.4, 1.0) } else { sign };
    let title = rename(app, thread, look).unwrap_or_else(|| {
        let title = parts::title(&facts, false, look);
        if !away {
            return title;
        }
        title.font(font::UI).color(t.secondary_label).group_color(t.sidebar_foreground)
    });
    let shown = match thread.snoozed_until.filter(|_| shelf == Shelf::Snoozed) {
        Some(until) => {
            let left = snooze::left(until, app.now);
            let shown = row()
                .key("state")
                .gap(4.0)
                .center_y()
                .a11y_hidden()
                .child(icon(&icons::ALARM_CLOCK, 12.0).color(t.info_foreground))
                .child(text(left).key("time").font(font::SMALL).color(t.info_foreground));
            Slot { shown, unsaid: None }
        }
        None => {
            let programs = facts.terminals && app.list.layout.has(Part::Terminals);
            let marks = [app.railed().is_none(), facts.unsent, thread.pinned, programs];
            let marks = marks.into_iter().filter(|it| *it).count() as f32;
            let left = wide(app) - 20.0 - parts::APART - marks * (16.0 + parts::APART);
            let room = Room::beside(parts::titled(&facts, look), font::UI_MEDIUM, left);
            state::slot(&facts, 12.0, false, room, look)
        }
    };
    let face = row()
        .h(size::THREAD_LOW)
        .px(10.0)
        .gap(10.0)
        .center_y()
        // Where only one project is shown nobody asks which one it is.
        .children(app.railed().is_none().then_some(sign))
        .children(parts::unsent(&facts, look))
        .child(title)
        .children(thread.pinned.then(|| parts::pin(look)))
        .children(programs(&facts, &app.list.layout, look))
        .child(end(app, thread, Some(shown), look));
    surface(app, thread, &facts, face, true, look)
}

/// The field for another name, in the place of the title. The rest of the row stays as it was.
pub fn rename(app: &App, thread: &Thread, look: &Look) -> Option<El> {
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
    /// Shows the pull request in a thread's row where the user likes to have it. Held while clicking, the command key
    /// leads out in any case.
    pub fn open_pull_of(&mut self, thread: ThreadId, tx: &mut Tx) {
        let Some(pull) = self.list.pulls.get(&thread).cloned() else { return };
        let project = self.state.threads.get(&thread).and_then(|it| it.project);
        if let Some(project) = project.filter(|_| self.settings.opens_pulls && !tx.mods().cmd) {
            self.open(thread);
            self.show_beside(Tab::Pull(project, pull.number));
        } else {
            drop(tx.open_url(&pull.url));
        }
    }

    /// The same for one that the thread is linked to.
    pub fn open_linked_of(&mut self, thread: ThreadId, of: LinkKey, tx: &mut Tx) {
        let out = !self.settings.opens_pulls || tx.mods().cmd;
        match self.linked_item(of).filter(|_| out) {
            Some(LinkedItem::Pull(it)) => drop(tx.open_url(&it.url)),
            _ => {
                self.open(thread);
                self.show_beside(Tab::Pull(of.project, of.number));
            }
        }
    }

    /// The key to rename means the open thread right after a press on its row, although the keyboard is elsewhere.
    pub fn rename_pressed(&mut self, key: &KeyEvent, tx: &mut Tx) -> bool {
        if matches!(key.key, Key::Modifier { .. }) {
            return false;
        }
        let pressed = self.list.pressed.take().filter(|it| self.open == Some(*it) && is_rename(key));
        if let Some(thread) = pressed {
            self.rename_in_sidebar(thread, tx);
        }
        pressed.is_some()
    }

    fn point_at_thread(&mut self, thread: ThreadId, inside: bool) {
        if inside {
            self.list.pointed = Some(thread);
        } else if self.list.pointed == Some(thread) {
            self.list.pointed = None;
        }
    }
}
