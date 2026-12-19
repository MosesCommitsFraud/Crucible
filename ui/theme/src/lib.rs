//! Every colour, size and icon of the interface, by role. Nothing else names a raw value.

pub mod fonts;
pub mod icons;
mod palette;

use rune::{Color, TextStyle, oklch};
use rune_kit::diff::DiffLook;
use rune_kit::markdown::MarkdownStyle;
use rune_kit::syntax::SyntaxTheme;
use rune_kit::{Kit, PaletteFocus, PaletteSeed};

use serde::{Deserialize, Serialize};

use palette::{BLACK, CODE, EMBER, GROVE, IRIS, MONOCHROME, OCEAN, SIGNALS, TERMINAL, WHITE};
pub use palette::{Both, Colors, LEGIBLE, Rgb, Role};

/// How much of the frame's own colour covers the glass behind it.
const FRAME_COVER: f32 = 0.88;

/// The hues that projects without an icon get.
const TILES: [f32; 8] = [25.0, 50.0, 150.0, 185.0, 235.0, 265.0, 300.0, 350.0];

/// Distances in points.
pub mod size {
    pub const CARD_INSET: f32 = 8.0;
    pub const CARD_RADIUS: f32 = 10.0;
    pub const CONTROL_RADIUS: f32 = 8.0;
    pub const MESSAGE_RADIUS: f32 = 10.0;
    pub const SIDEBAR: f32 = 260.0;
    pub const RAIL: f32 = 52.0;
    pub const RAIL_BUTTON: f32 = 36.0;
    pub const HEADER: f32 = 44.0;
    pub const ROW: f32 = 30.0;
    /// A row of the sidebar with two lines of text.
    pub const THREAD: f32 = 50.0;
    /// A step of the conversation that opens and closes.
    pub const STEP: f32 = 28.0;
    /// The header of a block, such as a change to a file.
    pub const BLOCK_HEADER: f32 = 32.0;
    pub const CHAT: f32 = 736.0;
    /// For those who like long lines.
    pub const CHAT_WIDE: f32 = 1000.0;
    /// The changes beside the chat, at first.
    pub const WORKSPACE: f32 = 600.0;
    /// Neither the chat nor what is beside it gets narrower. Without room for both, the chat is covered.
    pub const PANE_MIN: f32 = 400.0;
    /// What there is to know about a thread, beside its chat.
    pub const INFO: f32 = 280.0;
    /// On a narrower card it is a menu.
    pub const INFO_FROM: f32 = 1040.0;
    /// On a narrower chat the project and the word of the permission mode give way,
    pub const CHAT_TIGHT: f32 = 520.0;
    /// and here the effort too.
    pub const CHAT_TIGHTER: f32 = 440.0;
    pub const ICON: f32 = 16.0;
    /// How round the corners of a project's icon are, by its side.
    pub const EMBLEM_ROUND: f32 = 0.26;
    pub const RAIL_ICON: f32 = 18.0;
}

/// Type by use.
pub mod font {
    use rune::{Family, TextStyle};

    pub const UI: TextStyle = TextStyle::new(13.0, 400.0).lh(20.0);
    pub const UI_MEDIUM: TextStyle = TextStyle::new(13.0, 500.0).lh(20.0);
    pub const SMALL: TextStyle = TextStyle::new(12.0, 400.0).lh(18.0);
    pub const CHAT: TextStyle = TextStyle::new(14.0, 400.0).lh(22.0);
    /// The question on an empty page.
    pub const TITLE: TextStyle = TextStyle::new(20.0, 600.0).lh(28.0);
    pub const CODE: TextStyle = TextStyle::new(12.5, 400.0).mono().lh(20.0);
    /// The letter of a project without an icon, in a tile of this side.
    pub fn tile(side: f32) -> TextStyle {
        TextStyle::new((side * 0.58).round(), 600.0).lh((side * 0.9).round())
    }

    /// The same with ligatures. Rune always turns them off for its monospaced family, but not for a font that is
    /// asked for by name.
    pub const CODE_LIGATURES: TextStyle = CODE.family(Family::Named(crate::fonts::FAMILIES.1));
}

/// The themes that come with Crucible.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Named {
    #[default]
    Monochrome,
    Grove,
    Ocean,
    Ember,
    Iris,
}

impl Named {
    pub const ALL: [Self; 5] = [Self::Monochrome, Self::Grove, Self::Ocean, Self::Ember, Self::Iris];

    pub fn colors(self, dark: bool) -> &'static Colors {
        let both: &'static Both<Colors> = match self {
            Self::Monochrome => &MONOCHROME,
            Self::Grove => &GROVE,
            Self::Ocean => &OCEAN,
            Self::Ember => &EMBER,
            Self::Iris => &IRIS,
        };
        both.of(dark)
    }
}

/// One theme in its light or dark version.
#[derive(Clone)]
pub struct Theme {
    /// What rune-kit's components read, on the card.
    pub kit: Kit,
    pub dark: bool,
    /// The window's frame and sidebar, letting some of the glass through where there is any.
    pub frame: Color,
    pub frame_text: Color,
    pub frame_muted: Color,
    /// A selected row on the frame.
    pub frame_selected: Color,
    pub frame_hover: Color,
    /// The opaque surface that holds everything to read.
    pub card: Color,
    pub text: Color,
    pub muted: Color,
    pub line: Color,
    /// Behind code and the headers of blocks.
    pub code: Color,
    /// Behind the user's messages and code within text.
    pub raised: Color,
    pub primary: Color,
    pub on_primary: Color,
    pub error: Color,
    /// Something waits for the user.
    pub attention: Color,
    pub frame_error: Color,
    pub frame_attention: Color,
    pub added: Color,
    pub removed: Color,
    pub syntax: SyntaxTheme,
    pub diff: DiffLook,
    pub terminal: Terminal,
    /// For code that is read: blocks in answers, changes and files. Commands and terminals use [`font::CODE`],
    /// where every character has to be seen as it is.
    pub code_font: TextStyle,
}

/// What a terminal is drawn with, apart from the colours of text and card.
#[derive(Clone)]
pub struct Terminal {
    pub palette: [Color; 16],
    /// Text and card, for programs that ask.
    pub text: [u8; 3],
    pub back: [u8; 3],
}

impl Theme {
    /// `glass` says whether the system draws a backdrop behind the window.
    pub fn new(p: &Colors, dark: bool, glass: bool, ligatures: bool) -> Self {
        let code_font = if ligatures { font::CODE_LIGATURES } else { font::CODE };
        let (code, signals) = if dark { (&CODE.dark, &SIGNALS.dark) } else { (&CODE.light, &SIGNALS.light) };
        let (error, attention) =
            (signals.error.legible(&[p.card], p.text), signals.attention.legible(&[p.card], p.text));
        let on_frame = |ink: Rgb| ink.legible(&p.frames(), p.text).color();
        let ink = if dark { WHITE } else { BLACK };
        let on_card = |share: f32| p.card.under(ink, share).color();
        // The kit tints its surfaces like the text or the card, whichever has more colour. It has to be the card.
        let mut kit = Kit::from_palette_focus(
            PaletteSeed { bg: p.card.color(), fg: p.text.grey().color(), accent: p.primary.color() },
            PaletteFocus::Ink,
        );
        kit.c.text_base = p.text.color();
        let line = p.line.color();
        let surface = on_card(if dark { 0.04 } else { 0.03 });
        kit.c.text_muted = p.muted.color();
        kit.c.text_weak = p.muted.color();
        kit.c.icon_muted = p.muted.color();
        // A switch's knob has to stand out from its track, on as well as off.
        kit.c.knob = if dark { p.text.color() } else { p.card.color() };
        kit.c.knob_on = p.on_primary.color();
        kit.c.danger.fg = error.color();
        kit.c.danger.icon = error.color();
        kit.ty.ui = font::UI;
        kit.ty.ui_medium = font::UI_MEDIUM;
        kit.ty.small = font::SMALL;
        kit.ty.small_medium = TextStyle { weight: 500.0, ..font::SMALL };
        kit.ty.body = font::CHAT;
        kit.ty.body_medium = TextStyle { weight: 500.0, ..font::CHAT };
        kit.ty.mono = font::CODE;
        kit.radius.md = size::CONTROL_RADIUS;
        kit.radius.lg = size::CONTROL_RADIUS;
        kit.radius.xl = size::CARD_RADIUS;

        let syntax = code.syntax(&kit, p);
        let diff = code.diff(&kit, p.card, line, surface).code_font(code_font);
        Self {
            terminal: Terminal {
                palette: if dark { TERMINAL.dark } else { TERMINAL.light }.map(Rgb::color),
                text: p.text.bytes(),
                back: p.card.bytes(),
            },
            dark,
            frame: if glass { p.frame.color().alpha(FRAME_COVER) } else { p.frame.color() },
            frame_text: p.text.color(),
            frame_muted: p.frame_muted.color(),
            frame_selected: Color::WHITE.alpha(if dark { 0.11 } else { 0.69 }),
            frame_hover: if dark { Color::WHITE.alpha(0.06) } else { Color::WHITE.alpha(0.40) },
            card: p.card.color(),
            text: p.text.color(),
            muted: p.muted.color(),
            line,
            code: surface,
            raised: on_card(if dark { 0.08 } else { 0.06 }),
            primary: p.primary.color(),
            on_primary: p.on_primary.color(),
            error: error.color(),
            attention: attention.color(),
            frame_error: on_frame(signals.frame_error),
            frame_attention: on_frame(signals.frame_attention),
            added: code.added_number.color(),
            removed: code.removed_number.color(),
            syntax,
            diff,
            code_font,
            kit,
        }
    }

    /// A colour that stays with a name: the top and bottom of a tile, and the letter on it.
    pub fn tile(&self, name: &str) -> (Color, Color, Color) {
        let hash = name.bytes().fold(5381_u32, |hash, it| hash.wrapping_mul(33) ^ u32::from(it));
        let hue = TILES[hash as usize % TILES.len()];
        let (top, bottom) = if self.dark { (0.62, 0.50) } else { (0.66, 0.55) };
        (oklch(top, 0.15, hue), oklch(bottom, 0.16, hue + 12.0), Color::WHITE)
    }

    /// How an agent's answer looks.
    pub fn markdown(&self) -> MarkdownStyle {
        MarkdownStyle::from_kit(&self.kit)
            .text(self.text)
            .muted(self.muted)
            .body_font(font::CHAT)
            .code_block_font(self.code_font)
            .code_block(self.code, self.line)
            .inline_code_bg(self.raised)
            .rule(self.line)
            .quote_rule(self.line)
            .code_block_text(self.text)
            .syntax_theme(self.syntax)
            .diff(self.added, self.removed)
    }
}
