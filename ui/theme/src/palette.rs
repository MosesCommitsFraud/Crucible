//! The raw values from `docs/entscheidungen/0001-design.md` and `0004-tiefe-und-farbe.md`.

use std::fmt::{Display, Formatter};
use std::str::FromStr;

use rune::Color;
use rune_kit::Kit;
use rune_kit::diff::DiffLook;
use rune_kit::syntax::{Syntax, SyntaxTheme};
use serde::{Deserialize, Serialize};

/// The dark and the light version of something.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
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

/// What makes up a theme. Everything else follows from it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Colors {
    pub frame: Rgb,
    pub card: Rgb,
    pub text: Rgb,
    pub muted: Rgb,
    /// The same on the frame, where the wallpaper may shine through.
    pub frame_muted: Rgb,
    pub line: Rgb,
    /// The main action and the writing on it.
    pub primary: Rgb,
    pub on_primary: Rgb,
}

/// One of the colours of a theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Frame,
    Card,
    Text,
    Muted,
    FrameMuted,
    Line,
    Primary,
    OnPrimary,
}

impl Role {
    pub const ALL: [Self; 8] = [
        Self::Frame,
        Self::Card,
        Self::Text,
        Self::Muted,
        Self::FrameMuted,
        Self::Line,
        Self::Primary,
        Self::OnPrimary,
    ];
}

/// What says that something failed or waits for the user, on the card and on the frame.
pub(crate) struct Signals {
    pub error: Rgb,
    pub attention: Rgb,
    pub frame_error: Rgb,
    pub frame_attention: Rgb,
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
    pub added_number: Rgb,
    pub removed_number: Rgb,
    added: Rgb,
    removed: Rgb,
    /// How much of `added` and `removed` tints a changed line.
    tint: (f32, f32),
    /// The same for the words that changed in it.
    word: (f32, f32),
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

const fn rgb(hex: u32) -> Rgb {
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
    pub(crate) fn under(self, ink: Rgb, share: f32) -> Rgb {
        let mix = |shift: u32| {
            let channel = |rgb: Rgb| ((rgb.0 >> shift) & 0xff) as f32;
            ((channel(self) + (channel(ink) - channel(self)) * share).round() as u32) << shift
        };
        Rgb(mix(16) | mix(8) | mix(0))
    }

    /// Lightness, chroma and hue in OKLCH.
    pub fn lch(self) -> [f32; 3] {
        let [l, a, b, _] = self.color().to_oklab();
        [l, a.hypot(b), b.atan2(a).to_degrees().rem_euclid(360.0)]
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

impl Colors {
    /// The colours of a contrast theme of the system. It knows one ground and one colour to write with, so frame
    /// and card are the same and second lines are written like the first.
    pub fn forced(asks: &rune::SystemContrast) -> Self {
        let text = Rgb::of(asks.text);
        Self {
            frame: Rgb::of(asks.window),
            card: Rgb::of(asks.window),
            text,
            muted: text,
            frame_muted: text,
            line: Rgb::of(asks.button_text),
            primary: Rgb::of(asks.highlight),
            on_primary: Rgb::of(asks.highlight_text),
        }
    }

    pub fn get(&self, role: Role) -> Rgb {
        let mut colors = *self;
        *colors.at(role)
    }

    pub fn set(&mut self, role: Role, color: Rgb) {
        *self.at(role) = color;
    }

    fn at(&mut self, role: Role) -> &mut Rgb {
        match role {
            Role::Frame => &mut self.frame,
            Role::Card => &mut self.card,
            Role::Text => &mut self.text,
            Role::Muted => &mut self.muted,
            Role::FrameMuted => &mut self.frame_muted,
            Role::Line => &mut self.line,
            Role::Primary => &mut self.primary,
            Role::OnPrimary => &mut self.on_primary,
        }
    }

    /// How well writing in this colour can be read where it is hardest, if there is any.
    pub fn contrast(&self, role: Role) -> Option<f32> {
        let [bright, dim] = self.frames();
        let field = self.field();
        let grounds: &[Rgb] = match role {
            Role::Text => &[self.card, bright, dim],
            // Second lines stand on the card, and in what opens and in fields, which are no brighter than a field.
            Role::Muted => &[self.card, field],
            Role::FrameMuted => &[bright, dim],
            Role::OnPrimary => &[self.primary],
            Role::Frame | Role::Card | Role::Line | Role::Primary => return None,
        };
        grounds.iter().map(|it| self.get(role).contrast(*it)).reduce(f32::min)
    }

    /// The nearest colour to this one that can be read where it stands: the same, a little lighter or a little
    /// darker, whichever needs the smaller step. `None` if it can be read already or has nothing to stand on.
    pub fn legible(&self, role: Role) -> Option<Rgb> {
        const STEPS: u16 = 100;
        if self.contrast(role)? >= LEGIBLE {
            return None;
        }
        let own = self.get(role);
        let fits = |color: Rgb| {
            let mut tried = *self;
            tried.set(role, color);
            tried.contrast(role).is_some_and(|it| it >= LEGIBLE)
        };
        (1..=STEPS).map(|step| f32::from(step) / f32::from(STEPS)).find_map(|share| {
            [WHITE, BLACK].into_iter().map(|ink| own.under(ink, share)).find(|it| fits(*it))
        })
    }

    /// The same colours for a system that asks for more contrast: second lines halfway to the text, and lines a
    /// third of the way, so that an edge is seen as one.
    pub fn clearer(&self) -> Self {
        Self {
            muted: self.muted.under(self.text, 0.5),
            frame_muted: self.frame_muted.under(self.text, 0.5),
            line: self.line.under(self.text, 1.0 / 3.0),
            ..*self
        }
    }

    /// The main action in the tone `hue` (in degrees of OKLCH), as light and as colourful as the one Crucible comes
    /// with. What is written on it is white or black, whichever reads better. Where neither reads well enough, as on
    /// a bright yellow, the action gets only as much darker or lighter as it must.
    pub fn with_accent(self, hue: f32) -> Self {
        let designed = CRUCIBLE.of(self.dark()).primary;
        let [lightness, chroma, _] = designed.lch();
        let tried = |step: u16| {
            let shift = f32::from(step) * 0.005;
            [(WHITE, lightness - shift), (BLACK, lightness + shift)].map(|(ink, l)| {
                let primary = Rgb::of(rune::oklch_mapped(l.clamp(0.0, 1.0), chroma, hue));
                (primary.contrast(ink), primary, ink)
            })
        };
        let (_, primary, on_primary) = (0..=100)
            .flat_map(tried)
            .find(|(contrast, ..)| *contrast >= LEGIBLE)
            .unwrap_or((0.0, designed, CRUCIBLE.of(self.dark()).on_primary));
        Self { primary, on_primary, ..self }
    }

    /// Whether the card is the dark one of a theme.
    pub(crate) fn dark(&self) -> bool {
        self.card.contrast(BLACK) < self.card.contrast(WHITE)
    }

    /// What a field is drawn on: the card with a little of the ink over it.
    pub(crate) fn field(&self) -> Rgb {
        let dark = self.dark();
        self.card.under(if dark { WHITE } else { BLACK }, if dark { crate::FIELD.0 } else { crate::FIELD.1 })
    }

    /// The frame with the worst a wallpaper can do behind the glass. The system's own material dims a bright
    /// wallpaper in the dark and lifts a dark one in the light, so neither gets through as it is.
    pub(crate) fn frames(&self) -> [Rgb; 2] {
        let dark = self.dark();
        let behind = if dark { [rgb(0xa0a0a0), BLACK] } else { [WHITE, rgb(0x707070)] };
        behind.map(|it| it.under(self.frame, crate::FRAME_COVER))
    }
}

pub(crate) const SIGNALS: Both<Signals> = Both {
    dark: Signals {
        error: rgb(0xff8080),
        attention: rgb(0xffa62b),
        frame_error: rgb(0xffb3b3),
        frame_attention: rgb(0xffb54d),
    },
    light: Signals {
        error: rgb(0xb3261a),
        attention: rgb(0x865800),
        frame_error: rgb(0x9e1f15),
        frame_attention: rgb(0x744c00),
    },
};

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

pub(crate) const CRUCIBLE: Both<Colors> = Both {
    dark: Colors {
        frame: rgb(0x202225),
        card: rgb(0x161616),
        text: rgb(0xf5f5f6),
        muted: rgb(0x9d9da1),
        frame_muted: rgb(0xacadb2),
        line: rgb(0x2b2b2d),
        primary: rgb(0x2e6fde),
        on_primary: rgb(0xffffff),
    },
    light: Colors {
        frame: rgb(0xebecef),
        card: rgb(0xffffff),
        text: rgb(0x1b1b1d),
        muted: rgb(0x69696e),
        frame_muted: rgb(0x55565b),
        line: rgb(0xe3e3e6),
        primary: rgb(0x2467d6),
        on_primary: rgb(0xffffff),
    },
};

pub(crate) const MONOCHROME: Both<Colors> = Both {
    dark: Colors {
        frame: rgb(0x222222),
        card: rgb(0x161616),
        text: rgb(0xebebeb),
        muted: rgb(0x9c9c9c),
        frame_muted: rgb(0xb0b0b0),
        line: rgb(0x2d2d2d),
        primary: rgb(0xebebeb),
        on_primary: rgb(0x161616),
    },
    light: Colors {
        frame: rgb(0xececec),
        card: rgb(0xffffff),
        text: rgb(0x1f1f1f),
        muted: rgb(0x6b6b6b),
        frame_muted: rgb(0x555555),
        line: rgb(0xe0e0e0),
        primary: rgb(0x1f1f1f),
        on_primary: rgb(0xffffff),
    },
};

// From T3 Code, see THIRD_PARTY_NOTICES.md.

pub(crate) const GROVE: Both<Colors> = Both {
    dark: Colors {
        frame: rgb(0x21362b),
        card: rgb(0x1b2821),
        text: rgb(0xfffaff),
        muted: rgb(0xa7a9aa),
        frame_muted: rgb(0xbdbdbf),
        line: rgb(0x415f4f),
        primary: rgb(0x69d69a),
        on_primary: rgb(0x241523),
    },
    light: Colors {
        frame: rgb(0xe2ede7),
        card: rgb(0xf3f7f4),
        text: rgb(0x241523),
        muted: rgb(0x70686f),
        frame_muted: rgb(0x5c525b),
        line: rgb(0xcbd5d1),
        primary: rgb(0x1b7d50),
        on_primary: rgb(0xfffaff),
    },
};

pub(crate) const OCEAN: Both<Colors> = Both {
    dark: Colors {
        frame: rgb(0x1e2d3b),
        card: rgb(0x17212b),
        text: rgb(0xfffaff),
        muted: rgb(0xa4a4ac),
        frame_muted: rgb(0xb6b6bc),
        line: rgb(0x405567),
        primary: rgb(0x70b9ee),
        on_primary: rgb(0x241523),
    },
    light: Colors {
        frame: rgb(0xe4ecf2),
        card: rgb(0xf5f7f8),
        text: rgb(0x241523),
        muted: rgb(0x706871),
        frame_muted: rgb(0x5d535d),
        line: rgb(0xcdd4dc),
        primary: rgb(0x2672af),
        on_primary: rgb(0xfffaff),
    },
};

pub(crate) const EMBER: Both<Colors> = Both {
    dark: Colors {
        frame: rgb(0x39281f),
        card: rgb(0x291e1a),
        text: rgb(0xfffaff),
        muted: rgb(0xaba4a5),
        frame_muted: rgb(0xbbb4b6),
        line: rgb(0x664c3f),
        primary: rgb(0xf09a64),
        on_primary: rgb(0x241523),
    },
    light: Colors {
        frame: rgb(0xf3eae5),
        card: rgb(0xf9f7f5),
        text: rgb(0x241523),
        muted: rgb(0x726870),
        frame_muted: rgb(0x5e535d),
        line: rgb(0xddd2ce),
        primary: rgb(0xae552a),
        on_primary: rgb(0xfffaff),
    },
};

pub(crate) const IRIS: Both<Colors> = Both {
    dark: Colors {
        frame: rgb(0x272139),
        card: rgb(0x1d1929),
        text: rgb(0xfffaff),
        muted: rgb(0xa5a0aa),
        frame_muted: rgb(0xb0acb5),
        line: rgb(0x4d4366),
        primary: rgb(0x9d7df2),
        on_primary: rgb(0x241523),
    },
    light: Colors {
        frame: rgb(0xedeaf4),
        card: rgb(0xf8f7f9),
        text: rgb(0x241523),
        muted: rgb(0x726872),
        frame_muted: rgb(0x5e535e),
        line: rgb(0xd6d1de),
        primary: rgb(0x7253b9),
        on_primary: rgb(0xfffaff),
    },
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
        added_number: rgb(0x0dbe4e),
        removed_number: rgb(0xff2e3f),
        added: rgb(0x0dbe4e),
        removed: rgb(0xff2e3f),
        tint: (0.13, 0.16),
        word: (0.32, 0.38),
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
        added_number: rgb(0x0f7a4e),
        removed_number: rgb(0xd52c36),
        added: rgb(0x18a46c),
        removed: rgb(0xd52c36),
        tint: (0.10, 0.08),
        word: (0.24, 0.15),
    },
};

impl Code {
    pub(crate) fn syntax(&self, kit: &Kit, on: &Colors) -> SyntaxTheme {
        let ink = |of: Rgb| of.legible(&[on.card], on.text).color();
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
            .with(Syntax::Inserted, ink(self.added_number))
            .with(Syntax::Deleted, ink(self.removed_number))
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

    pub(crate) fn diff(&self, kit: &Kit, card: Rgb, line: Color, header: Color) -> DiffLook {
        let added = card.under(self.added, self.tint.0).color();
        let removed = card.under(self.removed, self.tint.1).color();
        let word = |ink: Rgb, share: f32| card.under(ink, share).color();
        DiffLook::from_kit(kit)
            .border(line)
            .header(header)
            .gap(header)
            .separator(header)
            .added(added, added, word(self.added, self.word.0))
            .added_bar(self.added.color())
            .added_number(self.added_number.color())
            .added_count(self.added_number.color())
            .removed(removed, removed, word(self.removed, self.word.1))
            .removed_bar(self.removed.color())
            .removed_number(self.removed_number.color())
            .removed_count(self.removed_number.color())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Named;

    #[test]
    fn a_colour_that_cannot_be_read_gets_the_nearest_one_that_can() {
        for theme in Named::ALL {
            for dark in [true, false] {
                let mut colors = *theme.colors(dark);
                assert_eq!(colors.legible(Role::Muted), None, "{theme:?}");
                // Second lines as faint as the lines between rows.
                colors.muted = colors.line;
                let better = colors.legible(Role::Muted).expect("it can be made readable");
                colors.muted = better;
                assert!(colors.contrast(Role::Muted).unwrap() >= LEGIBLE, "{theme:?} {dark}");
                assert_eq!(colors.legible(Role::Card), None);
            }
        }
    }

    #[test]
    fn all_text_can_be_read() {
        for theme in Named::ALL {
            for dark in [true, false] {
                for role in Role::ALL {
                    let contrast = theme.colors(dark).contrast(role);
                    assert!(contrast.is_none_or(|it| it >= LEGIBLE), "{theme:?} {role:?}");
                }
            }
        }
    }

    #[test]
    fn text_in_a_terminal_can_be_read() {
        for theme in Named::ALL {
            for dark in [true, false] {
                let (card, ink) =
                    (theme.colors(dark).card, if dark { TERMINAL.dark } else { TERMINAL.light });
                // Black on a dark screen is for what is behind text.
                for (number, color) in ink.into_iter().enumerate().skip(usize::from(dark)) {
                    assert!(color.contrast(card) >= LEGIBLE, "{theme:?} dark: {dark}, {number}");
                }
            }
        }
    }

    #[test]
    fn a_colour_is_read_only_the_way_it_is_written() {
        assert_eq!("#1F1f00".parse(), Ok(rgb(0x1f1f00)));
        assert_eq!(rgb(0x1f1f).to_string(), "#001f1f");
        for code in ["1f1f1f", "#1f1", "#+1f1f1", "#1f1f1f0", "#äää", ""] {
            assert!(code.parse::<Rgb>().is_err(), "{code}");
        }
    }

    #[test]
    fn an_accent_of_any_tone_can_be_read_and_keeps_its_tone() {
        for dark in [true, false] {
            let colors = *CRUCIBLE.of(dark);
            for hue in (0..360).step_by(5).map(|it| it as f32) {
                let accented = colors.with_accent(hue);
                let contrast = accented.primary.contrast(accented.on_primary);
                assert!(contrast >= LEGIBLE, "{hue}° dark {dark}: {contrast}");
                let [_, chroma, got] = accented.primary.lch();
                let off = (got - hue).abs().min(360.0 - (got - hue).abs());
                assert!(chroma < 0.02 || off < 10.0, "{hue}° became {got}°");
                assert_eq!(accented.card, colors.card);
            }
        }
        // The tone of Crucible's own comes out as it was designed.
        let blue = CRUCIBLE.light.primary.lch()[2];
        let again = CRUCIBLE.light.with_accent(blue).primary;
        assert!(
            again
                .color()
                .to_oklab()
                .iter()
                .zip(CRUCIBLE.light.primary.color().to_oklab())
                .all(|(a, b)| (a - b).abs() < 0.01)
        );
    }

    #[test]
    fn a_colour_changes_only_as_far_as_it_has_to() {
        let card = MONOCHROME.dark.card;
        for (signals, code, on) in
            [(&SIGNALS.dark, &CODE.dark, &MONOCHROME.dark), (&SIGNALS.light, &CODE.light, &MONOCHROME.light)]
        {
            let code = [
                code.keyword,
                code.string,
                code.function,
                code.kind,
                code.number,
                code.variable,
                code.comment,
                code.punctuation,
            ];
            for ink in code.into_iter().chain([signals.error, signals.attention]) {
                assert_eq!(ink.legible(&[on.card], on.text), ink);
            }
            for ink in [signals.frame_error, signals.frame_attention] {
                assert_eq!(ink.legible(&on.frames(), on.text), ink);
            }
        }
        let weak = rgb(0x444444).legible(&[card], WHITE);
        assert!(weak.contrast(card) >= LEGIBLE && weak.contrast(card) < 5.5);
        assert_eq!(card.legible(&[card], card), card);
    }
}
