//! The lines of a thread's row, with the parts on them where the user put them.

use crucible_kit::Look;
use crucible_theme::{font, icons, size};
use rune::{Color, Cursor, El, Icon, Tx, col, icon, row, spacer, text};

use super::facts::{Facts, Tied};
use super::layout::{Layout, Line, Part, Piece};
use super::state::{self, Room, Slot};
use crate::app::App;
use crate::emblem::{self, emblem};
use crate::overview::Status;
use crate::tabs::Tab;
use crate::{issue_list, pull};

/// How high a line is.
const LINE: f32 = 20.0;
/// The least that a crowded line leaves of a title.
const TITLE: f32 = 48.0;
/// Beside the lines, and between two parts of one.
const ASIDE: f32 = 10.0;
const GAP: f32 = 6.0;
/// The same in a row below its project.
pub const APART: f32 = 10.0;
/// The least of a name that is not the title.
const SHORT: f32 = 24.0;
/// How wide the signs are that a thread is pinned or has something unsent.
pub const MARK: f32 = 14.0;
/// How many issues are named under the pointer.
const NAMED: usize = 8;

/// How high the row of a thread is that says itself which project it belongs to, if it has something on all lines.
pub fn high(layout: &Layout) -> f32 {
    let more = layout.wraps() && (layout.level || layout.titled() == Line::Top);
    size::THREAD_CARD + if more { 20.0 } else { 0.0 }
}

/// The face of a row with its project. `end` draws the end of its first line around what is shown there, and
/// `renamed` is the field that stands in for the title. The row is as wide as `wide`.
pub fn card(
    app: &App,
    facts: &Facts,
    wide: f32,
    renamed: Option<El>,
    end: impl FnOnce(Option<Slot>) -> El,
    look: &Look,
) -> El {
    let layout = &app.list.layout;
    let [top, middle, bottom] = layout.folded(|it| facts.has(it));
    let (titled, wraps) = (layout.titled(), layout.wraps());
    // The first line gets narrower under the pointer, where a title must not break anew.
    let grows = wraps && titled != Line::Top && !layout.level;
    let mut line = Row { app, facts, look, wraps, renamed, wide: wide - 2.0 * ASIDE };
    let mut top = top.unwrap_or_default();
    // At the end of the first line the time makes room for what can be done with the thread.
    let time = layout.on(Line::Top).last().filter(|it| it.part == Part::Time);
    let shown = if let Some(time) = time {
        top.retain(|it| it.key() != time.key());
        Some(state::slot(facts, 14.0, true, line.room(&top), look))
    } else {
        (!layout.has(Part::Time)).then(|| state::only(facts, 14.0, line.room(&top), look))
    };
    let rest = top.split_off(usize::from(top.first().is_some_and(|it| it.part == Part::ProjectIcon)));
    let pinned = facts.pinned.then(|| pin(look));
    let parts = unsent(facts, look)
        .into_iter()
        .chain(line.parts(&top))
        .chain(pinned)
        .chain(line.parts(&rest))
        .collect::<Vec<_>>();
    let parts = row().key("parts").grow(1.0).shrink().min_w(0.0).gap(GAP).center_y().children(parts);
    let two = |it: El, on: Line, one: f32| match (wraps && titled == on, grows) {
        (false, _) => it.h(one).center_y(),
        (true, true) => it.min_h(LINE).items_start(),
        (true, false) => it.h(2.0 * LINE).items_start(),
    };
    let first = two(row().key("top").w_full().gap(6.0), Line::Top, LINE);
    let first = first.child(parts).child(end(shown));
    let second = middle.map(|it| {
        let place = row().key("second").w_full().mt(4.0).gap(6.0);
        two(place, Line::Middle, LINE).children(line.parts(&it))
    });
    let last = bottom.map(|it| {
        let place = row().key("about").w_full().mt(2.0).gap(6.0);
        let high = if titled == Line::Bottom { LINE } else { 16.0 };
        two(place, Line::Bottom, high).children(line.parts(&it))
    });
    col().px(ASIDE).py(8.0).child(first).children(second).children(last)
}

/// The same for a row below its project: what stands beside the title and how much room that takes, and the line below
/// it. The row has `wide` for them.
pub fn nested(app: &App, facts: &Facts, wide: f32, look: &Look) -> (Vec<El>, f32, Option<El>) {
    let [beside, below] = app.list.layout.nested(|it| facts.has(it));
    let mut line = Row { app, facts, look, wraps: false, renamed: None, wide };
    let taken = beside.iter().flatten().map(|it| APART + line.least(*it)).sum();
    let beside = beside.map(|it| line.parts(&it)).unwrap_or_default();
    let place = || row().key("about").w_full().h(16.0).gap(6.0).center_y();
    (beside, taken, below.map(|it| place().children(line.parts(&it))))
}

struct Row<'a> {
    app: &'a App,
    facts: &'a Facts<'a>,
    look: &'a Look,
    wraps: bool,
    renamed: Option<El>,
    /// How much there is for a line.
    wide: f32,
}

impl Row<'_> {
    /// How much of a line a part takes at least.
    fn least(&self, piece: Piece) -> f32 {
        let words = |it: &str| state::wide(it, font::SMALL);
        match piece.part {
            Part::Title | Part::Time | Part::Spacer => 0.0,
            Part::ProjectIcon => 16.0,
            Part::ProjectName => SHORT,
            Part::Environment | Part::Branch | Part::Step if !piece.other => 20.0 + SHORT,
            Part::Environment | Part::Branch | Part::Step | Part::Terminals | Part::Agent => 14.0,
            Part::PullRequest => {
                let (named, more) = named(self.facts, AT_MOST);
                let numbers = named.iter().map(|it| 14.0 + words(&it.number.to_string()) + GAP);
                numbers.sum::<f32>() - GAP + if more > 0 { GAP + words(&format!("+{more}")) } else { 0.0 }
            }
            Part::Issues => 14.0 + words(&issues_said(self.facts)),
            Part::Subagents => 18.0 + words(&self.facts.helpers.to_string()),
        }
    }

    /// What the first line leaves for its state, and what of that belongs to the name on it.
    fn room(&self, pieces: &[Piece]) -> Room {
        let marks = usize::from(self.facts.pinned) + usize::from(self.facts.unsent);
        let taken: f32 = pieces.iter().map(|it| self.least(*it) + GAP).sum();
        let left = self.wide - taken - marks as f32 * (MARK + GAP);
        let has = |part| pieces.iter().any(|it| it.part == part);
        if has(Part::Title) {
            return Room::beside(titled(self.facts, self.look), font::UI_MEDIUM, left);
        }
        let project = self.facts.project.filter(|_| has(Part::ProjectName));
        let project = project.map(|it| self.app.title_of(it)).unwrap_or_default();
        // That it takes a little was counted above.
        Room::beside(&project, font::SMALL, left + if project.is_empty() { 0.0 } else { SHORT })
    }

    fn parts(&mut self, pieces: &[Piece]) -> Vec<El> {
        // A spacer takes the room that is left, else the title does.
        let stretches = !pieces.iter().any(|it| it.part == Part::Spacer);
        pieces.iter().filter_map(|it| self.part(*it, stretches, pieces)).collect()
    }

    fn part(&mut self, piece: Piece, stretches: bool, line: &[Piece]) -> Option<El> {
        let (facts, look) = (self.facts, self.look);
        let place = |key, sign, said: &str| Some(place(key, sign, said, piece.other, look));
        match piece.part {
            Part::Title => {
                let title = || {
                    let title = title(facts, self.wraps, look);
                    if stretches { title } else { title.grow(0.0) }
                };
                Some(self.renamed.take().unwrap_or_else(title))
            }
            Part::ProjectIcon => Some(sign(self.app, facts, 16.0, look)),
            Part::ProjectName => {
                let name = self.app.title_of(facts.project?);
                Some(small(&name, look).key("project").truncate().shrink())
            }
            Part::Environment => {
                // This computer is known, so its name makes room for that of the branch.
                let branch = facts.branch.is_some() && !facts.far;
                let bare = branch && line.iter().any(|it| it.part == Part::Branch && !it.other);
                Some(self::place("machine", facts.machine.0, &facts.machine.1, piece.other || bare, look))
            }
            Part::Branch => place("branch", &icons::GIT_BRANCH, facts.branch?),
            Part::Step => place("step", &icons::LIST_DETAILS, facts.step?),
            Part::Terminals => facts.terminals.then(|| terminals(look)),
            // Beside an issue there is no room for two, or the branch loses its name.
            Part::PullRequest => pulls(facts, if facts.issues.is_empty() { AT_MOST } else { 1 }, look),
            Part::Issues => issues(facts, look),
            Part::Agent => {
                let ink = look.theme.t.secondary_label;
                facts.account.map(|it| emblem::thread_sign(self.app, it, ink, look, 14.0))
            }
            Part::Subagents => helpers(facts, look),
            Part::Time => Some(state::slot(facts, 14.0, true, self.room(line), look).shown.shrink()),
            Part::Spacer => Some(spacer()),
        }
    }
}

fn small(said: &str, look: &Look) -> El {
    text(said.to_owned()).font(font::SMALL).color(look.theme.t.secondary_label)
}

/// Where it works, with its name unless that is `bare`.
fn place(key: &'static str, sign: &'static Icon, said: &str, bare: bool, look: &Look) -> El {
    let sign = icon(sign, 14.0).key("sign").color(look.theme.t.muted_foreground).a11y_hidden();
    let place = row().key(key).center_y();
    if bare {
        return place.label(said.to_owned()).help(said.to_owned()).child(sign);
    }
    let said = small(said, look).key("name").truncate().shrink();
    place.gap(6.0).min_w(0.0).shrink().child(sign).child(said)
}

pub fn titled<'a>(facts: &'a Facts, look: &Look) -> &'a str {
    if facts.title.is_empty() { look.texts.new_thread } else { facts.title }
}

pub fn title(facts: &Facts, wraps: bool, look: &Look) -> El {
    let ink = look.theme.t.sidebar_foreground;
    let title = text(titled(facts, look).to_owned()).key("title").min_w(TITLE).grow(1.0).shrink();
    let title = if wraps { title.wrap().max_lines(2) } else { title.truncate() };
    if facts.recedes() {
        title.font(font::UI).color(ink.alpha(0.75)).group_color(ink)
    } else {
        title.font(font::UI_MEDIUM).color(ink)
    }
}

pub fn pin(look: &Look) -> El {
    let color = look.theme.t.sidebar_muted.alpha(0.65);
    icon(&icons::PIN, 12.0).key("pinned").color(color).label(look.texts.pin)
}

/// Says that something was written in it and not sent.
pub fn unsent(facts: &Facts, look: &Look) -> Option<El> {
    let said = look.texts.unsent_draft;
    facts.unsent.then(|| super::unsent::pen(look).label(said).help(said))
}

/// What the project of a thread is recognised by.
pub fn sign(app: &App, facts: &Facts, side: f32, look: &Look) -> El {
    match facts.project {
        Some(project) => emblem(app, project, look, side),
        None => icon(&icons::FOLDER, side).color(super::quiet(look)).a11y_hidden(),
    }
}

pub fn terminals(look: &Look) -> El {
    let sign = icon(&icons::SQUARE_TERMINAL, 14.0).color(look.theme.t.success_foreground);
    row().key("terminals").center_y().label(look.texts.terminal).child(sign)
}

fn helpers(facts: &Facts, look: &Look) -> Option<El> {
    let sign = icon(&icons::AGENT, 14.0).color(look.theme.t.muted_foreground).a11y_hidden();
    let helpers = row().key("helpers").gap(4.0).center_y().child(sign);
    (facts.helpers > 0).then(|| helpers.child(small(&facts.helpers.to_string(), look)))
}

/// How many pull requests a row names. The others are counted.
const AT_MOST: usize = 2;

/// Those that are named, and how many there are besides.
fn named<'a>(facts: &'a Facts, most: usize) -> (&'a [Tied], usize) {
    let named = &facts.pulls[..facts.pulls.len().min(most)];
    (named, facts.pulls.len() - named.len() + facts.ended)
}

/// The numbers of those it works on, each of which leads to it, and how many it is linked to besides.
pub fn pulls(facts: &Facts, most: usize, look: &Look) -> Option<El> {
    let (named, more) = named(facts, most);
    let ink = look.theme.t.secondary_label;
    let badges = named.iter().map(|it| {
        let (glyph, color, _, label) = pull::signs_of(it.number, it.state, it.checks, look);
        let help = if it.title.is_empty() { label.clone() } else { format!("{}\n{label}", it.title) };
        let key = format!("pull-{}", it.number);
        let badge = badge(&key, glyph, color, &it.number.to_string()).label(label).help(help);
        // An example in the settings leads nowhere.
        let Some(thread) = facts.thread else { return badge };
        let badge = badge.cursor(Cursor::Pointer).role("button");
        match it.linked {
            None => badge.on_press(move |app: &mut App, tx: &mut Tx| app.open_pull_of(thread, tx)),
            Some(key) => badge.on_press(move |app: &mut App| {
                app.open(thread);
                app.show_beside(Tab::Pull(key.project, key.number));
            }),
        }
    });
    let more = (more > 0).then(|| {
        let says = format!("{}: {}", look.texts.linked_pulls, named.len() + more);
        let said = text(format!("+{more}")).font(font::SMALL).color(ink).a11y_hidden();
        let said = row().key("more").h(24.0).my(-4.0).min_w(24.0).mr(-4.0).center_y().child(said);
        let said = said.label(says.clone()).help(says);
        match facts.thread {
            Some(thread) => said.cursor(Cursor::Pointer).role("button").on_press(move |app: &mut App| {
                app.open(thread);
                app.show_beside(Tab::Links);
            }),
            None => said,
        }
    });
    (!named.is_empty()).then(|| row().key("pulls").gap(GAP).center_y().children(badges).children(more))
}

fn issues_said(facts: &Facts) -> String {
    match facts.issues.as_slice() {
        [] => String::new(),
        [one] => one.called().trim_start_matches('#').to_owned(),
        all => format!("+{}", all.len()),
    }
}

/// The one it is linked to, or how many there are. As long as one is open, they look like it.
pub fn issues(facts: &Facts, look: &Look) -> Option<El> {
    let (first, texts) = (facts.issues.first()?, look.texts);
    let open = facts.issues.iter().find(|it| !it.closed);
    let dropped = || facts.issues.iter().find(|it| it.not_planned || it.duplicate);
    let (glyph, color, state) = issue_list::row::sign(open.or_else(dropped).unwrap_or(first), look);
    let count = facts.issues.len();
    let (said, label) = if count == 1 {
        let called = first.called();
        let label = format!("{} {called}: {}, {state}", texts.issue, first.title);
        (issues_said(facts), label)
    } else {
        (issues_said(facts), format!("{}: {count}", texts.linked_issues))
    };
    let names = facts.issues.iter().take(NAMED).map(|it| format!("{} {}", it.called(), it.title));
    let rest = count.saturating_sub(NAMED);
    let rest = (rest > 0).then(|| texts.show_more_links.replacen("{}", &rest.to_string(), 1));
    let names = names.chain(rest).collect::<Vec<_>>().join("\n");
    let thread = facts.thread?;
    let badge = badge("issues", glyph, color, &said).label(label).help(names);
    Some(badge.cursor(Cursor::Pointer).role("button").on_press(move |app: &mut App| {
        app.open(thread);
        app.show_beside(Tab::Links);
    }))
}

/// A sign with a few letters that opens what it stands for, larger to hit than it looks.
fn badge(key: &str, glyph: &'static Icon, color: Color, said: &str) -> El {
    let said = text(said.to_owned()).font(font::SMALL).color(color).truncate().a11y_hidden();
    row()
        .key(key.to_owned())
        .h(24.0)
        .my(-4.0)
        .px(4.0)
        .mx(-4.0)
        .gap(2.0)
        .center_y()
        // The menu and the card of the row hold it as well, so Tab passes it by.
        .focusable(false)
        .child(icon(glyph, 12.0).color(color).a11y_hidden())
        .child(said)
}

/// Whether its row is a little fainter until the pointer is there.
pub fn faint(facts: &Facts) -> bool {
    facts.recedes() && matches!(facts.status, Status::Working(_))
}
