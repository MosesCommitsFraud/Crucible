//! Every colour, size and icon of the interface, by role. Nothing else names a raw value.

pub mod fonts;
pub mod icons;
mod palette;

use rune::{Color, TextStyle};
use rune_kit::diff::DiffLook;
use rune_kit::markdown::MarkdownStyle;
use rune_kit::syntax::SyntaxTheme;
use rune_kit::{Kit, PaletteFocus, PaletteSeed};

use palette::{BLACK, Code, MONOCHROME, Palette, WHITE};

/// How much of the frame's own colour covers the glass behind it.
const FRAME_COVER: f32 = 0.88;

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
    /// A thread in the sidebar.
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
    pub const ICON: f32 = 16.0;
    pub const RAIL_ICON: f32 = 18.0;
}

/// Type by use.
pub mod font {
    use rune::TextStyle;

    pub const UI: TextStyle = TextStyle::new(13.0, 400.0).lh(20.0);
    pub const UI_MEDIUM: TextStyle = TextStyle::new(13.0, 500.0).lh(20.0);
    pub const SMALL: TextStyle = TextStyle::new(12.0, 400.0).lh(18.0);
    pub const CHAT: TextStyle = TextStyle::new(14.0, 400.0).lh(22.0);
    /// The question on an empty page.
    pub const TITLE: TextStyle = TextStyle::new(20.0, 600.0).lh(28.0);
    pub const CODE: TextStyle = TextStyle::new(12.5, 400.0).mono().lh(20.0);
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
}

impl Theme {
    /// `glass` says whether the system draws a backdrop behind the window.
    pub fn monochrome(dark: bool, glass: bool) -> Self {
        let (colors, code) = if dark {
            (&MONOCHROME.dark, &palette::CODE.dark)
        } else {
            (&MONOCHROME.light, &palette::CODE.light)
        };
        Self::build(colors, code, dark, glass)
    }

    fn build(p: &Palette, code: &Code, dark: bool, glass: bool) -> Self {
        let ink = if dark { WHITE } else { BLACK };
        let on_card = |share: f32| p.card.under(ink, share).color();
        let mut kit = Kit::from_palette_focus(
            PaletteSeed { bg: p.card.color(), fg: p.text.color(), accent: p.primary.color() },
            PaletteFocus::Ink,
        );
        let line = on_card(if dark { 0.10 } else { 0.12 });
        let surface = on_card(if dark { 0.04 } else { 0.03 });
        kit.c.text_muted = p.muted.color();
        kit.c.text_weak = p.muted.color();
        kit.c.icon_muted = p.muted.color();
        // A switch's knob has to stand out from its track, on as well as off.
        kit.c.knob = if dark { p.text.color() } else { p.card.color() };
        kit.c.knob_on = p.on_primary.color();
        kit.c.danger.fg = p.error.color();
        kit.c.danger.icon = p.error.color();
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

        let syntax = code.syntax(&kit);
        let diff = code.diff(&kit, p.card, line, surface);
        Self {
            dark,
            frame: if glass { p.frame.color().alpha(FRAME_COVER) } else { p.frame.color() },
            frame_text: p.frame_text.color(),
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
            error: p.error.color(),
            attention: p.attention.color(),
            frame_error: p.frame_error.color(),
            frame_attention: p.frame_attention.color(),
            added: code.added_number.color(),
            removed: code.removed_number.color(),
            syntax,
            diff,
            kit,
        }
    }

    /// How an agent's answer looks.
    pub fn markdown(&self) -> MarkdownStyle {
        MarkdownStyle::from_kit(&self.kit)
            .text(self.text)
            .muted(self.muted)
            .body_font(font::CHAT)
            .code_block_font(font::CODE)
            .code_block(self.code, self.line)
            .inline_code_bg(self.raised)
            .rule(self.line)
            .quote_rule(self.line)
            .code_block_text(self.text)
            .syntax_theme(self.syntax)
            .diff(self.added, self.removed)
    }
}
