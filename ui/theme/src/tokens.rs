//! What each colour of the interface is for. The names and the values of the default theme are those of T3 Code and
//! DevBench, see tools/licenses.toml. Some are translucent and have to stay so: they lie on more than one ground.

use rune::Color;

use crate::css::Tone;
use crate::palette::{BLACK, CLEAR, Rgb, WHITE, rgb};
use crate::roles::{Colors, Role};

macro_rules! tokens {
    ($(#[$about:meta])* pub struct Tokens { $($(#[$doc:meta])* pub $name:ident: Color,)* }) => {
        $(#[$about])*
        pub struct Tokens {
            $($(#[$doc])* pub $name: Color,)*
        }

        impl Tokens {
            /// Each of them, always in the same order.
            pub fn all(&self) -> Vec<Color> {
                vec![$(self.$name),*]
            }
        }
    };
}

tokens! {
    /// The colours of one theme in its light or dark version.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Tokens {
        /// The window below everything, and what is written on it.
        pub background: Color,
        pub foreground: Color,
        pub card: Color,
        /// Lies on a card and is told apart from it.
        pub surface_raised: Color,
        /// Menus, dialogs and everything else that opens above the window.
        pub popover: Color,
        /// The row above the chat, and the buttons in it.
        pub toolbar: Color,
        pub toolbar_foreground: Color,
        pub toolbar_border: Color,
        pub toolbar_control: Color,
        pub toolbar_control_foreground: Color,
        pub toolbar_control_hover: Color,
        pub primary: Color,
        pub primary_foreground: Color,
        pub primary_hover: Color,
        pub secondary: Color,
        pub secondary_foreground: Color,
        pub muted: Color,
        pub muted_foreground: Color,
        pub placeholder: Color,
        /// What is said about something, below its name.
        pub secondary_label: Color,
        pub icon_muted: Color,
        /// What the pointer is on.
        pub accent: Color,
        pub accent_foreground: Color,
        /// Behind a message of the user.
        pub message: Color,
        /// What the agent writes: a little quieter than the text around it.
        pub prose: Color,
        /// A file or a folder that is named in a text.
        pub mention: Color,
        /// A thread or a part of an answer that is named in a text.
        pub talk: Color,
        /// A skill, a model, a computer or a key that is named in a text.
        pub skill: Color,
        /// Where a message is written, which covers the window as much as the user wants.
        pub composer: Color,
        pub composer_edge: Color,
        pub message_foreground: Color,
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
        /// A new version of Crucible.
        pub update: Color,
        pub update_foreground: Color,
        pub update_surface: Color,
        pub code: Color,
        pub code_foreground: Color,
        /// What a search found, and the one of them it stands at.
        pub found: Color,
        pub found_foreground: Color,
        pub found_now: Color,
        pub found_now_foreground: Color,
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
        /// Behind a list of pages in a window of its own, and the page in it that is shown.
        pub nav: Color,
        pub nav_selected: Color,
        pub terminal: Color,
        pub terminal_foreground: Color,
        pub terminal_cursor: Color,
        pub terminal_selection: Color,
        pub terminal_scrollbar: Color,
        pub terminal_scrollbar_hover: Color,
        pub scrollbar: Color,
        pub scrollbar_hover: Color,
        /// Dims the window behind a dialog.
        pub backdrop: Color,
    }
}

/// What no theme changes.
struct Fixed {
    info: Rgb,
    info_foreground: Rgb,
    success: Rgb,
    success_foreground: Rgb,
    mention: Rgb,
    talk: Rgb,
    skill: Rgb,
    question_foreground: Rgb,
    scrollbar: Color,
    scrollbar_hover: Color,
    /// How much of the window a dialog covers.
    dim: f32,
}

impl Fixed {
    fn of(dark: bool) -> Self {
        let pick = |in_dark: u32, in_light: u32| rgb(if dark { in_dark } else { in_light });
        let bar = |in_dark: f32, in_light: u32| {
            if dark { Color::WHITE.alpha(in_dark) } else { Color::srgb(in_light) }
        };
        Self {
            info: rgb(0x2b7fff),
            info_foreground: pick(0x51a2ff, 0x1447e6),
            success: rgb(0x00bc7d),
            success_foreground: pick(0x00d492, 0x007a55),
            mention: pick(0x12a4bf, 0x006679),
            talk: pick(0xbdabfb, 0x6d3fd4),
            skill: pick(0xf5b078, 0x9c4a0a),
            question_foreground: pick(0xa3b3ff, 0x4f39f6),
            scrollbar: bar(0.36, 0xd9d9d9),
            scrollbar_hover: bar(0.45, 0xbfbfbf),
            dim: if dark { 0.64 } else { 0.60 },
        }
    }
}

impl Tokens {
    /// Which of [`Self::all`] come from one of the roles in this theme.
    pub fn from_roles(p: &Colors, dark: bool, roles: &[Role]) -> Vec<bool> {
        // As little another colour as can be, so that nothing chosen by how it can be read changes its side.
        let other = |it: Tone| Tone { rgb: it.rgb.bytes().map(|it| it ^ 1).into(), ..it };
        let changed = p.with(roles.iter().map(|it| (*it, other(p.get(*it)))));
        let (now, then) = (Self::of(p, dark).all(), Self::of(&changed, dark).all());
        now.iter().zip(&then).map(|(now, then)| now != then).collect()
    }

    /// Those of a theme with a colour for every role.
    pub fn of(p: &Colors, dark: bool) -> Self {
        let of = |role: Role| p.get(role).color();
        let fixed = Fixed::of(dark);
        let ink = if dark { WHITE } else { BLACK };
        let ground = p.get(Role::Canvas).rgb;
        let popover = p.get(Role::SurfaceOverlay).on(ground);
        // They also stand on a row that the pointer is on.
        let grounds = [ground, popover, popover.under(ink, 0.04)];
        let said = |it: Rgb| it.legible(&grounds, p.get(Role::Text).rgb).color();
        // In the dark the edge of a field on the window is enough for the composer.
        // One that is seen through stays so: solid, a veil of white would be a white line.
        let input = of(Role::Input);
        let edge = if dark && input.a < 1.0 {
            input.alpha(input.a * 0.5)
        } else if dark {
            of(Role::Canvas).mix(input, 0.3)
        } else {
            of(Role::ToolbarBorder)
        };
        Self {
            background: of(Role::Canvas),
            foreground: of(Role::Text),
            card: of(Role::Surface),
            surface_raised: of(Role::SurfaceRaised),
            popover: of(Role::SurfaceOverlay),
            toolbar: of(Role::Toolbar),
            toolbar_foreground: of(Role::ToolbarForeground),
            toolbar_border: of(Role::ToolbarBorder),
            toolbar_control: of(Role::ToolbarControl),
            toolbar_control_foreground: of(Role::ToolbarControlForeground),
            toolbar_control_hover: of(Role::ToolbarControlHover),
            primary: of(Role::MessageAction),
            primary_foreground: of(Role::MessageActionForeground),
            primary_hover: of(Role::MessageActionHover),
            secondary: of(Role::Secondary),
            secondary_foreground: of(Role::SecondaryForeground),
            muted: of(Role::Muted),
            muted_foreground: of(Role::MutedForeground),
            placeholder: of(Role::Placeholder),
            secondary_label: of(Role::SecondaryLabel),
            icon_muted: of(Role::IconMuted),
            accent: of(Role::AccentSurface),
            accent_foreground: of(Role::AccentSurfaceForeground),
            prose: of(Role::Text).alpha(0.9),
            mention: said(fixed.mention),
            talk: said(fixed.talk),
            skill: said(fixed.skill),
            composer: of(Role::SurfaceRaised),
            composer_edge: edge,
            message: of(Role::MessageSurface),
            message_foreground: of(Role::MessageForeground),
            border: of(Role::Border),
            input: of(Role::Input),
            ring: of(Role::Focus),
            destructive: of(Role::Error),
            destructive_foreground: of(Role::ErrorForeground),
            destructive_surface: of(Role::ErrorSurface),
            info: fixed.info.color(),
            info_foreground: said(fixed.info_foreground),
            success: fixed.success.color(),
            success_foreground: said(fixed.success_foreground),
            warning: of(Role::Warning),
            warning_foreground: of(Role::WarningForeground),
            warning_surface: of(Role::WarningSurface),
            question_foreground: said(fixed.question_foreground),
            update: of(Role::Update),
            update_foreground: of(Role::UpdateForeground),
            update_surface: of(Role::UpdateSurface),
            code: of(Role::CodeBackground),
            code_foreground: of(Role::CodeForeground),
            found: of(Role::SearchMatchBackground),
            found_foreground: of(Role::SearchMatchForeground),
            found_now: of(Role::SearchMatchActiveBackground),
            found_now_foreground: of(Role::SearchMatchActiveForeground),
            sidebar: of(Role::Sidebar),
            sidebar_foreground: of(Role::SidebarForeground),
            sidebar_muted: of(Role::SidebarMutedForeground),
            sidebar_accent: of(Role::AccentSurface),
            sidebar_control: of(Role::SidebarControlSurface),
            sidebar_border: of(Role::SidebarBorder),
            sidebar_input: of(Role::Input),
            row_hover: of(Role::SidebarRowHover),
            row_active: of(Role::SidebarRowActive),
            row_selected: of(Role::SidebarRowSelected),
            nav: of(Role::Sidebar),
            nav_selected: of(Role::SidebarRowSelected),
            terminal: of(Role::TerminalBackground),
            terminal_foreground: of(Role::TerminalForeground),
            terminal_cursor: of(Role::TerminalCursor),
            terminal_selection: of(Role::TerminalSelection),
            terminal_scrollbar: of(Role::TerminalScrollbar),
            terminal_scrollbar_hover: of(Role::TerminalScrollbarHover),
            scrollbar: fixed.scrollbar,
            scrollbar_hover: fixed.scrollbar_hover,
            backdrop: of(Role::Canvas).alpha(fixed.dim),
        }
    }

    /// Those of the default theme. Much of it is a veil of white in the dark.
    pub(crate) fn standard(dark: bool) -> Self {
        let white = Color::WHITE;
        let flat = |in_dark: u32, in_light: u32| Color::srgb(if dark { in_dark } else { in_light });
        let veil = |in_dark: f32, in_light: u32| {
            if dark { white.alpha(in_dark) } else { Color::srgb(in_light) }
        };
        let fixed = Fixed::of(dark);
        let (background, foreground) = (flat(0x000000, 0xfcfcfc), flat(0xf5f5f5, 0x18181b));
        let raised = flat(0x111111, 0xffffff);
        let muted_foreground = flat(0xa1a1a1, 0x71717b);
        let primary = flat(0x346bf1, 0x1b4ed8);
        let (border, input, accent) = (veil(0.08, 0xe4e4e7), veil(0.11, 0xd4d4d8), veil(0.04, 0xf4f4f5));
        let (destructive, warning) = (flat(0xfb414a, 0xfb2c36), flat(0xfe9a00, 0xfe9a00));
        let tint = |it: Color| it.alpha(if dark { 0.16 } else { 0.08 });
        let row = |in_dark: f32, in_light: u32| {
            if dark { foreground.alpha(in_dark) } else { Color::srgb(in_light) }
        };
        Self {
            background,
            foreground,
            card: raised,
            surface_raised: if dark { raised } else { white.alpha(0.20) },
            popover: raised,
            toolbar: background,
            toolbar_foreground: foreground,
            toolbar_border: border,
            toolbar_control: raised,
            toolbar_control_foreground: foreground,
            toolbar_control_hover: accent,
            primary,
            primary_foreground: white,
            primary_hover: flat(0x2f60d9, 0x325fdc),
            secondary: veil(0.03, 0xfafafa),
            secondary_foreground: flat(0xf5f5f5, 0x27272a),
            muted: veil(0.03, 0xfafafa),
            muted_foreground,
            placeholder: muted_foreground,
            secondary_label: flat(0x8f8f8f, 0x71717b),
            icon_muted: muted_foreground,
            accent,
            accent_foreground: foreground,
            prose: foreground.alpha(0.9),
            mention: fixed.mention.color(),
            talk: fixed.talk.color(),
            skill: fixed.skill.color(),
            composer: raised,
            composer_edge: if dark { white.alpha(0.05) } else { Color::BLACK.alpha(0.08) },
            message: flat(0x1e1e1e, 0xebebed),
            message_foreground: foreground,
            border,
            input,
            ring: primary,
            destructive,
            destructive_foreground: flat(0xff6467, 0xc10007),
            destructive_surface: tint(destructive),
            info: fixed.info.color(),
            info_foreground: fixed.info_foreground.color(),
            success: fixed.success.color(),
            success_foreground: fixed.success_foreground.color(),
            warning,
            warning_foreground: flat(0xffb900, 0xbb4d00),
            warning_surface: tint(warning),
            question_foreground: fixed.question_foreground.color(),
            update: primary,
            update_foreground: flat(0x51a2ff, 0x1b4ed8),
            update_surface: tint(primary),
            code: flat(0x0f0f0f, 0xffffff),
            code_foreground: foreground,
            found: flat(0x8c6c1f, 0xffde8b),
            found_foreground: flat(0xf5f5f5, 0x21180a),
            found_now: flat(0xeea52b, 0xeea52b),
            found_now_foreground: flat(0x21180a, 0x21180a),
            sidebar: flat(0x000000, 0xfafafa),
            sidebar_foreground: flat(0xf1f3f7, 0x18181b),
            sidebar_muted: flat(0xa3a3a3, 0x71717b),
            sidebar_accent: flat(0x191a1d, 0xf4f4f5),
            sidebar_control: flat(0x0a0a0a, 0xf4f4f5),
            sidebar_border: border,
            sidebar_input: veil(0.18, 0xd4d4d8),
            row_hover: row(0.08, 0xfcfcfc),
            row_active: row(0.11, 0xffffff),
            row_selected: row(0.07, 0xffffff),
            nav: flat(0x111111, 0xfafafa),
            nav_selected: veil(0.03, 0xffffff),
            terminal: background,
            terminal_foreground: foreground,
            terminal_cursor: flat(0xb4cbff, 0x26384e),
            terminal_selection: flat(0xb4cbff, 0x253f63).alpha(if dark { 0.25 } else { 0.20 }),
            terminal_scrollbar: if dark { white.alpha(0.10) } else { Color::BLACK.alpha(0.15) },
            terminal_scrollbar_hover: if dark { white.alpha(0.18) } else { Color::BLACK.alpha(0.25) },
            scrollbar: fixed.scrollbar,
            scrollbar_hover: fixed.scrollbar_hover,
            backdrop: background.alpha(fixed.dim),
        }
    }

    /// Every ink with what it stands on.
    fn inks(&mut self) -> [(&mut Color, Color); 12] {
        let (ground, toolbar, sidebar) = (self.background, self.toolbar, self.sidebar);
        let over = |veil: Color| Tone::of(veil).on(Rgb::of(ground)).color();
        let (control, second) = (over(self.toolbar_control), over(self.secondary));
        let (accent, message) = (over(self.accent), over(self.message));
        [
            (&mut self.foreground, ground),
            (&mut self.muted_foreground, ground),
            (&mut self.placeholder, ground),
            (&mut self.secondary_label, ground),
            (&mut self.icon_muted, ground),
            (&mut self.toolbar_foreground, toolbar),
            (&mut self.toolbar_control_foreground, control),
            (&mut self.secondary_foreground, second),
            (&mut self.accent_foreground, accent),
            (&mut self.message_foreground, message),
            (&mut self.sidebar_foreground, sidebar),
            (&mut self.sidebar_muted, sidebar),
        ]
    }

    /// Every edge with the ink beside it, and what the pointer is on, which is told apart like an edge.
    fn edges(&mut self) -> [(&mut Color, Color); 7] {
        let (text, toolbar, sidebar) = (self.foreground, self.toolbar_foreground, self.sidebar_foreground);
        [
            (&mut self.border, text),
            (&mut self.input, text),
            (&mut self.accent, text),
            (&mut self.toolbar_border, toolbar),
            (&mut self.sidebar_border, sidebar),
            (&mut self.sidebar_input, sidebar),
            (&mut self.sidebar_accent, sidebar),
        ]
    }

    /// As much contrast as the user wants, in percent: below 100 inks and edges come closer to their ground, above
    /// it they go on to white or black.
    pub fn contrasted(mut self, dark: bool, percent: u16) -> Self {
        if percent == 100 {
            return self;
        }
        let base = f32::from(percent.min(100)) / 100.0;
        let boost = f32::from(percent.max(100) - 100) / 100.0;
        let target = if dark { Color::WHITE } else { Color::BLACK };
        for (edge, ink) in self.edges() {
            *edge = toward(edge.alpha(edge.a * base), ink, boost / 4.0);
        }
        // Prose, and rows in the dark, are veils of the text.
        let was = self.foreground;
        for (ink, ground) in self.inks() {
            *ink = between(between(ground, *ink, base), target, boost);
        }
        let now = self.foreground;
        for veil in [&mut self.prose, &mut self.row_hover, &mut self.row_active, &mut self.row_selected] {
            if veil.a < 1.0 && Rgb::of(veil.alpha(1.0)) == Rgb::of(was) {
                *veil = now.alpha(veil.a);
            }
        }
        self
    }

    /// For a system that asks for more contrast: second lines halfway to the text and then as far as it takes, and
    /// edges a third of the way, so that they are seen as such.
    pub fn clearer(mut self) -> Self {
        let (text, sidebar) = (self.foreground, self.sidebar_foreground);
        let ground = self.background;
        let grounds = [ground, Tone::of(self.popover).on(Rgb::of(ground)).color(), self.card];
        let halfway = |ink: Color, text: Color, grounds: &[Color]| {
            rune_kit::legible_on_all(between(ink, text, 0.5), grounds, CLEAR)
        };
        for ink in [
            &mut self.muted_foreground,
            &mut self.placeholder,
            &mut self.secondary_label,
            &mut self.icon_muted,
        ] {
            *ink = halfway(*ink, text, &grounds);
        }
        self.sidebar_muted = halfway(self.sidebar_muted, sidebar, &[self.sidebar]);
        let accents = (self.accent, self.sidebar_accent);
        for (edge, ink) in self.edges() {
            *edge = toward(*edge, ink, 1.0 / 3.0);
        }
        (self.accent, self.sidebar_accent) = accents;
        self
    }

    /// Everything that is only told apart by a shade gets the same edge: for contrast themes of the system.
    pub(crate) fn edged(mut self, text: Color, edge: Color) -> Self {
        (self.border, self.input, self.sidebar_border, self.sidebar_input) = (edge, edge, edge, edge);
        self.toolbar_border = edge;
        (self.accent, self.row_hover) = (text.alpha(0.12), text.alpha(0.12));
        (self.message, self.row_active, self.row_selected) =
            (text.alpha(0.16), text.alpha(0.24), text.alpha(0.24));
        self.nav_selected = self.row_selected;
        self
    }
}

/// `share` of the way from one ink to the other, as the eye sees it.
fn between(from: Color, to: Color, share: f32) -> Color {
    if share == 0.0 {
        return from;
    }
    let (from, to) = (from.to_oklab(), to.to_oklab());
    Color::from_oklab(std::array::from_fn(|at| from[at] + (to[at] - from[at]) * share))
}

/// `share` of `ink` in a colour that may be a veil, which gets denser by it, mixed the way browsers do.
fn toward(veil: Color, ink: Color, share: f32) -> Color {
    let alpha = veil.a * (1.0 - share) + share;
    if share == 0.0 || alpha == 0.0 {
        return veil;
    }
    let [own, ink] = [veil.alpha(1.0), ink].map(Rgb::of);
    own.under(ink, share / alpha).color().alpha(alpha)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Named;

    /// A theme that begins as a copy of the default one has only opaque colours.
    #[test]
    fn the_opaque_colours_of_the_default_theme_come_close_to_its_veils() {
        for dark in [true, false] {
            let (own, opaque) = (Tokens::standard(dark), Tokens::of(Named::Crucible.colors(dark), dark));
            let near = |what: &str, own: Color, opaque: Color| {
                let own = Tone::of(own).on(Rgb::of(Tokens::standard(dark).background)).bytes();
                let off = own.iter().zip(Rgb::of(opaque).bytes()).map(|(a, b)| a.abs_diff(b)).max();
                assert!(off <= Some(16), "{what} dark: {dark}: {off:?}");
            };
            near("background", own.background, opaque.background);
            near("text", own.foreground, opaque.foreground);
            near("card", own.card, opaque.card);
            near("border", own.border, opaque.border);
            near("input", own.input, opaque.input);
            near("accent", own.accent, opaque.accent);
            near("main action", own.primary, opaque.primary);
            near("message", own.message, opaque.message);
            near("sidebar", own.sidebar, opaque.sidebar);
            near("code", own.code, opaque.code);
        }
    }

    #[test]
    fn contrast_goes_both_ways_and_leaves_the_grounds() {
        let ratio = |a: Color, b: Color| Rgb::of(a).contrast(Rgb::of(b));
        for named in Named::ALL {
            for dark in [true, false] {
                let plain = named.tokens(dark);
                assert_eq!(plain.contrasted(dark, 100), plain);
                let [weak, strong] = [50, 200].map(|it| plain.contrasted(dark, it));
                let reads = |t: &Tokens| ratio(t.muted_foreground, t.background);
                assert!(reads(&weak) < reads(&plain) && reads(&plain) < reads(&strong), "{named:?} {dark}");
                assert_eq!(Rgb::of(strong.foreground), if dark { WHITE } else { BLACK });
                assert_eq!((weak.background, strong.background), (plain.background, plain.background));
                assert!((weak.border.a - plain.border.a * 0.5).abs() < 0.001);
                let edge = |t: &Tokens| {
                    let ground = Rgb::of(t.background);
                    Tone::of(t.border).on(ground).contrast(ground)
                };
                assert!(edge(&weak) < edge(&plain) && edge(&plain) < edge(&strong), "{named:?} {dark}");
            }
        }
    }
}
