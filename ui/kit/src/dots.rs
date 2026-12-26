//! The signs of work: nine dots, through which light goes in another way for each kind of it. Once the work is over
//! they stand still as a small picture. After Better T3's own, see tools/licenses.toml.

use std::sync::LazyLock;

use rune::{Color, Cycle, El, LoopSpec, el};

/// What is done, waited for, or what came of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Dots {
    /// Something goes on, and it is not said what.
    Busy,
    Think,
    /// Reads, searches or looks something up.
    Look,
    /// Changes something.
    Work,
    /// Runs a command. Its sign is a prompt with a cursor.
    Command,
    /// Waits for others.
    Wait,
    /// Several kinds of work together.
    Several,
    Done,
    Failed,
    Asks,
    Stopped,
    Fork,
    Merge,
}

/// When the light reaches each of the nine, in ninths of a round and in the order of reading. `None` stays dark.
type Way = [Option<u8>; 9];

/// How strong a dot is that is part of the picture, and one that is not.
const LIT: f32 = 0.9;
const DARK: f32 = 0.2;
/// One round of the light.
const ROUND: f32 = 1.44;
/// A dot lights up fast and goes out slowly.
const GLOWS: &[(f32, f32)] = &[(0.0, 0.18), (0.18, 1.0), (0.52, 0.34), (0.76, 0.18), (1.0, 0.18)];
const CURSOR: &[(f32, f32)] = &[(0.0, 0.18), (0.18, 0.85), (0.52, 0.34), (0.76, 0.18), (1.0, 0.18)];
/// Often enough to look smooth, and not with every frame of a fast screen.
const FPS: f32 = 30.0;

impl Dots {
    fn way(self) -> Option<Way> {
        let all = |it: [u8; 9]| Some(it.map(Some));
        match self {
            Self::Think => {
                Some([Some(0), Some(1), Some(2), Some(7), None, Some(3), Some(6), Some(5), Some(4)])
            }
            Self::Look => all([0, 3, 6, 0, 3, 6, 0, 3, 6]),
            Self::Work => all([6, 6, 6, 3, 3, 3, 0, 0, 0]),
            Self::Wait => all([5, 3, 5, 3, 0, 3, 5, 3, 5]),
            _ => None,
        }
    }

    /// Which of the nine make up the picture.
    fn picture(self) -> [u8; 9] {
        match self {
            Self::Busy | Self::Work => [0, 1, 0, 1, 1, 1, 0, 1, 0],
            Self::Think | Self::Failed => [1, 0, 1, 0, 1, 0, 1, 0, 1],
            Self::Look => [0, 1, 0, 0, 1, 0, 0, 1, 0],
            Self::Command | Self::Wait => [0, 0, 0, 0, 1, 0, 0, 0, 0],
            Self::Several => [1, 0, 0, 1, 1, 0, 1, 1, 1],
            Self::Done => [0, 0, 1, 1, 0, 1, 0, 1, 0],
            Self::Asks => [1, 1, 0, 0, 1, 1, 0, 1, 0],
            Self::Stopped => [0, 0, 0, 1, 1, 1, 0, 0, 0],
            Self::Fork => [1, 0, 1, 0, 1, 0, 0, 1, 0],
            Self::Merge => [0, 1, 0, 0, 1, 0, 1, 0, 1],
        }
    }

    /// While it goes on. Under reduced motion it is only its picture.
    pub fn live(self, side: f32, color: Color) -> El {
        self.draw(side, color, true).a11y_hidden()
    }

    /// Once it is over, or for what has only a state.
    pub fn still(self, side: f32, color: Color) -> El {
        self.draw(side, color, false).a11y_hidden()
    }

    /// For whoever says what it means. The others leave that to the words beside it.
    pub(crate) fn draw(self, side: f32, color: Color, live: bool) -> El {
        let place = el().size(side, side);
        if self == Self::Command {
            return place.children(prompt(side, color, live));
        }
        let (cell, gap) = measures(side);
        let from = ((side - 3.0 * cell - 2.0 * gap) / 2.0).floor().max(0.0);
        let (way, picture) = (self.way(), self.picture());
        place.children((0..9).map(|at| {
            let [x, y] = [at % 3, at / 3].map(|it| from + it as f32 * (cell + gap));
            let rests = if picture[at] == 1 { LIT } else { DARK };
            let dot = square(at, [x, y, cell, cell], cell * 0.27, color);
            let light = |period, phase, stops| {
                LoopSpec::cycle(Cycle { period, phase, stops, still: rests, fps: FPS })
            };
            match (live, self, way.map(|it| it[at])) {
                (true, Self::Busy, _) => {
                    let (round, stops) = &*BUSY;
                    dot.looping(light(*round, 0.0, stops[at].as_slice()))
                }
                (true, _, Some(Some(turn))) => dot.looping(light(ROUND, f32::from(turn) / 9.0, GLOWS)),
                (true, _, Some(None)) => dot.opacity(DARK),
                _ => dot.opacity(rests),
            }
        }))
    }
}

/// How big a dot is and how far from the next, in whole points, so that all of them are equally sharp.
fn measures(side: f32) -> (f32, f32) {
    match side {
        it if it < 11.0 => (2.0, 1.0),
        it if it < 18.0 => (3.0, 1.0),
        it => ((it * 0.2).round(), (it * 0.08).round().max(1.0)),
    }
}

fn square(at: usize, [x, y, w, h]: [f32; 4], round: f32, color: Color) -> El {
    el().key(at.to_string()).absolute(x, y).size(w, h).radius(round).fill(color)
}

/// `>_`, of which the cursor blinks slowly while something runs.
fn prompt(side: f32, color: Color, live: bool) -> Vec<El> {
    let unit = (side / 7.0).floor().max(1.0);
    // Six wide and five high.
    let (left, top) = (((side - 6.0 * unit) / 2.0).floor(), ((side - 5.0 * unit) / 2.0).floor());
    let steps = [(0.0, 0.0), (1.0, 1.0), (2.0, 2.0), (1.0, 3.0), (0.0, 4.0)];
    let mut all: Vec<El> = steps
        .iter()
        .enumerate()
        .map(|(at, (x, y))| {
            square(at, [left + x * unit, top + y * unit, unit, unit], 0.0, color).opacity(0.85)
        })
        .collect();
    let cursor = square(5, [left + 3.5 * unit, top + 4.0 * unit, 2.5 * unit, unit], 0.0, color);
    let blinks = Cycle { period: ROUND, phase: 0.0, stops: CURSOR, still: 0.85, fps: FPS };
    all.push(if live { cursor.looping(LoopSpec::cycle(blinks)) } else { cursor.opacity(0.85) });
    all
}

/// One round and the light of each dot in it.
type Busy = (f32, [Vec<(f32, f32)>; 9]);

/// Several ways one after another, so that a long wait does not look the same all the time. All of these signs share
/// one clock: one that takes the place of another goes on where that was.
static BUSY: LazyLock<Busy> = LazyLock::new(|| {
    // A wave aslant and back, a ring that opens, and one light around the edge into the middle. In seconds.
    const WAYS: [([u8; 9], f32); 4] = [
        ([0, 1, 2, 1, 2, 3, 2, 3, 4], 0.24),
        ([4, 3, 2, 3, 2, 1, 2, 1, 0], 0.24),
        ([2, 1, 2, 1, 0, 1, 2, 1, 2], 0.34),
        ([0, 1, 2, 7, 8, 3, 6, 5, 4], 0.19),
    ];
    const BREATH: f32 = 0.42;
    const EVERY: f32 = 0.05;
    const RISES: f32 = 0.26;
    const FALLS: f32 = 0.95;
    let mut lit: [Vec<f32>; 9] = Default::default();
    let mut start = 0.0;
    for (way, step) in WAYS {
        for (at, turn) in way.iter().enumerate() {
            lit[at].push(start + f32::from(*turn) * step);
        }
        start += f32::from(way.iter().max().copied().unwrap_or(0) + 1) * step + BREATH;
    }
    let count = (start / EVERY).ceil() as usize;
    let round = count as f32 * EVERY;
    let stops = lit.map(|times| {
        let level = |now: f32| {
            let glow = |time: &f32| {
                let age = (now - time).rem_euclid(round);
                if age > round - RISES {
                    1.0 - (round - age) / RISES
                } else {
                    (1.0 - age / FALLS).max(0.0).powf(1.6)
                }
            };
            0.22 + 0.58 * times.iter().map(glow).fold(0.0, f32::max)
        };
        (0..=count).map(|at| (at as f32 / count as f32, level(at as f32 * EVERY))).collect()
    });
    (round, stops)
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dots_stay_within_their_place_and_are_whole_points() {
        for side in [8.0, 10.0, 12.0, 14.0, 16.0, 20.0, 24.0] {
            let (cell, gap) = measures(side);
            assert!(3.0 * cell + 2.0 * gap <= side, "{side}");
            assert_eq!((cell.fract(), gap.fract()), (0.0, 0.0), "{side}");
        }
    }

    #[test]
    fn a_long_wait_begins_again_without_a_jump() {
        let (round, stops) = &*BUSY;
        assert!(*round > 4.0);
        for stops in stops {
            let (first, last) = (stops[0], stops[stops.len() - 1]);
            assert!(first.0 == 0.0 && last.0 == 1.0 && (first.1 - last.1).abs() < 0.001);
            assert!(stops.iter().all(|it| (0.2..=0.81).contains(&it.1)));
        }
    }

    #[test]
    fn every_kind_has_a_picture_of_its_own_unless_it_only_goes_on() {
        let still = [Dots::Done, Dots::Failed, Dots::Asks, Dots::Fork, Dots::Merge, Dots::Several];
        let pictures: std::collections::HashSet<_> = still.iter().map(|it| it.picture()).collect();
        assert_eq!(pictures.len(), still.len());
    }
}
