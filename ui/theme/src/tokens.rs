//! What each colour of the interface is for. The names and the values of the default theme are those of T3 Code,
//! see THIRD_PARTY_NOTICES.md. Some are translucent and have to stay so: they lie on more than one ground.

use rune::Color;

use crate::palette::{BLACK, Colors, Rgb, WHITE, rgb};

/// The colours of one theme in its light or dark version.
#[derive(Clone, Copy, Debug)]
pub struct Tokens {
    /// The window below everything, and what is written on it.
    pub background: Color,
    pub foreground: Color,
    pub card: Color,
    /// Menus, dialogs and everything else that opens above the window.
    pub popover: Color,
    pub primary: Color,
    pub primary_foreground: Color,
    pub secondary: Color,
    pub secondary_foreground: Color,
    pub muted: Color,
    pub muted_foreground: Color,
    /// What is said about something, below its name.
    pub secondary_label: Color,
    /// What the pointer is on.
    pub accent: Color,
    /// Behind a message of the user.
    pub message: Color,
    /// What the agent writes: a little quieter than the text around it.
    pub prose: Color,
    /// A file or a folder that is named in a text.
    pub mention: Color,
    /// Around the field where messages are written.
    pub composer_edge: Color,
    pub border: Color,
    pub input: Color,
    pub ring: Color,
    pub destructive: Color,
    pub destructive_foreground: Color,
    pub destructive_surface: Color,
    pub info: Color,
    pub info_foreground: Color,
    pub success: Color,
    pub success_foreground: Color,
    pub warning: Color,
    pub warning_foreground: Color,
    pub warning_surface: Color,
    /// A question for the user, apart from a permission.
    pub question_foreground: Color,
    pub code: Color,
    pub sidebar: Color,
    pub sidebar_foreground: Color,
    pub sidebar_muted: Color,
    pub sidebar_accent: Color,
    pub sidebar_control: Color,
    pub sidebar_border: Color,
    pub sidebar_input: Color,
    pub row_hover: Color,
    pub row_active: Color,
    pub row_selected: Color,
    pub scrollbar: Color,
    pub scrollbar_hover: Color,
    /// Dims the window behind a dialog.
    pub backdrop: Color,
}

impl Tokens {
    /// All of them follow from the colours a theme is made of, so that a theme of the user's own needs no more. For
    /// the default theme they come out as they were designed.
    pub fn of(p: &Colors, dark: bool) -> Self {
        let text = p.text.color();
        let white = Color::WHITE;
        let ink = if dark { WHITE } else { BLACK };
        let plain = p.card.grey() == p.card && p.line.grey() == p.line;
        // A line as far from the card as the theme wants it. Where it can be, it is a veil of white, which also shows
        // on everything lighter than the card.
        let [card, own] = [p.card, p.line].map(|it| f32::from(it.bytes()[0]));
        let line = if dark && plain && own > card {
            white.alpha((own - card) / (255.0 - card))
        } else {
            p.line.color()
        };
        let popover = if dark { p.card.under(WHITE, 0.0667) } else { p.card.under(WHITE, 1.0) };
        let signal = |dark_one: u32, light_one: u32| {
            let own: Rgb = rgb(if dark { dark_one } else { light_one });
            // It also stands on a row that the pointer is on.
            own.legible(&[p.card, popover, popover.under(ink, 0.04)], p.text).color()
        };
        let flat = |dark_one: u32, light_one: u32| rgb(if dark { dark_one } else { light_one }).color();
        let destructive = flat(0xfb414a, 0xfb2c36);
        let warning = flat(0xfe9a00, 0xfe9a00);
        Self {
            background: p.card.color(),
            foreground: text,
            card: popover.color(),
            popover: popover.color(),
            primary: p.primary.color(),
            primary_foreground: p.on_primary.color(),
            secondary: if dark { white.alpha(0.03) } else { p.card.under(ink, 0.008).color() },
            secondary_foreground: if dark { text } else { p.text.under(WHITE, 0.065).color() },
            muted: if dark { white.alpha(0.03) } else { p.card.under(ink, 0.008).color() },
            muted_foreground: p.muted.color(),
            secondary_label: if dark { p.muted.under(p.card, 0.112).color() } else { p.muted.color() },
            accent: if dark { white.alpha(0.04) } else { p.card.under(ink, 0.032).color() },
            prose: text.alpha(0.9),
            mention: signal(0x0d9ab4, 0x006d80),
            composer_edge: if dark { white.alpha(0.05) } else { BLACK.color().alpha(0.08) },
            message: p.card.under(ink, if dark { 0.1176 } else { 0.0675 }).color(),
            border: line,
            input: if dark { white.alpha(0.11) } else { p.line.under(BLACK, 0.07).color() },
            ring: p.primary.color(),
            destructive,
            destructive_foreground: signal(0xff6467, 0xc10007),
            destructive_surface: destructive.alpha(if dark { 0.16 } else { 0.08 }),
            info: flat(0x2b7fff, 0x2b7fff),
            info_foreground: signal(0x51a2ff, 0x1447e6),
            success: flat(0x00bc7d, 0x00bc7d),
            success_foreground: signal(0x00d492, 0x007a55),
            warning,
            warning_foreground: signal(0xffb900, 0xbb4d00),
            warning_surface: warning.alpha(if dark { 0.16 } else { 0.08 }),
            question_foreground: signal(0xa3b3ff, 0x4f39f6),
            code: p.card.under(popover, 0.9).color(),
            sidebar: p.frame.color(),
            sidebar_foreground: if dark && plain { rgb(0xf1f3f7).color() } else { text },
            sidebar_muted: p.frame_muted.color(),
            sidebar_accent: p.frame.under(ink, if dark { 0.10 } else { 0.024 }).color(),
            sidebar_control: p.frame.under(ink, if dark { 0.039 } else { 0.024 }).color(),
            sidebar_border: line,
            sidebar_input: if dark { white.alpha(0.18) } else { p.line.under(BLACK, 0.07).color() },
            row_hover: if dark { text.alpha(0.08) } else { p.frame.under(WHITE, 0.4).color() },
            row_active: if dark { text.alpha(0.11) } else { p.frame.under(WHITE, 1.0).color() },
            row_selected: if dark { text.alpha(0.07) } else { p.frame.under(WHITE, 1.0).color() },
            scrollbar: if dark { white.alpha(0.36) } else { rgb(0xd9d9d9).color() },
            scrollbar_hover: if dark { white.alpha(0.45) } else { rgb(0xbfbfbf).color() },
            backdrop: p.card.color().alpha(if dark { 0.64 } else { 0.60 }),
        }
    }

    /// Everything that is only told apart by a shade gets the same edge: for contrast themes of the system.
    pub(crate) fn edged(mut self, text: Color, edge: Color) -> Self {
        (self.border, self.input, self.sidebar_border, self.sidebar_input) = (edge, edge, edge, edge);
        self.prose = text;
        (self.accent, self.row_hover) = (text.alpha(0.12), text.alpha(0.12));
        (self.message, self.row_active, self.row_selected) =
            (text.alpha(0.16), text.alpha(0.24), text.alpha(0.24));
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Named;

    /// The values the default theme was designed with. They are what every view is compared with.
    #[test]
    fn the_default_theme_comes_out_as_designed() {
        let near = |got: Color, want: u32, what: &str| {
            let (got, want) = (Rgb::of(got).bytes(), rgb(want).bytes());
            let off = got.iter().zip(want).map(|(a, b)| a.abs_diff(b)).max().unwrap_or(0);
            assert!(off <= 2, "{what}: {got:?} instead of {want:?}");
        };
        let dark = Tokens::of(Named::default().colors(true), true);
        for (what, got, want) in [
            ("background", dark.background, 0x000000),
            ("foreground", dark.foreground, 0xf5f5f5),
            ("card", dark.card, 0x111111),
            ("primary", dark.primary, 0x346bf1),
            ("muted", dark.muted_foreground, 0xa1a1a1),
            ("second label", dark.secondary_label, 0x8f8f8f),
            ("question", dark.question_foreground, 0xa3b3ff),
            ("message", dark.message, 0x1e1e1e),
            ("error", dark.destructive_foreground, 0xff6467),
            ("success", dark.success_foreground, 0x00d492),
            ("warning", dark.warning_foreground, 0xffb900),
            ("sidebar", dark.sidebar, 0x000000),
            ("sidebar control", dark.sidebar_control, 0x0a0a0a),
        ] {
            near(got, want, what);
        }
        assert!((dark.border.a - 0.08).abs() < 0.002 && dark.border.alpha(1.0) == Color::WHITE);
        let light = Tokens::of(Named::default().colors(false), false);
        for (what, got, want) in [
            ("background", light.background, 0xfcfcfc),
            ("foreground", light.foreground, 0x18181b),
            ("card", light.card, 0xffffff),
            ("primary", light.primary, 0x1b4ed8),
            ("secondary", light.secondary, 0xfafafa),
            ("muted", light.muted_foreground, 0x71717b),
            ("second label", light.secondary_label, 0x71717b),
            ("question", light.question_foreground, 0x4f39f6),
            ("accent", light.accent, 0xf4f4f5),
            ("message", light.message, 0xebebed),
            ("border", light.border, 0xe4e4e7),
            ("input", light.input, 0xd4d4d8),
            ("error", light.destructive_foreground, 0xc10007),
            ("success", light.success_foreground, 0x007a55),
            ("warning", light.warning_foreground, 0xbb4d00),
            ("sidebar", light.sidebar, 0xfafafa),
            ("row", light.row_active, 0xffffff),
        ] {
            near(got, want, what);
        }
    }
}
