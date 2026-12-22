//! Colours as they are written down, and those that no theme changes: code, changes and the 16 of a terminal.

use std::fmt::{Display, Formatter};
use std::str::FromStr;

use rune::Color;
use rune_kit::Kit;
use rune_kit::diff::DiffLook;
use rune_kit::syntax::{Syntax, SyntaxTheme};
use serde::{Deserialize, Serialize};

use crate::shades::Shades;

/// The dark and the light version of something.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Both<T> {
    pub dark: T,
    pub light: T,
}

impl<T> Both<T> {
    pub fn of(&self, dark: bool) -> &T {
        if dark { &self.dark } else { &self.light }
    }

    pub fn of_mut(&mut self, dark: bool) -> &mut T {
        if dark { &mut self.dark } else { &mut self.light }
    }
}

pub(crate) struct Code {
    keyword: Rgb,
    string: Rgb,
    function: Rgb,
    kind: Rgb,
    number: Rgb,
    variable: Rgb,
    comment: Rgb,
    punctuation: Rgb,
    operator: Rgb,
    pub added_number: Rgb,
    pub removed_number: Rgb,
    added: Rgb,
    removed: Rgb,
}

/// An opaque colour as it is written down, such as `#1f1f1f`. [`Color`] holds linear light instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Rgb(u32);

impl Display for Rgb {
    fn fmt(&self, f: &mut Formatter) -> std::fmt::Result {
        write!(f, "#{:06x}", self.0)
    }
}

impl FromStr for Rgb {
    type Err = String;

    fn from_str(code: &str) -> Result<Self, String> {
        let digits = code.strip_prefix('#').filter(|it| it.len() == 6);
        let digits = digits.filter(|it| it.bytes().all(|it| it.is_ascii_hexdigit()));
        let value = digits.and_then(|it| u32::from_str_radix(it, 16).ok());
        value.map(Self).ok_or_else(|| format!("{code:?} is not a colour"))
    }
}

impl TryFrom<String> for Rgb {
    type Error = String;

    fn try_from(code: String) -> Result<Self, String> {
        code.parse()
    }
}

impl From<[u8; 3]> for Rgb {
    fn from([r, g, b]: [u8; 3]) -> Self {
        Self(u32::from_be_bytes([0, r, g, b]))
    }
}

impl From<Rgb> for String {
    fn from(color: Rgb) -> Self {
        color.to_string()
    }
}

/// The contrast that text needs, after WCAG 2.2 at level AA.
pub const LEGIBLE: f32 = 4.5;

/// The contrast text gets where the system asks for more of it, after level AAA.
pub const CLEAR: f32 = 7.0;

pub(crate) const WHITE: Rgb = rgb(0xffffff);
pub(crate) const BLACK: Rgb = rgb(0x000000);

pub(crate) const fn rgb(hex: u32) -> Rgb {
    Rgb(hex)
}

impl Rgb {
    pub fn bytes(self) -> [u8; 3] {
        let [_, r, g, b] = self.0.to_be_bytes();
        [r, g, b]
    }

    pub fn color(self) -> Color {
        Color::srgb(self.0)
    }

    /// The same the other way round, for a colour the system hands over.
    pub fn of(color: Color) -> Self {
        Self(u32::from_str_radix(&color.hex()[1..7], 16).unwrap_or(0))
    }

    /// `ink` painted over this colour at `share`, mixed the way design tools and browsers do.
    pub fn under(self, ink: Rgb, share: f32) -> Rgb {
        let mix = |shift: u32| {
            let channel = |rgb: Rgb| ((rgb.0 >> shift) & 0xff) as f32;
            ((channel(self) + (channel(ink) - channel(self)) * share).round() as u32) << shift
        };
        Rgb(mix(16) | mix(8) | mix(0))
    }

    pub(crate) fn grey(self) -> Rgb {
        let sum = (self.0 >> 16) + ((self.0 >> 8) & 0xff) + (self.0 & 0xff);
        Rgb(sum / 3 * 0x010101)
    }

    pub(crate) fn contrast(self, other: Rgb) -> f32 {
        let (a, b) = (self.color().luminance(), other.color().luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// As much closer to `text` as it takes to be read on every one of `grounds`.
    pub(crate) fn legible(self, grounds: &[Rgb], text: Rgb) -> Rgb {
        let closer = (0..20).map(|step| self.under(text, step as f32 / 20.0));
        closer.into_iter().find(|it| grounds.iter().all(|on| it.contrast(*on) >= LEGIBLE)).unwrap_or(text)
    }
}

/// The 16 colours programs in a terminal ask for by number: eight, and then each of them brighter.
pub(crate) const TERMINAL: Both<[Rgb; 16]> = Both {
    dark: [
        rgb(0x3a3a3a),
        rgb(0xff6b78),
        rgb(0x5ecc71),
        rgb(0xe0b060),
        rgb(0x6aa6ff),
        rgb(0xd568ea),
        rgb(0x68cdf2),
        rgb(0xc8c8c8),
        rgb(0x949494),
        rgb(0xff8a94),
        rgb(0x86dd94),
        rgb(0xf0c67e),
        rgb(0x93bfff),
        rgb(0xe39af2),
        rgb(0x97dff7),
        rgb(0xffffff),
    ],
    light: [
        rgb(0x1f1f1f),
        rgb(0xb3261a),
        rgb(0x106a2b),
        rgb(0x865800),
        rgb(0x1f4fb8),
        rgb(0x912ba7),
        rgb(0x0b5267),
        rgb(0x6b6b6b),
        rgb(0x5c5c5c),
        rgb(0xc9372c),
        rgb(0x187a38),
        rgb(0x8f4e17),
        rgb(0x3567d6),
        rgb(0xa83bc0),
        rgb(0x136a85),
        rgb(0x6e6e6e),
    ],
};

/// `@pierre/theme` 2.1.0, with the light colours darkened for contrast on white.
pub(crate) const CODE: Both<Code> = Both {
    dark: Code {
        keyword: rgb(0xff678d),
        string: rgb(0x5ecc71),
        function: rgb(0x9d6afb),
        kind: rgb(0xd568ea),
        number: rgb(0x68cdf2),
        variable: rgb(0xffa359),
        comment: rgb(0x8a8a8a),
        punctuation: rgb(0x8a8a8a),
        operator: rgb(0x08c0ef),
        added_number: rgb(0x07c480),
        removed_number: rgb(0xff2e3f),
        added: rgb(0x07c480),
        removed: rgb(0xff2e3f),
    },
    light: Code {
        keyword: rgb(0xb12251),
        string: rgb(0x106a2b),
        function: rgb(0x693acf),
        kind: rgb(0x912ba7),
        number: rgb(0x0b5267),
        variable: rgb(0x8f4e17),
        comment: rgb(0x5c5c5c),
        punctuation: rgb(0x4b4b4b),
        operator: rgb(0x006781),
        added_number: rgb(0x0f7a4e),
        removed_number: rgb(0xd52c36),
        added: rgb(0x18a46c),
        removed: rgb(0xd52c36),
    },
};

impl Code {
    /// `text` is what is written on the grounds without a colour.
    pub(crate) fn syntax(&self, kit: &Kit, grounds: &[Rgb], text: Rgb) -> SyntaxTheme {
        let ink = |of: Rgb| of.legible(grounds, text).color();
        SyntaxTheme::from_kit(kit)
            .with(Syntax::Keyword, ink(self.keyword))
            .with(Syntax::String, ink(self.string))
            .with(Syntax::Function, ink(self.function))
            .with(Syntax::Type, ink(self.kind))
            .with(Syntax::Number, ink(self.number))
            .with(Syntax::Property, ink(self.variable))
            .with(Syntax::Variable, ink(self.variable))
            .with(Syntax::Parameter, ink(self.variable))
            .with(Syntax::Comment, ink(self.comment))
            .with(Syntax::Punctuation, ink(self.punctuation))
            .with(Syntax::Operator, ink(self.operator))
            .with(Syntax::Inserted, ink(self.added_number))
            .with(Syntax::Deleted, ink(self.removed_number))
    }

    /// The same with colours for changes that do not need red to be told from green.
    pub(crate) fn told_apart(&self, dark: bool) -> Self {
        let (added, removed) =
            if dark { (rgb(0x51a2ff), rgb(0xff8904)) } else { (rgb(0x155dfc), rgb(0xf54900)) };
        Self { added, removed, added_number: added, removed_number: removed, ..*self }
    }

    /// What is new and what is gone.
    pub(crate) fn dots(&self) -> (Color, Color) {
        (self.added.color(), self.removed.color())
    }

    pub(crate) fn hues(&self) -> crate::Hues {
        crate::Hues {
            red: self.keyword.color(),
            orange: self.variable.color(),
            green: self.string.color(),
            blue: self.number.color(),
            violet: self.function.color(),
            pink: self.kind.color(),
        }
    }

    /// `tints` are the colours of what is new and what is gone as spots.
    pub(crate) fn shades(&self, ground: Rgb, text: Rgb, tints: (Color, Color), dark: bool) -> Shades {
        let (added, removed) = ([self.added, Rgb::of(tints.0)], [self.removed, Rgb::of(tints.1)]);
        Shades::new(ground, text, added, removed, dark)
    }

    pub(crate) fn diff(&self, kit: &Kit, shades: &Shades, line: Color) -> DiffLook {
        let (added, removed, ground) = (shades.added, shades.removed, shades.ground);
        DiffLook::from_kit(kit)
            .border(line)
            .header(ground)
            .gap(shades.gap)
            .separator(shades.gap)
            .added(added.line, added.side, added.word)
            .added_bar(added.bar)
            .added_number(added.number)
            .added_count(self.added_number.color())
            .removed(removed.line, removed.side, removed.word)
            .removed_bar(removed.bar)
            .removed_number(removed.number)
            .removed_count(self.removed_number.color())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colour_is_read_only_the_way_it_is_written() {
        assert_eq!("#1F1f00".parse(), Ok(rgb(0x1f1f00)));
        assert_eq!(rgb(0x1f1f).to_string(), "#001f1f");
        for code in ["1f1f1f", "#1f1", "#+1f1f1", "#1f1f1f0", "#äää", ""] {
            assert!(code.parse::<Rgb>().is_err(), "{code}");
        }
    }

    #[test]
    fn a_colour_changes_only_as_far_as_it_has_to() {
        for (code, card, text) in [(&CODE.dark, rgb(0x161616), WHITE), (&CODE.light, WHITE, BLACK)] {
            let code = [
                code.keyword,
                code.string,
                code.function,
                code.kind,
                code.number,
                code.variable,
                code.comment,
                code.punctuation,
                code.operator,
            ];
            for ink in code {
                assert_eq!(ink.legible(&[card], text), ink);
            }
        }
        let card = rgb(0x161616);
        let weak = rgb(0x444444).legible(&[card], WHITE);
        assert!(weak.contrast(card) >= LEGIBLE && weak.contrast(card) < 5.5);
        assert_eq!(card.legible(&[card], card), card);
    }
}
