//! Makes a theme from the colours an extension of VS Code gives its window. What such a file leaves open, or what could
//! not be read here, follows from its ground and its accent. The rules are those of DevBench, see
//! THIRD_PARTY_NOTICES.md.

use crate::builtin::Named;
use crate::css::Tone;
use crate::oklch::Srgb;
use crate::palette::{BLACK, Rgb, WHITE, rgb};
use crate::roles::{Colors, Role};

/// What may be the accent, the best first.
const ACCENTS: [&str; 6] = [
    "focusBorder",
    "button.background",
    "textLink.foreground",
    "activityBarBadge.background",
    "progressBar.background",
    "badge.background",
];
/// The contrast from which on two surfaces are told apart.
const APART: f64 = 1.1;
const READ: f64 = 4.5;

fn apart(a: Rgb, b: Rgb) -> bool {
    Srgb::from(a).contrast(b.into()) >= APART
}

impl Colors {
    /// `named` gives the colours of the file by their names. Where the file does not say whether it is `dark`, its
    /// ground does. `None` if it has no ground.
    pub fn of_vscode(dark: Option<bool>, named: impl Fn(&str) -> Option<Tone>) -> Option<(bool, Self)> {
        let pick = |names: &[&str]| names.iter().find_map(|it| named(it));
        // Many are veils. What they are on is known here.
        let over = |ground: Rgb, names: &[&str]| pick(names).map(|it| it.on(ground));
        let canvas = pick(&["editor.background", "editorPane.background"])?.rgb;
        let ground = Srgb::from(canvas);
        let dark = dark.unwrap_or(ground.dark());
        let standard = Named::Crucible.colors(dark);

        let raised = over(canvas, &["editorWidget.background", "dropdown.background"]);
        let stands = |it: Rgb| apart(it, canvas) && raised.is_none_or(|raised| apart(it, raised));
        let own = ACCENTS.iter().filter_map(|it| named(it)).map(|it| (it.rgb, it.on(canvas)));
        let (strong, accent) = own.into_iter().find(|it| stands(it.1)).unwrap_or_else(|| {
            let usual = standard.get(Role::Accent).rgb;
            let accent = [usual, WHITE, BLACK].into_iter().find(|it| stands(*it)).unwrap_or(usual);
            (accent, accent)
        });
        let derived = Self::vivid(dark, canvas, ground.under(strong.into(), 0.2).rounded());

        let or = |role: Role, own: Option<Rgb>| own.unwrap_or(derived.get(role).rgb);
        let sidebar = or(Role::Sidebar, over(canvas, &["sideBar.background", "activityBar.background"]));
        let terminal =
            or(Role::TerminalBackground, over(canvas, &["terminal.background", "panel.background"]));
        let raised = or(Role::SurfaceRaised, raised);
        // The checked state of a switch is this one, and the unchecked has to differ from it.
        let action = over(canvas, &["button.background"])
            .filter(|it| apart(*it, canvas) && apart(*it, raised))
            .unwrap_or(accent);
        let input = {
            let fits = |it: &Rgb| apart(*it, canvas) && apart(*it, action);
            let own = ["input.background", "input.border"].iter().filter_map(|it| over(canvas, &[it]));
            let usual = [
                derived.get(Role::Input).rgb,
                derived.get(Role::SurfaceRaised).rgb,
                standard.get(Role::Input).rgb,
                BLACK,
                WHITE,
            ];
            own.into_iter().chain(usual).find(fits).unwrap_or(rgb(0x808080))
        };
        let found = or(Role::SearchMatchBackground, over(canvas, &["editor.findMatchHighlightBackground"]));
        let found_now = or(Role::SearchMatchActiveBackground, over(canvas, &["editor.findMatchBackground"]));

        // Its own ink if that can be read, or the one that follows, or black or white.
        let ink = |role: Role, on: Rgb, names: &[&str]| {
            let ground = Srgb::from(on);
            let reads = |it: &Rgb| ground.contrast((*it).into()) >= READ;
            let own = over(on, names).filter(reads);
            let ink = own.or(Some(derived.get(role).rgb).filter(reads));
            (role, ink.unwrap_or(if ground.dark() { WHITE } else { BLACK }))
        };
        // These fill buttons too. A dim one is made lighter and keeps its hue; one that cannot be seen has none.
        let signal = |role: Role, names: &[&str]| {
            let base = or(role, over(canvas, names).filter(|it| apart(*it, canvas)));
            (role, Srgb::from(base).lch().readable(ground, READ, ground.dark()).rgb().rounded())
        };
        let plain = |role: Role, on: Rgb, names: &[&str]| (role, or(role, over(on, names)));

        let text = ["editor.foreground", "foreground"];
        let set = [
            (Role::Canvas, canvas),
            ink(Role::Text, canvas, &text),
            ink(Role::TextMuted, canvas, &["descriptionForeground", "disabledForeground"]),
            plain(Role::Surface, canvas, &["editorWidget.background"]),
            (Role::SurfaceRaised, raised),
            plain(
                Role::SurfaceOverlay,
                canvas,
                &["menu.background", "quickInput.background", "dropdown.background"],
            ),
            plain(Role::Border, canvas, &["panel.border", "editorGroup.border", "contrastBorder"]),
            (Role::Input, input),
            ink(Role::Placeholder, raised, &["input.placeholderForeground"]),
            signal(Role::Error, &["editorError.foreground", "errorForeground"]),
            signal(Role::Warning, &["editorWarning.foreground"]),
            plain(Role::AccentSurface, canvas, &["list.activeSelectionBackground", "list.hoverBackground"]),
            plain(Role::CodeBackground, canvas, &["textCodeBlock.background"]),
            (Role::SearchMatchBackground, found),
            ink(
                Role::SearchMatchForeground,
                found,
                &["editor.findMatchHighlightForeground", text[0], text[1]],
            ),
            (Role::SearchMatchActiveBackground, found_now),
            ink(
                Role::SearchMatchActiveForeground,
                found_now,
                &["editor.findMatchForeground", text[0], text[1]],
            ),
            (Role::Sidebar, sidebar),
            ink(Role::SidebarForeground, sidebar, &["sideBar.foreground"]),
            plain(Role::SidebarBorder, sidebar, &["sideBar.border"]),
            plain(Role::SidebarRowHover, sidebar, &["list.hoverBackground"]),
            plain(
                Role::SidebarRowActive,
                sidebar,
                &["list.inactiveSelectionBackground", "list.hoverBackground"],
            ),
            plain(Role::SidebarRowSelected, sidebar, &["list.activeSelectionBackground"]),
            (Role::TerminalBackground, terminal),
            ink(Role::TerminalForeground, terminal, &["terminal.foreground"]),
            plain(Role::TerminalCursor, terminal, &["terminalCursor.foreground", "editorCursor.foreground"]),
            plain(
                Role::TerminalSelection,
                terminal,
                &["terminal.selectionBackground", "editor.selectionBackground"],
            ),
            plain(Role::TerminalScrollbar, terminal, &["scrollbarSlider.background"]),
            (Role::Accent, accent),
            (Role::Focus, accent),
            ink(Role::AccentForeground, accent, &["button.foreground"]),
            (Role::MessageAction, action),
            ink(Role::MessageActionForeground, action, &["button.foreground"]),
        ];
        Some((dark, derived.with(set.map(|(role, it)| (role, it.into())))))
    }
}

/// As such files write a colour: hex digits, or in the space of a screen with stronger colours.
pub fn vscode_tone(code: &str) -> Option<Tone> {
    let code = code.trim();
    match code.strip_prefix('#').unwrap_or(code) {
        it if it.starts_with("color(") => it.parse().ok(),
        digits => format!("#{digits}").parse().ok(),
    }
}

#[cfg(test)]
mod tests;
