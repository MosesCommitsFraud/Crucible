//! The colours of changes, mixed from the theme's ground and writing the way DevBench's stylesheet mixes them. See
//! THIRD_PARTY_NOTICES.md.

use rune::Color;

use crate::palette::{BLACK, Both, Rgb, WHITE, rgb};

/// What is new, what is gone, or what is chosen.
#[derive(Clone, Copy, Debug, PartialEq, Hash)]
pub struct Shade {
    /// The strong colour at the edge of a line, and its number.
    pub bar: Color,
    /// Between the stripes of that edge, where it has some.
    pub stripe: Color,
    pub line: Color,
    /// The same below the pointer.
    pub line_on: Color,
    /// Behind the number.
    pub side: Color,
    pub side_on: Color,
    /// Behind the words that changed in a line.
    pub word: Color,
    pub number: Color,
}

/// Everything a list of changes is drawn with, apart from the colours of its code.
#[derive(Clone, Copy, Debug, PartialEq, Hash)]
pub struct Shades {
    pub ground: Color,
    pub text: Color,
    pub number: Color,
    /// A line that stayed, below the pointer.
    pub ground_on: Color,
    pub added: Shade,
    pub removed: Shade,
    pub picked: Shade,
    /// The line of a file that the cursor is in. Its number is the one of what is chosen.
    pub here: Color,
    /// Where the other half has a line and this one has none: behind the missing number, and the lines across the rest.
    pub empty: Color,
    pub hatch: Color,
    /// A row that stands for lines left out.
    pub gap: Color,
    pub gap_on: Color,
    pub gap_text: Color,
    pub gap_text_on: Color,
    /// The names of files that are not as they were, or no longer where they were.
    pub modified: Color,
    pub renamed: Color,
}

/// What is chosen has the same colour in every theme.
const PICKED: Rgb = rgb(0x009fff);
/// Code without a colour of its own, as `@pierre/theme` writes it.
const PLAIN: Both<Rgb> = Both { dark: rgb(0xfbfbfb), light: rgb(0x070707) };

impl Shades {
    /// What is new and what is gone each have a strong colour, and another that tints their lines.
    pub(crate) fn new(ground: Rgb, text: Rgb, added: [Rgb; 2], removed: [Rgb; 2], dark: bool) -> Self {
        let pick = |of_dark: f32, of_light: f32| if dark { of_dark } else { of_light };
        let pole = if dark { WHITE } else { BLACK };
        let shade = |[base, tint]: [Rgb; 2], number: Rgb| {
            let line_target = ground.under(tint, pick(0.30, 0.50));
            let line = through_lab(ground, line_target, pick(0.20, 0.12));
            let side = through_lab(ground, ground.under(tint, pick(0.40, 0.65)), pick(0.15, 0.09));
            let on = |it: Rgb| through_lab(it, line_target, pick(0.09, 0.03)).color();
            Shade {
                bar: base.color(),
                stripe: through_lab(ground, base, pick(0.20, 0.12)).color(),
                line: line.color(),
                line_on: on(line),
                side: side.color(),
                side_on: on(side),
                word: base.color().alpha(pick(0.20, 0.15)),
                number: number.color(),
            }
        };
        let plain = PLAIN.of(dark).legible(&[ground], text);
        let context = through_lab(ground, pole, pick(0.075, 0.015));
        Self {
            ground: ground.color(),
            text: plain.color(),
            number: through_lab(ground, plain, 0.65).color(),
            ground_on: through_lab(ground, ground.under(text, 0.06), pick(0.09, 0.03)).color(),
            added: shade(added, added[0]),
            removed: shade(removed, removed[0]),
            picked: shade([PICKED; 2], through_lab(pole, PICKED, pick(0.75, 0.65))),
            here: through_lab(ground, PICKED, 0.15).color(),
            empty: through_lab(ground, context, pick(0.45, 0.90)).color(),
            hatch: ground.under(text, 0.10).color(),
            gap: ground.under(text, 0.03).color(),
            gap_on: ground.under(text, 0.08).color(),
            gap_text: ground.under(text, 0.50).color(),
            gap_text_on: text.color(),
            modified: rgb(if dark { 0x08c0ef } else { 0x1ca1c7 }).color(),
            renamed: rgb(if dark { 0xffd452 } else { 0xd5a910 }).color(),
        }
    }
}

/// The white that CIE Lab is measured against in CSS.
const D50: [f64; 3] = [0.3457 / 0.3585, 1.0, (1.0 - 0.3457 - 0.3585) / 0.3585];

/// From linear red, green and blue to XYZ seen in the light of `D50`, and back.
const TO_XYZ: [[f64; 3]; 3] =
    [[0.4360657, 0.3851515, 0.1430784], [0.2224932, 0.7168870, 0.0606169], [0.0139239, 0.0970800, 0.7140994]];
const FROM_XYZ: [[f64; 3]; 3] = [
    [3.1341359, -1.6173864, -0.4906619],
    [-0.9787955, 1.9162544, 0.0334427],
    [0.0719554, -0.2289769, 1.4053860],
];

fn times(by: [[f64; 3]; 3], it: [f64; 3]) -> [f64; 3] {
    by.map(|row| row[0] * it[0] + row[1] * it[1] + row[2] * it[2])
}

const EPSILON: f64 = 216.0 / 24389.0;
const KAPPA: f64 = 24389.0 / 27.0;

fn lab(color: Rgb) -> [f64; 3] {
    let linear = color.bytes().map(|it| {
        let it = f64::from(it) / 255.0;
        if it <= 0.04045 { it / 12.92 } else { ((it + 0.055) / 1.055).powf(2.4) }
    });
    let xyz = times(TO_XYZ, linear);
    let [x, y, z] = std::array::from_fn(|at| {
        let it = xyz[at] / D50[at];
        if it > EPSILON { it.cbrt() } else { (KAPPA * it + 16.0) / 116.0 }
    });
    [116.0 * y - 16.0, 500.0 * (x - y), 200.0 * (y - z)]
}

fn from_lab([l, a, b]: [f64; 3]) -> Rgb {
    let y = (l + 16.0) / 116.0;
    let back = |it: f64| if it.powi(3) > EPSILON { it.powi(3) } else { (116.0 * it - 16.0) / KAPPA };
    let seen =
        [back(y + a / 500.0), if l > KAPPA * EPSILON { y.powi(3) } else { l / KAPPA }, back(y - b / 200.0)];
    let linear = times(FROM_XYZ, std::array::from_fn(|at| seen[at] * D50[at]));
    Rgb::from(linear.map(|it| {
        let it = if it <= 0.0031308 { it * 12.92 } else { 1.055 * it.powf(1.0 / 2.4) - 0.055 };
        (it.clamp(0.0, 1.0) * 255.0).round() as u8
    }))
}

/// `share` of the way from one colour to the other, as `color-mix(in lab, …)` goes it.
fn through_lab(from: Rgb, to: Rgb, share: f32) -> Rgb {
    let (from, to) = (lab(from), lab(to));
    from_lab(std::array::from_fn(|at| from[at] + (to[at] - from[at]) * f64::from(share)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Measured in pictures of the original, whose green lies a little outside of what a screen can show.
    #[test]
    fn changes_have_the_colours_of_the_original() {
        let near = |ours: Color, theirs: u32| {
            let (ours, theirs) = (Rgb::of(ours), rgb(theirs));
            let far = ours.bytes().iter().zip(theirs.bytes()).any(|(a, b)| a.abs_diff(b) > 2);
            assert!(!far, "{ours} instead of {theirs}");
        };
        let dark = Shades::new(
            BLACK,
            rgb(0xf5f5f5),
            [rgb(0x07c480), rgb(0x00bc7d)],
            [rgb(0xff2e3f), rgb(0xfb2c36)],
            true,
        );
        let light = Shades::new(
            rgb(0xfcfcfc),
            rgb(0x262626),
            [rgb(0x18a46c), rgb(0x00bc7d)],
            [rgb(0xd52c36), rgb(0xfb2c36)],
            false,
        );
        for (ours, theirs) in [
            (dark.added.line, 0x02110b),
            (dark.added.side, 0x04110b),
            (dark.removed.line, 0x170705),
            (dark.removed.side, 0x170806),
            (dark.removed.stripe, 0x331512),
            (dark.number, 0x9b9b9b),
            (light.number, 0x565656),
            (dark.empty, 0x0c0c0c),
            (dark.hatch, 0x181818),
            (dark.gap, 0x070707),
            (dark.gap_text, 0x7a7a7a),
            (light.added.line, 0xecf9f4),
            (light.added.side, 0xeef9f5),
            (light.removed.line, 0xfef0f0),
            (light.removed.side, 0xfef1f0),
            (light.removed.stripe, 0xfde6e2),
            (light.empty, 0xf8f8f8),
        ] {
            near(ours, theirs);
        }
    }

    #[test]
    fn a_colour_comes_back_from_lab() {
        for color in [0x000000, 0xffffff, 0x07c480, 0xff2e3f, 0x009fff, 0x123456] {
            assert_eq!(from_lab(lab(rgb(color))), rgb(color));
        }
    }
}
