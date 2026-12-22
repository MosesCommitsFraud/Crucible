//! The fonts the window writes in: those that come with Crucible, or any installed one.

use crucible_diff::Review;
use crucible_terminal::Pane;
use crucible_theme::fonts;
use rune::text::{FontSmoothing, installed_families};
use rune::{TextEdit, Tx};
use rune_kit::ComboboxState;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::app::App;
use crate::settings::Settings;

/// A font chosen by name, or the one that comes with Crucible.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Typeface(pub Option<&'static str>);

impl Serialize for Typeface {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(to)
    }
}

impl<'de> Deserialize<'de> for Typeface {
    /// The names of installed fonts live as long as the program. One that is not installed is kept once.
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let name = Option::<String>::deserialize(from)?;
        Ok(Self(name.filter(|it| !it.trim().is_empty()).map(|name| lasting(&name))))
    }
}

pub fn lasting(name: &str) -> &'static str {
    match installed_families().iter().find(|it| it.name() == name) {
        Some(found) => found.name(),
        None => Box::leak(name.to_owned().into_boxed_str()),
    }
}

/// What a font is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Interface,
    Prompt,
    Code,
    Terminal,
}

impl Slot {
    pub const ALL: [Self; 4] = [Self::Interface, Self::Prompt, Self::Code, Self::Terminal];

    /// The least and the most points it can have.
    pub fn sizes(self) -> (u16, u16) {
        match self {
            Self::Interface | Self::Prompt => (12, 20),
            Self::Code => (10, 18),
            Self::Terminal => (8, 20),
        }
    }

    /// Code needs letters of one width. The rest may be written in any font.
    pub fn is_code(self) -> bool {
        matches!(self, Self::Code | Self::Terminal)
    }
}

impl App {
    /// The name of the font for something, whether it was chosen or not.
    pub fn typeface(&self, slot: Slot) -> &'static str {
        self.settings.typeface(slot).0.unwrap_or(self.usual_typeface(slot))
    }

    /// What it is written in without a choice.
    pub fn usual_typeface(&self, slot: Slot) -> &'static str {
        match slot {
            Slot::Interface => fonts::FAMILIES.0,
            Slot::Prompt => self.typeface(Slot::Interface),
            Slot::Code | Slot::Terminal => fonts::FAMILIES.1,
        }
    }

    pub fn choose_typeface(&mut self, slot: Slot, chosen: Typeface, tx: &mut Tx) {
        *self.settings.typeface_mut(slot) = chosen;
        self.apply_typefaces(tx);
    }

    /// The window writes in the chosen fonts from now on.
    pub fn apply_typefaces(&self, tx: &mut Tx) {
        apply(self.families(), &self.settings, tx);
    }

    /// The fonts of the interface and of code.
    pub fn families(&self) -> (&'static str, &'static str) {
        (self.typeface(Slot::Interface), self.typeface(Slot::Code))
    }

    /// Long lines of code go on in the next one from now on, or no longer.
    pub fn wrap_lines(&mut self, wrap: bool) {
        self.settings.wrap = wrap;
        let all =
            [&mut self.review, &mut self.history.files, &mut self.pulls.files, &mut self.typefaces.changes];
        for it in all.into_iter().chain(self.beyond.review()) {
            it.set_wrap(wrap);
        }
    }
}

/// Lets a window write with these fonts.
pub fn apply((interface, code): (&str, &str), settings: &Settings, tx: &mut Tx) {
    tx.set_font_families(quoted(interface), quoted(code));
    if cfg!(target_os = "macos") {
        tx.set_font_smoothing(if settings.thin_letters { FontSmoothing::Off } else { FontSmoothing::On });
    }
}

/// A name as CSS wants it, since names may hold spaces and commas.
fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The open list of fonts, and something written in each.
pub struct Choosing {
    pub open: [ComboboxState; 4],
    pub prompt: TextEdit,
    pub changes: Review,
    pub terminal: Pane,
}

impl Default for Choosing {
    fn default() -> Self {
        let (columns, rows, output) = transcript();
        Self {
            open: Default::default(),
            prompt: TextEdit::new(PROMPT),
            changes: Review::of(PATCH),
            terminal: Pane::shown(columns, rows, &output),
        }
    }
}

const PROMPT: &str =
    "Fix the flaky test in tests/queue.test.ts and align the header with src/header.tsx before shipping.";

const PATCH: &str = "diff --git a/src/formatUser.ts b/src/formatUser.ts
--- a/src/formatUser.ts
+++ b/src/formatUser.ts
@@ -1,3 +1,3 @@
 export function formatUser(user: User) {
-  return user.name.toUpperCase();
+  return `${user.name} <${user.email}>`; // 0O 1lI
 }
";

/// What a terminal shows that has something of everything: how wide and high it is, and what a program wrote.
fn transcript() -> (u16, u16, String) {
    let prompt = "\x1b[1;32m→\x1b[0m \x1b[1;36mcrucible\x1b[0m \x1b[1;34mgit:(\x1b[1;31mmain\x1b[1;34m)\x1b[0m \x1b[1;33m✗\x1b[0m ";
    let lines = [
        &format!("{prompt}npm run dev"),
        "",
        "  \x1b[1;32mVITE\x1b[0m \x1b[32mv7.1.1\x1b[0m  \x1b[2mready in\x1b[0m \x1b[1m1.24s\x1b[0m",
        "",
        "  \x1b[32m→\x1b[0m  \x1b[2mLocal:\x1b[0m    \x1b[4;36mhttp://127.0.0.1:5173/\x1b[0m",
        "  \x1b[32m→\x1b[0m  \x1b[2mNetwork:\x1b[0m  \x1b[4;36mhttp://192.168.1.24:5173/\x1b[0m",
        "",
        "  \x1b[32m✓ 85 passed\x1b[0m   \x1b[33m△ 2 warnings\x1b[0m   \x1b[31m✗ 0 failed\x1b[0m",
        "",
        "  \x1b[42;30m READY \x1b[0m \x1b[2mwatching for changes, press\x1b[0m \x1b[1mq\x1b[0m \x1b[2mto quit\x1b[0m",
        "",
        prompt,
    ];
    (60, lines.len() as u16, lines.join("\r\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chosen_font_is_kept_by_name_and_the_bundled_one_not_at_all() {
        let settings = crate::settings::Settings {
            code_font: Typeface(Some("Some Mono, \"Quoted\"")),
            ..crate::settings::Settings::default()
        };
        let written = serde_json::to_value(settings).unwrap();
        assert_eq!(written["code_font"], "Some Mono, \"Quoted\"");
        assert!(written.get("font").is_none(), "the bundled one is no choice worth writing down");
        let read: crate::settings::Settings = serde_json::from_value(written).unwrap();
        assert_eq!(read.code_font, settings.code_font);
        assert_eq!(read.font, Typeface(None));
        assert_eq!(quoted("Some Mono, \"Quoted\""), "\"Some Mono, \\\"Quoted\\\"\"");
    }

    #[test]
    fn terminals_and_messages_have_the_other_fonts_until_they_are_apart() {
        let mut settings = crate::settings::Settings {
            code_size: 15,
            terminal_font: Typeface(Some("Some Mono")),
            terminal_size: 9,
            prompt_font: Typeface(Some("Some Sans")),
            prompt_size: 18,
            ..crate::settings::Settings::default()
        };
        let named = |name| rune::Family::Named(name);
        let fonts = settings.wishes().fonts;
        assert_eq!((fonts.terminal.size, fonts.terminal.family), (15.0, rune::Family::Mono));
        assert_eq!((fonts.prompt.size, fonts.prompt.family), (14.0, rune::Family::Sans));
        settings.fonts_apart = true;
        let fonts = settings.wishes().fonts;
        assert_eq!((fonts.code.size, fonts.code.family), (15.0, rune::Family::Mono));
        assert_eq!((fonts.terminal.size, fonts.terminal.family), (9.0, named("Some Mono")));
        assert_eq!((fonts.prompt.size, fonts.prompt.family), (18.0, named("Some Sans")));
        // Only code that is read joins characters.
        settings.ligatures = true;
        let fonts = settings.wishes().fonts;
        assert_eq!((fonts.code.family, fonts.code.features), (named(fonts::FAMILIES.1), ""));
        assert!(!fonts.terminal.features.is_empty());
    }
}
