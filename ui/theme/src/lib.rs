//! Every colour, size and icon of the interface, by role. Nothing else names a raw value.

pub mod fonts;
pub mod icons;
mod palette;

use rune::{Color, Shadow, TextStyle, oklch};
use rune_kit::diff::DiffLook;
use rune_kit::markdown::MarkdownStyle;
use rune_kit::syntax::SyntaxTheme;
use rune_kit::{Kit, PaletteFocus, PaletteSeed, SegmentedLook};

use serde::{Deserialize, Serialize};

use palette::{BLACK, CODE, CRUCIBLE, EMBER, GROVE, IRIS, MONOCHROME, OCEAN, SIGNALS, TERMINAL, WHITE};
pub use palette::{Both, CLEAR, Colors, LEGIBLE, Rgb, Role};

/// How much of the frame's own colour covers the glass behind it.
const FRAME_COVER: f32 = 0.80;

/// How much of the ink lies over the card where a field is, dark and light.
const FIELD: (f32, f32) = (0.115, 0.035);
/// How much of the ink lies on the card where something is raised, and in a group of rows: dark, light.
const RAISED: (f32, f32) = (0.09, 0.06);
const PANEL: (f32, f32) = (0.045, 0.025);

/// How much darker the rail with the projects is than the list beside it, dark and light.
const RAIL: (f32, f32) = (0.24, 0.05);

/// The hues that projects without an icon get.
const HUES: [f32; 8] = [25.0, 50.0, 150.0, 185.0, 235.0, 265.0, 300.0, 350.0];

/// Distances in points.
pub mod size {
    /// Between the edges of the sidebar and its rows.
    pub const INSET: f32 = 8.0;
    /// Windows, dialogs and groups.
    pub const CARD_RADIUS: f32 = 12.0;
    pub const CONTROL_RADIUS: f32 = 8.0;
    pub const MESSAGE_RADIUS: f32 = 16.0;
    /// The list of threads beside the rail.
    pub const SIDEBAR: f32 = 256.0;
    /// The projects, one below the other. It is always there and never wider.
    /// How far a dialog stays from the edge of the window. The window's own buttons lie above everything, and a
    /// dialog that reached under them would have its own button to close it below the one that minimizes.
    pub const DIALOG_MARGIN: f32 = HEADER;
    pub const RAIL: f32 = 60.0;
    pub const RAIL_BUTTON: f32 = 40.0;
    pub const RAIL_RADIUS: f32 = 12.0;
    /// The row at the top of every column, next to the window's own buttons.
    pub const HEADER: f32 = 48.0;
    pub const ROW: f32 = 30.0;
    /// The line below the card with the keys for what is in front of the user.
    pub const HINTS: f32 = 30.0;
    /// A button in the line below the composer.
    pub const AROUND: f32 = 26.0;
    /// A row of the sidebar with two lines of text.
    pub const THREAD: f32 = 50.0;
    /// A step of the conversation that opens and closes.
    pub const STEP: f32 = 28.0;
    /// The header of a block, such as a change to a file.
    pub const BLOCK_HEADER: f32 = 36.0;
    pub const CHAT: f32 = 736.0;
    /// For those who like long lines.
    pub const CHAT_WIDE: f32 = 1000.0;
    /// The changes beside the chat, at first.
    pub const WORKSPACE: f32 = 600.0;
    /// Neither the chat nor what is beside it gets narrower. Without room for both, the chat is covered.
    pub const PANE_MIN: f32 = 400.0;
    /// What there is to know about a thread, beside its chat.
    pub const INFO: f32 = 280.0;
    /// Between that box and the edge of the window.
    pub const INFO_GAP: f32 = 12.0;
    pub const BOX_RADIUS: f32 = 16.0;
    /// A line in it.
    pub const DETAIL: f32 = 32.0;
    /// On a narrower card it is a menu.
    pub const INFO_FROM: f32 = 960.0;
    /// On a narrower chat the word of the permission mode gives way,
    pub const CHAT_TIGHT: f32 = 520.0;
    /// and here that of the effort too.
    pub const CHAT_TIGHTER: f32 = 440.0;
    pub const ICON: f32 = 16.0;
    /// The least that anything to press measures, after WCAG 2.2 (2.5.8). A line of code is lower, and what stands
    /// in one is as high as the line.
    pub const TARGET: f32 = 24.0;
    /// How round the corners of a project's icon are, by its side.
    pub const EMBLEM_ROUND: f32 = 0.26;
    pub const RAIL_ICON: f32 = 18.0;
}

/// Type by use.
pub mod font {
    use rune::{Family, TextStyle};

    pub const UI: TextStyle = TextStyle::new(13.0, 400.0).lh(20.0);
    pub const UI_MEDIUM: TextStyle = TextStyle::new(13.0, 500.0).lh(20.0);
    /// The name of a group in a list.
    pub const HEADING: TextStyle = TextStyle::new(13.0, 600.0).lh(20.0);
    pub const SMALL: TextStyle = TextStyle::new(12.0, 400.0).lh(18.0);
    pub const SMALL_MEDIUM: TextStyle = TextStyle::new(12.0, 500.0).lh(18.0);
    pub const CHAT: TextStyle = TextStyle::new(14.0, 400.0).lh(23.0);
    /// What a group of settings is about.
    pub const SECTION: TextStyle = TextStyle::new(16.0, 600.0).lh(24.0);
    pub const TITLE: TextStyle = TextStyle::new(20.0, 600.0).lh(28.0);
    /// What a list is about, at its top.
    pub const TITLE_SMALL: TextStyle = TextStyle::new(14.0, 600.0).lh(20.0);
    /// The question on the page of a project.
    pub const QUESTION: TextStyle = TextStyle::new(28.0, 600.0).lh(36.0);
    pub const CODE: TextStyle = TextStyle::new(12.5, 400.0).mono().lh(20.0);

    /// The same with ligatures, in `family`. Rune always turns them off for its monospaced family, but not for a
    /// font that is asked for by name.
    pub const fn code_ligatures(family: &'static str) -> TextStyle {
        CODE.family(Family::Named(family))
    }
}

/// The themes that come with Crucible.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Named {
    #[default]
    Crucible,
    Monochrome,
    Grove,
    Ocean,
    Ember,
    Iris,
}

impl Named {
    pub const ALL: [Self; 6] =
        [Self::Crucible, Self::Monochrome, Self::Grove, Self::Ocean, Self::Ember, Self::Iris];

    pub fn colors(self, dark: bool) -> &'static Colors {
        let both: &'static Both<Colors> = match self {
            Self::Crucible => &CRUCIBLE,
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
    /// Lies over the frame where the projects are, so that the list beside them stands out.
    pub rail: Color,
    /// The same as one colour, for what has to cover something there.
    pub rail_edge: Color,
    pub relief: Relief,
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
    /// The line of a menu or of a list on the field that the keyboard or the pointer is on.
    pub pointed: Color,
    /// Second writing on the pointed ground: the detail of a line the keyboard or the pointer is on, and what
    /// stands on a key.
    pub on_pointed: Color,
    /// Groups of rows, and what opens inside the conversation.
    pub panel: Color,
    /// Where something is written.
    pub field: Color,
    pub primary: Color,
    pub on_primary: Color,
    /// The colour of the theme as ink: work under way, news and links.
    pub accent: Color,
    pub frame_accent: Color,
    pub error: Color,
    /// Something waits for the user.
    pub attention: Color,
    pub frame_error: Color,
    pub frame_attention: Color,
    pub added: Color,
    pub removed: Color,
    pub hues: Hues,
    pub syntax: SyntaxTheme,
    pub diff: DiffLook,
    pub terminal: Terminal,
    /// For code that is read: blocks in answers, changes and files. Commands and terminals use [`font::CODE`],
    /// where every character has to be seen as it is.
    pub code_font: TextStyle,
}

/// Tells kinds of things apart where there are many beside each other. The same colours as in code.
#[derive(Clone, Copy, Debug)]
pub struct Hues {
    pub red: Color,
    pub orange: Color,
    pub green: Color,
    pub blue: Color,
    pub violet: Color,
    pub pink: Color,
}

/// What makes a surface stand out from the one below it: lighter at the top than at the bottom, a rim that
/// catches the light, and a short shadow.
#[derive(Clone, Copy)]
pub struct Relief {
    pub top: Color,
    pub bottom: Color,
    pub rim_top: Color,
    pub rim_bottom: Color,
    pub shade: Color,
    /// The rim of what has a strong colour of its own: light from above, dark below.
    pub glint: Color,
    pub edge: Color,
    /// The shadow of a whole group, which lies lower than a button.
    pub soft: Color,
    /// The long shadow of what opens above everything else, and the light on its upper edge.
    pub deep: Color,
    pub lit: Color,
    /// How much lighter the top of a surface with a strong colour is, as a share of white.
    pub sheen: f32,
}

impl Relief {
    fn new(dark: bool) -> Self {
        if dark {
            Self {
                top: Color::WHITE.alpha(0.10),
                bottom: Color::WHITE.alpha(0.09),
                rim_top: Color::WHITE.alpha(0.08),
                rim_bottom: Color::WHITE.alpha(0.06),
                shade: Color::BLACK.alpha(0.35),
                glint: Color::WHITE.alpha(0.34),
                edge: Color::BLACK.alpha(0.24),
                soft: Color::BLACK.alpha(0.18),
                deep: Color::BLACK.alpha(0.50),
                lit: Color::WHITE.alpha(0.11),
                sheen: 0.10,
            }
        } else {
            Self {
                top: Color::WHITE,
                bottom: Color::WHITE.alpha(0.78),
                rim_top: Color::BLACK.alpha(0.09),
                rim_bottom: Color::BLACK.alpha(0.17),
                shade: Color::BLACK.alpha(0.10),
                glint: Color::WHITE.alpha(0.40),
                edge: Color::BLACK.alpha(0.20),
                soft: Color::BLACK.alpha(0.05),
                deep: Color::BLACK.alpha(0.16),
                lit: Color::WHITE.alpha(0.80),
                sheen: 0.10,
            }
        }
    }

    /// The shadows of what opens `height` points above the rest: light on its upper edge, a line around
    /// it, a short shadow that says where it lies and a long one that says how high.
    fn above(&self, height: f32, line: Color) -> Vec<Shadow> {
        let plain = Shadow::default();
        vec![
            // Not sharp, since the kit draws every sharp layer in the colour of its lines.
            Shadow { y: 1.0, blur: 0.5, color: self.lit, inset: true, ..plain },
            Shadow { spread: 0.5, color: line, ..plain },
            Shadow { y: 1.0, blur: 3.0, color: self.shade, ..plain },
            Shadow { y: height, blur: height * 2.5, color: self.deep, ..plain },
        ]
    }
}

/// What a terminal is drawn with, apart from the colours of text and card.
#[derive(Clone)]
pub struct Terminal {
    pub palette: [Color; 16],
    /// Text and card, for programs that ask.
    pub text: [u8; 3],
    pub back: [u8; 3],
}

/// What the kit's faintest writing stands on: the card, what opens, and code.
fn faint_grounds(kit: &Kit, code: Color) -> [Color; 4] {
    [kit.c.bg_base, kit.c.surface_raised, kit.c.layer_01, code]
}

impl Theme {
    /// `glass` says whether the system draws a backdrop behind the window.
    pub fn new(p: &Colors, dark: bool, glass: bool, ligatures: Option<&'static str>) -> Self {
        Self::held(p, dark, glass, ligatures, LEGIBLE)
    }

    /// The theme for a system that asks for more contrast. It keeps its colours and makes second lines, the
    /// faintest writing and the edges stronger.
    pub fn clearer(p: &Colors, dark: bool, glass: bool, ligatures: Option<&'static str>) -> Self {
        Self::held(&p.clearer(), dark, glass, ligatures, CLEAR)
    }

    /// The theme for a system that brings its own colours: a contrast theme of Windows. Nothing of the chosen
    /// theme remains. What is raised, chosen or pointed at is the window with some of the text in it, edges are
    /// drawn in the colour the system gives to the edge of a button, and there is neither glass nor shadow.
    pub fn forced(asks: &rune::SystemContrast, ligatures: Option<&'static str>) -> Self {
        let dark = asks.window.luminance() < asks.text.luminance();
        let mut theme = Self::held(&Colors::forced(asks), dark, false, ligatures, CLEAR);
        let (clear, edge) = (Color::TRANSPARENT, asks.button_text);
        let kit = &mut theme.kit;
        kit.forced = Some(asks.highlight);
        // Every edge of the kit is the edge of a button, and a switch gets one, so that it shows while it is off.
        let c = &mut kit.c;
        (c.border_muted, c.border_weak, c.border_base, c.border_strong, c.border_hover) =
            (edge, edge, edge, edge, edge);
        c.knob = asks.text;
        c.layer_04 = asks.window;
        kit.metrics.switch_look = Some(rune_kit::SwitchLook {
            sheen: false,
            knob_depth: false,
            track_border: 1.0,
            track_border_off: edge,
            track_border_on: edge,
        });
        theme.frame_selected = asks.text.alpha(0.24);
        theme.frame_hover = asks.text.alpha(0.12);
        theme.rail = clear;
        theme.rail_edge = asks.window;
        theme.relief = Relief {
            top: asks.text.alpha(0.16),
            bottom: asks.text.alpha(0.16),
            rim_top: edge,
            rim_bottom: edge,
            shade: clear,
            glint: clear,
            edge,
            soft: clear,
            deep: clear,
            lit: clear,
            // The system's colours stay as they are.
            sheen: 0.0,
        };
        // What opens keeps its edge and loses its shadow.
        let line = theme.line;
        theme.kit.elevation.floating = theme.relief.above(8.0, line);
        theme.kit.elevation.md = theme.relief.above(8.0, line);
        theme.kit.elevation.overlay = theme.relief.above(22.0, line);
        theme
    }

    /// `floor` is the contrast the faintest writing is held to.
    fn held(p: &Colors, dark: bool, glass: bool, ligatures: Option<&'static str>, floor: f32) -> Self {
        let code_font = ligatures.map_or(font::CODE, font::code_ligatures);
        let (code, signals) = if dark { (&CODE.dark, &SIGNALS.dark) } else { (&CODE.light, &SIGNALS.light) };
        let ink = if dark { WHITE } else { BLACK };
        // A colour that says something does not only stand on the card: a state stands in a group, a count in the
        // chosen tab, an error in a field.
        let beside = |share: (f32, f32)| [p.card, p.card.under(ink, if dark { share.0 } else { share.1 })];
        let (in_group, in_tab, in_field) = (beside(PANEL), beside(RAISED), beside(FIELD));
        let (error, attention) =
            (signals.error.legible(&in_field, p.text), signals.attention.legible(&in_field, p.text));
        let accent = p.primary.legible(&in_group, p.text);
        let on_frame = |ink: Rgb| ink.legible(&p.frames(), p.text).color();
        let on_card = |share: f32| p.card.under(ink, share).color();
        // The kit tints its surfaces like the text or the card, whichever has more colour. It has to be the card.
        let mut kit = Kit::from_palette_focus(
            PaletteSeed { bg: p.card.color(), fg: p.text.grey().color(), accent: p.primary.color() },
            PaletteFocus::Ink,
        );
        // The kit makes its own edges stronger and holds the colours of code to more, too.
        if floor > LEGIBLE {
            kit = kit.increased_contrast();
        }
        kit.c.text_base = p.text.color();
        let line = p.line.color();
        let surface = on_card(if dark { 0.04 } else { 0.03 });
        kit.c.text_muted = p.muted.color();
        kit.c.text_weak = p.muted.color();
        kit.c.icon_muted = p.muted.color();
        // What opens lies on the field as often as on the card, so it must not be darker than that.
        if dark {
            (kit.c.surface_raised, kit.c.layer_01) = (on_card(0.10), on_card(0.10));
        }
        // The kit writes what a menu's entry does, a shortcut and the numbers of lines in its faintest colour and
        // holds that to less than text needs. They are read like any other text.
        kit.c.text_faint = rune_kit::legible_on_all(kit.c.text_faint, &faint_grounds(&kit, surface), floor);
        // A switch is flat like a button: a plain track and a round knob with room around it, without sheen,
        // depth or shadow.
        kit.metrics.switch_look = Some(rune_kit::SwitchLook {
            sheen: false,
            knob_depth: false,
            track_border: 0.0,
            track_border_off: Color::TRANSPARENT,
            track_border_on: Color::TRANSPARENT,
        });
        let round = |width: f32, height: f32, inset: f32| rune_kit::SwitchMetrics {
            track_width: width,
            track_height: height,
            knob_width: height - 2.0 * inset,
            knob_height: height - 2.0 * inset,
            inset,
        };
        kit.metrics.switch = Some(rune_kit::BySize {
            mini: round(30.0, 18.0, 2.0),
            small: round(34.0, 20.0, 2.0),
            regular: round(40.0, 24.0, 3.0),
            large: round(46.0, 28.0, 3.0),
            extra_large: round(58.0, 36.0, 4.0),
        });
        kit.elevation.switch_on = Vec::new();
        kit.elevation.switch_off = Vec::new();
        kit.elevation.elements = Vec::new();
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
        // The kit makes the close button of a dialog 20 points wide. Like every other button it needs 24 to be hit.
        kit.metrics.dialog = Some(rune_kit::DialogMetrics {
            close_button_size: Some(rune_kit::ControlSize::Regular),
            ..rune_kit::DialogMetrics::kit(&kit)
        });
        // A menu lies above the window, and a dialog above everything.
        let relief = Relief::new(dark);
        kit.elevation.floating = relief.above(8.0, line);
        kit.elevation.md = relief.above(8.0, line);
        kit.elevation.overlay = relief.above(22.0, line);

        let pointed = on_card(if dark { 0.17 } else { 0.07 });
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
            rail: Color::BLACK.alpha(if dark { RAIL.0 } else { RAIL.1 }),
            rail_edge: p.frame.under(BLACK, if dark { RAIL.0 } else { RAIL.1 }).color(),
            relief,
            frame_text: p.text.color(),
            frame_muted: p.frame_muted.color(),
            frame_selected: Color::WHITE.alpha(if dark { 0.11 } else { 0.69 }),
            frame_hover: if dark { Color::WHITE.alpha(0.06) } else { Color::WHITE.alpha(0.40) },
            card: p.card.color(),
            text: p.text.color(),
            muted: p.muted.color(),
            line,
            code: surface,
            raised: on_card(if dark { RAISED.0 } else { RAISED.1 }),
            pointed,
            on_pointed: rune_kit::legible_on_all(p.muted.color(), &[pointed], floor),
            panel: on_card(if dark { PANEL.0 } else { PANEL.1 }),
            field: on_card(if dark { FIELD.0 } else { FIELD.1 }),
            primary: p.primary.color(),
            on_primary: p.on_primary.color(),
            accent: accent.color(),
            frame_accent: on_frame(accent),
            error: error.color(),
            attention: attention.color(),
            frame_error: on_frame(signals.frame_error),
            frame_attention: on_frame(signals.frame_attention),
            added: code.added_number.legible(&in_tab, p.text).color(),
            removed: code.removed_number.legible(&in_tab, p.text).color(),
            hues: code.hues(),
            syntax,
            diff,
            code_font,
            kit,
        }
    }

    /// A colour that stays with a name.
    pub fn named(&self, name: &str) -> Color {
        let hash = name.bytes().fold(5381_u32, |hash, it| hash.wrapping_mul(33) ^ u32::from(it));
        self.hue(HUES[hash as usize % HUES.len()])
    }

    /// A sign in this hue, as strong as every other.
    pub fn hue(&self, hue: f32) -> Color {
        if self.dark { oklch(0.76, 0.13, hue) } else { oklch(0.54, 0.15, hue) }
    }

    /// A choice between a few things in one row. The chosen one stands out of the groove, also on dark, where the
    /// kit would sink it.
    pub fn segmented(&self) -> SegmentedLook {
        let usual = SegmentedLook::kit(&self.kit);
        if !self.dark {
            return usual;
        }
        SegmentedLook {
            track_fill: self.raised,
            indicator_fill: self.pointed,
            indicator_border_color: Color::TRANSPARENT,
            ..usual
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_faintest_writing_of_the_kit_can_be_read() {
        let ratio = |a: Color, b: Color| {
            let (a, b) = (a.luminance(), b.luminance());
            (a.max(b) + 0.05) / (a.min(b) + 0.05)
        };
        for named in Named::ALL {
            for dark in [true, false] {
                let theme = Theme::new(named.colors(dark), dark, false, None);
                for on in faint_grounds(&theme.kit, theme.code) {
                    let reads = ratio(theme.kit.c.text_faint, on);
                    assert!(reads >= LEGIBLE, "{named:?} dark: {dark}, {reads}");
                }
            }
        }
    }

    #[test]
    fn second_writing_can_be_read_on_the_line_that_is_pointed_at() {
        let ratio = |a: Color, b: Color| {
            let (a, b) = (a.luminance(), b.luminance());
            (a.max(b) + 0.05) / (a.min(b) + 0.05)
        };
        for named in Named::ALL {
            for dark in [true, false] {
                let colors = named.colors(dark);
                let plain = Theme::new(colors, dark, false, None);
                let clear = Theme::clearer(colors, dark, false, None);
                for (theme, least) in [(plain, LEGIBLE), (clear, CLEAR)] {
                    let reads = ratio(theme.on_pointed, theme.pointed);
                    assert!(reads >= least, "{named:?} dark: {dark}, {reads}");
                    // It stays second writing: never stronger than the text itself.
                    assert!(reads <= ratio(theme.text, theme.pointed), "{named:?} dark: {dark}");
                }
            }
        }
    }

    #[test]
    fn a_colour_that_says_something_can_be_read_where_it_stands() {
        let ratio = |a: Color, b: Color| {
            let (a, b) = (a.luminance(), b.luminance());
            (a.max(b) + 0.05) / (a.min(b) + 0.05)
        };
        for named in Named::ALL {
            for dark in [true, false] {
                let theme = Theme::new(named.colors(dark), dark, false, None);
                let stands = [
                    ("accent in a group", theme.accent, theme.panel),
                    ("added in the chosen tab", theme.added, theme.raised),
                    ("removed in the chosen tab", theme.removed, theme.raised),
                    ("error in a field", theme.error, theme.field),
                    ("attention in a field", theme.attention, theme.field),
                ];
                for (what, ink, ground) in stands {
                    for on in [ground, theme.card] {
                        let reads = ratio(ink, on);
                        assert!(reads >= LEGIBLE, "{named:?} dark: {dark}, {what}: {reads}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_contrast_theme_of_the_system_brings_its_colours() {
        let ratio = |a: Color, b: Color| {
            let (a, b) = (a.luminance(), b.luminance());
            (a.max(b) + 0.05) / (a.min(b) + 0.05)
        };
        // "Night sky" and "Desert" of Windows 11: window, text, selection, writing on it, edge of a button.
        let themes = [
            (0x000000, 0xffffff, 0xd6b4fd, 0x2b2b2b, 0xffee32),
            (0xfffaef, 0x3d3d3d, 0x903909, 0xfff5e3, 0x202020),
        ];
        for (window, text, highlight, on_highlight, edge) in
            themes.map(|it| <[u32; 5]>::from(it).map(Color::srgb).into())
        {
            let asks = rune::SystemContrast {
                window,
                text,
                highlight,
                highlight_text: on_highlight,
                disabled: text,
                button: window,
                button_text: edge,
                link: highlight,
            };
            let theme = Theme::forced(&asks, None);
            // One ground and one colour to write with, and the selection for the main action.
            assert_eq!((theme.frame, theme.card), (window, window));
            assert_eq!((theme.text, theme.muted, theme.frame_muted), (text, text, text));
            assert_eq!((theme.primary, theme.on_primary, theme.line), (highlight, on_highlight, edge));
            assert_eq!(theme.kit.forced, Some(highlight));
            // Neither shadow nor light, and every edge of the kit is the edge of a button.
            let relief = &theme.relief;
            assert!(
                [relief.shade, relief.soft, relief.deep, relief.glint, relief.lit]
                    .iter()
                    .all(|it| it.a == 0.0)
            );
            assert_eq!((relief.rim_top, theme.kit.c.border_base), (edge, edge));
            // What says something is still told apart, and it reads on the window.
            for said in [theme.accent, theme.error, theme.attention, theme.added, theme.removed] {
                assert!(ratio(said, window) >= LEGIBLE, "{}", ratio(said, window));
            }
        }
    }

    #[test]
    fn a_system_that_asks_for_more_contrast_gets_it() {
        let ratio = |a: Color, b: Color| {
            let (a, b) = (a.luminance(), b.luminance());
            (a.max(b) + 0.05) / (a.min(b) + 0.05)
        };
        for named in Named::ALL {
            for dark in [true, false] {
                let colors = named.colors(dark);
                let (plain, clear) =
                    (Theme::new(colors, dark, false, None), Theme::clearer(colors, dark, false, None));
                // The colours of the theme stay.
                assert_eq!((clear.card, clear.text, clear.primary), (plain.card, plain.text, plain.primary));
                for on in [clear.card, clear.field] {
                    assert!(
                        ratio(clear.muted, on) >= CLEAR,
                        "{named:?} dark: {dark}, {}",
                        ratio(clear.muted, on)
                    );
                }
                for on in faint_grounds(&clear.kit, clear.code) {
                    let reads = ratio(clear.kit.c.text_faint, on);
                    assert!(reads >= CLEAR, "{named:?} dark: {dark}, {reads}");
                }
                assert!(
                    ratio(clear.line, clear.card) > ratio(plain.line, plain.card) * 1.3,
                    "{named:?} dark: {dark}"
                );
            }
        }
    }

    /// The least contrast between a fill and what it lies on. Controls are told from their surface by their fill, not
    /// by an outline, so every fill has to be seen as one, in every theme and on any card an own theme may have.
    const STANDS_OFF: f32 = 1.035;
    #[test]
    fn every_fill_stands_off_what_it_lies_on() {
        let ratio = |a: Color, b: Color| {
            let (a, b) = (a.luminance(), b.luminance());
            (a.max(b) + 0.05) / (a.min(b) + 0.05)
        };
        // The themes that come with Crucible, and cards an own theme may have: grey and tinted, from black to white.
        let mut cards: Vec<(String, Colors)> = Vec::new();
        for named in Named::ALL {
            for dark in [true, false] {
                cards.push((format!("{named:?} dark: {dark}"), *named.colors(dark)));
            }
        }
        for level in (0..=255_u32).step_by(5) {
            for tint in [0x01_01_01_u32, 0x01_01_00, 0x00_01_01, 0x01_00_01] {
                let card = Rgb::of(Color::srgb(level * tint + level / 2 * (0x01_01_01 - tint)));
                let mut colors = *Named::Crucible.colors(true);
                colors.card = card;
                cards.push((format!("card {card}"), colors));
            }
        }
        for (what, colors) in cards {
            let dark = colors.dark();
            for theme in [Theme::new(&colors, dark, false, None), Theme::clearer(&colors, dark, false, None)]
            {
                let fills = [
                    ("group", theme.panel, theme.card),
                    ("code", theme.code, theme.card),
                    ("raised", theme.raised, theme.card),
                    ("field", theme.field, theme.card),
                    ("pointed on the card", theme.pointed, theme.card),
                    ("pointed in a field", theme.pointed, theme.field),
                    ("pointed in a group", theme.pointed, theme.panel),
                    ("pointed in a menu", theme.pointed, theme.kit.c.surface_raised),
                ];
                for (fill, color, on) in fills {
                    let stands = ratio(color, on);
                    assert!(stands >= STANDS_OFF, "{what}, {fill}: {stands}");
                }
            }
        }
    }

    #[test]
    fn what_opens_lies_higher_than_a_button_and_a_dialog_highest() {
        for dark in [true, false] {
            let relief = Relief::new(dark);
            let line = Color::BLACK;
            let (menu, dialog) = (relief.above(8.0, line), relief.above(22.0, line));
            let long = |layers: &[Shadow]| layers.iter().map(|it| it.blur).fold(0.0, f32::max);
            assert!(long(&dialog) > long(&menu) && long(&menu) > 3.0);
            // The kit draws sharp layers in the colour of its lines, so only the line may be sharp.
            let sharp: Vec<_> = menu.iter().filter(|it| it.blur == 0.0).collect();
            assert!(matches!(sharp[..], [it] if it.color == line && !it.inset));
            assert!(menu.iter().any(|it| it.inset && it.color == relief.lit));
        }
    }
}
