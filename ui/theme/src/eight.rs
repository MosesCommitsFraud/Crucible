//! Themes made of eight colours: what the contrast themes of a system bring, and the files of themes the user made
//! before a theme had a colour for every role.

use serde::{Deserialize, Serialize};

use crate::css::Tone;
use crate::palette::{BLACK, Rgb, WHITE, rgb};
use crate::roles::{Colors, Role};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Eight {
    pub frame: Rgb,
    pub card: Rgb,
    pub text: Rgb,
    pub muted: Rgb,
    /// The same on the frame.
    pub frame_muted: Rgb,
    pub line: Rgb,
    /// The main action and the writing on it.
    pub primary: Rgb,
    pub on_primary: Rgb,
}

impl Eight {
    /// The colours of a contrast theme of the system. It knows one ground and one colour to write with, so frame
    /// and card are the same and second lines are written like the first.
    pub fn forced(asks: &rune::SystemContrast) -> Self {
        let text = Rgb::of(asks.text);
        Self {
            frame: Rgb::of(asks.window),
            card: Rgb::of(asks.window),
            text,
            muted: text,
            frame_muted: text,
            line: Rgb::of(asks.button_text),
            primary: Rgb::of(asks.highlight),
            on_primary: Rgb::of(asks.highlight_text),
        }
    }

    /// Everything else follows from the eight.
    pub fn colors(&self, dark: bool) -> Colors {
        let ink = if dark { WHITE } else { BLACK };
        let veil = |share: f32| Tone { rgb: WHITE, alpha: (share * 255.0).round() as u8 };
        let card = |share: f32| Tone::from(self.card.under(ink, share));
        let either = |in_dark: Tone, in_light: Tone| if dark { in_dark } else { in_light };
        let plain = self.card.grey() == self.card && self.line.grey() == self.line;
        // A line as far from the card as the theme wants it. Where it can be, it is a veil of white, which also shows
        // on everything lighter than the card.
        let [ground, own] = [self.card, self.line].map(|it| f32::from(it.bytes()[0]));
        let line = if dark && plain && own > ground {
            veil((own - ground) / (255.0 - ground))
        } else {
            self.line.into()
        };
        let popover = if dark { self.card.under(WHITE, 0.0667) } else { WHITE };
        let signal = |own: u32| {
            // It also stands on a row that the pointer is on.
            Tone::from(rgb(own).legible(&[self.card, popover, popover.under(ink, 0.04)], self.text))
        };
        let tint = |own: u32| Tone { rgb: rgb(own), alpha: if dark { 41 } else { 20 } };
        let (text, muted) = (Tone::from(self.text), Tone::from(self.muted));
        let (primary, on_primary) = (Tone::from(self.primary), Tone::from(self.on_primary));
        let accent = either(veil(0.04), card(0.032));
        let input = either(veil(0.11), self.line.under(BLACK, 0.07).into());
        let quiet = either(veil(0.03), card(0.008));
        let row = |in_dark: f32, in_light: f32| {
            either(
                Tone { alpha: (in_dark * 255.0).round() as u8, ..text },
                self.frame.under(WHITE, in_light).into(),
            )
        };
        let toward = |share: f32| Tone::from(self.card.under(self.text, share));
        let (error, warning) = (if dark { 0xfb414a } else { 0xfb2c36 }, 0xfe9a00);
        let of = |role: Role| match role {
            Role::Canvas | Role::Chrome | Role::Toolbar | Role::TerminalBackground => self.card.into(),
            Role::Surface | Role::SurfaceOverlay | Role::ToolbarControl => popover.into(),
            Role::SurfaceRaised => either(popover.into(), self.card.into()),
            Role::Text
            | Role::ToolbarForeground
            | Role::ToolbarControlForeground
            | Role::SecondaryForeground
            | Role::AccentSurfaceForeground
            | Role::MessageForeground
            | Role::CodeForeground
            | Role::SidebarForeground
            | Role::TerminalForeground => text,
            Role::TextMuted
            | Role::MutedForeground
            | Role::Placeholder
            | Role::SecondaryLabel
            | Role::IconMuted => muted,
            Role::Border | Role::ToolbarBorder | Role::SidebarBorder => line,
            Role::Input => input,
            Role::Focus | Role::Accent | Role::Update | Role::MessageAction | Role::TerminalCursor => primary,
            Role::AccentForeground | Role::MessageActionForeground => on_primary,
            Role::MessageActionHover => self.primary.under(self.card, 0.10).into(),
            Role::Secondary | Role::Muted => quiet,
            Role::Error => rgb(error).into(),
            Role::ErrorForeground => signal(if dark { 0xff6467 } else { 0xc10007 }),
            Role::ErrorSurface => tint(error),
            Role::Warning => rgb(warning).into(),
            Role::WarningForeground => signal(if dark { 0xffb900 } else { 0xbb4d00 }),
            Role::WarningSurface => tint(warning),
            Role::UpdateForeground => self.primary.legible(&[self.card, popover], self.text).into(),
            Role::UpdateSurface => Tone { alpha: if dark { 41 } else { 20 }, ..primary },
            Role::AccentSurface | Role::ToolbarControlHover => accent,
            Role::MessageSurface => card(if dark { 0.1176 } else { 0.0675 }),
            Role::CodeBackground => self.card.under(popover, 0.9).into(),
            Role::SearchMatchBackground => rgb(if dark { 0x8c6c1f } else { 0xffde8b }).into(),
            Role::SearchMatchForeground => rgb(if dark { 0xf5f5f5 } else { 0x21180a }).into(),
            Role::SearchMatchActiveBackground => rgb(0xeea52b).into(),
            Role::SearchMatchActiveForeground => rgb(0x21180a).into(),
            Role::Sidebar => self.frame.into(),
            Role::SidebarMutedForeground => self.frame_muted.into(),
            Role::SidebarControlSurface => self.frame.under(ink, if dark { 0.039 } else { 0.024 }).into(),
            Role::SidebarRowHover => row(0.08, 0.4),
            Role::SidebarRowActive => row(0.11, 1.0),
            Role::SidebarRowSelected => row(0.07, 1.0),
            Role::TerminalSelection => self.card.under(self.primary, if dark { 0.35 } else { 0.18 }).into(),
            Role::TerminalScrollbar => toward(if dark { 0.13 } else { 0.18 }),
            Role::TerminalScrollbarHover => toward(if dark { 0.21 } else { 0.29 }),
        };
        let mut colors = Colors::opaque([0; Role::COUNT]);
        for role in Role::ALL {
            colors.set(role, of(role));
        }
        colors
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_theme_of_eight_colours_keeps_them() {
        let old = Eight {
            frame: rgb(0x21362b),
            card: rgb(0x1b2821),
            text: rgb(0xfffaff),
            muted: rgb(0xa7a9aa),
            frame_muted: rgb(0xbdbdbf),
            line: rgb(0x415f4f),
            primary: rgb(0x69d69a),
            on_primary: rgb(0x241523),
        };
        for dark in [true, false] {
            let made = old.colors(dark);
            for (role, own) in [
                (Role::Sidebar, old.frame),
                (Role::Canvas, old.card),
                (Role::Text, old.text),
                (Role::MutedForeground, old.muted),
                (Role::SidebarMutedForeground, old.frame_muted),
                (Role::Border, old.line),
                (Role::MessageAction, old.primary),
                (Role::MessageActionForeground, old.on_primary),
            ] {
                assert_eq!(made.get(role), own.into(), "{role:?}");
            }
        }
    }
}
