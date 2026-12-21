//! What the keyboard does, and the settings page on which the user changes it.

use std::collections::BTreeMap;

use crucible_kit::{Look, Texts, button, icon_button};
use crucible_proto::Answer;
use crucible_theme::icons;
use rune::{Chord, ChordKey, ChordMod, El, Key, KeyEvent, KeyPlatform, Keybind, Tx, row};
use serde::{Deserialize, Serialize};

use crate::actions::action_keys;
use crate::app::App;
use crate::settings::{Page, group, line};
use crate::tabs::Tab;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shortcut {
    Palette,
    NewThread,
    Settle,
    Settings,
    Sidebar,
    Changes,
    Files,
    Terminal,
    SplitTerminal,
    Find,
    FindContents,
    Save,
    Larger,
    Smaller,
    NormalSize,
    NextProject,
    PreviousProject,
    NextMessage,
    PreviousMessage,
    Allow,
    Deny,
}

impl Shortcut {
    const ALL: [Self; 21] = [
        Self::Palette,
        Self::NewThread,
        Self::Settle,
        Self::Settings,
        Self::Sidebar,
        Self::Changes,
        Self::Files,
        Self::Terminal,
        Self::SplitTerminal,
        Self::Find,
        Self::FindContents,
        Self::Save,
        Self::Larger,
        Self::Smaller,
        Self::NormalSize,
        Self::NextProject,
        Self::PreviousProject,
        Self::NextMessage,
        Self::PreviousMessage,
        Self::Allow,
        Self::Deny,
    ];

    fn usual(self) -> Keybind {
        Keybind::new(match self {
            Self::Palette => "mod+k",
            Self::NewThread => "mod+n",
            Self::Settle => "mod+shift+s",
            Self::Settings => "mod+comma",
            Self::Sidebar => "mod+b",
            Self::Changes => "mod+d",
            Self::Files => "mod+e",
            Self::Terminal => "mod+j",
            Self::SplitTerminal => "mod+shift+d",
            Self::Find => "mod+f",
            Self::FindContents => "mod+shift+f",
            Self::Save => "mod+s",
            // Without Shift too, where the plus needs it.
            Self::Larger => "mod+plus, mod+=",
            Self::Smaller => "mod+minus",
            Self::NormalSize => "mod+0",
            // Down and up, as the projects stand in the rail.
            Self::NextProject => "mod+alt+down",
            Self::PreviousProject => "mod+alt+up",
            // Alt alone, as the projects take it with mod.
            Self::NextMessage => "alt+down",
            Self::PreviousMessage => "alt+up",
            // Enter alone sends what is written. Backspace with less than this deletes a word in the field.
            Self::Allow => "mod+enter",
            Self::Deny => "mod+shift+backspace",
        })
    }

    fn name(self, texts: &Texts) -> &'static str {
        match self {
            Self::Palette => texts.palette,
            Self::NewThread => texts.new_thread,
            Self::Settle => texts.settle,
            Self::Settings => texts.settings,
            Self::Sidebar => texts.toggle_sidebar,
            Self::Changes => texts.toggle_changes,
            Self::Files => texts.toggle_files,
            Self::Terminal => texts.toggle_terminal,
            Self::SplitTerminal => texts.split_terminal,
            Self::Find => texts.find_beside,
            Self::FindContents => texts.find_contents,
            Self::Save => texts.save_file,
            Self::Larger => texts.larger,
            Self::Smaller => texts.smaller,
            Self::NormalSize => texts.normal_size,
            Self::NextProject => texts.next_project,
            Self::PreviousProject => texts.previous_project,
            Self::NextMessage => texts.next_message,
            Self::PreviousMessage => texts.previous_message,
            Self::Allow => texts.allow_request,
            Self::Deny => texts.deny_request,
        }
    }

    fn works(self, app: &App) -> bool {
        match self {
            Self::Changes | Self::Files | Self::Terminal | Self::FindContents => app.open.is_some(),
            Self::SplitTerminal => app.can_split(),
            Self::Settle => app.can_settle(),
            Self::Find => app.looks_beside() || app.looks_at_chat(),
            Self::Save => app.tab == Tab::Files,
            Self::NextProject | Self::PreviousProject => !app.state.projects.is_empty(),
            Self::NextMessage | Self::PreviousMessage => app.looks_at_chat(),
            Self::Allow | Self::Deny => app.decides().is_some(),
            _ => true,
        }
    }

    fn run(self, app: &mut App, tx: &mut Tx) {
        match self {
            Self::Palette => app.toggle_palette(tx),
            Self::NewThread => {
                app.new_thread(None);
                app.write(tx);
            }
            Self::Settle => app.settle_open(),
            Self::Settings => app.toggle_settings(),
            Self::Sidebar => app.sidebar = !app.sidebar,
            Self::Changes => app.toggle_changes(),
            Self::Files => app.toggle_files(),
            Self::Terminal => app.toggle_terminal(tx),
            Self::SplitTerminal => app.split_terminal(tx),
            Self::Find if app.looks_beside() => app.find_beside(tx),
            Self::Find => app.chat.find(tx),
            Self::FindContents => app.find_contents(tx),
            Self::Save => app.save_file(),
            Self::Larger | Self::Smaller | Self::NormalSize => {
                match self {
                    Self::Larger => app.settings.resize(true),
                    Self::Smaller => app.settings.resize(false),
                    _ => app.settings.size = 100,
                }
                app.fit_window(tx);
            }
            Self::NextProject => app.step_project(true, tx),
            Self::PreviousProject => app.step_project(false, tx),
            Self::NextMessage => app.chat.step_message(true, tx),
            Self::PreviousMessage => app.chat.step_message(false, tx),
            Self::Allow => app.decide(Answer::Allow, tx),
            Self::Deny => app.decide(Answer::Deny { reason: String::new() }, tx),
        }
    }
}

/// Only what the user changed, as `mod+shift+d` or `none`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Shortcuts(BTreeMap<Shortcut, String>);

impl Shortcuts {
    fn keys(&self, of: Shortcut) -> Keybind {
        // The file may have been edited, and something has to work then.
        self.0.get(&of).and_then(|it| it.parse().ok()).unwrap_or_else(|| of.usual())
    }

    /// As the system writes it, or nothing if there is none.
    pub fn label(&self, of: Shortcut) -> Option<String> {
        Some(self.keys(of).label()).filter(|it| !it.is_empty())
    }

    /// The same, one by one and in the user's language.
    pub fn keycaps(&self, of: Shortcut, texts: &Texts) -> Option<Vec<String>> {
        caps(&self.keys(of), texts)
    }

    /// In one piece and in the user's language. macOS writes signs, which need none.
    pub fn said(&self, of: Shortcut, texts: &Texts) -> Option<String> {
        if KeyPlatform::current() == KeyPlatform::Mac {
            return self.label(of);
        }
        Some(self.keycaps(of, texts)?.join("+"))
    }

    fn is_changed(&self, of: Shortcut) -> bool {
        self.0.contains_key(&of)
    }

    /// Keys do one thing only, so whatever had them before loses them.
    fn set(&mut self, of: Shortcut, keys: &Keybind) {
        let platform = KeyPlatform::current();
        let taken = |it: &Chord| keys.chords().iter().any(|key| key.same_keys(it, platform));
        for other in Shortcut::ALL.into_iter().filter(|it| *it != of) {
            let had = self.keys(other);
            let left: Vec<_> = had.chords().iter().copied().filter(|it| !taken(it)).collect();
            if left.len() < had.chords().len() {
                self.0.insert(other, Keybind::from(left.as_slice()).to_string());
            }
        }
        if *keys == of.usual() {
            self.0.remove(&of);
        } else {
            self.0.insert(of, keys.to_string());
        }
    }
}

/// The shortcut that waits for its new keys.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Waiting {
    of: Shortcut,
    /// The last ones could not be taken.
    refused: bool,
}

/// What was pressed, if it can be a shortcut: something that neither types nor edits text.
fn pressed(key: &KeyEvent, tx: &Tx) -> Option<Chord> {
    let mac = KeyPlatform::current() == KeyPlatform::Mac;
    let mods = key.mods;
    let (main, held) = match &key.key {
        Key::Function(number) => (ChordKey::Function(*number), true),
        Key::Command(char) => (ChordKey::Char(tx.key_base().unwrap_or(*char)), mods.cmd),
        // Ctrl on macOS. Ctrl and Alt together type characters on Windows and Linux.
        Key::Text(text) if mac => {
            (ChordKey::Char(tx.key_base().or_else(|| text.chars().next())?), mods.ctrl || mods.cmd)
        }
        _ => return None,
    };
    // The system keeps what is pressed with the Windows key.
    if !held || (mods.logo && !mac) {
        return None;
    }
    let with = [
        (mods.cmd, ChordMod::Primary),
        (mods.ctrl && mac, ChordMod::Ctrl),
        (mods.alt, ChordMod::Alt),
        (mods.shift, ChordMod::Shift),
    ];
    let chord = with.into_iter().filter(|it| it.0).fold(Chord::new(main), |chord, it| chord.with(it.1));
    (!is_fixed(&chord)).then_some(chord)
}

/// Belongs to every text field, opens a thread or starts an action of the project.
fn is_fixed(chord: &Chord) -> bool {
    let fixed = |keys: &str| Chord::parse(keys).is_ok_and(|it| it.same_keys(chord, KeyPlatform::current()));
    ["mod+a", "mod+c", "mod+v", "mod+x", "mod+y", "mod+z", "mod+shift+z"].into_iter().any(fixed)
        || (1..=9).any(|it| fixed(&format!("mod+{it}")) || fixed(&action_keys(it)))
}

impl App {
    pub fn shortcut_key(&mut self, key: &KeyEvent, tx: &mut Tx) -> bool {
        if self.wait_for_keys(key, tx) {
            return true;
        }
        let found = Shortcut::ALL.into_iter().find(|it| self.shortcuts.keys(*it).matches_tx(key, tx));
        let Some(found) = found.filter(|it| it.works(self)) else { return false };
        found.run(self, tx);
        true
    }

    /// Takes every key while one is to be chosen.
    fn wait_for_keys(&mut self, key: &KeyEvent, tx: &mut Tx) -> bool {
        let Some(waiting) = self.waiting_shortcut.filter(|_| self.page == Some(Page::Shortcuts)) else {
            return false;
        };
        let alone = !(key.mods.cmd || key.mods.ctrl || key.mods.alt);
        self.waiting_shortcut = None;
        match key.key {
            Key::Tab if alone => return false,
            Key::Escape if alone => {}
            Key::Backspace | Key::Delete if alone => self.shortcuts.set(waiting.of, &Keybind::from(&[][..])),
            _ => match pressed(key, tx) {
                Some(chord) => self.shortcuts.set(waiting.of, &chord.into()),
                None => self.waiting_shortcut = Some(Waiting { refused: true, ..waiting }),
            },
        }
        true
    }

    /// Asks for the new keys, or no longer does.
    pub fn choose_shortcut(&mut self, of: Shortcut, tx: &mut Tx) {
        self.waiting_shortcut = match self.waiting_shortcut {
            Some(waiting) if waiting.of == of => None,
            _ => Some(Waiting { of, refused: false }),
        };
        tx.focus_when_shown(key_of(of), false);
    }
}

/// What can be looked for, with the keys of the lines.
/// The keys of a shortcut, one by one and in the user's language.
pub fn caps(keys: &Keybind, texts: &Texts) -> Option<Vec<String>> {
    let keys = keys.chords().first()?.keycaps_on(KeyPlatform::current());
    let named = |it: String| match it.as_str() {
        "Ctrl" => texts.key_ctrl.to_owned(),
        "Shift" => texts.key_shift.to_owned(),
        "Enter" => texts.key_enter.to_owned(),
        "Space" => texts.key_space.to_owned(),
        "Backspace" => texts.key_backspace.to_owned(),
        "Delete" => texts.key_delete.to_owned(),
        "Insert" => texts.key_insert.to_owned(),
        "Home" => texts.key_home.to_owned(),
        "End" => texts.key_end.to_owned(),
        "Page Up" => texts.key_page_up.to_owned(),
        "Page Down" => texts.key_page_down.to_owned(),
        _ => it,
    };
    Some(keys.into_iter().map(named).collect())
}

pub fn names(texts: &Texts) -> impl Iterator<Item = (String, &'static str)> {
    Shortcut::ALL.into_iter().map(|it| (format!("{it:?}"), it.name(texts)))
}

fn key_of(shortcut: Shortcut) -> String {
    format!("keys-{shortcut:?}")
}

pub fn page(app: &App, look: &Look) -> Vec<El> {
    let texts = look.texts;
    let row_of = |of: Shortcut| {
        let waiting = app.waiting_shortcut.filter(|it| it.of == of);
        let keys = app.shortcuts.said(of, texts);
        let (label, detail) = match waiting {
            Some(it) => {
                (texts.press_keys, Some(if it.refused { texts.keys_refused } else { texts.keys_detail }))
            }
            None => (keys.as_deref().unwrap_or(texts.no_keys), None),
        };
        let choose = button(look, label, false, true, move |app: &mut App, tx: &mut Tx| {
            app.choose_shortcut(of, tx);
        });
        let name = of.name(texts);
        let choose = choose
            .key(key_of(of))
            .label(format!("{name}: {label}"))
            .on_key_preview(|app: &mut App, key: &KeyEvent, tx: &mut Tx| app.wait_for_keys(key, tx));
        let reset = app.shortcuts.is_changed(of).then(|| {
            icon_button(look, &icons::REFRESH, texts.usual_keys)
                .key("reset")
                .on_press(move |app: &mut App| app.shortcuts.set(of, &of.usual()))
        });
        line(look, name, detail)
            .key(format!("{of:?}"))
            .child(row().key("keys").gap(4.0).center_y().children(reset).child(choose))
    };
    vec![group(look, "all", None, Shortcut::ALL.into_iter().map(row_of).collect())]
}
