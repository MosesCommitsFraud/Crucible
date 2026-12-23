//! The sign of Crucible as something to pour: how far every point is from its edge, and where its strands are.

use std::f32::consts::TAU;
use std::fmt::Write as _;
use std::sync::LazyLock;

use rune::{Icon, Pixels};

type Point = [f32; 2];

const SIGN: &str = include_str!("../../../../design/final/zeichen-glut.svg");
const NAME: &str = include_str!("../../../../design/final/schriftzug-hell.svg");

/// The middle that its strands turn around, and where the light end of it is. The shader knows the same numbers.
pub const MIDDLE: Point = [268.0, 268.0];
/// The part of the drawing that the map covers, from its corner.
const CORNER: Point = [48.0, 42.0];
const SPAN: f32 = 420.0;
const SIDE: usize = 384;
/// How far the three channels reach: near the edge on both sides, away from it, and into it.
const NEAR: f32 = 12.0;
const AWAY: f32 = 120.0;
const INTO: f32 = 46.0;
/// Where the angle starts, in the gap between the first strand and the head.
const START: f32 = -20.0;

/// The curves of the only path in a file of ours, with `M`, `C` and `Z` in absolute numbers.
fn path(file: &'static str) -> &'static str {
    file.split(" d=\"").nth(1).and_then(|it| it.split('"').next()).unwrap_or_default()
}

fn outline(path: &str) -> Vec<Point> {
    let numbers: Vec<f32> = path
        .split(|it: char| !(it.is_ascii_digit() || it == '.' || it == '-'))
        .filter_map(|it| it.parse().ok())
        .collect();
    let points: Vec<Point> = numbers.as_chunks::<2>().0.to_vec();
    let Some((&first, curves)) = points.split_first() else { return Vec::new() };
    let mut line = vec![first];
    let mut from = first;
    for curve in curves.as_chunks::<3>().0 {
        const PIECES: u8 = 6;
        for piece in 1..=PIECES {
            let t = f32::from(piece) / f32::from(PIECES);
            let u = 1.0 - t;
            let at = |axis: usize| {
                u * u * u * from[axis]
                    + 3.0 * u * u * t * curve[0][axis]
                    + 3.0 * u * t * t * curve[1][axis]
                    + t * t * t * curve[2][axis]
            };
            line.push([at(0), at(1)]);
        }
        from = curve[2];
    }
    line
}

/// How far `at` is from the edge of the closed `line`, more than nothing inside.
fn depth(line: &[Point], at: Point) -> f32 {
    let (mut near, mut inside) = (f32::MAX, false);
    for (index, &a) in line.iter().enumerate() {
        let b = line[(index + 1) % line.len()];
        let (along, to) = ([b[0] - a[0], b[1] - a[1]], [at[0] - a[0], at[1] - a[1]]);
        let long = along[0] * along[0] + along[1] * along[1];
        let share =
            if long > 0.0 { ((to[0] * along[0] + to[1] * along[1]) / long).clamp(0.0, 1.0) } else { 0.0 };
        let off = [to[0] - along[0] * share, to[1] - along[1] * share];
        near = near.min(off[0] * off[0] + off[1] * off[1]);
        if (a[1] > at[1]) != (b[1] > at[1]) && to[0] < along[0] * to[1] / along[1] {
            inside = !inside;
        }
    }
    if inside { near.sqrt() } else { -near.sqrt() }
}

/// Textures are read as light, so that a number has to be written the way a colour is.
fn written(share: f32) -> u8 {
    let share = share.clamp(0.0, 1.0);
    let it = if share <= 0.003_130_8 { share * 12.92 } else { 1.055 * share.powf(1.0 / 2.4) - 0.055 };
    // From 0 to 255.
    (it * 255.0).round() as u8
}

/// What the shader draws from, and the places where metal can run.
pub struct Mould {
    pub map: Pixels,
    line: Vec<Point>,
}

impl Mould {
    pub fn new() -> Self {
        let line = outline(path(SIGN));
        let mut map = vec![255; SIDE * SIDE * 4];
        let rows = SIDE.div_ceil(std::thread::available_parallelism().map_or(4, usize::from));
        std::thread::scope(|scope| {
            for (part, rows_of) in map.chunks_mut(rows * SIDE * 4).enumerate() {
                let line = &line;
                scope.spawn(move || {
                    for (index, texel) in rows_of.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                        let place = |it: usize| (it as f32 + 0.5) * SPAN / SIDE as f32;
                        let (x, y) = (index % SIDE, part * rows + index / SIDE);
                        let deep = depth(line, [CORNER[0] + place(x), CORNER[1] + place(y)]);
                        texel[0] = written(0.5 + deep / NEAR / 2.0);
                        texel[1] = written(-deep / AWAY);
                        texel[2] = written(deep / INTO);
                    }
                });
            }
        });
        let side = SIDE as u32;
        Self { map: Pixels::from_rgba(side, side, map), line }
    }

    /// The middles of the strands where the metal has come to after `turned` degrees, from the outer one to the inner.
    pub fn strands(&self, turned: f32) -> Vec<Point> {
        let angle = (START - turned) / 360.0 * TAU;
        let at = |far: f32| [MIDDLE[0] + far * angle.cos(), MIDDLE[1] + far * angle.sin()];
        let (mut found, mut from) = (Vec::new(), None);
        for far in (30..175).rev().map(|it| it as f32) {
            match (depth(&self.line, at(far)) > 0.0, from) {
                (true, None) => from = Some(far),
                (false, Some(start)) => {
                    found.push(at(f32::midpoint(start, far)));
                    from = None;
                }
                _ => {}
            }
        }
        found
    }
}

/// A path of ours as an icon, moved and scaled into a square of 24.
fn icon(name: &'static str, file: &'static str, corner: Point, span: f32) -> Icon {
    let scale = 24.0 / span;
    let mut moved = String::from(r#"<path fill="currentColor" d=""#);
    let (mut number, mut count) = (String::new(), 0_usize);
    let mut flush = |number: &mut String, moved: &mut String| {
        if let Ok(it) = number.parse::<f32>() {
            let _ = write!(moved, "{:.4}", (it - corner[count % 2]) * scale);
            count += 1;
        }
        number.clear();
    };
    for sign in path(file).chars() {
        if sign.is_ascii_digit() || sign == '.' || sign == '-' {
            number.push(sign);
        } else {
            flush(&mut number, &mut moved);
            moved.push(sign);
        }
    }
    moved.push_str("\"/>");
    Icon { name, view: 24.0, body: moved.leak() }
}

/// Where the shader cannot run, the sign lies there as it is. It covers the same part as the map.
pub static WHOLE: LazyLock<Icon> = LazyLock::new(|| icon("setup-sign", SIGN, CORNER, SPAN));
/// The name in its own letters, as wide as the square and at its top.
pub static LETTERS: LazyLock<Icon> = LazyLock::new(|| icon("setup-name", NAME, [0.0, 0.0], 1000.0));

/// How far the map reaches to every side of `middle_of_map`.
pub const MAP: f32 = SPAN;
pub const MAP_CORNER: Point = CORNER;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metal_runs_in_one_strand_after_the_other_and_then_in_one() {
        let mould = Mould::new();
        for (turned, strands) in
            [(5.0, 0), (30.0, 1), (60.0, 2), (120.0, 3), (180.0, 3), (260.0, 1), (330.0, 1)]
        {
            assert_eq!(mould.strands(turned).len(), strands, "after {turned} degrees");
        }
    }

    const HEAD: Point = [347.3, 303.0];

    #[test]
    fn the_head_is_the_deepest_place_and_the_middle_is_empty() {
        let line = outline(path(SIGN));
        assert!(depth(&line, HEAD) > 40.0);
        assert!(depth(&line, MIDDLE) < 0.0);
    }

    #[test]
    fn the_icons_keep_every_curve() {
        let curves = |it: &str| it.matches('C').count();
        assert_eq!(curves(WHOLE.body), curves(SIGN), "the title and the colour have one C each");
        assert!(!LETTERS.body.contains("NaN") && LETTERS.body.len() > 500);
    }
}
