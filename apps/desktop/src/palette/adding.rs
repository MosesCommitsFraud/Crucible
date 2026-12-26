//! A project is added in the palette: a new one, a folder that is there, or a copy of a repository.

use std::path::PathBuf;
use std::sync::Arc;

use crucible_kit::Texts;
use crucible_proto::{Failure, Folder, ForgeHost, HostKind};
use crucible_theme::icons;
use rune::{FileDialogOptions, TextEdit, Tx};

use super::items::{Item, Sign};
use super::{Palette, View, hosts};
use crate::app::App;
use crate::defaults::from_home;
use crate::making::{Kind, folder_of, name_of};
use crate::others::{Reach, below};
use crate::reason::{self, own};
use crate::toasts::Tone;

/// What is known on the way.
#[derive(Default)]
pub struct Adding {
    /// The computer it is on, if not this one.
    pub machine: Option<Arc<str>>,
    /// What is cloned.
    pub address: String,
    /// The address whose server is asked whether it has the repository.
    pub reaching: Option<String>,
    /// The folder that is listed.
    asked: Option<String>,
    pub found: Option<Result<Folder, Failure>>,
    /// Whether the user took what is written before the folder was known.
    pub taken: bool,
    /// The servers a new project can be put on.
    pub hosts: Vec<ForgeHost>,
    /// The one that is chosen.
    pub on: Option<HostKind>,
}

/// The folder of a path that is being written, and what stands of the name in it.
pub fn split(typed: &str) -> (&str, &str) {
    typed.split_at(typed.rfind(['/', '\\']).map_or(0, |it| it + 1))
}

/// Whether somebody writes a path and does not look for something.
pub fn is_path(typed: &str) -> bool {
    let mut letters = typed.chars();
    let drive = letters.next().is_some_and(|it| it.is_ascii_alphabetic())
        && letters.next() == Some(':')
        && letters.next().is_some_and(|it| "/\\".contains(it));
    let whole = if cfg!(windows) { drive || typed.starts_with(r"\\") } else { typed.starts_with('/') };
    whole || typed.starts_with("~/") || typed.starts_with(r"~\")
}

fn whole_address(said: &str, host: Option<HostKind>) -> String {
    let said = said.trim();
    hosts::of_page(&host.map_or_else(|| hosts::address_of_two(said), |it| hosts::address(it, said)))
}

impl Adding {
    /// What was chosen and asked for in a list is over when the user goes back from it.
    pub fn back(&mut self) {
        *self = Self { hosts: std::mem::take(&mut self.hosts), on: self.on, ..Self::default() };
    }
}

impl Palette {
    /// Whether the field holds the path of a folder.
    pub fn browses(&self) -> bool {
        match self.view() {
            Some(view) => matches!(view, View::Folder | View::Rehome(_) | View::Target),
            None => is_path(&self.search.text),
        }
    }

    /// Nothing is chosen in these before the user does, and Enter means what is written.
    pub fn writes(&self) -> bool {
        self.browses() || matches!(self.view(), Some(View::Name | View::Address(_)))
    }

    /// The name of the copy stands at the end while the user looks for a place.
    fn pinned(&self) -> Option<String> {
        (self.view() == Some(View::Target)).then(|| name_of(Kind::Clone, &self.adding.address))?
    }

    /// The listed folder, if it is the one that is written.
    fn folder(&self) -> Option<&Result<Folder, Failure>> {
        let of = split(&self.search.text).0;
        self.adding.found.as_ref().filter(|_| self.adding.asked.as_deref() == Some(of))
    }

    /// The folders that go on like what is written.
    fn folders(&self) -> Vec<&str> {
        let Some(Ok(folder)) = self.folder() else { return Vec::new() };
        let begun = split(&self.search.text).1;
        let begun = if self.pinned().is_some_and(|it| it.eq_ignore_ascii_case(begun)) { "" } else { begun };
        let begun = begun.to_lowercase();
        let fit = folder.folders.iter().filter(|it| it.to_lowercase().starts_with(&begun));
        fit.map(String::as_str).collect()
    }

    /// What is written as a whole path, and whether there is such a folder.
    pub fn place(&self) -> Option<(String, bool)> {
        let typed = self.search.text.trim();
        let name = split(typed).1;
        match self.folder() {
            Some(Ok(folder)) if name.is_empty() => Some((folder.path.clone(), true)),
            Some(Ok(folder)) => {
                // Names on Windows and macOS mean the same in small letters. What another computer runs is
                // not known here.
                let alike = !cfg!(target_os = "linux") && self.adding.machine.is_none();
                let same = |it: &&String| alike && it.to_lowercase() == name.to_lowercase();
                let known = folder.folders.iter().find(|it| *it == name);
                let known = known.or_else(|| folder.folders.iter().find(same));
                // The list leaves these out.
                let hidden = name.starts_with(['.', '$']);
                let path = below(&folder.path, known.map_or(name, String::as_str));
                Some((path, known.is_some() || hidden))
            }
            // The computer it is on writes it out.
            Some(Err(_)) if self.adding.machine.is_some() => Some((typed.to_owned(), false)),
            Some(Err(_)) if is_path(typed) => Some((from_home(typed).to_string_lossy().into_owned(), false)),
            _ => None,
        }
    }

    /// Why nothing is listed.
    pub fn reason(&self) -> Option<&Failure> {
        self.folder()?.as_ref().err()
    }

    pub fn is_reading(&self) -> bool {
        self.browses() && self.folder().is_none()
    }
}

pub fn machines(app: &App, texts: &Texts) -> Vec<Item> {
    let here = Item::stay("machine-here", &icons::MONITOR, texts.this_device, |app, tx| {
        app.add_on(None, tx);
    });
    let others = app.others.all.iter().filter(|it| it.reach == Reach::Connected);
    let others = others.map(|it| {
        let address = it.address.clone();
        let name = app.name_of(&Some(address.clone())).to_owned();
        Item::stay(format!("machine-{address}"), &icons::SERVER, name, move |app, tx| {
            app.add_on(Some(address.clone()), tx);
        })
    });
    [here].into_iter().chain(others).collect()
}

/// A text with the names of a server and of what it takes.
pub fn named(text: &str, host: &str, hint: &str) -> String {
    text.replace("{host}", host).replace("{hint}", hint)
}

pub fn sources(app: &App, texts: &Texts) -> Vec<Item> {
    let opens = |key: &str, glyph, name: &str, about: &str, view| {
        let item = Item::stay(key, glyph, name, move |app, tx| app.palette_forth(view, tx));
        item.about(about)
    };
    let mut items = vec![
        opens(
            "source-new",
            &icons::FOLDER_GIT_2,
            texts.create_project,
            texts.create_project_detail,
            View::Name,
        ),
        opens(
            "source-folder",
            &icons::FOLDER_PLUS,
            texts.local_folder,
            texts.local_folder_detail,
            View::Folder,
        ),
        opens("source-url", &icons::LINK, texts.git_url, texts.git_url_detail, View::Address(None)),
    ];
    items.extend(HostKind::ALL.into_iter().filter(|it| app.state.repos.offers(*it)).map(|host| {
        let (name, hint) = (host.name(), hosts::hint(host));
        let view = View::Address(Some(host));
        let title = texts.host_repository.replace("{}", name);
        let mut item = opens(
            &format!("source-{host:?}"),
            &icons::LINK,
            &title,
            &named(texts.host_detail, name, hint),
            view,
        );
        item.sign = Sign::Host(host);
        item
    }));
    items
}

/// What else one can do than writing a name.
pub fn instead(texts: &Texts) -> Vec<Item> {
    let item = Item::stay("existing", &icons::FOLDER_PLUS, texts.add_existing, |app, tx| {
        // From there the name may have been asked for.
        let before = app.palette.as_ref().and_then(|it| it.way.iter().nth_back(1));
        if before.is_some_and(|it| it.0 == View::Sources) {
            app.palette_back();
        } else {
            app.palette_forth(View::Sources, tx);
        }
    });
    vec![item.about(texts.add_existing_detail)]
}

pub fn folders(app: &App) -> Vec<Item> {
    let Some(palette) = &app.palette else { return Vec::new() };
    let above = palette.folder().and_then(|it| it.as_ref().ok()).and_then(|it| it.above.clone());
    let up = above.map(|_| Item::stay("above", &icons::CORNER_LEFT_UP, "..", |app, tx| app.folder_above(tx)));
    let inside = palette.folders().into_iter().map(|name| {
        let into = name.to_owned();
        Item::stay(format!("in-{name}"), &icons::FOLDER, name, move |app, tx| app.folder_below(&into, tx))
    });
    up.into_iter().chain(inside).collect()
}

impl App {
    /// The list that adding a project begins with: the computers where there are several.
    pub fn where_to_add(&self) -> View {
        let several = self.others.all.iter().any(|it| it.reach == Reach::Connected);
        if several { View::Machines } else { View::Sources }
    }

    pub fn add_project_from(&mut self, tx: &mut Tx) {
        self.open_palette(Some(self.where_to_add()), tx);
    }

    /// The folders of another computer are all that can be added from here.
    pub fn add_on(&mut self, machine: Option<Arc<str>>, tx: &mut Tx) {
        let view = if machine.is_some() { View::Folder } else { View::Sources };
        if let Some(palette) = &mut self.palette {
            palette.adding = Adding { machine, ..Adding::default() };
        }
        self.palette_forth(view, tx);
    }

    /// What stands in the field when a list opens.
    pub fn palette_begins(&self, view: View) -> String {
        let Some(palette) = &self.palette else { return String::new() };
        let folder = |it: PathBuf| {
            let path = it.to_string_lossy().into_owned();
            let sign = std::path::MAIN_SEPARATOR;
            if path.ends_with(sign) { path } else { format!("{path}{sign}") }
        };
        match view {
            View::Folder | View::Rehome(_) if palette.adding.machine.is_some() => "~/".into(),
            View::Folder | View::Rehome(_) => folder(self.projects_folder()),
            View::Target => folder_of(self, &palette.adding.address).to_string_lossy().into_owned(),
            _ => String::new(),
        }
    }

    fn write_path(&mut self, path: String, tx: &mut Tx) {
        if let Some(palette) = &mut self.palette {
            palette.search = TextEdit::new(path);
            palette.line = None;
        }
        self.look_in_folder();
        tx.focus(super::SEARCH, false);
    }

    fn folder_above(&mut self, tx: &mut Tx) {
        let Some(palette) = &self.palette else { return };
        let Some(Ok(Folder { above: Some(above), .. })) = palette.folder() else { return };
        self.write_path(inside(above, palette.pinned().as_deref()), tx);
    }

    fn folder_below(&mut self, name: &str, tx: &mut Tx) {
        let Some(palette) = &self.palette else { return };
        let Some(Ok(folder)) = palette.folder() else { return };
        self.write_path(inside(&below(&folder.path, name), palette.pinned().as_deref()), tx);
    }

    /// Goes on writing the name that was begun, if there is only one.
    pub fn complete_folder(&mut self, tx: &mut Tx) {
        let Some(palette) = &self.palette else { return };
        let chosen = palette.line.and_then(|at| folders(self).into_iter().nth(at));
        if let Some(super::items::Does::Stay(go)) = chosen.map(|it| it.does) {
            return go(self, tx);
        }
        if let [only] = palette.folders()[..] {
            let only = only.to_owned();
            self.folder_below(&only, tx);
        }
    }

    /// Asks what is in the folder that is written, once for each.
    pub fn look_in_folder(&mut self) {
        let Some(palette) = &mut self.palette else { return };
        let of = split(&palette.search.text).0;
        if palette.browses() && palette.adding.asked.as_deref() != Some(of) {
            let of = of.to_owned();
            if let Some(link) = &self.link {
                link.folder(palette.adding.machine.as_deref(), of.clone());
            }
            (palette.adding.asked, palette.adding.found) = (Some(of), None);
        }
    }

    pub fn folder_known(&mut self, machine: Option<&str>, path: &str, result: Result<Folder, Failure>) {
        let Some(palette) = &mut self.palette else { return };
        if palette.adding.asked.as_deref() != Some(path) || palette.adding.machine.as_deref() != machine {
            return;
        }
        palette.adding.found = Some(result);
        if palette.adding.taken {
            self.take_place();
        }
    }

    /// Whether what is written is enough.
    pub fn can_submit(&self) -> bool {
        let Some(palette) = &self.palette else { return false };
        match palette.view() {
            Some(View::Name) => name_of(Kind::Empty, &palette.search.text).is_some(),
            Some(View::Address(host)) => {
                let address = whole_address(&palette.search.text, host);
                palette.adding.reaching.is_none() && name_of(Kind::Clone, &address).is_some()
            }
            Some(View::Rehome(_)) => palette.place().is_some_and(|it| it.1),
            _ if palette.browses() => {
                palette.place().is_some_and(|it| it.1 || palette.adding.machine.is_none())
            }
            _ => false,
        }
    }

    pub fn submit_palette(&mut self, tx: &mut Tx) {
        let ready = self.can_submit();
        let Some(palette) = &mut self.palette else { return };
        match palette.view() {
            Some(View::Name) if ready => {
                let (folder, hosted) = (palette.search.text.trim().to_owned(), palette.hosted());
                self.palette = None;
                let folder = self.projects_folder().join(folder).to_string_lossy().into_owned();
                self.make(None, folder, hosted);
            }
            Some(View::Address(host)) if ready => {
                let address = whole_address(&palette.search.text, host);
                match (host, &self.link) {
                    (Some(host), _) if hosts::lacks_parts(host, &address) => {
                        let texts = self.spoken();
                        let about = texts.whole_name_first.replacen("{}", hosts::hint(host), 1);
                        self.say(texts.name_incomplete.to_owned(), Some(about), Tone::Warning);
                    }
                    (Some(_), Some(link)) => {
                        link.reach(address.clone());
                        palette.adding.reaching = Some(address);
                    }
                    _ => {
                        palette.adding.address = address;
                        self.palette_forth(View::Target, tx);
                    }
                }
            }
            _ if palette.is_reading() => palette.adding.taken = true,
            _ if palette.browses() => self.take_place(),
            _ => {}
        }
    }

    /// The server said whether it has the repository that is to be cloned.
    pub fn repository_reached(&mut self, address: &str, result: Result<(), Failure>) {
        let Some(palette) = &mut self.palette else { return };
        // Whoever typed on or went back does not wait for it any more.
        if palette.adding.reaching.as_deref() != Some(address) {
            return;
        }
        palette.adding.reaching = None;
        match (result, palette.view()) {
            (Ok(()), Some(View::Address(_))) => {
                palette.adding.address = address.to_owned();
                self.palette_enter(View::Target);
            }
            (Err(problem), _) => {
                let texts = self.spoken();
                let why = reason::said(&problem, texts);
                self.say(texts.not_reached.to_owned(), Some(why), Tone::Warning);
            }
            _ => {}
        }
    }

    /// The folder that is written becomes a project, or the place of a copy.
    fn take_place(&mut self) {
        if !self.can_submit() {
            return;
        }
        let Some((path, there)) = self.palette.as_ref().and_then(Palette::place) else { return };
        let Some(palette) = self.palette.take() else { return };
        match palette.view() {
            Some(View::Target) => self.make(Some(palette.adding.address), path, None),
            Some(View::Rehome(project)) => self.rehome(project, path),
            _ if there => self.add_project_at(&path, palette.adding.machine.as_ref()),
            _ => self.make(None, path, None),
        }
    }

    /// The system's own way to choose a folder.
    pub fn pick_in_system(&mut self, tx: &mut Tx) {
        let Some(palette) = &self.palette else { return };
        let directory = palette.folder().and_then(|it| it.as_ref().ok()).map(|it| PathBuf::from(&it.path));
        let (pinned, view) = (palette.pinned(), palette.view());
        let options = FileDialogOptions { directory, ..FileDialogOptions::default() };
        tx.open_folder(options, move |app: &mut App, chosen, tx| match chosen {
            Ok(Some(folder)) if pinned.is_some() => {
                app.write_path(inside(&folder.to_string_lossy(), pinned.as_deref()), tx);
            }
            Ok(Some(folder)) => {
                app.palette = None;
                match view {
                    Some(View::Rehome(project)) => {
                        app.rehome(project, folder.to_string_lossy().into_owned());
                    }
                    _ => app.add_project(&folder),
                }
            }
            Ok(None) => {}
            Err(error) => app.problem = Some(own(&error)),
        });
    }
}

/// A path that goes on in the folder, with the name that belongs at its end.
fn inside(folder: &str, name: Option<&str>) -> String {
    below(folder, name.unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_is_told_from_words() {
        assert!(is_path("~/code") && is_path(r"~\code"));
        assert!(!is_path("~") && !is_path("code/app") && !is_path("a:b") && !is_path(""));
        assert_eq!(is_path(r"C:\code"), cfg!(windows));
        assert_eq!(is_path("/srv"), !cfg!(windows));
        assert_eq!(split("~/code/ap"), ("~/code/", "ap"));
        assert_eq!(split("ap"), ("", "ap"));
    }

    #[test]
    fn what_is_written_is_one_of_the_folders_or_a_new_one() {
        let found = Folder {
            path: "/work".into(),
            above: Some("/".into()),
            folders: vec!["app".into(), "apples".into(), "tool".into()],
        };
        let of = |typed: &str| Palette {
            search: TextEdit::new(typed),
            way: vec![(View::Folder, TextEdit::default())],
            adding: Adding { asked: Some("~/".into()), found: Some(Ok(found.clone())), ..Adding::default() },
            ..Palette::default()
        };
        assert_eq!(of("~/ap").folders(), ["app", "apples"]);
        assert_eq!(of("~/ap").place(), Some(("/work/ap".into(), false)));
        assert_eq!(of("~/app").place(), Some(("/work/app".into(), true)));
        assert_eq!(of("~/").place(), Some(("/work".into(), true)));
        assert_eq!(of("~/.config").place(), Some(("/work/.config".into(), true)));
        // The very name comes before one that means the same on some systems.
        let mut both = of("~/tool");
        let folders = vec!["Tool".into(), "tool".into()];
        both.adding.found = Some(Ok(Folder { folders, ..found.clone() }));
        assert_eq!(both.place(), Some(("/work/tool".into(), true)));
        // Another computer may tell them apart.
        both.search = TextEdit::new("~/TOOL");
        both.adding.machine = Some("anna@server".into());
        assert_eq!(both.place(), Some(("/work/TOOL".into(), false)));
        // Another folder than the listed one.
        assert_eq!(of("~/app/").place(), None);
        assert!(of("~/app/").is_reading());
    }
}
