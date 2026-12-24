//! A thread that a limit stopped: until when, and whether it goes on by itself then or stays out of sight.

use crucible_kit::{Look, clock};
use crucible_proto::{Command, ThreadId, Time, TurnId};
use crucible_theme::icons;

use crate::app::App;
use crate::banner::{Note, Rank, choice};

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
    /// Whether a limit stopped the open thread.
    pub fn is_stopped(&self) -> bool {
        self.stopped().is_some()
    }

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
pub fn note(app: &App, look: &Look) -> Option<Note> {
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
            (true, false) => (texts.resume_not_short, texts.resume_not),
            (false, false) => (texts.resume_then, texts.resume_at_reset),
            // Then the only thing left to do is to go on.
            (_, true) => (texts.resume_now, texts.resume_now),
        };
        // To stop it from going on is not what most want here.
        let main = !resumes || over;
        acts.push(choice(look, "resume", said.0, said.1, main).on_press(move |app: &mut App| {
            app.run(Command::Resume { thread, turn, resumes: over || !resumes });
        }));
        if !over {
            let said = if away {
                (texts.wake_now, texts.wake_now)
            } else {
                (texts.snooze_short, texts.snooze_until_reset)
            };
            acts.push(choice(look, "snooze", said.0, said.1, false).on_press(move |app: &mut App| {
                app.run(Command::Snooze { thread, until: (!away).then_some(resets) });
            }));
        }
    }
    let sign = (&icons::GAUGE, look.theme.t.warning_foreground);
    let note = Note::new("stopped", sign, texts.limit_stopped).rank(Rank::Stops);
    Some(note.detail(detail).acts(acts))
}
