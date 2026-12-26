//! What the agent does at the moment, and for a while what the turn that just ended has changed.

use crucible_kit::{Dots, KeepsFocus, Look, so_far};
use crucible_proto::{ThreadId, Time, TurnId, TurnState};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Icon, Tx, col, icon, row, spacer, text};

use super::has_plan;
use crate::app::App;
use crate::banner::{Note, plain};
use crate::subagents;

/// A step is named once it has taken this long, in milliseconds.
const LASTS: Time = 1_500;
/// So long what a turn has changed is said after it.
const SAID: Time = 12_000;
/// How high a line is that leads somewhere.
const LINE: f32 = 29.0;

/// A turn that ended before the eyes of the user.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Done {
    pub turn: TurnId,
    thread: ThreadId,
    until: Time,
}

impl App {
    /// Takes note of the turn that runs, and of its end. Says whether the pill has less to say than before.
    pub fn keep_done(&mut self, now: Time, tx: &mut Tx) -> bool {
        let last = self.open.and_then(|thread| {
            let turn = self.chat.last_turn()?;
            Some((thread, turn.id, turn.state))
        });
        match last {
            Some((thread, turn, state)) if state.is_active() => self.pill.live = Some((thread, turn)),
            _ => {
                let live = self.pill.live.take();
                // One that was over already when its thread was opened is old news.
                if let Some((thread, turn, TurnState::Finished)) = last
                    && live == Some((thread, turn))
                    && !self.chat.changed_in(turn).files.is_empty()
                {
                    self.pill.done = Some(Done { turn, thread, until: now + SAID });
                }
            }
        }
        let gone = |it: &mut Done| {
            it.until <= now || last.is_none_or(|(thread, turn, _)| (thread, turn) != (it.thread, it.turn))
        };
        let forgot = self.pill.done.take_if(gone).is_some();
        if let Some(it) = &self.pill.done {
            tx.wake_after(std::time::Duration::from_millis(it.until - now));
        }
        forgot
    }

    /// As if the last turn had just ended before the eyes of the user.
    #[cfg(any(test, debug_assertions))]
    pub fn end_seen(&mut self) {
        let last = self.open.zip(self.chat.last_turn().map(|it| it.id));
        self.pill.done = last.map(|(thread, turn)| Done { turn, thread, until: (self.clock)() + SAID });
    }

    fn show_done(&mut self, tx: &mut Tx) {
        if let Some(turn) = self.chat.last_turn().map(|it| it.id) {
            self.show_changes_of(turn, None, tx);
        }
    }
}

/// That the agent works, and for how long, or what it has changed.
pub fn note(app: &App, look: &Look) -> Option<Note> {
    let (thread, texts) = (app.open?, look.texts);
    if has_plan(app, thread) {
        let sign = (&icons::LIST_TODO, look.theme.t.info_foreground);
        return Some(Note::new("plan", sign, texts.plan_waits));
    }
    let Some(turn) = app.state.active_turn(thread).filter(|_| app.chat.working()) else {
        return done(app, look);
    };
    let does = app.chat.lasting(texts, app.now, LASTS);
    let (does, said) = does.unwrap_or_else(|| (Dots::Busy, texts.works.to_owned()));
    let note = Note::new("working", plain(look, &icons::CLOCK), said);
    let note = Note { sign: does.live(14.0, look.theme.t.foreground), ..note };
    Some(note.detail(so_far(texts, app.now.saturating_sub(turn.started))))
}

fn done(app: &App, look: &Look) -> Option<Note> {
    let changed = app.chat.changed_in(app.pill.done?.turn);
    let said = (look.texts.files_along)(changed.files.len());
    let note = Note::new("done", plain(look, &icons::FILE_DIFF), said);
    let note = note.about(sums(look, changed.added, changed.removed));
    Some(if app.shows_changes() { note.leads(App::show_done) } else { note })
}

/// Lines added and removed.
fn sums(look: &Look, added: usize, removed: usize) -> El {
    let count = |said: String, ink| text(said).font(font::even(font::SMALL)).color(ink);
    let more = (added > 0).then(|| count(format!("+{added}"), look.theme.added).key("added"));
    let less = (removed > 0).then(|| count(format!("−{removed}"), look.theme.removed).key("removed"));
    row().key("sums").gap(4.0).center_y().children(more).children(less)
}

/// More about it, while the pill is open.
pub fn rows(app: &App, look: &Look) -> Vec<El> {
    if !app.chat.working() {
        return Vec::new();
    }
    let command = app.chat.running_command().map(|it| command(look, it));
    let changed = app.chat.last_turn().map(|it| app.chat.changed_in(it.id)).unwrap_or_default();
    let files = (!changed.files.is_empty()).then(|| {
        let said = match changed.files.as_slice() {
            [one] => (*one).to_owned(),
            all => (look.texts.files_along)(all.len()),
        };
        let sign = icon(&icons::FILE_DIFF, 14.0).color(look.theme.t.muted_foreground).a11y_hidden();
        let line = leading(look, sign, &said, sums(look, changed.added, changed.removed)).key("files");
        if app.shows_changes() { pressed(line, look, &said).on_press(App::show_done) } else { line }
    });
    let rows = tasks(app, look).into_iter().chain(command).chain(files);
    rows.chain(subagents::short(app, look)).collect()
}

/// What is run, as it was given to the shell.
fn command(look: &Look, said: &str) -> El {
    let t = &look.theme.t;
    let sign: &'static Icon = &icons::TERMINAL;
    let first = said.trim().lines().next().unwrap_or_default().to_owned();
    let words = text(first).key("said").font(font::TINY.mono()).color(t.foreground.alpha(0.85));
    let line = row()
        .key("command")
        .w_full()
        .px(9.0)
        .py(6.0)
        .gap(6.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .fill(t.foreground.alpha(0.045))
        .help(said.trim().to_owned())
        .child(icon(sign, 12.0).color(t.muted_foreground).a11y_hidden())
        .child(words.truncate().shrink());
    col().key("command-place").w_full().py(3.0).child(line)
}

/// A line of the open pill: a sign, what it is about and how that stands.
pub fn leading(look: &Look, sign: El, said: &str, end: El) -> El {
    let said = text(said.to_owned()).key("said").font(font::SMALL).color(look.theme.t.foreground.alpha(0.9));
    row()
        .w_full()
        .h(LINE)
        .px(4.0)
        .gap(9.0)
        .center_y()
        .radius(8.0)
        .child(sign.key("sign"))
        .child(said.truncate().shrink())
        .child(spacer())
        .child(end)
}

/// The same as a button.
pub fn pressed(line: El, look: &Look, says: &str) -> El {
    line.hover(look.theme.t.foreground.alpha(0.05))
        .cursor(Cursor::Pointer)
        .role("button")
        .label(says.to_owned())
        .focusable(true)
        .focus_ring(2.0, -1.0, look.focus)
        .keeps_focus()
}

/// How far the agent is with its list.
fn tasks(app: &App, look: &Look) -> Option<El> {
    use crucible_chat::Mark;
    let todos = app.chat.todos();
    let done = todos.iter().filter(|it| it.mark == Mark::Done).count();
    let of = |mark| todos.iter().find(|it| it.mark == mark);
    let now = of(Mark::Current).or(of(Mark::Open))?;
    let said = format!("{} {done}/{}", look.texts.tasks, todos.len());
    let note = Note::new("tasks", plain(look, &icons::LIST_TODO), said);
    Some(note.detail(now.text.replace('`', "")).line(look))
}
