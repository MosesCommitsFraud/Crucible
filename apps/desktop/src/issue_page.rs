//! One issue beside the list: what it says, what belongs to it, and what happened since.

mod activity;
mod head;
mod new;

use crucible_kit::Look;
use crucible_proto::{Issue, IssueDetail, IssueLink, IssuePull, Pull};
use crucible_theme::{font, size};
use rune::{Cursor, El, ScrollSpec, Tx, col, icon, row, text};

pub use head::linked_from;
pub use new::dialog;

use crate::app::App;
use crate::desk::panel::{SIDE, ghosts, section, small, unavailable};
use crate::desk::reactions::reactions;
use crate::desk::{Field, On, rail, words};
use crate::issue_list::keeper::place;
use crate::pull::signs;

const DESCRIPTION: &str = "description";

/// `wide` is how wide the page is.
pub fn page(app: &App, look: &Look, wide: f32, layer: &mut Vec<El>) -> El {
    let page = col().key("issue-page").w_full().grow(1.0).min_h(0.0);
    let detail = app.issues.detail.as_ref();
    let Some(issue) = app.viewed_issue() else {
        return match detail {
            Some(Err(failure)) => page.child(unavailable(On::Issue, failure, look)),
            _ => page.child(ghosts(look)),
        };
    };
    let known = detail.and_then(|it| it.as_ref().ok());
    let beside = rail::width(wide).filter(|_| known.is_some());
    let bar = known.filter(|it| it.can.comment).map(|_| activity::composer(app, look));
    let head = head::head(app, issue, known, beside.is_none(), look, layer);
    let body = |parts: Vec<El>| {
        let body = col().key("issue-body").w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec::default());
        body.children(parts)
    };
    let detail = match detail {
        None => return page.child(body(vec![head, ghosts(look)])),
        Some(Err(failure)) => return page.child(body(vec![head, unavailable(On::Issue, failure, look)])),
        Some(Ok(detail)) => detail,
    };
    let said = description(app, detail, look, layer);
    let talk = activity::activity(app, issue, detail, look, layer);
    let Some(wide) = beside else {
        let parts = [Some(head), Some(said), pulls(app, issue, detail, look), linked(app, detail, look)];
        let parts = parts.into_iter().flatten().chain([talk]).collect();
        return page.child(body(parts)).children(bar);
    };
    // The name stays in sight there, as beside a pull request.
    let main = std::iter::once(body(vec![said, talk])).chain(bar);
    let parts = parts(app, issue, detail, look, layer);
    page.child(head).child(rail::beside(main, wide, parts))
}

/// What stands at the right of it: how it stands, whose it is, and what belongs to it.
fn parts(app: &App, issue: &Issue, detail: &IssueDetail, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let texts = look.texts;
    let state = head::state(app, issue, Some(detail), look, layer);
    let state = row().w_full().min_h(rail::ROW).center_y().child(state);
    let mut parts = vec![rail::part("status", texts.status, None, look, vec![state])];
    parts.extend(head::given(app, issue, detail, look, layer));
    if !detail.pulls.is_empty() {
        let lines = pull_lines(app, issue, detail, true, look);
        parts.push(rail::part("pulls", texts.linked_pulls, None, look, lines));
    }
    let groups = groups(detail, look).into_iter().filter(|it| !it.2.is_empty());
    parts.extend(groups.map(|(key, why, links)| {
        let done = links.iter().filter(|it| it.closed).count();
        let count = (key == "parts").then(|| format!("{done}/{}", links.len()));
        let count = count.map(|it| small(it, look.theme.t.muted_foreground).key("count"));
        rail::part(key, why, count, look, link_lines(app, why, links, true, look))
    }));
    parts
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
            let editor = words::editor(
                app,
                On::Issue,
                &Field::Body,
                look,
                texts.edit_description,
                texts.issue_body_hint,
            );
            return [Some(editor), felt].into_iter().flatten().collect();
        }
        let said = detail.body.trim();
        let said = if said.is_empty() { format!("_{}_", texts.pull_no_description) } else { said.to_owned() };
        let said = words::body(app, On::Issue, DESCRIPTION, &said, look);
        [Some(col().w_full().min_h(24.0).child(said)), felt].into_iter().flatten().collect()
    })
}

/// Something else that belongs to it, as a line that leads there. At the right of the page it is a little lower.
fn entry(key: String, sign: El, title: &str, said: String, low: bool, look: &Look) -> El {
    let t = &look.theme.t;
    let (high, font) = if low { (rail::ROW, font::SMALL) } else { (32.0, font::UI) };
    let line = row()
        .key(key)
        .w_full()
        .min_h(high)
        .gap(8.0)
        .center_y()
        .radius(size::SMALL_ROW_RADIUS)
        .cursor(Cursor::Pointer)
        .role("link")
        .label(format!("{title}, {said}"))
        .focusable(true)
        .hover_group();
    // One at the right begins where the name above it does.
    let line = if low {
        line.focus_ring(2.0, 2.0, look.focus)
    } else {
        line.px(8.0).hover(t.foreground.alpha(0.04)).focus_ring(2.0, -2.0, look.focus)
    };
    let name = text(title.to_owned()).key("title").font(font).color(t.foreground).truncate();
    line.help(title.to_owned())
        .child(sign)
        .child(row().w(0.0).grow(1.0).child(name.shrink()))
        .child(small(said, t.muted_foreground).key("said"))
}

fn pull_lines(app: &App, issue: &Issue, detail: &IssueDetail, low: bool, look: &Look) -> Vec<El> {
    let own = place(&issue.url).1;
    let line = |it: &IssuePull| {
        let like = Pull { number: it.number, state: it.state, ..Pull::default() };
        let (glyph, color, _, state) = signs(&like, look);
        let sign = icon(glyph, size::ICON).key("state").color(color).label(state);
        let there = if it.repository.eq_ignore_ascii_case(own) { "" } else { &it.repository };
        let said = format!("{there}#{}", it.number);
        // At the right there is no room to say it.
        let closes = it.closes && !low;
        let said = if closes { format!("{} · {said}", look.texts.closes_this) } else { said };
        let (number, url) = (it.number, it.url.clone());
        // One of a project that is here is shown here.
        let project = app.issues.viewing.map(|it| it.0).filter(|_| there.is_empty());
        entry(format!("pull-{there}-{number}"), sign, &it.title, said, low, look).on_press(
            move |app: &mut App, tx: &mut Tx| match project {
                Some(project) => app.visit_pull(project, number),
                _ => drop(tx.open_url(&url)),
            },
        )
    };
    detail.pulls.iter().map(line).collect()
}

fn pulls(app: &App, issue: &Issue, detail: &IssueDetail, look: &Look) -> Option<El> {
    if detail.pulls.is_empty() {
        return None;
    }
    Some(section(app, (On::Issue, "pulls", true), look.texts.linked_pulls, look, Vec::new(), || {
        vec![col().key("lines").w_full().children(pull_lines(app, issue, detail, false, look))]
    }))
}

/// Issues it is part of, that are parts of it, or that wait for one another.
fn groups<'a>(detail: &'a IssueDetail, look: &Look) -> [(&'static str, &'static str, &'a [IssueLink]); 4] {
    let texts = look.texts;
    [
        ("parent", texts.issue_parent, detail.parent.as_slice()),
        ("parts", texts.issue_parts, &detail.parts),
        ("blocked-by", texts.issue_blocked_by, &detail.blocked_by),
        ("blocking", texts.issue_blocking, &detail.blocking),
    ]
}

fn link_lines(app: &App, why: &str, links: &[IssueLink], low: bool, look: &Look) -> Vec<El> {
    let project = app.issues.viewing.map(|it| it.0);
    let line = |(at, it): (usize, &IssueLink)| {
        let like = Issue { closed: it.closed, ..Issue::default() };
        let (glyph, color, state) = crate::issue_list::row::sign(&like, look);
        let sign = icon(glyph, size::ICON).key("state").color(color).label(state.to_owned());
        let called = format!("{}#{}", it.repository, it.number);
        let (number, url) = (it.number, it.url.clone());
        let here = project.filter(|_| it.repository.is_empty());
        entry(format!("{why}-{at}"), sign, &it.title, called, low, look).on_press(
            move |app: &mut App, tx: &mut Tx| match here {
                Some(project) => app.visit_issue(project, number),
                None if url.is_empty() => {}
                None => drop(tx.open_url(&url)),
            },
        )
    };
    links.iter().enumerate().map(line).collect()
}

fn linked(app: &App, detail: &IssueDetail, look: &Look) -> Option<El> {
    let groups: Vec<_> = groups(detail, look).into_iter().filter(|it| !it.2.is_empty()).collect();
    if groups.is_empty() {
        return None;
    }
    let groups = groups.into_iter().map(|(_, why, links)| {
        let name = small(why.to_owned(), look.theme.t.muted_foreground).key("why");
        let lines = link_lines(app, why, links, false, look);
        col().key(why.to_owned()).w_full().gap(4.0).child(name).child(col().w_full().children(lines))
    });
    Some(section(app, (On::Issue, "linked", true), look.texts.linked_issues, look, Vec::new(), || {
        vec![col().key("groups").w_full().gap(12.0).children(groups)]
    }))
}
