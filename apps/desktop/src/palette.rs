//! One list for every thread and everything the window can do, searched by typing. Its looks, its order and what it
//! finds first are those of T3 Code and DevBench, see THIRD_PARTY_NOTICES.md.

mod actions;
mod items;
mod places;
mod rank;
mod search;
mod thread;
mod view;

use crucible_kit::Texts;
use crucible_proto::{Command, Said, ThreadId};
use rune::{Key, KeyEvent, TextEdit, Tx};

use crate::app::App;
use crate::overview;
use crate::said::Seeker;
use crate::shortcuts::Shortcut;
use items::{Does, End, Group};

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
    /// The line the arrow keys are on.
    line: usize,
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
    Themes,
    Brightness,
}

impl Palette {
    fn view(&self) -> Option<View> {
        self.way.last().map(|it| it.0)
    }

    /// What is looked for in the messages, if anything is.
    fn words(&self) -> Option<&str> {
        let words = self.search.text.trim();
        let long = words.chars().count() >= LETTERS && !words.starts_with('>');
        (long && self.way.is_empty()).then_some(words)
    }
}

/// What is there before anything is typed.
fn first(app: &App, texts: &Texts) -> Vec<Group> {
    let mut groups = vec![Group { name: texts.actions, items: actions::actions(app, texts) }];
    let items = places::recent(app, texts);
    groups.extend((!items.is_empty()).then_some(Group { name: texts.recent_threads, items }));
    groups
}

fn list(app: &App, view: View, texts: &Texts) -> Group {
    let (name, items) = match view {
        View::Where => (texts.projects, places::begin_in(app, texts)),
        View::Snooze(id) => (texts.snooze, thread::snoozes(app, id, texts)),
        View::Settling(id) => (texts.auto_settle, thread::settling(app, id, texts)),
        View::Copies(id) => (texts.copy, thread::copies(app, id, texts)),
        View::Themes => (texts.change_theme, places::themes(app, texts)),
        View::Brightness => (texts.change_brightness, places::brightness(app, texts)),
    };
    Group { name, items }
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
        let way = view.map(|it| (it, TextEdit::default())).into_iter().collect();
        self.palette = Some(Palette { way, ..Palette::default() });
        self.look_at_waiting_pulls();
        tx.focus_when_shown(SEARCH, false);
    }

    /// Asks where the new thread works, unless there is only one answer.
    pub fn ask_where(&mut self, tx: &mut Tx) {
        if self.place().is_none() && overview::offered(self).len() > 1 {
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
            Key::Escape => self.palette = None,
            Key::Backspace if empty && !palette.way.is_empty() => self.palette_back(),
            Key::Up | Key::Down => {
                let keys = self.palette_keys(texts);
                if keys.is_empty() {
                    return true;
                }
                let step = if key.key == Key::Up { keys.len() - 1 } else { 1 };
                let line = (line + step) % keys.len();
                self.point_in_palette(line);
                tx.scroll_into_view(keys[line].clone());
            }
            Key::Enter => {
                let groups = search::groups(self, palette, texts);
                let item = groups.into_iter().flat_map(|it| it.items).nth(line);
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
            if let Some(End::Pin(project, pinned)) = items().nth(palette.line).map(|it| it.end) {
                self.run(Command::PinProject { project, pinned: !pinned });
            }
            return true;
        }
        if palette.view() != Some(View::Where) {
            return false;
        }
        let Some(at) = (1..=9).find(|it| self.means(key, Shortcut::Jump(*it), tx)) else { return false };
        if let Some(item) = items().nth(usize::from(at) - 1) {
            self.follow(item.does, texts, tx);
        }
        true
    }

    fn palette_keys(&self, texts: &'static Texts) -> Vec<String> {
        let groups = self.palette.iter().flat_map(|it| search::groups(self, it, texts));
        groups.flat_map(|it| it.items).map(|it| it.key).collect()
    }

    fn point_in_palette(&mut self, line: usize) {
        if let Some(palette) = &mut self.palette {
            palette.line = line;
        }
    }

    /// The list before this one, with what was looked for in it.
    fn palette_back(&mut self) {
        if let Some(palette) = &mut self.palette
            && let Some((_, search)) = palette.way.pop()
        {
            (palette.search, palette.line) = (search, 0);
        }
    }

    fn follow(&mut self, does: Does, texts: &'static Texts, tx: &mut Tx) {
        let Some(palette) = &mut self.palette else { return };
        match does {
            Does::Open(view) => {
                palette.way.push((view, std::mem::take(&mut palette.search)));
                palette.line = 0;
                tx.focus(SEARCH, false);
            }
            Does::Act(act) => {
                self.palette = None;
                act(self, texts, tx);
            }
        }
    }

    /// Other words start at the first line again.
    fn palette_typed(&mut self) {
        self.point_in_palette(0);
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
            palette.asked = false;
            self.look_through_messages();
        }
    }
}
