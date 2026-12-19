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
