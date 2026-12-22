//! The pull requests and the issues of a project as tabs beside a chat: a search, a filter by state, and the lines
//! of the page of all projects. Each line opens as a tab of its own.

use crucible_kit::{Button, Kind, Look, Size};
use crucible_proto::{ThreadId, Time};
use crucible_theme::{font, icons};
use rune::{El, Icon, LoopSpec, ScrollSpec, TextEdit, Tx, col, row, text};
use rune_kit::{Menu, MenuItem, MenuState};

use super::Tab;
use crate::app::App;
use crate::pull_list::filters::{lead, sign};
use crate::pull_list::page::Search;
use crate::{issue_list, pull_list};

/// How long the user has to stop typing before the forge is asked.
const PAUSE: Time = 300;
/// How often the list in sight is asked for again.
const AGAIN: Time = 2 * 60_000;

/// What one of the lists shows. `W` is what its page can be asked for.
#[derive(Debug, Default)]
pub struct List<W> {
    pub search: TextEdit,
    pub wanted: W,
    /// How many times more were asked for.
    pub more: u16,
    pub states: MenuState,
    /// When what was typed is asked for.
    pub due: Option<Time>,
    /// When it was asked for last.
    pub asked: Time,
}

/// The lists of the open thread.
#[derive(Debug, Default)]
pub struct Lists {
    pub pulls: List<pull_list::Wanted>,
    pub issues: List<issue_list::Wanted>,
}

impl<W> List<W> {
    /// What was typed is asked for after a pause.
    pub fn typed(&mut self, now: Time) {
        (self.more, self.due) = (0, Some(now + PAUSE));
    }

    /// Whether it is time to ask, or how long it still takes.
    fn waits(&self, now: Time) -> Option<Time> {
        let next = self.asked + AGAIN;
        let due = self.due.map_or(next, |it| it.min(next));
        (due > now).then(|| due - now)
    }
}

impl App {
    /// The lists of the thread that is left are put away, and those of the one that is opened are taken out.
    pub(super) fn put_lists_away(&mut self, thread: Option<ThreadId>) {
        let lists = std::mem::take(&mut self.lists);
        if let Some(thread) = thread {
            self.lists_away.insert(thread, lists);
        }
    }

    pub(super) fn take_lists_out(&mut self) {
        self.lists = self.open.and_then(|it| self.lists_away.remove(&it)).unwrap_or_default();
    }

    /// Asks when the user stops typing, and now and then while a list is in sight.
    pub fn keep_lists(&mut self, now: Time, tx: &mut Tx) {
        if !self.beside() {
            return;
        }
        let waits = match self.panel.shown {
            Tab::Pulls => self.lists.pulls.waits(now),
            Tab::Issues => self.lists.issues.waits(now),
            _ => return,
        };
        match (waits, self.panel.shown) {
            (Some(pause), _) => tx.wake_after(std::time::Duration::from_millis(pause)),
            (None, Tab::Pulls) => self.look_at_pulls_beside(),
            (None, _) => self.look_at_issues_beside(),
        }
    }
}

/// One of the states a list can be narrowed to.
pub struct State {
    pub glyph: &'static Icon,
    pub name: &'static str,
    pub on: bool,
    pub choose: fn(&mut App),
}

/// What both lists have above and below their lines.
pub struct Frame<'a> {
    pub key: &'static str,
    pub search: Search<'a>,
    pub menu: (&'a MenuState, fn(&mut App) -> &mut MenuState),
    pub states: Vec<State>,
    /// The forge is asked.
    pub busy: bool,
    pub again: fn(&mut App),
    pub again_said: &'static str,
    /// To the page of all projects.
    pub page: fn(&mut App),
    pub page_said: &'static str,
    pub new: Option<fn(&mut App, &mut Tx)>,
    pub more: Option<fn(&mut App)>,
}

impl Frame<'_> {
    pub fn build(self, look: &Look, lines: Vec<El>, layer: &mut Vec<El>) -> El {
        let texts = look.texts;
        let states = states(self.key, self.menu, self.states, look, layer);
        let button = |glyph, said| Button::sign(glyph, said).kind(Kind::GhostMuted).size(Size::Sm);
        let new = self.new.map(|new| button(&icons::PLUS, texts.issue_new).build(look, new).key("new"));
        let again = button(&icons::REFRESH, self.again_said).sign_size(14.0).enabled(!self.busy);
        let again = again.build(look, self.again).key("again");
        let again = if self.busy { again.looping(LoopSpec::rotation(1.0)) } else { again };
        let page = button(&icons::MAXIMIZE_2, self.page_said).sign_size(14.0);
        let tools = row()
            .key("tools")
            .w_full()
            .px(12.0)
            .py(8.0)
            .gap(4.0)
            .center_y()
            .flex_wrap()
            .child(self.search.build(look).w(0.0).min_w(160.0).grow(1.0))
            .child(states)
            .children(new)
            .child(again)
            .child(page.build(look, self.page).key("page"));
        let more = self.more.map(|more| {
            let button = Button::new(if self.busy { texts.loading } else { texts.load_more });
            let button = button.kind(Kind::GhostMuted).size(Size::Sm).enabled(!self.busy);
            row().key("further").w_full().px(6.0).child(button.build(look, more).key("more"))
        });
        let list = col()
            .key("list")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .px(6.0)
            .pb(12.0)
            .gap(2.0)
            .scroll(ScrollSpec::default())
            .children(lines)
            .children(more);
        col().key(self.key).w_full().grow(1.0).min_h(0.0).child(tools).child(list)
    }
}

fn states(
    key: &str,
    (state, open): (&MenuState, fn(&mut App) -> &mut MenuState),
    all: Vec<State>,
    look: &Look,
    layer: &mut Vec<El>,
) -> El {
    let said = look.texts.filter_state;
    let now = all.iter().find(|it| it.on).map_or("", |it| it.name);
    let face = Button::new(now).after(&icons::CHEVRON_DOWN).kind(Kind::GhostMuted).size(Size::Sm);
    let face = face.said(said).on(state.is_open()).face(look);
    let menu = Menu::new(format!("{key}-states")).label(said).trigger(face).open_state(state, open);
    let item = |it: State| {
        let item = MenuItem::new(it.name).key(it.name).lead(lead(sign(look, it.glyph)));
        item.selected(it.on).on_select(it.choose)
    };
    all.into_iter().map(item).fold(menu, Menu::item).build(&look.theme.kit, layer)
}

/// A line that says why there is nothing, or what went wrong.
pub fn note(said: &str, failed: bool, look: &Look) -> El {
    let t = &look.theme.t;
    let words = text(said.to_owned());
    let words = if failed {
        words.font(font::SMALL).color(t.destructive)
    } else {
        words.font(font::UI).color(t.muted_foreground)
    };
    row().key(format!("note-{said}")).w_full().px(12.0).py(4.0).child(words.wrap().shrink())
}
