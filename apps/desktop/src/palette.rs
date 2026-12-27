//! One list for every thread and everything the window can do, searched by typing. Its looks, its order and what it
//! finds first are those of T3 Code and DevBench, see tools/licenses.toml.

mod actions;
pub mod adding;
mod files;
mod hosting;
mod hosts;
mod items;
mod pictures;
mod places;
mod ports;
pub mod rank;
mod search;
mod thread;
pub mod view;

use std::sync::Arc;

use crucible_kit::Texts;
use crucible_proto::{Command, HostKind, LinkKey, ProjectId, Said, ThreadId};
use rune::{Key, KeyEvent, TextEdit, Tx};

use crate::app::App;
use crate::overview;
use crate::said::Seeker;
use crate::shortcuts::Shortcut;
use items::{Does, End, Group};

pub use adding::Adding;
pub use view::palette;

const SEARCH: &str = "palette-search";
/// Fewer letters are in nearly every message.
const LETTERS: usize = 2;

/// The open palette.
#[derive(Default)]
pub struct Palette {
    pub search: TextEdit,
    /// The lists that took the place of the first one, each with what was typed in the one before.
    way: Vec<(View, TextEdit)>,
    /// The projects as they stood when it was opened.
    projects: Vec<ProjectId>,
    /// The line the arrow keys are on. There is none at first where something is written.
    line: Option<usize>,
    /// Whether it was opened for its first list alone, and closes with it.
    alone: bool,
    /// The pictures of the project whose icon is chosen, once they are known.
    pictures: Option<Vec<String>>,
    pub adding: Adding,
    /// Whether the messages are being looked through.
    asked: bool,
    /// Where these words were said.
    said: Option<(String, Said)>,
}

/// A list behind one of the commands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum View {
    /// Where a new thread works.
    Where,
    Snooze(ThreadId),
    Settling(ThreadId),
    Copies(ThreadId),
    /// Where it can go on.
    Goals(ThreadId),
    Themes,
    Brightness,
    /// On which computer a project is added.
    Machines,
    Sources,
    /// The name of a new project.
    Name,
    /// A folder that becomes a project.
    Folder,
    /// Where a project is whose folder is gone.
    Rehome(ProjectId),
    /// The address of a repository, which may be short for a known kind of server.
    Address(Option<HostKind>),
    /// Where the copy of a repository will be.
    Target,
    Files,
    /// Those of a project, for its icon.
    Pictures(ProjectId),
    /// The ports of other computers that are reached from here.
    Ports,
    /// One of them, by its number here.
    Port(u16),
    /// The thread that something is linked to.
    LinkTo(LinkKey),
    /// The threads that are linked to it.
    LinkedFrom(LinkKey),
}

impl View {
    /// There is no way from it to other lists.
    fn stands_alone(self) -> bool {
        matches!(self, Self::Files | Self::Pictures(_) | Self::LinkTo(_) | Self::LinkedFrom(_))
    }
}

impl Palette {
    fn first_line(&self) -> Option<usize> {
        (!self.writes()).then_some(0)
    }

    pub fn view(&self) -> Option<View> {
        self.way.last().map(|it| it.0)
    }

    /// What is looked for in the messages, if anything is.
    fn words(&self) -> Option<&str> {
        let words = self.search.text.trim();
        let long = words.chars().count() >= LETTERS && !words.starts_with('>');
        (long && self.way.is_empty() && !self.browses()).then_some(words)
    }
}

/// What is there before anything is typed.
fn first(app: &App, texts: &'static Texts) -> Vec<Group> {
    let mut groups = vec![Group { name: texts.actions.into(), items: actions::actions(app, texts) }];
    let items = places::recent(app, texts);
    groups.extend((!items.is_empty()).then_some(Group { name: texts.recent_threads.into(), items }));
    groups
}

fn list(app: &App, view: View, texts: &Texts) -> Group {
    let (name, items) = match view {
        View::Where => {
            let known = app.palette.as_ref().map_or(&[][..], |it| &it.projects);
            (texts.projects, places::begin_in(app, known, texts))
        }
        View::Snooze(id) => (texts.snooze, thread::snoozes(app, id, texts)),
        View::Settling(id) => (texts.auto_settle, thread::settling(app, id, texts)),
        View::Goals(id) => (texts.continue_on, thread::goals(app, id)),
        View::Copies(id) => (texts.copy, thread::copies(app, id, texts)),
        View::Themes => (texts.change_theme, places::themes(app, texts)),
        View::Brightness => (texts.change_brightness, places::brightness(app, texts)),
        View::Machines => (texts.environments, adding::machines(app, texts)),
        View::Sources => (texts.sources, adding::sources(app, texts)),
        View::Name => ("", adding::instead(texts)),
        View::Folder | View::Rehome(_) => (texts.directories, adding::folders(app)),
        View::Target => (texts.clone_where, adding::folders(app)),
        View::Address(_) => ("", Vec::new()),
        View::Files => return files::group(app),
        View::Ports => {
            let known = ports::groups(app, texts).into_iter().flat_map(|it| it.items);
            (texts.ports, known.filter(|it| !it.off).collect())
        }
        View::Port(here) => ("", ports::of_one(app, here, texts)),
        View::Pictures(project) => return pictures::group(app, project),
        View::LinkTo(link) => ("", places::linkable(app, link, texts)),
        View::LinkedFrom(link) => (texts.linked_threads, places::linked(app, link, texts)),
    };
    Group { name: name.into(), items }
}

impl App {
    pub fn toggle_palette(&mut self, tx: &mut Tx) {
        if self.palette.take().is_none() {
            self.open_palette(None, tx);
        }
    }

    /// `view` is the list it begins with, if not the first one.
    pub fn open_palette(&mut self, view: Option<View>, tx: &mut Tx) {
        self.picker = None;
        if self.palette.is_none() {
            self.keep_area(tx);
        }
        let projects = places::order(self);
        let alone = view.is_some_and(View::stands_alone);
        self.palette = Some(Palette { projects, alone, line: Some(0), ..Palette::default() });
        self.look_at_waiting_pulls();
        if let Some(view) = view {
            self.palette_forth(view, tx);
        }
        tx.focus_when_shown(SEARCH, false);
    }

    /// The same for a folder on `machine`, `None` for this computer. There is no way back to another list.
    pub fn open_palette_at(&mut self, view: View, machine: Option<Arc<str>>, tx: &mut Tx) {
        self.open_palette(None, tx);
        if let Some(palette) = &mut self.palette {
            (palette.adding.machine, palette.alone) = (machine, true);
        }
        self.palette_forth(view, tx);
    }

    /// Another list takes the place of the one that is shown.
    fn palette_forth(&mut self, view: View, tx: &mut Tx) {
        self.palette_enter(view);
        tx.focus(SEARCH, false);
    }

    /// The same while the field already has the keys.
    fn palette_enter(&mut self, view: View) {
        let begins = TextEdit::new(self.palette_begins(view));
        let Some(palette) = &mut self.palette else { return };
        palette.way.push((view, std::mem::replace(&mut palette.search, begins)));
        palette.line = palette.first_line();
        match view {
            View::Files => self.look_at_namable(),
            View::Pictures(project) => self.look_for_pictures(project),
            _ => {}
        }
        self.look_in_folder();
        self.look_at_hosts();
    }

    /// The files of the thread or the project, wherever that is.
    pub fn go_to_file(&mut self, tx: &mut Tx) {
        if self.palette.as_ref().is_some_and(|it| it.view() == Some(View::Files)) {
            self.palette = None;
        } else {
            self.open_palette(Some(View::Files), tx);
        }
    }

    /// Asks where the new thread works, unless there is only one answer.
    pub fn ask_where(&mut self, tx: &mut Tx) {
        let limited = !self.list.only.without.is_empty();
        if self.place().is_none() && (limited || overview::offered(self).len() > 1) {
            return self.open_palette(Some(View::Where), tx);
        }
        self.new_thread(self.place());
        self.write(tx);
    }

    /// One without a project, in an empty folder of its own.
    pub fn new_free_thread(&mut self, tx: &mut Tx) {
        self.new_thread(None);
        self.choose_project(None);
        self.write(tx);
    }

    fn palette_key(&mut self, key: &KeyEvent, texts: &'static Texts, tx: &mut Tx) -> bool {
        let Some(palette) = &self.palette else { return false };
        let (line, empty) = (palette.line, palette.search.text.is_empty());
        match key.key {
            Key::Escape if palette.way.is_empty() || palette.alone => self.palette = None,
            Key::Escape => self.palette_back(),
            Key::Backspace if empty && !palette.way.is_empty() && !palette.alone => self.palette_back(),
            Key::Tab if palette.browses() && !key.mods.shift => self.complete_folder(tx),
            // In what is written these lead to its ends.
            Key::Home | Key::End if palette.writes() => return false,
            Key::Up | Key::Down | Key::Home | Key::End if !key.mods.shift => {
                let keys = self.palette_keys(texts);
                if keys.is_empty() {
                    return true;
                }
                let line = match (&key.key, line) {
                    (Key::Up, Some(line)) => (line + keys.len() - 1) % keys.len(),
                    (Key::Down, Some(line)) => (line + 1) % keys.len(),
                    (Key::Home | Key::Down, _) => 0,
                    _ => keys.len() - 1,
                };
                self.point_in_palette(Some(line));
                tx.scroll_into_view(keys[line].clone());
            }
            Key::Enter if palette.writes() && (line.is_none() || key.mods.primary()) => {
                self.submit_palette(tx);
            }
            Key::Enter => {
                let groups = search::groups(self, palette, texts);
                let item = line.and_then(|it| groups.into_iter().flat_map(|it| it.items).nth(it));
                if let Some(item) = item.filter(|it| !it.off) {
                    self.follow(item.does, texts, tx);
                }
            }
            _ => return self.palette_shortcut(key, texts, tx),
        }
        true
    }

    /// The keys of the list in the sidebar mean the lines here.
    fn palette_shortcut(&mut self, key: &KeyEvent, texts: &'static Texts, tx: &mut Tx) -> bool {
        let Some(palette) = &self.palette else { return false };
        let items = || search::groups(self, palette, texts).into_iter().flat_map(|it| it.items);
        if self.means(key, Shortcut::Pin, tx) {
            let item = palette.line.and_then(|it| items().nth(it));
            if let Some(End::Pin(project, pinned)) = item.map(|it| it.end) {
                self.run_for_alike(project, |project| Command::PinProject { project, pinned: !pinned });
            }
            return true;
        }
        if let Some(jump) = (1..=9).map(Shortcut::Jump).find(|it| self.means(key, *it, tx)) {
            if let Some(item) = items().find(|it| it.shortcut == Some(jump)) {
                self.follow(item.does, texts, tx);
            }
            return true;
        }
        // These would do their work out of sight.
        let through = [Shortcut::NewHere, Shortcut::NewFree, Shortcut::CopyThread, Shortcut::Find];
        if through.into_iter().any(|it| self.means(key, it, tx)) {
            self.palette = None;
        }
        false
    }

    fn palette_keys(&self, texts: &'static Texts) -> Vec<String> {
        let groups = self.palette.iter().flat_map(|it| search::groups(self, it, texts));
        groups.flat_map(|it| it.items).map(|it| it.key).collect()
    }

    fn point_in_palette(&mut self, line: Option<usize>) {
        if let Some(palette) = &mut self.palette {
            palette.line = line;
        }
    }

    /// The list before this one, with what was looked for in it.
    fn palette_back(&mut self) {
        if let Some(palette) = &mut self.palette
            && let Some((_, search)) = palette.way.pop()
        {
            palette.search = search;
            palette.adding.back();
            palette.line = palette.first_line();
        }
        self.look_in_folder();
        self.look_through_messages();
    }

    fn follow(&mut self, does: Does, texts: &'static Texts, tx: &mut Tx) {
        match does {
            Does::Open(view) => self.palette_forth(view, tx),
            Does::Stay(go) => go(self, tx),
            Does::Act(act) => {
                self.palette = None;
                act(self, texts, tx);
            }
        }
    }

    /// Other words start at the first line again.
    fn palette_typed(&mut self) {
        if let Some(palette) = &mut self.palette {
            palette.line = palette.first_line();
            (palette.adding.taken, palette.adding.reaching) = (false, None);
        }
        self.load_pictures();
        self.look_in_folder();
        self.look_through_messages();
    }

    /// Asks where the words were said, unless an answer is still on its way.
    fn look_through_messages(&mut self) {
        let Some(palette) = &mut self.palette else { return };
        let Some(words) = palette.words().map(str::to_owned) else { return };
        let known = palette.said.as_ref().is_some_and(|it| it.0 == words);
        if let Some(link) = self.link.as_ref().filter(|_| !palette.asked && !known) {
            palette.asked = true;
            link.search_threads(words, Seeker::Palette, None);
        }
    }

    pub fn palette_found(&mut self, words: String, said: Said) {
        if let Some(palette) = &mut self.palette {
            (palette.asked, palette.said) = (false, Some((words, said)));
            // The user may have typed on.
            self.look_through_messages();
        }
    }

    /// The answer will not come any more.
    pub fn palette_lost(&mut self) {
        if let Some(palette) = &mut self.palette {
            (palette.asked, palette.adding.reaching) = (false, None);
            self.look_through_messages();
        }
    }
}
