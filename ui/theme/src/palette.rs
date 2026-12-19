//! The raw values from `docs/entscheidungen/0001-design.md`.

use rune::Color;
use rune_kit::Kit;
use rune_kit::diff::DiffLook;
use rune_kit::syntax::{Syntax, SyntaxTheme};

use crate::font;

pub(crate) struct Both<T> {
    pub dark: T,
    pub light: T,
}

pub(crate) struct Palette {
    pub frame: Rgb,
    pub frame_text: Rgb,
    pub frame_muted: Rgb,
    pub card: Rgb,
    pub text: Rgb,
    pub muted: Rgb,
    pub primary: Rgb,
    pub on_primary: Rgb,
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

/// An opaque colour as it is written down. [`Color`] holds linear light instead.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Rgb(u32);

pub(crate) const WHITE: Rgb = rgb(0xffffff);
pub(crate) const BLACK: Rgb = rgb(0x000000);

const fn rgb(hex: u32) -> Rgb {
    Rgb(hex)
}

impl Rgb {
    pub(crate) fn color(self) -> Color {
        Color::srgb(self.0)
    }

    /// `ink` painted over this colour at `share`, mixed the way design tools and browsers do.
    pub(crate) fn under(self, ink: Rgb, share: f32) -> Rgb {
        let mix = |shift: u32| {
            let channel = |rgb: Rgb| ((rgb.0 >> shift) & 0xff) as f32;
            ((channel(self) + (channel(ink) - channel(self)) * share).round() as u32) << shift
        };
        Rgb(mix(16) | mix(8) | mix(0))
    }
}

pub(crate) const MONOCHROME: Both<Palette> = Both {
    dark: Palette {
        frame: rgb(0x222222),
        frame_text: rgb(0xebebeb),
        frame_muted: rgb(0xb0b0b0),
        card: rgb(0x161616),
        text: rgb(0xebebeb),
        muted: rgb(0x9c9c9c),
        primary: rgb(0xebebeb),
        on_primary: rgb(0x161616),
        error: rgb(0xff8a8a),
        attention: rgb(0xe0b060),
        frame_error: rgb(0xffb3b3),
        frame_attention: rgb(0xf0c67e),
    },
    light: Palette {
        frame: rgb(0xececec),
        frame_text: rgb(0x1f1f1f),
        frame_muted: rgb(0x555555),
        card: rgb(0xffffff),
        text: rgb(0x1f1f1f),
        muted: rgb(0x6b6b6b),
        primary: rgb(0x1f1f1f),
        on_primary: rgb(0xffffff),
        error: rgb(0xb3261a),
        attention: rgb(0x865800),
        frame_error: rgb(0x9e1f15),
        frame_attention: rgb(0x744c00),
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
        tint: (0.10, 0.10),
        word: (0.25, 0.28),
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
    pub(crate) fn syntax(&self, kit: &Kit) -> SyntaxTheme {
        SyntaxTheme::from_kit(kit)
            .with(Syntax::Keyword, self.keyword.color())
            .with(Syntax::String, self.string.color())
            .with(Syntax::Function, self.function.color())
            .with(Syntax::Type, self.kind.color())
            .with(Syntax::Number, self.number.color())
            .with(Syntax::Property, self.variable.color())
            .with(Syntax::Variable, self.variable.color())
            .with(Syntax::Parameter, self.variable.color())
            .with(Syntax::Comment, self.comment.color())
            .with(Syntax::Punctuation, self.punctuation.color())
            .with(Syntax::Inserted, self.added_number.color())
            .with(Syntax::Deleted, self.removed_number.color())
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
            .code_font(font::CODE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contrast(a: Rgb, b: Rgb) -> f32 {
        let (a, b) = (a.color().luminance(), b.color().luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn all_text_can_be_read() {
        for (palette, code) in [(&MONOCHROME.dark, &CODE.dark), (&MONOCHROME.light, &CODE.light)] {
            for ink in [palette.text, palette.muted, palette.error, palette.attention] {
                assert!(contrast(ink, palette.card) >= 4.5);
            }
            assert!(contrast(palette.on_primary, palette.primary) >= 4.5);
            for ink in [
                code.keyword,
                code.string,
                code.function,
                code.kind,
                code.number,
                code.variable,
                code.comment,
                code.punctuation,
            ] {
                assert!(contrast(ink, palette.card) >= 4.5, "{ink:?}");
            }
            // The worst a wallpaper can do behind the glass.
            for behind in [WHITE, BLACK] {
                let frame = behind.under(palette.frame, crate::FRAME_COVER);
                for ink in
                    [palette.frame_text, palette.frame_muted, palette.frame_error, palette.frame_attention]
                {
                    assert!(contrast(ink, frame) >= 4.5, "{ink:?}");
                }
            }
        }
    }
}
