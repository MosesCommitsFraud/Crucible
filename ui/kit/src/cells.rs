//! A bar of small squares that dissolves where it ends. After Better T3's own, see tools/licenses.toml.

use rune::{Color, El, Shape, canvas_with};

/// The solid part ends so many squares before the level, and the last single ones stand so many behind it. What trails
/// is lighter than what is solid, so the eye takes the solid part for the level.
const BEFORE: f32 = 2.0;
const AFTER: f32 = 9.0;
/// A dither that repeats every four squares.
const BAYER: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
/// How strong the solid part is at its start, and in how many steps it gets there.
const START: f32 = 0.64;
const STEPS: usize = 24;

/// How big a square is. Low or short bars have finer ones.
fn side([wide, high]: [f32; 2]) -> f32 {
    if high >= 16.0 && wide >= 128.0 { 4.0 } else { 2.0 }
}

/// Up to which column all squares are there, and from which on none is.
fn edges(full: f32, columns: f32) -> (f32, f32) {
    if full <= 0.0 || columns < 1.0 {
        return (0.0, 0.0);
    }
    let level = (full.min(1.0) * columns).max(1.0);
    // Near the end nothing can trail, so it closes up to a full bar. A short one trails less, or little would look
    // like much.
    let solid = level - BEFORE.min(level * 0.3).min(columns - level);
    (solid, level + AFTER.min(level * 0.8).min(columns * 0.12))
}

/// Whether a square of the part that dissolves is there, and how much of it.
fn share(column: usize, row: usize, (solid, end): (f32, f32)) -> f32 {
    let level = (end - column as f32 - 0.5) / (end - solid).max(0.01);
    let over = level - (f32::from(BAYER[row % 4][column % 4]) + 0.5) / 16.0;
    match over {
        _ if level >= 1.0 => 1.0,
        it if it <= 0.0 => 0.0,
        it if it < 0.10 => 0.36,
        it if it < 0.24 => 0.68,
        _ => 1.0,
    }
}

/// As much of the bar as is `full`, from 0 to 1. It fills its place.
pub fn cells(full: f32, color: Color) -> El {
    canvas_with(move |size @ [wide, _], _| {
        let columns = (wide / side(size)).ceil();
        let first = edges(full, columns).0.floor();
        // Ever stronger towards its end, in whole squares.
        let step = (first / STEPS as f32).ceil().max(1.0);
        let steps = (0..(first / step).ceil() as usize).map(|at| {
            let (from, to) = (at as f32 * step, ((at + 1) as f32 * step).min(first));
            (from, to, START + (1.0 - START) * (to / first.max(1.0)))
        });
        draw(full, size, color, steps, 1.0)
    })
    .a11y_hidden()
}

/// The same of several parts, each with how large it is beside the others and how strong. A gap tells them apart, and
/// the last one dissolves.
pub fn parted(full: f32, color: Color, parts: Vec<(f32, f32)>) -> El {
    canvas_with(move |size @ [wide, _], _| {
        let columns = (wide / side(size)).ceil();
        let steps = bounds(&parts, edges(full, columns).0.floor());
        draw(full, size, color, steps.into_iter(), parts.last().map_or(1.0, |it| it.1))
    })
    .a11y_hidden()
}

/// From which column to which each part goes. One too small for a square and the gap before it is left out.
fn bounds(parts: &[(f32, f32)], first: f32) -> Vec<(f32, f32, f32)> {
    let whole = parts.iter().map(|it| it.0).sum::<f32>().max(f32::MIN_POSITIVE);
    let (mut sum, mut from) = (0.0, 0.0);
    let mut found = Vec::new();
    for (share, strength) in parts {
        sum += share;
        let to = (sum / whole * first).round();
        // Half a square is free.
        let begin = if from > 0.0 { from + 0.5 } else { 0.0 };
        if to > begin {
            found.push((begin, to, *strength));
            from = to;
        }
    }
    found
}

/// What is solid, in stretches of columns, and what dissolves behind it.
fn draw(
    full: f32,
    size: [f32; 2],
    color: Color,
    solid: impl Iterator<Item = (f32, f32, f32)>,
    last: f32,
) -> Shape {
    let ([wide, high], side) = (size, side(size));
    let columns = (wide / side).ceil();
    let (level, end) = edges(full, columns);
    let mut shape = solid.fold(Shape::new(), |shape, (from, to, strength)| {
        let place = [from * side, 0.0, (to - from) * side, high];
        shape.rounded_rect(place, 0.0, color.alpha(color.a * strength))
    });
    for row in 0..(high / side).ceil() as usize {
        for column in level.floor() as usize..end.ceil().min(columns) as usize {
            let share = share(column, row, (level, end));
            if share > 0.0 {
                let ink = color.alpha(color.a * share * last);
                shape = shape.rounded_rect(square(column, row, side, size), 0.0, ink);
            }
        }
    }
    shape
}

/// What the bar has not reached: every other square, faintly.
pub fn track(full: f32, color: Color) -> El {
    canvas_with(move |size @ [wide, high], _| {
        let side = side(size);
        let columns = (wide / side).ceil();
        let first = edges(full, columns).0.floor() as usize;
        let mut shape = Shape::new();
        for row in 0..(high / side).ceil() as usize {
            for column in (first..columns as usize).filter(|it| (it + row).is_multiple_of(2)) {
                shape = shape.rounded_rect(square(column, row, side, size), 0.0, color);
            }
        }
        shape
    })
    .a11y_hidden()
}

/// Cut off where the bar ends.
fn square(column: usize, row: usize, side: f32, [wide, high]: [f32; 2]) -> [f32; 4] {
    let (x, y) = (column as f32 * side, row as f32 * side);
    [x, y, side.min(wide - x), side.min(high - y)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_empty_and_all_is_full() {
        assert_eq!(edges(0.0, 100.0), (0.0, 0.0));
        assert_eq!(edges(1.0, 100.0).0, 100.0);
        // The least there is can be seen.
        assert!(edges(0.001, 100.0).1 >= 1.0);
    }

    #[test]
    fn parts_follow_each_other_with_a_gap() {
        let parts = bounds(&[(30.0, 1.0), (10.0, 0.6), (0.01, 0.4), (0.0, 0.2)], 40.0);
        assert_eq!(parts, [(0.0, 30.0, 1.0), (30.5, 40.0, 0.6)]);
        assert!(bounds(&[(1.0, 1.0)], 0.0).is_empty());
    }

    #[test]
    fn it_dissolves_around_its_level() {
        let (solid, end) = edges(0.5, 200.0);
        assert!(solid < 100.0 && 100.0 < end && end < 110.0);
        let there = |column| (0..8).filter(|row| share(column, *row, (solid, end)) > 0.0).count();
        assert_eq!((there(solid as usize - 1), there(end as usize + 1)), (8, 0));
        assert!((1..8).contains(&there(104)));
    }
}
