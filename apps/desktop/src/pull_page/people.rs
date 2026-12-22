//! Who reviews a pull request and what it is labelled with, and the lists to change either.

use crucible_kit::Look;
use crucible_proto::{Pull, PullDetail, PullFacet, Reviewed, Time};
use crucible_theme::{font, icons};
use rune::{Color, El, TextStyle, el, icon, row, text};

use super::remarks::Outcome;
use crate::app::App;
use crate::desk::On;
use crate::desk::panel::{small, who};
use crate::desk::people::{FACE, chip_of, choose, labels, line, named_face, none, values};
use crate::pull_list::filters::face;
use crate::pull_list::row::review_sign;

/// Somebody who is asked for a review or gave one, and what they said last.
struct Reviewer {
    login: String,
    said: Option<Outcome>,
    /// It was before the newest commit.
    stale: bool,
}

/// When the newest commit was made.
pub fn newest_commit(detail: &PullDetail) -> Time {
    detail.commits.iter().map(|it| it.at).max().unwrap_or_default()
}

fn reviewers(detail: &PullDetail) -> Vec<Reviewer> {
    let newest = newest_commit(detail);
    let mut all: Vec<Reviewer> = Vec::new();
    for it in &detail.reviewers {
        all.push(Reviewer { login: it.clone(), said: None, stale: false });
    }
    for remark in &detail.remarks {
        let Some(said) = Outcome::of(remark) else { continue };
        let known = all.iter_mut().find(|it| it.login.eq_ignore_ascii_case(&remark.author));
        let (said, stale) = (Some(said), remark.at < newest);
        match known {
            Some(it) => (it.said, it.stale) = (said, stale),
            None => all.push(Reviewer { login: remark.author.clone(), said, stale }),
        }
    }
    all
}

pub fn rows(app: &App, pull: &Pull, detail: &PullDetail, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let texts = look.texts;
    let open = app.pulls.desk.choosing;

    let reviewers = reviewers(detail);
    let faces = reviewers.iter().enumerate();
    // Each lies a little over the one before it.
    let faces = faces.map(|(at, it)| reviewer(it, look).ml(if at > 0 { -4.0 } else { 0.0 }));
    let faces = row().key("faces").center_y().children(faces);
    let nobody = (reviewers.is_empty() && pull.review.is_none()).then(|| none(look));
    let faces = (!reviewers.is_empty()).then_some(faces);
    let decided = pull.review.map(|it| decision(it, font::SMALL, look.theme.t.foreground, look));
    let picker =
        choose(app, On::Pull, PullFacet::Reviewers, &icons::USER_PLUS, texts.request_review, look, layer);
    let mut rows = vec![
        line("reviewers", &icons::USERS, texts.facet_reviewers, look)
            .child(values(6.0).children(nobody).children(faces).children(decided).child(picker)),
    ];

    let labels = labels(app, On::Pull, &pull.labels, &detail.labels);
    let chips = labels.iter().map(|it| chip_of(it, look));
    let picker = choose(app, On::Pull, PullFacet::Labels, &icons::TAG, texts.change_labels, look, layer);
    let empty = labels.is_empty().then(|| none(look));
    let labels = values(4.0).children(empty).children(chips).child(picker);
    rows.push(line("labels", &icons::TAG, texts.facet_labels, look).child(labels));

    if !detail.assignees.is_empty() || open == Some(PullFacet::Assignees) {
        let said = texts.facet_change.replacen("{}", texts.facet_assignees, 1);
        let picker = choose(app, On::Pull, PullFacet::Assignees, &icons::USER_PLUS, &said, look, layer);
        let faces = detail.assignees.iter().map(|it| named_face(it, look));
        let empty = detail.assignees.is_empty().then(|| none(look));
        rows.push(
            line("assignees", &icons::USER_CHECK, texts.facet_assignees, look)
                .child(values(6.0).children(empty).children(faces).child(picker)),
        );
    }
    if detail.milestone.is_some() || open == Some(PullFacet::Milestone) {
        let said = texts.facet_change.replacen("{}", texts.facet_milestone, 1);
        let chosen: Vec<String> = detail.milestone.clone().into_iter().collect();
        let picker = choose(app, On::Pull, PullFacet::Milestone, &icons::MILESTONE, &said, look, layer);
        let name = match chosen.first() {
            Some(it) => small(it.clone(), look.theme.t.foreground).key("milestone").truncate(),
            None => none(look),
        };
        rows.push(
            line("milestone", &icons::MILESTONE, texts.facet_milestone, look)
                .child(values(6.0).child(name).child(picker)),
        );
    }
    rows
}

pub fn decision_words(it: Reviewed, look: &Look) -> &'static str {
    match it {
        Reviewed::Approved => look.texts.review_approved,
        Reviewed::Refused => look.texts.review_refused,
        Reviewed::Needed => look.texts.awaiting_review,
    }
}

/// What the reviews come to, as a picture and in words.
pub fn decision(it: Reviewed, style: TextStyle, ink: Color, look: &Look) -> El {
    let words = decision_words(it, look);
    let (glyph, color) = review_sign(look, it);
    row()
        .key("decision")
        .gap(4.0)
        .center_y()
        .child(icon(glyph, 14.0).color(color).a11y_hidden())
        .child(text(words).font(style).color(ink))
}

/// The review of the user themselves that still holds.
pub fn approved_by_user(detail: &PullDetail) -> bool {
    let own = |it: &Reviewer| it.login.eq_ignore_ascii_case(&detail.me);
    reviewers(detail).iter().any(|it| own(it) && !it.stale && it.said == Some(Outcome::Approved))
}

/// How many approve of it as it is now.
pub fn approvals(detail: &PullDetail) -> usize {
    reviewers(detail).iter().filter(|it| !it.stale && it.said == Some(Outcome::Approved)).count()
}

/// The face of a reviewer, in a ring with a mark that says how they decided.
fn reviewer(it: &Reviewer, look: &Look) -> El {
    let login = who(&it.login);
    let Some(said) = it.said else { return named_face(login, look) };
    let ground = look.theme.t.background;
    // The ring is a little stronger than the words.
    let color = if said == Outcome::Approved { look.theme.t.success } else { said.color(look) };
    let color = if it.stale { color.mix(ground, 0.65) } else { color };
    let ring = el()
        .key("ring")
        .absolute(-2.0, -2.0)
        .size(FACE + 4.0, FACE + 4.0)
        .radius(FACE / 2.0 + 2.0)
        .border(2.0, color);
    // The mark is cut out of a disc, which is cut out of the ring.
    let mark = icon(said.mark(), 7.0).color(ground);
    let disc = row().size(10.0, 10.0).center().radius(5.0).fill(color).child(mark);
    let badge = row().key("mark").absolute(8.0, 8.0).size(12.0, 12.0).center().radius(6.0).fill(ground);
    let words = format!("{login}: {}", if it.stale { said.stale(look) } else { said.words(look) });
    row()
        .key(format!("face-{login}"))
        .size(FACE, FACE)
        .role("img")
        .label(words.clone())
        .help(words)
        .child(face(look, login, FACE))
        .child(ring)
        .child(badge.child(disc))
}
