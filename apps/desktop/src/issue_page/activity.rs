//! What was said about an issue and what happened to it, and the field to say something.

use crucible_kit::Look;
use crucible_proto::{Happened, Issue, IssueDetail, IssueEvent, Remark, Time};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, KeyEvent, Tx, col, row, text};
use rune_kit::TextArea;

use super::head::{dotted, person};
use crate::app::App;
use crate::desk::panel::{line, section, small};
use crate::desk::reactions::reactions;
use crate::desk::{On, words};
use crate::overview;

const FIELD: &str = "issue-comment-field";
/// The space around the field, as below the chat.
const AROUND: f32 = 12.0;
const BELOW: f32 = 20.0;

enum Item<'a> {
    Said(&'a Remark),
    Event(&'a IssueEvent),
}

impl Item<'_> {
    fn at(&self) -> Time {
        match self {
            Self::Said(it) => it.at,
            Self::Event(it) => it.at,
        }
    }
}

pub fn activity(app: &App, issue: &Issue, detail: &IssueDetail, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let said = detail.remarks.iter().map(Item::Said);
    let mut all: Vec<Item> = said.chain(detail.events.iter().map(Item::Event)).collect();
    all.sort_by_key(Item::at);
    let count = usize::try_from(issue.comments).unwrap_or(0).max(detail.remarks.len());
    let name = if count > 0 {
        format!("{} ({count})", texts.issue_activity)
    } else {
        texts.issue_activity.to_owned()
    };
    section(app, (On::Issue, "activity", true), &name, look, Vec::new(), || {
        if all.is_empty() {
            let none = text(texts.issue_quiet).font(font::UI).color(look.theme.t.muted_foreground);
            return vec![none.key("none").wrap()];
        }
        let items = all.iter().enumerate().map(|(at, it)| match it {
            Item::Said(it) => comment(app, at, it, look, layer),
            Item::Event(it) => event(app, at, it, look),
        });
        vec![col().key("items").w_full().gap(12.0).children(items)]
    })
}

/// A word that leads to the web.
fn link(key: &str, said: String, url: String, look: &Look) -> El {
    let t = &look.theme.t;
    let words = text(said.clone()).font(font::SMALL_MEDIUM).color(t.muted_foreground);
    row()
        .key(key.to_owned())
        .h(size::TARGET)
        .min_w(size::TARGET)
        .my(-4.0)
        .center_y()
        .hover_group()
        .cursor(Cursor::Pointer)
        .role("link")
        .label(said)
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
        .radius(size::SMALL_RADIUS)
        .child(words.group_color(t.foreground))
        .on_press(move |_: &mut App, tx: &mut Tx| drop(tx.open_url(&url)))
}

fn comment(app: &App, at: usize, it: &Remark, look: &Look, layer: &mut Vec<El>) -> El {
    let when = overview::ago(it.at, app.now, look.texts);
    let when = match &it.url {
        Some(url) => link("when", when, url.clone(), look),
        None => small(when, look.theme.t.muted_foreground).key("when"),
    };
    let key = if it.id.is_empty() { at.to_string() } else { it.id.clone() };
    // The words cannot be changed here, whoever wrote them.
    let said = Remark { id: key.clone(), can_edit: false, ..it.clone() };
    let felt = reactions(app, On::Issue, it, look, layer);
    let felt = felt.map(|it| row().key("felt").w_full().child(it));
    col()
        .key(format!("comment-{key}"))
        .w_full()
        .padding(13.0)
        .gap(8.0)
        .radius(size::CONTROL_RADIUS)
        .border(1.0, line(look))
        .role("article")
        .child(dotted(vec![person(&it.author, look), when], look).key("who").min_h(16.0))
        .children(words::words(app, On::Issue, &said, look))
        .children(felt)
}

fn event(app: &App, at: usize, it: &IssueEvent, look: &Look) -> El {
    let (muted, texts) = (look.theme.t.muted_foreground, look.texts);
    let words = match it.kind {
        Happened::Closed if it.what.is_empty() => texts.event_closed,
        Happened::Closed => texts.event_closed_as,
        Happened::Reopened => texts.event_reopened,
        Happened::Labeled => texts.event_labeled,
        Happened::Unlabeled => texts.event_unlabeled,
        Happened::Assigned => texts.event_assigned,
        Happened::Unassigned => texts.event_unassigned,
        Happened::Renamed => texts.event_renamed,
        Happened::Referenced => texts.event_referenced,
    };
    let said = match (&it.url, words.split_once("{}")) {
        (Some(url), Some((before, after))) => row()
            .key("said")
            .gap(4.0)
            .center_y()
            .children((!before.is_empty()).then(|| small(before.trim_end(), muted).key("before")))
            .child(link("source", it.what.clone(), url.clone(), look))
            .children((!after.is_empty()).then(|| small(after.trim_start(), muted).key("after"))),
        _ => small(words.replacen("{}", &it.what, 1), muted).key("said").wrap().shrink(),
    };
    let when = small(overview::ago(it.at, app.now, texts), muted).key("when");
    let line = dotted(vec![person(&it.by, look), said, when], look);
    line.key(format!("event-{at}")).min_h(16.0).px(4.0)
}

/// The field for a comment, below everything.
pub fn composer(app: &App, look: &Look) -> El {
    let texts = look.texts;
    let sending = matches!(app.issues.acting, Some(crucible_proto::IssueAct::Comment { .. }));
    let can = !app.issues.comment.text.trim().is_empty() && app.issues.acting.is_none();
    let field = TextArea::new(&app.issues.comment)
        .plain()
        .label(texts.add_comment)
        .placeholder(texts.leave_comment)
        .width(None)
        .auto_grow(1, 12)
        .return_inserts_newline(true)
        .on_edit(|app: &mut App| &mut app.issues.comment)
        .on_key_preview(|app: &mut App, key: &KeyEvent, _: &mut Tx| {
            let sends = words::is_send(key);
            if sends {
                app.send_issue_comment();
            }
            sends
        })
        .build(&look.theme.kit)
        .key(FIELD);
    let said = if sending { texts.posting } else { texts.comment_send };
    let send = crate::composer::send(look, (said, &icons::ARROW_UP), can, App::send_issue_comment);
    let face = crate::composer::face(look, false)
        .key("face")
        .child(row().w_full().min_h(39.0).px(5.0).pt(3.0).child(field.grow(1.0)))
        .child(row().w_full().px(9.0).pb(9.0).justify_end().child(send));
    col().key("issue-composer").w_full().px(AROUND).pb(BELOW).child(face)
}
