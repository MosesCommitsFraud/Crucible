//! A list to search, over the button that opens it: the projects, and the branches of one.

use crucible_kit::{KeepsFocus, Look, Texts};
use crucible_proto::ProjectId;
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Key, KeyEvent, ScrollSpec, TextEdit, TextStyle, Tx, col, icon, row, spacer, text};
use rune_kit::{Placement, Popover, TextInput};

use crate::app::App;
use crate::emblem::emblem;
use crate::overview;
use crate::sidebar::pick_project;

const SEARCH: &str = "choice-search";
/// More rows than this nobody looks through. The search finds the rest.
const MOST: usize = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Of {
    Projects,
    Branches,
}

/// The one that is open.
pub struct Choosing {
    pub of: Of,
    search: TextEdit,
    /// The line the arrow keys are on.
    line: usize,
    /// What was searched for when the line was chosen. Another search starts at its first line.
    searched: String,
}

impl Choosing {
    fn at(&self) -> usize {
        if self.searched == self.search.text { self.line } else { 0 }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Choice {
    Project(ProjectId),
    AddProject,
    Branch(String),
    NewBranch(String),
}

impl App {
    pub fn offer(&mut self, of: Of, tx: &mut Tx) {
        let shown = Choosing { of, search: TextEdit::new(""), line: 0, searched: String::new() };
        self.choosing = Some(shown);
        let line = self.choices().iter().position(|it| is_chosen(self, it)).unwrap_or(0);
        if let Some(shown) = &mut self.choosing {
            shown.line = line;
        }
        tx.focus_when_shown(SEARCH, false);
    }

    fn toggle_choice(&mut self, of: Of, tx: &mut Tx) {
        if self.choosing.take().is_none_or(|it| it.of != of) {
            self.offer(of, tx);
        }
    }

    /// What the open list has for what is searched.
    fn choices(&self) -> Vec<Choice> {
        let Some(shown) = &self.choosing else { return Vec::new() };
        let search = shown.search.text.trim();
        let fits = |name: &str| name.to_lowercase().contains(&search.to_lowercase());
        match shown.of {
            Of::Projects => {
                let known = overview::projects(self).into_iter().filter(|it| fits(&it.name));
                let add = search.is_empty().then_some(Choice::AddProject);
                known.map(|it| Choice::Project(it.id)).chain(add).collect()
            }
            Of::Branches => {
                let Some(found) = self.repository() else { return Vec::new() };
                let known = found.branches.iter().filter(|it| fits(it)).take(MOST);
                let named = found.branches.iter().any(|it| it == search);
                // A worktree gets a branch of its own anyway.
                let new = (!search.is_empty() && !named && !self.apart).then(|| new_name(search));
                let new = new.filter(|it| !it.is_empty()).map(Choice::NewBranch);
                new.into_iter().chain(known.cloned().map(Choice::Branch)).collect()
            }
        }
    }

    fn take_choice(&mut self, line: usize, tx: &mut Tx) {
        let Some(choice) = self.choices().get(line).cloned() else { return };
        self.choosing = None;
        self.write(tx);
        match choice {
            Choice::Project(project) => self.choose_project(Some(project)),
            Choice::AddProject => pick_project(tx),
            Choice::Branch(branch) if self.apart => self.base = Some(branch),
            Choice::Branch(branch) => self.switch_branch(branch, false),
            Choice::NewBranch(branch) => self.switch_branch(branch, true),
        }
    }

    /// Checks it out in the folder of the project.
    fn switch_branch(&mut self, branch: String, create: bool) {
        let on = self.repository().and_then(|it| it.branch.as_ref());
        if let (Some(project), Some(link)) = (self.project(), &self.link)
            && on != Some(&branch)
        {
            link.switch(project, branch, create);
        }
    }

    fn choice_key(&mut self, key: &KeyEvent, tx: &mut Tx) -> bool {
        let Some(line) = self.choosing.as_ref().map(Choosing::at) else { return false };
        let last = self.choices().len().saturating_sub(1);
        match key.key {
            Key::Escape => {
                self.choosing = None;
                self.write(tx);
            }
            Key::Up | Key::Down => {
                let line = if key.key == Key::Up { line.saturating_sub(1) } else { (line + 1).min(last) };
                if let Some(shown) = &mut self.choosing {
                    shown.line = line;
                    shown.searched = shown.search.text.clone();
                }
                tx.scroll_into_view(line_key(line));
            }
            Key::Enter => self.take_choice(line, tx),
            _ => return false,
        }
        true
    }
}

/// A name Git takes, from what was typed.
fn new_name(typed: &str) -> String {
    let words: Vec<&str> = typed.split_whitespace().collect();
    words.join("-").trim_start_matches('-').to_owned()
}

fn is_chosen(app: &App, choice: &Choice) -> bool {
    match choice {
        Choice::Project(id) => app.project() == Some(*id),
        Choice::Branch(name) => app.start_branch() == Some(name),
        Choice::AddProject | Choice::NewBranch(_) => false,
    }
}

fn line_key(line: usize) -> String {
    format!("choice-{line}")
}

/// `trigger` with the list it opens.
pub fn choice(app: &App, of: Of, trigger: El, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let shown = app.choosing.as_ref().filter(|it| it.of == of);
    let (key, label, wide, placement) = match of {
        Of::Projects => ("projects", texts.search_projects, 288.0, Placement::Bottom),
        Of::Branches => ("branches", texts.search_refs, 320.0, Placement::TopEnd),
    };
    let label = label.trim_end_matches('.');
    let trigger = trigger
        .expanded(shown.is_some())
        .on_press(move |app: &mut App, tx: &mut Tx| app.toggle_choice(of, tx));
    let mut popover = Popover::new(key)
        .trigger(trigger)
        .label(label)
        .open(shown.is_some())
        .placement(placement)
        .boundary(crate::view::BELOW_BAR)
        .padding(0.0)
        .width(wide)
        .on_key(App::choice_key)
        .on_close(|app: &mut App| app.choosing = None);
    if let Some(shown) = shown {
        popover = popover.child(body(app, shown, look));
    }
    popover.build(&look.theme.kit, layer)
}

fn body(app: &App, shown: &Choosing, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let (words, none) = match shown.of {
        Of::Projects => (texts.search_projects, texts.no_such_project),
        Of::Branches => (texts.search_refs, texts.no_such_ref),
    };
    let label = words.trim_end_matches('.');
    let field = TextInput::new(&shown.search)
        .label(label)
        .placeholder(words)
        .on_edit(|app: &mut App| match &mut app.choosing {
            Some(shown) => &mut shown.search,
            None => &mut app.list.search,
        })
        .on_key_preview(App::choice_key);
    let choices = app.choices();
    let none = choices.is_empty().then(|| {
        row()
            .key("none")
            .w_full()
            .padding(8.0)
            .justify_center()
            .child(text(none).font(font::UI).color(t.muted_foreground))
    });
    let lines = choices.iter().enumerate().map(|(at, it)| line(app, at, it, shown.at() == at, look));
    let list = col()
        .key("list")
        .w_full()
        .max_h(224.0)
        .min_h(0.0)
        .shrink()
        .px(4.0)
        .py(if choices.is_empty() { 0.0 } else { 4.0 })
        .role("listbox")
        .label(label)
        .scroll(ScrollSpec::default())
        .children(lines);
    col()
        .w_full()
        .min_h(0.0)
        .shrink()
        .child(search(field, SEARCH, true, look).px(12.0).pt(9.0))
        .children(none)
        .child(list)
}

/// The field at the top of a list, on a line that has the color of the keyboard's place while it is `on`.
pub fn search(field: TextInput, key: &str, on: bool, look: &Look) -> El {
    let t = &look.theme.t;
    let sign = icon(&icons::SEARCH, 16.0).color(t.muted_foreground.alpha(t.muted_foreground.a * 0.55));
    let line = if on { t.ring } else { t.border.alpha(t.border.a * 0.7) };
    let field = field.plain().width(None).text_style(font::UI);
    row().key("search").w_full().child(
        row()
            .key("line")
            .w_full()
            .h(33.0)
            .pb(6.0)
            .center_y()
            .border_sides([0.0, 0.0, 1.0, 0.0], line)
            .child(sign.a11y_hidden())
            .child(
                row()
                    .key("text")
                    .grow(1.0)
                    .min_w(0.0)
                    // The field has more room at its left than the sign needs.
                    .ml(-7.0)
                    .child(field.build(&look.theme.kit).key(key.to_owned())),
            ),
    )
}

fn line(app: &App, at: usize, choice: &Choice, pointed: bool, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let (sign, name) = match choice {
        Choice::Project(id) => {
            let project = app.state.projects.get(id);
            (
                project.map(|it| emblem(app, it, look, 16.0)),
                project.map(|it| it.name.clone()).unwrap_or_default(),
            )
        }
        Choice::AddProject => {
            let sign = icon(&icons::FOLDER_PLUS, 16.0).color(t.muted_foreground).a11y_hidden();
            (Some(sign), texts.add_project.to_owned())
        }
        Choice::Branch(name) => (None, name.clone()),
        Choice::NewBranch(name) => (None, texts.new_ref.replace("{}", name)),
    };
    let note = match choice {
        Choice::Branch(name) => note(app, name, texts),
        _ => None,
    };
    let chosen = is_chosen(app, choice);
    let line = row()
        .key(line_key(at))
        .w_full()
        .h(size::STEP)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(4.0)
        .hover(t.foreground.alpha(0.09))
        .cursor(Cursor::Pointer)
        .role("option")
        .label(name.clone())
        .a11y_selected(chosen)
        .keeps_focus()
        .children(sign)
        .child(text(name).key("name").font(font::UI).color(t.foreground).truncate().shrink())
        .child(spacer())
        .children(note.map(|it| {
            let small = TextStyle::new(10.0, 400.0).lh(14.0);
            text(it).key("note").font(small).color(t.muted_foreground.alpha(t.muted_foreground.a * 0.45))
        }))
        .on_press(move |app: &mut App, tx: &mut Tx| app.take_choice(at, tx));
    match (pointed, chosen) {
        (true, _) => line.fill(t.foreground.alpha(0.09)),
        (false, true) => line.fill(t.foreground.alpha(0.06)),
        (false, false) => line,
    }
}

/// What there is to say about a branch besides its name.
fn note(app: &App, name: &str, texts: &Texts) -> Option<&'static str> {
    let found = app.repository()?;
    if found.branch.as_deref() == Some(name) {
        return Some(texts.ref_current);
    }
    let of_thread = app.state.threads.values().any(|it| it.branch.as_deref() == Some(name));
    if of_thread {
        return Some(texts.ref_worktree);
    }
    let on = |server: &String| name.strip_prefix(server.as_str()).is_some_and(|it| it.starts_with('/'));
    found.servers.iter().any(on).then_some(texts.ref_remote)
}
