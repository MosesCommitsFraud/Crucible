//! Takes up themes from files, or from the text of one that was pasted.

use std::path::{Path, PathBuf};

use crucible_kit::Texts;
use rune::TextEdit;

use super::file::{Fault, LARGEST, Theme, key};
use super::search::Search;
use super::{Choice, names, vscode};
use crate::app::App;
use crate::toasts::Tone;

mod json;
mod view;

pub use view::dialog;

#[derive(Default)]
pub struct Adding {
    pub search: Search,
    json: TextEdit,
    /// The name of the file the text is from.
    file: Option<String>,
    /// Files are held above the place for them.
    over: bool,
    /// What went wrong, with the name of the file if there was more than one.
    faults: Vec<(Option<String>, Fault)>,
    /// Those that are there already. Nothing else can be done until the user says what becomes of them.
    twins: Option<Twins>,
}

struct Twins {
    themes: Vec<Theme>,
    /// The name of the file, if there is just one.
    file: Option<String>,
}

#[cfg(debug_assertions)]
impl Adding {
    pub fn of(json: &str) -> Self {
        Self { json: TextEdit::new(json), ..Self::default() }
    }

    pub fn seeking(search: Search) -> Self {
        Self { search, ..Self::default() }
    }
}

/// What is in a file, unless it is far too large for a theme.
fn content(path: &Path) -> Result<String, Fault> {
    let large = std::fs::metadata(path).map_err(|_| Fault::Unreadable)?.len();
    if large > LARGEST {
        return Err(Fault::Large(large));
    }
    let content = std::fs::read(path).map_err(|_| Fault::Unreadable)?;
    Ok(String::from_utf8_lossy(&content).into_owned())
}

impl App {
    /// One file is shown first. Several are taken up at once.
    pub fn take_theme_files(&mut self, files: &[PathBuf], texts: &Texts) {
        let Some(mut adding) = self.themes.adding.take() else { return };
        adding.over = false;
        let name = |it: &Path| it.file_name().unwrap_or_default().to_string_lossy().into_owned();
        match files {
            [] => {}
            [file] => match content(file) {
                Ok(content) => {
                    adding.json = TextEdit::new(content);
                    adding.file = Some(name(file));
                    adding.faults.clear();
                }
                Err(fault) => adding.faults = vec![(None, fault)],
            },
            files => {
                adding.faults.clear();
                let mut read = Vec::new();
                for file in files {
                    match content(file).and_then(|it| vscode::read(&it, texts.unnamed_vscode)) {
                        Ok(theme) => read.push((theme, name(file))),
                        Err(fault) => adding.faults.push((Some(name(file)), fault)),
                    }
                }
                let (mut twins, mut added) = (Vec::new(), Vec::new());
                for theme in names::paired(names::told_apart(read), |_, _, name| key(name)) {
                    if self.themes.has(&theme.key) {
                        twins.push(theme);
                    } else {
                        added.push(theme.name.clone());
                        self.themes.add(None, theme);
                    }
                }
                self.say_themes(&added, false);
                if twins.is_empty() && adding.faults.is_empty() {
                    return;
                }
                adding.twins = (!twins.is_empty()).then_some(Twins { themes: twins, file: None });
            }
        }
        self.themes.adding = Some(adding);
    }

    /// The one in the text, which is then in use.
    pub fn take_theme(&mut self, texts: &Texts) {
        let Some(mut adding) = self.themes.adding.take() else { return };
        let content = &adding.json.text;
        let read = match content.len() as u64 {
            ..=LARGEST => vscode::read(content, texts.unnamed_vscode),
            large => Err(Fault::Large(large)),
        };
        adding.faults.clear();
        match read {
            Ok(theme) if !self.themes.has(&theme.key) => {
                let name = theme.name.clone();
                let choice = Choice::Own(self.themes.add(None, theme));
                self.choose_theme(choice);
                return self.say_active(choice, &name);
            }
            Ok(theme) => {
                adding.twins = Some(Twins { themes: vec![theme], file: adding.file.clone() });
            }
            Err(fault) => adding.faults.push((None, fault)),
        }
        self.themes.adding = Some(adding);
    }

    /// Puts them in the place of those that are there, or beside them under other names.
    fn settle_twins(&mut self, replace: bool) {
        let Some(mut adding) = self.themes.adding.take() else { return };
        let Some(twins) = adding.twins.take() else { return };
        let mut done = Vec::new();
        for theme in twins.themes {
            if replace {
                done.push(theme.name.clone());
                if let Some(it) = self.themes.own.iter_mut().find(|it| it.theme.key == theme.key) {
                    it.theme = Theme { collection: it.theme.collection.take(), ..theme };
                }
                continue;
            }
            match names::copy(&theme, twins.file.as_deref(), |key| self.themes.has(key)) {
                Some(theme) => {
                    done.push(theme.name.clone());
                    self.themes.add(None, theme);
                }
                None => adding.faults.push((None, Fault::Copies(theme.name))),
            }
        }
        self.say_themes(&done, replace);
        if !adding.faults.is_empty() {
            self.themes.adding = Some(adding);
        }
    }

    fn say_active(&mut self, choice: Choice, name: &str) {
        let texts = self.texts(self.language.as_deref());
        let about = match [false, true].map(|it| self.themes.half(choice, it).is_some()) {
            [true, false] => texts.theme_is_light,
            [false, true] => texts.theme_is_dark,
            _ => texts.theme_active,
        };
        self.say(texts.theme_added.replacen("{}", name, 1), Some(about.to_owned()), Tone::Good);
    }

    pub(super) fn say_themes(&mut self, names: &[String], updated: bool) {
        let texts = self.texts(self.language.as_deref());
        let (one, many) = match updated {
            true => (texts.theme_updated, texts.themes_updated),
            false => (texts.theme_added, texts.themes_added),
        };
        let title = match names {
            [] => return,
            [name] => one.replacen("{}", name, 1),
            names => many.replacen("{}", &names.len().to_string(), 1),
        };
        self.say(title, Some(names.join(", ")), Tone::Good);
    }
}
