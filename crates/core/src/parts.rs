//! A conversation of which the end came first, and the rest comes part by part, the latest first. It goes on meanwhile,
//! and each part is as it was when it was read.

use std::collections::BTreeSet;

use crucible_proto::{Conversation, Event, ItemId, ThreadId, TurnId};

use crate::conversation::fold;

/// What is needed to put the parts together.
#[derive(Clone, Debug, PartialEq)]
pub struct Parts {
    /// As of which event the end was. An older part answers a question from before that.
    since: u64,
    /// Before which place the next part ends. `None` once all is there.
    before: Option<u64>,
    /// What happened since then. It may be about what is not there yet.
    log: Vec<(u64, Event)>,
    /// The turns that were taken back since then.
    gone: BTreeSet<TurnId>,
    /// Items that came as of a later event than any that was heard of so far.
    ahead: Vec<(u64, BTreeSet<ItemId>)>,
}

fn of(event: &Event) -> Option<ItemId> {
    match event {
        Event::Item(item) => Some(item.id),
        Event::Append { item, .. } | Event::Unsaid { item, .. } => Some(*item),
        _ => None,
    }
}

fn ids(conversation: &Conversation) -> BTreeSet<ItemId> {
    conversation.items.iter().map(|it| it.id).collect()
}

impl Parts {
    /// `None` if the conversation is there as a whole.
    pub fn begin(conversation: &Conversation) -> Option<Self> {
        let before = Some(conversation.earlier?);
        let (log, gone, ahead) = (Vec::new(), BTreeSet::new(), Vec::new());
        Some(Self { since: conversation.seq, before, log, gone, ahead })
    }

    /// Before which place the next part ends. `None` once all is there.
    pub fn before(&self) -> Option<u64> {
        self.before
    }

    /// Whether nothing is to be minded any more.
    pub fn is_over(&self) -> bool {
        self.before.is_none() && self.ahead.is_empty()
    }

    /// Does what [`fold`] does with something that happened in `thread`, and minds what is not there yet.
    pub fn apply(&mut self, conversation: &mut Conversation, seq: u64, event: &Event, thread: ThreadId) {
        if seq <= conversation.seq {
            return;
        }
        if self.before.is_some() {
            self.log.push((seq, event.clone()));
        }
        if let Event::Cut { turn, .. } = event {
            let gone = conversation.turns.iter().skip_while(|it| it.id != *turn);
            self.gone.extend(gone.map(|it| it.id));
        }
        // They come in order, so all up to there was heard of.
        self.ahead.retain(|it| it.0 >= seq);
        let there = |it: ItemId| self.ahead.iter().any(|(_, ids)| ids.contains(&it));
        let first = conversation.items.first().map(|it| it.id);
        let waits = match event {
            // An older one that is still to come. Ids sort by the time they were made.
            Event::Item(item) if self.before.is_some() && first.is_some_and(|it| item.id < it) => {
                conversation.items.iter().all(|it| it.id != item.id)
            }
            _ => false,
        };
        if waits || of(event).is_some_and(there) {
            conversation.seq = seq;
        } else {
            fold(conversation, &[(seq, event.clone())], thread);
        }
    }

    /// Puts a part in front of what is there, if it is the one that is waited for.
    pub fn take(
        &mut self,
        conversation: &mut Conversation,
        before: u64,
        mut part: Conversation,
        thread: ThreadId,
    ) -> bool {
        if self.before != Some(before) || part.seq < self.since {
            return false;
        }
        let (read, came) = (part.seq, ids(&part));
        let about = |it: &&(u64, Event)| of(&it.1).is_some_and(|it| came.contains(&it));
        let since: Vec<_> = self.log.iter().filter(about).cloned().collect();
        fold(&mut part, &since, thread);
        part.items.retain(|it| !self.gone.contains(&it.turn));
        // A place is used again after what was there is taken back, so some may be there already.
        conversation.items.retain(|it| !came.contains(&it.id));
        conversation.left_out.retain(|it, _| !came.contains(it));
        conversation.left_out.append(&mut part.left_out);
        part.items.append(&mut conversation.items);
        conversation.items = part.items;
        if read > conversation.seq {
            self.ahead.push((read, came));
        }
        self.before = part.earlier;
        if self.before.is_none() {
            // What waited for an older place and never had one.
            let there = ids(conversation);
            let log = std::mem::take(&mut self.log);
            let late: Vec<_> =
                log.into_iter().filter(|it| of(&it.1).is_some_and(|it| !there.contains(&it))).collect();
            let mut rest = Conversation::default();
            fold(&mut rest, &late, thread);
            conversation.items.extend(rest.items.into_iter().filter(|it| !self.gone.contains(&it.turn)));
        }
        true
    }
}

/// Puts together parts that were asked for one after the other, the end first.
pub fn join(parts: Vec<Conversation>, thread: ThreadId) -> (Conversation, Option<Parts>) {
    let mut parts = parts.into_iter();
    let mut whole = parts.next().unwrap_or_default();
    let mut minds = Parts::begin(&whole);
    whole.earlier = None;
    if let Some(minds) = &mut minds {
        for part in parts {
            if let Some(before) = minds.before {
                minds.take(&mut whole, before, part, thread);
            }
        }
    }
    (whole, minds.filter(|it| !it.is_over()))
}

#[cfg(test)]
mod tests {
    use crucible_proto::{Item, ItemKind, Turn, TurnState};

    use super::*;

    /// The same numbers in every run.
    struct Chance(u64);

    impl Chance {
        fn below(&mut self, most: usize) -> usize {
            self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (self.0 >> 33) as usize % most.max(1)
        }
    }

    /// What the daemon keeps of a thread, and every event since it began.
    struct Kept {
        thread: ThreadId,
        turns: Vec<Turn>,
        items: Vec<(u64, Item)>,
        told: Vec<(u64, Event)>,
    }

    impl Kept {
        fn tell(&mut self, event: Event) {
            self.told.push((self.told.len() as u64 + 1, event));
        }

        fn begin(&mut self) {
            let turn = Turn {
                id: TurnId::new(),
                thread: self.thread,
                state: TurnState::Running,
                started: 0,
                ended: None,
                usage: None,
                error: None,
                on_its_own: false,
                shared: false,
                compacts: false,
                fresh: false,
                using: None,
                at: None,
            };
            self.turns.push(turn.clone());
            self.tell(Event::Turn(turn));
        }

        fn add(&mut self, turn: TurnId) {
            let kind = ItemKind::Text { text: self.told.len().to_string() };
            let item =
                Item { id: ItemId::new(), thread: self.thread, turn, started: None, ended: None, kind };
            // As in the database: a place at the end is used again.
            let place = self.items.last().map_or(1, |it| it.0 + 1);
            self.items.push((place, item.clone()));
            self.tell(Event::Item(item));
        }

        fn happen(&mut self, chance: &mut Chance) {
            let (some, turn) = (chance.below(self.items.len()), chance.below(self.turns.len()));
            match chance.below(20) {
                0 | 1 => self.begin(),
                2 if turn > 0 => {
                    let gone: Vec<_> = self.turns.drain(turn..).map(|it| it.id).collect();
                    self.items.retain(|it| !gone.contains(&it.1.turn));
                    self.tell(Event::Cut { thread: self.thread, turn: gone[0] });
                }
                3 if !self.items.is_empty() => {
                    let item = self.items.remove(some).1.id;
                    self.tell(Event::Unsaid { thread: self.thread, item });
                }
                4..=6 if !self.items.is_empty() => {
                    self.items[some].1.kind = ItemKind::Text { text: format!("new {}", self.told.len()) };
                    self.tell(Event::Item(self.items[some].1.clone()));
                }
                7..=11 if !self.items.is_empty() => {
                    let item = &mut self.items[some].1;
                    crate::append(&mut item.kind, "more");
                    let item = item.id;
                    self.tell(Event::Append { thread: self.thread, item, text: "more".into() });
                }
                // One that began earlier may still say something.
                12 => self.add(self.turns[turn].id),
                _ => self.add(self.turns[self.turns.len() - 1].id),
            }
        }

        fn part(&self, before: Option<u64>, size: usize) -> Conversation {
            let end = self.items.iter().filter(|it| before.is_none_or(|before| it.0 < before)).count();
            let from = end.saturating_sub(size);
            Conversation {
                seq: self.told.len() as u64,
                turns: if before.is_none() { self.turns.clone() } else { Vec::new() },
                items: self.items[from..end].iter().map(|it| it.1.clone()).collect(),
                earlier: (from > 0).then(|| self.items[from].0),
                ..Conversation::default()
            }
        }
    }

    #[test]
    fn a_conversation_in_parts_becomes_what_it_is_while_it_goes_on() {
        for round in 0..3000 {
            let chance = &mut Chance(round);
            let thread = ThreadId::new();
            let mut kept = Kept { thread, turns: Vec::new(), items: Vec::new(), told: Vec::new() };
            kept.begin();
            for _ in 0..chance.below(40) {
                kept.happen(chance);
            }
            let size = 1 + chance.below(6);
            // Events come in order, but an answer may come before those it has seen.
            let mut heard = kept.told.len() - chance.below(4).min(kept.told.len());
            let (mut shown, mut parts) = join(vec![kept.part(None, size)], thread);
            loop {
                for _ in 0..chance.below(4) {
                    kept.happen(chance);
                }
                for _ in 0..chance.below(5) {
                    let Some((seq, event)) = kept.told.get(heard) else { break };
                    match &mut parts {
                        Some(parts) => parts.apply(&mut shown, *seq, event, thread),
                        None => fold(&mut shown, &[(*seq, event.clone())], thread),
                    }
                    heard += 1;
                }
                let there = ids(&shown);
                assert_eq!(there.len(), shown.items.len(), "round {round}: one is there twice");
                match parts.as_mut().and_then(|it| Some((it.before()?, it))) {
                    Some((before, parts)) => {
                        let part = kept.part(Some(before), size);
                        // Whatever else was asked for does not count.
                        assert!(!parts.take(&mut shown, before + 1, part.clone(), thread));
                        assert!(parts.take(&mut shown, before, part, thread));
                    }
                    None if heard == kept.told.len() => break,
                    None => {}
                }
            }
            let whole = kept.part(None, usize::MAX);
            assert_eq!(shown.turns, whole.turns, "round {round}");
            assert_eq!(shown.items, whole.items, "round {round}");
        }
    }

    #[test]
    fn an_answer_from_before_does_not_count() {
        let thread = ThreadId::new();
        let mut shown = Conversation { seq: 9, earlier: Some(4), ..Conversation::default() };
        let mut parts = Parts::begin(&shown).unwrap();
        // Something may have happened between the two that nobody told this one.
        let old = Conversation { seq: 8, ..Conversation::default() };
        assert!(!parts.take(&mut shown, 4, old, thread));
        assert_eq!(parts.before(), Some(4));
        assert!(parts.take(&mut shown, 4, Conversation { seq: 9, ..Conversation::default() }, thread));
        assert!(parts.is_over());
    }
}
