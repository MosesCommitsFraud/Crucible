//! Frames and blocks fill their cells. The font leaves a gap between rows.

use rune::{Color, LineCap, Path, Shape};

const LIGHT: f32 = 1.0;
const HEAVY: f32 = 2.0;

/// Draws `letter` into the cell that starts at `left`, or returns `None` if the font does that.
pub fn draw(shape: Shape, letter: char, left: f32, (width, height): (f32, f32), ink: Color) -> Option<Shape> {
    let part = |x: f32, y: f32, w: f32, h: f32| [left + x * width, y * height, w * width, h * height];
    let eighths = |number: u32| number as f32 / 8.0;
    let block = match letter {
        '▀' => Some(part(0.0, 0.0, 1.0, 0.5)),
        '▁'..='█' => {
            let share = eighths(letter as u32 - 0x2580);
            Some(part(0.0, 1.0 - share, 1.0, share))
        }
        '▉'..='▏' => Some(part(0.0, 0.0, eighths(0x2590 - letter as u32), 1.0)),
        '▐' => Some(part(0.5, 0.0, 0.5, 1.0)),
        '▔' => Some(part(0.0, 0.0, 1.0, eighths(1))),
        '▕' => Some(part(eighths(7), 0.0, eighths(1), 1.0)),
        _ => None,
    };
    if let Some(block) = block {
        return Some(shape.rect(block, ink));
    }
    let (x, y) = (left + (width / 2.0).floor(), (height / 2.0).floor());
    if ('═'..='╬').contains(&letter) {
        return Some(double(shape, letter as u32 - '═' as u32, [left, x, left + width], [y, height], ink));
    }
    let (middle, right) = ([x + LIGHT / 2.0, y + LIGHT / 2.0], left + width);
    // From one side to another, around the middle.
    let corner = |side: f32, end: f32| {
        let radius = width / 2.0;
        let towards = |to: f32, from: f32| from + (to - from).signum() * radius;
        let path = Path::new()
            .move_to([side, middle[1]])
            .line_to([towards(side, middle[0]), middle[1]])
            .quad_to(middle, [middle[0], towards(end, middle[1])])
            .line_to([middle[0], end]);
        shape.clone().stroke_path(&path, LIGHT, LineCap::Butt, ink)
    };
    match letter {
        '╭' => return Some(corner(right, height)),
        '╮' => return Some(corner(left, height)),
        '╯' => return Some(corner(left, 0.0)),
        '╰' => return Some(corner(right, 0.0)),
        _ => {}
    }
    let thickness = if "━┃┏┓┗┛┣┫┳┻╋".contains(letter) { HEAVY } else { LIGHT };
    let [to_left, up, to_right, down] = match letter {
        '─' | '━' => [true, false, true, false],
        '│' | '┃' => [false, true, false, true],
        '┌' | '┏' => [false, false, true, true],
        '┐' | '┓' => [true, false, false, true],
        '└' | '┗' => [false, true, true, false],
        '┘' | '┛' => [true, true, false, false],
        '├' | '┣' => [false, true, true, true],
        '┤' | '┫' => [true, true, false, true],
        '┬' | '┳' => [true, false, true, true],
        '┴' | '┻' => [true, true, true, false],
        '┼' | '╋' => [true, true, true, true],
        _ => return None,
    };
    let mut shape = shape;
    if to_left || to_right {
        let (from, to) = (if to_left { left } else { x }, if to_right { right } else { x + thickness });
        shape = shape.rect([from, y, to - from, thickness], ink);
    }
    if up || down {
        let (from, to) = (if up { 0.0 } else { y }, if down { height } else { y + thickness });
        shape = shape.rect([x, from, thickness, to - from], ink);
    }
    Some(shape)
}

/// Draws the line with this number, counted from `═`. Each one is double, at least in one direction: one thin line
/// on each side of where a single one would be, which meet others within the 3 by 3 squares around the middle.
fn double(
    mut shape: Shape,
    number: u32,
    [left, x, right]: [f32; 3],
    [y, bottom]: [f32; 2],
    ink: Color,
) -> Shape {
    let ([to_left, up, to_right, down], across, along) = match number {
        0 => ([true, false, true, false], true, false),
        1 => ([false, true, false, true], false, true),
        // Three of each, of which the last is double in both directions.
        _ => {
            let sides = match (number - 2) / 3 {
                0 => [false, false, true, true],
                1 => [true, false, false, true],
                2 => [false, true, true, false],
                3 => [true, true, false, false],
                4 => [false, true, true, true],
                5 => [true, true, false, true],
                6 => [true, false, true, true],
                7 => [true, true, true, false],
                _ => [true; 4],
            };
            match (number - 2) % 3 {
                0 => (sides, true, false),
                1 => (sides, false, true),
                _ => (sides, true, true),
            }
        }
    };
    let mut fill = |x: f32, y: f32, width: f32, height: f32| {
        shape = std::mem::take(&mut shape).rect([x, y, width, height], ink);
    };
    let beside = |double: bool| if double { [-1.0, 1.0].as_slice() } else { [0.0].as_slice() };
    // Up to the squares.
    for at in beside(across) {
        if to_left {
            fill(left, y + at, x - 1.0 - left, 1.0);
        }
        if to_right {
            fill(x + 2.0, y + at, right - x - 2.0, 1.0);
        }
    }
    for at in beside(along) {
        if up {
            fill(x + at, 0.0, 1.0, y - 1.0);
        }
        if down {
            fill(x + at, y + 2.0, 1.0, bottom - y - 2.0);
        }
    }
    for row in [-1, 0, 1] {
        for column in [-1, 0, 1] {
            let side = match column {
                -1 => to_left,
                1 => to_right,
                _ => false,
            };
            let end = match row {
                -1 => up,
                1 => down,
                _ => false,
            };
            let filled = match (across, along, column, row) {
                // Open towards each side it goes to.
                (true, true, 0, 0) => false,
                (true, true, 0, _) => !end,
                (true, true, _, 0) => !side,
                (true, true, ..) => true,
                // A single line goes through a double one, or closes its end, but does not enter it from a side.
                (true, false, 0, 0) => (up && down) || !(to_left && to_right),
                (true, false, 0, _) => true,
                (true, false, _, _) => row != 0 && side,
                (_, _, 0, 0) => (to_left && to_right) || !(up && down),
                (_, _, _, 0) => true,
                (_, _, _, _) => column != 0 && end,
            };
            if filled {
                fill(x + column as f32, y + row as f32, 1.0, 1.0);
            }
        }
    }
    shape
}
