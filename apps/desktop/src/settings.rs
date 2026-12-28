//! What the user can set about the window, and the pane beside the threads where that is done.

use std::sync::atomic::{AtomicU8, Ordering};

use crucible_kit::Texts;
use crucible_theme::{Both, Fonts, Wishes, Written, fonts, size};
use rune::{ColorScheme, Spring};
use serde::{Deserialize, Deserializer, Serialize};

use crate::aloud::Aloud;
use crate::aside::Beside;
use crate::notices::Wanted;
use crate::quitting::Quits;
use crate::sending::{Follows, Sends};
use crate::sidebar::Below;
use crate::sure::Sure;
use crate::themes::Choice;
use crate::typefaces::{Slot, Typeface};

mod across;
mod agreed;
mod archive;
mod browser;
mod chat;
mod checkouts;
mod chores;
mod compact;
mod diffs;
mod forges;
mod general;
mod generators;
mod laters;
mod lines;
mod looks;
mod pages;
mod pane;
mod picture;
mod projects;
pub mod providers;
mod repos;
mod restore;
mod results;
mod scope;
mod search;
mod seconds;
pub mod secrets;
mod sidebar;
mod starts;
mod summary;
mod threads;
mod tools;
pub mod tracked;
mod trees;
mod veil;
mod voice;
mod writing;

pub use archive::Archive;
pub use browser::{Clearing, ProfilesWritten};
pub use chores::{Tuning, dialog as chores_dialog};
pub use forges::Forges;
pub use laters::Laters;
pub use lines::{List, Pick, card, group, headed, heading, led, line, panel, pick, rule, setting};
pub use looks::rows::{Arranging, dialog as rows_dialog};
pub use looks::shape::{Shaping, dialog as shape_dialog};
pub use looks::{Folds, small_balls, tiny_balls};
pub use pages::Page;
pub use pane::{pane, takes_all};
pub use picture::{Picturing, dialog as picture_dialog};
pub use providers::sessions::{Asked as AskedSessions, Sessions, dialog as session_dialog};
pub use providers::{AskedQuotas, dialogs as provider_dialogs};
pub use search::jump::Jump;
#[cfg(test)]
pub use search::leads;
pub use search::{Place, places};
pub use secrets::source as secret_source;
pub use tools::dialogs as tool_dialogs;
pub use writing::{branches, commits};

/// Every size on offer, in percent.
const SIZES: [u16; 4] = [90, 100, 110, 125];
/// The smallest window at the usual size of text. Every view is made to fit into it.
pub const SMALLEST: (f32, f32) = (780.0, 480.0);

/// The least and the most of them, in percent.
const CONTRAST: (u16, u16) = (50, 200);
const GLASS: (u16, u16) = (40, 100);

/// How far the size of text of the system is followed. Windows goes up to 2.25.
const SYSTEM_TEXT: (f32, f32) = (0.8, 2.25);

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub language: Language,
    pub brightness: Brightness,
    /// One for the light and one for the dark window.
    #[serde(deserialize_with = "crate::themes::chosen")]
    pub theme: Both<Choice>,
    /// How strong inks and edges are, in percent.
    pub contrast: u16,
    /// How much of what opens covers the window behind it, in percent.
    pub glass: u16,
    /// How large everything is, in percent.
    pub size: u16,
    /// Earlier versions only knew whether it is wide.
    #[serde(alias = "wide", deserialize_with = "chat_width")]
    pub chat_width: ChatWidth,
    /// How wide pages of HTML may be in a chat.
    pub page_width: PageWidth,
    /// Formulas in messages and files are drawn.
    pub math: bool,
    /// How long the sides of the window take to open and close, in milliseconds.
    pub slides: u16,
    /// Code shows signs such as `!=` as one.
    pub ligatures: bool,
    /// What the interface is written in, else the font that comes with Crucible.
    #[serde(skip_serializing_if = "is_bundled")]
    pub font: Typeface,
    /// What code is written in, and terminals unless the fonts are apart.
    #[serde(skip_serializing_if = "is_bundled")]
    pub code_font: Typeface,
    pub code_size: u16,
    /// The field for messages and terminals have fonts of their own.
    pub fonts_apart: bool,
    #[serde(skip_serializing_if = "is_bundled")]
    pub prompt_font: Typeface,
    pub prompt_size: u16,
    #[serde(skip_serializing_if = "is_bundled")]
    pub terminal_font: Typeface,
    pub terminal_size: u16,
    /// Letters are as thin as they are drawn. Only macOS makes them bolder otherwise.
    pub thin_letters: bool,
    /// Long lines of code go on in the next one.
    pub wrap: bool,
    /// The threads in a folder have a line below their title.
    pub two_lines: bool,
    /// What an older window wrote about that line.
    #[serde(rename = "second_line", skip_serializing)]
    pub below: Option<Below>,
    /// Gigabytes. With less free space, or more build folders in one project, the sidebar says so.
    pub least_free: u64,
    pub most_builds: u64,
    pub notices: Wanted,
    /// What asks before it goes out of the way.
    pub sure: Sure,
    /// What the keys that quit the program take.
    pub quits: Quits,
    /// Which newer versions of Crucible it offers.
    pub track: crate::updates::Track,
    pub hours: Hours,
    /// The empty field says what could come next.
    pub suggests: bool,
    /// Which keys send a message.
    pub sends: Sends,
    /// Whether Markdown is drawn as it will look while it is written.
    pub rich_text: bool,
    /// Whether a slash offers skills beside the commands.
    pub skills_in_slash: bool,
    /// What happens to a message for an agent that works.
    pub follows: Follows,
    /// Where side chats and subagents open.
    pub beside: Beside,
    /// Which of the agent's steps the chat shows.
    pub calls: crucible_chat::Calls,
    pub pace: crucible_chat::Pace,
    /// What a screen reader hears from the open thread.
    pub aloud: Aloud,
    /// Images are made small enough for every provider before they are sent.
    pub fits_images: bool,
    /// A thread opens where the user wrote last instead of at its end.
    pub opens_at_mine: bool,
    /// Usage limits say what is used instead of what is left.
    pub shows_used: bool,
    /// What was used stands below the field of a new thread.
    pub glance: bool,
    /// The panel at the right is as wide in every thread.
    pub same_panel: bool,
    pub ways: crate::sidebar::Ways,
    /// Whether the projects stand in a bar of their own beside the threads.
    pub rail: bool,
    /// The title of the window begins with where the thread stands.
    pub title_says: bool,
    /// Changes begin without lines that differ only in spaces.
    pub hides_space: bool,
    /// The files of changes begin closed.
    pub folds_files: bool,
    /// Changes are blue and orange instead of green and red.
    pub blue_orange: bool,
    /// A link to a pull request of a project here opens it in Crucible.
    pub opens_pulls: bool,
    pub browsing: crate::browser::wishes::Wishes,
    /// The changes of a turn open by themselves once it is done, if there are enough.
    pub opens_changes: bool,
    /// Threads that work are folded away where the sidebar is one list.
    pub folds_working: bool,
    /// Projects that are the same repository are one in the sidebar and where one chooses a project.
    pub joins_projects: bool,
    /// What the card with the details of a thread shows, as far as that was chosen.
    #[serde(skip_serializing_if = "crate::info::items::Items::is_usual")]
    pub details: crate::info::items::Items,
    /// It stands beside the chat from the start.
    pub opens_details: bool,
    /// How it looks.
    pub face: crate::info::face::Face,
    /// How screens of other computers are shown.
    pub screens: crate::screen::Wishes,
    /// The program that folders are opened in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub editor: Option<crate::files::EditorKind>,
}

/// How long the lines of the chat may get.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChatWidth {
    #[default]
    Comfortable,
    Wide,
    Full,
}

/// How wide a page may be that an agent drew for the chat.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PageWidth {
    /// As the messages.
    #[default]
    Chat,
    Wide,
    Full,
}

fn chat_width<'de, D: Deserializer<'de>>(from: D) -> Result<ChatWidth, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Known {
        Now(ChatWidth),
        Wide(bool),
    }
    Ok(match Known::deserialize(from)? {
        Known::Now(it) => it,
        Known::Wide(true) => ChatWidth::Wide,
        Known::Wide(false) => ChatWidth::Comfortable,
    })
}

fn is_bundled(font: &Typeface) -> bool {
    font.0.is_none()
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: Language::System,
            brightness: Brightness::System,
            theme: Both::default(),
            contrast: 100,
            glass: 80,
            size: 100,
            chat_width: ChatWidth::default(),
            page_width: PageWidth::default(),
            math: false,
            slides: 0,
            ligatures: false,
            font: Typeface::default(),
            code_font: Typeface::default(),
            code_size: size::CODE_TEXT,
            fonts_apart: false,
            prompt_font: Typeface::default(),
            prompt_size: size::PROMPT_TEXT,
            terminal_font: Typeface::default(),
            terminal_size: 12,
            thin_letters: true,
            wrap: true,
            two_lines: true,
            below: None,
            least_free: 50,
            most_builds: 50,
            notices: Wanted::default(),
            sure: Sure::default(),
            quits: Quits::default(),
            track: Default::default(),
            hours: Hours::default(),
            suggests: true,
            sends: Sends::default(),
            rich_text: true,
            skills_in_slash: true,
            follows: Follows::default(),
            beside: Beside::default(),
            calls: crucible_chat::Calls::default(),
            pace: crucible_chat::Pace::default(),
            aloud: Aloud::default(),
            fits_images: true,
            opens_at_mine: false,
            shows_used: false,
            glance: true,
            same_panel: false,
            ways: Default::default(),
            rail: true,
            title_says: false,
            hides_space: true,
            folds_files: true,
            blue_orange: false,
            opens_pulls: true,
            browsing: Default::default(),
            opens_changes: false,
            opens_details: true,
            folds_working: true,
            joins_projects: true,
            details: Default::default(),
            face: Default::default(),
            screens: Default::default(),
            editor: None,
        }
    }
}

/// What the interface is written in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Language {
    /// The first language of the system that there are texts for, else English.
    #[default]
    System,
    German,
    English,
}

const LANGUAGES: [Language; 3] = [Language::System, Language::German, Language::English];

/// How the time of day is written.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Hours {
    /// Like the system, or like the language as long as nobody asked the system.
    #[default]
    System,
    Twelve,
    TwentyFour,
}

const HOURS: [Hours; 3] = [Hours::System, Hours::Twelve, Hours::TwentyFour];

impl crate::app::App {
    /// The texts of the chosen language, with the time of day as it is to be written. `system` is the language the
    /// system asks for.
    pub fn texts(&self, system: Option<&str>) -> &'static Texts {
        let texts = self.settings.texts(system);
        match (self.settings.hours, self.hour_cycle) {
            (Hours::Twelve, _) => texts.in_halves(true),
            (Hours::TwentyFour, _) => texts.in_halves(false),
            (Hours::System, Some(cycle)) => texts.in_halves(!cycle.is_24_hour()),
            (Hours::System, None) => texts,
        }
    }
}

/// The language the window was last drawn in, for what is said outside of it.
static SPOKEN: AtomicU8 = AtomicU8::new(0);

/// The texts for a notification or a button of the window's frame, where no window is at hand to ask.
pub fn spoken(system: Option<&str>) -> &'static Texts {
    LANGUAGES[usize::from(SPOKEN.load(Ordering::Relaxed)).min(2)].texts(system)
}

impl Language {
    pub fn texts(self, system: Option<&str>) -> &'static Texts {
        match self {
            Self::System => Texts::of(system),
            Self::German => Texts::of(Some("de")),
            Self::English => Texts::of(None),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Brightness {
    #[default]
    System,
    Light,
    Dark,
}

impl Brightness {
    pub fn next(self) -> Self {
        match self {
            Self::System => Self::Light,
            Self::Light => Self::Dark,
            Self::Dark => Self::System,
        }
    }
}

impl Settings {
    /// The texts of the chosen language. `system` is the one the system asks for.
    pub fn texts(&self, system: Option<&str>) -> &'static Texts {
        SPOKEN.store(self.language as u8, Ordering::Relaxed);
        self.language.texts(system)
    }

    pub fn dark(&self, system: bool) -> bool {
        match self.brightness {
            Brightness::System => system,
            Brightness::Light => false,
            Brightness::Dark => true,
        }
    }

    /// What the user set about how things are drawn.
    pub fn wishes(&self) -> Wishes {
        let written = |slot: Slot| {
            let (least, most) = slot.sizes();
            Written { family: self.typeface(slot).0, size: self.type_size(slot).clamp(least, most) }
        };
        let code = written(Slot::Code);
        // The window writes code in its font anyway, unless it is asked for by name.
        let read =
            Written { family: self.ligatures.then_some(code.family.unwrap_or(fonts::FAMILIES.1)), ..code };
        let (terminal, prompt) = if self.fonts_apart {
            let terminal = written(Slot::Terminal);
            let family = terminal.family.unwrap_or(fonts::FAMILIES.1);
            (Written { family: Some(family), ..terminal }, written(Slot::Prompt))
        } else {
            (Written { family: None, ..code }, Written { family: None, size: size::PROMPT_TEXT })
        };
        Wishes {
            fonts: Fonts::new(read, terminal, prompt, self.ligatures),
            contrast: self.contrast.clamp(CONTRAST.0, CONTRAST.1),
            glass: self.glass.clamp(GLASS.0, GLASS.1),
            blue_orange: self.blue_orange,
            scene: None,
        }
    }

    pub fn typeface(&self, slot: Slot) -> Typeface {
        match slot {
            Slot::Interface => self.font,
            Slot::Prompt => self.prompt_font,
            Slot::Code => self.code_font,
            Slot::Terminal => self.terminal_font,
        }
    }

    pub fn typeface_mut(&mut self, slot: Slot) -> &mut Typeface {
        match slot {
            Slot::Interface => &mut self.font,
            Slot::Prompt => &mut self.prompt_font,
            Slot::Code => &mut self.code_font,
            Slot::Terminal => &mut self.terminal_font,
        }
    }

    /// In points. The interface has the size of everything.
    pub fn type_size(&self, slot: Slot) -> u16 {
        match slot {
            Slot::Interface => size::PROMPT_TEXT,
            Slot::Prompt => self.prompt_size,
            Slot::Code => self.code_size,
            Slot::Terminal => self.terminal_size,
        }
    }

    pub fn set_type_size(&mut self, slot: Slot, points: u16) {
        match slot {
            Slot::Interface => {}
            Slot::Prompt => self.prompt_size = points,
            Slot::Code => self.code_size = points,
            Slot::Terminal => self.terminal_size = points,
        }
    }

    /// For what the system draws itself, such as the glass.
    pub fn scheme(&self) -> ColorScheme {
        match self.brightness {
            Brightness::System => ColorScheme::System,
            Brightness::Light => ColorScheme::Light,
            Brightness::Dark => ColorScheme::Dark,
        }
    }

    /// The file may have been edited, and with a size of zero nobody could change it back.
    pub fn zoom(&self) -> f32 {
        f32::from(self.size.clamp(SIZES[0], SIZES[SIZES.len() - 1])) / 100.0
    }

    /// How large to draw in a window of `room` points: the size that is set, times the size of text the system
    /// asks for. A larger text of the system counts only as far as the window still holds what the smallest
    /// window holds, so nothing that was in reach leaves it.
    pub fn zoom_in(&self, system: f32, room: (f32, f32)) -> f32 {
        let own = self.zoom();
        let system = if system.is_finite() { system.clamp(SYSTEM_TEXT.0, SYSTEM_TEXT.1) } else { 1.0 };
        let wished = own * system;
        if wished <= own {
            return wished;
        }
        let fits = (room.0 / SMALLEST.0).min(room.1 / SMALLEST.1);
        // In steps of a hundredth, so that it rests while the window does.
        let held = (wished.min(fits) * 100.0 + 0.01).floor() / 100.0;
        held.max(own)
    }

    /// The smallest window grows and shrinks with the text, so that the same fits into it at every size.
    pub fn smallest(&self) -> (f32, f32) {
        (SMALLEST.0 * self.zoom(), SMALLEST.1 * self.zoom())
    }

    /// How wide a page is in a chat with so much room.
    pub fn page_lane(&self, room: f32) -> f32 {
        let chat = self.chat().min(room);
        match self.page_width {
            PageWidth::Chat => chat,
            PageWidth::Wide => size::CHAT_WIDE.min(room).max(chat),
            PageWidth::Full => room,
        }
    }

    pub fn chat(&self) -> f32 {
        match self.chat_width {
            ChatWidth::Comfortable => size::CHAT,
            ChatWidth::Wide => size::CHAT_WIDE,
            ChatWidth::Full => size::CHAT_FULL,
        }
    }

    /// How things move. The system's wish for less motion comes before either.
    pub fn motion(&self) -> Spring {
        Spring::new(0.22, 0.0)
    }

    /// The next size up or down, or the same at the end.
    pub fn resize(&mut self, larger: bool) {
        let next = if larger {
            SIZES.into_iter().find(|it| *it > self.size)
        } else {
            SIZES.into_iter().rev().find(|it| *it < self.size)
        };
        self.size = next.unwrap_or(self.size);
    }
}
