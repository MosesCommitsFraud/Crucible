//! Buttons, toggles and badges in the kinds and sizes of T3 Code's own, see THIRD_PARTY_NOTICES.md.

use crucible_theme::{Tokens, font, icons, size};
use rune::color::{extended_srgb_decode, extended_srgb_encode};
use rune::{Color, Cursor, El, Icon, IntoPressHandler, Shadow, TextStyle, icon, row, text};

use crate::{KeepsFocus, Look, keycaps};

/// What a button is for, which decides how strongly it stands out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The one thing most people want here.
    Main,
    Destructive,
    Outline,
    DestructiveOutline,
    WarningOutline,
    Secondary,
    /// Only seen while the pointer is on it.
    Ghost,
    GhostMuted,
    GhostDestructive,
    GhostWarning,
    /// Lies above content that shows through.
    Glass,
    Link,
}

impl Kind {
    pub const ALL: [Self; 12] = [
        Self::Main,
        Self::Destructive,
        Self::Outline,
        Self::DestructiveOutline,
        Self::WarningOutline,
        Self::Secondary,
        Self::Ghost,
        Self::GhostMuted,
        Self::GhostDestructive,
        Self::GhostWarning,
        Self::Glass,
        Self::Link,
    ];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Size {
    /// 20 points high.
    Micro,
    /// 24.
    Xs,
    /// 28, closer around its words.
    Compact,
    /// 28.
    Sm,
    /// 32.
    #[default]
    Usual,
    /// 36.
    Lg,
    /// 40.
    Xl,
}

impl Size {
    pub const ALL: [Self; 7] =
        [Self::Micro, Self::Xs, Self::Compact, Self::Sm, Self::Usual, Self::Lg, Self::Xl];

    pub const fn height(self) -> f32 {
        match self {
            Self::Micro => 20.0,
            Self::Xs => 24.0,
            Self::Compact | Self::Sm => 28.0,
            Self::Usual => 32.0,
            Self::Lg => 36.0,
            Self::Xl => 40.0,
        }
    }

    /// Around the words, between them and a picture, and how round and how big that is.
    fn measures(self) -> (f32, f32, f32, f32, TextStyle) {
        let usual = size::CONTROL_RADIUS;
        match self {
            Self::Micro => (6.0, 6.0, 4.0, 12.0, font::TINY_MEDIUM),
            Self::Xs => (8.0, 6.0, usual, 14.0, font::SMALL_MEDIUM),
            Self::Compact => (8.0, 6.0, 6.0, 14.0, font::UI_MEDIUM),
            Self::Sm => (10.0, 6.0, usual, 16.0, font::UI_MEDIUM),
            Self::Usual => (12.0, 8.0, usual, 16.0, font::UI_MEDIUM),
            Self::Lg => (14.0, 8.0, usual, 16.0, font::UI_MEDIUM),
            Self::Xl => (16.0, 8.0, usual, 18.0, TextStyle::new(16.0, 500.0).lh(24.0)),
        }
    }
}

/// How a control is painted: at rest, and what changes under the pointer or while it is on.
struct Paint {
    fill: Color,
    on: Color,
    edge: Color,
    edge_on: Color,
    ink: Color,
    ink_on: Color,
    sign: Color,
}

impl Paint {
    fn of(kind: Kind, t: &Tokens, dark: bool) -> Self {
        let clear = Color::TRANSPARENT;
        let share = |c: Color, share: f32| c.alpha(c.a * share);
        let plain = |ink: Color, ink_on: Color, sign: Color, on: Color| Paint {
            fill: clear,
            on,
            edge: clear,
            edge_on: clear,
            ink,
            ink_on,
            sign,
        };
        let strong = |fill: Color, ink: Color| Paint {
            fill,
            on: share(fill, 0.90),
            edge: fill,
            edge_on: fill,
            ink,
            ink_on: ink,
            sign: ink,
        };
        let (ground, ground_on) = if dark {
            (share(t.input, 0.32), share(t.input, 0.64))
        } else {
            (t.popover, share(t.accent, 0.50))
        };
        match kind {
            Kind::Main => strong(t.primary, t.primary_foreground),
            Kind::Destructive => strong(t.destructive, Color::WHITE),
            Kind::Outline => Paint {
                fill: ground,
                on: ground_on,
                edge: t.input,
                edge_on: t.input,
                ink: t.foreground,
                ink_on: t.foreground,
                sign: t.muted_foreground,
            },
            Kind::DestructiveOutline => Paint {
                fill: ground,
                on: share(t.destructive, 0.04),
                edge: t.input,
                edge_on: share(t.destructive, 0.32),
                ink: t.destructive_foreground,
                ink_on: t.destructive_foreground,
                sign: t.destructive_foreground,
            },
            Kind::WarningOutline => Paint {
                fill: t.warning_surface,
                on: share(t.warning, if dark { 0.24 } else { 0.16 }),
                edge: share(t.warning, 0.32),
                edge_on: share(t.warning, 0.40),
                ink: t.warning_foreground,
                ink_on: t.warning_foreground,
                sign: t.warning_foreground,
            },
            Kind::Secondary => Paint {
                fill: t.secondary,
                on: share(t.secondary, 0.90),
                edge: clear,
                edge_on: clear,
                ink: t.secondary_foreground,
                ink_on: t.secondary_foreground,
                sign: t.secondary_foreground,
            },
            Kind::Ghost => plain(t.foreground, t.foreground, t.muted_foreground, t.accent),
            Kind::GhostMuted => plain(t.muted_foreground, t.foreground, t.muted_foreground, t.accent),
            Kind::GhostDestructive => plain(t.muted_foreground, t.destructive, t.muted_foreground, t.accent),
            Kind::GhostWarning => {
                let rest = share(t.warning_foreground, 0.64);
                plain(rest, t.warning_foreground, rest, share(t.warning, 0.24))
            }
            Kind::Glass => Paint {
                fill: share(t.background, 0.80),
                on: share(t.background, 0.80),
                edge: share(t.border, 0.60),
                edge_on: t.border,
                ink: t.foreground,
                ink_on: t.foreground,
                sign: t.muted_foreground,
            },
            Kind::Link => plain(t.foreground, t.foreground, t.foreground, clear),
        }
    }
}

/// A button as it is described; [`Button::build`] draws it.
#[must_use]
pub struct Button<'a> {
    words: Option<&'a str>,
    /// What it does, for whoever cannot see it, and what stands beside a button without words.
    said: &'a str,
    kind: Kind,
    size: Size,
    glyph: Option<&'static Icon>,
    /// A picture behind the words, such as the arrow of a button that opens a menu.
    after: Option<&'static Icon>,
    /// What stands before the words in place of a picture.
    before: Option<El>,
    /// The key that does the same.
    cap: Option<&'a str>,
    enabled: bool,
    on: bool,
    round: bool,
    help: Option<&'a str>,
    ink: Option<Color>,
    sign: Option<f32>,
}

impl<'a> Button<'a> {
    pub fn new(words: &'a str) -> Self {
        Self {
            words: Some(words),
            said: words,
            kind: Kind::Outline,
            size: Size::Usual,
            glyph: None,
            after: None,
            before: None,
            cap: None,
            enabled: true,
            on: false,
            round: false,
            help: None,
            ink: None,
            sign: None,
        }
    }

    /// One with only a picture on it, which says what it does when the pointer rests on it.
    pub fn sign(glyph: &'static Icon, said: &'a str) -> Self {
        Self {
            words: None,
            glyph: Some(glyph),
            kind: Kind::Ghost,
            size: Size::Sm,
            help: Some(said),
            ..Self::new(said)
        }
    }

    pub fn kind(mut self, kind: Kind) -> Self {
        self.kind = kind;
        self
    }

    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    pub fn glyph(mut self, glyph: &'static Icon) -> Self {
        self.glyph = Some(glyph);
        self
    }

    pub fn after(mut self, glyph: &'static Icon) -> Self {
        self.after = Some(glyph);
        self
    }

    pub fn before(mut self, before: El) -> Self {
        self.before = Some(before);
        self
    }

    pub fn cap(mut self, key: &'a str) -> Self {
        self.cap = Some(key);
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Whether it is pressed in, or what it opens is open.
    pub fn on(mut self, on: bool) -> Self {
        self.on = on;
        self
    }

    /// With round ends.
    pub fn round(mut self) -> Self {
        self.round = true;
        self
    }

    pub fn help(mut self, help: &'a str) -> Self {
        self.help = Some(help);
        self
    }

    pub fn said(mut self, said: &'a str) -> Self {
        self.said = said;
        self
    }

    /// Another colour for the picture, as for a state.
    pub fn ink(mut self, ink: Color) -> Self {
        self.ink = Some(ink);
        self
    }

    /// How big the picture is, where it is to be quieter than usual.
    pub fn sign_size(mut self, side: f32) -> Self {
        self.sign = Some(side);
        self
    }

    /// Without a press, for whoever wraps it in something that opens.
    pub fn face(self, look: &Look) -> El {
        let theme = &look.theme;
        let paint = Paint::of(self.kind, &theme.t, theme.dark);
        let (padding, gap, radius, side, style) = self.size.measures();
        let side = self.sign.unwrap_or(side);
        let radius = if self.round || self.kind == Kind::Glass { self.size.height() / 2.0 } else { radius };
        let (fill, edge, ink, sign) = if self.on {
            let sign = if paint.sign == paint.ink { paint.ink_on } else { paint.sign };
            (paint.on, paint.edge_on, paint.ink_on, sign)
        } else {
            (paint.fill, paint.edge, paint.ink, paint.sign)
        };
        let sign = self.ink.unwrap_or(sign);
        let picture = |glyph: &'static Icon, key: &str, side: f32| {
            let drawn = icon(glyph, side).key(key.to_owned()).color(sign).a11y_hidden();
            // The ghosts that get their colour under the pointer give it to the picture too.
            let own = paint.ink == paint.ink_on || self.ink.is_some();
            if own { drawn } else { drawn.group_color(paint.ink_on) }
        };
        // Beside words a picture reaches two points into the space around it on either side.
        let beside = |glyph: &'static Icon, key: &str, side: f32| {
            row()
                .key(key.to_owned())
                .size(side - 4.0, side)
                .child(picture(glyph, "sign", side).absolute(-2.0, 0.0))
        };
        let words = self.words.map(|words| {
            text(words.to_owned())
                .key("words")
                .font(style)
                .color(ink)
                .group_color(paint.ink_on)
                .truncate()
                .shrink()
                .a11y_hidden()
        });
        let bare = self.words.is_none();
        let front =
            self.glyph.map(|it| if bare { picture(it, "sign", side) } else { beside(it, "front", side) });
        let after = self.after.map(|it| beside(it, "after", 14.0));
        let high = self.size.height();
        let face = row()
            .h(high)
            .center()
            .gap(gap)
            .radius(radius)
            .fill(fill)
            .border(1.0, edge)
            .hover_group()
            .role("button")
            .label(self.said.to_owned())
            .children(self.before)
            .children(front)
            .children(words)
            .children(after)
            .children(self.cap.map(|it| keycaps(look, &[it.to_owned()]).key("cap").mr(-2.0).a11y_hidden()));
        let face = if bare { face.w(high) } else { face.px(padding) };
        let face = if self.kind == Kind::Main && !self.on { theme.strong(face) } else { face };
        let face = match self.kind {
            Kind::Main | Kind::Destructive if self.enabled && !self.on => {
                let light =
                    Shadow { y: 1.0, color: Color::WHITE.alpha(0.16), inset: true, ..Shadow::default() };
                let below = Shadow { y: 1.0, blur: 2.0, color: fill.alpha(0.24), ..Shadow::default() };
                face.box_shadow(light).box_shadow(below)
            }
            Kind::Outline | Kind::DestructiveOutline | Kind::WarningOutline if self.enabled && !self.on => {
                face.shadow(1.0, 2.0, Color::BLACK.alpha(0.05))
            }
            Kind::Glass => {
                let soft = Shadow { y: 1.0, blur: 3.0, color: Color::BLACK.alpha(0.10), ..Shadow::default() };
                face.backdrop_blur(if theme.dark { 16.0 } else { 12.0 }).box_shadow(soft)
            }
            _ => face,
        };
        let face = match self.help {
            Some(help) => face.help(help.to_owned()),
            None => face,
        };
        if !self.enabled {
            return face.opacity(0.64).disabled(true);
        }
        face.keeps_focus().cursor(Cursor::Pointer).hover_fill(paint.on).hover_border(paint.edge_on)
    }

    pub fn build<M>(self, look: &Look, on_press: impl IntoPressHandler<M>) -> El {
        let enabled = self.enabled;
        let face = self.face(look);
        if enabled { face.press_scale(0.97).on_press(on_press) } else { face }
    }
}

/// How a toggle looks that is either on or off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToggleKind {
    Plain,
    Pill,
    Outline,
}

/// Something that stays pressed. Its words or its picture say what is on.
pub fn toggle<M>(
    look: &Look,
    kind: ToggleKind,
    words: Option<&str>,
    glyph: Option<&'static Icon>,
    said: &str,
    on: bool,
    on_press: impl IntoPressHandler<M>,
) -> El {
    let theme = &look.theme;
    let t = &theme.t;
    let high = 32.0;
    let share = |c: Color, share: f32| c.alpha(c.a * share);
    let ink = if kind == ToggleKind::Pill && !on { t.muted_foreground } else { t.foreground };
    let fill = match (on, kind) {
        (true, ToggleKind::Outline) if theme.dark => t.input,
        (true, _) => share(t.input, 0.64),
        (false, ToggleKind::Outline) if theme.dark => share(t.input, 0.32),
        (false, ToggleKind::Outline) => t.background,
        (false, _) => Color::TRANSPARENT,
    };
    let style = if kind == ToggleKind::Pill { font::UI } else { font::UI_MEDIUM };
    let face = row()
        .h(high)
        .min_w(high)
        .px(if kind == ToggleKind::Pill { 12.0 } else { 8.0 })
        .gap(8.0)
        .center()
        .radius(if kind == ToggleKind::Pill { high / 2.0 } else { size::CONTROL_RADIUS })
        .fill(fill)
        .border(1.0, if kind == ToggleKind::Outline { t.input } else { Color::TRANSPARENT })
        .role("button")
        .label(said.to_owned())
        .a11y_selected(on)
        .cursor(Cursor::Pointer)
        .keeps_focus()
        .children(glyph.map(|it| icon(it, size::ICON).key("sign").color(ink.alpha(0.80)).a11y_hidden()))
        .children(words.map(|it| text(it.to_owned()).key("words").font(style).color(ink).a11y_hidden()));
    let face = if on { face } else { face.hover_fill(t.accent) };
    face.on_press(on_press)
}

/// A small one with only a picture, which says what a press does while the pointer rests on it.
pub fn sign_toggle<M>(
    look: &Look,
    glyph: &'static Icon,
    said: &str,
    on: bool,
    on_press: impl IntoPressHandler<M>,
) -> El {
    let t = &look.theme.t;
    let face = row()
        .size(28.0, 28.0)
        .center()
        .radius(size::CONTROL_RADIUS)
        .role("button")
        .label(said.to_owned())
        .help(said.to_owned())
        .a11y_selected(on)
        .cursor(Cursor::Pointer)
        .keeps_focus()
        .child(icon(glyph, 14.0).key("sign").color(t.foreground.alpha(0.80)).a11y_hidden());
    let face = if on { face.fill(t.accent) } else { face.hover_fill(t.accent) };
    face.on_press(on_press)
}

/// What a badge or an alert says about what it stands at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tone {
    Main,
    Destructive,
    Error,
    Info,
    Outline,
    Secondary,
    Success,
    Warning,
    /// The colour of a label, as an issue has it.
    Label(Color),
}

/// The words of a label in its colour, which can still be read. Mixed as CSS does it.
pub fn label_ink(look: &Look, color: Color) -> Color {
    let (share, words) = (if look.theme.dark { 0.45 } else { 0.30 }, look.theme.t.foreground);
    let mix = |a: f32, b: f32| {
        let (a, b) = (extended_srgb_encode(a), extended_srgb_encode(b));
        extended_srgb_decode(a + (b - a) * share)
    };
    Color { r: mix(words.r, color.r), g: mix(words.g, color.g), b: mix(words.b, color.b), a: 1.0 }
}

/// A word in a small box. `small` is for the sidebar and other narrow places.
pub fn badge(look: &Look, tone: Tone, words: &str, small: bool) -> El {
    let theme = &look.theme;
    let t = &theme.t;
    let tint = |c: Color| c.alpha(if theme.dark { 0.16 } else { 0.08 });
    let clear = Color::TRANSPARENT;
    let (fill, ink, edge) = match tone {
        Tone::Main => (t.primary, t.primary_foreground, clear),
        Tone::Destructive => (t.destructive, Color::WHITE, clear),
        Tone::Error => (tint(t.destructive), t.destructive_foreground, clear),
        Tone::Info => (tint(t.info), t.info_foreground, clear),
        Tone::Success => (tint(t.success), t.success_foreground, clear),
        Tone::Warning => (tint(t.warning), t.warning_foreground, clear),
        Tone::Secondary => (t.secondary, t.secondary_foreground, clear),
        Tone::Outline => {
            (if theme.dark { t.input.alpha(t.input.a * 0.32) } else { t.background }, t.foreground, t.input)
        }
        Tone::Label(color) => {
            (color.alpha(if theme.dark { 0.12 } else { 0.08 }), label_ink(look, color), clear)
        }
    };
    let (high, style) =
        if small { (16.0, TextStyle::new(10.0, 500.0).lh(10.0)) } else { (18.0, font::SMALL_MEDIUM) };
    row()
        .h(high)
        .min_w(high)
        .px(4.0)
        .gap(4.0)
        .center()
        .radius(size::SMALL_RADIUS)
        .fill(fill)
        .border(1.0, edge)
        .child(text(words.to_owned()).key("words").font(style).color(ink))
}

/// The ground of everything something is written into or chosen in.
pub fn well(look: &Look) -> El {
    row()
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .fill(ground(look))
        .border(1.0, look.theme.t.input)
        .box_shadow(Shadow { y: 1.0, blur: 2.0, color: Color::BLACK.alpha(0.05), ..Shadow::default() })
}

/// Only its colour, for what brings a shape of its own.
pub fn ground(look: &Look) -> Color {
    let t = &look.theme.t;
    if look.theme.dark { t.input.alpha(t.input.a * 0.32) } else { t.background }
}

/// The closed face of a list of choices: what is chosen, and an arrow.
pub fn field(look: &Look, words: &str, wide: f32, open: bool) -> El {
    field_after(look, None, words, wide, open)
}

/// The same behind a picture of what is chosen.
pub fn field_after(look: &Look, picture: Option<El>, words: &str, wide: f32, open: bool) -> El {
    let t = &look.theme.t;
    let arrow = t.muted_foreground.alpha(t.muted_foreground.a * 0.7);
    let face = well(look)
        .w(wide)
        .h(28.0)
        .px(9.0)
        .gap(6.0)
        .cursor(Cursor::Pointer)
        .focus_ring(2.0, 0.0, look.focus)
        .children(picture)
        .child(
            text(words.to_owned())
                .key("value")
                .font(font::UI)
                .color(t.foreground)
                .truncate()
                .grow(1.0)
                .min_w(0.0),
        )
        // Its strokes keep away from its own edge.
        .child(icon(&icons::CHEVRON_DOWN, 14.0).color(arrow).a11y_hidden().mr(-3.0));
    if open { face } else { face.hover(t.accent) }
}
