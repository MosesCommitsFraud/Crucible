//! Long conversations that nothing happened in for a while: the provider has forgotten them, and reading all of one
//! again costs a lot. They are summed up before the next message, unless the user wants to keep everything.

use crucible_core::State;
use crucible_kit::{KeepsFocus, Look};
use crucible_proto::{COMPACT, Command, Idle, ThreadId, Time};
use crucible_theme::{font, icons, size};
use rune::{El, icon, text};

use crate::app::App;
use crate::composer::control;
use crate::info::tokens;

/// How long Claude keeps a conversation at hand at most, if it did not say it.
const KEPT: Time = 70 * 60 * 1000;

fn stale(state: &State, thread: ThreadId, claude: bool, now: Time) -> Option<u64> {
    let known = state.threads.get(&thread)?;
    let turn = state.turns.get(&thread)?;
    if turn.state.is_active() || turn.compacts || known.rewound.is_some() || !known.queue.is_empty() {
        return None;
    }
    let usage = turn.usage.as_ref()?;
    let until = match usage.kept {
        Some(until) => until,
        None if claude => turn.ended? + KEPT,
        None => return None,
    };
    usage.context.map(|it| it.used).filter(|it| *it >= Idle::LEAST && now >= until)
}

impl App {
    /// How many tokens the next message would make the agent read again, if they are to be summed up first.
    pub fn compactable(&self) -> Option<u64> {
        let thread = self.open?;
        // A new session has nothing to sum up.
        let anew = self.cleared.contains(&thread);
        if anew || self.changing(thread).is_some() || self.asked().is_some() {
            return None;
        }
        let account = &self.state.threads.get(&thread)?.account;
        let account = self.accounts.iter().find(|it| it.id == *account);
        let own = account.and_then(|it| it.setup.as_deref()?.idle);
        if own.unwrap_or(self.state.terms.idle) != Idle::Returning {
            return None;
        }
        let claude = account.is_some_and(|it| it.provider == "claude");
        stale(&self.state, thread, claude, (self.clock)())
    }

    pub fn compacts_first(&self) -> bool {
        self.keeps_all != self.open && self.compactable().is_some() && self.written_text().trim() != COMPACT
    }

    pub fn toggle_keeps_all(&mut self) {
        self.keeps_all = if self.keeps_all == self.open { None } else { self.open };
    }

    /// Before a message is sent. Whether it is to wait.
    pub fn compact_first(&mut self, thread: ThreadId) -> bool {
        let first = self.open == Some(thread) && self.compacts_first();
        self.keeps_all = None;
        if first {
            self.run(Command::Compact { thread, idle: false });
        }
        first
    }
}

/// How wide that is, so that the text beside it knows its room.
pub fn wide(app: &App, look: &Look) -> f32 {
    let Some(count) = app.compactable() else { return 0.0 };
    let texts = look.texts;
    let says = if app.keeps_all == app.open { texts.compact_keep } else { texts.compact_verb };
    let words = |it: &str| rune::text::measure(it, &[], font::SMALL_MEDIUM, None).0;
    words(says) + words(&tokens(count, texts)) + 2.0 * PAD + 14.0 + 2.0 * 6.0
}

/// Beside its edges.
const PAD: f32 = 10.0;

/// Beside the button that sends: whether the conversation is summed up first.
pub fn toggle(app: &App, look: &Look) -> Option<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    let count = tokens(app.compactable()?, texts);
    let keeps = app.keeps_all == app.open;
    let help = if keeps { texts.compact_not_next } else { texts.compact_next };
    let says = if keeps { texts.compact_keep } else { texts.compact_verb };
    let said = |it: String| text(it).font(font::SMALL_MEDIUM);
    let chip = control(look)
        .key("compact")
        .h(size::SEND)
        .px(PAD)
        .label(texts.compact_label.replacen("{}", &count, 1))
        .help(help.replacen("{}", &count, 1))
        .a11y_selected(!keeps)
        .keeps_focus()
        .on_press(|app: &mut App| app.toggle_keeps_all())
        .child(icon(&icons::MINIMIZE_2, 14.0).key("sign").color(t.muted_foreground).a11y_hidden())
        .child(said(says.to_owned()).key("way").color(t.foreground.alpha(if keeps { 0.8 } else { 1.0 })))
        .child(said(count).key("count").color(t.muted_foreground));
    Some(if keeps { chip.opacity(0.8) } else { chip })
}
