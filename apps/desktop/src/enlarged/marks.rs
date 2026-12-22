//! What can be drawn on an image, in the pixels of the image.

use rune::Color;

/// Around a line, so that it is easy to hit.
const NEAR: f32 = 3.0;
const HEAD: f32 = std::f32::consts::PI / 7.0;

#[derive(Clone, Debug, PartialEq)]
pub enum Mark {
    Line { points: Vec<[f32; 2]>, width: f32, color: Color },
    Arrow { from: [f32; 2], to: [f32; 2], width: f32, color: Color },
    Label { at: [f32; 2], size: [f32; 2], high: f32, text: String, color: Color, edge: Color },
}

impl Mark {
    /// How it is drawn when the image is `scale` as large. Words are not lines.
    pub fn path(&self, scale: f32) -> String {
        match self {
            Self::Line { points, .. } => curve(points, scale),
            Self::Arrow { from, to, width, .. } => arrow(*from, *to, *width, scale),
            Self::Label { .. } => String::new(),
        }
    }

    pub fn is_at(&self, [x, y]: [f32; 2]) -> bool {
        match self {
            Self::Line { points, width, .. } => {
                let around = width + NEAR;
                let (mut low, mut high) = ([f32::MAX; 2], [f32::MIN; 2]);
                for point in points {
                    for side in 0..2 {
                        low[side] = low[side].min(point[side] - around);
                        high[side] = high[side].max(point[side] + around);
                    }
                }
                (low[0]..=high[0]).contains(&x) && (low[1]..=high[1]).contains(&y)
            }
            // The room around an arrow is mostly empty.
            Self::Arrow { from, to, width, .. } => away(*from, *to, [x, y]) <= width + NEAR,
            Self::Label { at, size, .. } => {
                (at[0]..=at[0] + size[0]).contains(&x) && (at[1]..=at[1] + size[1]).contains(&y)
            }
        }
    }
}

/// How far a point is from the line between two others.
fn away(from: [f32; 2], to: [f32; 2], at: [f32; 2]) -> f32 {
    let along = [to[0] - from[0], to[1] - from[1]];
    let long = along[0].mul_add(along[0], along[1] * along[1]);
    let share =
        if long > 0.0 { ((at[0] - from[0]) * along[0] + (at[1] - from[1]) * along[1]) / long } else { 0.0 };
    let share = share.clamp(0.0, 1.0);
    (at[0] - from[0] - share * along[0]).hypot(at[1] - from[1] - share * along[1])
}

/// Goes through the middles between the points, so that it has no corners.
fn curve(points: &[[f32; 2]], scale: f32) -> String {
    let at = |[x, y]: [f32; 2]| format!("{:.2} {:.2}", x * scale, y * scale);
    let (Some(first), Some(last)) = (points.first(), points.last()) else { return String::new() };
    let mut path = format!("M {}", at(*first));
    for pair in points.windows(2).skip(1) {
        let middle = [(pair[0][0] + pair[1][0]) / 2.0, (pair[0][1] + pair[1][1]) / 2.0];
        path += &format!(" Q {} {}", at(pair[0]), at(middle));
    }
    path + &format!(" L {}", at(*last))
}

fn arrow(from: [f32; 2], to: [f32; 2], width: f32, scale: f32) -> String {
    let across = [to[0] - from[0], to[1] - from[1]];
    let (long, angle) = (across[0].hypot(across[1]), across[1].atan2(across[0]));
    if long < width {
        return String::new();
    }
    let head = (width * 4.5).min(long * 0.65);
    let side = |turn: f32| {
        let (sin, cos) = (angle + turn).sin_cos();
        [to[0] - head * cos, to[1] - head * sin]
    };
    let at = |[x, y]: [f32; 2]| format!("{:.2} {:.2}", x * scale, y * scale);
    let (tip, left, right) = (at(to), at(side(-HEAD)), at(side(HEAD)));
    format!("M {} L {tip} M {left} L {tip} L {right}", at(from))
}

/// Shortens an arrow to the edge of the image without turning it.
pub fn within(from: [f32; 2], to: [f32; 2], size: [f32; 2]) -> [f32; 2] {
    let mut share = 1.0f32;
    for side in 0..2 {
        let across = to[side] - from[side];
        if across != 0.0 {
            let edge = if across > 0.0 { size[side] } else { 0.0 };
            share = share.min((edge - from[side]) / across);
        }
    }
    [from[0] + (to[0] - from[0]) * share, from[1] + (to[1] - from[1]) * share]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_are_found_where_they_are() {
        let red = Color::srgb(0xef_44_44);
        let arrow = Mark::Arrow { from: [0.0, 0.0], to: [100.0, 100.0], width: 4.0, color: red };
        assert!(arrow.is_at([52.0, 48.0]) && !arrow.is_at([90.0, 10.0]) && !arrow.is_at([120.0, 120.0]));
        let line = Mark::Line { points: vec![[10.0, 10.0], [50.0, 10.0]], width: 4.0, color: red };
        assert!(line.is_at([30.0, 15.0]) && !line.is_at([30.0, 30.0]));
    }

    #[test]
    fn an_arrow_ends_at_the_edge_and_a_short_one_is_none() {
        assert_eq!(within([50.0, 50.0], [150.0, 100.0], [100.0, 100.0]), [100.0, 75.0]);
        assert_eq!(within([50.0, 50.0], [60.0, 50.0], [100.0, 100.0]), [60.0, 50.0]);
        assert_eq!(arrow([5.0, 5.0], [6.0, 5.0], 4.0, 1.0), "");
        assert!(arrow([0.0, 0.0], [50.0, 0.0], 4.0, 2.0).starts_with("M 0.00 0.00 L 100.00 0.00 M "));
    }

    #[test]
    fn a_line_has_no_corners() {
        let points = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]];
        assert_eq!(curve(&points, 1.0), "M 0.00 0.00 Q 10.00 0.00 10.00 5.00 L 10.00 10.00");
    }
}
