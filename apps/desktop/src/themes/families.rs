//! The colours that can be set one by one. Each stands for all that follow from it.

use crucible_kit::Texts;
use crucible_theme::Role;

/// What colours are for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Foundation,
    Content,
    Search,
    Context,
    Status,
}

impl Group {
    pub const ALL: [Self; 5] = [Self::Foundation, Self::Content, Self::Search, Self::Context, Self::Status];

    pub fn name(self, texts: &Texts) -> &'static str {
        match self {
            Self::Foundation => texts.colors_foundation,
            Self::Content => texts.colors_content,
            Self::Search => texts.colors_search,
            Self::Context => texts.colors_context,
            Self::Status => texts.colors_status,
        }
    }

    pub fn roles(self) -> &'static [Role] {
        match self {
            Self::Foundation => &[
                Role::Canvas,
                Role::Surface,
                Role::SurfaceRaised,
                Role::SurfaceOverlay,
                Role::Text,
                Role::MutedForeground,
                Role::Border,
                Role::Input,
            ],
            Self::Content => &[
                Role::Secondary,
                Role::AccentSurface,
                Role::Accent,
                Role::MessageAction,
                Role::MessageSurface,
                Role::CodeBackground,
            ],
            Self::Search => &[Role::SearchMatchBackground, Role::SearchMatchActiveBackground],
            Self::Context => &[Role::Sidebar, Role::SidebarRowSelected, Role::TerminalBackground],
            Self::Status => &[Role::Error, Role::Warning],
        }
    }
}

/// Whether what is typed is in the name of a colour, or in that of one that follows from it.
pub fn fits(role: Role, typed: &str, texts: &Texts) -> bool {
    let within = |it: Role| words(it.name()).contains(typed);
    typed.is_empty() || name(role, texts).to_lowercase().contains(typed) || role.family().any(within)
}

/// `mutedForeground` as "muted foreground".
fn words(name: &str) -> String {
    let apart = |it: char| {
        if it.is_ascii_uppercase() { [Some(' '), Some(it.to_ascii_lowercase())] } else { [None, Some(it)] }
    };
    name.chars().flat_map(apart).flatten().collect()
}

/// What the colour of a role is called where it can be set.
pub fn name(role: Role, texts: &Texts) -> &'static str {
    match role {
        Role::Surface => texts.role_surface,
        Role::SurfaceRaised => texts.role_raised,
        Role::SurfaceOverlay => texts.role_overlay,
        Role::Text => texts.role_text,
        Role::MutedForeground => texts.role_muted,
        Role::Border => texts.role_border,
        Role::Input => texts.role_input,
        Role::Secondary => texts.role_subtle,
        Role::AccentSurface => texts.role_highlight,
        Role::Accent => texts.role_accent,
        Role::MessageAction => texts.role_action,
        Role::MessageSurface => texts.role_message,
        Role::CodeBackground => texts.role_code,
        Role::SearchMatchBackground => texts.role_matches,
        Role::SearchMatchActiveBackground => texts.role_match,
        Role::Sidebar => texts.role_sidebar,
        Role::SidebarRowSelected => texts.role_selection,
        Role::TerminalBackground => texts.role_terminal,
        Role::Error => texts.role_error,
        Role::Warning => texts.role_warning,
        _ => texts.role_background,
    }
}
