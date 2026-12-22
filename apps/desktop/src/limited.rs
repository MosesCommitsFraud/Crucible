//! A thread that a limit stopped: until when, and whether it goes on by itself then or stays out of sight.

use crucible_kit::{Look, clock};
use crucible_proto::{Command, ThreadId, Time, TurnId};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, row, text};

use crate::app::App;
use crate::banner::told;

/// The limit that stopped the open thread.
struct Stop {
    thread: ThreadId,
    turn: TurnId,
    /// When it starts over, if that is known, and whether the thread goes on then.
    again: Option<(Time, bool)>,
    /// Out of sight until exactly then.
    away: bool,
}

impl App {
    fn stopped(&self) -> Option<Stop> {
        let thread = self.thread()?;
        let turn = self.state.turns.get(&thread.id)?;
        turn.stopped_by()?;
        let again = self.state.resumes(thread.id);
        let now = (self.clock)();
        let until = thread.snoozed_until.filter(|it| *it > now);
        let away = until.is_some() && until == again.map(|it| it.0);
        Some(Stop { thread: thread.id, turn: turn.id, again, away })
    }
}

/// Above the field of the message, in the look of DevBench, see THIRD_PARTY_NOTICES.md.
pub fn bar(app: &App, look: &Look) -> Option<El> {
    let (texts, now) = (look.texts, (app.clock)());
    let Stop { thread, turn, again, away } = app.stopped()?;
    let detail = match again {
        None => texts.stopped_unknown.to_owned(),
        Some((resets, resumes)) => {
            let form = match (resets > now, resumes) {
                (true, true) => texts.stopped_resumes,
                (true, false) => texts.stopped_resets,
                (false, _) => texts.stopped_was_reset,
            };
            form.replace("{}", &clock(texts, resets, now))
        }
    };
    let waits = app.state.requests_of(thread).next().is_some();
    let settled =
        app.state.threads.get(&thread).is_none_or(|it| it.state != crucible_proto::ThreadState::Active);
    let mut acts = Vec::new();
    if let Some((resets, resumes)) = again.filter(|_| !waits && !settled) {
        let over = resets <= now;
        let said = match (resumes, over) {
            (true, false) => texts.resume_not,
            (false, false) => texts.resume_at_reset,
            (_, true) => texts.resume_now,
        };
        acts.push(act(look, "resume", said, move |app| {
            app.run(Command::Resume { thread, turn, resumes: over || !resumes });
        }));
        if !over {
            let said = if away { texts.wake_now } else { texts.snooze_until_reset };
            acts.push(act(look, "snooze", said, move |app| {
                app.run(Command::Snooze { thread, until: (!away).then_some(resets) });
            }));
        }
    }
    let sign = (&icons::GAUGE, look.theme.t.warning_foreground);
    let note = told(look, sign, texts.limit_stopped.to_owned(), detail, acts);
    Some(note.key("stopped").role("alert"))
}

/// A word to press among others in a line.
fn act(look: &Look, key: &str, said: &str, run: impl Fn(&mut App) + 'static) -> El {
    let words = text(said.to_owned()).key("words").font(font::SMALL_MEDIUM).color(look.theme.t.foreground);
    row()
        .key(key.to_owned())
        .min_h(size::TARGET)
        .center_y()
        .cursor(Cursor::Pointer)
        .role("button")
        .label(said)
        .focus_ring(2.0, 0.0, look.focus)
        .child(words)
        .on_press(run)
}
