//! The queue as lines: that of the base goes from left to right, and each branch leaves it and comes back at its turn.

use crucible_kit::Look;
use crucible_proto::{QueueStep, QueuedPull};
use crucible_theme::{font, icons};
use rune::{Color, El, LineCap, Path, Shape, canvas_with, el, icon, row, text};

use crate::graph::draw::ink;
use crate::pull_list::row::good;

/// How far lines are apart, and how far below the edge the first one is, whose name stands above it.
const LANE: f32 = 40.0;
const FIRST: f32 = 30.0;
/// What is below the last line for its name.
const BELOW: f32 = 28.0;
const NAME: f32 = 16.0;
/// How wide the way from one line to another is.
const TURN: f32 = 36.0;
/// Where the first branch leaves, how far from it the next one, and how far the last is from the end.
const LEAVES: f32 = 72.0;
const APART: f32 = 20.0;
const END: f32 = 28.0;
/// How much room the ends of two branches have at most.
const JOINS: f32 = 64.0;
const LINE: f32 = 2.0;
const DOT: f32 = 3.5;
/// More commits than this are not told apart.
const DOTS: u64 = 6;
const FAINT: f32 = 0.4;

fn faint(color: Color) -> Color {
    color.alpha(color.a * FAINT)
}

/// How high the lines of so many are.
pub fn high(count: usize) -> f32 {
    FIRST + LANE + count.saturating_sub(1) as f32 * LANE + if count > 1 { BELOW } else { 14.0 }
}

/// The colour of one in the queue, whose place counts from the start of all.
pub fn color(it: &QueuedPull, place: usize, look: &Look) -> Color {
    if it.step == QueueStep::Merged { good(look) } else { ink(place + 1, look) }
}

/// Where a branch runs.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Lane {
    leaves: f32,
    joins: f32,
    y: f32,
}

/// Those that come later run around those before them, so that no line crosses another.
fn lanes(count: usize, wide: f32) -> Vec<Lane> {
    let gap = (wide * 0.4 / count.max(1) as f32).min(JOINS);
    let of = |at: usize| {
        let after = (count - 1 - at) as f32;
        let y = if at == 0 { FIRST } else { FIRST + LANE * (at + 1) as f32 };
        Lane { leaves: LEAVES + after * APART, joins: wide - END - after * gap, y }
    };
    (0..count).map(of).collect()
}

struct Drawn {
    lane: Lane,
    color: Color,
    step: QueueStep,
    commits: u64,
}

/// `first` is the place of the first of them among all.
pub fn track(pulls: &[QueuedPull], first: usize, wide: f32, look: &Look) -> El {
    let theme = &look.theme;
    let lanes = lanes(pulls.len(), wide);
    let of = |(at, it): (usize, &QueuedPull)| Drawn {
        lane: lanes[at],
        color: color(it, first + at, look),
        step: it.step,
        commits: it.commits.clamp(1, DOTS),
    };
    let drawn: Vec<Drawn> = pulls.iter().enumerate().map(of).collect();
    let (base, done, bad) = (theme.muted, good(look), theme.error);
    let main = FIRST + LANE;
    let lines = canvas_with(move |_, _| lines(&drawn, (main, wide), (base, done, bad)));
    let name = |said: &str, sign: Color, words: Color, [x, y]: [f32; 2], room: f32| {
        row()
            .absolute(x, y)
            .h(NAME)
            .max_w(room.max(0.0))
            .gap(4.0)
            .center_y()
            .child(icon(&icons::GIT_BRANCH, 12.0).color(sign))
            .child(text(said.to_owned()).key("name").font(font::SMALL).color(words).truncate().shrink())
    };
    let names = pulls.iter().zip(&lanes).enumerate().map(|(at, (it, lane))| {
        let x = lane.leaves + TURN;
        let (y, room) =
            if at == 0 { (lane.y - NAME - 6.0, wide - x - 8.0) } else { (lane.y + 6.0, lane.joins - x) };
        let works = !matches!(it.step, QueueStep::Waits | QueueStep::Merged);
        let words = if works { theme.text } else { theme.muted };
        name(&it.branch, color(it, first + at, look), words, [x, y], room).key(format!("lane-{at}"))
    });
    let base = pulls.first().map_or("", |it| &it.base);
    let nearest = lanes.last().map_or(wide, |it| it.leaves);
    el().key("track")
        .size(wide, high(pulls.len()))
        .a11y_hidden()
        .child(lines.key("lines").absolute(0.0, 0.0).size(wide, high(pulls.len())))
        .child(name(base, theme.muted, theme.muted, [8.0, main - NAME - 6.0], nearest - 12.0).key("base"))
        .children(names)
}

fn lines(all: &[Drawn], (main, wide): (f32, f32), (base, done, bad): (Color, Color, Color)) -> Shape {
    let circle = |at: [f32; 2], radius: f32| Path::arc(at, radius, 0.0, std::f32::consts::TAU).close();
    let straight = |from: f32, to: f32, y: f32| Path::new().move_to([from, y]).line_to([to, y]);
    let turn = |x: f32, from: f32, to: f32| {
        let half = x + TURN / 2.0;
        Path::new().move_to([x, from]).cubic_to([half, from], [half, to], [x + TURN, to])
    };
    let stroke = |shape: Shape, path: &Path, color| shape.stroke_path(path, LINE, LineCap::Butt, color);
    // What is on the base already goes as far as the first branch that is not.
    let mut shape = Shape::new();
    let mut from = 0.0;
    for (at, it) in all.iter().enumerate() {
        let color = match at.checked_sub(1).map(|it| all[it].step) {
            None => base,
            Some(QueueStep::Merged) => done,
            Some(_) => faint(base),
        };
        shape = stroke(shape, &straight(from, it.lane.joins, main), color);
        from = it.lane.joins;
    }
    shape = stroke(shape, &straight(from, wide, main), faint(base));
    for it in all {
        let Lane { leaves, joins, y } = it.lane;
        let (on, back) = match it.step {
            QueueStep::Waits => (faint(it.color), faint(it.color)),
            QueueStep::Merged | QueueStep::Merges => (it.color, it.color),
            QueueStep::Updates | QueueStep::Checks | QueueStep::Stopped => (it.color, faint(it.color)),
        };
        let (start, end) = (leaves + TURN, joins - TURN);
        shape = stroke(shape, &turn(leaves, main, y), on);
        shape = stroke(shape, &straight(start, end, y), on);
        shape = stroke(shape, &turn(end, y, main), back);
        shape = shape.fill_path(&circle([leaves, main], DOT), base);
        for dot in 0..it.commits {
            let share = if it.commits == 1 { 1.0 } else { dot as f32 / (it.commits - 1) as f32 };
            let at = [start + (end - start) * share, y];
            let last = dot + 1 == it.commits;
            shape = if last && it.step == QueueStep::Stopped {
                shape.fill_path(&circle(at, DOT * 2.0), faint(bad)).fill_path(&circle(at, DOT), bad)
            } else {
                shape.fill_path(&circle(at, DOT), on)
            };
        }
        let joint = if it.step == QueueStep::Merged { done } else { back };
        shape = shape.fill_path(&circle([joins, main], DOT), joint);
    }
    shape
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn those_behind_run_around_those_before_them() {
        for (count, wide) in [(1, 280.0), (3, 320.0), (5, 400.0), (5, 900.0)] {
            let all = lanes(count, wide);
            for pair in all.windows(2) {
                assert!(
                    pair[1].leaves < pair[0].leaves && pair[1].joins > pair[0].joins && pair[1].y > pair[0].y
                );
            }
            for it in &all {
                assert!(it.leaves + 2.0 * TURN < it.joins && it.joins < wide, "{count} in {wide}: {it:?}");
                assert!(it.y < high(count));
            }
        }
    }
}
