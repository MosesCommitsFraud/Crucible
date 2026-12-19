//! One window for the model and how hard it thinks. It stays open after choosing a model, because the
//! effort usually comes next.

use crucible_kit::{Look, Texts};
use crucible_proto::{Account, Model};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Key, KeyEvent, ScrollSpec, TextEdit, Tx, col, el, icon, row, spacer, text};
use rune_kit::{Placement, Popover, TextInput};

use crate::app::{App, Setup};
use crate::emblem::agent;

const WIDTH: f32 = 400.0;
/// Of the models. More of them scroll.
const HEIGHT: f32 = 320.0;
const SEARCH: &str = "model-search";
/// Where the models of an agent start, next to its sign.
const NESTED: f32 = 34.0;

/// The open window.
pub struct Picker {
    search: TextEdit,
    /// The line the arrow keys are on: in the models, or in the efforts.
    line: usize,
    efforts: bool,
    /// What was searched for when the line was chosen. Another search starts at its first line.
    searched: String,
}

impl Picker {
    fn at(&self) -> (usize, bool) {
        if self.searched == self.search.text { (self.line, self.efforts) } else { (0, false) }
    }
}

impl App {
    pub fn pick(&mut self, tx: &mut Tx) {
        self.picker =
            Some(Picker { search: TextEdit::new(""), line: 0, efforts: false, searched: String::new() });
        let chosen = offered(self, "").iter().position(|it| is_chosen(self, it.0, it.1));
        self.point(chosen.unwrap_or(0), false);
        tx.focus_when_shown(SEARCH, false);
    }

    fn point(&mut self, line: usize, efforts: bool) {
        if let Some(picker) = &mut self.picker {
            (picker.line, picker.efforts) = (line, efforts);
            picker.searched = picker.search.text.clone();
        }
    }

    fn choose_model(&mut self, account: &str, model: &str) {
        if self.open.is_none() {
            self.account = Some(account.to_owned());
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
        let search = self.picker.as_ref().map(|it| it.search.text.clone()).unwrap_or_default();
        let Some((account, model)) = offered(self, &search).get(line).copied() else { return };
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
        self.point(line, false);
    }

    fn choose_effort(&mut self, effort: Option<String>) {
        self.configure(Setup { effort, ..self.setup() });
    }

    /// Up and down go through the models, left and right through the efforts below them. While a search is
    /// written, the caret comes first.
    fn picker_key(&mut self, key: &KeyEvent, tx: &mut Tx) -> bool {
        let Some(picker) = &self.picker else { return false };
        let (line, in_efforts) = picker.at();
        let searching = !picker.search.text.is_empty();
        let search = &picker.search;
        let (models, efforts) = (offered(self, &search.text).len(), efforts_of(self).len());
        let last = if in_efforts { efforts } else { models }.saturating_sub(1);
        match key.key {
            Key::Escape => self.picker = None,
            Key::Up if in_efforts => {
                let chosen = offered(self, "").iter().position(|it| is_chosen(self, it.0, it.1));
                self.point(chosen.unwrap_or(0), false);
            }
            Key::Left | Key::Right if in_efforts => {
                let line = if key.key == Key::Left { line.saturating_sub(1) } else { (line + 1).min(last) };
                self.point(line, true);
                // It shows at once what it does.
                if let Some(effort) = efforts_of(self).get(line).cloned() {
                    self.choose_effort(effort);
                }
            }
            Key::Up | Key::Down if !in_efforts => {
                let line = if key.key == Key::Up { line.saturating_sub(1) } else { (line + 1).min(last) };
                self.point(line, false);
                tx.scroll_into_view(line_key(line, false));
            }
            Key::Left | Key::Right if !searching && efforts > 0 => self.point_at_effort(),
            Key::Enter if key.mods.shift && !in_efforts => self.toggle_other(line),
            Key::Enter => self.take(line, in_efforts),
            _ => return false,
        }
        true
    }

    fn point_at_effort(&mut self) {
        let chosen = self.setup().effort;
        let line = efforts_of(self).iter().position(|it| *it == chosen).unwrap_or(0);
        self.point(line, true);
    }

    fn take(&mut self, line: usize, in_efforts: bool) {
        if in_efforts {
            if let Some(effort) = efforts_of(self).get(line).cloned() {
                self.choose_effort(effort);
                self.picker = None;
            }
            return;
        }
        let search = self.picker.as_ref().map(|it| it.search.text.clone()).unwrap_or_default();
        let chosen = offered(self, &search).get(line).map(|it| (it.0.id.clone(), it.1.id.clone()));
        let Some((account, model)) = chosen else { return };
        self.choose_model(&account, &model);
        self.point(line, false);
        if !efforts_of(self).is_empty() {
            self.point_at_effort();
        }
    }
}

/// The same way to work with another model, as far as its agent can do that.
fn with_model(mut setup: Setup, account: &Account, model: &str) -> Setup {
    let offers = &account.capabilities;
    setup.model = Some(model.to_owned());
    setup.effort = setup.effort.filter(|it| offers.efforts.contains(it));
    if !offers.modes.contains(&setup.mode) {
        setup.mode = Default::default();
    }
    setup
}

/// The models that can be chosen, with who runs them. A thread stays with its agent.
fn offered<'a>(app: &'a App, search: &str) -> Vec<(&'a Account, &'a Model)> {
    let own = app.thread().map(|it| it.account.as_str());
    let words: Vec<String> = search.split_whitespace().map(str::to_lowercase).collect();
    let accounts = app.accounts.iter().filter(|it| match own {
        Some(own) => it.id == own,
        None => it.problem.is_none(),
    });
    let models = accounts.flat_map(|account| account.models.iter().map(move |model| (account, model)));
    models
        .filter(|(account, model)| {
            let text = format!("{} {}", account.name, model.name).to_lowercase();
            words.iter().all(|word| text.contains(word))
        })
        .collect()
}

/// `None` leaves it to the agent.
fn efforts_of(app: &App) -> Vec<Option<String>> {
    let efforts = app.account().map(|it| it.capabilities.efforts.as_slice()).unwrap_or_default();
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

fn line_key(line: usize, efforts: bool) -> String {
    format!("{}-{line}", if efforts { "effort" } else { "model" })
}

pub fn effort_name(effort: Option<&str>, texts: &Texts) -> String {
    match effort {
        None => texts.effort_default.into(),
        Some("low") => texts.effort_low.into(),
        Some("medium") => texts.effort_medium.into(),
        Some("high") => texts.effort_high.into(),
        Some("xhigh") => texts.effort_xhigh.into(),
        Some("max") => texts.effort_max.into(),
        Some(other) => other.into(),
    }
}

/// The button that opens the window, saying what is chosen. `full` shows the effort next to the model.
pub fn picker(app: &App, look: &Look, full: bool, layer: &mut Vec<El>) -> Option<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let model = current(app)?;
    let effort = app.setup().effort.map(|it| effort_name(Some(&it), texts));
    let open = app.picker.is_some();
    let others = match app.others().len() {
        0 => None,
        count => Some(format!("+{count}")),
    };
    let provider = app.account().map(|it| it.provider.as_str()).unwrap_or_default();
    let trigger = row()
        .h(size::ROW)
        .px(8.0)
        .gap(6.0)
        .center_y()
        .min_w(0.0)
        .shrink()
        .radius(size::CONTROL_RADIUS)
        .hover(theme.raised)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{}: {} {}", texts.model, model.name, effort.as_deref().unwrap_or_default()))
        .expanded(open)
        .focusable(true)
        .child(agent(provider, look, 16.0))
        .child(
            text(model.name.clone()).key("model").font(font::UI_MEDIUM).color(theme.text).truncate().shrink(),
        )
        .children(effort.filter(|_| full).map(|it| text(it).key("effort").font(font::UI).color(theme.muted)))
        .children(others.map(|it| text(it).key("others").font(font::UI).color(theme.muted)))
        .child(icon(&icons::CHEVRON_DOWN, 14.0).color(theme.muted).a11y_hidden())
        .on_press(
            |app: &mut App, tx: &mut Tx| if app.picker.is_some() { app.picker = None } else { app.pick(tx) },
        );
    let mut popover = Popover::new("picker")
        .trigger(trigger)
        .label(texts.model)
        .open(open)
        .placement(Placement::TopEnd)
        .padding(0.0)
        .width(WIDTH)
        .on_key(App::picker_key)
        .on_close(|app: &mut App| app.picker = None);
    if let Some(picker) = &app.picker {
        popover = popover.child(body(app, picker, look));
    }
    Some(popover.build(&theme.kit, layer))
}

fn body(app: &App, picker: &Picker, look: &Look) -> El {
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
        .h(size::HEADER)
        .pl(12.0)
        .center_y()
        .child(icon(&icons::SEARCH, 14.0).color(theme.muted).a11y_hidden())
        .child(row().key("text").grow(1.0).min_w(0.0).child(field));
    let models = offered(app, &picker.search.text);
    let (line_at, in_efforts) = picker.at();
    let mut lines = Vec::new();
    let mut before = None;
    for (line, (account, model)) in models.iter().enumerate() {
        if before != Some(&account.id) {
            let first = before.is_none();
            before = Some(&account.id);
            let name = text(account.name.clone()).font(font::SMALL_MEDIUM).color(theme.muted).truncate();
            lines.push(
                row()
                    .key(format!("agent-{}", account.id))
                    .w_full()
                    .h(if first { 28.0 } else { 36.0 })
                    .pt(if first { 0.0 } else { 8.0 })
                    .px(8.0)
                    .gap(8.0)
                    .center_y()
                    .child(agent(&account.provider, look, 18.0))
                    .child(name.shrink()),
            );
        }
        let pointed = !in_efforts && line_at == line;
        let chosen = is_chosen(app, account, model);
        let other = (app.takes_others() && !chosen).then(|| {
            let gets = app.gets_too(account, model);
            let (glyph, label) = if gets {
                (&icons::CHECK, texts.not_this_model)
            } else {
                (&icons::PLUS, texts.also_this_model)
            };
            let button = row()
                .key("also")
                .size(24.0, 24.0)
                .center()
                .radius(6.0)
                .hover_fill(theme.line)
                .cursor(Cursor::Pointer)
                .role("button")
                .label(format!("{label}: {}", model.name))
                .help(label)
                .checked(gets)
                .child(icon(glyph, 14.0).color(theme.muted).a11y_hidden())
                .on_press(move |app: &mut App, tx: &mut Tx| {
                    app.toggle_other(line);
                    // The keys go on in the search.
                    tx.focus_when_shown(SEARCH, false);
                });
            if gets || pointed { button } else { button.group_opacity(0.0, 1.0) }
        });
        lines.push(
            choice(&model.name, chosen, pointed, look)
                .key(line_key(line, false))
                .pl(NESTED)
                .hover_group()
                // The marks of all lines are below each other.
                .pr(if chosen { 9.0 } else { 4.0 })
                .children(other)
                .on_press(move |app: &mut App| app.take(line, false)),
        );
    }
    if models.is_empty() {
        lines.push(title(texts.nothing_found, look).key("nothing"));
    }
    let list = col()
        .key("model-list")
        .w_full()
        .max_h(HEIGHT)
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
    col().key("body").w_full().child(search).child(list).children(note).children(efforts(
        app,
        in_efforts.then_some(line_at),
        look,
    ))
}

/// How hard the model thinks, as steps that fill up. `pointed` is the one the arrow keys are on.
fn efforts(app: &App, pointed: Option<usize>, look: &Look) -> Option<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let efforts = efforts_of(app);
    let chosen = efforts.iter().position(|it| *it == app.setup().effort).unwrap_or(0);
    let last = efforts.len().checked_sub(1)?;
    let steps = efforts.iter().enumerate().map(|(line, effort)| {
        let name = effort_name(effort.as_deref(), texts);
        let (on, full) = (line == chosen, line <= chosen && chosen > 0);
        // The first one leaves it to the agent, so it fills nothing.
        let fill = match (full, on) {
            (true, _) => theme.accent,
            (false, true) => theme.muted,
            _ => theme.raised,
        };
        let step = col()
            .key(line_key(line, true))
            .grow(1.0)
            .w(0.0)
            .h(40.0)
            .gap(6.0)
            .center()
            .radius(6.0)
            .hover(theme.raised)
            .cursor(Cursor::Pointer)
            .role("radio")
            .label(name.clone())
            .checked(on)
            .child(el().key("bar").w_full().px(2.0).h(4.0).radius(2.0).fill(fill))
            .child(
                text(name)
                    .key("name")
                    .font(if on { font::SMALL_MEDIUM } else { font::SMALL })
                    .color(if on { theme.text } else { theme.muted })
                    .truncate(),
            )
            .on_press(move |app: &mut App| app.take(line, true));
        if pointed == Some(line) { step.fill(theme.raised) } else { step }
    });
    let steps: Vec<El> = steps.collect();
    let heading = row()
        .key("title")
        .w_full()
        .px(4.0)
        .child(text(texts.effort).font(font::SMALL_MEDIUM).color(theme.muted))
        .child(spacer())
        .child(text(effort_name(efforts[chosen].as_deref(), texts)).font(font::SMALL).color(if chosen > 0 {
            theme.accent
        } else {
            theme.muted
        }));
    Some(
        col().key("efforts").w_full().px(10.0).pt(10.0).pb(6.0).gap(4.0).child(heading).child(
            row()
                .key("steps")
                .w_full()
                .gap(if last > 4 { 2.0 } else { 4.0 })
                .role("radiogroup")
                .label(texts.effort)
                .children(steps),
        ),
    )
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

fn choice(name: &str, chosen: bool, pointed: bool, look: &Look) -> El {
    let theme = &look.theme;
    let line = row()
        .w_full()
        .h(size::ROW)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(6.0)
        .hover(theme.raised)
        .cursor(Cursor::Pointer)
        .role("option")
        .label(name)
        .a11y_selected(chosen)
        .child(text(name.to_owned()).font(font::UI).color(theme.text).truncate().shrink())
        .child(spacer())
        .children(chosen.then(|| icon(&icons::CHECK, 14.0).color(theme.accent).a11y_hidden()));
    if pointed { line.fill(theme.raised) } else { line }
}
