//! Which model works on the next message, how hard it thinks and what else it can be told: the agents, their models and
//! the choices beside each other.

mod column;
mod models;
mod options;
mod rail;
mod traits;
mod window;

use crucible_kit::Look;
use crucible_proto::{Account, Chosen, Extra, Model, ProjectId};
use crucible_theme::font;
use rune::{Color, El, Key, KeyEvent, TextEdit, Tx, el, row, text};

use crate::agents::models::{is_hidden, is_starred, ordered};
use crate::app::{App, Setup};
use crate::shortcuts::Shortcut;

pub use options::{Group, effort_name, efforts_of};
pub use traits::traits;
pub use window::{model_field, picker, wide};

const SEARCH: &str = "model-search";

/// What a model is chosen for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Wish {
    /// The open thread, or the new one that is being written.
    #[default]
    Message,
    /// New threads from now on.
    Start,
    /// New threads while the account of that one cannot work.
    Fallback,
    /// Titles and other short texts.
    Writer,
    /// The same for commits, pull requests and branches.
    ForgeWriter,
    /// Guides through pull requests.
    GuideWriter,
}

impl Wish {
    pub fn writes(self) -> bool {
        matches!(self, Self::Writer | Self::ForgeWriter | Self::GuideWriter)
    }
}

/// Whose models are listed while nothing is searched for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    Starred,
    Account(String),
}

/// The open window.
pub struct Picker {
    wish: Wish,
    search: TextEdit,
    place: Place,
    /// Those the user left out are listed too.
    all: bool,
    /// Whose choices are open beside the window.
    menu: Option<Extra>,
    /// The line the arrow keys are on.
    line: usize,
    /// What was searched for when the line was chosen. Another search starts at its first line.
    searched: String,
}

impl Picker {
    #[cfg(test)]
    pub fn place(&self) -> &Place {
        &self.place
    }

    fn searches(&self) -> bool {
        !self.search.text.trim().is_empty()
    }

    fn at(&self) -> usize {
        if self.searched == self.search.text { self.line } else { 0 }
    }
}

impl App {
    pub fn pick(&mut self, tx: &mut Tx) {
        self.pick_for(Wish::Message, tx);
    }

    fn pick_for(&mut self, wish: Wish, tx: &mut Tx) {
        let Some(place) = picked(self, wish).map(|it| Place::Account(it.0.id.clone())) else { return };
        let search = TextEdit::new("");
        self.picker =
            Some(Picker { wish, search, place, all: false, menu: None, line: 0, searched: String::new() });
        self.point_at_chosen();
        tx.focus_when_shown(SEARCH, false);
    }

    /// What the open window chooses a model for.
    pub fn picks_for(&self) -> Option<Wish> {
        self.picker.as_ref().map(|it| it.wish)
    }

    /// The same window, with the keyboard at what the model can be told.
    pub fn pick_effort(&mut self, tx: &mut Tx) {
        if self.picks_for() != Some(Wish::Message) {
            self.pick(tx);
        }
        self.go_aside(tx);
    }

    pub fn close_picker(&mut self) {
        (self.picker, self.modes) = (None, None);
    }

    fn listed(&self) -> Vec<(&Account, &Model)> {
        self.picker.as_ref().map(|it| listed(self, it)).unwrap_or_default()
    }

    /// Whether the models that were left out are shown too. `None` where there are none.
    fn shows_more(&self) -> Option<bool> {
        let picker = self.picker.as_ref().filter(|it| !it.searches())?;
        let Place::Account(id) = &picker.place else { return None };
        let of = accounts_for(self, picker.wish).find(|it| it.id == *id)?;
        let left_out = |it: &Model| is_hidden(self, of, it) && !is_chosen(self, picker.wish, of, it);
        of.models.iter().any(left_out).then_some(picker.all)
    }

    fn toggle_all(&mut self) {
        if let Some(picker) = &mut self.picker {
            picker.all = !picker.all;
        }
        // The line that did it stays below the others.
        self.point(self.listed().len());
    }

    fn point_at_chosen(&mut self) {
        let wish = self.picks_for().unwrap_or_default();
        let chosen = self.listed().iter().position(|it| is_chosen(self, wish, it.0, it.1));
        self.point(chosen.unwrap_or(0));
    }

    fn go_to_place(&mut self, place: Place, tx: &mut Tx) {
        if let Some(picker) = &mut self.picker {
            picker.place = place;
            picker.search = TextEdit::new("");
        }
        self.point_at_chosen();
        tx.focus_when_shown(SEARCH, false);
    }

    /// The place above or below in the rail.
    fn next_place(&mut self, back: bool, tx: &mut Tx) {
        let Some(picker) = &self.picker else { return };
        let mut places = vec![Place::Starred];
        places.extend(
            accounts_for(self, picker.wish)
                .filter(|it| can_work(self, picker.wish, it))
                .map(|it| Place::Account(it.id.clone())),
        );
        let at = places.iter().position(|it| *it == picker.place).unwrap_or(0);
        let next = if back { at + places.len() - 1 } else { at + 1 };
        self.go_to_place(places[next % places.len()].clone(), tx);
    }

    fn point(&mut self, line: usize) {
        if let Some(picker) = &mut self.picker {
            picker.line = line;
            picker.searched = picker.search.text.clone();
        }
    }

    /// A new thread with another agent, in the same project, since the one at hand cannot work for now. Its model is
    /// the one chosen with it there last, else its first.
    pub fn continue_with(&mut self, account: &str) {
        let project = self.thread().and_then(|it| it.project).or(self.project);
        if self.open.is_some() {
            self.new_thread(project);
        }
        self.stands_in = None;
        let usual =
            project.and_then(|it| self.usual.get(&it)).filter(|it| it.0 == account).map(|it| it.1.clone());
        let found = self.accounts_here().iter().find(|it| it.id == account);
        let model = usual.or_else(|| found?.models.first().map(|it| it.id.clone()));
        match model {
            Some(model) => self.choose_model(account, &model),
            None => self.account = Some(account.to_owned()),
        }
    }

    pub fn choose_model(&mut self, account: &str, model: &str) {
        if self.open.is_none() {
            self.account = Some(account.to_owned());
            if let Some(project) = self.project {
                self.usual.insert(project, (account.to_owned(), model.to_owned()));
            }
        }
        if let Some(account) = self.account() {
            self.configure(with_model(self.setup(), account, model));
        }
        self.look_at_skills();
    }

    /// Whether other models can get the same task. They would be in each other's way in one folder.
    fn takes_others(&self) -> bool {
        self.open.is_none() && self.repository().is_some()
    }

    /// Who else gets the task of a new thread, and how they work in it.
    pub fn others(&self) -> Vec<(&Account, Setup)> {
        if !self.takes_others() || !self.apart {
            return Vec::new();
        }
        let offered = offered(self, Wish::Message, "").into_iter().filter(|it| self.gets_too(it.0, it.1));
        let others = offered.filter(|it| !is_chosen(self, Wish::Message, it.0, it.1));
        others.map(|(account, model)| (account, with_model(self.setup(), account, &model.id))).collect()
    }

    fn gets_too(&self, account: &Account, model: &Model) -> bool {
        self.apart && self.also.iter().any(|it| it.0 == account.id && it.1 == model.id)
    }

    /// Gives the task to the model in this line too, or not any more. One of them always gets it.
    fn toggle_other(&mut self, line: usize) {
        let Some((account, model)) = self.listed().get(line).copied() else { return };
        if !self.takes_others() || self.picks_for() != Some(Wish::Message) {
            return;
        }
        let chosen = is_chosen(self, Wish::Message, account, model);
        let other = (account.id.clone(), model.id.clone());
        if !self.apart {
            self.also.clear();
            (self.apart, self.beside, self.wished) = (true, None, true);
        }
        if chosen {
            if !self.also.is_empty() {
                let (account, model) = self.also.remove(0);
                self.choose_model(&account, &model);
            }
        } else {
            match self.also.iter().position(|it| *it == other) {
                Some(at) => _ = self.also.remove(at),
                None => self.also.push(other),
            }
        }
        self.point(line);
    }

    /// One step up or down from the chosen effort. What the agent takes by itself counts as the middle.
    pub fn step_effort(&mut self, up: bool) {
        let efforts: Vec<_> = efforts_of(self).into_iter().flatten().collect();
        let Some(last) = efforts.len().checked_sub(1) else { return };
        let chosen = self.setup().effort;
        let at = chosen.and_then(|it| efforts.iter().position(|known| *known == it)).unwrap_or(last / 2);
        let next = if up { (at + 1).min(last) } else { at.saturating_sub(1) };
        self.choose_effort(Some(efforts[next].clone()));
    }

    fn choose_effort(&mut self, effort: Option<String>) {
        // Where every model has its own, the choice only means something together with the model.
        let bound = current(self).filter(|it| effort.is_some() && !it.efforts.is_empty());
        let model = self.setup().model.or(bound.map(|it| it.id.clone()));
        self.configure(Setup { effort, model, ..self.setup() });
    }

    fn choose_in(&mut self, extra: Option<Extra>, id: Option<String>) {
        self.close_options();
        let Some(extra) = extra else { return self.choose_effort(id) };
        let mut setup = self.setup();
        match id {
            Some(id) => _ = setup.extras.insert(extra, id),
            None => _ = setup.extras.remove(&extra),
        }
        // Not every model takes it, so it goes with the one that was meant.
        setup.model = setup.model.or(current(self).map(|it| it.id.clone()));
        self.configure(setup);
    }

    /// Keys in the search, which has the keyboard when the window opens.
    fn search_key(&mut self, key: &KeyEvent, tx: &mut Tx) -> bool {
        if self.places_key(key, tx) {
            return true;
        }
        let Some(picker) = &self.picker else { return false };
        let line = picker.at();
        let more = self.shows_more().map(|_| self.listed().len());
        let last = more.unwrap_or(self.listed().len().saturating_sub(1));
        let bare = key.mods == Default::default();
        let (empty, end) = (picker.search.text.is_empty(), picker.search.focus == picker.search.text.len());
        match key.key {
            Key::Escape => self.close_picker(),
            Key::Left if empty && bare => tx.focus_when_shown(rail::key_of(&picker.place), true),
            Key::Right if end && bare => {
                // The choices are those of the chosen model, so the one the keys are on becomes that.
                let wish = picker.wish;
                let new = self.listed().get(line).is_some_and(|it| !is_chosen(self, wish, it.0, it.1));
                if new && wish == Wish::Message { self.take(line, tx) } else { self.go_aside(tx) }
            }
            Key::Up | Key::Down => {
                let line = if key.key == Key::Up { line.saturating_sub(1) } else { (line + 1).min(last) };
                self.point(line);
                tx.scroll_into_view(if Some(line) == more { "more".into() } else { line_key(line) });
            }
            Key::Enter if Some(line) == more => self.toggle_all(),
            Key::Enter if key.mods.shift => self.toggle_other(line),
            Key::Enter => self.take(line, tx),
            _ => return false,
        }
        true
    }

    /// Keys that whatever has the keyboard in the window leaves alone.
    fn picker_key(&mut self, key: &KeyEvent, tx: &mut Tx) -> bool {
        if self.places_key(key, tx) {
            return true;
        }
        match &key.key {
            Key::Escape => self.close_picker(),
            Key::Left if tx.focus_within("efforts") => tx.focus_when_shown(SEARCH, false),
            Key::Right if tx.focus_within("rail") => tx.focus_when_shown(SEARCH, false),
            Key::Text(said) if tx.focus_within("efforts") => return self.find_level(said, tx),
            _ => return false,
        }
        true
    }

    /// The model in a line by its number, and the agent above or below.
    fn places_key(&mut self, key: &KeyEvent, tx: &mut Tx) -> bool {
        let mut own = (1..=9).map(Shortcut::Take).chain([Shortcut::PreviousProvider, Shortcut::NextProvider]);
        own.any(|it| self.means(key, it, tx)) && self.shortcut_key(key, tx)
    }

    /// The agent above or below in the open window.
    pub fn next_provider(&mut self, back: bool, tx: &mut Tx) {
        self.next_place(back, tx);
    }

    pub fn take_model(&mut self, at: usize, tx: &mut Tx) {
        self.take(at, tx);
    }

    /// Puts the keyboard on what is chosen in the column, if the model can be told anything.
    fn go_aside(&mut self, tx: &mut Tx) {
        if self.picks_for() != Some(Wish::Message) {
            return;
        }
        let first = options::reasoning(self).or_else(|| options::others(self).into_iter().next());
        if let Some(group) = first {
            let chosen = &group.choices[group.chosen(&self.setup())];
            tx.focus_when_shown(group.line_key(chosen.as_ref()), true);
        }
    }

    /// The next level whose name starts like this.
    fn find_level(&mut self, start: &str, tx: &mut Tx) -> bool {
        let Some(group) = options::reasoning(self) else { return false };
        let texts = self.settings.texts(self.language.as_deref());
        let start = start.to_lowercase();
        let at = group.choices.iter().position(|it| tx.focused() == Some(&group.line_key(it.as_ref())));
        let after = at.map_or(0, |it| it + 1);
        let all = group.choices.iter().skip(after).chain(group.choices.iter().take(after));
        let found = all
            .into_iter()
            .find(|it| group.name(current(self), it.as_deref(), texts).to_lowercase().starts_with(&start));
        if let Some(found) = found {
            tx.focus_when_shown(group.line_key(found.as_ref()), true);
        }
        found.is_some()
    }

    fn open_options(&mut self, extra: Option<Extra>, tx: &mut Tx) {
        let Some(group) = options::others(self).into_iter().find(|it| it.extra == extra) else { return };
        if let Some(picker) = &mut self.picker {
            picker.menu = extra;
            let chosen = &group.choices[group.chosen(&self.setup())];
            tx.focus_when_shown(group.line_key(chosen.as_ref()), tx.focus_visible());
        }
    }

    fn options_key(&mut self, key: &KeyEvent, _: &mut Tx) -> bool {
        let closes = matches!(key.key, Key::Escape | Key::Left);
        if closes {
            self.close_options();
        }
        closes
    }

    fn close_options(&mut self) {
        if let Some(picker) = &mut self.picker {
            picker.menu = None;
        }
    }

    /// The window stays, for what this model can be told.
    fn take(&mut self, line: usize, tx: &mut Tx) {
        let wish = self.picks_for().unwrap_or_default();
        if wish != Wish::Message {
            let chosen = self.listed().get(line).map(|it| as_told(self, wish, it.0, &it.1.id));
            self.choose_default(wish, chosen);
            return self.close_picker();
        }
        let chosen = self.listed().get(line).map(|it| (it.0.id.clone(), it.1.id.clone()));
        let Some((account, model)) = chosen else { return };
        self.also.clear();
        self.choose_model(&account, &model);
        self.point(line);
        if options::reasoning(self).is_some() {
            self.go_aside(tx)
        } else {
            tx.focus_when_shown(SEARCH, false)
        }
    }
}

/// The same way to work with another model, as far as its agent can do that.
pub fn with_model(mut setup: Setup, account: &Account, model: &str) -> Setup {
    let found = account.models.iter().find(|it| it.id == model);
    let efforts = found.map(|it| it.efforts_in(account));
    setup.extras = found.map(|it| it.takes(setup.extras)).unwrap_or_default();
    setup.model = Some(model.to_owned());
    setup.effort = setup.effort.filter(|it| efforts.is_some_and(|efforts| efforts.contains(it)));
    if !account.capabilities.modes.contains(&setup.mode) {
        setup.mode = Default::default();
    }
    setup
}

/// A model with what was chosen for that wish before, as far as it can be told that.
fn as_told(app: &App, wish: Wish, account: &Account, model: &str) -> Chosen {
    let before = app.default_model(wish).cloned();
    let (effort, extras) = before.map(|it| (it.effort, it.extras)).unwrap_or_default();
    let setup = with_model(Setup { effort, extras, ..Setup::default() }, account, model);
    Chosen {
        account: account.id.clone(),
        model: model.to_owned(),
        effort: setup.effort,
        extras: setup.extras,
    }
}

/// Whether the next message can go there. A thread stays with its agent.
pub fn can_work(app: &App, wish: Wish, account: &Account) -> bool {
    match app.thread().filter(|_| wish == Wish::Message) {
        Some(thread) => account.id == thread.account,
        // The same login twice would only list every model twice.
        None => {
            let can = match wish {
                Wish::GuideWriter => account.capabilities.studies,
                _ => account.capabilities.writes || !wish.writes(),
            };
            can && account.problem.is_none()
                && account.same_as.is_none()
                && !account.off_in(place_of(app, wish))
        }
    }
}

/// The project that what is chosen counts for, if it is only one.
fn place_of(app: &App, wish: Wish) -> Option<ProjectId> {
    if wish == Wish::Message { app.project() } else { app.scope() }
}

/// The accounts a model can come from. What is set for new threads is about this computer.
fn accounts_for(app: &App, wish: Wish) -> impl Iterator<Item = &Account> {
    let accounts = if wish == Wish::Message { app.accounts_here() } else { &app.accounts };
    let generators: &[Account] = if wish.writes() { &app.generators.accounts } else { &[] };
    accounts.iter().chain(generators)
}

/// The model that is marked as chosen. Where nothing was set, it is the one there is without that.
pub fn picked(app: &App, wish: Wish) -> Option<(&Account, &Model)> {
    if wish == Wish::Message {
        return app.account().zip(current(app));
    }
    let usual = || if wish.writes() { app.writer(wish) } else { app.default_model(Wish::Start) };
    let set = app.default_model(wish).or_else(usual).and_then(|it| find(app, it));
    set.or_else(|| {
        let first = app.accounts.iter().find(|it| can_work(app, wish, it) && !it.models.is_empty())?;
        Some((first, &first.models[0]))
    })
}

/// Who runs it and what it is, if both are there.
pub fn find<'a>(app: &'a App, chosen: &Chosen) -> Option<(&'a Account, &'a Model)> {
    let account = app.accounts.iter().chain(&app.generators.accounts).find(|it| it.id == chosen.account)?;
    Some((account, account.models.iter().find(|it| it.id == chosen.model)?))
}

/// The models that can be chosen, with who runs them.
fn offered<'a>(app: &'a App, wish: Wish, search: &str) -> Vec<(&'a Account, &'a Model)> {
    // What is in use is always there.
    let shown = |it: &(&Account, &Model)| !is_hidden(app, it.0, it.1) || is_chosen(app, wish, it.0, it.1);
    found(app, wish, search).into_iter().filter(shown).collect()
}

/// All of them, also those the user left out.
fn found<'a>(app: &'a App, wish: Wish, search: &str) -> Vec<(&'a Account, &'a Model)> {
    let words: Vec<String> = search.split_whitespace().map(str::to_lowercase).collect();
    let accounts = accounts_for(app, wish).filter(|it| can_work(app, wish, it));
    let models = accounts.flat_map(|account| ordered(account).into_iter().map(move |model| (account, model)));
    models
        .filter(|(account, model)| {
            let text = format!("{} {}", account.name, model.name).to_lowercase();
            words.iter().all(|word| text.contains(word))
        })
        .collect()
}

/// What the window lists. A search goes through every agent. The favourites of an agent come first, and what was left
/// out last.
fn listed<'a>(app: &'a App, picker: &Picker) -> Vec<(&'a Account, &'a Model)> {
    let (wish, search) = (picker.wish, picker.search.text.trim());
    let Place::Account(id) = &picker.place else {
        let all = offered(app, wish, search);
        return all.into_iter().filter(|it| picker.searches() || is_starred(app, it.0, it.1)).collect();
    };
    if picker.searches() {
        return offered(app, wish, search);
    }
    let mut models = if picker.all { found(app, wish, search) } else { offered(app, wish, search) };
    models.retain(|it| it.0.id == *id);
    models.sort_by_key(|it| {
        let left_out = is_hidden(app, it.0, it.1) && !is_chosen(app, wish, it.0, it.1);
        (left_out, !is_starred(app, it.0, it.1))
    });
    models
}

/// The model that will be used: the chosen one, or the first, which is the agent's own choice.
pub fn current(app: &App) -> Option<&Model> {
    let models = &app.account()?.models;
    let chosen = app.setup().model;
    models.iter().find(|it| Some(&it.id) == chosen.as_ref()).or(models.first().filter(|it| !it.custom))
}

fn is_chosen(app: &App, wish: Wish, account: &Account, model: &Model) -> bool {
    picked(app, wish).is_some_and(|it| it.0.id == account.id && it.1.id == model.id)
}

fn line_key(line: usize) -> String {
    format!("model-{line}")
}

/// The name of a model without that of its family, which the sign of the agent beside it says.
pub fn short_name(name: &str) -> &str {
    let families = ["Claude ", "GPT-", "GPT ", "Gemini "];
    let short = families.iter().find_map(|it| name.strip_prefix(it)).map(str::trim);
    // Only a number is left of some, which names nothing.
    let names =
        |it: &&str| it.split([' ', '-']).any(|it| !it.starts_with(|first: char| first.is_ascii_digit()));
    short.filter(names).unwrap_or(name)
}

/// The highest of the bars.
const HIGHEST: f32 = 12.0;

/// Bars that fill up with the effort. None of them does where it is left to the agent.
pub fn strength(level: usize, most: usize, ink: Color) -> El {
    // Steps of whole points stay sharp, from about half of the height up.
    let step = (HIGHEST / 2.0 / most.saturating_sub(1).max(1) as f32).round().max(1.0);
    let bars = (1..=most).map(|bar| {
        let high = HIGHEST - (most - bar) as f32 * step;
        let fill = if bar <= level { ink } else { ink.alpha(ink.a * 0.4) };
        el().key(bar.to_string()).size(2.0, high).fill(fill)
    });
    row().h(HIGHEST + 2.0).pb(2.0).gap(2.0).items_end().children(bars).a11y_hidden()
}

/// A heading in a list of choices.
pub fn title(said: &str, look: &Look) -> El {
    row()
        .w_full()
        .h(28.0)
        .px(8.0)
        .center_y()
        .child(text(said.to_owned()).font(font::SMALL).color(look.theme.muted).truncate().shrink())
}
