//! What stands at the right of the first tab once there is room: how the pull request stands, who reviews it, and
//! what it changes.

use crucible_kit::{Button, Kind, Look, Size, Tone, badge};
use crucible_proto::{Check, MergeState, Pull, PullDetail, PullFacet, PullState, Reviewed};
use crucible_theme::{font, icons, size};
use rune::{Color, Cursor, El, Tx, el, icon, row, text};

use super::people::{self, Reviewer, picker};
use super::{Stand, asks, grown, head, ordered, small};
use crate::app::App;
use crate::desk::On;
use crate::desk::people::{chip_of, labels, none, values};
use crate::desk::rail::{ROW, fact, part, person, words};
use crate::pull::signs;
use crate::pull_list::hints;
use crate::pull_list::row::{good, review_sign};
use crate::pulls::{PullTab, Start};
use crate::usage::grouped;

/// How many checks that failed are named.
const FAILED: usize = 5;
/// How wide the bar of the checks is, and how narrow a part of it gets.
const BAR: f32 = 80.0;
const LEAST: f32 = 4.0;

pub fn parts(app: &App, pull: &Pull, detail: &PullDetail, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let texts = look.texts;
    let mut parts = vec![status(pull, detail, look), reviewers(app, pull, detail, look, layer)];
    parts.extend(changes(app, pull, detail, look, layer));
    parts.extend(files(app, pull, detail, look));

    let own = labels(app, On::Pull, &pull.labels, &detail.labels);
    let chips = values(4.0).children(own.is_empty().then(|| none(look)));
    let chips = chips.children(own.iter().map(|it| chip_of(it, look)));
    let change = picker(app, PullFacet::Labels, look, layer);
    parts.push(part("labels", texts.facet_labels, Some(change), look, vec![chips]));

    if people::has_assignees(app, detail) {
        let change = picker(app, PullFacet::Assignees, look, layer);
        let all = detail.assignees.iter().map(|it| person(it, look));
        let empty = detail.assignees.is_empty().then(|| none(look));
        let all = all.chain(empty).collect();
        parts.push(part("assignees", texts.facet_assignees, Some(change), look, all));
    }
    if people::has_milestone(app, detail) {
        let change = picker(app, PullFacet::Milestone, look, layer);
        let name = people::milestone(detail, look);
        parts.push(part("milestone", texts.facet_milestone, Some(change), look, vec![name]));
    }
    parts
}

/// Whether nothing stands between it and its merge.
fn is_ready(pull: &Pull, detail: &PullDetail) -> bool {
    let conflicts =
        pull.conflicts || detail.merge.as_deref().is_some_and(|it| it.state == MergeState::Conflicts);
    if pull.state != PullState::Open || conflicts {
        return false;
    }
    if detail.checks.is_empty() {
        return pull.review == Some(Reviewed::Approved);
    }
    let passed = detail.checks.iter().all(|it| Stand::of(it).is_done());
    passed && pull.review.is_none_or(|it| it == Reviewed::Approved)
}

fn status(pull: &Pull, detail: &PullDetail, look: &Look) -> El {
    let (glyph, color, ..) = signs(pull, look);
    let said = match pull.state {
        PullState::Open => look.texts.pulls_open,
        PullState::Draft => look.texts.pull_draft_word,
        PullState::Merged => look.texts.pulls_merged,
        PullState::Closed => look.texts.pulls_closed,
    };
    let ready = is_ready(pull, detail)
        .then(|| badge(look, Tone::Secondary, look.texts.ready_to_merge, false).key("ready"));
    let sign = icon(glyph, size::ICON).color(color).a11y_hidden();
    let said = row().min_w(0.0).gap(10.0).center_y().child(words(said, look)).children(ready);
    part("status", look.texts.status, None, look, vec![fact("state", sign, said)])
}

fn reviewers(app: &App, pull: &Pull, detail: &PullDetail, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let all = people::reviewers(detail);
    let said = |it: &Reviewer| {
        let said = it.said?;
        let words = if it.stale { said.stale(look) } else { said.words(look) };
        let sign = icon(said.glyph(), 14.0).key("said").color(said.color(look)).label(words).help(words);
        Some(if it.stale { sign.opacity(0.5) } else { sign })
    };
    let mut rows: Vec<El> = all.iter().map(|it| person(&it.login, look).children(said(it))).collect();
    if rows.is_empty() && pull.review.is_none() {
        rows.push(none(look));
    }
    rows.extend(pull.review.map(|it| {
        let (glyph, color) = review_sign(look, it);
        let sign = icon(glyph, 14.0).color(color).a11y_hidden();
        fact("decision", sign, words(people::decision_words(it, look), look))
    }));
    let asks = picker(app, PullFacet::Reviewers, look, layer);
    part("reviewers", texts.facet_reviewers, Some(asks), look, rows)
}

/// How its checks went, and how its branch stands to the one it goes into.
fn changes(app: &App, pull: &Pull, detail: &PullDetail, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    let mut rows = Vec::new();
    if !detail.checks.is_empty() {
        rows.push(checks(&detail.checks, look));
        let failed = ordered(&detail.checks).into_iter().filter(|it| Stand::of(it).failed());
        rows.extend(failed.take(FAILED).enumerate().map(|(at, it)| failure(app, at, it, look)));
    }
    rows.extend(branch(app, pull, detail, look, layer));
    (!rows.is_empty()).then(|| part("changes", look.texts.changes, None, look, rows))
}

fn checks(checks: &[Check], look: &Look) -> El {
    let worst = ordered(checks).first().map(|it| Stand::of(it).sign(look));
    let said = super::describe(checks, look);
    // Its ground reaches a little beyond its words.
    let row =
        fact("checks", worst.unwrap_or_else(el), words(look.texts.checks, look)).child(bar(checks, look));
    row.radius(size::SMALL_RADIUS)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{}: {said}", look.texts.checks))
        .help(said)
        .focusable(true)
        .focus_ring(2.0, 2.0, look.focus)
        .on_press(|app: &mut App| app.show_pull_tab(PullTab::Checks))
}

/// How wide each part of the bar is: what failed, what is not done, what was left out, and what passed.
fn shares(checks: &[Check]) -> [f32; 4] {
    let mut counts = [0.0_f32; 4];
    for it in checks {
        let at = match Stand::of(it) {
            Stand::Failed | Stand::Cancelled => 0,
            Stand::Waits | Stand::Running => 1,
            Stand::Skipped | Stand::Neutral => 2,
            Stand::Passed => 3,
        };
        counts[at] += 1.0;
    }
    let some = counts.iter().filter(|it| **it > 0.0).count().max(1);
    let gaps = 2.0 * (some as f32 - 1.0);
    let all = counts.iter().sum::<f32>().max(1.0);
    // Each part is seen, however small it is.
    let free = BAR - gaps - LEAST * some as f32;
    counts.map(|it| if it > 0.0 { LEAST + free * it / all } else { 0.0 })
}

fn bar(checks: &[Check], look: &Look) -> El {
    let t = &look.theme.t;
    let inks = [t.destructive, t.warning, t.muted_foreground.alpha(t.muted_foreground.a * 0.4), t.success];
    let parts = shares(checks).into_iter().zip(inks).filter(|it| it.0 > 0.0);
    let parts = parts.map(|(wide, color)| el().w(wide).h(4.0).radius(2.0).fill(color));
    row().key("bar").w(BAR).gap(2.0).a11y_hidden().children(parts)
}

/// A check that failed, by its name, with a way to have it fixed.
fn failure(app: &App, at: usize, it: &Check, look: &Look) -> El {
    let (t, name) = (&look.theme.t, it.name.clone());
    let dot = el().size(6.0, 6.0).radius(3.0).fill(t.destructive).a11y_hidden();
    let show = row()
        .key("show")
        .w(0.0)
        .grow(1.0)
        .h(size::TARGET)
        .center_y()
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{}: {name}", Stand::of(it).words(look)))
        .help(name.clone())
        .hover_group()
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
        .radius(size::SMALL_RADIUS)
        .child(small(name.clone(), t.foreground).key("name").truncate().shrink())
        .on_press(move |app: &mut App| app.show_check(name.clone()));
    let words = if app.pull_beside_chat() { look.texts.fix_here } else { look.texts.fix_it };
    let fix = Button::sign(&icons::HAMMER, words).kind(Kind::GhostMuted).size(Size::Xs).sign_size(14.0);
    let it = it.clone();
    let fix = fix.enabled(app.pulls.starting.is_none()).build(look, move |app: &mut App, tx: &mut Tx| {
        app.hand_pull_over(Start::Work, |about| asks::check(about, &it, None), tx);
    });
    row()
        .key(format!("failed-{at}"))
        .w_full()
        .min_h(ROW)
        .pl(5.0)
        .gap(13.0)
        .center_y()
        .child(dot)
        .child(show)
        .child(fix.key("fix").mr(-5.0))
}

/// How the branch stands to its base, as far as the server says.
fn branch(app: &App, pull: &Pull, detail: &PullDetail, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    if !matches!(pull.state, PullState::Open | PullState::Draft) {
        return None;
    }
    let merge = detail.merge.as_deref();
    let row = |glyph, color: Color, said: &'static str| {
        let sign = icon(glyph, 14.0).color(color).a11y_hidden();
        let said = small(said, t.muted_foreground).key("stand");
        fact("branch", sign, words(texts.branch_below, look)).child(said)
    };
    if pull.conflicts || merge.is_some_and(|it| it.state == MergeState::Conflicts) {
        return Some(row(&icons::TRIANGLE_ALERT, t.destructive, texts.branch_conflicts));
    }
    let lags = row(&icons::CIRCLE_DOT, t.muted_foreground, texts.branch_behind).hover_group();
    if let Some(lags) = head::behind(app, pull, detail, look, lags, layer) {
        return Some(lags);
    }
    let current = merge.is_some_and(|it| it.behind == Some(0));
    current.then(|| row(&icons::CIRCLE_CHECK, good(look), texts.up_to_date))
}

/// How many files and lines it changes, and what kind of files as far as that is known.
fn files(app: &App, pull: &Pull, detail: &PullDetail, look: &Look) -> Option<El> {
    if detail.files == 0 {
        return None;
    }
    let count = |sign: &str, lines: u64, color| {
        let said = format!("{sign}{}", grouped(lines, look.texts));
        text(said).key(sign.to_owned()).font(font::SMALL.mono()).color(color)
    };
    let counts = |(added, removed): (u64, u64)| {
        let gone = look.theme.diff_dots.1;
        row().key("lines").gap(8.0).children([count("+", added, grown(look)), count("−", removed, gone)])
    };
    let kinds = app.pulls.viewing.and_then(|it| app.pull_list.quick.kinds(it)).flatten();
    let rows = match kinds {
        Some(kinds) => hints::parts(&kinds, look)
            .map(|(name, lines)| {
                let kind = row().key(name).w_full().min_h(ROW).center_y();
                kind.child(row().w(0.0).grow(1.0).child(words(name, look))).child(counts(lines))
            })
            .collect(),
        None => vec![counts((pull.added, pull.removed)).min_h(ROW).center_y()],
    };
    let all = small(detail.files.to_string(), look.theme.t.muted_foreground).font(font::even(font::SMALL));
    Some(part("files", look.texts.changed_files, Some(all.key("count")), look, rows))
}

#[cfg(test)]
mod tests {
    use crucible_proto::CheckState;

    use super::*;

    #[test]
    fn every_part_of_the_bar_is_seen_and_all_of_them_fill_it() {
        let check = |state| Check { name: String::new(), state, url: None, exact: None };
        let mut all = vec![check(CheckState::Passed); 99];
        assert_eq!(shares(&all), [0.0, 0.0, 0.0, BAR]);
        all.push(check(CheckState::Failed));
        let [failed, waiting, left_out, passed] = shares(&all);
        assert!((LEAST..LEAST + 1.0).contains(&failed) && waiting + left_out == 0.0);
        assert!((failed + 2.0 + passed - BAR).abs() < 0.01);
    }
}
