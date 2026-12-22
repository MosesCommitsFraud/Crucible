//! The issues of the thread's project, beside its chat.

use crucible_kit::{Button, Look, Size};
use crucible_proto::ProjectId;
use crucible_theme::icons;
use rune::El;

use super::filters::STATES;
use super::row::{self, Shows};
use super::{MOST, STEP, State};
use crate::app::App;
#[cfg(test)]
use crate::link::{IssuesAsked, IssuesOf};
use crate::pull_list::page::{Search, apart, ghosts, is_narrow};
use crate::reason;
use crate::tabs::lists::{self, Frame, note};

impl App {
    /// Asks for what the list wants to know.
    pub fn look_at_issues_beside(&mut self) {
        let Some(project) = self.project() else { return };
        let query = self.lists.issues.wanted.query();
        let most = STEP.saturating_mul(self.lists.issues.more + 1).min(MOST);
        self.ask_for_issues(project, &query, most);
        (self.lists.issues.asked, self.lists.issues.due) = ((self.clock)(), None);
    }

    fn typed_issues_beside(&mut self) {
        let now = (self.clock)();
        let list = &mut self.lists.issues;
        if list.search.text != list.wanted.words {
            list.wanted.words.clone_from(&list.search.text);
            list.typed(now);
        }
    }

    fn want_issues_beside(&mut self, state: State) {
        (self.lists.issues.wanted.state, self.lists.issues.more) = (state, 0);
        self.look_at_issues_beside();
    }

    fn asks_issues_beside(&self, project: ProjectId) -> bool {
        let query = self.lists.issues.wanted.query();
        self.issue_list.of(project).iter().any(|it| it.query == query && it.asking)
    }
}

#[cfg(test)]
impl App {
    /// What the list wants to know, for whoever answers in place of a daemon.
    pub fn asked_issues_beside(&self) -> Option<(IssuesOf, IssuesAsked)> {
        let (project, list) = (self.project()?, &self.lists.issues);
        let asked = IssuesAsked { query: list.wanted.query(), most: STEP * (list.more + 1) };
        Some((self.issues_of(project), asked))
    }
}

/// `room` is how wide the panel is.
pub fn beside(app: &App, look: &Look, room: f32, layer: &mut Vec<El>) -> El {
    let (texts, list) = (look.texts, &app.lists.issues);
    let project = app.project();
    let shown = app.issues_for(&list.wanted, project.into_iter());
    let busy = project.is_some_and(|it| app.asks_issues_beside(it));
    let words = list.wanted.words.trim();
    let group = shown.groups.first();
    let entries = group.map_or(&[][..], |it| it.entries.as_slice());
    let failed = group.and_then(|it| it.failed.first()).map(|it| reason::said(it.1, texts));
    let lines = if entries.is_empty() && shown.asking {
        vec![ghosts(look, 7, texts.loading_issues)]
    } else if let Some(failed) = failed.filter(|_| entries.is_empty()) {
        let retry = Button::new(texts.retry).size(Size::Sm).enabled(!busy);
        let retry = retry.build(look, App::look_at_issues_beside).key("retry");
        vec![crucible_kit::empty(look, &icons::CIRCLE_DOT, texts.issues_unavailable, &failed, Some(retry))]
    } else {
        let none = match group {
            None => texts.no_trackers_why,
            Some(_) if words.is_empty() => texts.no_issues_filtered,
            Some(_) => texts.no_issue_matches,
        };
        let none = entries.is_empty().then(|| note(none, false, look));
        let stale = shown.stale.map(|it| note(&reason::said(it, texts), true, look));
        let shows = Shows { scope: false, keeper: None };
        let wide = (room - 12.0, is_narrow(room));
        let lines = apart(entries.iter().map(|it| row::line(app, it, shows, wide, look)), look);
        stale.into_iter().chain(none).chain(lines).collect()
    };
    let states = STATES.map(|(state, glyph, name)| {
        let choose: fn(&mut App) = match state {
            State::Open => |app| app.want_issues_beside(State::Open),
            State::Closed => |app| app.want_issues_beside(State::Closed),
            State::All => |app| app.want_issues_beside(State::All),
        };
        lists::State { glyph, name: name(texts), on: list.wanted.state == state, choose }
    });
    let search = Search {
        words: &list.search,
        key: ISSUES_BESIDE,
        label: texts.search_issues,
        example: texts.search_issues,
        busy: !words.is_empty() && (list.due.is_some() || busy),
        edit: |app| &mut app.lists.issues.search,
        typed: App::typed_issues_beside,
        ask: App::look_at_issues_beside,
    };
    let more = group.is_some_and(|it| !it.more.is_empty()) && STEP.saturating_mul(list.more + 1) < MOST;
    let frame = Frame {
        key: "issues-beside",
        search,
        menu: (&list.states, |app| &mut app.lists.issues.states),
        states: states.into(),
        busy,
        again: App::look_at_issues_beside,
        again_said: texts.refresh_issues,
        page: App::show_issues,
        page_said: texts.open_issues,
        new: (!app.issue_targets().is_empty()).then_some(App::write_issue),
        more: more.then_some(|app: &mut App| {
            app.lists.issues.more += 1;
            app.look_at_issues_beside();
        }),
    };
    crate::issue_page::dialog(app, look, layer);
    frame.build(look, lines, layer)
}

/// The field for its search.
pub const ISSUES_BESIDE: &str = "issues-beside-search";
