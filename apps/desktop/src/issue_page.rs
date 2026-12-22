//! One issue beside the list: what it says, what belongs to it, and what happened since.

mod activity;
mod head;
mod new;

use crucible_kit::Look;
use crucible_proto::{Issue, IssueDetail, IssueLink, IssuePull, Pull};
use crucible_theme::{font, size};
use rune::{Cursor, El, ScrollSpec, Tx, col, icon, row, spacer, text};

pub use head::linked_from;
pub use new::dialog;

use crate::app::App;
use crate::desk::panel::{SIDE, ghosts, section, small, unavailable};
use crate::desk::reactions::reactions;
use crate::desk::{Field, On, words};
use crate::issue_list::keeper::place;
use crate::pull::signs;

const DESCRIPTION: &str = "description";

pub fn page(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let page = col().key("issue-page").w_full().grow(1.0).min_h(0.0);
    let detail = app.issues.detail.as_ref();
    let Some(issue) = app.viewed_issue() else {
        return match detail {
            Some(Err(failure)) => page.child(unavailable(On::Issue, failure, look)),
            _ => page.child(ghosts(look)),
        };
    };
    let known = detail.and_then(|it| it.as_ref().ok());
    let rest = match detail {
        None => vec![ghosts(look)],
        Some(Err(failure)) => vec![unavailable(On::Issue, failure, look)],
        Some(Ok(detail)) => [
            Some(description(app, detail, look, layer)),
            pulls(app, issue, detail, look),
            linked(app, detail, look),
            Some(activity::activity(app, issue, detail, look, layer)),
        ]
        .into_iter()
        .flatten()
        .collect(),
    };
    let body = col()
        .key("issue-body")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(head::head(app, issue, known, look, layer))
        .children(rest);
    page.child(body).children(known.filter(|it| it.can.comment).map(|_| activity::composer(app, look)))
}

fn description(app: &App, detail: &IssueDetail, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let writing = words::is_writing(app, On::Issue, &Field::Body);
    let now = detail.body.clone();
    let edit = (detail.can.describe && !writing).then(|| {
        words::pencil(look, texts.edit_description, move |app: &mut App, tx: &mut Tx| {
            if !app.issues.desk.is_open(DESCRIPTION, true) {
                app.issues.desk.turn(DESCRIPTION);
            }
            words::write(app, On::Issue, Field::Body, &now, tx);
        })
    });
    let acts = edit.into_iter().collect();
    section(app, (On::Issue, DESCRIPTION, true), texts.pull_body, look, acts, || {
        let felt = detail.about.as_deref().and_then(|it| reactions(app, On::Issue, it, look, layer));
        let felt = felt.map(|it| row().key("felt").w_full().mt(8.0).child(it));
        if writing {
            let editor = words::editor(app, On::Issue, look, texts.edit_description, texts.issue_body_hint);
            return [Some(editor), felt].into_iter().flatten().collect();
        }
        let said = detail.body.trim();
        let said = if said.is_empty() { format!("_{}_", texts.pull_no_description) } else { said.to_owned() };
        let said = words::body(app, On::Issue, DESCRIPTION, &said, look);
        [Some(col().w_full().min_h(24.0).child(said)), felt].into_iter().flatten().collect()
    })
}

/// Something else that belongs to it, as a line that leads there.
fn entry(key: String, sign: El, title: &str, said: String, look: &Look) -> El {
    let t = &look.theme.t;
    row()
        .key(key)
        .w_full()
        .min_h(32.0)
        .px(8.0)
        .py(6.0)
        .gap(8.0)
        .center_y()
        .radius(size::SMALL_ROW_RADIUS)
        .hover(t.accent)
        .cursor(Cursor::Pointer)
        .role("link")
        .label(format!("{title}, {said}"))
        .focusable(true)
        .focus_ring(2.0, -2.0, look.focus)
        .child(sign)
        .child(text(title.to_owned()).key("title").font(font::UI).color(t.foreground).truncate().shrink())
        .child(spacer())
        .child(small(said, t.muted_foreground).key("said"))
}

fn pulls(app: &App, issue: &Issue, detail: &IssueDetail, look: &Look) -> Option<El> {
    if detail.pulls.is_empty() {
        return None;
    }
    let texts = look.texts;
    let own = place(&issue.url).1;
    let line = |it: &IssuePull| {
        let like = Pull { number: it.number, state: it.state, ..Pull::default() };
        let (glyph, color, _, state) = signs(&like, look);
        let sign = icon(glyph, size::ICON).key("state").color(color).label(state);
        let there = if it.repository.eq_ignore_ascii_case(own) { "" } else { &it.repository };
        let said = format!("{there}#{}", it.number);
        let said = if it.closes { format!("{} · {said}", texts.closes_this) } else { said };
        let (number, url) = (it.number, it.url.clone());
        // One of a project that is here is shown here.
        let project = app.issues.viewing.map(|it| it.0).filter(|_| there.is_empty());
        entry(format!("pull-{there}-{number}"), sign, &it.title, said, look).on_press(
            move |app: &mut App, tx: &mut Tx| match project {
                Some(project) if app.issues_of(project).source.is_none() => app.visit_pull(project, number),
                _ => drop(tx.open_url(&url)),
            },
        )
    };
    Some(section(app, (On::Issue, "pulls", true), texts.linked_pulls, look, Vec::new(), || {
        vec![col().key("lines").w_full().gap(4.0).children(detail.pulls.iter().map(line))]
    }))
}

/// Issues it is part of, that are parts of it, or that wait for one another.
fn linked(app: &App, detail: &IssueDetail, look: &Look) -> Option<El> {
    let texts = look.texts;
    let parent: Vec<IssueLink> = detail.parent.clone().into_iter().collect();
    let groups: [(&str, &[IssueLink]); 4] = [
        (texts.issue_parent, &parent),
        (texts.issue_parts, &detail.parts),
        (texts.issue_blocked_by, &detail.blocked_by),
        (texts.issue_blocking, &detail.blocking),
    ];
    if groups.iter().all(|it| it.1.is_empty()) {
        return None;
    }
    let project = app.issues.viewing.map(|it| it.0);
    let line = |why: &str, at: usize, it: &IssueLink| {
        let like = Issue { closed: it.closed, ..Issue::default() };
        let (glyph, color, state) = crate::issue_list::row::sign(&like, look);
        let sign = icon(glyph, size::ICON).key("state").color(color).label(state.to_owned());
        let called =
            if it.key.is_empty() { format!("{}#{}", it.repository, it.number) } else { it.key.clone() };
        let (number, url) = (it.number, it.url.clone());
        let here = project.filter(|_| it.repository.is_empty());
        entry(format!("{why}-{at}"), sign, &it.title, called, look).on_press(
            move |app: &mut App, tx: &mut Tx| match here {
                Some(project) => app.visit_issue(project, number),
                None if url.is_empty() => {}
                None => drop(tx.open_url(&url)),
            },
        )
    };
    let groups = groups.into_iter().filter(|it| !it.1.is_empty()).map(|(why, links)| {
        let name = small(why.to_owned(), look.theme.t.muted_foreground).key("why");
        let lines = links.iter().enumerate().map(|(at, it)| line(why, at, it));
        col().key(why.to_owned()).w_full().gap(4.0).child(name).children(lines)
    });
    Some(section(app, (On::Issue, "linked", true), texts.linked_issues, look, Vec::new(), || {
        vec![col().key("groups").w_full().gap(12.0).children(groups)]
    }))
}
