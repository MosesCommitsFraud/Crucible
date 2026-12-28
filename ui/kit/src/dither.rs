//! Areas below a curve that dissolve towards the ground, and boxes that are filled more or less, both made of small
//! squares as [`crate::cells`] are.

use rune::{Color, El, Shape, canvas_with};

/// How wide a square is, in a small and in a large chart.
const FINE: f32 = 2.0;
const COARSE: f32 = 3.0;
/// From this height on a chart is a large one.
const LARGE: f32 = 100.0;
/// How strong the squares below the edge are beside those of the edge.
const BELOW: f32 = 0.72;
/// Of an edge with gaps every third square is left out.
const GAP: usize = 3;

/// What lies below a curve.
#[derive(Clone, Debug, PartialEq)]
pub struct Area {
    pub color: Color,
    /// From left to right, each from 0 to 1: how far to the right, and how high. Two at the same place are a step.
    pub points: Vec<[f32; 2]>,
    /// Its edge has gaps, for what is only expected.
    pub open: bool,
}

/// From which share on a square is there, in a pattern that repeats every eight squares.
fn threshold(column: usize, row: usize) -> f32 {
    // The pattern of two by two, put into itself twice.
    let two = |column: usize, row: usize| [[0, 2], [3, 1]][row % 2][column % 2];
    let value = 16 * two(column, row) + 4 * two(column / 2, row / 2) + two(column / 4, row / 4);
    (value as f32 + 0.5) / 64.0
}

/// How many of the squares are there, from the edge, 0, down to the ground, 1.
fn share(depth: f32) -> f32 {
    0.05 + 0.9 * (1.0 - depth.clamp(0.0, 1.0)).powf(1.5)
}

/// How high the curve is there, or nothing beside it.
fn height(points: &[[f32; 2]], x: f32) -> Option<f32> {
    let (first, last) = (points.first()?, points.last()?);
    if x < first[0] || x > last[0] {
        return None;
    }
    let next = points.iter().position(|it| it[0] >= x)?;
    let [to, high] = points[next];
    let [from, low] = points[next.saturating_sub(1)];
    Some(if to > from { low + (high - low) * (x - from) / (to - from) } else { high })
}

/// The row the edge is in at each column, counted from above. Where there is nothing it is the one below all rows.
fn edge(points: &[[f32; 2]], columns: usize, rows: usize) -> Vec<Option<usize>> {
    let row = |high: f32| {
        (((1.0 - high.clamp(0.0, 1.0)) * rows as f32) as usize).min(if high > 0.0 {
            rows.saturating_sub(1)
        } else {
            rows
        })
    };
    (0..columns).map(|it| height(points, (it as f32 + 0.5) / columns as f32).map(row)).collect()
}

/// Whole pixels, or the pattern would flicker.
fn side(high: f32, scale: f32) -> f32 {
    let side = if high >= LARGE { COARSE } else { FINE };
    (side * scale).round().max(1.0) / scale.max(f32::MIN_POSITIVE)
}

/// The areas, the first one at the back. It fills its place.
pub fn dithered(areas: Vec<Area>) -> El {
    canvas_with(move |[wide, high], scale| {
        let side = side(high, scale);
        let (columns, rows) = ((wide / side).floor() as usize, (high / side).floor() as usize);
        // It stands on the ground.
        let above = high - rows as f32 * side;
        let mut shape = Shape::new();
        if columns == 0 || rows == 0 {
            return shape;
        }
        let place = |column: usize, row: usize, wide: usize, high: usize| {
            [column as f32 * side, above + row as f32 * side, wide as f32 * side, high as f32 * side]
        };
        for (at, area) in areas.iter().enumerate() {
            let edge = edge(&area.points, columns, rows);
            let below = area.color.alpha(area.color.a * BELOW);
            for row in 0..rows {
                let there = |column: usize| {
                    edge[column].is_some_and(|top| {
                        let depth = (row as f32 - top as f32) / (rows - top) as f32;
                        // Each area has the pattern at another place, so that one behind another shows.
                        row > top && threshold(column + at * 3, row) < share(depth)
                    })
                };
                // Those side by side are one.
                let mut column = 0;
                while column < columns {
                    let long = (column..columns).take_while(|it| there(*it)).count();
                    if long > 0 {
                        shape = shape.rounded_rect(place(column, row, long, 1), 0.0, below);
                    }
                    column += long + 1;
                }
            }
            let mut before: Option<usize> = None;
            for (column, top) in edge.iter().enumerate() {
                if let Some(top) = top.filter(|it| *it < rows)
                    && !(area.open && column % GAP == GAP - 1)
                {
                    // A step is drawn from the end of the one before it, so that the edge has no hole.
                    let (from, to) = match before {
                        Some(before) if before > top => (top, before),
                        Some(before) if before < top => (before + 1, top + 1),
                        _ => (top, top + 1),
                    };
                    shape = shape.rounded_rect(place(column, from, 1, to - from), 0.0, area.color);
                }
                before = *top;
            }
        }
        shape
    })
    .a11y_hidden()
}

/// Adds a box that is filled as much as `share` says, from 0 to 1.
pub fn speckled(shape: Shape, [x, y, wide, high]: [f32; 4], share: f32, color: Color, scale: f32) -> Shape {
    if share >= 1.0 {
        return shape.rounded_rect([x, y, wide, high], 0.0, color);
    }
    let side = side(0.0, scale);
    let count = |of: f32| (of / side).ceil() as usize;
    let all = (0..count(high)).flat_map(|row| (0..count(wide)).map(move |column| (column, row)));
    all.filter(|(column, row)| threshold(*column, *row) < share).fold(shape, |shape, (column, row)| {
        let (left, top) = (column as f32 * side, row as f32 * side);
        shape.rounded_rect([x + left, y + top, side.min(wide - left), side.min(high - top)], 0.0, color)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_threshold_is_there_once() {
        let mut all: Vec<_> = (0..64).map(|it| (threshold(it % 8, it / 8) * 64.0) as usize).collect();
        all.sort_unstable();
        assert_eq!(all, (0..64).collect::<Vec<_>>());
    }

    #[test]
    fn it_gets_thinner_towards_the_ground() {
        assert!(share(0.0) > 0.9 && share(1.0) > 0.0);
        assert!((0..10).all(|it| share(it as f32 / 10.0) > share((it + 1) as f32 / 10.0)));
    }

    #[test]
    fn the_edge_follows_the_curve_and_its_steps() {
        let points = [[0.2, 0.5], [0.6, 0.0], [0.6, 1.0], [1.0, 1.0]];
        let edge = edge(&points, 10, 10);
        assert_eq!((edge[0], edge[1]), (None, None), "nothing is known there");
        assert_eq!((edge[2], edge[5]), (Some(5), Some(9)));
        let flat = super::edge(&[[0.0, 0.0], [1.0, 0.0]], 2, 10);
        assert_eq!(flat, [Some(10), Some(10)], "nothing is drawn for nothing");
        assert_eq!((edge[6], edge[9]), (Some(0), Some(0)));
        assert_eq!(height(&[], 0.5), None);
    }
}
