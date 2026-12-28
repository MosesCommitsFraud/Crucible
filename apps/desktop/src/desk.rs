//! What a pull request and an issue have in common on their pages: parts that fold, texts that are written anew, and
//! people and labels to choose from.

pub mod numbers;
pub mod panel;
pub mod people;
pub mod rail;
pub mod reactions;
pub mod talk;
pub mod words;

use std::collections::HashSet;

use crucible_proto::{Failure, IssueAct, ProjectId, PullAct, PullEdit, PullFacet, PullOptions, ReactionKind};
use rune::TextEdit;
use serde::{Deserialize, Serialize};

use crate::app::App;
use crate::way::Board;

/// What such a page is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum On {
    Pull,
    Issue,
    /// An issue that is being written.
    New,
}

#[derive(Default)]
pub struct Desk {
    /// It has all of the page, without the list.
    pub large: bool,
    /// How wide the user made it.
    pub wide: Option<f32>,
    /// What was folded or unfolded against how it is at first.
    pub turned: HashSet<String>,
    /// Who and what those of the project can be given, once asked.
    pub options: Option<Result<PullOptions, Failure>>,
    /// What is being chosen, and what is looked for among it.
    pub choosing: Option<PullFacet>,
    pub looks_for: TextEdit,
    /// The line of the list that the keys are on.
    pub line: usize,
    /// What is being written anew.
    pub writing: Vec<Writing>,
    /// What comes for a field that is closed already.
    gone: TextEdit,
    /// The remark that gets a reaction.
    pub reacting: Option<String>,
}

/// A text that can be written anew.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Field {
    Title,
    Body,
    Remark(String),
}

/// One that is being written anew.
pub struct Writing {
    pub field: Field,
    /// What stood there when it was begun. If something else stands there now, somebody was faster.
    pub from: String,
    pub words: TextEdit,
    /// It is shown as it will look.
    pub preview: bool,
    /// It is on its way.
    pub saving: bool,
}

impl Writing {
    pub fn new(field: Field, from: String, words: String) -> Self {
        Self { field, from, words: TextEdit::new(words), preview: false, saving: false }
    }

    /// Whether anything of it would be lost.
    pub fn is_changed(&self) -> bool {
        !is_same(&self.words.text, &self.from)
    }
}

/// Servers end lines in their own way, and take away what is empty around a text.
pub fn is_same(one: &str, other: &str) -> bool {
    one.trim().lines().eq(other.trim().lines())
}

impl Desk {
    /// For another one of the same list. Who and what one can choose of is the same in the whole project.
    pub fn next(&mut self, same_project: bool) -> Self {
        let options = self.options.take().filter(|_| same_project);
        Self { large: self.large, wide: self.wide, options, ..Self::default() }
    }

    /// Whether a part is unfolded that is so at first or not.
    pub fn is_open(&self, part: &str, at_first: bool) -> bool {
        self.turned.contains(part) != at_first
    }

    pub fn turn(&mut self, part: &str) {
        if !self.turned.remove(part) {
            self.turned.insert(part.to_owned());
        }
    }

    /// Opens the field to write something anew. What was begun of others stays.
    pub fn write(&mut self, field: Field, now: &str) {
        self.unwrite(&field);
        self.writing.push(Writing::new(field, now.to_owned(), now.to_owned()));
    }

    pub fn written(&self, field: &Field) -> Option<&Writing> {
        self.writing.iter().find(|it| it.field == *field)
    }

    pub fn written_mut(&mut self, field: &Field) -> Option<&mut Writing> {
        self.writing.iter_mut().find(|it| it.field == *field)
    }

    pub fn words(&mut self, field: &Field) -> &mut TextEdit {
        let found = self.writing.iter_mut().find(|it| it.field == *field);
        found.map_or(&mut self.gone, |it| &mut it.words)
    }

    /// Closes the field again.
    pub fn unwrite(&mut self, field: &Field) {
        self.writing.retain(|it| it.field != *field);
    }

    /// This stands there now. What was written while it was on its way stays, to be saved as well.
    pub fn saved(&mut self, field: &Field, said: &str) {
        let Some(it) = self.written_mut(field) else { return };
        if !it.is_changed() || is_same(&it.words.text, said) {
            self.unwrite(field);
        } else if std::mem::take(&mut it.saving) {
            said.clone_into(&mut it.from);
        }
    }

    /// Whatever was on its way did not get there.
    pub fn not_saved(&mut self) {
        self.writing.iter_mut().for_each(|it| it.saving = false);
    }
}

impl App {
    /// What stands beside the list on the page in front, if anything does.
    pub fn beside_list(&self) -> Option<On> {
        match self.board? {
            Board::Pulls => self.pulls.viewing.map(|_| On::Pull),
            Board::Issues => self.issues.viewing.map(|_| On::Issue),
            Board::Settled | Board::Reviews | Board::Inbox => None,
        }
    }

    pub fn desk(&self, on: On) -> &Desk {
        match on {
            On::Pull => &self.pulls.desk,
            On::Issue => &self.issues.desk,
            On::New => &self.issues.new_desk,
        }
    }

    pub fn desk_mut(&mut self, on: On) -> &mut Desk {
        match on {
            On::Pull => &mut self.pulls.desk,
            On::Issue => &mut self.issues.desk,
            On::New => &mut self.issues.new_desk,
        }
    }

    /// The project it is in, and its page on the web.
    pub fn desk_project(&self, on: On) -> Option<ProjectId> {
        match on {
            On::Pull => self.pulls.viewing.map(|it| it.0),
            On::Issue => self.issues.viewing.map(|it| it.0),
            On::New => self.issues.creating.as_ref().map(|it| it.project),
        }
    }

    pub fn desk_page(&self, on: On) -> &str {
        match on {
            On::Pull => self.viewed_pull().map_or("", |it| &it.url),
            On::Issue => self.viewed_issue().map_or("", |it| &it.url),
            On::New => "",
        }
    }

    pub fn leave_beside(&mut self, on: On) {
        match on {
            On::Pull => self.leave_pull(),
            On::Issue | On::New => self.leave_issue(),
        }
    }

    pub fn refresh_beside(&mut self, on: On) {
        match on {
            On::Pull => self.refresh_pull(),
            On::Issue | On::New => self.refresh_issue(),
        }
    }

    /// Whether a change is on its way that has to end before the next.
    pub fn is_acting(&self, on: On) -> bool {
        match on {
            On::Pull => self.pulls.acting.is_some(),
            On::Issue => self.issues.acting.is_some(),
            On::New => self.issues.creating.as_ref().is_some_and(|it| it.busy),
        }
    }

    /// Only the description may be empty. Before the page is known, nobody can see what would be replaced.
    pub fn can_save(&self, on: On, field: &Field) -> bool {
        let known = match on {
            On::Pull => self.pulls.known().is_some(),
            On::Issue => self.issues.known().is_some(),
            On::New => false,
        };
        let Some(it) = self.desk(on).written(field) else { return false };
        known && !self.is_acting(on) && (*field == Field::Body || !it.words.text.trim().is_empty())
    }

    pub fn save_writing(&mut self, on: On, field: &Field) {
        if !self.can_save(on, field) {
            return;
        }
        let Some(it) = self.desk(on).written(field) else { return };
        let body = it.words.text.clone();
        let title = body.trim().to_owned();
        match (on, field.clone()) {
            (On::Pull, Field::Title) => self.act_on_pull(PullAct::Rename { title }),
            (On::Pull, Field::Body) => self.act_on_pull(PullAct::Describe { body }),
            (On::Pull, Field::Remark(remark)) => self.act_on_pull(PullAct::Reword { remark, body }),
            (On::Issue, Field::Title) => self.act_on_issue(IssueAct::Rename { title }),
            (On::Issue, Field::Body) => self.act_on_issue(IssueAct::Describe { body }),
            (On::Issue, Field::Remark(_)) | (On::New, _) => {}
        }
        let sent = self.is_acting(on);
        if let Some(it) = self.desk_mut(on).written_mut(field) {
            it.saving = sent;
        }
    }

    /// What stands there now, of a text that can be written anew.
    fn original(&self, on: On, field: &Field) -> Option<&str> {
        match (on, field) {
            (On::Pull, Field::Title) => Some(&self.viewed_pull()?.title),
            (On::Pull, Field::Body) => Some(&self.pulls.known()?.body),
            (On::Pull, Field::Remark(id)) => {
                let known = self.pulls.known()?;
                let talks = known.discussions.iter().flat_map(|it| &it.remarks);
                Some(&known.remarks.iter().chain(talks).find(|it| it.id == *id)?.body)
            }
            (On::Issue, Field::Title) => Some(&self.viewed_issue()?.title),
            (On::Issue, Field::Body) => Some(&self.issues.known()?.body),
            (On::Issue, Field::Remark(_)) | (On::New, _) => None,
        }
    }

    /// What somebody else made of the original since this was begun, if they did.
    pub fn changed_meanwhile(&self, on: On, field: &Field) -> Option<&str> {
        let it = self.desk(on).written(field).filter(|it| !it.saving)?;
        let now = self.original(on, field)?;
        (!is_same(now, &it.from) && !is_same(now, &it.words.text)).then_some(now)
    }

    /// Fields in which nothing was changed yet show what stands there now.
    pub fn follow_originals(&mut self, on: On) {
        let now = self.desk(on).writing.iter().map(|it| self.original(on, &it.field).map(str::to_owned));
        let now: Vec<_> = now.collect();
        for (it, now) in self.desk_mut(on).writing.iter_mut().zip(now) {
            let Some(now) = now.filter(|now| !is_same(now, &it.from)) else { continue };
            if !it.is_changed() {
                let focused = it.words.focused;
                it.words = TextEdit::new(now.clone());
                it.words.focused = focused;
            }
            if is_same(&it.words.text, &now) {
                it.from = now;
            }
        }
    }

    /// Ticks a task in the description of the pull request, or takes the tick away. `at` is where it stands as shown.
    pub fn tick_task(&mut self, at: usize, done: bool) {
        let Some(detail) = self.pulls.known().filter(|it| it.can.edit) else { return };
        let mut body = detail.body.clone();
        let above = body.len() - body.trim_start().len();
        let at = above + numbers::origin(body.trim(), self.desk_page(On::Pull), at);
        let is_task = body.get(at..at + 3).is_some_and(|it| it.starts_with('[') && it.ends_with(']'));
        if is_task && !self.is_acting(On::Pull) {
            body.replace_range(at + 1..at + 2, if done { "x" } else { " " });
            self.act_on_pull(PullAct::Describe { body });
        }
    }

    pub fn react(&mut self, at: On, remark: String, kind: ReactionKind, on: bool) {
        self.desk_mut(at).reacting = None;
        match at {
            On::Pull => self.act_on_pull(PullAct::React { remark, kind, on }),
            On::Issue => self.act_on_issue(IssueAct::React { remark, kind, on }),
            On::New => {}
        }
    }

    /// Opens the choice of reviewers, assignees, labels or the milestone, or closes it.
    pub fn choose_facet(&mut self, on: On, facet: PullFacet) {
        let project = self.desk_project(on);
        let desk = self.desk_mut(on);
        if desk.choosing == Some(facet) {
            desk.choosing = None;
            return;
        }
        (desk.choosing, desk.looks_for, desk.line) = (Some(facet), TextEdit::new(""), 0);
        if desk.options.as_ref().is_none_or(Result::is_err) {
            desk.options = None;
            if let (Some(project), Some(link)) = (project, &self.link) {
                link.pull_options(project);
            }
        }
    }

    pub fn pull_options_known(&mut self, project: ProjectId, found: &Result<PullOptions, Failure>) {
        for on in [On::Pull, On::Issue, On::New] {
            if self.desk_project(on) == Some(project) {
                self.desk_mut(on).options = Some(found.clone());
            }
        }
    }

    /// What it has of these.
    pub fn given(&self, on: On, facet: PullFacet) -> Vec<String> {
        let names = match (on, facet) {
            (On::Pull, _) => {
                let Some(detail) = self.pulls.known() else { return Vec::new() };
                match facet {
                    PullFacet::Reviewers => &detail.reviewers,
                    PullFacet::Assignees => &detail.assignees,
                    PullFacet::Labels => &detail.labels,
                    PullFacet::Milestone => return detail.milestone.clone().into_iter().collect(),
                }
            }
            (On::Issue, PullFacet::Labels) => {
                return self.viewed_issue().map_or(Vec::new(), |it| it.labels.clone());
            }
            (On::Issue, _) => return self.viewed_issue().map_or(Vec::new(), |it| it.assignees.clone()),
            (On::New, _) => {
                let Some(creating) = &self.issues.creating else { return Vec::new() };
                if facet == PullFacet::Labels { &creating.labels } else { &creating.assignees }
            }
        };
        names.clone()
    }

    /// Gives it the name, or takes it away.
    pub fn give(&mut self, at: On, facet: PullFacet, name: String, on: bool) {
        match at {
            On::Pull => self.edit_pull(facet, name, on),
            On::Issue => self.act_on_issue(IssueAct::Give { change: PullEdit { facet, name, on } }),
            On::New => {
                let Some(creating) = &mut self.issues.creating else { return };
                let names =
                    if facet == PullFacet::Labels { &mut creating.labels } else { &mut creating.assignees };
                names.retain(|it| *it != name);
                names.extend(on.then_some(name));
            }
        }
    }
}
