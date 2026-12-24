//! The threads one was in last. A tap of the keys goes to the one before, and while Control is held they are a list
//! to go through. It follows T3 Code, see THIRD_PARTY_NOTICES.md.

use std::time::Duration;

use crucible_kit::{KeepsFocus, Look};
use crucible_proto::{ThreadId, ThreadState, Time};
use crucible_theme::{font, icons, size};
use rune::{Color, El, Key, KeyEvent, ScrollSpec, Tx, col, el, icon, row, text};

use crate::app::App;
use crate::emblem::{self, emblem};
use crate::palette::view::{Frame, WIDTH, frame};
use crate::sidebar::{self, facts::Facts};

/// It is filled up to that many with threads that were worked in elsewhere.
const LIMIT: usize = 10;
/// Whoever lets go sooner sees no list.
const SHOWN_AFTER: Time = 200;
const LIST: &str = "recent-list";

#[derive(Default)]
pub struct Recents {
    /// Those the user was in with this window, the last one first.
    visits: Vec<ThreadId>,
    /// Control is held with the keys that were pressed last.
    pub held: bool,
    open: Option<Open>,
}

/// It lasts while Control is held.
struct Open {
    threads: Vec<ThreadId>,
    at: usize,
    since: Time,
    shown: bool,
    /// The first one is not what the window shows.
    covered: bool,
}

impl Open {
    fn step(&mut self, on: bool) {
        let count = self.threads.len();
        self.at = (self.at + if on { 1 } else { count - 1 }) % count;
        self.shown = true;
    }

    /// The first one is only somewhere to go if the window shows something else.
    fn taken(&self, at: usize) -> Option<ThreadId> {
        self.threads.get(at).copied().filter(|_| at > 0 || self.covered)
    }
}

impl Recents {
    pub fn visited(&mut self, thread: Option<ThreadId>) {
        if let Some(thread) = thread {
            self.visits.retain(|it| *it != thread);
            self.visits.insert(0, thread);
        }
    }

    pub fn cancel(&mut self) {
        self.open = None;
    }
}

impl App {
    /// All one can go to, and how many of them the user was in.
    fn recents(&self) -> (Vec<ThreadId>, usize) {
        let there = |it: &ThreadId| {
            let known = self.state.threads.get(it);
            known
                .is_some_and(|it| it.state != ThreadState::Archived && it.gone.is_none() && it.side.is_none())
        };
        let before = self.recents.visits.iter().copied().filter(|it| Some(*it) != self.open);
        let mut threads: Vec<_> = self.open.into_iter().chain(before).filter(there).collect();
        let own = threads.len();
        let mut others: Vec<_> = self.state.threads.values().filter(|it| there(&it.id)).collect();
        others.retain(|it| !threads.contains(&it.id));
        others.sort_by_key(|it| std::cmp::Reverse(it.updated));
        threads.extend(others.into_iter().take(LIMIT.saturating_sub(own)).map(|it| it.id));
        (threads, own)
    }

    /// Goes to the one before, or lists them if Control is held.
    pub fn look_at_recent(&mut self, on: bool, tx: &mut Tx) {
        let (threads, own) = self.recents();
        let covered = self.page.is_some() || threads.first().copied() != self.open;
        if threads.is_empty() || threads.len() == 1 && !covered {
            return;
        }
        let at = match (covered, on) {
            (true, _) => 0,
            (false, true) => 1,
            (false, false) if own >= 2 => own - 1,
            (false, false) => threads.len() - 1,
        };
        self.recents.open = Some(Open { threads, at, since: (self.clock)(), shown: false, covered });
        if !self.recents.held {
            self.take_recent(tx);
        }
    }

    /// Goes to the one that is lit.
    pub fn take_recent(&mut self, tx: &mut Tx) {
        let Some(open) = self.recents.open.take() else { return };
        // It may have gone in the meantime.
        let there =
            |it: &ThreadId| self.state.threads.get(it).is_some_and(|it| it.state != ThreadState::Archived);
        if let Some(thread) = open.taken(open.at).filter(there) {
            self.go_to(thread);
            self.write(tx);
        }
    }

    /// While the list is there, all keys are its own.
    pub fn recent_key(&mut self, key: &KeyEvent, tx: &mut Tx) -> bool {
        if self.recents.open.is_none() || matches!(key.key, Key::Modifier { .. }) {
            return false;
        }
        if key.key == Key::Escape {
            self.recents.cancel();
        } else if !key.mods.ctrl || key.key == Key::Enter {
            // Another window may have heard that Control was let go.
            self.take_recent(tx);
        } else if let Some(on) = self.steps_recent(key, tx)
            && let Some(open) = &mut self.recents.open
        {
            open.step(on);
            tx.scroll_into_view_in(LIST, open.threads[open.at].to_string());
        }
        true
    }

    /// Shows the list once the keys were held for a moment.
    pub fn keep_recent(&mut self, now: Time, tx: &mut Tx) -> bool {
        let Some(open) = self.recents.open.as_mut().filter(|it| !it.shown) else { return false };
        let rest = (open.since + SHOWN_AFTER).saturating_sub(now);
        if rest > 0 {
            tx.wake_after(Duration::from_millis(rest));
        }
        open.shown = rest == 0;
        open.shown
    }

    #[cfg(debug_assertions)]
    pub fn show_recent(&mut self) {
        let (threads, _) = self.recents();
        self.recents.open = Some(Open { threads, at: 1, since: 0, shown: true, covered: false });
    }
}

/// `room` is the size of the window, and `bar` how high its own buttons reach where it has any.
pub fn list(app: &App, look: &Look, room: (f32, f32), bar: f32, layer: &mut Vec<El>) {
    let Some(open) = app.recents.open.as_ref().filter(|it| it.shown) else { return };
    let (t, texts) = (&look.theme.t, look.texts);
    let Frame { surface, high, above, .. } = frame(look, WIDTH, room, bar);
    let name = text(texts.recent_threads).font(font::SMALL_MEDIUM).color(t.muted_foreground);
    let lines = open.threads.iter().enumerate().filter_map(|(at, it)| line(app, open, at, *it, look));
    let lines = col()
        .key(LIST)
        .w_full()
        .min_h(0.0)
        .shrink()
        .scroll(ScrollSpec::default())
        .role("listbox")
        .label(texts.recent_threads)
        .children(lines);
    let body = col()
        .key("body")
        .w_full()
        .min_h(0.0)
        .shrink()
        .padding(8.0)
        .child(row().key("name").w_full().px(8.0).py(6.0).child(name))
        .child(lines);
    let inside = col()
        .key("inside")
        .w_full()
        .max_h(high)
        .min_h(0.0)
        .padding(1.0)
        .clip_rounded(size::DIALOG_RADIUS)
        .child(body)
        .child(footer(look));
    // Presses on the list leave the keyboard where it was, and so do those beside it, which close it.
    let behind = el().key("recent-behind").absolute(0.0, 0.0).size(room.0, room.1);
    let behind = behind.label(look.texts.cancel).focusable(false).keeps_focus();
    layer.push(behind.on_press(|app: &mut App| app.recents.cancel()));
    let surface = surface.key("recent").child(inside).keeps_focus().on_press(|_: &mut App| {});
    let surface = surface.role("listbox").label(look.texts.recent_threads).focusable(false);
    layer.push(row().key("recent-place").absolute(0.0, above).w(room.0).justify_center().child(surface));
}

fn line(app: &App, open: &Open, at: usize, id: ThreadId, look: &Look) -> Option<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    let thread = app.state.threads.get(&id)?;
    let facts = Facts::of(app, thread);
    let (current, lit) = (at == 0 && !open.covered, at == open.at);
    let title = if thread.title.is_empty() { texts.new_thread } else { &thread.title };
    let quiet = !facts.woke && sidebar::state_word(app, thread, look).is_none();
    let end = if current && quiet {
        text(texts.current).key("current").font(font::SMALL).color(t.muted_foreground)
    } else {
        sidebar::state_slot(&facts, 14.0, false, sidebar::Room::PLENTY, look).shown
    };
    let small = |said: &str, ink: Color| text(said.to_owned()).font(font::SMALL).color(ink).truncate();
    let first = row()
        .key("first")
        .w_full()
        .h(20.0)
        .min_w(0.0)
        .gap(6.0)
        .center_y()
        .child(
            text(title)
                .key("title")
                .grow(1.0)
                .min_w(0.0)
                .font(font::UI_MEDIUM)
                .color(t.foreground)
                .truncate(),
        )
        .child(end);
    let faint = t.muted_foreground.alpha(t.muted_foreground.a * 0.7);
    let project = facts.project.map(|it| {
        let dot = text("·").font(font::SMALL).color(faint).a11y_hidden();
        let name = small(&app.title_of(it), t.secondary_label).max_w(200.0);
        row().key("project").gap(6.0).center_y().child(name).child(dot)
    });
    let (picture, machine) = &facts.machine;
    let agent = facts.account.map(|it| emblem::thread_sign(app, it, t.muted_foreground, look, 14.0));
    let second = row()
        .key("second")
        .w_full()
        .h(16.0)
        .min_w(0.0)
        .gap(6.0)
        .center_y()
        .children(project)
        .child(icon(picture, 14.0).color(t.muted_foreground).a11y_hidden())
        .child(small(machine, t.secondary_label).key("machine").grow(1.0).min_w(0.0))
        .children(agent);
    let sign = match facts.project {
        Some(it) => emblem(app, it, look, size::ICON),
        None => icon(&icons::MESSAGE_SQUARE, size::ICON).color(t.muted_foreground).a11y_hidden(),
    };
    let line = row()
        .key(id.to_string())
        .w_full()
        .px(8.0)
        .py(6.0)
        .gap(10.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .role("option")
        .label(title.to_owned())
        .a11y_selected(lit)
        .child(sign)
        .child(col().key("words").grow(1.0).min_w(0.0).child(first).child(second));
    let line = if lit { line.fill(look.theme.calm.rest) } else { line };
    Some(line.keeps_focus().on_press(move |app: &mut App, tx: &mut Tx| {
        if let Some(open) = &mut app.recents.open {
            open.at = at;
        }
        app.take_recent(tx);
    }))
}

/// What the keys do.
fn footer(look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let does = |key: &str, name: &str, does: &str| {
        let cap = row().h(20.0).min_w(20.0).px(4.0).center().radius(size::SMALL_RADIUS);
        let name = text(name.to_owned()).font(font::SMALL_MEDIUM).color(t.foreground);
        let cap = cap.key("cap").fill(t.foreground.alpha(0.08)).child(name);
        let words = text(does.to_owned()).key("does").font(font::UI_MEDIUM).color(t.muted_foreground);
        row().key(key.to_owned()).gap(4.0).center_y().child(cap).child(words)
    };
    row()
        .key("footer")
        .w_full()
        .h(41.0)
        .px(16.0)
        .gap(12.0)
        .center_y()
        .fill(t.foreground.alpha(0.025))
        .border_sides([1.0, 0.0, 0.0, 0.0], t.foreground.alpha(0.07))
        .child(does(
            "open",
            if cfg!(target_os = "macos") { "⌃" } else { texts.key_ctrl },
            texts.release_to_open,
        ))
        .child(does("cancel", "Esc", texts.cancel))
}
