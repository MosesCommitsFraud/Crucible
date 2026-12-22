//! A list to search, over the button that opens it: the projects, the branches of one, and languages of code.

use crucible_kit::{KeepsFocus, Look, Texts};
use crucible_proto::ProjectId;
use crucible_theme::{font, icons, language_icon, size};
use rune::{
    Cursor, El, Key, KeyEvent, PointerPress, ScrollSpec, TextEdit, TextStyle, Tx, col, el, icon, row, spacer,
    text,
};
use rune_kit::{ControlSize, MenuItem, Placement, Popover, Switch, TextInput, context_menu};

use crate::app::App;
use crate::emblem::emblem;
use crate::field::code;
use crate::overview;

const SEARCH: &str = "choice-search";
/// More rows than this nobody looks through. The search finds the rest.
const MOST: usize = 100;
/// A line with two lines of words.
const TALL: f32 = 52.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Of {
    Projects,
    Branches,
    /// Of the block of code at this place in the message.
    Language(usize),
    /// The branches again, in the card beside the chat, where a thread may be open.
    Beside,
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
    /// The pull request that is searched for by its number, its address or a command.
    Pull(String),
    Language(String),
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
        tx.scroll_into_view(line_key(line));
    }

    /// What is searched for in the open list.
    #[cfg(debug_assertions)]
    pub fn search_choices(&mut self, words: &str) {
        if let Some(shown) = &mut self.choosing {
            shown.search = TextEdit::new(words);
        }
    }

    pub fn toggle_choice(&mut self, of: Of, tx: &mut Tx) {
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
                let known = overview::offered(self).into_iter().filter(|it| fits(&self.title_of(it)));
                let add = search.is_empty().then_some(Choice::AddProject);
                known.map(|it| Choice::Project(it.id)).chain(add).collect()
            }
            Of::Branches | Of::Beside => {
                let Some(found) = self.repository_in_front() else { return Vec::new() };
                // The one in front comes first and the usual one next, the rest as the daemon has them.
                let mut known: Vec<&String> = found.branches.iter().filter(|it| fits(it)).collect();
                known
                    .sort_by_key(|it| (self.branch_in_front() != Some(it), found.usual.as_ref() != Some(it)));
                let known = known.into_iter().take(MOST);
                let named = found.branches.iter().any(|it| it == search);
                // A worktree gets a branch of its own anyway.
                let new = (!search.is_empty() && !named && !self.starts_apart()).then(|| new_name(search));
                let new = new.filter(|it| !it.is_empty()).map(Choice::NewBranch);
                let pull = self.named_pull(search).map(|it| Choice::Pull(it.said));
                let known = known.cloned().map(Choice::Branch);
                pull.into_iter().chain(new).chain(known).collect()
            }
            Of::Language(at) => self
                .languages(at, search, self.settings.texts(self.language.as_deref()))
                .into_iter()
                .map(Choice::Language)
                .collect(),
        }
    }

    fn take_choice(&mut self, line: usize, tx: &mut Tx) {
        let Some(choice) = self.choices().get(line).cloned() else { return };
        let of = self.choosing.take().map(|it| it.of);
        self.write(tx);
        match choice {
            Choice::Project(project) => self.choose_project(Some(self.starts_in(project))),
            Choice::AddProject => self.add_project_from(tx),
            Choice::Branch(branch) if self.starts_apart() => {
                (self.base, self.on_branch) = (Some(branch), None);
            }
            Choice::Branch(branch) => self.switch_branch(branch, false),
            Choice::NewBranch(branch) => self.switch_branch(branch, true),
            Choice::Pull(named) => self.start_checkout(&named, tx),
            Choice::Language(language) => {
                if let Some(Of::Language(at)) = of {
                    self.choose_language(at, &language);
                }
            }
        }
    }

    /// Whether a branch is chosen to start a worktree from, and not to be checked out.
    pub fn starts_apart(&self) -> bool {
        self.apart && self.open.is_none()
    }

    /// The branch the open thread, or a new one in the folder of the project, is on.
    pub fn branch_in_front(&self) -> Option<&String> {
        let own = self.thread().and_then(|it| it.branch.as_ref());
        own.or_else(|| self.repository_in_front()?.branch.as_ref())
    }

    /// Goes on where the branch is checked out already, or else checks it out in the folder that is worked in.
    pub fn switch_branch(&mut self, branch: String, create: bool) {
        if self.branch_in_front() == Some(&branch) {
            return;
        }
        let there = self.tree_on(&branch);
        let apart = self.thread().is_some_and(|it| it.branch.is_some());
        match (self.open, &self.link) {
            (None, _) if there.is_some() => (self.beside, self.wished) = (there, true),
            (Some(thread), Some(link)) if apart || there.is_some() => {
                link.switch_thread(thread, branch, create)
            }
            (_, Some(link)) => {
                if let Some(project) = self.in_front() {
                    link.switch(project, branch, create);
                }
            }
            _ => {}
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
        Choice::Project(id) => app.project().is_some_and(|it| app.is_same(it, *id)),
        Choice::Branch(name) if app.open.is_none() => app.start_branch() == Some(name),
        Choice::Branch(name) => app.branch_in_front() == Some(name),
        Choice::Language(it) => {
            matches!(&app.choosing, Some(Choosing { of: Of::Language(at), .. }) if app.language_of(*at) == *it)
        }
        Choice::AddProject | Choice::NewBranch(_) | Choice::Pull(_) => false,
    }
}

fn line_key(line: usize) -> String {
    format!("choice-{line}")
}

/// What can be done with the name of a branch: a press of the other button on one opens it.
pub fn menu(app: &App, look: &Look, layer: &mut Vec<El>) {
    let Some((branch, at)) = &app.offered_branch else { return };
    let (texts, branch) = (look.texts, branch.clone());
    let copy = MenuItem::new(texts.copy_branch_name).key("copy-branch").icon(&icons::COPY);
    context_menu("branch-menu", el(), Some(*at))
        .label(texts.more)
        .on_close(|app: &mut App| app.offered_branch = None)
        .item(copy.on_select_tx(move |app: &mut App, tx: &mut Tx| {
            app.offered_branch = None;
            tx.copy(branch.clone());
        }))
        .build_overlay(&look.theme.kit, layer);
}

/// Offers what can be done with this branch.
fn offers(branch: String) -> impl Fn(&mut App, PointerPress, &mut Tx) {
    move |app: &mut App, press: PointerPress, _: &mut Tx| {
        app.offered_branch = Some((branch.clone(), press));
    }
}

/// `trigger` with the list it opens.
pub fn choice(app: &App, of: Of, trigger: El, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let shown = app.choosing.as_ref().filter(|it| it.of == of);
    let (key, label, wide, placement) = match of {
        Of::Projects => ("projects", texts.search_projects, 288.0, Placement::Bottom),
        Of::Branches => ("branches", texts.search_refs, 320.0, Placement::TopEnd),
        Of::Language(_) => ("languages", texts.search_languages, 224.0, Placement::TopStart),
        Of::Beside => ("card-branches", texts.search_refs, 262.0, Placement::BottomEnd),
    };
    let label = label.trim_end_matches('.');
    let trigger = trigger
        .expanded(shown.is_some())
        .on_press(move |app: &mut App, tx: &mut Tx| app.toggle_choice(of, tx));
    let shown_branch = match of {
        Of::Branches | Of::Beside if app.starts_apart() => app.base.clone(),
        Of::Branches | Of::Beside => app.repository_in_front().and_then(|it| it.branch.clone()),
        Of::Projects | Of::Language(_) => None,
    };
    let trigger = match shown_branch {
        Some(branch) => trigger.on_secondary_press(offers(branch)),
        None => trigger,
    };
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
        Of::Branches | Of::Beside => (texts.search_refs, texts.no_such_ref),
        Of::Language(_) => (texts.search_languages, texts.no_such_language),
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
    let (highest, [left, above, right]) = match shown.of {
        Of::Branches | Of::Beside => (232.0, [8.0, 12.0, 10.0]),
        Of::Language(_) => (320.0, [4.0; 3]),
        Of::Projects => (224.0, [4.0; 3]),
    };
    let list = col()
        .key("list")
        .w_full()
        .max_h(highest)
        .min_h(0.0)
        .shrink()
        .pl(left)
        .pr(right)
        .py(if choices.is_empty() { 0.0 } else { above })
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
        .children(matches!(shown.of, Of::Branches | Of::Beside).then(|| from_server(app, look)).flatten())
}

/// Below the branches, whether a new worktree starts at what the server has of the chosen one.
fn from_server(app: &App, look: &Look) -> Option<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    let on = app.starts_at_server()?;
    let toggle = move |app: &mut App| (app.remote, app.wished) = (Some(!on), true);
    let switch = Switch::new(on)
        .key("switch")
        .label(texts.starts_remote)
        .hide_label()
        .control_size(ControlSize::Small)
        .on_toggle(toggle)
        .build(&look.theme.kit)
        .min_h(size::TARGET)
        .center_y();
    let said = text(texts.trees_remote).font(font::SMALL_MEDIUM).color(t.muted_foreground).truncate();
    Some(
        row()
            .key("from-server")
            .w_full()
            .px(12.0)
            .py(4.0)
            .gap(6.0)
            .center_y()
            .border_sides([1.0, 0.0, 0.0, 0.0], t.border.alpha(t.border.a * 0.6))
            .cursor(Cursor::Pointer)
            .help(texts.trees_remote_detail)
            .on_press(toggle)
            .child(icon(&icons::REFRESH_CW, 12.0).color(t.muted_foreground).a11y_hidden())
            .child(said.shrink())
            .child(spacer())
            .child(switch),
    )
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
                project.map(|it| app.title_of(it)).unwrap_or_default(),
            )
        }
        Choice::AddProject => {
            let sign = icon(&icons::FOLDER_PLUS, 16.0).color(t.muted_foreground).a11y_hidden();
            (Some(sign), texts.add_project.to_owned())
        }
        Choice::Branch(name) => (None, name.clone()),
        Choice::NewBranch(name) => (None, texts.new_ref.replace("{}", name)),
        Choice::Pull(_) => (
            Some(crate::checkout::sign(app, app.project(), 14.0, t.muted_foreground)),
            texts.checkout_pull.to_owned(),
        ),
        Choice::Language(language) => {
            let sign = language_icon(if language.is_empty() { "txt" } else { language });
            let sign = icon(&sign.icon, 14.0).color(sign.color(look.theme.dark)).a11y_hidden();
            (Some(sign), code::name(language, texts))
        }
    };
    let note = match choice {
        Choice::Branch(name) => note(app, name, texts),
        _ => None,
    };
    let chosen = is_chosen(app, choice);
    let line = row()
        .key(line_key(at))
        .w_full()
        .h(if matches!(choice, Choice::Pull(_)) { TALL } else { size::STEP })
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
        .child(match choice {
            Choice::Pull(named) => {
                let named = text(named.clone()).key("named").font(font::SMALL).color(t.muted_foreground);
                let name = text(name).key("name").font(font::UI_MEDIUM).color(t.foreground);
                col().min_w(0.0).shrink().child(name.truncate()).child(named.truncate())
            }
            _ => text(name).key("name").font(font::UI).color(t.foreground).truncate().shrink(),
        })
        .child(spacer())
        .children(note.map(|it| {
            let small = TextStyle::new(10.0, 400.0).lh(14.0);
            text(it).key("note").font(small).color(t.muted_foreground.alpha(t.muted_foreground.a * 0.45))
        }))
        .on_press(move |app: &mut App, tx: &mut Tx| app.take_choice(at, tx));
    let line = match choice {
        Choice::Branch(name) => line.on_secondary_press(offers(name.clone())),
        _ => line,
    };
    let tick = chosen && matches!(choice, Choice::Language(_));
    let line = line.children(
        tick.then(|| icon(&icons::CHECK, 16.0).key("tick").color(t.muted_foreground).a11y_hidden()),
    );
    match (pointed, chosen) {
        (true, _) => line.fill(t.foreground.alpha(0.09)),
        (false, true) => line.fill(t.foreground.alpha(0.06)),
        (false, false) => line,
    }
}

/// What there is to say about a branch besides its name.
fn note(app: &App, name: &str, texts: &Texts) -> Option<&'static str> {
    let found = app.repository_in_front()?;
    if app.branch_in_front().is_some_and(|it| it == name) {
        return Some(texts.ref_current);
    }
    if app.tree_on(name).is_some() {
        return Some(texts.ref_worktree);
    }
    if on_server(app, name) {
        return Some(texts.ref_remote);
    }
    (found.usual.as_deref() == Some(name)).then_some(texts.ref_usual)
}

/// Whether this is a branch as a server has it.
pub fn on_server(app: &App, name: &str) -> bool {
    let on = |server: &String| name.strip_prefix(server.as_str()).is_some_and(|it| it.starts_with('/'));
    app.repository_in_front().is_some_and(|it| it.servers.iter().any(on))
}
