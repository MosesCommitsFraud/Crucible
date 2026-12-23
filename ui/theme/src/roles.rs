//! What makes up a theme: one colour for every role. The roles and their names in files are those of T3 Code, see
//! THIRD_PARTY_NOTICES.md.

use serde::ser::{Serialize, SerializeMap, Serializer};

use crate::css::Tone;
use crate::palette::rgb;

macro_rules! roles {
    ($($role:ident $name:literal,)*) => {
        /// One of the colours of a theme.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Role {
            $($role,)*
        }

        impl Role {
            pub const COUNT: usize = [$($name),*].len();
            /// In the order of the values of [`Colors`].
            pub const ALL: [Self; Self::COUNT] = [$(Self::$role,)*];

            /// How a file calls it.
            pub fn name(self) -> &'static str {
                match self {
                    $(Self::$role => $name,)*
                }
            }
        }
    };
}

roles! {
    Canvas "canvas",
    Chrome "chrome",
    Toolbar "toolbar",
    ToolbarForeground "toolbarForeground",
    ToolbarBorder "toolbarBorder",
    ToolbarControl "toolbarControl",
    ToolbarControlForeground "toolbarControlForeground",
    ToolbarControlHover "toolbarControlHover",
    Surface "surface",
    SurfaceRaised "surfaceRaised",
    SurfaceOverlay "surfaceOverlay",
    Text "text",
    TextMuted "textMuted",
    Border "border",
    Input "input",
    Focus "focus",
    Accent "accent",
    AccentForeground "accentForeground",
    Secondary "secondary",
    SecondaryForeground "secondaryForeground",
    Muted "muted",
    MutedForeground "mutedForeground",
    Placeholder "placeholder",
    SecondaryLabel "secondaryLabel",
    IconMuted "iconMuted",
    Error "error",
    ErrorForeground "errorForeground",
    ErrorSurface "errorSurface",
    Warning "warning",
    WarningForeground "warningForeground",
    WarningSurface "warningSurface",
    Update "update",
    UpdateForeground "updateForeground",
    UpdateSurface "updateSurface",
    AccentSurface "accentSurface",
    AccentSurfaceForeground "accentSurfaceForeground",
    MessageSurface "messageSurface",
    MessageForeground "messageForeground",
    MessageAction "messageAction",
    MessageActionForeground "messageActionForeground",
    MessageActionHover "messageActionHover",
    CodeBackground "codeBackground",
    CodeForeground "codeForeground",
    SearchMatchBackground "searchMatchBackground",
    SearchMatchForeground "searchMatchForeground",
    SearchMatchActiveBackground "searchMatchActiveBackground",
    SearchMatchActiveForeground "searchMatchActiveForeground",
    Sidebar "sidebar",
    SidebarForeground "sidebarForeground",
    SidebarMutedForeground "sidebarMutedForeground",
    SidebarControlSurface "sidebarControlSurface",
    SidebarRowHover "sidebarRowHover",
    SidebarRowActive "sidebarRowActive",
    SidebarRowSelected "sidebarRowSelected",
    SidebarBorder "sidebarBorder",
    TerminalBackground "terminalBackground",
    TerminalForeground "terminalForeground",
    TerminalCursor "terminalCursor",
    TerminalSelection "terminalSelection",
    TerminalScrollbar "terminalScrollbar",
    TerminalScrollbarHover "terminalScrollbarHover",
}

impl Role {
    pub fn by_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|it| it.name() == name)
    }
}

/// The colours of a theme in its light or dark version.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Colors([Tone; Role::COUNT]);

impl Colors {
    /// `values` in the order of [`Role::ALL`].
    pub(crate) const fn opaque(values: [u32; Role::COUNT]) -> Self {
        let mut tones = [Tone { rgb: rgb(0), alpha: u8::MAX }; Role::COUNT];
        let mut at = 0;
        while at < Role::COUNT {
            tones[at].rgb = rgb(values[at]);
            at += 1;
        }
        Self(tones)
    }

    /// The same with how much each covers in the last two digits.
    pub(crate) const fn veiled(values: [u32; Role::COUNT]) -> Self {
        let mut tones = [Tone { rgb: rgb(0), alpha: u8::MAX }; Role::COUNT];
        let mut at = 0;
        while at < Role::COUNT {
            tones[at] = Tone { rgb: rgb(values[at] >> 8), alpha: (values[at] & 0xff) as u8 };
            at += 1;
        }
        Self(tones)
    }

    pub fn get(&self, role: Role) -> Tone {
        self.0[role as usize]
    }

    pub fn set(&mut self, role: Role, tone: impl Into<Tone>) {
        self.0[role as usize] = tone.into();
    }

    /// The same with these set, for one after the other.
    pub(crate) fn with(mut self, set: impl IntoIterator<Item = (Role, Tone)>) -> Self {
        for (role, tone) in set {
            self.set(role, tone);
        }
        self
    }

    pub fn iter(&self) -> impl Iterator<Item = (Role, Tone)> + '_ {
        Role::ALL.into_iter().zip(self.0)
    }
}

/// As in a file: every role by its name.
impl Serialize for Colors {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(Role::COUNT))?;
        for (role, tone) in self.iter() {
            map.serialize_entry(role.name(), &tone)?;
        }
        map.end()
    }
}
