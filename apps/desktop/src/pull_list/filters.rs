//! The menus above the list: in what order it stands and what it leaves out.

use std::collections::BTreeMap;

use crucible_kit::{Button, Kind, Look, Size};
use crucible_proto::{Label, ProjectId, PullState, PullTraits, ReviewWanted, Suggest, Suggested};
use crucible_theme::{font, icons, size};
use rune::{Color, El, Icon, SurfaceFit, TextEdit, Tx, col, el, icon, row, text};
use rune_kit::{Menu, MenuEntry, MenuItem, MenuState, Placement, TextInput};

use super::order::{Part, Sort, State};
use super::{PullList, Wanted, query};
use crate::app::App;
use crate::emblem::emblem;
use crate::overview;
use crate::settled::Machine;
use crate::views::{GAP, rule};

/// The menus that open.
pub const SORT: usize = 0;
pub const FILTERS: usize = 1;
pub const STATE: usize = 2;
pub const PART: usize = 3;
pub const HOST: usize = 4;
const GRAPH: usize = 5;

/// How many labels are chosen at most, and how many people are offered.
const LABELS: usize = 10;
const PEOPLE: usize = 30;
const SIGN: f32 = 14.0;
/// How wide a part with a search is at least.
const SEARCHED: f32 = 200.0;

type Change = Box<dyn Fn(&mut Wanted)>;

/// One of the values a filter takes.
struct Choice {
    key: String,
    sign: El,
    name: String,
    on: bool,
    /// Why it cannot be chosen.
    missing: Option<String>,
    change: Change,
}

pub fn sign(look: &Look, glyph: &'static Icon) -> El {
    icon(glyph, SIGN).color(look.theme.t.muted_foreground.alpha(0.8)).a11y_hidden()
}

fn choice(
    look: &Look,
    glyph: &'static Icon,
    name: impl Into<String>,
    on: bool,
    change: impl Fn(&mut Wanted) + 'static,
) -> Choice {
    let name = name.into();
    let (key, change) = (name.clone(), Box::new(change));
    Choice { key, sign: sign(look, glyph), name, on, missing: None, change }
}

/// The picture stands closer to the edge than the kit puts it.
pub fn lead(sign: El) -> El {
    row().ml(-6.0).mr(-2.0).child(sign)
}

impl Choice {
    fn item(self, look: &Look, marked: bool) -> MenuItem {
        let item = MenuItem::new(self.name).key(self.key).lead(lead(self.sign));
        let item = if marked { item.checked(self.on) } else { item };
        let item = if self.on { item.a11y_description(look.texts.marked) } else { item };
        let item = match self.missing {
            Some(why) => item.shortcut(format!("· {}", look.texts.unavailable)).help(why).aria_disabled(true),
            None => item,
        };
        let change = self.change;
        item.selected(self.on).on_select(move |app: &mut App| app.want_pulls(&*change))
    }
}

pub fn states(now: State, look: &Look) -> Vec<(State, &'static Icon, &'static str, bool)> {
    let texts = look.texts;
    let all = State::ALL.into_iter().map(|state| {
        let (glyph, name) = match state {
            State::All => (&icons::LAYERS, texts.filter_all),
            State::Open => (&icons::GIT_PULL_REQUEST_ARROW, texts.pulls_open),
            State::Closed => (&icons::GIT_PULL_REQUEST_CLOSED, texts.pulls_closed),
            State::Merged => (&icons::GIT_MERGE, texts.pulls_merged),
        };
        (state, glyph, name, now == state)
    });
    all.collect()
}

fn state_choices(app: &App, look: &Look) -> Vec<Choice> {
    let states = states(app.pull_list.wanted.state, look).into_iter();
    states.map(|(it, glyph, name, on)| choice(look, glyph, name, on, move |page| page.state = it)).collect()
}

fn part_choices(app: &App, look: &Look) -> Vec<Choice> {
    let texts = look.texts;
    let all = Part::ALL.into_iter().map(|part| {
        let (glyph, name) = match part {
            Part::All => (&icons::LAYERS, texts.filter_all),
            Part::Reviewing => (&icons::EYE, texts.pulls_reviewing),
            Part::Authored => (&icons::PEN_LINE, texts.pulls_authored),
        };
        choice(look, glyph, name, app.pull_list.wanted.part == part, move |page| page.part = part)
    });
    all.collect()
}

/// A filter that the search can say too. The menu has the last word then.
fn trait_choice<T: Copy + PartialEq + 'static>(
    look: &Look,
    (glyph, name): (&'static Icon, &str),
    now: Option<T>,
    value: Option<T>,
    of: fn(&mut PullTraits) -> &mut Option<T>,
    typed: fn(&PullTraits) -> bool,
) -> Choice {
    choice(look, glyph, name, now == value, move |page| {
        page.words = query::without(&page.words, typed);
        *of(&mut page.traits) = value;
    })
}

fn draft_choices(traits: &PullTraits, look: &Look) -> Vec<Choice> {
    let texts = look.texts;
    let all = [
        (None, &icons::LAYERS, texts.filter_all),
        (Some(true), &icons::GIT_PULL_REQUEST_DRAFT, texts.drafts_only),
        (Some(false), &icons::EYE_OFF, texts.hide_drafts),
    ];
    let of = |(value, glyph, name)| {
        trait_choice(look, (glyph, name), traits.draft, value, |it| &mut it.draft, |it| it.draft.is_some())
    };
    all.into_iter().map(of).collect()
}

fn review_choices(traits: &PullTraits, look: &Look) -> Vec<Choice> {
    let texts = look.texts;
    let all = [
        (None, &icons::LAYERS, texts.filter_all),
        (Some(ReviewWanted::Approved), &icons::CIRCLE_CHECK, texts.review_approved),
        (Some(ReviewWanted::Refused), &icons::CIRCLE_X, texts.review_refused),
        (Some(ReviewWanted::Needed), &icons::CIRCLE_DASHED, texts.review_needed),
        (Some(ReviewWanted::None), &icons::CIRCLE_SLASH, texts.review_none),
    ];
    let of = |(value, glyph, name)| {
        trait_choice(look, (glyph, name), traits.review, value, |it| &mut it.review, |it| it.review.is_some())
    };
    all.into_iter().map(of).collect()
}

fn check_choices(traits: &PullTraits, look: &Look) -> Vec<Choice> {
    let texts = look.texts;
    let all = [
        (None, &icons::LAYERS, texts.filter_all),
        (Some(true), &icons::CIRCLE_CHECK, texts.checks_passing),
        (Some(false), &icons::CIRCLE_X, texts.checks_failing),
    ];
    let of = |(value, glyph, name)| {
        let typed = |it: &PullTraits| it.passing.is_some();
        trait_choice(look, (glyph, name), traits.passing, value, |it| &mut it.passing, typed)
    };
    all.into_iter().map(of).collect()
}

fn project_choices(app: &App, look: &Look) -> Vec<Choice> {
    let chosen = app.pull_list.wanted.project;
    let mut all: Vec<Choice> = overview::projects(app)
        .into_iter()
        .map(|it| {
            let id = it.id;
            let missing = app.no_pulls_of(id).map(|it| crate::reason::said(it, look.texts));
            let sign = emblem(app, it, look, SIGN);
            let change: Change = Box::new(move |page| page.project = Some(id));
            Choice {
                key: id.to_string(),
                sign,
                name: it.name.clone(),
                on: chosen == Some(id),
                missing,
                change,
            }
        })
        .collect();
    all.sort_by_key(|it| it.missing.is_some());
    let every = choice(look, &icons::LAYERS, look.texts.all_projects, chosen.is_none(), |page| {
        page.project = None;
    });
    std::iter::once(every).chain(all).collect()
}

/// The menu with the projects, of which the graph shows one.
pub fn graph_project(app: &App, shown: ProjectId, face: El, look: &Look, layer: &mut Vec<El>) -> El {
    // The first one stands for all of them.
    let mut choices: Vec<Choice> = project_choices(app, look).into_iter().skip(1).collect();
    choices.iter_mut().for_each(|it| it.on = it.key == shown.to_string());
    simple(app, look, layer, (GRAPH, look.texts.filter_by_project), face, choices)
}

fn machine_choices(app: &App, look: &Look) -> Vec<Choice> {
    let (texts, chosen) = (look.texts, &app.pull_list.wanted.machine);
    let of = |glyph, name: String, machine: Machine| {
        let on = *chosen == machine;
        choice(look, glyph, name, on, move |page| (page.machine, page.project) = (machine.clone(), None))
    };
    let others = app.others.all.iter().map(|it| {
        let (home, address) = (Some(it.address.clone()), it.address.to_string());
        let choice = of(app.picture_of(&home), app.name_of(&home), Machine::Other(address.clone()));
        Choice { key: address, ..choice }
    });
    let all = [
        of(&icons::LAYERS, texts.all_servers.to_owned(), Machine::Any),
        of(app.picture_of(&None), app.name_of(&None), Machine::Here),
    ];
    all.into_iter().chain(others).collect()
}

/// The hosts of the projects, as far as they are known.
pub fn hosts(app: &App) -> Vec<String> {
    let known = app.repositories.iter().filter(|it| app.state.projects.contains_key(it.0));
    let homes = known.filter_map(|it| it.1.as_ref()?.home.as_deref());
    let homes = homes.filter_map(|it| it.split_once('/')).map(|it| it.0);
    let listed = app.pull_list.answers.values().flatten().filter_map(|it| it.found.as_ref());
    let listed = listed.flat_map(|it| &it.pulls).map(|it| super::place(&it.url).0);
    let mut all: Vec<_> = listed.chain(homes).map(str::to_lowercase).collect();
    all.sort();
    all.dedup();
    all
}

/// What a host is called: its kind, unless there are several of it.
fn host_name(all: &[String], host: &str) -> String {
    let kind = |it: &str| match it {
        "github.com" => Some("GitHub"),
        it if it.split('.').any(|it| it == "gitlab") => Some("GitLab"),
        it if it.ends_with(".ghe.com") || it.split('.').any(|it| it == "github") => Some("GitHub"),
        _ => None,
    };
    let own = kind(host);
    let alone = all.iter().filter(|it| kind(it) == own).count() == 1;
    own.filter(|_| alone).unwrap_or(host).to_owned()
}

fn host_choices(app: &App, look: &Look) -> Vec<Choice> {
    let (chosen, all) = (&app.pull_list.wanted.host, hosts(app));
    let every =
        choice(look, &icons::PLUG_2, look.texts.filter_all, chosen.is_none(), |page| page.host = None);
    let each = all.iter().map(|host| {
        let (name, on, host) = (host_name(&all, host), chosen.as_ref() == Some(host), host.clone());
        choice(look, &icons::GIT_BRANCH, name, on, move |page| page.host = Some(host.clone()))
    });
    std::iter::once(every).chain(each).collect()
}

fn menu_state(app: &App, at: usize) -> &MenuState {
    &app.pull_list.menus[at]
}

/// A menu with the values of one filter, or with the orders the list can have.
fn simple(
    app: &App,
    look: &Look,
    layer: &mut Vec<El>,
    (at, label): (usize, &str),
    face: El,
    choices: Vec<Choice>,
) -> El {
    let menu = Menu::new(format!("pulls-by-{at}"))
        .label(label)
        .trigger(face)
        .gutter(GAP)
        .open_state(menu_state(app, at), move |app: &mut App| &mut app.pull_list.menus[at]);
    choices.into_iter().map(|it| it.item(look, false)).fold(menu, Menu::item).build(&look.theme.kit, layer)
}

pub fn sort(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let all = Sort::ALL.into_iter().map(|sort| {
        let (glyph, name) = match sort {
            Sort::Ready => (&icons::LIST_CHECKS, texts.sort_ready),
            Sort::Blocked => (&icons::USER_LOCK, texts.sort_blocked),
            Sort::Updated => (&icons::CLOCK, texts.sort_updated),
            Sort::Newest => (&icons::CALENDAR_ARROW_DOWN, texts.sort_newest),
            Sort::Oldest => (&icons::CALENDAR_ARROW_UP, texts.sort_oldest),
            Sort::Largest => (&icons::MAXIMIZE_2, texts.sort_largest),
            Sort::Smallest => (&icons::MINIMIZE_2, texts.sort_smallest),
        };
        choice(look, glyph, name, app.pull_list.wanted.sort == sort, move |page| page.sort = sort)
    });
    let choices: Vec<_> = all.collect();
    let now = choices.iter().find(|it| it.on).map_or("", |it| it.name.as_str());
    let said = format!("{}: {now}", texts.sort_pulls);
    // The usual order goes without saying.
    let face = if app.pull_list.wanted.sort == Sort::default() {
        Button::sign(&icons::ARROW_DOWN_UP, &said)
    } else {
        Button::new(now).glyph(&icons::ARROW_DOWN_UP).said(&said).help(texts.sort_pulls)
    };
    let face = face.kind(Kind::GhostMuted).size(Size::Sm).on(menu_state(app, SORT).is_open()).face(look);
    simple(app, look, layer, (SORT, texts.sort_pulls), face, choices)
}

/// The sign that opens the filters, with how many of them are set.
pub fn funnel(count: usize, open: bool, look: &Look) -> El {
    let (said, set) = (look.texts.filters, count.to_string());
    let face = if count > 0 {
        Button::new(&set).glyph(&icons::LIST_FILTER).said(said).help(said)
    } else {
        Button::sign(&icons::LIST_FILTER, said)
    };
    face.kind(Kind::GhostMuted).size(Size::Sm).on(open).face(look)
}

/// The filters that matter most, in the bar above a list that was scrolled.
pub fn above(app: &App, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let texts = look.texts;
    let muted = look.theme.t.muted_foreground;
    let mut all = vec![
        ((STATE, texts.filter_state), state_choices(app, look)),
        ((PART, texts.filter_part), part_choices(app, look)),
    ];
    if hosts(app).len() > 1 {
        all.push(((HOST, texts.filter_host), host_choices(app, look)));
    }
    let of = |(at, choices): ((usize, &str), Vec<Choice>)| {
        let now = choices.iter().find(|it| it.on).map_or("", |it| it.name.as_str());
        let arrow = icon(&icons::CHEVRON_DOWN, 12.0).color(muted.alpha(muted.a * 0.7)).a11y_hidden();
        let face = Button::new(now).kind(Kind::GhostMuted).size(Size::Sm).said(at.1).face(look).child(arrow);
        simple(app, look, layer, at, face, choices)
    };
    all.into_iter().map(of).collect()
}

/// The menu with all of them, each with its values beside it.
pub fn menu(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let (texts, wanted) = (look.texts, &app.pull_list.wanted);
    let traits = wanted.asked().traits;
    let face = funnel(wanted.filters(), menu_state(app, FILTERS).is_open(), look);
    let menu = Menu::new("pulls-by-filters")
        .label(texts.filters)
        .trigger(face)
        .placement(Placement::BottomEnd)
        .gutter(GAP)
        .open_state(menu_state(app, FILTERS), |app: &mut App| &mut app.pull_list.menus[FILTERS]);
    let simple = |name: &'static str, choices: Vec<Choice>| {
        let now = choices.iter().position(|it| it.on).unwrap_or(0);
        let (glyph, value) = (choices[now].sign.clone(), choices[now].name.clone());
        let mut lines = vec![MenuEntry::Label(name.to_owned())];
        lines.extend(choices.into_iter().map(|it| MenuEntry::item(it.item(look, true))));
        part(app, name, glyph, value, lines)
    };
    let menu = menu
        .item(simple(texts.filter_by_state, state_choices(app, look)))
        .item(simple(texts.filter_by_part, part_choices(app, look)))
        .custom(rule(look))
        .item(authors(app, &traits, look))
        .item(labels(app, &traits, look))
        .item(simple(texts.filter_by_draft, draft_choices(&traits, look)))
        .item(simple(texts.filter_by_review, review_choices(&traits, look)))
        .item(simple(texts.checks, check_choices(&traits, look)));
    let menu = if hosts(app).len() > 1 {
        menu.custom(rule(look)).item(simple(texts.filter_by_host, host_choices(app, look)))
    } else {
        menu
    };
    let menu = if app.others.all.is_empty() {
        menu
    } else {
        menu.custom(rule(look)).item(simple(texts.filter_by_server, machine_choices(app, look)))
    };
    let menu = menu.custom(rule(look)).item(simple(texts.filter_by_project, project_choices(app, look)));
    menu.build(&look.theme.kit, layer)
}

/// A line of the menu with more of them beside it.
fn part(app: &App, name: &'static str, sign: El, value: String, lines: Vec<MenuEntry>) -> MenuItem {
    searched(app, (name, None), sign, value, lines)
}

/// The same for one whose lines the forge can be searched for.
fn searched(
    app: &App,
    (name, of): (&'static str, Option<Suggest>),
    sign: El,
    value: String,
    lines: Vec<MenuEntry>,
) -> MenuItem {
    let open = app.pull_list.part == Some(name);
    let item = MenuItem::new(name).key(name).lead(lead(sign)).shortcut(value);
    item.submenu(lines, open).on_submenu_tx(move |app: &mut App, open, tx: &mut Tx| {
        app.pull_list.open_part(name, open, tx);
        if open {
            app.pull_list.part_of = of;
            app.look_at_pull_options();
        }
    })
}

impl App {
    /// Where the forge is searched for what the user writes above people or labels, and for what.
    pub fn filter_looks_for(&self) -> Option<(Vec<ProjectId>, Suggest, String)> {
        let list = &self.pull_list;
        let of = list.part_of.filter(|_| list.part.is_some() && menu_state(self, FILTERS).is_open())?;
        Some((self.pull_places().collect(), of, list.part_search.text.clone()))
    }

    /// What it has found, and whether there may be more.
    fn filter_suggestions(&self) -> (Vec<&Suggested>, bool) {
        let Some((projects, of, words)) = self.filter_looks_for() else { return (Vec::new(), false) };
        let known: Vec<_> = projects.iter().map(|it| self.suggestions.known(*it, of, &words)).collect();
        let asking = self.link.is_some() && known.iter().any(|it| it.asking);
        (known.into_iter().flat_map(|it| it.all).collect(), asking)
    }
}

impl PullList {
    fn open_part(&mut self, name: &'static str, open: bool, tx: &mut Tx) {
        if open {
            if self.part != Some(name) {
                self.part_search = TextEdit::new("");
                tx.focus_when_shown(SEARCH, false);
            }
            self.part = Some(name);
        } else {
            self.part.take_if(|it| *it == name);
        }
    }
}

const SEARCH: &str = "filter-search";

/// The field above people and labels.
fn search(app: &App, name: &'static str, look: &Look) -> MenuEntry {
    let waits = app.pull_list.options.values().any(Option::is_none) || app.filter_suggestions().1;
    search_line(&app.pull_list.part_search, SEARCH, name, waits, look, |app| &mut app.pull_list.part_search)
}

/// The field at the top of a list in a menu. `waits` says that more of the list is on its way.
pub fn search_line(
    words: &TextEdit,
    key: &'static str,
    name: &'static str,
    waits: bool,
    look: &Look,
    edit: fn(&mut App) -> &mut TextEdit,
) -> MenuEntry {
    let t = &look.theme.t;
    let sign = if waits {
        crucible_kit::spinner(look, size::ICON, t.muted_foreground)
    } else {
        crucible_kit::glass(look)
    };
    let field = TextInput::new(words)
        .plain()
        .label(name)
        .placeholder(name)
        .text_style(font::UI)
        .width(None)
        .on_edit(edit)
        .build(&look.theme.kit)
        .key(key);
    let line = row()
        .w_full()
        .pb(6.0)
        .gap(4.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border.alpha(t.border.a * 0.7))
        .child(sign)
        .child(row().ml(-8.0).grow(1.0).min_w(0.0).child(field));
    MenuEntry::Custom(col().key("search").w_full().px(8.0).pt(6.0).pb(4.0).child(line))
}

pub fn nobody(words: &str) -> MenuEntry {
    MenuEntry::item(MenuItem::new(words).key("none").aria_disabled(true))
}

/// The round picture of somebody, or the first letter of their name.
pub fn face(look: &Look, login: &str, side: f32) -> El {
    let t = &look.theme.t;
    if let Some(image) = crate::faces::of(login) {
        let place = row().size(side, side).fill(t.muted).clip_rounded(side / 2.0).a11y_hidden();
        return place.pixels_fit(image.pixels(), SurfaceFit::Fill);
    }
    let letter: String = login.chars().next().unwrap_or('?').to_uppercase().collect();
    let style = rune::TextStyle::new(10.0, 500.0).lh(side);
    let letter = text(letter).font(style).color(t.muted_foreground);
    row().size(side, side).center().radius(side / 2.0).fill(t.muted).child(letter).a11y_hidden()
}

fn authors(app: &App, traits: &PullTraits, look: &Look) -> MenuItem {
    let texts = look.texts;
    let chosen = traits.author.clone();
    let looks_for = app.pull_list.part_search.text.trim().to_lowercase();
    // How many of them the list shows, and how many are merged.
    let mut known: BTreeMap<String, (String, usize, usize)> = BTreeMap::new();
    for pull in app.known_pulls().filter(|it| !it.author.is_empty()) {
        let held = known.entry(pull.author.to_lowercase()).or_insert((pull.author.clone(), 0, 0));
        held.1 += usize::from(app.pull_list.wanted.state.has(pull.state));
        held.2 += usize::from(pull.state == PullState::Merged);
    }
    let mut all: Vec<_> = known.into_values().filter(|it| it.1 > 0).collect();
    all.sort_by_key(|it| std::cmp::Reverse((it.2, it.1)));
    let people = app.pull_list.options.values().flatten().flat_map(|it| &it.people);
    let (found, _) = app.filter_suggestions();
    let found = found.iter().flat_map(|it| &it.people).map(|it| &it.login);
    for name in people.chain(found) {
        if !all.iter().any(|it| it.0.eq_ignore_ascii_case(name)) {
            all.push((name.clone(), 0, 0));
        }
    }
    if let Some(chosen) = &chosen {
        let at = all.iter().position(|it| it.0.eq_ignore_ascii_case(chosen));
        let first = at.map_or_else(|| (chosen.clone(), 0, 0), |at| all.remove(at));
        all.insert(0, first);
    }
    let is_chosen = |name: &str| chosen.as_deref().is_some_and(|it| it.eq_ignore_ascii_case(name));
    all.retain(|it| is_chosen(&it.0) || it.0.to_lowercase().contains(&looks_for));
    all.truncate(PEOPLE);
    let choose = |name: Option<String>| {
        move |app: &mut App| {
            let name = name.clone();
            app.want_pulls(|page| {
                page.words = query::without(&page.words, |it| it.author.is_some());
                page.traits.author = name;
            });
        }
    };
    let anyone = MenuItem::new(texts.anyone).key("anyone").lead(lead(sign(look, &icons::LAYERS)));
    let mut lines = vec![
        search(app, texts.search_authors, look),
        MenuEntry::item(anyone.selected(chosen.is_none()).on_select(choose(None))),
    ];
    if all.is_empty() && app.pull_list.options.values().all(Option::is_some) {
        lines.push(nobody(texts.no_authors));
    }
    lines.extend(all.into_iter().map(|(name, _, merged)| {
        let item =
            MenuItem::new(name.clone()).key(format!("author-{name}")).lead(lead(face(look, &name, 16.0)));
        let item = if merged > 0 { item.shortcut((texts.merges_loaded)(merged)) } else { item };
        let on = is_chosen(&name);
        MenuEntry::item(item.selected(on).on_select(choose(Some(name))))
    }));
    let value = traits.author.clone().unwrap_or_else(|| texts.anyone.to_owned());
    let of = (texts.filter_by_author, Some(Suggest::People));
    searched(app, of, sign(look, &icons::USER_ROUND), value, lines).submenu_min_width(SEARCHED)
}

pub fn label_color(look: &Look, label: &Label) -> Color {
    label.color.map_or(look.theme.t.muted_foreground, Color::srgb)
}

fn labels(app: &App, traits: &PullTraits, look: &Look) -> MenuItem {
    let (t, texts) = (&look.theme.t, look.texts);
    let chosen: Vec<String> = traits.labels.iter().flatten().cloned().collect();
    let looks_for = app.pull_list.part_search.text.trim().to_lowercase();
    let mut known: BTreeMap<String, (Label, usize)> = BTreeMap::new();
    for pull in app.known_pulls().filter(|it| app.pull_list.wanted.state.has(it.state)) {
        for label in &pull.labels {
            known.entry(label.name.to_lowercase()).or_insert((label.clone(), 0)).1 += 1;
        }
    }
    let mut all: Vec<_> = known.into_values().collect();
    all.sort_by_key(|it| std::cmp::Reverse(it.1));
    let offered = app.pull_list.options.values().flatten().flat_map(|it| it.tags.iter().cloned());
    let named = chosen.iter().map(|name| Label { name: name.clone(), ..Label::default() });
    let (found, _) = app.filter_suggestions();
    let found = found.iter().flat_map(|it| it.labels.iter().cloned());
    for label in offered.chain(named).chain(found) {
        if !all.iter().any(|it| it.0.name.eq_ignore_ascii_case(&label.name)) {
            all.push((label, 0));
        }
    }
    let is_chosen = |name: &str| chosen.iter().any(|it| it.eq_ignore_ascii_case(name));
    all.retain(|it| is_chosen(&it.0.name) || it.0.name.to_lowercase().contains(&looks_for));
    let mut lines = vec![search(app, texts.search_labels, look)];
    if all.is_empty() && app.pull_list.options.values().all(Option::is_some) {
        lines.push(nobody(texts.no_labels));
    }
    lines.extend(all.into_iter().map(|(label, count)| {
        let on = is_chosen(&label.name);
        let mark = icon(&icons::CHECK, size::ICON).color(t.foreground.alpha(if on { 0.8 } else { 0.0 }));
        let dot = el().size(10.0, 10.0).radius(5.0).fill(label_color(look, &label));
        let sign = row().ml(-4.0).gap(8.0).center_y().child(mark).child(dot).a11y_hidden();
        let item = MenuItem::new(label.name.clone()).key(format!("label-{}", label.name)).lead(sign);
        let item = if count > 0 { item.shortcut(count.to_string()) } else { item };
        let item = if on { item.a11y_description(texts.marked) } else { item };
        // Those that were written as a choice between them stay one.
        let mut next = traits.labels.clone();
        if on {
            next.iter_mut().for_each(|it| it.retain(|it| !it.eq_ignore_ascii_case(&label.name)));
            next.retain(|it| !it.is_empty());
        } else {
            next.push(vec![label.name]);
        }
        MenuEntry::item(item.close_on_select(false).on_select(move |app: &mut App| {
            let next = next.clone();
            app.want_pulls(|page| {
                page.words = query::without(&page.words, |it| !it.labels.is_empty());
                page.traits.labels = next.into_iter().take(LABELS).collect();
            });
        }))
    }));
    let value =
        if chosen.is_empty() { texts.any_label.to_owned() } else { (texts.some_selected)(chosen.len()) };
    let of = (texts.filter_by_labels, Some(Suggest::Labels));
    searched(app, of, sign(look, &icons::TAG), value, lines).submenu_min_width(SEARCHED)
}
