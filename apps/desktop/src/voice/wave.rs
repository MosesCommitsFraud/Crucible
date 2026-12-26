//! What is said is a wave of dots at the lower edge of the message. Dots leave it for every word that was understood
//! and become that word. After a study by Ziyan Lin.
//!
//! It moves with every frame, so it is drawn without the rest of the window. That is only drawn again while words fade
//! in.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::f32::consts::TAU;
use std::ops::Range;
use std::rc::Rc;
use std::time::Duration;

use crucible_kit::Look;
use rune::{Color, El, LiveRev, Shape, TextEdit, TextHighlight, Tx, canvas_with_live};

use super::live::moved;
use super::{Spot, Stage};
use crate::app::App;

/// How far a dot is from the next, and how many rows there are at most. As high as the line with the buttons.
const APART: f32 = 5.0;
const ROWS: f32 = 8.5;
/// From the lower edge to the middle of the first row.
const BELOW: f32 = 5.0;
/// How much of half the width it takes.
const WIDE: f32 = 0.98;
/// The share of that where most of it is.
const HEAP: f32 = 0.72;
/// How round a square is, as those of the signs of work.
const ROUND: f32 = 0.27;

/// So many steps a second go outwards from its middle, and so many are on the way.
const STEPS: f64 = 60.0;
const TRACE: usize = 40;

/// How long a dot flies, a word takes to come after its dots, and how long after the one before it the next leaves. In
/// seconds.
const FLIES: f64 = 0.55;
const FADES: f64 = 0.24;
const AFTER: f64 = 0.07;
/// However many words come at once, the last leaves by then.
const LAST: f64 = 0.6;
/// A word without a place by then is just there.
const PATIENCE: f64 = 0.3;
/// So many points of a word have a dot, and no more than so many dots fly.
const PER_DOT: f32 = 3.0;
const MOST: usize = 320;

struct Word {
    key: u32,
    /// In the draft as it was then.
    range: Range<usize>,
    /// Seconds until its dots leave.
    wait: f64,
    /// When they do. Known with the next frame.
    leaves: Option<f64>,
    flying: bool,
}

impl Word {
    /// How much of it is there.
    fn seen(&self, now: f64) -> f32 {
        let part = self.leaves.map_or(0.0, |it| ((now - it - FLIES) / FADES).clamp(0.0, 1.0)) as f32;
        part * part * (3.0 - 2.0 * part)
    }

    fn fades(&self, now: f64) -> bool {
        self.leaves.is_some_and(|it| now >= it + FLIES)
    }
}

struct Dot {
    /// From the middle and the lower edge.
    from: [f32; 2],
    /// From the left and the upper edge.
    to: [f32; 2],
    /// How far above the straight way it goes.
    lift: f32,
    leaves: f64,
}

/// What is drawn.
#[derive(Default)]
struct Picture {
    now: f64,
    /// How loud it was, the latest first.
    trace: VecDeque<f32>,
    /// From nothing to all of it.
    risen: f32,
    dots: Vec<Dot>,
}

#[derive(Default)]
pub struct Wave {
    picture: Rc<RefCell<Picture>>,
    rev: LiveRev,
    spot: Option<Spot>,
    /// The last frame, and what is left of a step since.
    at: Option<f64>,
    rest: f64,
    level: f32,
    words: Vec<Word>,
    /// The draft with these words.
    whole: String,
    count: u32,
    /// The last word that was said, until it has been brought into sight.
    newest: Option<Range<usize>>,
    seeks: bool,
    /// Less motion is asked for.
    pub(crate) calm: Cell<bool>,
    /// Speaks by itself, to be looked at.
    #[cfg(any(test, debug_assertions))]
    pub(super) plays: bool,
}

impl Wave {
    pub(super) fn begin(&mut self, spot: Spot) {
        *self.picture.borrow_mut() = Picture::default();
        (self.spot, self.at, self.rest, self.level) = (Some(spot), None, 0.0, 0.0);
        self.words.clear();
        (self.newest, self.seeks) = (None, false);
    }

    /// Whatever flies is of no use any more.
    pub(super) fn drop_words(&mut self) {
        self.words.clear();
        self.picture.borrow_mut().dots.clear();
    }

    /// The words at `range` of the draft took the place of `before`. Those that are new come from the wave. What was
    /// only corrected is there at once.
    pub(super) fn say(&mut self, before: &str, draft: &TextEdit, range: Range<usize>) {
        // Those under way are where they are now.
        if let (Some(first), Some(last)) = (self.words.first(), self.words.last()) {
            let all = first.range.start..last.range.end;
            let kept = |it: &Word| draft.text.get(it.range.clone()) == self.whole.get(it.range.clone());
            let same = draft.text.get(..all.start) == self.whole.get(..all.start);
            if same { self.words.retain(kept) } else { self.words.clear() }
        }
        self.whole.clone_from(&draft.text);
        // Whoever has the caret elsewhere is busy there.
        let follows = draft.anchor == draft.focus && draft.focus == range.end;
        let said: Vec<Range<usize>> = words(&draft.text, range);
        self.newest = said.last().filter(|_| follows).cloned();
        self.seeks = self.newest.is_some();
        if self.calm.get() {
            return;
        }
        let there: Vec<&str> = before.split_whitespace().collect();
        let texts: Vec<&str> = said.iter().map(|it| &draft.text[it.clone()]).collect();
        let new = fresh(&there, &texts);
        let after = AFTER.min(LAST / new.len().max(1) as f64);
        for (at, new) in new.enumerate() {
            self.count += 1;
            self.words.push(Word {
                key: self.count,
                range: said[new].clone(),
                wait: at as f64 * after,
                leaves: None,
                flying: false,
            });
        }
        self.words.sort_by_key(|it| it.range.start);
    }

    /// Hides words in the field that are still to come.
    pub fn hides(&self, draft: &TextEdit, ink: Color) -> Vec<TextHighlight> {
        let now = self.picture.borrow().now;
        let words = self.words.iter().filter(|it| it.seen(now) < 1.0);
        let hidden = words.filter_map(|it| {
            let range = moved(&self.whole, &draft.text, &it.range)?;
            let ink = ink.alpha(ink.a * it.seen(now));
            Some(TextHighlight::new(range, Color::TRANSPARENT).color(ink).key(name(it.key)))
        });
        hidden.collect()
    }

    /// Where the field has to be scrolled to.
    pub fn newest(&self, draft: &TextEdit) -> Option<TextHighlight> {
        let range = moved(&self.whole, &draft.text, self.newest.as_ref()?)?;
        Some(TextHighlight::new(range, Color::TRANSPARENT).key(NEWEST))
    }

    /// One more frame. Whether the words have to be drawn again.
    fn step(&mut self, now: f64, level: f32, here: bool) -> bool {
        let past = (now - self.at.replace(now).unwrap_or(now)).clamp(0.0, 0.1);
        let mut picture = self.picture.borrow_mut();
        picture.now = now;
        self.rest += past * STEPS;
        while self.rest >= 1.0 {
            self.rest -= 1.0;
            // Up at once, and down as slowly as a voice fades.
            self.level += (level - self.level) * if level > self.level { 0.3 } else { 0.09 };
            picture.trace.push_front(self.level);
            picture.trace.truncate(TRACE);
            let to = if here { 1.0 } else { 0.0 };
            picture.risen += (to - picture.risen) * 0.16;
        }
        picture.dots.retain(|it| now < it.leaves + FLIES + FADES);
        for word in &mut self.words {
            word.leaves.get_or_insert(now + word.wait);
        }
        let fading = self.words.iter().any(|it| it.fades(now));
        self.words.retain(|it| it.seen(now) < 1.0);
        self.rev.bump();
        fading
    }

    /// Sends the dots of a word on their way, to a place in the picture.
    fn send(&mut self, key: u32, place: Option<[f32; 4]>, board: [f32; 4]) {
        let mut picture = self.picture.borrow_mut();
        let now = picture.now;
        let Some(word) = self.words.iter_mut().find(|it| it.key == key && !it.flying) else { return };
        let Some([x, y, wide, high]) = place else {
            // It has not been drawn yet, or cannot be seen.
            if word.leaves.is_some_and(|it| now > it + PATIENCE) {
                (word.flying, word.leaves) = (true, Some(now - FLIES - FADES));
            }
            return;
        };
        word.flying = true;
        let leaves = word.leaves.map_or(now, |it| it.max(now));
        word.leaves = Some(leaves);
        let count = ((wide / PER_DOT) as usize).clamp(5, 28).min(MOST.saturating_sub(picture.dots.len()));
        let half = board[2] / 2.0 * WIDE;
        for at in 0..count {
            let chance = |of: u32| chance(key.wrapping_mul(64) + at as u32, of);
            let along = (at as f32 + chance(1)) / count as f32;
            // From its slopes, more of them near the middle.
            let u = (chance(2) + chance(3) - 1.0) * HEAP * 1.1;
            let up = picture.high(u) * ROWS * APART;
            picture.dots.push(Dot {
                from: [u * half, BELOW + up],
                to: [x - board[0] + along * wide, y - board[1] + high * (0.36 + 0.36 * chance(4))],
                lift: 6.0 + 16.0 * chance(5),
                leaves: leaves + f64::from(0.6 * along + 0.4 * chance(6)) * 0.16 - 0.08,
            });
        }
    }

    /// Behind what is written, over all of its box.
    pub fn draw(&self, look: &Look) -> El {
        let (picture, ink) = (self.picture.clone(), look.theme.t.foreground);
        canvas_with_live(&self.rev, move |size, _, shape| picture.borrow().draw(size, ink, shape))
            .key(BOARD)
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
    }
}

const BOARD: &str = "voice-wave";
const NEWEST: &str = "spoken-last";

fn name(key: u32) -> String {
    format!("spoken-{key}")
}

impl Picture {
    /// How high it is there, from 0 to 1. `u` goes from -1 to 1. What was said a moment ago is further out.
    fn high(&self, u: f32) -> f32 {
        let heap = (-(u / HEAP) * (u / HEAP)).exp();
        let back = u.abs() * (TRACE - 1) as f32;
        let level = |at: usize| self.trace.get(at).copied().unwrap_or(0.0);
        let (at, part) = (back as usize, back.fract());
        let level = level(at) * (1.0 - part) + level(at + 1) * part;
        let sway =
            1.0 + 0.10 * ((u * 9.0 + self.now as f32 * 1.7).sin() + (u * 17.0 - self.now as f32 * 1.1).sin());
        (heap * (0.14 + 0.86 * level.powf(0.65)) * sway * self.risen).clamp(0.0, 1.0)
    }

    fn draw(&self, [wide, high]: [f32; 2], ink: Color, mut shape: Shape) -> Shape {
        let (middle, half) = (wide / 2.0, wide / 2.0 * WIDE);
        let mut dot = |[x, y]: [f32; 2], r: f32, share: f32| {
            let shape_now = std::mem::take(&mut shape);
            shape = shape_now.rounded_rect(
                [x - r, y - r, 2.0 * r, 2.0 * r],
                2.0 * r * ROUND,
                ink.alpha(ink.a * share),
            );
        };
        let columns = (half / APART) as i32;
        for column in -columns..=columns {
            let x = column as f32 * APART;
            let u = x / half;
            let tall = self.high(u) * ROWS;
            let edge = ((1.0 - u.abs()) / 0.16).clamp(0.0, 1.0) * self.risen;
            // The lowest row is always there.
            for row in 0..=tall as i32 {
                let top = if row == 0 { 1.0 } else { (tall - row as f32).clamp(0.0, 1.0) };
                let own = chance((column + 4096) as u32, row as u32);
                // Each has its own time, and none goes out.
                let shine = 0.5 + 0.5 * (own * TAU + self.now as f32 * (0.8 + own)).sin();
                let shine = shine * shine * shine * (tall / 2.0).clamp(0.15, 1.0);
                let place = [middle + x, high - BELOW - row as f32 * APART];
                dot(place, 1.0 + 0.6 * shine, edge * top * (0.22 + 0.68 * shine));
            }
        }
        for it in &self.dots {
            let past = self.now - it.leaves;
            if past < 0.0 {
                continue;
            }
            let t = (past / FLIES).min(1.0) as f32;
            let gone = ((past - FLIES) / FADES).clamp(0.0, 1.0) as f32;
            let way = t * t * (3.0 - 2.0 * t);
            let from = [middle + it.from[0], high - it.from[1]];
            // Up first, and then along the line.
            let over = [from[0] + (it.to[0] - from[0]) * 0.35, (it.to[1] - it.lift).max(4.0)];
            let on = |k: usize| {
                let back = 1.0 - way;
                back * back * from[k] + 2.0 * back * way * over[k] + way * way * it.to[k]
            };
            let shown = (t / 0.12).min(1.0) * (1.0 - gone);
            dot([on(0), on(1)], 1.5 - 0.5 * way, 0.95 * shown);
        }
        shape
    }
}

/// Between 0 and 1, the same for the same numbers.
fn chance(a: u32, b: u32) -> f32 {
    let mut it = a.wrapping_mul(0x9e37_79b1) ^ b.wrapping_mul(0x85eb_ca77).wrapping_add(0x27d4_eb2f);
    it = (it ^ (it >> 15)).wrapping_mul(0x2c1b_3c6d);
    it = (it ^ (it >> 12)).wrapping_mul(0x297a_2d39);
    ((it ^ (it >> 15)) >> 8) as f32 / (1 << 24) as f32
}

/// Where the words in that part of a text are.
fn words(text: &str, range: Range<usize>) -> Vec<Range<usize>> {
    let part = &text[range.clone()];
    let place = |it: &str| {
        let start = range.start + (it.as_ptr().addr() - part.as_ptr().addr());
        start..start + it.len()
    };
    part.split_whitespace().map(place).collect()
}

/// Which of the words were not there before. Neither those that only are spelled in another way now, nor those that
/// stand for others.
fn fresh(before: &[&str], now: &[&str]) -> Range<usize> {
    let same = |a: &str, b: &str| {
        let bare = |it: &str| it.trim_matches(|it: char| !it.is_alphanumeric()).to_lowercase();
        bare(a) == bare(b)
    };
    let first = before.iter().zip(now).take_while(|(a, b)| same(a, b)).count();
    let most = before.len().min(now.len()) - first;
    let tail = before.iter().rev().zip(now.iter().rev()).take(most).take_while(|(a, b)| same(a, b)).count();
    let changed = before.len() - first - tail;
    let end = now.len() - tail;
    (first + changed).min(end)..end
}

impl App {
    /// Whether the wave is in the message in front of the user. It goes down once nothing is said any more.
    pub fn waves(&self) -> bool {
        let wave = &self.voice.wave;
        self.question().is_none()
            && !self.held()
            && wave.spot.is_some()
            && wave.spot == Some(self.voice_spot())
    }

    /// Whether the window has to be drawn again.
    pub fn keep_wave(&mut self, tx: &mut Tx) -> bool {
        if self.voice.wave.spot.is_none() {
            return false;
        }
        let (here, busy) = (self.waves() && self.page.is_none(), self.voice.busy());
        if !here {
            // Nobody sees it. It is there again when somebody comes back.
            self.voice.wave.drop_words();
            if !busy {
                self.voice.wave.spot = None;
            }
            return false;
        }
        let voice = &mut self.voice;
        let level = match voice.stage {
            Stage::Recording { .. } => voice.levels.back().copied().unwrap_or(0.0),
            _ => 0.0,
        };
        #[cfg(any(test, debug_assertions))]
        let level = if voice.wave.plays && !voice.levels.is_empty() {
            voice.levels[(tx.clock() * 20.0) as usize % voice.levels.len()]
        } else {
            level
        };
        let wave = &mut voice.wave;
        if std::mem::take(&mut wave.seeks) {
            // At once, or the dots would fly to where the word no longer is.
            tx.scroll_center_unless_visible_in_instant("composer", NEWEST);
        }
        let fading = wave.step(tx.clock(), level, busy);
        for key in wave.words.iter().filter(|it| !it.flying).map(|it| it.key).collect::<Vec<_>>() {
            tx.read_layout(BOARD, move |_: &mut App, board, tx| {
                tx.live_only();
                let Some(board) = board else { return };
                tx.read_layout(name(key), move |app: &mut App, place, tx| {
                    tx.live_only();
                    app.voice.wave.send(key, place, board);
                });
            });
        }
        let down = wave.picture.borrow().risen < 0.03;
        if !busy && wave.words.is_empty() && (down || wave.calm.get()) {
            wave.spot = None;
            // The box is as high as before.
            tx.animated();
            return true;
        }
        // With less motion it only follows the voice.
        tx.wake_after(if wave.calm.get() { Duration::from_millis(100) } else { Duration::ZERO });
        fading
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_new_words_fly() {
        for (before, now, new) in [
            ("", "Open the file", 0..3),
            ("Open the", "Open the file now", 2..4),
            ("Open the file", "Open the file.", 3..3),
            ("open the", "Open, the file", 2..3),
            // Corrected, and one more.
            ("Open the fiel", "Open the file now", 3..4),
            ("Open file now", "Open the file now", 1..2),
            ("One two three", "One", 1..1),
        ] {
            let split = |it: &'static str| it.split_whitespace().collect::<Vec<_>>();
            assert_eq!(fresh(&split(before), &split(now)), new, "{before} -> {now}");
        }
    }

    #[test]
    fn words_are_found_in_the_draft() {
        assert_eq!(words("Vor über, danach", 0..10), [0..3, 4..10]);
    }

    #[test]
    fn no_word_stays_hidden() {
        let mut wave = Wave::default();
        wave.begin(Spot::Thread(crucible_proto::ThreadId::new()));
        let draft = TextEdit::new("One two three");
        wave.say("", &draft, 0..13);
        assert_eq!(wave.hides(&draft, Color::WHITE).len(), 3);
        // Their places are never found.
        for frame in 0..90 {
            wave.step(f64::from(frame) / 60.0, 0.5, true);
            for key in 1..=3 {
                wave.send(key, None, [0.0; 4]);
            }
        }
        assert!(wave.words.is_empty() && wave.hides(&draft, Color::WHITE).is_empty());
    }
}
