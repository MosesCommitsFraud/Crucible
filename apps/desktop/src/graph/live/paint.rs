//! The lines beside what waits, beside the line of now, and beside who works. Those beside the commits are drawn as in
//! the graph of all branches.

use crucible_kit::{Dots, Look};
use rune::{Color, El, LineCap, Path, Shape, canvas_with, el};

use super::super::draw::{LANE, LINE, ROW, ink};
use super::model::Map;
use crate::history::SIGN;

/// How high the line of now is.
pub const NOW: f32 = 32.0;
/// A dash and the gap after it. The rows are a multiple of both together, so that they go on from row to row.
const DASH: f32 = 4.0;
const STEP: f32 = 8.0;
const RING: f32 = 4.0;

pub fn wide(map: &Map) -> f32 {
    map.layout.lanes.max(1) as f32 * LANE
}

fn x(lane: usize) -> f32 {
    (lane as f32 + 0.5) * LANE
}

/// A dashed line through points that are close to each other.
fn dashed(mut shape: Shape, points: &[[f32; 2]], color: Color) -> Shape {
    let mut gone = 0.0_f32;
    for pair in points.windows(2) {
        let ([ax, ay], [bx, by]) = (pair[0], pair[1]);
        let long = (bx - ax).hypot(by - ay);
        let mut at = 0.0;
        while at < long {
            let phase = (gone + at) % STEP;
            let is_dash = phase < DASH;
            let next = (at + if is_dash { DASH - phase } else { STEP - phase }.max(0.05)).min(long);
            if is_dash {
                let place = |it: f32| [ax + (bx - ax) * it / long, ay + (by - ay) * it / long];
                shape = shape.line(place(at), place(next), LINE, LineCap::Butt, color);
            }
            at = next;
        }
        gone += long;
    }
    shape
}

/// From the usual branch aside and then down, as [`super::super::draw`] turns upwards.
fn turn(from: f32, to: f32, middle: f32, edge: f32) -> Vec<[f32; 2]> {
    const PARTS: usize = 16;
    let half = f32::midpoint(middle, edge);
    let points = [[from, middle], [to, middle], [to, half], [to, edge]];
    (0..=PARTS)
        .map(|it| {
            let t = it as f32 / PARTS as f32;
            let u = 1.0 - t;
            let shares = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
            [0, 1].map(|axis| points.iter().zip(shares).map(|(it, share)| it[axis] * share).sum())
        })
        .collect()
}

/// Beside the pull request `at`, whatever height it has. While a card is open, `others` is how strong the lines are that
/// belong to something else.
pub fn waits(map: &Map, at: usize, others: Option<f32>, look: &Look) -> El {
    let line = |at: usize| map.waiting[at].map(|it| &map.layout.lines[it]);
    let others = others.unwrap_or(1.0);
    let faint = |it: Color| it.alpha(it.a * others);
    let own = line(at).map(|it| (x(it.lane), ink(it.tone, look)));
    // Those above go past this one.
    let past: Vec<(f32, Color)> =
        (0..at).filter_map(line).map(|it| (x(it.lane), faint(ink(it.tone, look)))).collect();
    let (muted, first, wide) = (look.theme.muted, at == 0, wide(map));
    let main = faint(muted.alpha(muted.a * 0.6));
    let color = own.map_or(muted, |it| it.1);
    let ground = look.theme.t.background;
    canvas_with(move |[_, tall], _| {
        let middle = ROW / 2.0;
        let mut shape = Shape::new();
        shape = dashed(shape, &[[x(0), if first { middle } else { 0.0 }], [x(0), tall]], main);
        for (x, color) in &past {
            shape = dashed(shape, &[[*x, 0.0], [*x, tall]], *color);
        }
        // To what stands beside it.
        shape = shape.line([x(0), middle], [wide, middle], 1.0, LineCap::Butt, color.alpha(color.a * 0.4));
        if let Some((to, color)) = own {
            let mut points = turn(x(0), to, middle, ROW);
            points.push([to, tall.max(ROW)]);
            shape = dashed(shape, &points, color);
        }
        let ring = Path::arc([x(0), middle], RING, 0.0, std::f32::consts::TAU).close();
        shape.fill_path(&ring, ground).stroke_path(&ring, LINE, LineCap::Round, color)
    })
    .key("graph")
    .pin(Some(10.0), Some(0.0), None, Some(0.0))
    .w(wide)
    .a11y_hidden()
}

/// Beside the line of now: what waits comes from above, and what goes on begins here.
pub fn now(map: &Map, look: &Look) -> El {
    let muted = look.theme.muted;
    let mut above: Vec<(f32, Color)> = map
        .waiting
        .iter()
        .flatten()
        .map(|it| &map.layout.lines[*it])
        .map(|it| (x(it.lane), ink(it.tone, look)))
        .collect();
    if !map.waiting.is_empty() {
        above.push((x(0), muted.alpha(muted.a * 0.6)));
    }
    let on = map.layout.lines.iter().filter(|it| it.on);
    let below: Vec<(f32, Color)> = on.map(|it| (x(it.lane), ink(it.tone, look))).collect();
    let (wide, line) = (wide(map), look.theme.t.primary);
    canvas_with(move |[wide, tall], _| {
        let middle = tall / 2.0;
        let mut shape = Shape::new();
        for (x, color) in &above {
            shape = dashed(shape, &[[*x, 0.0], [*x, middle]], *color);
        }
        for (x, color) in &below {
            shape = shape.line([*x, middle], [*x, tall], LINE, LineCap::Butt, *color);
        }
        shape = shape.line([0.0, middle], [wide, middle], 1.0, LineCap::Butt, line.alpha(super::LINE));
        for (x, color) in &below {
            let dot = Path::arc([*x, middle], 3.0, 0.0, std::f32::consts::TAU).close();
            shape = shape.fill_path(&dot, *color);
        }
        shape
    })
    .key("graph")
    .size(wide + 8.0, NOW)
    .a11y_hidden()
}

/// Beside a thread that works, with its mark on its line, or on none if its branch is not seen.
pub fn works(map: &Map, line: Option<usize>, look: &Look) -> El {
    let own = line.map(|it| &map.layout.lines[it]);
    let color = own.map_or(look.theme.muted, |it| ink(it.tone, look));
    let on = map.layout.lines.iter().filter(|it| it.on);
    let on: Vec<(f32, Color, bool)> =
        on.map(|it| (x(it.lane), ink(it.tone, look), own.is_some_and(|own| own.lane == it.lane))).collect();
    let lines = canvas_with(move |[_, tall], _| {
        let (middle, gap) = (tall / 2.0, SIGN / 2.0 + 2.0);
        on.iter().fold(Shape::new(), |shape, (x, color, own)| {
            let line = |shape: Shape, from: f32, to: f32| {
                shape.line([*x, from], [*x, to], LINE, LineCap::Butt, *color)
            };
            if *own {
                line(line(shape, 0.0, middle - gap), middle + gap, tall)
            } else {
                line(shape, 0.0, tall)
            }
        })
    });
    // Beside all lines, it says that it is on none of them.
    let left = own.map_or(wide(map), |it| x(it.lane) - SIGN / 2.0);
    let mark = Dots::Busy.live(SIGN, color).key("mark").pin(Some(left), Some((ROW - SIGN) / 2.0), None, None);
    let more = if own.is_none() { SIGN } else { 0.0 };
    el().key("graph")
        .size(wide(map) + more, ROW)
        .a11y_hidden()
        .child(lines.key("lines").size(wide(map), ROW))
        .child(mark)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dashes_of_one_row_go_on_in_the_next() {
        assert_eq!((ROW % STEP, NOW % STEP), (0.0, 0.0));
        let points = turn(7.0, 21.0, 24.0, 48.0);
        assert_eq!((points[0], points[points.len() - 1]), ([7.0, 24.0], [21.0, 48.0]));
    }
}
