//! Every colour, size and icon of the interface, by role. Nothing else names a raw value.

mod builtin;
mod controls;
mod css;
mod eight;
mod every;
mod filetypes;
pub mod fonts;
mod generate;
pub mod icons;
mod lucide;
pub mod marks;
mod oklch;
mod own;
mod palette;
mod pierre;
pub mod programs;
mod refurnish;
mod roles;
pub mod scene;
mod shades;
mod tokens;
mod vscode;

use rune::{Color, El, Family, Shadow, TextStyle};
use rune_kit::diff::DiffLook;
use rune_kit::markdown::MarkdownStyle;
use rune_kit::syntax::SyntaxTheme;
use rune_kit::{FindHighlightColors, Kit, PaletteFocus, PaletteSeed, PopupBackdrop, SegmentedLook};

pub use builtin::Named;
pub use controls::Calm;
use controls::shape;
pub use css::Tone;
pub use eight::Eight;
pub use every::{icon_named, icons_with};
pub use filetypes::{FileIcon, file_icon, language_icon, sign_picture};
pub use palette::{Both, CLEAR, LEGIBLE, Rgb};
use palette::{CODE, TERMINAL};
pub use roles::{Colors, Role};
use scene::{Ground, Scene};
pub use shades::{Shade, Shades};
pub use tokens::Tokens;
pub use vscode::vscode_tone;

/// What projects are told apart by, in a dark window and in a light one.
const NAMES: [(u32, u32); 18] = [
    (0x99a1af, 0x4a5565),
    (0xff6467, 0xe7000b),
    (0xff8904, 0xf54900),
    (0xffb900, 0xe17100),
    (0xfcc800, 0xd08700),
    (0x9ae600, 0x5ea500),
    (0x05df72, 0x00a63e),
    (0x00d492, 0x009966),
    (0x00d5be, 0x009689),
    (0x00d3f2, 0x0092b8),
    (0x00bcff, 0x0084d1),
    (0x50a2ff, 0x155dfc),
    (0x7c86ff, 0x4f39f6),
    (0xa684ff, 0x7f22fe),
    (0xc27aff, 0x9810fa),
    (0xed6bff, 0xc800de),
    (0xfb64b6, 0xe60076),
    (0xff637e, 0xec003f),
];

/// What the same colours are called, and how they look on their own.
pub const HUES: [(&str, u32); 18] = [
    ("gray", 0x6a7282),
    ("red", 0xfb2c36),
    ("orange", 0xff6900),
    ("amber", 0xfe9a00),
    ("yellow", 0xf0b100),
    ("lime", 0x7ccf00),
    ("green", 0x00c950),
    ("emerald", 0x00bc7d),
    ("teal", 0x00bba7),
    ("cyan", 0x00b8db),
    ("sky", 0x00a6f4),
    ("blue", 0x2b7fff),
    ("indigo", 0x615fff),
    ("violet", 0x8e51ff),
    ("purple", 0xad46ff),
    ("fuchsia", 0xe12afb),
    ("pink", 0xf6339a),
    ("rose", 0xff2056),
];

/// Distances in points.
pub mod size {
    /// Between the edges of the sidebar and its rows.
    pub const INSET: f32 = 8.0;
    /// Windows, dialogs and groups.
    pub const CARD_RADIUS: f32 = 12.0;
    pub const DIALOG_RADIUS: f32 = 16.0;
    pub const CONTROL_RADIUS: f32 = 8.0;
    /// Menus, lists of choices and cards that open at a control. Their rows are as round as a control.
    pub const POPUP_RADIUS: f32 = 12.0;
    /// Badges and keys.
    pub const SMALL_RADIUS: f32 = 4.0;
    pub const MESSAGE_RADIUS: f32 = 16.0;
    /// The sidebar, at first.
    pub const SIDEBAR: f32 = 256.0;
    /// The bar of the projects beside it, a tile in that, and how round it is.
    pub const RAIL: f32 = 60.0;
    pub const RAIL_TILE: f32 = 40.0;
    pub const RAIL_RADIUS: f32 = 12.0;
    /// How far a dialog stays from the edge of the window. The window's own buttons lie above everything, and a
    /// dialog that reached under them would have its own button to close it below the one that minimizes.
    pub const DIALOG_MARGIN: f32 = BAR;
    /// The row at the top of the window, with the buttons of the window in it.
    pub const BAR: f32 = 52.0;
    /// The same where Windows draws those buttons.
    pub const BAR_WINDOWS: f32 = 40.0;
    /// The row at the top of what opens inside the window.
    pub const HEADER: f32 = 48.0;
    pub const ROW: f32 = 30.0;
    /// A button in the line below the composer.
    pub const AROUND: f32 = 26.0;
    /// A thread below its project in the sidebar, with what is known about it,
    pub const THREAD: f32 = 54.0;
    /// and with its title alone. Every other row there is as high.
    pub const THREAD_LOW: f32 = 36.0;
    /// A thread in the sidebar that says itself which project it belongs to.
    pub const THREAD_CARD: f32 = 78.0;
    /// The heading of a project or a group in the sidebar.
    pub const FOLDER: f32 = 32.0;
    pub const SMALL_ROW_RADIUS: f32 = 6.0;
    /// A step of the conversation that opens and closes.
    pub const STEP: f32 = 28.0;
    /// The round button that sends a message.
    pub const SEND: f32 = 32.0;
    /// The header of a block, such as a change to a file.
    pub const BLOCK_HEADER: f32 = 36.0;
    pub const CHAT: f32 = 736.0;
    /// For those who like long lines.
    pub const CHAT_WIDE: f32 = 1152.0;
    /// Wider than any window.
    pub const CHAT_FULL: f32 = 100_000.0;
    /// How large code and what is written to an agent are, at first.
    pub const CODE_TEXT: u16 = 13;
    pub const PROMPT_TEXT: u16 = 14;
    /// What there is to know about a thread, beside its chat.
    pub const INFO: f32 = 280.0;
    /// Between that box and the edge of the window.
    pub const INFO_GAP: f32 = 12.0;
    pub const BOX_RADIUS: f32 = 16.0;
    /// A line in it.
    pub const DETAIL: f32 = 28.0;
    /// On a narrower card it is a menu.
    pub const INFO_FROM: f32 = 960.0;
    /// What the page of a project keeps to its sides.
    pub const PAGE_SIDE: f32 = 24.0;
    /// On a narrower chat the words of the mode and of the effort give way.
    pub const CHAT_TIGHTER: f32 = 440.0;
    pub const ICON: f32 = 16.0;
    /// How much is left to see of what cannot be used now.
    pub const OFF: f32 = 0.64;
    /// The least that anything to press measures, after WCAG 2.2 (2.5.8). A line of code is lower, and what stands
    /// in one is as high as the line.
    pub const TARGET: f32 = 24.0;
    /// How round the corners of a project's icon are, by its side.
    pub const EMBLEM_ROUND: f32 = 0.25;
}

/// Type by use.
pub mod font {
    use rune::TextStyle;

    pub const UI: TextStyle = TextStyle::new(14.0, 400.0).lh(20.0);
    pub const UI_MEDIUM: TextStyle = TextStyle::new(14.0, 500.0).lh(20.0);
    /// A line of the settings and its name.
    pub const LINE: TextStyle = TextStyle::new(13.0, 400.0).lh(18.0);
    pub const LINE_MEDIUM: TextStyle = TextStyle::new(13.0, 500.0).lh(18.0);
    /// The name of a group in a list.
    pub const HEADING: TextStyle = TextStyle::new(14.0, 600.0).lh(20.0);
    pub const SMALL: TextStyle = TextStyle::new(12.0, 400.0).lh(16.0);
    pub const SMALL_MEDIUM: TextStyle = TextStyle::new(12.0, 500.0).lh(16.0);
    pub const SMALL_SEMIBOLD: TextStyle = TextStyle::new(12.0, 600.0).lh(16.0);
    pub const TINY: TextStyle = TextStyle::new(11.0, 400.0).lh(16.0);
    pub const TINY_MEDIUM: TextStyle = TextStyle::new(11.0, 500.0).lh(16.0);
    /// What has hardly any room: at an axis, in a small mark.
    pub const LEAST: TextStyle = TextStyle::new(10.0, 400.0).lh(14.0);
    /// Paths, hashes and commands beside small words.
    pub const SMALL_CODE: TextStyle = TextStyle::new(12.0, 400.0).mono().lh(16.0);
    /// A number that a page is about.
    pub const FIGURE: TextStyle = even(TextStyle::new(24.0, 500.0).lh(30.0));
    /// The same with figures that are all as wide as each other, for numbers below or after one another.
    pub const fn even(style: TextStyle) -> TextStyle {
        TextStyle { features: "'tnum' 1", ..style }
    }

    /// What a dialog is about.
    pub const DIALOG: TextStyle = TextStyle::new(15.0, 500.0).lh(20.0);
    /// The name of an issue or a pull request on its own page.
    pub const HEADLINE: TextStyle = TextStyle::new(20.0, 600.0).lh(27.5);
    pub const CHAT: TextStyle = TextStyle::new(14.0, 400.0).lh(22.75);
    pub const TITLE: TextStyle = TextStyle::new(20.0, 600.0).lh(28.0);
    /// A group of rows on a page.
    pub const SECTION: TextStyle = TextStyle::new(15.0, 600.0).lh(20.0);
    /// What a page of the settings is called.
    pub const PAGE: TextStyle = TextStyle::new(24.0, 600.0).lh(32.0);
    /// What a list is about, at its top.
    pub const TITLE_SMALL: TextStyle = TextStyle::new(14.0, 600.0).lh(20.0);
    /// The question on the page of a project.
    pub const QUESTION: TextStyle = TextStyle::new(28.0, 600.0).lh(36.0);
    pub const CODE: TextStyle = TextStyle::new(12.5, 400.0).mono().lh(20.0);
}

/// The fonts that can be set apart from that of the interface.
#[derive(Clone, Copy, Debug)]
pub struct Fonts {
    /// For code that is read: blocks in answers, changes and files.
    pub code: TextStyle,
    /// The screen of a terminal.
    pub terminal: TextStyle,
    /// Where messages are written.
    pub prompt: TextStyle,
}

/// Every character on its own.
const APART: &str = "'liga' 0, 'calt' 0";

impl Fonts {
    /// How large each is, in points. A name stands for a font other than the one of the interface or of code.
    pub fn new(code: Written, terminal: Written, prompt: Written, ligatures: bool) -> Self {
        let named = |style: TextStyle, it: Written| match it.family {
            Some(name) => style.family(Family::Named(name)),
            None => style,
        };
        let sized = |style: TextStyle, size: u16| TextStyle { size: size.into(), ..style };
        // Rune joins no characters of its monospaced family, but it does in a font that is asked for by name.
        let apart = |style: TextStyle| style.features(APART);
        let read = named(sized(font::CODE, code.size), code);
        let screen = named(sized(font::CODE, terminal.size), terminal);
        // Whole points, or the lines of a screen are not all as high.
        let high = (screen.size * 1.36).round();
        let write = named(sized(font::CHAT, prompt.size), prompt);
        Self {
            code: if ligatures { read } else { apart(read) },
            terminal: apart(screen).lh(high),
            prompt: write.lh(write.size * 1.625),
        }
    }
}

impl Fonts {
    /// For commands and what they print, a step smaller than code. Nothing in them may be misread.
    pub fn output(&self) -> TextStyle {
        let size = self.code.size;
        TextStyle { size: size * 12.0 / 13.0, line_height: size * 1.333, ..self.code }.features(APART)
    }
}

impl Default for Fonts {
    fn default() -> Self {
        let own = |size| Written { family: None, size };
        Self::new(own(size::CODE_TEXT), own(size::CODE_TEXT), own(size::PROMPT_TEXT), false)
    }
}

/// A font by its name, if it is another than usual, and its size in points.
#[derive(Clone, Copy, Debug)]
pub struct Written {
    pub family: Option<&'static str>,
    pub size: u16,
}

/// What the user set about the looks besides the theme itself.
#[derive(Clone, Copy, Debug)]
pub struct Wishes {
    pub fonts: Fonts,
    /// How strong inks and edges are, in percent.
    pub contrast: u16,
    /// How much of what opens covers the window behind it, in percent.
    pub glass: u16,
    /// What is new in changes is blue and what is gone orange, instead of green and red.
    pub blue_orange: bool,
    /// What lies behind the window.
    pub scene: Option<Scene>,
}

impl Default for Wishes {
    fn default() -> Self {
        Self { fonts: Fonts::default(), contrast: 100, glass: 80, blue_orange: false, scene: None }
    }
}

/// One theme in its light or dark version.
#[derive(Clone)]
pub struct Theme {
    /// What rune-kit's components read, on the card.
    pub kit: Kit,
    pub dark: bool,
    /// The colours by what they are for. What is written anew reads these, and the fields below follow from them
    /// until every view does.
    pub t: Tokens,
    /// The sidebar.
    pub frame: Color,
    pub frame_text: Color,
    pub frame_muted: Color,
    /// The picture behind the window, and what the parts of the window lay over it. Without one these are the colours of
    /// the frame and of the card.
    pub scene: Option<Scene>,
    pub side: Ground,
    /// The bar of the projects at the very left, and its colour, where no picture is behind it.
    pub rail: Ground,
    pub rail_edge: Color,
    pub main: Ground,
    /// A panel beside the main part, and the terminals below it.
    pub beside: Ground,
    /// A window over the window.
    pub sheet: Ground,
    pub relief: Relief,
    /// The grounds and rings of controls.
    pub calm: Calm,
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
    /// Where a message is written, as it is seen on the window.
    pub composer: Color,
    /// How a tool above the window covers it, and how much it blurs it.
    pub glass: PopupBackdrop,
    /// The marks of a search.
    pub found: FindHighlightColors,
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
    /// Those of what is new and what is gone as spots.
    pub diff_dots: (Color, Color),
    pub hues: Hues,
    pub syntax: SyntaxTheme,
    pub diff: DiffLook,
    /// The same colours for the rows drawn here.
    pub shades: Shades,
    /// Those of a file that is open.
    pub page: Shades,
    pub terminal: Terminal,
    pub fonts: Fonts,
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

/// The edges and shadows of controls and of what opens.
#[derive(Clone, Copy)]
pub struct Relief {
    /// The ground and the edge of a control that stands on the card.
    pub top: Color,
    pub rim_top: Color,
    pub rim_bottom: Color,
    pub shade: Color,
    /// The rim of what has a strong colour of its own: light from above, dark below.
    pub glint: Color,
    pub edge: Color,
    pub soft: Color,
}

impl Relief {
    fn new(t: &Tokens, dark: bool) -> Self {
        Self {
            top: if dark { t.input.alpha(t.input.a * 0.32) } else { t.popover },
            rim_top: t.input,
            rim_bottom: t.border,
            shade: Color::BLACK.alpha(if dark { 0.35 } else { 0.05 }),
            glint: Color::WHITE.alpha(0.16),
            edge: Color::BLACK.alpha(0.16),
            soft: Color::TRANSPARENT,
        }
    }
}

/// What lies below a menu and everything else that opens at a control.
fn floating(dark: bool) -> Vec<Shadow> {
    let (y, blur, share) = if dark { (12.0, 32.0, 0.70) } else { (8.0, 24.0, 0.24) };
    vec![Shadow { y, blur, spread: -12.0, color: Color::BLACK.alpha(share), ..Shadow::default() }]
}

/// The same for a dialog, which lies above everything and catches some light on its upper edge.
fn above_all(dark: bool) -> Vec<Shadow> {
    let deep = if dark { (72.0, -20.0, 0.90) } else { (64.0, -24.0, 0.65) };
    let (blur, spread, share) = deep;
    let long = Shadow { y: 24.0, blur, spread, color: Color::BLACK.alpha(share), ..Shadow::default() };
    let light = Shadow { y: 1.0, color: Color::WHITE.alpha(0.04), inset: true, ..Shadow::default() };
    if dark { vec![light, long] } else { vec![long] }
}

/// What a terminal is drawn with, apart from its text and its ground.
#[derive(Clone)]
pub struct Terminal {
    pub palette: [Color; 16],
    /// Text and ground, for programs that ask.
    pub text: [u8; 3],
    pub back: [u8; 3],
}

/// Which of the [`HUES`] stays with a name.
pub fn hue_of(name: &str) -> &'static str {
    let name = name.trim().to_lowercase();
    let name = if name.is_empty() { "project" } else { &name };
    HUES[name.chars().fold(0, |at, it| (at * 31 + it as usize) % HUES.len())].0
}

impl Theme {
    pub fn new(t: &Tokens, dark: bool, wishes: Wishes) -> Self {
        Self::held(t.contrasted(dark, wishes.contrast), dark, wishes, LEGIBLE)
    }

    /// The theme for a system that asks for more contrast. It keeps its colours and makes second lines, the
    /// faintest writing and the edges stronger.
    pub fn clearer(t: &Tokens, dark: bool, wishes: Wishes) -> Self {
        let wishes = Wishes { scene: None, ..wishes };
        Self::held(t.contrasted(dark, wishes.contrast).clearer(), dark, wishes, CLEAR)
    }

    /// The theme for a system that brings its own colours: a contrast theme of Windows. Nothing of the chosen
    /// theme remains. What is raised, chosen or pointed at is the window with some of the text in it, edges are
    /// drawn in the colour the system gives to the edge of a button, and there is no shadow.
    pub fn forced(asks: &rune::SystemContrast, wishes: Wishes) -> Self {
        let dark = asks.window.luminance() < asks.text.luminance();
        let t = Tokens::of(&Eight::forced(asks).colors(dark), dark);
        let mut theme = Self::held(t, dark, Wishes { scene: None, ..wishes }, CLEAR);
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
        theme.t = theme.t.edged(asks.text, edge);
        theme.line = edge;
        theme.frame_selected = theme.t.row_active;
        theme.frame_hover = theme.t.row_hover;
        (theme.raised, theme.pointed) = (theme.t.accent, theme.t.row_active);
        theme.relief = Relief {
            top: asks.text.alpha(0.16),
            rim_top: edge,
            rim_bottom: edge,
            shade: clear,
            glint: clear,
            edge,
            soft: clear,
        };
        theme.calm = Calm { edge, ring: asks.highlight, keys: asks.highlight, ..theme.calm };
        // What opens keeps its edge and loses its shadow.
        let elevation = &mut theme.kit.elevation;
        (elevation.floating, elevation.md, elevation.overlay) = (Vec::new(), Vec::new(), Vec::new());
        let metrics = &mut theme.kit.metrics;
        metrics.menu = metrics.menu.map(|it| rune_kit::MenuMetrics { border_color: Some(edge), ..it });
        metrics.popover =
            metrics.popover.map(|it| rune_kit::PopoverMetrics { border_color: Some(edge), ..it });
        metrics.dialog = metrics.dialog.map(|it| rune_kit::DialogMetrics { border_color: Some(edge), ..it });
        metrics.popup_backdrop = None;
        theme.glass = PopupBackdrop::NONE;
        theme.found = theme.kit.find_highlight_colors();
        theme
    }

    /// `floor` is the contrast the faintest writing is held to.
    fn held(mut t: Tokens, dark: bool, wishes: Wishes, floor: f32) -> Self {
        let scene = wishes.scene.map(|it| it.covering(wishes.glass));
        if scene.is_some() {
            // The list of pages lies on the glass of its window.
            (t.nav, t.nav_selected) = (Color::TRANSPARENT, t.row_active);
        }
        let backdrop = controls::glass(dark, wishes.glass, scene.is_some());
        let rail = t.sidebar.mix(Color::BLACK, if dark { 0.3 } else { 0.04 });
        let code = if dark { &CODE.dark } else { &CODE.light };
        let told_apart = code.told_apart(dark);
        let code = if wishes.blue_orange { &told_apart } else { code };
        let (window, text) = (Rgb::of(t.background), Rgb::of(t.foreground));
        let over = |veil: Color| Tone::of(veil).on(window);
        let relief = Relief::new(&t, dark);
        let calm = Calm::of(&t, dark);
        let calm = if floor > LEGIBLE { calm.clearer(&t) } else { calm };
        // What is told apart from the window opens above it or lies in it. All of them are read on, and so are a
        // field there and a line that the pointer is on.
        let below = [window, over(t.popover), over(t.card)];
        let seen = |it: Rgb| [t.accent, relief.top, calm.rest].map(|veil| Tone::of(veil).on(it));
        let grounds: Vec<Rgb> = below.into_iter().flat_map(|it| [it].into_iter().chain(seen(it))).collect();
        let readable = |ink: Color| Rgb::of(ink).legible(&grounds, text).color();
        // The kit tints its surfaces like the text or the card, whichever has more colour. It has to be the card.
        let mut kit = Kit::from_palette_focus(
            PaletteSeed { bg: t.background, fg: text.grey().color(), accent: t.primary },
            PaletteFocus::Ink,
        );
        // The kit makes its own edges stronger and holds the colours of code to more, too.
        if floor > LEGIBLE {
            kit = kit.increased_contrast();
        }
        shape(&mut kit, (&t, &calm), dark, backdrop, floor);
        let syntax = code.syntax(&kit, &[window, over(t.code)], text);
        let diff_dots = if wishes.blue_orange { code.dots() } else { (t.success, t.destructive) };
        let shades = |ground| code.shades(ground, Rgb::of(t.code_foreground), diff_dots, dark);
        let diff = code.diff(&kit, &shades(over(t.code)), t.border).code_font(wishes.fonts.code);
        let (accent, error, attention) =
            (readable(t.primary), readable(t.destructive_foreground), readable(t.warning_foreground));
        Self {
            terminal: Terminal {
                palette: if dark { TERMINAL.dark } else { TERMINAL.light }
                    .map(|it| it.legible(&[over(t.terminal)], Rgb::of(t.terminal_foreground)).color()),
                text: Rgb::of(t.terminal_foreground).bytes(),
                back: over(t.terminal).bytes(),
            },
            dark,
            frame: t.sidebar,
            rail: scene.map_or(Ground::plain(rail), |it| it.rail),
            rail_edge: rail,
            side: scene.map_or(Ground::plain(t.sidebar), |it| it.side),
            main: scene.map_or(Ground::plain(t.background), |it| it.main),
            beside: scene.map_or(Ground::plain(t.background), |it| it.panel),
            sheet: scene.map_or(Ground::plain(t.background), |it| it.sheet),
            scene,
            relief,
            calm,
            frame_text: t.sidebar_foreground,
            frame_muted: t.sidebar_muted,
            frame_selected: t.row_active,
            frame_hover: t.row_hover,
            card: t.background,
            text: t.foreground,
            muted: t.muted_foreground,
            line: t.border,
            code: t.code,
            raised: t.accent,
            pointed: t.accent,
            on_pointed: rune_kit::legible_on_all(
                t.muted_foreground,
                &[Tone::of(t.accent).on(over(t.popover)).color()],
                floor,
            ),
            panel: t.card,
            field: relief.top,
            composer: scene.map_or_else(
                || t.background.mix(over(t.composer).color(), f32::from(wishes.glass.min(100)) / 100.0),
                |it| it.composer,
            ),
            glass: backdrop,
            found: FindHighlightColors {
                bg: t.found,
                fg: Some(t.found_foreground),
                ring: None,
                current_bg: t.found_now,
                current_fg: Some(t.found_now_foreground),
                current_ring: None,
            },
            primary: t.primary,
            on_primary: t.primary_foreground,
            accent,
            frame_accent: accent,
            error,
            attention,
            frame_error: error,
            frame_attention: attention,
            added: if wishes.blue_orange { readable(code.dots().0) } else { readable(t.success_foreground) },
            removed: if wishes.blue_orange { readable(code.dots().1) } else { error },
            diff_dots,
            hues: code.hues(),
            syntax,
            diff,
            // Where a whole panel shows changes, they lie on the ground of the window.
            shades: shades(window),
            page: shades(over(t.code)),
            fonts: wishes.fonts,
            kit,
            t,
        }
    }

    /// The ground of the strongest button, instead of its one colour.
    pub fn strong(&self, it: El) -> El {
        match &self.scene {
            Some(scene) => scene.strong(it),
            None => it.fill(self.t.primary),
        }
    }

    /// A colour that stays with a name.
    pub fn named(&self, name: &str) -> Color {
        self.hue(hue_of(name))
    }

    /// The colour that is called so in [`HUES`].
    pub fn hue(&self, name: &str) -> Color {
        let at = HUES.iter().position(|it| it.0 == name).unwrap_or(0);
        Color::srgb(if self.dark { NAMES[at].0 } else { NAMES[at].1 })
    }

    /// A choice between a few things in one row.
    pub fn segmented(&self) -> SegmentedLook {
        controls::segmented(&self.t, self.dark)
    }

    /// How an agent's answer looks.
    pub fn markdown(&self) -> MarkdownStyle {
        let t = &self.t;
        let heading = |size: f32| TextStyle::new(size, 600.0).lh(size * 1.3);
        let code = self.fonts.code.lh(self.fonts.code.size * 1.375);
        // Between two blocks, and from the edge of a code block to its words.
        const APART: f32 = 10.4;
        const CODE_PAD: [f32; 2] = [14.4, 12.8];
        let faint = t.border.alpha(t.border.a * 0.6);
        let style = [(1, 20.0), (2, 18.0), (3, 16.0), (4, 14.0), (5, 14.0), (6, 14.0)]
            .into_iter()
            .fold(MarkdownStyle::from_kit(&self.kit), |style, (level, size)| {
                style.heading_font(level, heading(size)).heading_margin(level, 20.0, 8.0)
            });
        style
            .text(t.prose)
            .heading_color(self.text)
            .strong_weight(700.0)
            .paragraph_margin(APART, APART)
            .list_margin(APART, APART)
            .quote_margin(APART, APART)
            .code_margin(APART, APART)
            .table_margin(APART, APART)
            .list(20.0, 4.0)
            .link(t.info_foreground)
            .inline_code_font(0.85, 400.0)
            .inline_code_text(self.text)
            .quote(t.prose.alpha(t.prose.a * 0.35), 2.0, 12.8, t.prose)
            .code_block_padding(CODE_PAD[0], CODE_PAD[1])
            .code_block_radius(8.0)
            .table(faint, Color::TRANSPARENT)
            .table_outline(None)
            .table_rules(faint)
            .table_header_rule(faint)
            .table_header_text(t.prose)
            .table_header_weight(600.0)
            .table_font(TextStyle::new(14.0, 400.0).lh(22.75))
            .table_cell_padding(12.0, 7.2)
            .table_header_pad(12.0, 8.8)
            .table_flush_left(true)
            .table_full_width(true)
            .muted(t.prose)
            .body_font(font::CHAT)
            .code_block_font(code)
            .code_block(t.muted, t.border)
            .inline_code_bg(self.text.alpha(0.1))
            .rule(self.line)
            .code_block_text(self.text)
            .syntax_theme(self.syntax)
            .diff(self.added, self.removed)
            .highlight_bg(self.found.bg)
            .highlight_fg(self.found.fg)
            .highlight_ring(self.found.ring)
            .highlight_current_bg(self.found.current_bg)
            .highlight_current_fg(self.found.current_fg)
            .highlight_current_ring(self.found.current_ring)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::faint_grounds;

    fn ratio(a: Color, b: Color) -> f32 {
        let (a, b) = (a.luminance(), b.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// The brightest colour of a PNG that has a palette.
    fn brightest(png: &[u8]) -> Color {
        let at = png.windows(4).position(|it| it == b"PLTE").expect("a palette");
        let long = u32::from_be_bytes(png[at - 4..at].try_into().unwrap()) as usize;
        let colours = png[at + 4..][..long]
            .chunks(3)
            .map(|it| Color::srgb(u32::from_be_bytes([0, it[0], it[1], it[2]])));
        colours.max_by(|a, b| a.luminance().total_cmp(&b.luminance())).unwrap()
    }

    /// A translucent colour as it is seen on `ground`.
    fn on(ground: Color, veil: Color) -> Color {
        Tone::of(veil).on(Rgb::of(ground)).color()
    }

    #[test]
    fn the_faintest_writing_of_the_kit_can_be_read() {
        for named in Named::ALL {
            for dark in [true, false] {
                let theme = Theme::new(&named.tokens(dark), dark, Wishes::default());
                for below in faint_grounds(&theme.kit, theme.code, theme.calm.rest) {
                    let reads = ratio(theme.kit.c.text_faint, below);
                    assert!(reads >= LEGIBLE, "{named:?} dark: {dark}, {reads}");
                }
            }
        }
    }

    #[test]
    fn everything_can_be_read_on_the_brightest_spot_of_the_picture() {
        for named in Named::ALL {
            let Some(picture) = named.picture() else { continue };
            let sky = brightest(picture.bytes);
            let wishes = Wishes { scene: Scene::of(named), ..Wishes::default() };
            let theme = Theme::new(&named.tokens(true), true, wishes);
            let t = &theme.t;
            let below = on(sky, theme.scene.unwrap().over);
            let parts =
                [("side", theme.side), ("main", theme.main), ("panel", theme.beside), ("sheet", theme.sheet)];
            for (part, ground) in parts {
                let below = on(below, ground.lightest());
                let inks = [
                    t.foreground,
                    t.prose,
                    t.muted_foreground,
                    t.mention,
                    t.talk,
                    t.skill,
                    t.info_foreground,
                    t.success_foreground,
                    t.warning_foreground,
                    t.destructive_foreground,
                ];
                for (at, ink) in inks.into_iter().enumerate() {
                    let reads = ratio(on(below, ink), below);
                    assert!(reads >= LEGIBLE, "{named:?}, {part}, ink {at}: {reads}");
                }
            }
        }
    }

    #[test]
    fn a_name_can_be_read_on_a_veil_of_its_own_colour() {
        for named in Named::ALL {
            for dark in [true, false] {
                let t = named.tokens(dark);
                let window = t.background.alpha(1.0);
                for ground in [t.background, t.message, t.composer] {
                    let ground = on(window, ground);
                    for (at, ink) in [t.mention, t.talk, t.skill].into_iter().enumerate() {
                        let below = on(ground, ink.alpha(0.10));
                        let reads = ratio(ink, below);
                        assert!(reads >= LEGIBLE, "{named:?}, dark {dark}, ink {at}: {reads}");
                    }
                }
            }
        }
    }

    #[test]
    fn white_can_be_read_on_a_strong_button() {
        for named in Named::ALL {
            let Some(scene) = Scene::of(named) else { continue };
            let theme = Theme::new(&named.tokens(true), true, Wishes::default());
            let [from, middle, to] = scene.sheen.map(|it| ratio(theme.on_primary, it));
            assert!(from >= LEGIBLE && middle >= LEGIBLE, "{named:?}: {from} {middle}");
            // Only the corner is so bright, where nothing is written.
            assert!(to >= 3.0, "{named:?}: {to}");
        }
    }

    #[test]
    fn no_white_line_is_around_the_composer_in_the_dark() {
        for named in Named::ALL {
            let wishes = Wishes { scene: Scene::of(named), ..Wishes::default() };
            let theme = Theme::new(&named.tokens(true), true, wishes);
            let field = on(theme.t.background, theme.composer);
            let stands_out = ratio(on(field, theme.t.composer_edge), field);
            assert!(stands_out < 1.4, "{named:?}: {stands_out}");
        }
    }

    #[test]
    fn second_writing_can_be_read_on_the_line_that_is_pointed_at() {
        for named in Named::ALL {
            for dark in [true, false] {
                let tokens = named.tokens(dark);
                let plain = Theme::new(&tokens, dark, Wishes::default());
                let clear = Theme::clearer(&tokens, dark, Wishes::default());
                for (theme, least) in [(plain, LEGIBLE), (clear, CLEAR)] {
                    let pointed = on(theme.t.popover, theme.pointed);
                    let reads = ratio(theme.on_pointed, pointed);
                    assert!(reads >= least, "{named:?} dark: {dark}, {reads}");
                    // It stays second writing: never stronger than the text itself.
                    assert!(reads <= ratio(theme.text, pointed), "{named:?} dark: {dark}");
                }
            }
        }
    }

    #[test]
    fn a_colour_that_says_something_can_be_read_where_it_stands() {
        for named in Named::ALL {
            for dark in [true, false] {
                let theme = Theme::new(&named.tokens(dark), dark, Wishes::default());
                let stands = [
                    ("accent in a group", theme.accent, theme.panel),
                    ("added in the chosen tab", theme.added, theme.raised),
                    ("removed in the chosen tab", theme.removed, theme.raised),
                    ("error in a field", theme.error, theme.field),
                    ("attention in a field", theme.attention, theme.field),
                ];
                for (what, ink, ground) in stands {
                    for below in [theme.card, theme.t.popover] {
                        let reads = ratio(ink, on(below, ground));
                        assert!(reads >= LEGIBLE, "{named:?} dark: {dark}, {what}: {reads}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_contrast_theme_of_the_system_brings_its_colours() {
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
            let theme = Theme::forced(&asks, Wishes::default());
            // One ground and one colour to write with, and the selection for the main action.
            assert_eq!((theme.frame, theme.card), (window, window));
            assert_eq!((theme.text, theme.muted, theme.frame_muted), (text, text, text));
            assert_eq!((theme.primary, theme.on_primary, theme.line), (highlight, on_highlight, edge));
            assert_eq!(theme.kit.forced, Some(highlight));
            // Neither shadow nor light, and every edge of the kit is the edge of a button.
            let relief = &theme.relief;
            assert!([relief.shade, relief.soft, relief.glint].iter().all(|it| it.a == 0.0));
            assert_eq!((relief.rim_top, theme.kit.c.border_base), (edge, edge));
            // What says something is still told apart, and it reads on the window.
            for said in [theme.accent, theme.error, theme.attention, theme.added, theme.removed] {
                assert!(ratio(said, window) >= LEGIBLE, "{}", ratio(said, window));
            }
        }
    }

    #[test]
    fn a_system_that_asks_for_more_contrast_gets_it() {
        for named in Named::ALL {
            for dark in [true, false] {
                let tokens = named.tokens(dark);
                let [plain, clear] =
                    [Theme::new, Theme::clearer].map(|build| build(&tokens, dark, Wishes::default()));
                // The colours of the theme stay.
                assert_eq!((clear.card, clear.text, clear.primary), (plain.card, plain.text, plain.primary));
                for below in [clear.card, on(clear.card, clear.field)] {
                    assert!(
                        ratio(clear.muted, below) >= CLEAR,
                        "{named:?} dark: {dark}, {}",
                        ratio(clear.muted, below)
                    );
                }
                for below in faint_grounds(&clear.kit, clear.code, clear.calm.rest) {
                    let reads = ratio(clear.kit.c.text_faint, below);
                    assert!(reads >= CLEAR, "{named:?} dark: {dark}, {reads}");
                }
                assert!(
                    ratio(on(clear.card, clear.line), clear.card)
                        > ratio(on(plain.card, plain.line), plain.card) * 1.2,
                    "{named:?} dark: {dark}"
                );
            }
        }
    }

    #[test]
    fn a_dialog_lies_higher_than_a_menu() {
        let long = |layers: &[Shadow]| layers.iter().map(|it| it.blur).fold(0.0, f32::max);
        for dark in [true, false] {
            assert!(long(&above_all(dark)) > long(&floating(dark)));
        }
    }
}
