//! An issue as two lines of the list.

use crucible_kit::Look;
use crucible_proto::{Issue, Label, LinkKey};
use crucible_theme::{font, icons, size};
use rune::{Color, Cursor, El, Icon, Tx, col, icon, row, spacer, text};

use super::Entry;
use super::keeper::{Keeper, place};
use crate::app::App;
use crate::others::Thing;
use crate::overview;
use crate::pull_list::filters::face;
use crate::pull_list::row::{chip, good, titled, violet};

/// From how wide a line on there is room for its labels.
const LABELS: f32 = 576.0;
const MOST: usize = 3;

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

/// What the list has more than one of, and so says of each.
#[derive(Clone, Copy)]
pub struct Shows<'a> {
    pub scope: bool,
    pub keeper: Option<&'a Keeper>,
}

/// Where it is, such as `owner/name` or the key of a team.
pub fn scope(app: &App, entry: &Entry) -> String {
    let source = app.issues_of(entry.project).source;
    source.map_or_else(|| place(&entry.issue.url).1.to_owned(), |it| it.place)
}

/// `room` is how wide the line is.
pub fn line(app: &App, entry: &Entry, shows: Shows, (room, narrow): (f32, bool), look: &Look) -> El {
    let (t, texts, issue) = (&look.theme.t, look.texts, entry.issue);
    let (project, number) = (entry.project, issue.number);
    let small = |said: String| text(said).font(font::TINY).color(t.muted_foreground);
    let (glyph, color, said) = sign(issue, look);
    let state = icon(glyph, size::ICON).key("state").color(color).label(said.to_owned()).help(said);

    let ring = |at: usize, login: &String| {
        let face = face(look, login, 14.0);
        let face = row().size(16.0, 16.0).center().radius(8.0).fill(t.background).child(face);
        face.key(format!("assignee-{login}")).ml(if at == 0 { 0.0 } else { -6.0 }).help(login.clone())
    };
    let faces = issue.assignees.iter().take(3).enumerate().map(|(at, it)| ring(at, it));
    let faces = (!issue.assignees.is_empty())
        .then(|| row().key("assignees").center_y().label(issue.assignees.join(", ")).children(faces));
    let comments = (issue.comments > 0).then(|| {
        let count = text(issue.comments.to_string()).font(font::even(font::TINY)).color(t.foreground);
        row()
            .key("comments")
            .gap(2.0)
            .center_y()
            .child(icon(&icons::MESSAGE_SQUARE, 12.0).color(t.foreground).a11y_hidden())
            .child(count)
    });
    let pin = issue.pinned.then(|| {
        let pin = icon(&icons::PIN, 12.0).key("pinned").color(t.muted_foreground);
        pin.label(texts.pinned.to_owned()).help(texts.pinned)
    });
    let title = row()
        .key("first")
        .min_w(0.0)
        .gap(6.0)
        .center_y()
        .children(titled(&issue.title, issue.called(), narrow, look))
        .children(pin);
    let end = row().key("end").gap(6.0).center_y().children(faces).children(comments);
    // A narrow line has them below the title, whose words then have all the room.
    let title = if narrow {
        title.w_full().flex_wrap().child(end.grow(1.0).justify_end())
    } else {
        row().key("above").w_full().gap(6.0).center_y().child(title.grow(1.0)).child(end)
    };

    let author = if issue.author.is_empty() { "ghost" } else { &issue.author };
    let author = row()
        .key("author")
        .max_w(160.0)
        .gap(4.0)
        .center_y()
        .child(face(look, author, 14.0))
        .child(small(author.to_owned()).key("name").truncate().shrink());
    let keeper = shows
        .keeper
        .map(|it| icon(it.sign(), 12.0).key("keeper").color(t.muted_foreground).label(it.name.clone()));
    let scope = shows.scope.then(|| small(scope(app, entry)).key("scope").truncate().shrink());
    let machine = (!app.others.all.is_empty()).then(|| {
        small(app.name_of(&app.home_of(Thing::Project(project)))).key("machine").truncate().shrink()
    });
    let labels = tags(issue);
    let more = labels.len().saturating_sub(MOST);
    let labels = labels
        .iter()
        .take(MOST)
        .enumerate()
        .map(|(at, it)| chip(it, look, (more > 0 && at + 1 == MOST).then(|| format!("+{more}"))));
    let labels = (room >= LABELS && !issue.labels.is_empty())
        .then(|| row().key("labels").min_w(0.0).gap(4.0).center_y().children(labels));
    let when = issue.updated.map(|at| {
        let when = overview::ago(at, app.now, texts);
        text(when).key("updated").font(font::even(font::TINY)).color(t.muted_foreground)
    });
    let about = row()
        .key("second")
        .w_full()
        .gap(6.0)
        .center_y()
        .child(author)
        .children(keeper)
        .children(scope)
        .children(machine)
        .children(labels)
        .child(spacer())
        .children(when);

    let of = LinkKey { project, issue: true, number };
    let shown = app.board.is_some() && app.issues.viewing == Some((project, number));
    let face = row()
        .key(crate::ahead::line(of))
        .on_hover_change(move |app: &mut App, inside, _: &mut Tx| app.point_ahead(of, inside))
        .w_full()
        .px(12.0)
        .py(10.0)
        .gap(8.0)
        .center_y()
        .radius(6.0)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{} {}: {}", texts.issue, issue.called(), issue.title))
        .a11y_selected(shown)
        .focusable(true)
        .focus_ring(1.0, -1.0, look.focus);
    let face = if shown { face.fill(t.foreground.alpha(0.10)) } else { face.hover(t.foreground.alpha(0.06)) };
    face.child(row().key("glyph").child(state))
        .child(col().key("lines").grow(1.0).min_w(0.0).child(title).child(about))
        .on_press(move |app: &mut App| app.visit_issue(project, number))
}
