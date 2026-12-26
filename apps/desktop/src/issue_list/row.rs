//! An issue as one line of the list.

use crucible_kit::Look;
use crucible_proto::{Issue, Label, LinkKey};
use crucible_theme::{font, icons, size};
use rune::{Color, El, Icon, icon, row, text};

use super::Entry;
use super::keeper::{Keeper, place};
use crate::app::App;
use crate::others::Thing;
use crate::pull_list::filters::face;
use crate::pull_list::row::{
    FACES, NUMBER, PLACE, age, column, good, offered, repository, shell, titled, violet,
};

/// About how much a line needs beside its title and the place: its edges, the state, the faces, the comments and the
/// time, with the room between.
const ENDS: f32 = 220.0;

/// The state as a picture, in its colour and in words.
pub fn sign(issue: &Issue, look: &Look) -> (&'static Icon, Color, &'static str) {
    let texts = look.texts;
    let muted = look.theme.t.muted_foreground;
    let grey = muted.alpha(muted.a * 0.8);
    match issue {
        Issue { closed: false, .. } => (&icons::CIRCLE_DOT, good(look), texts.pulls_open),
        Issue { duplicate: true, .. } => (&icons::CIRCLE_SLASH, grey, texts.issue_duplicate),
        Issue { not_planned: true, .. } => (&icons::CIRCLE_SLASH, grey, texts.issue_not_planned),
        _ => (&icons::CIRCLE_CHECK, violet(look), texts.issue_done),
    }
}

/// Its labels, with their colours where those are known.
pub fn tags(issue: &Issue) -> Vec<Label> {
    let of = |name: &String| {
        let known = issue.tags.iter().find(|it| it.name == *name).cloned();
        known.unwrap_or_else(|| Label { name: name.clone(), ..Label::default() })
    };
    issue.labels.iter().map(of).collect()
}

/// What the list has more than one of, and so says of each, and how wide the line is.
#[derive(Clone, Copy)]
pub struct Shows<'a> {
    pub scope: bool,
    pub keeper: Option<&'a Keeper>,
    pub room: f32,
    /// The user is to do it.
    pub assigned: bool,
}

/// Where it is, such as `owner/name`.
pub fn scope(entry: &Entry) -> String {
    place(&entry.issue.url).1.to_owned()
}

/// The faces of those who are to do it, one partly over the other.
fn assignees(issue: &Issue, look: &Look) -> Option<El> {
    let last = issue.assignees.len().min(3) - usize::from(!issue.assignees.is_empty());
    let ring = |(at, login): (usize, &String)| {
        let face = face(look, login, 16.0);
        let face = row().size(18.0, 18.0).center().child(face);
        // The next one lies over it, with some room around.
        let face = if at < last { face.cutout_circle([21.0, 9.0], 8.5, 9.5) } else { face };
        face.key(format!("assignee-{login}")).ml(if at == 0 { 0.0 } else { -6.0 }).help(login.clone())
    };
    let faces = issue.assignees.iter().take(3).enumerate().map(ring);
    let said = format!("{}: {}", look.texts.facet_assignees, issue.assignees.join(", "));
    (!issue.assignees.is_empty())
        .then(|| row().key("assignees").mx(-1.0).center_y().label(said).children(faces))
}

pub fn line(app: &App, entry: &Entry, shows: Shows, look: &Look) -> El {
    let (t, texts, issue) = (&look.theme.t, look.texts, entry.issue);
    let (project, number, room) = (entry.project, issue.number, shows.room);
    let (glyph, color, said) = sign(issue, look);
    let state = icon(glyph, size::ICON).key("state").color(color).label(said.to_owned()).help(said);
    let pin = issue.pinned.then(|| {
        let pin = icon(&icons::PIN, 12.0).key("pinned").color(t.muted_foreground);
        pin.label(texts.pinned.to_owned()).help(texts.pinned)
    });
    let title = row()
        .key("first")
        .w(0.0)
        .grow(1.0)
        .gap(8.0)
        .center_y()
        .children(titled(&issue.title, issue.called(), room, look))
        .children(pin);
    let scope = (shows.scope && room >= NUMBER).then(|| {
        let machine =
            (!app.others.all.is_empty()).then(|| app.name_of(&app.home_of(Thing::Project(project))));
        repository(place(&issue.url).1, machine, look)
    });
    let keeper = shows.keeper.map(|it| {
        let sign = icon(it.sign(), 14.0).key("keeper").color(t.muted_foreground);
        sign.label(it.name.clone()).help(it.name.clone())
    });
    let comments = (issue.comments > 0).then(|| {
        let count = text(issue.comments.to_string()).font(font::even(font::SMALL)).color(t.muted_foreground);
        let sign = icon(&icons::MESSAGE_SQUARE, 14.0).color(t.muted_foreground).a11y_hidden();
        row().gap(4.0).center_y().child(sign).child(count)
    });
    // Those of all lines begin at the same place, where there is room for that.
    let comments = match comments {
        Some(it) if room < NUMBER => Some(it.key("comments")),
        None if room < NUMBER => None,
        it => Some(column("comments", 28.0, it)),
    };
    // In words as long as the title is whole beside them.
    let yours = shows.assigned.then_some(texts.assigned_to_you).filter(|it| {
        let wide = |it: &str, font| rune::text::measure(it, &[], font, None).0.ceil();
        let small = |it: &str| wide(it, font::SMALL);
        let number = if room >= NUMBER { 8.0 + small(&issue.called()) } else { 0.0 };
        let pinned = if issue.pinned { 8.0 + 12.0 } else { 0.0 };
        let place = if shows.scope && room >= NUMBER { small(place(&issue.url).1).min(PLACE) } else { 0.0 };
        wide(&issue.title, font::UI) + number + pinned + place + small(it) + ENDS <= room
    });
    let yours = yours.map(|it| text(it).key("yours").font(font::SMALL).color(t.foreground).a11y_hidden());
    let assigned = assignees(issue, look).filter(|_| room >= FACES);
    let assigned = if room < NUMBER { assigned } else { Some(column("assigned", 16.0, assigned)) };
    let author = if issue.author.is_empty() { "ghost" } else { &issue.author };
    let author = (room >= FACES).then(|| {
        let face = face(look, author, 16.0).key("author");
        row().label(author.to_owned()).help(author.to_owned()).child(face)
    });
    let about = row()
        .key("about")
        .gap(12.0)
        .center_y()
        .children(yours)
        .children(scope)
        .children(keeper)
        .children(assigned)
        .children(comments)
        .children(author)
        .children(issue.updated.map(|it| age(it, app, look)));

    let of = LinkKey { project, issue: true, number };
    let shown = app.board.is_some() && app.issues.viewing == Some((project, number));
    let said = format!("{} {}: {}", texts.issue, issue.called(), issue.title);
    let said = if shows.assigned { format!("{said}, {}", texts.assigned_to_you) } else { said };
    let line = shell(of, said, shown, look)
        .child(state)
        .child(title)
        .child(about)
        .on_press(move |app: &mut App| app.visit_issue(project, number));
    offered(line, app, &issue.url, look)
}

/// The lines of these issues, of which only those in sight are drawn.
pub fn lines(
    app: &App,
    entries: &[Entry],
    (scope, keeper): (bool, Option<&Keeper>),
    room: f32,
    look: &Look,
) -> El {
    let own = app.own_names();
    let key = |it: &Entry| LinkKey { project: it.project, issue: true, number: it.issue.number };
    let keeper = keeper.cloned();
    crate::pull_list::row::lines(entries.iter().map(key).collect(), look, move |app, key, look| {
        let issue = app.issue_list.issue(key.project, key.number)?;
        let shows = Shows { scope, keeper: keeper.as_ref(), room, assigned: own.is_assigned(issue) };
        Some(line(app, &Entry { project: key.project, issue }, shows, look))
    })
}
