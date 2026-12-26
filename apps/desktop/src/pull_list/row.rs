//! A pull request as one line of the list.

use std::rc::Rc;

use crucible_kit::{Link, Look};
use crucible_proto::{CheckState, LinkKey, Pull, PullState, Reviewed, Time};
use crucible_theme::{font, icons, size};
use rune::{Color, Cursor, El, GrowthSpec, Icon, Span, TextStyle, Tx, col, el, icon, rich, row, text};

use super::filters::face;
use super::hints;
use super::need::{self, Need};
use super::order::{self, ELSEWHERE, Entry, Kind, outcome, prefix};
use super::quick::{Of, Place};
use crate::app::App;
use crate::carry::{Carried, carries};
use crate::others::Thing;
use crate::overview;
use crate::pull::signs;

/// How high a line is.
pub const HIGH: f32 = 36.0;
/// From how wide a line on it has the number and the place, the changed lines, and the faces.
pub const NUMBER: f32 = 576.0;
const CHANGES: f32 = 672.0;
pub const FACES: f32 = 448.0;
/// Around a line, between its parts, and between a sign and its words.
const SIDE: f32 = 12.0;
const GAP: f32 = 12.0;
const APART: f32 = 6.0;
/// How wide its parts are: the changed lines, the face, how long ago it was, and at most the place.
const LINES: f32 = 96.0;
const FACE: f32 = 16.0;
const AGE: f32 = 28.0;
pub const PLACE: f32 = 192.0;
/// About how much room there has to be for what can be done at once.
const DEEDS: f32 = 190.0;

pub fn shade(look: &Look, dark: (u32, f32), light: (u32, f32)) -> Color {
    let (color, alpha) = if look.theme.dark { dark } else { light };
    Color::srgb(color).alpha(alpha)
}

/// The colours of what went well and of what waits.
pub fn good(look: &Look) -> Color {
    shade(look, (0x5e_e9_b5, 0.9), (0x00_99_66, 1.0))
}

/// What is done.
pub fn violet(look: &Look) -> Color {
    shade(look, (0xc4_b4_ff, 0.9), (0x7f_22_fe, 1.0))
}

pub fn waits(look: &Look) -> Color {
    shade(look, (0xff_b9_00, 0.9), (0xe1_71_00, 1.0))
}

/// How the checks went, as a picture and in words.
pub fn check_sign(look: &Look, state: CheckState) -> (&'static Icon, Color, &'static str) {
    let texts = look.texts;
    match state {
        CheckState::Passed => (&icons::CIRCLE_CHECK, good(look), texts.all_checks_passed),
        CheckState::Failed => (&icons::CIRCLE_X, look.theme.t.destructive, texts.some_checks_failed),
        CheckState::Pending => (&icons::CIRCLE_DOT, waits(look), texts.some_checks_pending),
    }
}

pub fn review_sign(look: &Look, review: Reviewed) -> (&'static Icon, Color) {
    let muted = look.theme.t.muted_foreground;
    match review {
        Reviewed::Approved => (&icons::USER_CHECK, good(look)),
        Reviewed::Refused => (&icons::USER_ROUND_X, shade(look, (0xff_b9_00, 0.8), (0xe1_71_00, 0.9))),
        Reviewed::Needed => (&icons::USER_ROUND, muted.alpha(muted.a * 0.6)),
    }
}

/// What an open pull request waits on. The first that holds is what somebody has to do next. If that is the user,
/// `reason` says it better.
fn waits_on(pull: &Pull, of: Of, under: Kind, reason: Option<&str>, look: &Look) -> Option<El> {
    let draft = pull.state == PullState::Draft;
    if !draft && pull.state != PullState::Open {
        return None;
    }
    let (t, texts, state) = (&look.theme.t, look.texts, outcome(pull.checks));
    let shown = |glyph, color, words: &str| sign((glyph, color, reason.unwrap_or(words)), 14.0, "sign");
    let checks = |state: CheckState, words: &str| {
        let (glyph, color, all) = check_sign(look, state);
        hints::listing(shown(glyph, color, words), of, &format!("{}, {all}", reason.unwrap_or(words)), look)
    };
    let review = |review: Reviewed, words: &str| {
        let (glyph, color) = review_sign(look, review);
        shown(glyph, color, words)
    };
    // The heading above it says already that the user is asked.
    let review_waits = !draft && under != Kind::Asked;
    Some(match (state, pull.review) {
        (Some(CheckState::Failed), _) => checks(CheckState::Failed, texts.waits_failing),
        // Of one that is open the picture of its state says so.
        _ if pull.conflicts && draft => {
            let words = texts.pull_conflicts.replacen("{}", &pull.base, 1);
            shown(&icons::ALERT_TRIANGLE, t.destructive, &words)
        }
        (_, Some(Reviewed::Refused)) => review(Reviewed::Refused, texts.review_refused),
        _ if pull.conflicts && pull.mine => return None,
        _ if pull.asked && review_waits => shown(&icons::EYE, t.muted_foreground, texts.your_review),
        (Some(CheckState::Pending), _) => checks(CheckState::Pending, texts.waits_running),
        (_, Some(Reviewed::Needed)) if review_waits => review(Reviewed::Needed, texts.review_needed),
        (Some(CheckState::Passed), None | Some(Reviewed::Approved)) if pull.mine && !draft => {
            checks(CheckState::Passed, texts.ready_to_merge)
        }
        (_, Some(Reviewed::Approved)) if pull.mine && !draft => {
            review(Reviewed::Approved, texts.review_approved)
        }
        _ => return None,
    })
}

/// A title in one piece, whose beginning is quieter where it only says what kind of change it is.
pub fn headline(title: &str, font: TextStyle, look: &Look) -> El {
    let t = &look.theme.t;
    let quiet = match prefix(title) {
        0 => Vec::new(),
        end => vec![Span::new(0, end).color(t.muted_foreground)],
    };
    rich(title.to_owned(), quiet).font(font).color(t.foreground)
}

/// The title of a line with its number after it, where there is room for that.
pub fn titled(title: &str, number: String, room: f32, look: &Look) -> impl Iterator<Item = El> {
    let muted = look.theme.t.muted_foreground;
    let title = headline(title, font::UI, look).key("title").truncate_fade().shrink();
    let number = text(number).key("number").font(font::even(font::SMALL)).color(muted.alpha(muted.a * 0.7));
    std::iter::once(title).chain((room >= NUMBER).then_some(number))
}

/// Something small at the end of a line, which stands below the same of the others.
pub fn column(key: &'static str, wide: f32, inside: Option<El>) -> El {
    row().key(key).min_w(wide).center_y().justify_end().children(inside)
}

/// How long ago something was, as the last thing of a line.
pub fn age(at: Time, app: &App, look: &Look) -> El {
    let words = overview::short(at, app.now).unwrap_or_else(|| look.texts.just_now.to_owned());
    let words = text(words).key("updated").font(font::even(font::SMALL));
    column("age", AGE, Some(words.color(look.theme.t.muted_foreground)))
        .help(overview::ago(at, app.now, look.texts))
}

/// What lines of both lists have in common: how high they are, and how they show what the pointer is on.
pub fn shell(of: LinkKey, said: String, shown: bool, look: &Look) -> El {
    let veil = |share: f32| look.theme.t.foreground.alpha(share);
    let face = row()
        .key(crate::ahead::line(of))
        .on_hover_change(move |app: &mut App, inside, _: &mut Tx| app.point_ahead(of, inside))
        .w_full()
        .h(HIGH)
        .px(SIDE)
        .gap(GAP)
        .center_y()
        .radius(6.0)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(said)
        .a11y_selected(shown)
        .focusable(true)
        .focus_ring(1.0, -1.0, look.focus);
    if shown { face.fill(veil(0.07)) } else { face.hover(veil(0.04)) }
}

/// The lines of a list, of which only those in sight are drawn.
pub fn lines(
    keys: Vec<LinkKey>,
    look: &Look,
    line: impl Fn(&App, LinkKey, &Look) -> Option<El> + 'static,
) -> El {
    let keys: Rc<[LinkKey]> = keys.into();
    let (named, look) = (keys.clone(), look.clone());
    col().key("rows").w_full().growth(GrowthSpec::default()).virtual_rows(
        keys.len(),
        HIGH,
        move |_: &App, at| crate::ahead::line(named[at]).into(),
        move |app: &App, at| line(app, keys[at], &look).unwrap_or_else(el),
    )
}

fn sign((glyph, color, said): (&'static Icon, Color, &str), side: f32, key: &str) -> El {
    icon(glyph, side).key(key.to_owned()).color(color).label(said.to_owned()).help(said.to_owned())
}

/// The state as a picture, with a mark if it cannot be merged as it is.
pub fn state(pull: &Pull, look: &Look) -> El {
    let (glyph, color, _, _) = signs(pull, look);
    let texts = look.texts;
    let said = match pull.state {
        PullState::Open => texts.pulls_open,
        PullState::Draft => texts.pull_draft_word,
        PullState::Merged => texts.pulls_merged,
        PullState::Closed => texts.pulls_closed,
    };
    let conflicts = pull.conflicts && pull.state == PullState::Open;
    let mark = conflicts.then(|| {
        let said = texts.pull_conflicts.replacen("{}", &pull.base, 1);
        let mark = sign((&icons::ALERT_TRIANGLE, look.theme.t.destructive, &said), 12.0, "conflicts");
        mark.absolute(8.0, 8.0)
    });
    let state = sign((glyph, color, said), size::ICON, "state");
    // What is behind the list shows between the two, also a picture.
    let state = if conflicts { state.cutout_circle([14.0, 14.5], 6.5, 7.5) } else { state };
    row().size(size::ICON, size::ICON).child(state).children(mark)
}

/// What a line has to know of the list it is in.
#[derive(Clone, Copy)]
pub struct Shows<'a> {
    /// What was looked for.
    pub words: &'a str,
    /// The heading it stands below.
    pub under: Kind,
    /// Its repository is not the only one.
    pub several: bool,
    /// How wide it is.
    pub room: f32,
}

pub fn line(app: &App, entry: &Entry, shows: Shows, look: &Look) -> El {
    let (t, texts, pull) = (&look.theme.t, look.texts, entry.pull);
    let (project, number, room) = (entry.project, pull.number, shows.room);
    let of = (project, number);
    let private =
        pull.private.then(|| sign((&icons::LOCK, t.muted_foreground, texts.private), 12.0, "private"));
    let elsewhere = !shows.words.is_empty() && order::score(pull, shows.words) <= ELSEWHERE;
    let elsewhere = elsewhere
        .then(|| sign((&icons::SEARCH, t.muted_foreground, texts.in_description), 12.0, "elsewhere"));
    let repository = (shows.several && room >= NUMBER).then(|| {
        let place = order::place(&pull.url).1;
        let machine =
            (!app.others.all.is_empty()).then(|| app.name_of(&app.home_of(Thing::Project(project))));
        repository(place, machine, look)
    });
    let count = |sign: &str, lines: u64, color| {
        text(format!("{sign}{lines}")).key(sign.to_owned()).font(font::even(font::SMALL)).color(color)
    };
    let changes = (room >= CHANGES).then(|| {
        let counts = (pull.added + pull.removed > 0).then(|| {
            let (added, removed) = (look.theme.added, look.theme.diff_dots.1);
            let counts = row().gap(4.0).center_y();
            let counts = counts.child(count("+", pull.added, added)).child(count("−", pull.removed, removed));
            hints::counted(counts, Place::Line, of, pull)
        });
        column("changes", LINES, counts)
    });
    // Below the heading for the user's own everybody knows whose they are.
    let author = if pull.author.is_empty() { "ghost" } else { &pull.author };
    let author = (room >= FACES && shows.under != Kind::Authored).then(|| {
        let face = (!pull.mine).then(|| face(look, author, FACE));
        let place = row().key("author").size(FACE, FACE).children(face);
        if pull.mine { place } else { place.label(author.to_owned()).help(author.to_owned()) }
    });
    let need = entry.need();
    let button = need.and_then(|it| need::button(app, it, of, look));
    // What stands at the end makes room for the button that lies over it.
    let covers = need.filter(|_| button.is_some()).map(|it| need::Cover::new(app, it, of, texts));
    let (mut tail, mut long) = (Vec::new(), 0.0);
    let ends = [
        Some((age(pull.updated, app, look), AGE)),
        author.map(|it| (it, FACE)),
        changes.map(|it| (it, LINES)),
    ];
    for (cell, wide) in ends.into_iter().flatten() {
        let before = if tail.is_empty() { 0.0 } else { long + GAP };
        tail.push(covers.iter().fold(cell, |cell, it| it.over(cell, before)));
        long = before + wide;
    }
    tail.reverse();
    let long = need.map_or(long, |_| long.max(Need::room(texts)));
    let tail = row().key("tail").min_w(long).gap(GAP).center_y().justify_end().children(tail);

    let queued = entry.queued.then(|| texts.merge_is_queued.to_owned());
    let reason = queued.or_else(|| need.map(|it| it.reason(pull, texts)));
    let waits = if entry.queued {
        Some(sign((&icons::LIST_END, t.muted_foreground, texts.merge_is_queued), 14.0, "sign"))
    } else {
        waits_on(pull, of, shows.under, reason.as_deref(), look)
    };
    // Why it needs the user stands there in words as long as the title is whole.
    let words = reason.as_deref().filter(|it| {
        let wide = |it: &str, font| rune::text::measure(it, &[], font, None).0.ceil();
        let small = |it: &str| wide(it, font::SMALL);
        let number = if room >= NUMBER { 8.0 + small(&format!("#{number}")) } else { 0.0 };
        let marks = [private.is_some(), elsewhere.is_some()].map(|it| if it { 12.0 + GAP } else { 0.0 });
        let place = repository.as_ref().map_or(0.0, |_| small(order::place(&pull.url).1).min(PLACE) + GAP);
        let deeds = if app.pull_list.quick.held { DEEDS } else { 0.0 };
        let others = [number, marks[0], marks[1], place, deeds, long, 14.0 + APART];
        let around = 2.0 * SIDE + size::ICON + 3.0 * GAP;
        wide(&pull.title, font::UI) + small(it) + others.iter().sum::<f32>() + around <= room
    });
    let words = words.map(|it| {
        let words = text(it.to_owned()).key("reason").font(font::SMALL).color(t.foreground);
        words.a11y_hidden()
    });
    let waits = (waits.is_some() || words.is_some() || room >= NUMBER).then(|| {
        let cell = row().key("waits").min_w(14.0).gap(APART).justify_center().center_y();
        cell.children(waits).children(words)
    });
    let title = row()
        .key("first")
        .w(0.0)
        .grow(1.0)
        .gap(8.0)
        .center_y()
        .children(titled(&pull.title, format!("#{number}"), room, look))
        .children(private);
    let about = row()
        .key("about")
        .min_w(covers.as_ref().map_or(0.0, need::Cover::wide))
        .gap(GAP)
        .center_y()
        .justify_end()
        .children(elsewhere)
        .children(repository)
        .children(waits)
        .child(tail);
    // Beside a chat, what is open has a tab of its own.
    let shown = app.board.is_some() && app.pulls.viewing == Some(of);
    let said = format!("{} #{number}: {}", texts.pull_request, pull.title);
    let said = match &reason {
        Some(reason) => format!("{said}, {reason}"),
        None => said,
    };
    let line = shell(LinkKey { project, issue: false, number }, said, shown, look)
        .hover_group()
        .child(state(pull, look))
        .child(title)
        .child(about)
        .children(hints::deeds(app, of, pull, look))
        .children(button)
        .on_press(move |app: &mut App| app.visit_pull(project, number));
    offered(line, app, &pull.url, look)
}

/// Beside a chat, a line can be dragged into its message.
pub fn offered(line: El, app: &App, url: &str, look: &Look) -> El {
    if app.board.is_none() {
        return line;
    }
    carries(line, Carried::Link(Link::Web(url.to_owned())), look)
}

/// Where it is, once there are several places, and on which machine.
pub fn repository(place: &str, machine: Option<String>, look: &Look) -> El {
    let said = std::iter::once(place.to_owned()).chain(machine).collect::<Vec<_>>().join(" · ");
    let words = text(place.to_owned()).key("repository").font(font::SMALL);
    words.color(look.theme.t.muted_foreground).max_w(PLACE).truncate().shrink().help(said)
}
