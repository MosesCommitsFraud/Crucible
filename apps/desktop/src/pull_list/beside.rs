//! The pull requests of the thread's project, beside its chat.

use crucible_kit::{Look, Size};
use crucible_proto::ProjectId;
use rune::{El, TextEdit};

use super::order::State;
use super::page::{Search, apart, ghosts, is_narrow, unavailable_with};
use super::{MOST, STEP, filters, row};
use crate::app::App;
#[cfg(test)]
use crate::link::PullsAsked;
use crate::reason;
use crate::tabs::lists::{self, Frame, note};

impl App {
    /// Asks for what the list wants to know.
    pub fn look_at_pulls_beside(&mut self) {
        let Some(project) = self.project() else { return };
        let (whole, found) = self.lists.pulls.wanted.searches();
        let most = (STEP * (self.lists.pulls.more + 1)).min(MOST);
        for query in std::iter::once(&whole).chain(&found) {
            self.ask_for_pulls(project, query, most);
        }
        (self.lists.pulls.asked, self.lists.pulls.due) = ((self.clock)(), None);
    }

    fn typed_pulls_beside(&mut self) {
        let now = (self.clock)();
        let list = &mut self.lists.pulls;
        if list.search.text != list.wanted.words {
            list.wanted.words.clone_from(&list.search.text);
            list.typed(now);
        }
    }

    fn want_pulls_beside(&mut self, state: State) {
        (self.lists.pulls.wanted.state, self.lists.pulls.more) = (state, 0);
        self.look_at_pulls_beside();
    }

    /// Whether an answer to what the list shows is on its way.
    fn asks_pulls_beside(&self, project: ProjectId) -> bool {
        let (whole, found) = self.lists.pulls.wanted.searches();
        let asks = |query| self.pull_list.answer(project, query).is_some_and(|it| it.asking);
        asks(&whole) || found.as_ref().is_some_and(asks)
    }
}

#[cfg(test)]
impl App {
    /// What the list wants to know, for whoever answers in place of a daemon.
    pub fn asked_pulls_beside(&self) -> Vec<PullsAsked> {
        let list = &self.lists.pulls;
        let (whole, found) = list.wanted.searches();
        let most = STEP * (list.more + 1);
        std::iter::once(whole).chain(found).map(|query| PullsAsked { query, most }).collect()
    }
}

/// `room` is how wide the panel is.
pub fn beside(app: &App, look: &Look, room: f32, layer: &mut Vec<El>) -> El {
    let (texts, list) = (look.texts, &app.lists.pulls);
    let project = app.project();
    let shown = app.pulls_for(&list.wanted, project.into_iter(), list.more);
    let busy = project.is_some_and(|it| app.asks_pulls_beside(it));
    let words = list.wanted.asked().words;
    let failed = shown.failed.map(|it| reason::said(it, texts));
    let mut entries: Vec<_> = shown.groups.into_iter().flat_map(|it| it.entries).collect();
    entries.sort_by_key(|it| std::cmp::Reverse(it.pull.updated));
    let no_forge = project.is_some_and(|it| app.has_no_pulls(it));
    let lines = if entries.is_empty() && shown.asking {
        vec![ghosts(look, 7, texts.loading_pulls)]
    } else if let Some(failed) = failed.as_deref().filter(|_| entries.is_empty()) {
        let retry = crucible_kit::Button::new(texts.retry).size(Size::Sm).enabled(!busy);
        vec![unavailable_with(failed, retry.build(look, App::look_at_pulls_beside).key("retry"), look)]
    } else {
        let none = if no_forge {
            texts.no_pulls_for_project
        } else if words.trim().is_empty() {
            texts.no_pulls_filtered
        } else {
            texts.no_issue_matches
        };
        let none = entries.is_empty().then(|| note(none, false, look));
        let failed = failed.map(|it| note(&it, true, look));
        let wide = (room - 12.0, is_narrow(room));
        let lines = apart(entries.iter().map(|it| row::line(app, it, &words, wide, look)), look);
        failed.into_iter().chain(none).chain(lines).collect()
    };
    let states = filters::states(list.wanted.state, look).into_iter().map(|(state, glyph, name, on)| {
        let choose: fn(&mut App) = match state {
            State::All => |app| app.want_pulls_beside(State::All),
            State::Open => |app| app.want_pulls_beside(State::Open),
            State::Closed => |app| app.want_pulls_beside(State::Closed),
            State::Merged => |app| app.want_pulls_beside(State::Merged),
        };
        lists::State { glyph, name, on, choose }
    });
    let search = Search {
        words: &list.search,
        key: PULLS_BESIDE,
        label: texts.search_pulls,
        example: texts.search_pulls,
        busy: !words.is_empty() && (list.due.is_some() || busy),
        edit: |app: &mut App| -> &mut TextEdit { &mut app.lists.pulls.search },
        typed: App::typed_pulls_beside,
        ask: App::look_at_pulls_beside,
    };
    let frame = Frame {
        key: "pulls-beside",
        search,
        menu: (&list.states, |app| &mut app.lists.pulls.states),
        states: states.collect(),
        busy,
        again: App::look_at_pulls_beside,
        again_said: texts.refresh_pulls,
        page: App::show_pulls,
        page_said: texts.open_pulls,
        new: None,
        more: (shown.more && STEP * (list.more + 1) < MOST).then_some(|app: &mut App| {
            app.lists.pulls.more += 1;
            app.look_at_pulls_beside();
        }),
    };
    frame.build(look, lines, layer)
}

/// The field for its search.
pub const PULLS_BESIDE: &str = "pulls-beside-search";
