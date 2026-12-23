//! What a lost connection does to the window: a short one is not worth a word, and after a longer one it tells what
//! was missed.

use std::collections::HashMap;
use std::time::Duration;

use crucible_proto::{Overview, Request, Time, Turn};
use rune::Tx;

use crate::app::App;
use crate::handing::Home;
use crate::others::Reach;

/// So long a computer may be gone before that is said.
const GRACE: Time = 2_000;

/// The computers that cannot be heard.
pub type Away = HashMap<Home, Gone>;

pub struct Gone {
    pub since: Time,
    /// It has been long enough to say so.
    pub said: bool,
}

/// What ended and what waits for the user since a computer could be heard last.
pub struct Missed {
    turns: Vec<Turn>,
    requests: Vec<Request>,
}

impl App {
    /// How a computer stands, where the user should not hear of every short pause.
    pub fn steady_reach(&self, home: &Home) -> Reach {
        let reach = self.reach_of(home);
        let short = matches!(reach, Reach::Connecting | Reach::Lost(_))
            && !self.away.get(home).is_some_and(|it| it.said);
        if short { Reach::Connected } else { reach }
    }

    /// Notes who is gone. Says whether that is to be seen now.
    pub fn keep_away(&mut self, now: Time, tx: &mut Tx) -> bool {
        let gone = |it: &Home| matches!(self.reach_of(it), Reach::Connecting | Reach::Lost(_));
        let gone: Vec<Home> = self.homes().into_iter().filter(gone).collect();
        self.away.retain(|it, _| gone.contains(it));
        let mut seen = false;
        for home in gone {
            let gone = self.away.entry(home).or_insert(Gone { since: now, said: false });
            let over = gone.since + GRACE;
            if now < over {
                tx.wake_after(Duration::from_millis(over - now));
            } else {
                seen |= !std::mem::replace(&mut gone.said, true);
            }
        }
        seen
    }

    /// Compares what a computer says anew with what was known of it. What the user saw elsewhere is not news, and of
    /// a thread that was not known nobody waited for anything.
    pub fn missed(&self, overview: &Overview) -> Missed {
        let known = &self.state;
        let unread = |turn: &Turn| overview.threads.iter().any(|it| it.id == turn.thread && it.unread);
        let ended = |turn: &&Turn| {
            let news = match known.turns.get(&turn.thread) {
                Some(before) if before.id == turn.id => before.state.is_active(),
                Some(before) => before.started <= turn.started,
                None => known.threads.contains_key(&turn.thread),
            };
            news && !turn.state.is_active() && unread(turn)
        };
        let asks =
            |it: &&Request| known.threads.contains_key(&it.thread) && !known.requests.contains_key(&it.id);
        Missed {
            turns: overview.turns.iter().filter(ended).cloned().collect(),
            requests: overview.requests.iter().filter(asks).cloned().collect(),
        }
    }

    /// Once the window knows how it is now.
    pub fn tell_missed(&mut self, missed: Missed) {
        let asked = missed.requests.iter().filter_map(|it| self.asked_by(it));
        let ended = missed.turns.iter().filter_map(|it| self.ended_by(it));
        let told: Vec<_> = asked.chain(ended).collect();
        // One sound is enough, that of what matters most.
        for (at, told) in told.into_iter().enumerate() {
            self.announce(told, at == 0);
        }
    }
}
