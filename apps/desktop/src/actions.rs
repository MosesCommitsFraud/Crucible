//! Commands that the user keeps for a project or for all of them, such as the tests. They run in a terminal of the thread at hand.

pub mod view;

use crucible_kit::Texts;
use crucible_proto::{ActionSign, Project, ProjectAction, ProjectId};
use rune::{Chord, Key, KeyEvent, KeyPlatform, Keybind, TextEdit, Tx};

use crate::app::App;
use crate::others::Thing;
use crate::shortcuts;
use crate::terminals::Spot;

/// One action of a project while the user writes it.
pub struct Editing {
    /// `None` if it is one for all projects.
    pub project: Option<ProjectId>,
    /// Which one it was. A new one was none.
    pub at: Option<usize>,
    pub name: TextEdit,
    pub command: TextEdit,
    pub page: TextEdit,
    /// Its keys, as they are called in the user's language.
    pub keys: TextEdit,
    /// What has no field to write in. Its words are those from before.
    pub rest: ProjectAction,
    pub picking: bool,
    /// The user is asked whether it may go.
    pub leaving: bool,
    problem: Option<Problem>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Problem {
    NoName,
    NoCommand,
    SameName,
}

impl Problem {
    fn said(self, texts: &Texts) -> &'static str {
        match self {
            Self::NoName => texts.action_no_name,
            Self::NoCommand => texts.action_no_command,
            Self::SameName => texts.action_same_name,
        }
    }
}

impl Editing {
    fn new(project: Option<ProjectId>, at: Option<usize>, action: ProjectAction, texts: &Texts) -> Self {
        Self {
            project,
            at,
            name: TextEdit::new(&action.name),
            command: TextEdit::new(&action.command),
            page: TextEdit::new(&action.page),
            keys: TextEdit::new(said(&action.keys, texts).unwrap_or_default()),
            rest: action,
            picking: false,
            leaving: false,
            problem: None,
        }
    }

    fn read(&self) -> Result<ProjectAction, Problem> {
        let said = |it: &TextEdit| it.text.trim().to_owned();
        let (name, command, page) = (said(&self.name), said(&self.command), said(&self.page));
        if name.is_empty() {
            return Err(Problem::NoName);
        }
        if command.is_empty() {
            return Err(Problem::NoCommand);
        }
        let rest = self.rest.clone();
        Ok(ProjectAction {
            opens_page: rest.opens_page && !page.is_empty(),
            first: rest.first && rest.on_worktree,
            name,
            command,
            page,
            ..rest
        })
    }

    pub fn pick(&mut self, sign: ActionSign) {
        (self.rest.sign, self.picking) = (sign, false);
    }

    /// Takes the keys that are meant for the action. Tab goes on, and Escape alone closes.
    fn record(&mut self, key: &KeyEvent, texts: &Texts, tx: &Tx) -> bool {
        let held = key.mods;
        let alone = !(held.cmd || held.ctrl || held.alt || held.shift || held.logo);
        match key.key {
            Key::Tab => return false,
            Key::Escape if alone => return false,
            Key::Backspace | Key::Delete if alone => self.rest.keys.clear(),
            _ => {
                if let Some(keys) = shortcuts::pressed(key, tx) {
                    self.rest.keys = keys.to_string();
                }
            }
        }
        self.keys.replace_text(said(&self.rest.keys, texts).unwrap_or_default());
        true
    }
}

impl App {
    /// The project of the thread at hand, or the one a new thread is written for.
    pub fn acts_in(&self) -> Option<&Project> {
        self.state.projects.get(&self.in_front()?)
    }

    pub fn actions(&self) -> &[ProjectAction] {
        self.acts_in().map_or(&[], |it| self.actions_of(it))
    }

    pub fn run_action(&mut self, index: usize, tx: &mut Tx) {
        let Some(action) = self.actions().get(index).cloned() else { return };
        let Some(place) = self.terminal_place() else { return };
        self.start_in(place, None, Some(action.name), Spot::Below, tx);
        // Only a thread has a browser.
        if action.opens_page && self.open.is_some() {
            let whole = action.page.contains("://");
            let url = if whole { action.page } else { format!("http://{}", action.page) };
            self.open_in_browser(url, tx);
        }
    }

    pub fn action_key(&mut self, key: &KeyEvent, tx: &mut Tx) -> bool {
        let keys = |at: usize, it: &ProjectAction| keys(at, it).is_some_and(|it| it.matches_tx(key, tx));
        let all = self.actions().iter().enumerate();
        let Some(index) = all.clone().find(|(at, it)| keys(*at, it)).map(|it| it.0) else { return false };
        self.run_action(index, tx);
        true
    }

    /// Those a project goes by. Without its own they are the ones of the computer it is on.
    pub fn actions_of<'a>(&'a self, project: &'a Project) -> &'a [ProjectAction] {
        let home = self.machine_of(Thing::Project(project.id)).and_then(|it| self.others.get(it));
        home.map_or(&self.state.defaults, |it| &it.defaults).actions_of(project)
    }

    /// Those a project goes by, or without one those for all projects. `None` if the project is gone.
    fn actions_for(&self, project: Option<ProjectId>) -> Option<&[ProjectAction]> {
        let Some(project) = project else { return Some(&self.state.defaults.actions) };
        self.state.projects.get(&project).map(|it| self.actions_of(it))
    }

    /// Without `at` it is a new one. A project that went by those for all projects has its own from then on.
    pub fn edit_action(&mut self, project: Option<ProjectId>, at: Option<usize>, tx: &mut Tx) {
        let Some(known) = self.actions_for(project) else { return };
        let action = at.and_then(|it| known.get(it)).cloned();
        let texts = self.texts(self.language.as_deref());
        self.editing =
            Some(Editing::new(project, at.filter(|_| action.is_some()), action.unwrap_or_default(), texts));
        tx.focus_when_shown(view::NAME, false);
    }

    /// The same for the project at hand.
    pub fn edit_own_action(&mut self, at: Option<usize>, tx: &mut Tx) {
        if let Some(project) = self.acts_in().map(|it| it.id) {
            self.edit_action(Some(project), at, tx);
        }
    }

    /// What the project's file offers and the project does not have yet.
    pub fn offered_actions(&self, project: &Project) -> Vec<&ProjectAction> {
        let known = self.actions_of(project);
        let has = |it: &ProjectAction| {
            let same = |own: &ProjectAction| own.name.to_lowercase() == it.name.to_lowercase();
            known.iter().any(|own| own.command == it.command || same(own))
        };
        let offered = self.declared.get(&project.id).and_then(Option::as_deref).unwrap_or_default();
        offered.iter().filter(|it| !has(it)).collect()
    }

    /// Shows all of it in the dialog first. It is the user's own once it is saved there, and only then it can run.
    pub fn take_action(&mut self, project: ProjectId, offered: ProjectAction, tx: &mut Tx) {
        let texts = self.texts(self.language.as_deref());
        self.editing = Some(Editing::new(Some(project), None, offered, texts));
        tx.focus_when_shown(view::NAME, false);
    }

    pub fn save_action(&mut self) {
        let Some(project) = self.editing.as_ref().map(|it| it.project) else { return };
        let Some(mut all) = self.actions_for(project).map(<[_]>::to_vec) else { return };
        let Some(editing) = &mut self.editing else { return };
        let read = editing.read().and_then(|it| {
            let same = |(at, other): (usize, &ProjectAction)| Some(at) != editing.at && other.name == it.name;
            if all.iter().enumerate().any(same) { Err(Problem::SameName) } else { Ok(it) }
        });
        match (read, editing.at.and_then(|it| all.get_mut(it))) {
            (Err(problem), _) => return editing.problem = Some(problem),
            (Ok(action), Some(known)) => *known = action,
            (Ok(action), None) => all.push(action),
        }
        self.editing = None;
        self.set_actions(project, all);
    }

    /// The user agreed to it.
    pub fn delete_action(&mut self) {
        let Some(editing) = self.editing.take() else { return };
        let Some(mut all) = self.actions_for(editing.project).map(<[_]>::to_vec) else { return };
        if let Some(at) = editing.at.filter(|it| *it < all.len()) {
            all.remove(at);
            self.set_actions(editing.project, all);
        }
    }
}

/// The keys the user gave it. Without any, the first nine have some by their place. Those with Cmd or Ctrl and a
/// number belong to the threads.
fn keys(at: usize, action: &ProjectAction) -> Option<Keybind> {
    if !action.keys.is_empty() {
        return action.keys.parse::<Chord>().ok().map(Into::into);
    }
    let held = if KeyPlatform::current() == KeyPlatform::Mac { "ctrl" } else { "alt" };
    (at < 9).then(|| Keybind::new(&format!("{held}+{}", at + 1)))
}

/// The same in the user's language.
pub fn said_keys(at: usize, action: &ProjectAction, texts: &Texts) -> Option<String> {
    shortcuts::said_of(&keys(at, action)?, texts)
}

fn said(keys: &str, texts: &Texts) -> Option<String> {
    shortcuts::said_of(&keys.parse::<Chord>().ok()?.into(), texts)
}
