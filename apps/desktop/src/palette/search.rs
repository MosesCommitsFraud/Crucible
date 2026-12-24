//! What the palette lists for the words that were typed, the best of each kind.

use std::borrow::Cow;

use crucible_kit::Texts;
use crucible_proto::{Thread, ThreadState, Time};

use super::items::{Does, Group, Item, Why};
use super::rank::{Class, Field, Fit, Query};
use super::{Palette, View, actions, hosting, places, ports};
use crate::app::App;
use crate::overview;

const THREADS: usize = 20;
/// Of anything else, beside threads.
const BESIDE: usize = 3;
const SAID: usize = 10;
/// Until a thread is only half as fresh.
const HALF: f32 = 7.0 * 86_400_000.0;

/// Everything that fits. With `>` before the words these are only the actions.
pub fn groups(app: &App, palette: &Palette, texts: &'static Texts) -> Vec<Group> {
    if palette.writes() || matches!(palette.view(), Some(View::Files | View::Pictures(_))) {
        let list = super::list(app, palette.view().unwrap_or(View::Folder), texts);
        let mut groups = vec![list];
        if palette.view() == Some(View::Name) {
            groups.insert(0, Group { name: texts.options.into(), items: hosting::servers(app, texts) });
        }
        groups.retain(|it| !it.items.is_empty());
        return groups;
    }
    // A number is not only looked for among them, but may be one more.
    if palette.view() == Some(View::Ports) && !palette.search.text.trim_start().starts_with('>') {
        let mut groups = ports::groups(app, texts);
        groups.retain(|it| !it.items.is_empty());
        return groups;
    }
    let typed = palette.search.text.trim_start();
    let (only_actions, words) = typed.strip_prefix('>').map_or((false, typed), |it| (true, it));
    let query = Query::new(words);
    let view = palette.view().filter(|_| !only_actions);
    if query.is_empty() {
        let mut groups =
            view.map_or_else(|| super::first(app, texts), |it| vec![super::list(app, it, texts)]);
        groups.retain(|it| !only_actions || it.name == texts.actions);
        return groups;
    }
    if let Some(view) = view {
        let kind = Kind::new(texts.actions, both(texts, |it| super::list(app, view, it).items), &query);
        let name = super::list(app, view, texts).name;
        let found = best(vec![Kind { name, ..kind }]);
        // What this list does not have may be on the first one.
        if !found.is_empty() || view.stands_alone() {
            return found;
        }
    }
    let mut groups = everywhere(app, words, only_actions, &query, texts);
    if groups.is_empty() {
        groups = everywhere(app, words, only_actions, &query.overlooking_typos(), texts);
    }
    if !only_actions {
        groups.extend(said(app, palette, words, &groups, texts));
    }
    groups
}

fn everywhere(
    app: &App,
    words: &str,
    only_actions: bool,
    query: &Query,
    texts: &'static Texts,
) -> Vec<Group> {
    let commands = both(texts, |it| actions::actions(app, it));
    if only_actions {
        return best(vec![Kind::new(texts.actions, commands, query)]);
    }
    let lifted = lifted(app, &commands, words, texts);
    let settings = both(texts, |it| places::settings(app, it));
    let mut groups = best(vec![
        Kind::new(texts.actions, commands, query),
        Kind { most: BESIDE, ..Kind::new(texts.suggestions, lifted, query) },
        threads(app, query, texts),
        projects(app, query, texts),
        Kind::new(texts.pull_requests, places::waiting(app), query),
        Kind::new(texts.settings, settings, query),
    ]);
    if groups.iter().any(|it| it.name == texts.threads) {
        let others = groups.iter_mut().filter(|it| it.name != texts.threads);
        others.for_each(|it| it.items.truncate(BESIDE));
    }
    groups
}

/// Commands are found by their name in either language, whichever one the window speaks.
fn both(texts: &'static Texts, items: impl Fn(&'static Texts) -> Vec<Item>) -> Vec<Item> {
    let mut all = items(texts);
    let german = Texts::of(Some("de"));
    let other = if std::ptr::eq(german, texts) { Texts::of(None) } else { german };
    for (item, other) in all.iter_mut().zip(items(other)) {
        debug_assert_eq!(item.key, other.key);
        item.terms.push(other.title);
        item.terms.extend(other.terms);
    }
    all
}

/// What fits of one kind, and how many of it are shown.
struct Kind {
    name: Cow<'static, str>,
    items: Vec<(Fit, Item)>,
    most: usize,
}

impl Kind {
    fn new(name: impl Into<Cow<'static, str>>, items: Vec<Item>, query: &Query) -> Self {
        let fit = |item: Item| {
            let terms = item.terms.iter().map(|it| Field::new(it, 0.6));
            let fields: Vec<_> = [Field::new(&item.title, 1.0)].into_iter().chain(terms).collect();
            Some((query.fit(&fields)?, item))
        };
        Self { name: name.into(), items: items.into_iter().filter_map(fit).collect(), most: usize::MAX }
    }
}

/// The kinds that have anything, the one with the best hit first.
fn best(kinds: Vec<Kind>) -> Vec<Group> {
    let sorted = kinds.into_iter().filter_map(|Kind { name, mut items, most }| {
        items.sort_by(|(a, _), (b, _)| b.class.cmp(&a.class).then(b.score.total_cmp(&a.score)));
        let class = items.first()?.0.class;
        Some((class, Group { name, items: items.into_iter().take(most).map(|it| it.1).collect() }))
    });
    let mut groups: Vec<(Class, Group)> = sorted.collect();
    groups.sort_by_key(|it| std::cmp::Reverse(it.0));
    groups.into_iter().map(|it| it.1).collect()
}

/// What the lists behind the commands hold, each with the name of its command before its own.
fn lifted(app: &App, commands: &[Item], words: &str, texts: &'static Texts) -> Vec<Item> {
    let words = words.trim().to_lowercase();
    let behind = |item: &Item| {
        let Does::Open(view) = item.does else { return Vec::new() };
        // Whoever only writes the name of the command wants the command.
        if item.title.to_lowercase().starts_with(&words) {
            return Vec::new();
        }
        let items = super::list(app, view, texts).items.into_iter();
        items.filter_map(|it| places::lifted(&item.title, it)).collect()
    };
    let names: Vec<_> = commands.iter().map(|it| it.title.as_str()).collect();
    commands.iter().flat_map(behind).filter(|it| !names.contains(&it.title.as_str())).collect()
}

fn threads(app: &App, query: &Query, texts: &Texts) -> Kind {
    let items = app.state.threads.values().filter_map(|it| {
        let (fit, why) = thread(app, it, query, texts)?;
        Some((fit, places::thread(app, it, why, texts)))
    });
    Kind { name: texts.threads.into(), items: items.collect(), most: THREADS }
}

/// How well it fits, and why if its title does not say so.
fn thread(app: &App, thread: &Thread, query: &Query, texts: &Texts) -> Option<(Fit, Option<Why>)> {
    let project = overview::project(app, thread).map_or("", |it| it.name.as_str());
    let pull = app.pull_of(thread);
    let pull = pull.as_ref();
    let number = pull.map(|it| it.number.to_string()).unwrap_or_default();
    let fields = [
        Field { inside: true, ..Field::new(&thread.title, 1.0) },
        Field::new(&number, 1.0),
        Field::new(pull.map_or("", |it| it.title.as_str()), 0.5),
        Field::new(thread.branch.as_deref().unwrap_or_default(), 0.6),
        Field::new(project, 0.25),
    ];
    let fit = query.fit(&fields)?;
    let why = pull.filter(|_| [1, 2].contains(&fit.field));
    let why = why.map(|it| Why { of: texts.pull_short, text: format!("#{} {}", it.number, it.title) });
    // Whoever looks for a thread wants another than the one they are in.
    let fit = if app.open == Some(thread.id) {
        Fit { class: Class::Typo, score: 0.0, ..fit }
    } else {
        Fit { score: fit.score + weight(thread, app.now), ..fit }
    };
    Some((fit, why))
}

/// What the user works in comes before what they put away.
fn weight(thread: &Thread, now: Time) -> f32 {
    let age = now.saturating_sub(thread.updated) as f32;
    let fresh = 0.2 * 0.5_f32.powf(age / HALF);
    let pinned = if thread.pinned { 0.15 } else { 0.0 };
    let away = match thread.state {
        ThreadState::Active => 0.0,
        ThreadState::Settled => 0.15,
        ThreadState::Archived => 0.3,
    };
    fresh + pinned - away
}

fn projects(app: &App, query: &Query, texts: &Texts) -> Kind {
    let items = overview::offered(app).into_iter().map(|it| {
        let folder = it.root.rsplit(['/', '\\']).next().unwrap_or_default();
        places::project(app, it).also(&[folder])
    });
    Kind::new(texts.projects, items.collect(), query)
}

/// Threads that are not listed yet and in which the words were said.
fn said(app: &App, palette: &Palette, words: &str, listed: &[Group], texts: &Texts) -> Option<Group> {
    let (_, said) = palette.said.as_ref().filter(|it| it.0 == words.trim())?;
    let mut known: Vec<String> = listed.iter().flat_map(|it| &it.items).map(|it| it.key.clone()).collect();
    let mut items = Vec::new();
    for line in &said.lines {
        let Some(item) = places::said(app, line, words, texts).filter(|it| !known.contains(&it.key)) else {
            continue;
        };
        known.push(item.key.clone());
        items.push(item);
        if items.len() == SAID {
            break;
        }
    }
    (!items.is_empty()).then_some(Group { name: texts.in_messages.into(), items })
}
