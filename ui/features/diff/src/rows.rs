//! The rows of changes: lines with their numbers, and what stands for the lines left out. Rune's diff view scrolls
//! them and knows which is where; they look as in T3 Code and DevBench, see THIRD_PARTY_NOTICES.md.

pub(crate) mod code;
pub(crate) mod gaps;
pub(crate) mod lines;

use std::hash::{DefaultHasher, Hash, Hasher};

use crucible_kit::Look;
use crucible_theme::Shades;
use rune::{Color, TextStyle};
use rune_kit::FindHighlightColors;
use rune_kit::syntax::SyntaxTheme;

use crate::Review;

/// Between the number and the code, in the colour of the ground.
pub(crate) const EDGE: f32 = 2.0;

/// What the rows are drawn with.
#[derive(Clone)]
pub(crate) struct Paper {
    pub shades: Shades,
    pub syntax: SyntaxTheme,
    pub found: FindHighlightColors,
    pub selection: Color,
    /// The ring around the line that the keyboard is at.
    pub focus: Color,
    pub font: TextStyle,
    /// How wide a character is, and how high a line.
    pub ch: f32,
    pub high: f32,
    /// How wide the rows are to be seen at once.
    pub wide: f32,
    pub wrap: bool,
    pub split: bool,
    /// Stands for all of the above, so that a row is only built again if one of them is another.
    pub seed: u64,
}

impl Paper {
    pub fn new(look: &Look, review: &Review) -> Self {
        let theme = &look.theme;
        let font = theme.fonts.code;
        let (wrap, split) = (review.wraps(), review.is_split());
        // While lines go on in the next one, the rows are as wide as they are without asking for it.
        let wide = if wrap { 0.0 } else { review.wide };
        let ch = rune::text::measure("0", &[], font, None).0;
        let mut seed = DefaultHasher::new();
        (theme.shades, theme.syntax, look.focus, wide.to_bits(), wrap, split).hash(&mut seed);
        format!("{font:?}").hash(&mut seed);
        Self {
            shades: theme.shades,
            syntax: theme.syntax,
            found: theme.found,
            selection: theme.kit.selection(),
            focus: look.focus,
            font,
            ch,
            high: font.line_height,
            wide,
            wrap,
            split,
            seed: seed.finish(),
        }
    }

    /// The column with the numbers of a file.
    pub fn side(&self, digits: usize) -> f32 {
        (self.ch * (digits + 3) as f32).round() + EDGE
    }
}
