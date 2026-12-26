//! The files of the open thread, as far as the daemon and other programs are needed for them.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crucible_files::{Access, Change, Programs, browser, is_outside, unescaped};
use crucible_kit::{Link, Look, Place, Texts, split_path};
use crucible_proto::{Attachment, Content, Failure, Files, Found, Reason, Strictly, ThreadId};
use rune::{El, FileDialogOptions, Tx};
use serde::{Deserialize, Serialize};

use crate::afar::{OPENED, PICTURE, joined};
use crate::app::App;
use crate::attach::can_show;
use crate::enlarged::Enlarged;
use crate::field::chips;
use crate::info::place::program;
use crate::outside;
use crate::previews;
use crate::reason::{own, said};
use crate::tabs::{Name, Tab};

const FILES: Access<App> = Access {
    read: |app| &app.files,
    write: |app| &mut app.files,
    open: App::open_file,
    folder: App::go_to_folder,
    search: App::search_contents,
    project: App::files_name,
    refresh: Some(App::look_at_files),
    keep_copy: Some(App::keep_copy),
    open_with: App::open_with,
    reveal: |app, path, tx| {
        if let Some(path) = app.full_path(path) {
            let _ = tx.reveal_path(path);
        }
    },
    full_path: App::whole_path,
    root: |app| app.thread().map(|it| it.workdir.clone()),
    mention: chips::file,
    add_to_chat: |app, path, tx| app.add_to_draft(&format!("{} ", chips::file(path)), tx),
    change: |app, change| {
        if let (Some(thread), Some(link)) = (app.open, &app.link) {
            link.change_file(thread, change);
        }
    },
    trash: App::trash_file,
    picture: |app, path, version| {
        let path = app.full_path(path).filter(|it| can_show(it))?;
        app.pictures.large(&app.file_here(&path.to_string_lossy(), Some(version), OPENED)?, version)
    },
    pictured: |app, path| {
        let path = app.full_path(path).filter(|it| can_show(it))?;
        app.pictures.get(&app.file_here(&path.to_string_lossy(), None, PICTURE)?.to_string_lossy())
    },
    offer_picture: Some(App::offer_file_picture),
    inline: |app, name, bytes| app.pictures.part(name, bytes),
    enlarge: |app, path| {
        if let Some(path) = app.full_path(path).map(|it| it.to_string_lossy().into_owned()) {
            let image = Attachment { name: split_path(&path).1.to_owned(), path, image: true };
            app.enlarged = Some(Enlarged::new(vec![image], 0, false));
        }
    },
    preview: previews::preview,
    browse: Some(previews::page::browse),
    follow: App::follow_link,
    offer_link: App::offer_link,
    enlarge_diagram: |app, source| app.enlarged_diagram = Some(source),
    said,
    writable: true,
};

/// Another program for files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Editor {
    pub kind: EditorKind,
    pub path: PathBuf,
}

/// The editors that are looked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EditorKind {
    Code,
    Cursor,
    Zed,
    Sublime,
    Xcode,
    /// Where the system shows folders.
    Folder,
}

impl EditorKind {
    pub fn name(self, texts: &Texts) -> &'static str {
        match self {
            Self::Code => "Visual Studio Code",
            Self::Cursor => "Cursor",
            Self::Zed => "Zed",
            Self::Sublime => "Sublime Text",
            Self::Xcode => "Xcode",
            Self::Folder if cfg!(windows) => texts.file_explorer,
            Self::Folder if cfg!(target_os = "macos") => "Finder",
            Self::Folder => texts.files_program,
        }
    }
}

/// Files are read again and again, and an older answer may come after a newer one. It would tell the user that
/// someone else changed the file.
#[derive(Default)]
pub struct Reads {
    asked: u64,
    /// The first question whose answer still counts, for each file.
    counts: HashMap<String, u64>,
}

impl Reads {
    fn ask(&mut self) -> u64 {
        self.asked += 1;
        self.asked
    }

    fn is_old(&mut self, path: &str, asked: u64) -> bool {
        let counts = self.counts.entry(path.to_owned()).or_default();
        let old = asked < *counts;
        *counts = asked.max(*counts);
        old
    }

    /// What was asked until now may tell of the time before that.
    fn written(&mut self, path: &str) {
        self.counts.insert(path.to_owned(), self.asked + 1);
    }
}

impl App {
    /// The shown tab says which file is open.
    pub fn look_into_files(&mut self) {
        let (tab, tx) = (self.panel.shown, &mut Tx::default());
        let path = if let Tab::File(name) = tab { name.text() } else { "" };
        match path.strip_suffix('/') {
            Some(folder) if self.files.gone_to() != Some(folder) => self.files.go_to_folder(folder, tx),
            None if path.is_empty() && self.files.gone_to().is_none_or(|it| !it.is_empty()) => {
                self.files.close()
            }
            None if !path.is_empty() && self.files.opened() != Some(path) => self.files.open(path, None, tx),
            _ => {}
        }
        self.look_at_files();
    }

    /// The one that is shown, or else the list of all files.
    fn files_tab(&self) -> Tab {
        Some(self.panel.shown).filter(|it| it.is_files()).unwrap_or(Tab::Files)
    }

    /// Shows a folder in the tab that shows its file.
    pub fn go_to_folder(&mut self, path: &str, tx: &mut Tx) {
        let path = &*self.path_here(path);
        if is_outside(path) {
            // It says what it is, and other programs can show it.
            return self.open_file(path, None, tx);
        }
        self.files.go_to_folder(path, tx);
        let tab = if path.is_empty() { Tab::Files } else { Tab::File(Name::of(&format!("{path}/"))) };
        self.panel.turn_into(tab);
    }

    /// The tabs of a file that was moved, or of those in a folder that was.
    fn move_file_tabs(&mut self, from: &str, to: &str) {
        for tab in self.panel.tabs.iter_mut().chain([&mut self.panel.shown]) {
            if let Tab::File(name) = tab
                && let Some(rest) =
                    name.text().strip_prefix(from).filter(|it| it.is_empty() || it.starts_with('/'))
            {
                *tab = Tab::File(Name::of(&format!("{to}{rest}")));
            }
        }
    }

    /// The tabs of a file that is gone. In its place stand the others.
    pub fn drop_file_tabs(&mut self, gone: &str) {
        let within = |tab: &Tab| match tab {
            Tab::File(name) => {
                name.text().strip_prefix(gone).is_some_and(|it| it.is_empty() || it.starts_with('/'))
            }
            _ => false,
        };
        if within(&self.panel.shown) {
            self.panel.turn_into(Tab::Files);
        }
        let gone: Vec<_> = self.panel.tabs.iter().filter(|it| within(it)).copied().collect();
        self.drop_tabs(&gone);
    }

    /// Reads the tree and the open file again, if they are shown.
    pub fn look_at_files(&mut self) {
        if !self.panel.open || !self.panel.shown.is_files() {
            return;
        }
        self.files.contents_moved();
        self.search_contents();
        let (Some(thread), Some(link)) = (self.open, &self.link) else { return };
        // Again after the answer, if it is already asked for.
        if !self.listing.ask(thread) {
            return;
        }
        link.files(thread);
        self.read_opened();
    }

    /// Asks where the words are that the user looks for in all files, unless an answer is still on its way.
    fn search_contents(&mut self) {
        let (Some(thread), Some(link)) = (self.open, &self.link) else { return };
        if let Some((words, how)) = self.files.wanted() {
            link.search(thread, words, how);
        }
    }

    pub fn contents_found(
        &mut self,
        thread: ThreadId,
        words: String,
        how: Strictly,
        result: Result<Found, Failure>,
    ) {
        if self.open != Some(thread) {
            return;
        }
        let found = result.unwrap_or_else(|problem| {
            self.problem = Some(problem);
            Found::default()
        });
        self.files.found(words, how, found);
        // The user may have typed on.
        self.search_contents();
    }

    pub fn file_changed(&mut self, thread: ThreadId, change: Change, result: Result<(), Failure>) {
        if self.open != Some(thread) {
            return;
        }
        match (result, change) {
            (Err(problem), _) => self.problem = Some(problem),
            (Ok(()), Change::Create(path)) => self.files.open(&path, None, &mut Tx::default()),
            (Ok(()), Change::Move { from, to }) => {
                self.files.moved(&from, &to);
                self.move_file_tabs(&from, &to);
            }
        }
        self.look_at_files();
    }

    /// The system keeps it, so nobody has to be asked before.
    fn trash_file(&mut self, path: &str, tx: &mut Tx) {
        if self.elsewhere().is_some() {
            // The trash is the one of this computer.
            self.problem = Some(Reason::OtherMachine.into());
            return;
        }
        let (Some(thread), Some(folder)) = (self.open, self.thread().map(|it| &it.workdir)) else { return };
        let (place, path) = (Path::new(folder).join(path), path.to_owned());
        let asked = tx.trash_paths([place], move |app: &mut App, result, _| {
            if app.open != Some(thread) {
                return;
            }
            match result {
                Ok(()) => {
                    app.files.removed(&path);
                    app.drop_file_tabs(&path);
                }
                Err(error) => app.problem = Some(own(&error)),
            }
            app.look_at_files();
        });
        if let Err(error) = asked {
            self.problem = Some(own(&error));
        }
    }

    /// Looks for words in all files of the open thread.
    pub fn find_contents(&mut self, tx: &mut Tx) {
        self.show_tab(self.files_tab(), tx);
        self.files.find_contents(tx);
        self.search_contents();
    }

    pub fn files_listed(&mut self, thread: ThreadId, result: Result<Files, Failure>) {
        let again = self.listing.answered(thread);
        if self.open != Some(thread) {
            return;
        }
        match result {
            Ok(files) => self.files.list(files),
            Err(problem) => self.files.not_listed(problem),
        }
        if again {
            self.look_at_files();
        }
    }

    pub fn file_read(&mut self, thread: ThreadId, path: &str, asked: u64, content: Result<Content, Failure>) {
        if self.open == Some(thread) && !self.reads.is_old(path, asked) {
            self.files.read(path, content);
        }
    }

    /// Asks what is in the open file. One outside of the project is only read here, where the user has asked for
    /// it, and never by a daemon: those would do it for others too.
    fn read_opened(&mut self) {
        let (Some(thread), Some(path)) = (self.open, self.files.opened().map(str::to_owned)) else { return };
        if is_outside(&path) && self.elsewhere().is_some() {
            return self.files.read(&path, Err(Reason::OutsideProject.into()));
        }
        let Some(link) = &self.link else { return };
        let asked = self.reads.ask();
        if is_outside(&path) {
            link.file_outside(thread, path, asked)
        } else {
            link.file(thread, path, asked)
        }
    }

    /// Shows a file of the open thread, from wherever it is mentioned.
    pub fn open_file(&mut self, path: &str, line: Option<usize>, tx: &mut Tx) {
        let path = &*self.path_here(path);
        self.files.open(path, line, tx);
        // The file takes the place of the list, which stands beside it.
        self.panel.tabs.retain(|it| *it != Tab::Files);
        self.show_tab(Tab::File(Name::of(path)), tx);
        // The list may be on its way already, but this one is not.
        self.read_opened();
    }

    /// Shows what is mentioned somewhere.
    pub fn follow_link(&mut self, link: Link, tx: &mut Tx) {
        self.peek = None;
        match link {
            // Held while clicking, the command key leads out in any case.
            Link::Web(address) if tx.mods().cmd => self.open_outside(&address, tx),
            Link::Web(address) => self.follow_address(address, tx),
            Link::Thread(id) => self.open_named(id.parse().ok(), tx),
            Link::Number(said) => self.follow_number(&said, tx),
            Link::File(Place { path, line }) => {
                let path = self.inside(&path);
                if self.files.is_folder(&path) {
                    self.go_to_folder(&path, tx);
                } else {
                    self.open_file(&path, line, tx);
                }
            }
        }
    }

    /// A path as the thread's files are listed. Others may name it in full, or from a folder in between.
    pub fn inside(&self, path: &str) -> String {
        let (written, read) = (self.path_here(path), self.path_here(&unescaped(path)));
        // Some write a space as `%20`, and a file may be called just that.
        let here = self.elsewhere().is_none();
        let there = |it: &str| match is_outside(it) {
            true => here && outside::is_there(it),
            false => self.files.lists(it),
        };
        let placed = if read != written && !there(&written) && there(&read) { read } else { written };
        let root = self.thread().map(|it| &it.workdir).filter(|_| here && is_outside(&placed));
        let placed = root.and_then(|it| outside::led_in(it, &placed)).unwrap_or(placed);
        self.files.named(&placed).map(str::to_owned).unwrap_or(placed)
    }

    /// The path in the folder of the open thread, or the whole one if it leads out of there.
    fn path_here(&self, path: &str) -> String {
        let Some(thread) = self.thread() else { return path.to_owned() };
        let home = std::env::home_dir().filter(|_| self.elsewhere().is_none());
        outside::placed(&thread.workdir, home.as_deref(), path)
    }

    /// Writes everything that was typed and has not been written yet.
    pub fn save_files(&mut self) {
        let (Some(thread), Some(link)) = (self.open, &self.link) else { return };
        for save in self.files.save() {
            link.save_file(thread, save);
        }
    }

    /// Writes it once the user rests. Says whether the bar has to be drawn again.
    pub fn keep_typed(&mut self, tx: &mut Tx) -> bool {
        let now = tx.clock();
        match self.files.rest(now) {
            Some(0.0) => self.save_files(),
            Some(rest) => tx.wake_after(Duration::from_secs_f64(rest)),
            None => {}
        }
        self.files.poll(now) | self.stand.files.poll(now)
    }

    pub fn file_saved(&mut self, thread: ThreadId, path: &str, result: Result<String, Failure>) {
        if self.open != Some(thread) {
            // It was written while the user went on to another thread.
            if let Some(edits) = self.edits.get_mut(&thread)
                && edits.get_mut(path).is_some_and(|it| it.written(result.as_ref().ok()))
            {
                edits.remove(path);
            }
            return;
        }
        self.files.saved(path, result.as_ref().ok());
        self.reads.written(path);
        if let Some(link) = &self.link {
            link.file(thread, path.to_owned(), self.reads.ask());
        }
        if let Err(problem) = result.map_err(|it| (it.reason != Some(Reason::Moved)).then_some(it)) {
            // The other case is shown above the file.
            self.problem = problem.or(self.problem.take());
        }
    }

    /// Where a file of the thread is, as people read it.
    pub fn whole_path(&self, path: &str) -> String {
        self.full_path(path).map_or_else(|| path.to_owned(), |it| it.to_string_lossy().into_owned())
    }

    /// The same path with the one of the thread's folder before it, in the way of writing of its computer.
    pub fn full_path(&self, path: &str) -> Option<PathBuf> {
        let folder = &self.thread()?.workdir;
        let here = self.elsewhere().is_none();
        Some(if here { Path::new(folder).join(path) } else { joined(folder, path).into() })
    }

    /// What the folder of all files is called: like the project, or else as it is named itself.
    fn files_name(&self) -> String {
        let project = self.project().and_then(|it| self.state.projects.get(&it)).map(|it| it.name.clone());
        let folder = || Some(split_path(self.thread()?.workdir.trim_end_matches(['/', '\\'])).1.to_owned());
        project.or_else(folder).unwrap_or_default()
    }

    /// Writes a file somewhere else too.
    fn keep_copy(&mut self, path: &str, tx: &mut Tx) {
        let name = split_path(path).1.to_owned();
        let from = self.full_path(path);
        let there = from.as_ref().filter(|_| self.elsewhere().is_some());
        let there = there.map(|it| self.whose_file(&it.to_string_lossy()));
        // What is typed here counts, and what is no text is taken as it is.
        let open = self.files.opened() == Some(path);
        let text = self.files.opened_text().filter(|_| open).map(str::to_owned);
        let options = FileDialogOptions { file_name: Some(name), ..FileDialogOptions::default() };
        tx.save_file(options, move |app: &mut App, chosen, _| {
            let to = match chosen {
                Ok(Some(to)) => to,
                Ok(None) => return,
                Err(error) => return app.problem = Some(own(&error)),
            };
            let done = match (text, there, from) {
                (Some(text), ..) => std::fs::write(to, text),
                (None, Some(Some((thread, inside))), _) => return app.bring_copy(thread, inside, to),
                (None, None, Some(from)) => crate::picture_menu::copy(&from, &to),
                (None, Some(None), _) => return app.problem = Some(Reason::OutsideProject.into()),
                _ => return app.problem = Some(Reason::NoFile.into()),
            };
            if let Err(error) = done {
                app.problem = Some(own(&error));
            }
        });
    }

    /// The program that folders are opened in: the one chosen last, as long as it is installed.
    pub fn opens_in(&self) -> EditorKind {
        let there =
            |kind: &EditorKind| *kind == EditorKind::Folder || self.editors.iter().any(|it| it.kind == *kind);
        let first = || self.editors.first().map_or(EditorKind::Folder, |it| it.kind);
        self.settings.editor.filter(there).unwrap_or_else(first)
    }

    /// The same, unless it is the one of the system.
    pub fn editor(&self) -> Option<&Editor> {
        let kind = self.opens_in();
        self.editors.iter().find(|it| it.kind == kind)
    }

    /// The folder of the open thread, or of the project a new one is written for, if it is on this computer.
    pub fn own_folder(&self) -> Option<PathBuf> {
        if self.elsewhere().is_some() {
            return None;
        }
        let project = || self.state.projects.get(&self.project()?).map(|it| &it.root);
        match self.open {
            Some(_) => self.thread().map(|it| &it.workdir),
            None => project(),
        }
        .map(PathBuf::from)
    }

    /// Opens a file in the program that opens the folder too.
    pub fn open_in_usual(&mut self, path: &str, tx: &mut Tx) {
        let kind = self.opens_in();
        self.open_with(path, self.editors.iter().position(|it| it.kind == kind), tx);
    }

    fn open_with(&mut self, path: &str, editor: Option<usize>, tx: &mut Tx) {
        let Some(path) = self.full_path(path) else { return };
        let _ = match editor.and_then(|it| self.editors.get(it)) {
            Some(editor) => {
                self.settings.editor = Some(editor.kind);
                tx.open_paths_with(&editor.path, [path])
            }
            None => tx.open_path(path),
        };
    }
}

pub fn files(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let sign = |at: Option<usize>, side| {
        let kind = at.and_then(|it| app.editors.get(it)).map_or(EditorKind::Folder, |it| it.kind);
        program(kind, side, look)
    };
    let programs = Programs {
        names: app.editors.iter().map(|it| it.kind.name(look.texts)).collect(),
        usual: app.editors.iter().position(|it| it.kind == app.opens_in()),
        sign: &sign,
    };
    browser(app, look, FILES, app.panel_width(), app.elsewhere().is_none().then_some(&programs), layer)
}

/// The editors that are installed, where their installers put them.
pub fn editors() -> Vec<Editor> {
    let home = std::env::home_dir().unwrap_or_default();
    let known = |kind, places: &[PathBuf]| {
        places.iter().find(|it| it.exists()).map(|path| Editor { kind, path: path.clone() })
    };
    EDITORS.iter().filter_map(|(kind, file)| known(*kind, &places(file, &home))).collect()
}

#[cfg(target_os = "macos")]
const EDITORS: &[(EditorKind, &str)] = &[
    (EditorKind::Code, "Visual Studio Code.app"),
    (EditorKind::Cursor, "Cursor.app"),
    (EditorKind::Zed, "Zed.app"),
    (EditorKind::Sublime, "Sublime Text.app"),
    (EditorKind::Xcode, "Xcode.app"),
];

#[cfg(target_os = "macos")]
fn places(app: &str, home: &Path) -> Vec<PathBuf> {
    vec![Path::new("/Applications").join(app), home.join("Applications").join(app)]
}

#[cfg(windows)]
const EDITORS: &[(EditorKind, &str)] = &[
    (EditorKind::Code, r"Microsoft VS Code\Code.exe"),
    (EditorKind::Cursor, r"cursor\Cursor.exe"),
    (EditorKind::Zed, r"Zed\Zed.exe"),
    (EditorKind::Sublime, r"Sublime Text\sublime_text.exe"),
];

#[cfg(windows)]
fn places(program: &str, home: &Path) -> Vec<PathBuf> {
    let everyone = std::env::var_os("ProgramFiles").map(PathBuf::from);
    let mine = home.join(r"AppData\Local\Programs");
    everyone.into_iter().chain([mine]).map(|it| it.join(program)).collect()
}

#[cfg(not(any(target_os = "macos", windows)))]
const EDITORS: &[(EditorKind, &str)] = &[
    (EditorKind::Code, "code"),
    (EditorKind::Cursor, "cursor"),
    (EditorKind::Zed, "zed"),
    (EditorKind::Sublime, "subl"),
];

#[cfg(not(any(target_os = "macos", windows)))]
fn places(program: &str, _: &Path) -> Vec<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path).map(|it| it.join(program)).collect()
}

/// Asks for the same thing only once at a time.
#[derive(Default)]
pub struct Listing(Option<(ThreadId, bool)>);

impl Listing {
    /// Whether to ask now. Otherwise the answer says to ask again.
    fn ask(&mut self, thread: ThreadId) -> bool {
        match &mut self.0 {
            Some((asked, again)) if *asked == thread => {
                *again = true;
                false
            }
            other => {
                *other = Some((thread, false));
                true
            }
        }
    }

    fn answered(&mut self, thread: ThreadId) -> bool {
        self.0.take_if(|it| it.0 == thread).is_some_and(|it| it.1)
    }
}
