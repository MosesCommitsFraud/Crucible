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
pub struct Reviewer {
    pub login: String,
    pub said: Option<Outcome>,
    /// It was before the newest commit.
    pub stale: bool,
}

/// When the newest commit was made.
pub fn newest_commit(detail: &PullDetail) -> Time {
    detail.commits.iter().map(|it| it.at).max().unwrap_or_default()
}

pub fn reviewers(detail: &PullDetail) -> Vec<Reviewer> {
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

/// The button to change who or what of this kind it has.
pub fn picker(app: &App, facet: PullFacet, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let change = |name: &str| texts.facet_change.replacen("{}", name, 1);
    let (glyph, said) = match facet {
        PullFacet::Reviewers => (&icons::USER_PLUS, texts.request_review.to_owned()),
        PullFacet::Labels => (&icons::TAG, texts.change_labels.to_owned()),
        PullFacet::Assignees => (&icons::USER_PLUS, change(texts.facet_assignees)),
        PullFacet::Milestone => (&icons::MILESTONE, change(texts.facet_milestone)),
    };
    choose(app, On::Pull, facet, glyph, &said, look, layer)
}

/// Whether somebody is assigned to it, or is about to be.
pub fn has_assignees(app: &App, detail: &PullDetail) -> bool {
    !detail.assignees.is_empty() || app.pulls.desk.choosing == Some(PullFacet::Assignees)
}

pub fn has_milestone(app: &App, detail: &PullDetail) -> bool {
    detail.milestone.is_some() || app.pulls.desk.choosing == Some(PullFacet::Milestone)
}

pub fn milestone(detail: &PullDetail, look: &Look) -> El {
    match &detail.milestone {
        Some(it) => small(it.clone(), look.theme.t.foreground).key("milestone").truncate(),
        None => none(look),
    }
}

pub fn rows(app: &App, pull: &Pull, detail: &PullDetail, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let texts = look.texts;
    let reviewers = reviewers(detail);
    let faces = reviewers.iter().enumerate();
    // Each lies a little over the one before it.
    let faces = faces.map(|(at, it)| reviewer(it, look).ml(if at > 0 { -4.0 } else { 0.0 }));
    let faces = row().key("faces").center_y().children(faces);
    let nobody = (reviewers.is_empty() && pull.review.is_none()).then(|| none(look));
    let faces = (!reviewers.is_empty()).then_some(faces);
    // The marks of the faces say it already.
    let decided = pull
        .review
        .filter(|_| reviewers.is_empty())
        .map(|it| decision(it, font::SMALL, look.theme.t.foreground, look));
    let asks = picker(app, PullFacet::Reviewers, look, layer);
    let mut rows = vec![
        line("reviewers", &icons::USERS, texts.facet_reviewers, look)
            .child(values(6.0).children(nobody).children(faces).children(decided).child(asks)),
    ];

    let labels = labels(app, On::Pull, &pull.labels, &detail.labels);
    let chips = labels.iter().map(|it| chip_of(it, look));
    let empty = labels.is_empty().then(|| none(look));
    let labels = values(4.0).children(empty).children(chips);
    let labels = labels.child(picker(app, PullFacet::Labels, look, layer));
    rows.push(line("labels", &icons::TAG, texts.facet_labels, look).child(labels));

    if has_assignees(app, detail) {
        let faces = detail.assignees.iter().map(|it| named_face(it, look));
        let empty = detail.assignees.is_empty().then(|| none(look));
        let faces = values(6.0).children(empty).children(faces);
        let faces = faces.child(picker(app, PullFacet::Assignees, look, layer));
        rows.push(line("assignees", &icons::USER_CHECK, texts.facet_assignees, look).child(faces));
    }
    if has_milestone(app, detail) {
        let name = values(6.0).child(milestone(detail, look));
        let name = name.child(picker(app, PullFacet::Milestone, look, layer));
        rows.push(line("milestone", &icons::MILESTONE, texts.facet_milestone, look).child(name));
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
    let badge = row().key("mark").absolute(8.0, 8.0).size(12.0, 12.0).center();
    let whole = row().key("whole").size(FACE, FACE).child(face(look, login, FACE)).child(ring);
    let words = format!("{login}: {}", if it.stale { said.stale(look) } else { said.words(look) });
    row()
        .key(format!("face-{login}"))
        .size(FACE, FACE)
        .role("img")
        .label(words.clone())
        .help(words)
        .child(whole.cutout_circle([14.0, 14.0], 5.5, 6.5))
        .child(badge.child(disc))
}
