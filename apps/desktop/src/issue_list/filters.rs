//! The menus above the list: in what order it stands and what it leaves out.

use std::collections::BTreeMap;

use crucible_kit::{Button, Kind, Look, Texts};
use crucible_proto::{Command, IssueSource, Label, ProjectId};
use crucible_theme::{font, icons, size};
use rune::{El, Icon, TextEdit, Tx, el, icon, row, text};
use rune_kit::{Menu, MenuEntry, MenuItem, MenuState, Placement};

use super::{IssueList, Part, State, Wanted};
use crate::app::App;
use crate::emblem::emblem;
use crate::overview;
use crate::pull_list::filters::{face, label_color, lead, nobody, search_line, sign};
use crate::views::{GAP, rule};

/// The menus that open.
pub const SORT: usize = 0;
pub const FILTERS: usize = 1;
pub const HOST: usize = 2;

/// How many labels are chosen at most, and how many people are offered.
const LABELS: usize = 20;
const PEOPLE: usize = 30;
const SIGN: f32 = 14.0;
/// How wide a part with a search is at least.
const SEARCHED: f32 = 200.0;
const SEARCH: &str = "issue-filter-search";
/// From how many projects on one looks for them.
const MANY: usize = 8;

/// One of the values a filter takes.
struct Choice {
    glyph: &'static Icon,
    name: String,
    on: bool,
    change: Box<dyn Fn(&mut Wanted)>,
}

fn choice(
    glyph: &'static Icon,
    name: impl Into<String>,
    on: bool,
    change: impl Fn(&mut Wanted) + 'static,
) -> Choice {
    Choice { glyph, name: name.into(), on, change: Box::new(change) }
}

impl Choice {
    fn item(self, look: &Look, marked: bool) -> MenuItem {
        let item = MenuItem::new(self.name.clone()).key(self.name).lead(lead(sign(look, self.glyph)));
        let item = if marked { item.checked(self.on) } else { item };
        let item = if self.on { item.a11y_description(look.texts.marked) } else { item };
        let change = self.change;
        item.selected(self.on).on_select(move |app: &mut App| app.want_issues(&*change))
    }
}

/// A state with its sign and its name.
type Named = (State, &'static Icon, fn(&'static Texts) -> &'static str);

/// The states a list can be narrowed to.
pub const STATES: [Named; 3] = [
    (State::Open, &icons::CIRCLE_DOT, |texts| texts.pulls_open),
    (State::Closed, &icons::CIRCLE_CHECK, |texts| texts.issues_closed),
    (State::All, &icons::LAYERS, |texts| texts.filter_all),
];

fn state_choices(app: &App, look: &Look) -> Vec<Choice> {
    let (texts, now) = (look.texts, app.issue_list.wanted.state);
    STATES.map(|(it, glyph, name)| choice(glyph, name(texts), now == it, move |page| page.state = it)).into()
}

fn part_choices(app: &App, look: &Look) -> Vec<Choice> {
    let (texts, now) = (look.texts, app.issue_list.wanted.part);
    let all = [
        (Part::Everyone, &icons::USERS, texts.issues_everyone),
        (Part::Assigned, &icons::USER_CHECK, texts.issues_assigned),
        (Part::Authored, &icons::PEN_LINE, texts.issues_authored),
        (Part::Mentioned, &icons::AT_SIGN, texts.issues_mentioned),
    ];
    all.map(|(it, glyph, name)| choice(glyph, name, now == it, move |page| page.part = it)).into()
}

fn state(app: &App, at: usize) -> &MenuState {
    &app.issue_list.menus[at]
}

pub fn sort(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let (texts, newest) = (look.texts, app.issue_list.wanted.newest);
    let choices = [
        choice(&icons::CLOCK, texts.sort_updated, !newest, |page| page.newest = false),
        choice(&icons::CALENDAR_ARROW_DOWN, texts.sort_newest, newest, |page| page.newest = true),
    ];
    let said = format!("{}: {}", texts.sort_issues, choices[usize::from(newest)].name);
    let face = Button::new(texts.sort_list).glyph(&icons::ARROW_DOWN_UP).kind(Kind::Outline).said(&said);
    let menu = Menu::new("issues-by-sort")
        .label(texts.sort_issues)
        .trigger(face.on(state(app, SORT).is_open()).face(look))
        .gutter(GAP)
        .open_state(state(app, SORT), |app: &mut App| &mut app.issue_list.menus[SORT]);
    choices.into_iter().map(|it| it.item(look, false)).fold(menu, Menu::item).build(&look.theme.kit, layer)
}

/// The hosts of the projects, with who is there.
fn hosts(app: &App) -> Vec<super::Keeper> {
    let all = app.state.projects.keys().filter_map(|it| app.keeper(*it));
    let by_host: BTreeMap<String, super::Keeper> = all.map(|it| (it.host.clone(), it)).collect();
    by_host.into_values().collect()
}

/// Which host is shown. Where a service keeps issues too, this is also where the user says whose they are.
pub fn host(app: &App, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    let (texts, chosen, all) = (look.texts, app.issue_list.wanted.host.clone(), hosts(app));
    let sources = sources(app, look);
    if all.is_empty() && chosen.is_none() && sources.is_empty() {
        return None;
    }
    let mut choices =
        vec![choice(&icons::PLUG_2, texts.filter_all, chosen.is_none(), |page| page.host = None)];
    // One that no project is on any more stays, so that the filter can be taken off.
    let gone = chosen.clone().filter(|it| all.iter().all(|other| other.host != *it));
    choices.extend(gone.map(|it| choice(&icons::PLUG_2, it, true, |_| {})));
    choices.extend(all.iter().map(|it| {
        let name = if it.name == it.host { it.host.clone() } else { format!("{} ({})", it.name, it.host) };
        let host = it.host.clone();
        choice(it.sign(), name, chosen.as_ref() == Some(&it.host), move |page| {
            page.host = Some(host.clone());
        })
    }));
    let now = choices.iter().find(|it| it.on).unwrap_or(&choices[0]);
    let said = format!("{}: {}", texts.filter_tracker, now.name);
    let face = Button::new(&now.name).glyph(now.glyph).sign_size(14.0).kind(Kind::Outline).said(&said);
    let menu = Menu::new("issues-by-host")
        .label(texts.filter_tracker)
        .trigger(face.on(state(app, HOST).is_open()).face(look).max_w(224.0))
        .gutter(GAP)
        .open_state(state(app, HOST), |app: &mut App| &mut app.issue_list.menus[HOST]);
    let menu = choices.into_iter().map(|it| it.item(look, false)).fold(menu, Menu::item);
    let menu = if sources.is_empty() { menu } else { menu.custom(rule(look)) };
    Some(sources.into_iter().fold(menu, Menu::item).build(&look.theme.kit, layer))
}

/// Lets the user choose for each project where its issues are, once there is a choice.
fn sources(app: &App, look: &Look) -> Vec<MenuItem> {
    let texts = look.texts;
    let of = |project: ProjectId, name: &str| {
        let own = app.issues_of(project).source;
        let places = app.places_for(project);
        if places.is_empty() && own.is_none() {
            return None;
        }
        let named = |it: &IssueSource, name: &str| {
            let accounts = app.services.signed(it.service);
            let several = accounts.clone().count() > 1;
            let account = accounts.into_iter().find(|account| several && account.id == it.account);
            let account = account.map(|it| format!(" · {}", it.name)).unwrap_or_default();
            format!("{}{account} · {name}", crate::services::name(it.service))
        };
        let mut all = vec![(None, texts.issue_source_own.to_owned())];
        all.extend(places.iter().map(|it| (Some(it.source.clone()), named(&it.source, &it.name))));
        // The service may not say so any more, or not yet.
        if let Some(own) = own.as_ref().filter(|own| places.iter().all(|it| it.source != **own)) {
            all.push((Some(own.clone()), named(own, &own.place)));
        }
        let now = all.iter().find(|it| it.0 == own).map(|it| it.1.clone()).unwrap_or_default();
        let lines = all.into_iter().enumerate().map(|(at, (from, name))| {
            let item = MenuItem::new(name).key(format!("source-{at}")).checked(from == own);
            MenuEntry::item(item.selected(from == own).on_select(move |app: &mut App| {
                app.run(Command::TakeIssues { project, from: from.clone() });
            }))
        });
        let key = format!("source-of-{project}");
        let item = MenuItem::new(name.to_owned()).key(key.clone()).shortcut(now);
        let item = item.a11y_description(texts.issue_source);
        Some(opens(app, item, key, lines.collect()))
    };
    overview::projects(app).into_iter().filter_map(|it| of(it.id, &it.name)).collect()
}

/// A line with more of them beside it.
fn opens(app: &App, item: MenuItem, name: String, lines: Vec<MenuEntry>) -> MenuItem {
    let open = app.issue_list.part.as_ref() == Some(&name);
    item.submenu(lines, open).on_submenu_tx(move |app: &mut App, open, tx: &mut Tx| {
        app.issue_list.open_part(&name, open, tx);
        if open {
            app.look_at_issue_options();
        }
    })
}

impl IssueList {
    fn open_part(&mut self, name: &str, open: bool, tx: &mut Tx) {
        if !open {
            self.part.take_if(|it| it == name);
        } else if self.part.as_deref() != Some(name) {
            self.part_search = TextEdit::new("");
            tx.focus_when_shown(SEARCH, false);
            self.part = Some(name.to_owned());
        }
    }
}

/// The menu with all filters, each with its values beside it.
pub fn menu(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let count = app.issue_list.wanted.filters();
    let pill = (count > 0).then(|| {
        let count = text(count.to_string()).font(font::SMALL).color(t.muted_foreground);
        row().key("count").px(6.0).radius(8.0).fill(t.muted).child(count)
    });
    let open = state(app, FILTERS).is_open();
    let face = Button::new(texts.filters).glyph(&icons::LIST_FILTER).kind(Kind::Outline).on(open).face(look);
    let simple = |name: &'static str, choices: Vec<Choice>| {
        let now = choices.iter().position(|it| it.on).unwrap_or(0);
        let (glyph, value) = (choices[now].glyph, choices[now].name.clone());
        let mut lines = vec![MenuEntry::Label(name.to_owned())];
        lines.extend(choices.into_iter().map(|it| MenuEntry::item(it.item(look, true))));
        part(app, name, sign(look, glyph), value, lines)
    };
    Menu::new("issues-by-filters")
        .label(texts.filters)
        .trigger(face.children(pill))
        .placement(Placement::BottomEnd)
        .gutter(GAP)
        .open_state(state(app, FILTERS), |app: &mut App| &mut app.issue_list.menus[FILTERS])
        .item(simple(texts.filter_by_state, state_choices(app, look)))
        .item(simple(texts.filter_by_part, part_choices(app, look)))
        .item(projects(app, look))
        .custom(rule(look))
        .item(labels(app, look))
        .item(assignees(app, look))
        .build(&look.theme.kit, layer)
}

fn part(app: &App, name: &'static str, sign: El, value: String, lines: Vec<MenuEntry>) -> MenuItem {
    let item = MenuItem::new(name).key(name).lead(lead(sign)).shortcut(value);
    opens(app, item, name.to_owned(), lines)
}

fn search(app: &App, name: &'static str, look: &Look) -> MenuEntry {
    let waits = app.issue_list.options.values().any(Option::is_none);
    search_line(&app.issue_list.part_search, SEARCH, name, waits, look, |app: &mut App| {
        &mut app.issue_list.part_search
    })
}

/// What stands before the name of a value that can be chosen beside others.
fn marked(look: &Look, on: bool, sign: El) -> El {
    let mark = look.theme.t.foreground.alpha(if on { 0.8 } else { 0.0 });
    let mark = icon(&icons::CHECK, size::ICON).color(mark);
    row().ml(-4.0).gap(8.0).center_y().child(mark).child(sign).a11y_hidden()
}

fn projects(app: &App, look: &Look) -> MenuItem {
    let (texts, hidden) = (look.texts, &app.issue_list.wanted.hidden);
    let all = overview::projects(app);
    let looks_for = app.issue_list.part_search.text.trim().to_lowercase();
    let everything: Vec<ProjectId> = all.iter().map(|it| it.id).collect();
    let shows_all = hidden.is_empty();
    let every = MenuItem::new(texts.show_all)
        .key("all")
        .lead(marked(look, shows_all, sign(look, &icons::LAYERS)))
        .close_on_select(false)
        .on_select(move |app: &mut App| {
            let hidden = if shows_all { everything.iter().copied().collect() } else { Default::default() };
            app.want_issues(|page| page.hidden = hidden);
        });
    let mut lines: Vec<MenuEntry> =
        (all.len() > MANY).then(|| search(app, texts.search_projects, look)).into_iter().collect();
    lines.push(MenuEntry::item(every));
    lines.push(MenuEntry::Custom(rule(look)));
    let fits: Vec<_> = all.iter().filter(|it| it.name.to_lowercase().contains(&looks_for)).collect();
    if fits.is_empty() {
        lines.push(nobody(texts.no_matching_projects));
    }
    lines.extend(fits.into_iter().map(|it| {
        let (id, on) = (it.id, !hidden.contains(&it.id));
        let item = MenuItem::new(it.name.clone()).key(it.id.to_string());
        let item = item.lead(marked(look, on, emblem(app, it, look, SIGN)));
        let item = if on { item.a11y_description(texts.marked) } else { item };
        MenuEntry::item(item.close_on_select(false).on_select(move |app: &mut App| {
            app.want_issues(|page| {
                if on {
                    page.hidden.insert(id);
                } else {
                    page.hidden.remove(&id);
                }
            });
        }))
    }));
    let value = if shows_all { texts.all_projects.to_owned() } else { (texts.hidden)(hidden.len()) };
    part(app, texts.filter_projects, sign(look, &icons::FOLDER_GIT_2), value, lines)
        .submenu_min_width(SEARCHED)
}

/// Those that are offered, and those that the list shows.
fn known_labels(app: &App) -> Vec<Label> {
    let offered = app.issue_list.options.values().flatten().flat_map(|it| &it.tags);
    let listed = app.issue_places().flat_map(|it| app.issue_list.known(it)).flat_map(|it| &it.tags);
    let chosen = app.issue_list.wanted.labels.iter();
    let chosen = chosen.map(|name| Label { name: name.clone(), ..Label::default() });
    let mut all: BTreeMap<String, Label> = BTreeMap::new();
    for label in offered.chain(listed).cloned().chain(chosen) {
        all.entry(label.name.to_lowercase()).or_insert(label);
    }
    all.into_values().collect()
}

fn labels(app: &App, look: &Look) -> MenuItem {
    let (texts, chosen) = (look.texts, &app.issue_list.wanted.labels);
    let looks_for = app.issue_list.part_search.text.trim().to_lowercase();
    let all: Vec<_> =
        known_labels(app).into_iter().filter(|it| it.name.to_lowercase().contains(&looks_for)).collect();
    let mut lines = vec![search(app, texts.search_labels, look)];
    if all.is_empty() && app.issue_list.options.values().all(Option::is_some) {
        lines.push(nobody(texts.no_labels));
    }
    lines.extend(all.into_iter().map(|label| {
        let on = chosen.iter().any(|it| it.eq_ignore_ascii_case(&label.name));
        let dot = el().size(10.0, 10.0).radius(5.0).fill(label_color(look, &label));
        let item = MenuItem::new(label.name.clone()).key(format!("label-{}", label.name));
        let item = item.lead(marked(look, on, dot));
        let item = if on { item.a11y_description(texts.marked) } else { item };
        MenuEntry::item(item.close_on_select(false).on_select(move |app: &mut App| {
            app.want_issues(|page| {
                if on {
                    page.labels.retain(|it| !it.eq_ignore_ascii_case(&label.name));
                } else if page.labels.len() < LABELS {
                    page.labels.push(label.name.clone());
                }
            });
        }))
    }));
    let value = match chosen.as_slice() {
        [] => texts.any_label.to_owned(),
        [one] => one.clone(),
        more => (texts.labels_count)(more.len()),
    };
    part(app, texts.filter_by_labels, sign(look, &icons::TAG), value, lines).submenu_min_width(SEARCHED)
}

fn assignees(app: &App, look: &Look) -> MenuItem {
    let (texts, chosen) = (look.texts, app.issue_list.wanted.assignee.as_ref());
    let looks_for = app.issue_list.part_search.text.trim().to_lowercase();
    let offered = app.issue_list.options.values().flatten().flat_map(|it| &it.people);
    let listed = app.issue_places().flat_map(|it| app.issue_list.known(it)).flat_map(|it| &it.assignees);
    let mut all: BTreeMap<String, String> = BTreeMap::new();
    for name in chosen.into_iter().chain(offered).chain(listed) {
        all.entry(name.to_lowercase()).or_insert_with(|| name.clone());
    }
    let choose =
        |name: Option<String>| move |app: &mut App| app.want_issues(|page| page.assignee.clone_from(&name));
    let anyone = MenuItem::new(texts.anyone).key("anyone").lead(lead(sign(look, &icons::LAYERS)));
    let mut lines = vec![
        search(app, texts.search_assignees, look),
        MenuEntry::item(anyone.selected(chosen.is_none()).on_select(choose(None))),
    ];
    let fits = all.into_values().filter(|it| it.to_lowercase().contains(&looks_for)).take(PEOPLE);
    lines.extend(fits.map(|name| {
        let item = MenuItem::new(name.clone()).key(format!("assignee-{name}"));
        let item = item.lead(lead(face(look, &name, 16.0))).selected(chosen == Some(&name));
        MenuEntry::item(item.on_select(choose(Some(name))))
    }));
    let value = chosen.cloned().unwrap_or_else(|| texts.anyone.to_owned());
    part(app, texts.filter_by_assignee, sign(look, &icons::USER), value, lines).submenu_min_width(SEARCHED)
}
