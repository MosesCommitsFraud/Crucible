//! Which model works on the next message, how hard it thinks and what else it can be told: the agents, their models and
//! the choices beside each other.

use crucible_kit::{Look, Texts, keycaps, meter};
use crucible_proto::{Account, Extra, Model};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Key, KeyEvent, Keybind, ScrollSpec, TextEdit, Tx, col, el, icon, row, spacer, text};
use rune_kit::{Placement, Popover, TextInput};

use crate::app::{App, Setup};
use crate::composer::control;
use crate::emblem::agent;
use crate::limits::used;
use crate::shortcuts::caps;
use crate::usage;

/// Of the agents and their models, and of the choices beside them.
const WIDTH: f32 = 372.0;
const EFFORTS: f32 = 188.0;
/// It stays the same whatever is listed. More than that scrolls.
const HEIGHT: f32 = 316.0;
const RAIL: f32 = 44.0;
const SEARCH: &str = "model-search";

/// Whose models are listed while nothing is searched for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    Starred,
    Account(String),
}

/// The open window.
pub struct Picker {
    search: TextEdit,
    place: Place,
    /// The arrow keys are at this group of choices, and not at the models.
    aside: Option<usize>,
    /// Those the user left out are listed too.
    all: bool,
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

    fn at(&self) -> usize {
        if self.searched == self.search.text { self.line } else { 0 }
    }
}

impl App {
    pub fn pick(&mut self, tx: &mut Tx) {
        self.open_picker(None, tx);
    }

    /// The same window, with the arrow keys at the efforts.
    pub fn pick_effort(&mut self, tx: &mut Tx) {
        self.open_picker(Some(0), tx);
    }

    fn open_picker(&mut self, aside: Option<usize>, tx: &mut Tx) {
        let Some(place) = self.account().map(|it| Place::Account(it.id.clone())) else { return };
        let searched = String::new();
        self.picker = Some(Picker { search: TextEdit::new(""), place, aside, all: false, line: 0, searched });
        self.point_at_chosen();
        tx.focus_when_shown(SEARCH, false);
    }

    fn listed(&self) -> Vec<(&Account, &Model)> {
        self.picker.as_ref().map(|it| listed(self, it)).unwrap_or_default()
    }

    fn point_at_chosen(&mut self) {
        let chosen = self.listed().iter().position(|it| is_chosen(self, it.0, it.1));
        self.point(chosen.unwrap_or(0));
    }

    fn go_to_place(&mut self, place: Place, tx: &mut Tx) {
        if let Some(picker) = &mut self.picker {
            picker.place = place;
            picker.search = TextEdit::new("");
            picker.aside = None;
        }
        self.point_at_chosen();
        tx.focus_when_shown(SEARCH, false);
    }

    /// The place above or below in the rail.
    fn next_place(&mut self, back: bool, tx: &mut Tx) {
        let Some(picker) = &self.picker else { return };
        let mut places = vec![Place::Starred];
        places.extend(
            self.accounts_here()
                .iter()
                .filter(|it| can_work(self, it))
                .map(|it| Place::Account(it.id.clone())),
        );
        let at = places.iter().position(|it| *it == picker.place).unwrap_or(0);
        let next = if back { at + places.len() - 1 } else { at + 1 };
        self.go_to_place(places[next % places.len()].clone(), tx);
    }

    fn star(&mut self, account: &str, model: &str) {
        let of = (account.to_owned(), model.to_owned());
        if !self.starred.remove(&of) {
            self.starred.insert(of);
        }
    }

    /// The choice above or below the one of this group.
    fn step(&mut self, group: usize, down: bool) {
        let Some(group) = groups_of(self).into_iter().nth(group) else { return };
        let at = group.chosen(&self.setup());
        let next = if down { at + 1 } else { at.saturating_sub(1) };
        if let Some(id) = group.choices.into_iter().nth(next) {
            self.choose_in(group.extra, id);
        }
    }

    fn choose_in(&mut self, extra: Option<Extra>, id: Option<String>) {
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
        let usual =
            project.and_then(|it| self.usual.get(&it)).filter(|it| it.0 == account).map(|it| it.1.clone());
        let found = self.accounts_here().iter().find(|it| it.id == account);
        let model = usual.or_else(|| found?.models.first().map(|it| it.id.clone()));
        match model {
            Some(model) => self.choose_model(account, &model),
            None => self.account = Some(account.to_owned()),
        }
    }

    /// A new thread of a project starts with the agent and model chosen there last, if that agent can work.
    pub fn take_usual(&mut self) {
        if self.open.is_some() {
            return;
        }
        let Some((account, model)) = self.project.and_then(|it| self.usual.get(&it)).cloned() else { return };
        let works =
            self.accounts_here().iter().find(|it| it.id == account).is_some_and(|it| can_work(self, it));
        if works {
            self.choose_model(&account, &model);
        }
    }

    fn choose_model(&mut self, account: &str, model: &str) {
        if self.open.is_none() {
            self.account = Some(account.to_owned());
            if let Some(project) = self.project {
                self.usual.insert(project, (account.to_owned(), model.to_owned()));
            }
        }
        self.also.retain(|it| it.0 != account || it.1 != model);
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
        let offered = offered(self, "").into_iter().filter(|it| self.gets_too(it.0, it.1));
        let others = offered.filter(|it| !is_chosen(self, it.0, it.1));
        others.map(|(account, model)| (account, with_model(self.setup(), account, &model.id))).collect()
    }

    fn gets_too(&self, account: &Account, model: &Model) -> bool {
        self.apart && self.also.iter().any(|it| it.0 == account.id && it.1 == model.id)
    }

    /// Gives the task to the model in this line too, or not any more.
    fn toggle_other(&mut self, line: usize) {
        let Some((account, model)) = self.listed().get(line).copied() else { return };
        if !self.takes_others() || is_chosen(self, account, model) {
            return;
        }
        let other = (account.id.clone(), model.id.clone());
        if !self.apart {
            self.also.clear();
            self.apart = true;
        }
        match self.also.iter().position(|it| *it == other) {
            Some(at) => _ = self.also.remove(at),
            None => self.also.push(other),
        }
        self.point(line);
    }

    fn choose_effort(&mut self, effort: Option<String>) {
        // Where every model has its own, the choice only means something together with the model.
        let bound = current(self).filter(|it| effort.is_some() && !it.efforts.is_empty());
        let model = self.setup().model.or(bound.map(|it| it.id.clone()));
        self.configure(Setup { effort, model, ..self.setup() });
    }

    fn picker_key(&mut self, key: &KeyEvent, tx: &mut Tx) -> bool {
        let Some(picker) = &self.picker else { return false };
        let line = picker.at();
        let last = self.listed().len().saturating_sub(1);
        let (empty, aside) = (picker.search.text.is_empty(), picker.aside);
        if let Some(at) = (1..=9).position(|it| Keybind::new(&line_keys(it)).matches_tx(key, tx)) {
            self.take(at, tx);
            return true;
        }
        match key.key {
            Key::Escape => self.picker = None,
            Key::Tab => self.next_place(key.mods.shift, tx),
            Key::Right if aside.is_some() || empty => {
                let next = aside.map_or(0, |it| it + 1);
                if next < groups_of(self).len() {
                    self.go_aside(Some(next), tx);
                }
            }
            Key::Left if aside.is_some() => self.go_aside(aside.and_then(|it| it.checked_sub(1)), tx),
            Key::Up | Key::Down if aside.is_some() => {
                self.step(aside.unwrap_or(0), key.key == Key::Down);
                self.go_aside(aside, tx);
            }
            Key::Up | Key::Down => {
                let line = if key.key == Key::Up { line.saturating_sub(1) } else { (line + 1).min(last) };
                self.point(line);
                tx.scroll_into_view(line_key(line));
            }
            Key::Enter if aside.is_some() => self.picker = None,
            Key::Enter if key.mods.shift => self.toggle_other(line),
            Key::Enter => {
                self.take(line, tx);
                self.picker = None;
            }
            _ => return false,
        }
        true
    }

    fn go_aside(&mut self, aside: Option<usize>, tx: &mut Tx) {
        if let Some(group) = aside.and_then(|it| groups_of(self).into_iter().nth(it)) {
            tx.scroll_into_view(group.line_key(group.now(&self.setup())));
        }
        if let Some(picker) = &mut self.picker {
            picker.aside = aside;
        }
    }

    /// The window stays, for the effort of the model.
    fn take(&mut self, line: usize, tx: &mut Tx) {
        let chosen = self.listed().get(line).map(|it| (it.0.id.clone(), it.1.id.clone()));
        let Some((account, model)) = chosen else { return };
        self.choose_model(&account, &model);
        self.point(line);
        tx.focus_when_shown(SEARCH, false);
    }
}

/// Chooses the model in a line of the list.
fn line_keys(number: usize) -> String {
    format!("mod+{number}")
}

/// The same way to work with another model, as far as its agent can do that.
fn with_model(mut setup: Setup, account: &Account, model: &str) -> Setup {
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

/// Whether the next message can go there. A thread stays with its agent.
fn can_work(app: &App, account: &Account) -> bool {
    match app.thread() {
        Some(thread) => account.id == thread.account,
        // The same login twice would only list every model twice.
        None => account.problem.is_none() && account.same_as.is_none(),
    }
}

/// The models that can be chosen, with who runs them.
fn offered<'a>(app: &'a App, search: &str) -> Vec<(&'a Account, &'a Model)> {
    // What is in use is always there.
    let shown = |it: &(&Account, &Model)| !is_hidden(app, it.0, it.1) || is_chosen(app, it.0, it.1);
    found(app, search).into_iter().filter(shown).collect()
}

/// All of them, also those the user left out.
fn found<'a>(app: &'a App, search: &str) -> Vec<(&'a Account, &'a Model)> {
    let words: Vec<String> = search.split_whitespace().map(str::to_lowercase).collect();
    let accounts = app.accounts_here().iter().filter(|it| can_work(app, it));
    let models = accounts.flat_map(|account| account.models.iter().map(move |model| (account, model)));
    models
        .filter(|(account, model)| {
            let text = format!("{} {}", account.name, model.name).to_lowercase();
            words.iter().all(|word| text.contains(word))
        })
        .collect()
}

/// What the window lists. A search goes through every agent.
fn listed<'a>(app: &'a App, picker: &Picker) -> Vec<(&'a Account, &'a Model)> {
    let search = picker.search.text.trim();
    let models = if picker.all { found(app, search) } else { offered(app, search) };
    let here = |it: &(&Account, &Model)| match &picker.place {
        _ if !search.is_empty() => true,
        Place::Starred => is_starred(app, it.0, it.1),
        Place::Account(id) => it.0.id == *id,
    };
    models.into_iter().filter(here).collect()
}

fn is_hidden(app: &App, account: &Account, model: &Model) -> bool {
    app.hidden.iter().any(|it| it.0 == account.id && it.1 == model.id)
}

fn is_starred(app: &App, account: &Account, model: &Model) -> bool {
    app.starred.iter().any(|it| it.0 == account.id && it.1 == model.id)
}

/// Choices of which one is taken. `None` leaves it to the agent.
struct Group {
    /// Without one, how hard the model thinks.
    extra: Option<Extra>,
    choices: Vec<Option<String>>,
}

impl Group {
    fn now<'a>(&self, setup: &'a Setup) -> Option<&'a String> {
        self.extra.map_or(setup.effort.as_ref(), |it| setup.extras.get(&it))
    }

    fn chosen(&self, setup: &Setup) -> usize {
        self.choices.iter().position(|it| it.as_ref() == self.now(setup)).unwrap_or(0)
    }

    fn line_key(&self, id: Option<&String>) -> String {
        id.map_or_else(|| self.key().to_owned(), |id| format!("{}-{id}", self.key()))
    }

    fn key(&self) -> &'static str {
        match self.extra {
            None => "effort",
            Some(Extra::Speed) => "speed",
            Some(Extra::Thinking) => "thinking",
            Some(Extra::Window) => "window",
            Some(Extra::Unknown) => "unknown",
        }
    }

    fn title(&self, texts: &Texts) -> &'static str {
        match self.extra {
            None | Some(Extra::Unknown) => texts.effort,
            Some(Extra::Speed) => texts.extra_speed,
            Some(Extra::Thinking) => texts.extra_thinking,
            Some(Extra::Window) => texts.context,
        }
    }
}

/// What the chosen model can be told.
fn groups_of(app: &App) -> Vec<Group> {
    let efforts = Some(efforts_of(app)).filter(|it| !it.is_empty());
    let efforts = efforts.map(|choices| Group { extra: None, choices });
    let offers = current(app).into_iter().flat_map(|it| &it.offers);
    let extras = offers.filter(|it| it.extra != Extra::Unknown).map(|it| Group {
        extra: Some(it.extra),
        choices: std::iter::once(None).chain(it.choices.iter().map(|it| Some(it.id.clone()))).collect(),
    });
    efforts.into_iter().chain(extras).collect()
}

/// `None` leaves it to the agent.
pub fn efforts_of(app: &App) -> Vec<Option<String>> {
    let efforts = current(app).zip(app.account()).map(|(model, account)| model.efforts_in(account));
    let efforts = efforts.unwrap_or_default();
    if efforts.is_empty() {
        return Vec::new();
    }
    std::iter::once(None).chain(efforts.iter().cloned().map(Some)).collect()
}

/// The model that will be used: the chosen one, or the first, which is the agent's own choice.
pub fn current(app: &App) -> Option<&Model> {
    let models = &app.account()?.models;
    let chosen = app.setup().model;
    models.iter().find(|it| Some(&it.id) == chosen.as_ref()).or(models.first())
}

fn is_chosen(app: &App, account: &Account, model: &Model) -> bool {
    app.account().is_some_and(|it| it.id == account.id) && current(app).is_some_and(|it| it.id == model.id)
}

fn line_key(line: usize) -> String {
    format!("model-{line}")
}

pub fn effort_name(effort: Option<&str>, texts: &Texts) -> String {
    match effort {
        None => texts.effort_default.into(),
        Some("low") => texts.effort_low.into(),
        Some("medium") => texts.effort_medium.into(),
        Some("high") => texts.effort_high.into(),
        Some("xhigh") => texts.effort_xhigh.into(),
        Some("max") => texts.effort_max.into(),
        Some("ultra") => texts.effort_ultra.into(),
        Some("persistent") => texts.effort_persistent.into(),
        Some(other) => other.into(),
    }
}

/// What a choice is called. Those that are not known here have a name of the agent's.
fn extra_name(app: &App, extra: Extra, id: Option<&str>, texts: &Texts) -> String {
    match id {
        None => texts.effort_default.into(),
        Some("default") => texts.extra_normal.into(),
        Some("fast" | "priority") => texts.extra_fast.into(),
        Some("off") => texts.off.into(),
        Some("1m") => texts.extra_large.into(),
        Some(id) => {
            let offers = current(app).into_iter().flat_map(|it| &it.offers).filter(|it| it.extra == extra);
            let found = offers.flat_map(|it| &it.choices).find(|it| it.id == id);
            found.map_or(id, |it| it.name.as_str()).to_owned()
        }
    }
}

/// The name of a model without that of its family, which the sign of the agent beside it says.
fn short_name(name: &str) -> &str {
    let families = ["Claude ", "GPT-", "GPT ", "Gemini "];
    let short = families.iter().find_map(|it| name.strip_prefix(it)).map(str::trim);
    // Only a number is left of some, which names nothing.
    let names =
        |it: &&str| it.split([' ', '-']).any(|it| !it.starts_with(|first: char| first.is_ascii_digit()));
    short.filter(names).unwrap_or(name)
}

/// The button that opens the window, saying which model is chosen and how hard it thinks. Without room for the
/// word, the effort is a sign.
pub fn picker(app: &App, look: &Look, worded: bool, layer: &mut Vec<El>) -> Option<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let model = current(app)?;
    let open = app.picker.is_some();
    let others = match app.others().len() {
        0 => None,
        count => Some(format!("+{count}")),
    };
    let efforts = efforts_of(app);
    let level = efforts.iter().position(|it| *it == app.setup().effort).unwrap_or(0);
    // Left to the agent, there is nothing to say about it.
    let effort = efforts.get(level).filter(|it| it.is_some()).map(|it| effort_name(it.as_deref(), texts));
    let said = effort.as_ref().map(|it| {
        if worded {
            // A word space after the name, less than the gap between the parts of a button.
            text(it.clone()).key("effort").font(font::UI_MEDIUM).color(theme.t.muted_foreground).ml(-2.0)
        } else {
            strength(level, efforts.len().saturating_sub(1), look).key("effort-sign")
        }
    });
    let mut label = effort.map(|it| format!(", {}: {it}", texts.effort)).unwrap_or_default();
    // The others show in the window. A faster one costs more, so it is always in sight.
    let speed = app.setup().extras.get(&Extra::Speed).filter(|it| *it != "default").cloned();
    if let Some(speed) = &speed {
        let name = extra_name(app, Extra::Speed, Some(speed), texts);
        label.push_str(&format!(", {}: {name}", texts.extra_speed));
    }
    let speed =
        speed.map(|_| icon(&icons::BOLT, 12.0).key("speed").color(theme.t.muted_foreground).a11y_hidden());
    let provider = app.account().map(|it| it.provider.as_str()).unwrap_or_default();
    let trigger = control(look)
        .label(format!("{}: {}{label}", texts.model, model.name))
        .expanded(open)
        .child(agent(provider, look, 16.0))
        .child(
            text(short_name(&model.name).to_owned())
                .key("model")
                .font(font::UI_MEDIUM)
                .color(theme.t.foreground.alpha(0.8))
                .truncate()
                .shrink(),
        )
        .children(said)
        .children(speed)
        .children(others.map(|it| text(it).key("others").font(font::UI).color(theme.muted)))
        .on_press(
            |app: &mut App, tx: &mut Tx| if app.picker.is_some() { app.picker = None } else { app.pick(tx) },
        );
    let mut popover = Popover::new("picker")
        .trigger(trigger)
        .label(texts.model)
        .open(open)
        .placement(Placement::TopEnd)
        .boundary(crate::view::BELOW_BAR)
        .padding(0.0)
        .width(WIDTH + if groups_of(app).is_empty() { 0.0 } else { EFFORTS })
        .on_key(App::picker_key)
        .on_close(|app: &mut App| app.picker = None);
    if let Some(picker) = &app.picker {
        popover = popover.child(body(app, picker, look));
    }
    Some(popover.build(&theme.kit, layer))
}

fn body(app: &App, picker: &Picker, look: &Look) -> El {
    let theme = &look.theme;
    let line = |key: &str| el().key(key.to_owned()).w(1.0).h_full().fill(theme.line);
    row()
        .key("body")
        .w_full()
        .h(HEIGHT)
        // A low window leaves less room than that.
        .min_h(0.0)
        .shrink()
        .child(rail(app, picker, look))
        .child(line("line"))
        .child(models(app, picker, look))
        .children((!groups_of(app).is_empty()).then(|| line("line-2")))
        .children(choices(app, picker, look))
}

/// The starred models and the agents, one below the other.
fn rail(app: &App, picker: &Picker, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let searches = !picker.search.text.trim().is_empty();
    let tile = |key: String, place: Place, label: String, sign: El, ready: bool| {
        let here = !searches && picker.place == place;
        let mark = el().key("mark").absolute(33.0, 8.0).size(3.0, 20.0).radius(1.5).fill(theme.accent);
        let tile = row()
            .key(key)
            .size(36.0, 36.0)
            .center()
            .radius(size::CONTROL_RADIUS)
            .role("tab")
            .label(label.clone())
            .help(label)
            .a11y_selected(here)
            .child(sign)
            .children(here.then_some(mark));
        let tile = if here { crucible_kit::raised(look, tile) } else { tile };
        if ready {
            tile.hover_fill(theme.pointed)
                .cursor(Cursor::Pointer)
                .on_press(move |app: &mut App, tx: &mut Tx| app.go_to_place(place.clone(), tx))
        } else {
            tile.disabled(true).opacity(0.4)
        }
    };
    let star = icon(&icons::STAR_FILLED, 18.0).color(theme.text).a11y_hidden();
    let accounts = app.accounts_here().iter().filter(|it| it.expected()).map(|it| {
        let ready = can_work(app, it);
        let label = match (&it.problem, app.thread()) {
            (Some(problem), _) => format!("{}: {problem}", it.name),
            (None, Some(_)) if !ready => format!("{}\n{}", it.name, texts.stays_with_agent),
            (None, None) if !ready => {
                let with =
                    it.same_as.as_ref().and_then(|id| app.accounts_here().iter().find(|it| it.id == *id));
                let with = with.map(|it| texts.same_login.replace("{}", &it.name)).unwrap_or_default();
                format!("{}\n{with}", it.name)
            }
            _ => it.name.clone(),
        };
        // How close it is to its limit, as far as it said.
        let now = (app.clock)();
        let left = app.settings.limits_left;
        let limit = app.tightest(&it.id);
        let label = match &limit {
            Some(limit) => {
                let said = if left { texts.limits_left } else { texts.limits_used };
                let percent = usage::percent(used(limit), left);
                format!("{label}\n{said}: {percent} ({})", usage::named(limit, texts))
            }
            None => label,
        };
        let share = limit.as_ref().map(|limit| {
            let bar = meter(look, usage::fill(used(limit), left), usage::color(limit, now, look));
            el().key("limit").absolute(7.0, 31.0).w(22.0).child(bar).a11y_hidden()
        });
        // Several accounts of one agent have the same logo.
        let twin =
            app.accounts_here().iter().filter(|other| other.provider == it.provider).count() > 1 && it.own;
        let initial = it.name.chars().next().filter(|_| twin).map(|it| {
            row()
                .key("initial")
                .absolute(18.0, 18.0)
                .size(14.0, 14.0)
                .center()
                .radius(7.0)
                .fill(theme.raised)
                .child(text(it.to_uppercase().to_string()).font(font::SMALL).color(theme.text))
                .a11y_hidden()
        });
        let place = Place::Account(it.id.clone());
        tile(format!("at-{}", it.id), place, label, agent(&it.provider, look, 20.0), ready)
            .children(initial)
            .children(share)
    });
    col()
        .key("rail")
        .w(RAIL)
        .fill(theme.line.alpha(0.3))
        .h_full()
        .min_h(0.0)
        .padding(4.0)
        .gap(4.0)
        .role("tablist")
        .label(texts.providers)
        .scroll(ScrollSpec::default())
        .child(tile("at-starred".into(), Place::Starred, texts.starred.into(), star, true))
        .children(accounts)
}

fn models(app: &App, picker: &Picker, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let field = TextInput::new(&picker.search)
        .plain()
        .label(texts.search_models)
        .placeholder(texts.search_models)
        .width(None)
        .on_edit(|app: &mut App| match &mut app.picker {
            Some(picker) => &mut picker.search,
            None => &mut app.list.search,
        })
        .on_key_preview(App::picker_key)
        .build(&theme.kit)
        .key(SEARCH);
    let search = row()
        .key("search")
        .w_full()
        .h(40.0)
        .pl(12.0)
        .center_y()
        .child(icon(&icons::SEARCH, 14.0).color(theme.muted).a11y_hidden())
        .child(row().key("text").grow(1.0).min_w(0.0).child(field));
    let models = listed(app, picker);
    let mut lines: Vec<El> = models
        .iter()
        .enumerate()
        .map(|(at, (account, model))| line(app, picker, at, account, model, look))
        .collect();
    let searches = !picker.search.text.trim().is_empty();
    if models.is_empty() {
        let said = if picker.place == Place::Starred && !searches {
            texts.none_starred
        } else {
            texts.nothing_found
        };
        let said = text(said).font(font::UI).color(theme.muted).wrap().w(0.0).grow(1.0);
        lines.push(row().key("nothing").w_full().padding(8.0).child(said));
    }
    let left_out = match &picker.place {
        Place::Account(id) if !picker.all && !searches => {
            let account = app.accounts_here().iter().find(|it| it.id == *id);
            account.map_or(0, |of| {
                of.models.iter().filter(|it| is_hidden(app, of, it) && !is_chosen(app, of, it)).count()
            })
        }
        _ => 0,
    };
    if left_out > 0 {
        let said = (texts.more_models)(left_out);
        let more = text(said.clone()).font(font::UI).color(theme.muted);
        lines.push(
            row()
                .key("more")
                .w_full()
                .h(size::ROW)
                .px(8.0)
                .center_y()
                .radius(size::CONTROL_RADIUS)
                .hover_fill(theme.pointed)
                .cursor(Cursor::Pointer)
                .role("button")
                .label(said)
                .child(more)
                .on_press(|app: &mut App| {
                    if let Some(picker) = &mut app.picker {
                        picker.all = true;
                    }
                }),
        );
    }
    let list = col()
        .key("model-list")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .padding(6.0)
        .gap(1.0)
        .scroll(ScrollSpec::default())
        .children(lines);
    let note =
        (!app.others().is_empty()).then(|| {
            row().key("note").w_full().px(14.0).py(8.0).child(
                text(texts.each_model_apart).font(font::SMALL).color(theme.muted).wrap().w(0.0).grow(1.0),
            )
        });
    let below =
        el().key("line").w_full().h(1.0).fill(if picker.aside.is_some() { theme.line } else { theme.accent });
    col()
        .key("models")
        .w(0.0)
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .min_h(0.0)
        .child(search)
        .child(below)
        .child(list)
        .children(note)
}

/// A model, with its star, whether it gets the task too, and the keys that choose it.
fn line(app: &App, picker: &Picker, at: usize, account: &Account, model: &Model, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let pointed = picker.aside.is_none() && picker.at() == at;
    let chosen = is_chosen(app, account, model);
    let small = |key: &str, glyph, color, label: &str, on: bool| {
        row()
            .key(key.to_owned())
            .size(24.0, 24.0)
            .center()
            .radius(6.0)
            .hover_fill(theme.line)
            .cursor(Cursor::Pointer)
            .role("button")
            .label(format!("{label}: {}", model.name))
            .help(label)
            .checked(on)
            .child(icon(glyph, 14.0).color(color).a11y_hidden())
    };
    let quiet = |it: El, on: bool| if on || pointed { it } else { it.group_opacity(0.0, 1.0) };
    let other = (app.takes_others() && !chosen).then(|| {
        let gets = app.gets_too(account, model);
        let (glyph, label) =
            if gets { (&icons::CHECK, texts.not_this_model) } else { (&icons::PLUS, texts.also_this_model) };
        let button = small("also", glyph, theme.muted, label, gets);
        quiet(button, gets).on_press(move |app: &mut App, tx: &mut Tx| {
            app.toggle_other(at);
            // The keys go on in the search.
            tx.focus_when_shown(SEARCH, false);
        })
    });
    let starred = is_starred(app, account, model);
    let (glyph, color, label) = if starred {
        (&icons::STAR_FILLED, theme.attention, texts.unstar)
    } else {
        (&icons::STAR, theme.muted, texts.star)
    };
    let of = (account.id.clone(), model.id.clone());
    let star = quiet(small("star", glyph, color, label, starred), starred).on_press(
        move |app: &mut App, tx: &mut Tx| {
            app.star(&of.0, &of.1);
            tx.focus_when_shown(SEARCH, false);
        },
    );
    // Two accounts of one agent may have the same models.
    let twins =
        app.accounts_here().iter().filter(|it| it.provider == account.provider && can_work(app, it)).count();
    let of = (twins > 1).then(|| {
        text(account.name.clone()).key("of").font(font::SMALL).color(theme.muted).truncate().shrink()
    });
    let keys = (at < 9).then(|| {
        let keys = caps(&Keybind::new(&line_keys(at + 1)), texts).unwrap_or_default();
        row().key("keys").child(keycaps(look, &keys)).a11y_hidden()
    });
    let line = row()
        .key(line_key(at))
        .w_full()
        .h(size::ROW)
        .pl(8.0)
        .pr(6.0)
        .gap(8.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .hover(theme.pointed)
        .hover_group()
        .cursor(Cursor::Pointer)
        .role("option")
        .label(model.name.clone())
        .a11y_selected(chosen)
        .child(agent(&account.provider, look, 16.0))
        .child(
            text(model.name.clone()).key("name").font(font::UI_MEDIUM).color(theme.text).truncate().shrink(),
        )
        .children(chosen.then(|| icon(&icons::CHECK, 14.0).key("chosen").color(theme.text).a11y_hidden()))
        .children(of)
        .child(spacer())
        .child(row().key("marks").children(other).child(star))
        .children(keys)
        .on_press(move |app: &mut App, tx: &mut Tx| app.take(at, tx));
    if pointed { line.fill(theme.pointed) } else { line }
}

/// How hard the chosen model thinks, and what else it can be told. Only some can.
fn choices(app: &App, picker: &Picker, look: &Look) -> Option<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let groups = groups_of(app);
    let model = current(app).map(|it| it.name.clone()).unwrap_or_default();
    let head = row()
        .key("head")
        .w_full()
        .h(40.0)
        .px(12.0)
        .gap(6.0)
        .center_y()
        .child(text(groups.first()?.title(texts)).font(font::UI_MEDIUM).color(theme.text))
        .child(text(model).key("model").font(font::SMALL).color(theme.muted).truncate().shrink());
    let below =
        el().key("line").w_full().h(1.0).fill(if picker.aside.is_some() { theme.accent } else { theme.line });
    let list = col()
        .key("choices")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .padding(6.0)
        .gap(1.0)
        .scroll(ScrollSpec::default())
        .children(groups.into_iter().enumerate().flat_map(|(at, it)| {
            // The first one is named at the top.
            let title = (at > 0).then(|| title(it.title(texts), look).key(format!("{}-title", it.key())));
            title.into_iter().chain([group(app, picker, at, it, look)])
        }));
    Some(col().key("efforts").w(EFFORTS).h_full().min_h(0.0).child(head).child(below).child(list))
}

fn group(app: &App, picker: &Picker, at: usize, group: Group, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let chosen = group.chosen(&app.setup());
    let most = group.choices.len().saturating_sub(1);
    let (extra, title) = (group.extra, group.title(texts));
    let lines = group.choices.iter().cloned().enumerate().map(|(level, id)| {
        let name = match extra {
            None => effort_name(id.as_deref(), texts),
            Some(extra) => extra_name(app, extra, id.as_deref(), texts),
        };
        let chosen = level == chosen;
        let line = row()
            .key(group.line_key(id.as_ref()))
            .w_full()
            .h(size::ROW)
            .px(8.0)
            .gap(8.0)
            .center_y()
            .radius(size::CONTROL_RADIUS)
            .hover(theme.pointed)
            .cursor(Cursor::Pointer)
            .role("radio")
            .label(name.clone())
            .checked(chosen)
            .children(extra.is_none().then(|| strength(level, most, look)))
            .child(text(name).key("name").font(font::UI_MEDIUM).color(theme.text).truncate().shrink())
            .child(spacer())
            .children(chosen.then(|| icon(&icons::CHECK, 14.0).color(theme.text).a11y_hidden()))
            .on_press(move |app: &mut App, tx: &mut Tx| {
                app.choose_in(extra, id.clone());
                app.go_aside(Some(at), tx);
                tx.focus_when_shown(SEARCH, false);
            });
        if chosen && picker.aside == Some(at) { line.fill(theme.pointed) } else { line }
    });
    col()
        .key(format!("{}-list", group.key()))
        .w_full()
        .gap(1.0)
        .role("radiogroup")
        .label(title)
        .children(lines)
}

/// Bars that fill up with the effort. None of them does where it is left to the agent.
pub fn strength(level: usize, most: usize, look: &Look) -> El {
    let theme = &look.theme;
    let bars = (1..=most).map(|bar| {
        let high = 4.0 + 8.0 * bar as f32 / most as f32;
        let fill = if bar <= level { theme.text } else { theme.muted.alpha(0.35) };
        el().key(bar.to_string()).size(2.0, high).radius(1.0).fill(fill)
    });
    row()
        .size(size::ICON, size::ICON)
        .pb(2.0)
        .gap(1.0)
        .justify_center()
        .items_end()
        .children(bars)
        .a11y_hidden()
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
