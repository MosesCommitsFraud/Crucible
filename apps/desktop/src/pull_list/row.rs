//! A pull request as two lines of the list.

use crucible_kit::{Look, Tone, badge, label_ink};
use crucible_proto::{CheckState, Label, Pull, PullState, Reviewed};
use crucible_theme::{font, icons, size};
use rune::{Color, Cursor, El, Icon, TextStyle, col, icon, row, spacer, text};

use super::filters::face;
use super::hints;
use super::order::{self, ELSEWHERE, Entry, outcome};
use super::quick::Place;
use crate::app::App;
use crate::others::Thing;
use crate::overview;
use crate::pull::signs;

/// From how wide a line on there is room for a second label, and for a third.
const LABELS: [f32; 2] = [576.0, 768.0];
/// What stands beside the second line.
const BESIDE: f32 = 48.0;
/// From how much room on the author has a name there.
const WORDS: f32 = 320.0;

pub fn shade(look: &Look, dark: (u32, f32), light: (u32, f32)) -> Color {
    let (color, alpha) = if look.theme.dark { dark } else { light };
    Color::srgb(color).alpha(alpha)
}

/// The colours of what went well and of what waits.
pub fn good(look: &Look) -> Color {
    shade(look, (0x5e_e9_b5, 0.9), (0x00_99_66, 1.0))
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

fn review_sign(look: &Look, review: Reviewed) -> (&'static Icon, Color, &'static str) {
    let (muted, texts) = (look.theme.t.muted_foreground, look.texts);
    match review {
        Reviewed::Approved => (&icons::USER_CHECK, good(look), texts.review_approved),
        Reviewed::Refused => {
            let color = shade(look, (0xff_b9_00, 0.8), (0xe1_71_00, 0.9));
            (&icons::USER_ROUND_X, color, texts.review_refused)
        }
        Reviewed::Needed => (&icons::USER_ROUND, muted.alpha(muted.a * 0.6), texts.awaiting_review),
    }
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
        row().absolute(8.0, 8.0).radius(4.0).fill(look.theme.t.background).child(mark)
    });
    row().size(size::ICON, size::ICON).child(sign((glyph, color, said), size::ICON, "state")).children(mark)
}

/// The labels there is room for, and how many more there are.
fn labels(labels: &[Label], room: f32, look: &Look) -> Option<El> {
    let most = 1 + LABELS.iter().filter(|it| room >= **it).count();
    let shown = labels.iter().take(most).enumerate().map(|(at, label)| {
        let left = if at + 1 == most { labels.len().saturating_sub(most) } else { 0 };
        chip(label, look, (left > 0).then(|| format!("+{left}")))
    });
    (!labels.is_empty()).then(|| row().key("labels").min_w(0.0).gap(4.0).center_y().children(shown))
}

/// A label in its colour.
pub fn chip(label: &Label, look: &Look, more: Option<String>) -> El {
    let tone = label.color.map_or(Tone::Secondary, |it| Tone::Label(Color::srgb(it)));
    let ink = label.color.map(|it| label_ink(look, Color::srgb(it)));
    let ink = ink.unwrap_or(look.theme.t.secondary_foreground);
    let style = TextStyle::new(10.0, 500.0).lh(10.0);
    let more = more.map(|it| text(it).key("more").font(style).color(ink));
    let chip = badge(look, tone, &label.name, true).key(format!("label-{}", label.name)).max_w(160.0);
    let chip = chip.children(more);
    if label.about.is_empty() { chip } else { chip.help(label.about.clone()) }
}

/// `words` is what was looked for, and `room` how wide the line is.
pub fn line(app: &App, entry: &Entry, words: &str, room: f32, look: &Look) -> El {
    let (t, texts, pull) = (&look.theme.t, look.texts, entry.pull);
    let (project, number) = (entry.project, pull.number);
    let small = |said: String| text(said).font(font::TINY).color(t.muted_foreground);
    let private =
        pull.private.then(|| sign((&icons::LOCK, t.muted_foreground, texts.private), 12.0, "private"));
    let of = (project, number);
    let checks = outcome(pull.checks).map(|it| {
        let looks = check_sign(look, it);
        hints::listing(sign(looks, 14.0, "checks"), of, looks.2, look)
    });
    let review = pull.review.map(|it| sign(review_sign(look, it), 14.0, "review"));
    let signals = private.into_iter().chain(checks).chain(review);
    let count = |sign: &str, lines: u64, color| {
        text(format!("{sign}{lines}")).key(sign.to_owned()).font(font::TINY.mono()).color(color)
    };
    let changes = (pull.added + pull.removed > 0).then(|| {
        let counts = row().gap(4.0).center_y();
        let (added, removed) = (look.theme.added, look.theme.diff_dots.1);
        let counts = counts.child(count("+", pull.added, added)).child(count("−", pull.removed, removed));
        hints::counted(counts, Place::Line, of, pull)
    });
    let title = row()
        .key("first")
        .w_full()
        .gap(6.0)
        .center_y()
        .child(text(format!("#{number}")).key("number").font(font::SMALL.mono()).color(t.muted_foreground))
        .child(text(pull.title.clone()).key("title").font(font::UI).color(t.foreground).truncate().shrink())
        .child(row().key("signals").gap(4.0).center_y().children(signals))
        .child(row().key("end").grow(1.0).justify_end().children(changes));
    let roomy = room - BESIDE >= WORDS;
    let elsewhere = !words.is_empty() && order::score(pull, words) <= ELSEWHERE;
    let elsewhere = elsewhere.then(|| {
        let glass = icon(&icons::SEARCH, 12.0).color(t.muted_foreground).a11y_hidden();
        let said = text(texts.in_description).font(TextStyle::new(10.0, 400.0).lh(14.0));
        row()
            .key("elsewhere")
            .px(4.0)
            .gap(4.0)
            .center_y()
            .radius(8.0)
            .border(1.0, t.border.alpha(t.border.a * 0.6))
            .child(glass)
            .children(roomy.then(|| said.color(t.muted_foreground)))
    });
    let author = if pull.author.is_empty() { "ghost" } else { &pull.author };
    let author = row()
        .key("author")
        .max_w(160.0)
        .gap(4.0)
        .center_y()
        .child(face(look, author, 14.0))
        .label(author.to_owned())
        .children(roomy.then(|| small(author.to_owned()).key("name").truncate().shrink()));
    let repository = small(order::place(&pull.url).1.to_owned()).key("repository").truncate().shrink();
    let machine = (!app.others.all.is_empty()).then(|| {
        small(app.name_of(&app.home_of(Thing::Project(project))))
            .key("machine")
            .max_w(128.0)
            .truncate()
            .shrink()
    });
    let about = row()
        .key("second")
        .w_full()
        .gap(6.0)
        .center_y()
        .children(elsewhere)
        .child(author)
        .child(repository)
        .children(machine)
        .children(labels(&pull.labels, room - BESIDE, look))
        .child(spacer())
        .child(
            text(overview::ago(pull.updated, app.now, texts))
                .key("updated")
                .font(font::even(font::TINY))
                .color(t.muted_foreground),
        );
    // Beside a chat, what is open has a tab of its own.
    let shown = app.board.is_some() && app.pulls.viewing == Some((project, number));
    let face = row()
        .key(format!("pull-{project}-{number}"))
        .w_full()
        .px(12.0)
        .py(10.0)
        .gap(8.0)
        .radius(6.0)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{} #{number}: {}", texts.pull_request, pull.title))
        .a11y_selected(shown)
        .focusable(true)
        .focus_ring(1.0, -1.0, look.focus);
    let face = if shown { face.fill(t.foreground.alpha(0.10)) } else { face.hover(t.foreground.alpha(0.06)) };
    face.child(row().key("glyph").mt(3.0).child(state(pull, look)))
        .child(col().key("lines").grow(1.0).min_w(0.0).child(title).child(about))
        .children(hints::deeds(app, of, pull.state, look))
        .on_press(move |app: &mut App| app.visit_pull(project, number))
}
