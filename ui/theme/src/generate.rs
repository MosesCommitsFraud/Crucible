//! Makes the colours of a theme from two of them, and keeps those that belong together in step when one is changed.
//! The rules are those of DevBench, see THIRD_PARTY_NOTICES.md.

use crate::builtin::Named;
use crate::css::Tone;
use crate::oklch::{Lch, Srgb};
use crate::palette::{BLACK, Rgb, WHITE, rgb};
use crate::roles::{Colors, Role};

/// The light and the dark ink that is written with on a strong colour.
const LIGHT: Rgb = rgb(0xfffaff);
const DARK: Rgb = rgb(0x241523);
/// The contrast of text that says something, a little above what WCAG asks for.
const SAID: f64 = 4.6;

/// The ink that can be read best on `ground`.
fn ink(ground: Srgb) -> Rgb {
    let better = |a: Rgb, b: Rgb| {
        let [on_a, on_b] = [a, b].map(|it| ground.contrast(it.into()));
        if on_a >= on_b { (a, on_a) } else { (b, on_b) }
    };
    match better(LIGHT, DARK) {
        (ink, reads) if reads >= 4.5 => ink,
        _ => better(WHITE, BLACK).0,
    }
}

/// As close to `ground` as `text` can come while it is told from it by `least`.
fn faint(ground: Srgb, text: Srgb, least: f64) -> Rgb {
    let (mut readable, mut low, mut high) = (text, 0.0, 1.0);
    for _ in 0..12 {
        let middle = (low + high) / 2.0;
        let tried = text.under(ground, middle);
        if tried.contrast(ground) >= least {
            (readable, low) = (tried, middle);
        } else {
            high = middle;
        }
    }
    readable.rounded()
}

/// Second writing, as strong as in the default theme.
fn second(ground: Srgb, text: Srgb) -> Rgb {
    faint(ground, text, if ground.dark() { 5.082 } else { 4.705 })
}

/// The signals of the default theme, readable on this canvas.
fn signals(canvas: Srgb) -> [(Role, Tone); 6] {
    let dark = canvas.dark();
    let [error, error_ink, warning, warning_ink] = if dark {
        [0xfb414a, 0xff6467, 0xfe9a00, 0xffb900]
    } else {
        [0xfb2c36, 0xc10007, 0xfe9a00, 0xbb4d00]
    }
    .map(|it| Srgb::from(rgb(it)));
    let surface = |signal: Srgb| canvas.under(signal, if dark { 0.16 } else { 0.08 });
    let said = |ink: Srgb, signal: Srgb| ink.lch().readable(surface(signal), SAID, dark).rgb();
    [
        (Role::Error, error),
        (Role::ErrorForeground, said(error_ink, error)),
        (Role::ErrorSurface, surface(error)),
        (Role::Warning, warning),
        (Role::WarningForeground, said(warning_ink, warning)),
        (Role::WarningSurface, surface(warning)),
    ]
    .map(|(role, it)| (role, it.rounded().into()))
}

impl Colors {
    /// A whole theme from the ground of the window and a colour that stands out from it.
    pub fn vivid(dark: bool, canvas: Rgb, accent: Rgb) -> Self {
        let (ground, strong) = (Srgb::from(canvas), Srgb::from(accent));
        let (from, tint) = (ground.lch(), strong.lch());
        let looks_dark = ground.dark();
        let pick = |in_dark: f64, in_light: f64| if looks_dark { in_dark } else { in_light };
        // A grey accent says nothing about the hue.
        let hue = if tint.c < 0.02 { from.h } else { tint.h };
        let soft = (tint.c * 0.22).clamp(0.008, 0.045);
        let surface =
            |away: f64, c: f64| Lch { l: (from.l + pick(away, -away)).clamp(0.05, 0.98), c, h: hue };
        // As colourful as the accent allows, up to a limit.
        let tinted = |away: f64, share: f64, most: f64| surface(away, (tint.c * share).min(most));
        let base = Lch { l: pick(0.95, 0.2), c: (tint.c * 0.25).min(0.035), h: hue };
        let text = base.readable(ground, 7.0, looks_dark).rgb();
        let on = |below: Lch| base.readable(below.rgb(), SAID, looks_dark).rgb().rounded();
        let action = Lch {
            l: (tint.l + pick(0.06, -0.02)).clamp(0.35, 0.85),
            c: (tint.c * 0.9).max(0.06),
            h: hue + 50.0,
        };
        let over = Lch { l: action.l + pick(0.06, -0.06), ..action };

        let raised = surface(0.05, soft);
        let secondary = tinted(pick(0.1, 0.06), 0.5, 0.09);
        let muted = tinted(pick(0.06, 0.04), 0.35, 0.06);
        let accented = tinted(pick(0.13, 0.08), 0.55, 0.11);
        let message = tinted(pick(0.16, 0.1), 0.6, 0.13);
        let update = tinted(pick(0.14, 0.09), 0.55, 0.12);
        let sidebar = surface(0.045, soft * 1.4);
        let found = tinted(0.22, 1.0, 0.12).rgb();
        let found_now = tinted(0.4, 1.0, 0.18).rgb();
        let weak = second(ground, text);
        let written = text.rounded();

        let surfaces = [
            (Role::ToolbarBorder, tinted(pick(0.14, 0.1), 0.4, 0.08)),
            (Role::ToolbarControl, surface(pick(0.09, 0.05), soft * 1.3)),
            (Role::ToolbarControlHover, surface(pick(0.14, 0.09), soft * 1.6)),
            (Role::Surface, surface(0.015, soft)),
            (Role::SurfaceRaised, raised),
            (Role::SurfaceOverlay, surface(0.075, soft)),
            (Role::Border, tinted(pick(0.16, 0.12), 0.35, 0.07)),
            (Role::Input, tinted(pick(0.21, 0.16), 0.4, 0.08)),
            (Role::Secondary, secondary),
            (Role::Muted, muted),
            (Role::UpdateSurface, update),
            (Role::AccentSurface, accented),
            (Role::MessageSurface, message),
            (Role::MessageAction, action),
            (Role::MessageActionHover, over),
            (Role::CodeBackground, surface(0.035, soft * 0.8)),
            (Role::Sidebar, sidebar),
            (Role::SidebarControlSurface, surface(pick(0.1, 0.07), soft * 1.5)),
            (Role::SidebarRowHover, tinted(pick(0.08, 0.06), 0.45, 0.08)),
            (Role::SidebarRowActive, tinted(pick(0.12, 0.09), 0.55, 0.1)),
            (Role::SidebarRowSelected, tinted(pick(0.14, 0.1), 0.6, 0.11)),
            (Role::SidebarBorder, tinted(pick(0.17, 0.12), 0.4, 0.08)),
            (Role::TerminalSelection, tinted(pick(0.18, 0.12), 0.55, 0.12)),
            (Role::TerminalScrollbar, surface(pick(0.22, 0.16), soft)),
            (Role::TerminalScrollbarHover, surface(pick(0.3, 0.22), soft)),
        ];
        let flat = [
            (Role::Canvas, canvas),
            (Role::Chrome, canvas),
            (Role::Toolbar, canvas),
            (Role::ToolbarForeground, written),
            (Role::ToolbarControlForeground, written),
            (Role::Text, written),
            (Role::TextMuted, weak),
            (Role::Focus, accent),
            (Role::Accent, accent),
            (Role::AccentForeground, ink(strong)),
            (Role::SecondaryForeground, on(secondary)),
            (Role::MutedForeground, faint(muted.rgb(), text, SAID)),
            (Role::Placeholder, faint(raised.rgb(), text, SAID)),
            (Role::SecondaryLabel, weak),
            (Role::IconMuted, weak),
            (Role::Update, accent),
            (Role::UpdateForeground, on(update)),
            (Role::AccentSurfaceForeground, on(accented)),
            (Role::MessageForeground, on(message)),
            (Role::MessageActionForeground, ink(action.rgb())),
            (Role::CodeForeground, written),
            (Role::SearchMatchBackground, found.rounded()),
            (Role::SearchMatchForeground, ink(found)),
            (Role::SearchMatchActiveBackground, found_now.rounded()),
            (Role::SearchMatchActiveForeground, ink(found_now)),
            (Role::SidebarForeground, on(sidebar)),
            (Role::SidebarMutedForeground, second(sidebar.rgb(), text)),
            (Role::TerminalBackground, canvas),
            (Role::TerminalForeground, written),
            (Role::TerminalCursor, accent),
        ];
        Named::Crucible
            .colors(dark)
            .with(signals(ground))
            .with(surfaces.map(|(role, it)| (role, it.rgb().rounded().into())))
            .with(flat.map(|(role, it)| (role, it.into())))
    }

    /// One colour changed, with those that follow from it: what is written on it, its hover, and the roles that are
    /// the same thing elsewhere.
    pub fn with_family(&self, role: Role, tone: Tone) -> Self {
        let canvas = Srgb::from(self.get(Role::Canvas).rgb);
        let seen = tone.seen(canvas);
        let (dark, seen_dark) = (canvas.dark(), seen.dark());
        let opaque = |it: Srgb| Tone::from(it.rounded());
        let all = |roles: &[Role]| roles.iter().map(|it| (*it, tone)).collect::<Vec<_>>();
        let on_it = Tone::from(ink(seen));
        let said =
            |ground: Srgb| opaque(Srgb::from(tone.rgb).lch().readable(ground, SAID, ground.dark()).rgb());
        let signal = || {
            let surface = canvas.under(seen, if dark { 0.16 } else { 0.08 });
            (said(surface), opaque(surface))
        };
        let and = |roles: &[Role], more: Vec<(Role, Tone)>| self.with(all(roles)).with(more);
        match role {
            Role::Canvas => and(&[role, Role::Chrome, Role::Toolbar], vec![]),
            Role::Text => and(&[role, Role::ToolbarForeground, Role::ToolbarControlForeground], vec![]),
            Role::MutedForeground => and(
                &[
                    role,
                    Role::TextMuted,
                    Role::Placeholder,
                    Role::SecondaryLabel,
                    Role::IconMuted,
                    Role::SidebarMutedForeground,
                ],
                vec![],
            ),
            Role::Border => and(&[role, Role::ToolbarBorder, Role::SidebarBorder], vec![]),
            Role::Secondary => {
                and(&[role, Role::Muted, Role::ToolbarControl], vec![(Role::SecondaryForeground, on_it)])
            }
            Role::AccentSurface => {
                and(&[role, Role::ToolbarControlHover], vec![(Role::AccentSurfaceForeground, on_it)])
            }
            Role::Accent => {
                let surface = canvas.under(seen, if dark { 0.32 } else { 0.16 });
                and(
                    &[role, Role::Focus, Role::Update, Role::TerminalCursor],
                    vec![
                        (Role::AccentForeground, on_it),
                        (Role::UpdateForeground, said(surface)),
                        (Role::UpdateSurface, opaque(surface)),
                    ],
                )
            }
            Role::MessageAction => {
                // Away from what is written on it.
                let away = if [LIGHT, WHITE].contains(&on_it.rgb) { BLACK } else { WHITE };
                let over = Srgb::from(tone.rgb).under(away.into(), 0.12).rounded();
                and(
                    &[role],
                    vec![
                        (Role::MessageActionForeground, on_it),
                        (Role::MessageActionHover, Tone { rgb: over, ..tone }),
                    ],
                )
            }
            Role::MessageSurface => and(&[role], vec![(Role::MessageForeground, on_it)]),
            Role::SearchMatchBackground => {
                and(&[], vec![(role, opaque(seen)), (Role::SearchMatchForeground, on_it)])
            }
            Role::SearchMatchActiveBackground => {
                and(&[], vec![(role, opaque(seen)), (Role::SearchMatchActiveForeground, on_it)])
            }
            Role::CodeBackground => and(&[role], vec![(Role::CodeForeground, on_it)]),
            Role::Sidebar => and(&[role], vec![(Role::SidebarForeground, on_it)]),
            Role::SidebarRowSelected => {
                let sidebar = Srgb::from(self.get(Role::Sidebar).rgb);
                let toward = |share| opaque(sidebar.under(tone.seen(sidebar), share));
                and(
                    &[role],
                    vec![(Role::SidebarRowHover, toward(0.5)), (Role::SidebarRowActive, toward(0.8))],
                )
            }
            Role::TerminalBackground => {
                let accent = Srgb::from(self.get(Role::Accent).rgb);
                let pick = |in_dark, in_light| if seen_dark { in_dark } else { in_light };
                let toward = |ink: Srgb, share| opaque(seen.under(ink, share));
                let written = Srgb::from(on_it.rgb);
                and(
                    &[role],
                    vec![
                        (Role::TerminalForeground, on_it),
                        (Role::TerminalSelection, toward(accent, pick(0.35, 0.18))),
                        (Role::TerminalScrollbar, toward(written, pick(0.42, 0.22))),
                        (Role::TerminalScrollbarHover, toward(written, pick(0.55, 0.32))),
                    ],
                )
            }
            Role::Error => {
                let (said, surface) = signal();
                and(&[role], vec![(Role::ErrorForeground, said), (Role::ErrorSurface, surface)])
            }
            Role::Warning => {
                let (said, surface) = signal();
                and(&[role], vec![(Role::WarningForeground, said), (Role::WarningSurface, surface)])
            }
            _ => and(&[role], vec![]),
        }
    }
}

impl Role {
    /// This one and what follows from it.
    pub fn family(self) -> impl Iterator<Item = Self> {
        let before = Colors::opaque([0x01_02_03; Self::COUNT]);
        let after = before.with_family(self, rgb(0xfe_dc_ba).into());
        Self::ALL.into_iter().filter(move |it| after.get(*it) != before.get(*it))
    }
}

#[cfg(test)]
mod tests;
