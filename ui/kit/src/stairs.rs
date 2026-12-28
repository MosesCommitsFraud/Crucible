//! Curves and dots in steps of small squares, so that lines go with what [`crate::cells`] and [`crate::dithered`] draw.

use rune::Path;

/// How wide a step is, as wide as the lines.
const STEP: f32 = 2.0;
/// How much of a corner the steps take, and what a dot lacks at each of its corners.
const CORNER: f32 = 8.0;
const CUT: f32 = 1.0;
/// Into how many parts a curve is taken apart. More than it has steps.
const PARTS: usize = 64;

/// The corners of a curve with these ends and handles, which only goes along or down. It begins and ends where the
/// curve does.
pub fn stairs(curve: [[f32; 2]; 4]) -> Vec<[f32; 2]> {
    let [from, .., to] = curve;
    let mut found = vec![from];
    for part in 1..=PARTS {
        let t = part as f32 / PARTS as f32;
        let u = 1.0 - t;
        let shares = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
        let place = |axis: usize| {
            let at: f32 = curve.iter().zip(shares).map(|(it, share)| it[axis] * share).sum();
            from[axis] + ((at - from[axis]) / STEP).round() * STEP
        };
        let next = if part == PARTS { to } else { [place(0), place(1)] };
        let last = found[found.len() - 1];
        if next[0] != last[0] && next[1] != last[1] {
            found.push([next[0], last[1]]);
        }
        if next != last {
            found.push(next);
        }
    }
    found
}

/// First along to where `to` is, and then up or down to it, with steps instead of a sharp corner.
pub fn bend(from: [f32; 2], to: [f32; 2]) -> Vec<[f32; 2]> {
    let far = [to[0] - from[0], to[1] - from[1]];
    let count = (far[0].abs().min(far[1].abs()).min(CORNER) / STEP).floor();
    let side =
        |at: f32| [to[0] - far[0].signum() * STEP * at, from[1] + far[1].signum() * STEP * (count - at)];
    let mut found = vec![from];
    for at in (0..count as usize).rev() {
        let (before, next) = (side(at as f32 + 1.0), side(at as f32));
        found.extend([before, [before[0], next[1]]]);
    }
    found.extend([[to[0], from[1] + far[1].signum() * STEP * count], to]);
    found.dedup();
    found
}

/// A line through all of them.
pub fn through(points: &[[f32; 2]]) -> Path {
    let start = Path::new().move_to(points.first().copied().unwrap_or_default());
    points.iter().skip(1).fold(start, |path, it| path.line_to(*it))
}

/// A square around `at` without its corners, which stands for a dot.
pub fn pixel_dot([x, y]: [f32; 2], radius: f32) -> Path {
    let (far, near) = (radius, (radius - CUT).max(0.0));
    let corners = [
        [-near, -far],
        [near, -far],
        [near, -near],
        [far, -near],
        [far, near],
        [near, near],
        [near, far],
        [-near, far],
        [-near, near],
        [-far, near],
        [-far, -near],
        [-near, -near],
    ];
    through(&corners.map(|it| [x + it[0], y + it[1]])).close()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each part goes along or down.
    fn is_straight(points: &[[f32; 2]]) -> bool {
        points.windows(2).all(|it| (it[0][0] == it[1][0]) != (it[0][1] == it[1][1]))
    }

    #[test]
    fn a_bend_goes_along_first_and_then_to_its_end() {
        for to in [[21.0, 48.0], [63.0, 0.0], [7.0, 48.0], [35.0, 0.0]] {
            let points = bend([49.0, 24.0], to);
            assert_eq!((points[0], points[points.len() - 1]), ([49.0, 24.0], to));
            assert!(is_straight(&points) && points[1][1] == 24.0, "{points:?}");
        }
        assert_eq!(
            bend([0.0, 0.0], [4.0, 9.0]),
            [[0.0, 0.0], [0.0, 2.0], [2.0, 2.0], [2.0, 4.0], [4.0, 4.0], [4.0, 9.0]]
        );
    }

    #[test]
    fn a_curve_goes_only_along_and_down_and_ends_where_it_did() {
        for to in [[21.0, 48.0], [35.0, 0.0], [20.5, 47.0]] {
            let points = stairs([[7.0, 24.0], [to[0], 24.0], [to[0], (24.0 + to[1]) / 2.0], to]);
            assert_eq!((points[0], points[points.len() - 1]), ([7.0, 24.0], to));
            assert!(points.len() > 8, "{points:?}");
            assert!(is_straight(&points), "{points:?}");
        }
    }
}
