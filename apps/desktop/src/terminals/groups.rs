//! Which terminals stand together: below the chat, and in the tabs at the right.

use crucible_proto::{TerminalId, TerminalPlace};
use serde::{Deserialize, Serialize};

/// No more than this share a view.
pub const MOST: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    /// Below the chat.
    Below,
    /// In a tab at the right.
    Beside,
}

/// Terminals that are seen at the same time.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Group {
    pub ids: Vec<TerminalId>,
    /// The one that has the keyboard, or had it last.
    pub active: TerminalId,
    /// One below the other, and not side by side.
    #[serde(default)]
    pub stacked: bool,
}

impl Group {
    fn new(id: TerminalId) -> Self {
        Self { ids: vec![id], active: id, stacked: false }
    }

    pub fn is_full(&self) -> bool {
        self.ids.len() >= MOST
    }

    /// Only those that are known stay. `false` if none does.
    fn keep(&mut self, known: &[TerminalId]) -> bool {
        let at = self.ids.iter().position(|it| *it == self.active).unwrap_or_default();
        let (before, after) = self.ids.split_at(at);
        // The next one takes the place of one that is gone, or else the one before.
        let next = after.iter().chain(before.iter().rev()).find(|it| known.contains(it));
        self.active = next.copied().unwrap_or(self.active);
        self.ids.retain(|it| known.contains(it));
        !self.ids.is_empty()
    }
}

/// How the terminals of a thread are shown, or those of a project where a new thread is written.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rack {
    pub place: TerminalPlace,
    /// Whether there are some below the chat now.
    pub open: bool,
    /// How high they are, unless as high as at first.
    pub high: Option<f32>,
    below: Vec<Group>,
    /// Which of these is seen.
    shown: usize,
    beside: Vec<Group>,
}

impl Rack {
    pub fn new(place: TerminalPlace) -> Self {
        Self { place, open: false, high: None, below: Vec::new(), shown: 0, beside: Vec::new() }
    }

    #[cfg(debug_assertions)]
    pub fn of_groups(place: TerminalPlace, below: Vec<Group>, beside: Vec<Group>) -> Self {
        Self { open: !below.is_empty(), below, beside, ..Self::new(place) }
    }

    pub fn groups(&self, spot: Spot) -> &[Group] {
        match spot {
            Spot::Below => &self.below,
            Spot::Beside => &self.beside,
        }
    }

    /// The one below the chat, also while it is hidden.
    pub fn below(&self) -> Option<&Group> {
        self.below.get(self.shown)
    }

    pub fn of(&self, id: TerminalId) -> Option<&Group> {
        self.below.iter().chain(&self.beside).find(|it| it.ids.contains(&id))
    }

    fn of_mut(&mut self, id: TerminalId) -> Option<&mut Group> {
        self.below.iter_mut().chain(&mut self.beside).find(|it| it.ids.contains(&id))
    }

    /// A group of its own for a new one.
    pub fn add(&mut self, id: TerminalId, spot: Spot) {
        match spot {
            Spot::Below => {
                self.below.push(Group::new(id));
                (self.shown, self.open) = (self.below.len() - 1, true);
            }
            Spot::Beside => self.beside.push(Group::new(id)),
        }
    }

    /// Puts a new one next to another.
    pub fn split(&mut self, beside: TerminalId, id: TerminalId, stacked: bool) {
        let Some(group) = self.of_mut(beside).filter(|it| !it.is_full()) else { return };
        let at = group.ids.iter().position(|it| *it == beside).map_or(group.ids.len(), |it| it + 1);
        group.ids.insert(at, id);
        (group.active, group.stacked) = (id, stacked);
    }

    /// The one that is seen and has the keyboard from now on.
    pub fn activate(&mut self, id: TerminalId) {
        if let Some(group) = self.of_mut(id) {
            group.active = id;
        }
        if let Some(at) = self.below.iter().position(|it| it.ids.contains(&id)) {
            self.shown = at;
        }
    }

    /// Only the known ones stay, and those that nobody gave a place are below the chat.
    pub fn sort(&mut self, known: &[TerminalId]) {
        let lives = |it: &&Group| it.ids.iter().any(|it| known.contains(it));
        self.shown = self.below.iter().take(self.shown).filter(lives).count();
        self.below.retain_mut(|it| it.keep(known));
        self.beside.retain_mut(|it| it.keep(known));
        for id in known {
            if self.of(*id).is_none() {
                self.below.push(Group::new(*id));
            }
        }
        self.shown = self.shown.min(self.below.len().saturating_sub(1));
        self.open &= !self.below.is_empty();
    }

    /// Whether it says more than that there are some.
    pub fn is_worth_keeping(&self) -> bool {
        self.open
            || self.high.is_some()
            || !self.beside.is_empty()
            || self.below.iter().any(|it| it.ids.len() > 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rack() -> (Rack, [TerminalId; 4]) {
        let ids = std::array::from_fn(|_| TerminalId::new());
        let mut rack = Rack::new(TerminalPlace::Machine);
        rack.add(ids[0], Spot::Below);
        rack.split(ids[0], ids[1], false);
        rack.add(ids[2], Spot::Below);
        rack.add(ids[3], Spot::Beside);
        (rack, ids)
    }

    #[test]
    fn the_next_one_takes_the_place_of_one_that_is_gone() {
        let (mut rack, [a, b, c, d]) = rack();
        rack.activate(a);
        rack.sort(&[b, c, d]);
        assert_eq!(rack.below().map(|it| (it.active, it.ids.len())), Some((b, 1)));
        rack.sort(&[c, d]);
        assert_eq!(rack.below().map(|it| it.active), Some(c));
        rack.sort(&[d]);
        assert!(rack.below().is_none() && !rack.open && rack.of(d).is_some());
    }

    #[test]
    fn those_nobody_gave_a_place_are_below_the_chat() {
        let (mut rack, ids) = rack();
        rack.activate(ids[2]);
        let other = TerminalId::new();
        rack.sort(&[ids[2], ids[3], other]);
        assert_eq!(rack.below().map(|it| it.active), Some(ids[2]), "the seen one stays");
        assert_eq!(rack.groups(Spot::Below).last().map(|it| it.active), Some(other));
        assert_eq!(rack.groups(Spot::Beside).len(), 1);
    }

    #[test]
    fn no_more_than_four_share_a_view() {
        let (mut rack, [a, ..]) = rack();
        for _ in 0..5 {
            rack.split(a, TerminalId::new(), true);
        }
        assert!(rack.of(a).is_some_and(|it| it.is_full() && it.stacked && it.ids.len() == MOST));
    }
}
