//! What stands in the place of a picture until it is there: squares of different shades that slowly come and go. After
//! Better T3's own, see tools/licenses.toml.

use rune::{Cycle, El, LoopSpec, Shape, canvas_with, el};

use crate::Look;

/// How wide a square is, at least, and into how many a side is split at most.
const SIDE: f32 = 14.0;
const MOST: f32 = 28.0;
/// The squares change in so many groups, one after the other.
const GROUPS: u8 = 4;
const ROUND: f32 = 3.2;
const GLOWS: &[(f32, f32)] = &[(0.0, 0.35), (0.5, 1.0), (1.0, 0.35)];
const FPS: f32 = 20.0;

/// Fills the place it is in, which has to clip it.
pub fn mosaic(look: &Look) -> El {
    let ink = look.theme.t.foreground;
    let group = move |group: u8| {
        let squares = canvas_with(move |[wide, high], _| {
            let side = SIDE.max(wide.max(high) / MOST).ceil();
            let (columns, rows) = ((wide / side).ceil() as u32, (high / side).ceil() as u32);
            let all = (0..rows).flat_map(|row| (0..columns).map(move |column| (column, row)));
            all.filter(|(column, row)| chance(*column, *row) % GROUPS == group).fold(
                Shape::new(),
                |shape, (column, row)| {
                    let shade = f32::from(chance(row + 7, column + 3) % 8) / 8.0;
                    let place = [column as f32 * side, row as f32 * side, side, side];
                    shape.rounded_rect(place, 0.0, ink.alpha(ink.a * (0.02 + 0.09 * shade)))
                },
            )
        });
        let phase = f32::from(group) / f32::from(GROUPS);
        squares
            .key(format!("group-{group}"))
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .looping(LoopSpec::cycle(Cycle { period: ROUND, phase, stops: GLOWS, still: 0.7, fps: FPS }))
    };
    el().key("mosaic").absolute(0.0, 0.0).w_full().h_full().a11y_hidden().children((0..GROUPS).map(group))
}

/// The same for the same place.
fn chance(a: u32, b: u32) -> u8 {
    let it = a.wrapping_mul(0x9e37_79b1) ^ b.wrapping_mul(0x85eb_ca77).wrapping_add(0x27d4_eb2f);
    let it = (it ^ (it >> 15)).wrapping_mul(0x2c1b_3c6d);
    (it ^ (it >> 13)).to_le_bytes()[1]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_group_has_about_as_many_squares() {
        let mut found = [0; GROUPS as usize];
        for at in 0..400 {
            found[usize::from(chance(at % 20, at / 20) % GROUPS)] += 1;
        }
        assert!(found.iter().all(|it| (60..140).contains(it)), "{found:?}");
    }
}
