//! Closes several pull requests in one go: the pointer goes from the button of a line over those of others.

use crucible_proto::LinkKey;
use rune::{Drag, Phase, Tx};

use super::order::Kind;
use super::quick::{Deed, Of};
use crate::app::{App, Notice};

/// How far the pointer goes until it is no press of the button any more.
const FAR: f32 = 6.0;

/// The lines the pointer went over.
pub struct Sweep {
    pub from: Of,
    pub over: Vec<Of>,
}

/// What came of those that were closed together.
#[derive(Default)]
pub struct Batch {
    waits: Vec<Of>,
    closed: usize,
    all: usize,
}

impl Batch {
    /// How many of how many were closed, once all have answered.
    pub fn heard(&mut self, of: Of, closed: bool) -> Option<(usize, usize)> {
        let at = self.waits.iter().position(|it| *it == of)?;
        self.waits.swap_remove(at);
        self.closed += usize::from(closed);
        self.waits.is_empty().then(|| {
            let done = std::mem::take(self);
            (done.closed, done.all)
        })
    }
}

/// How the element of a line is known.
pub fn key((project, number): Of) -> String {
    crate::ahead::line(LinkKey { project, issue: false, number })
}

impl App {
    pub fn sweep(&mut self, from: Of, drag: &Drag, tx: &mut Tx) {
        match drag.phase {
            Phase::Down => self.pull_list.quick.sweep = None,
            Phase::Move => {
                if self.pull_list.quick.sweep.is_none() && drag.dx.hypot(drag.dy) < FAR {
                    return;
                }
                let height = drag.window[1];
                tx.read_elements(move |app: &mut App, all, _| {
                    let lines = app.lines_in_order();
                    // The last one that begins above the pointer, however far that is to the side.
                    let at = lines.into_iter().filter_map(|(_, of)| {
                        let key = key(of);
                        let line = all.iter().find(|it| !it.exiting && it.key.as_ref() == Some(&key))?;
                        (line.rect[1] <= height).then_some((line.rect[1], of))
                    });
                    let at = at.max_by(|a, b| a.0.total_cmp(&b.0)).map_or(from, |it| it.1);
                    app.sweep_to(from, at);
                });
            }
            Phase::Up => {
                let Some(sweep) = self.pull_list.quick.sweep.take().filter(|_| !drag.cancelled()) else {
                    return;
                };
                self.close_all(&sweep.over);
            }
        }
    }

    fn lines_in_order(&self) -> Vec<(Kind, Of)> {
        let groups = self.shown_pulls().groups;
        let lines = groups.iter().flat_map(|it| it.entries.iter().map(|line| (it.kind, line)));
        lines.map(|(kind, it)| (kind, (it.project, it.pull.number))).collect()
    }

    /// Everything between the two that can be closed, in the part of the list where it began.
    fn sweep_to(&mut self, from: Of, to: Of) {
        let lines = self.lines_in_order();
        let place = |of: Of| lines.iter().position(|it| it.1 == of);
        let (Some(first), Some(last)) = (place(from), place(to)) else { return };
        let between = &lines[first.min(last)..=first.max(last)];
        let kind = lines[first].0;
        let closes = |of: Of| {
            let state = self.pull_list.pull(of.0, of.1).map(|it| it.state);
            state.is_some_and(|it| Deed::all(it).contains(&Deed::Close)) && !self.pull_list.quick.does(of)
        };
        let over = between.iter().filter(|it| it.0 == kind && closes(it.1)).map(|it| it.1).collect();
        self.pull_list.quick.sweep = Some(Sweep { from, over });
    }

    fn close_all(&mut self, all: &[Of]) {
        for of in all {
            self.do_quickly(*of, Deed::Close);
            let quick = &mut self.pull_list.quick;
            if quick.does(*of) {
                quick.batch.all += 1;
                quick.batch.waits.push(*of);
            }
        }
    }

    /// Says what came of them once the last one has answered.
    pub fn swept(&mut self, of: Of, closed: bool) {
        if let Some((closed, all)) = self.pull_list.quick.batch.heard(of, closed) {
            self.put_away(Notice::ClosedPulls { closed, all });
        }
    }
}

impl super::quick::Quick {
    /// Whether the pointer went over it, or it is where that began.
    pub fn sweeps(&self, of: Of) -> bool {
        self.sweep.as_ref().is_some_and(|it| it.from == of || it.over.contains(&of))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crucible_proto::ProjectId;

    #[test]
    fn it_says_how_many_were_closed_when_all_have_answered() {
        let project = ProjectId::new();
        let mut batch = Batch { waits: vec![(project, 1), (project, 2)], closed: 0, all: 2 };
        assert_eq!(batch.heard((project, 3), true), None);
        assert_eq!(batch.heard((project, 2), false), None);
        assert_eq!(batch.heard((project, 1), true), Some((1, 2)));
        assert_eq!(batch.heard((project, 1), true), None);
    }
}
