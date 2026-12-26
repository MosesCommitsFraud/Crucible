//! The fields for a comment and for a review: behind a round button in the corner, or below what was said.

use crucible_kit::{Button, KeepsFocus, Kind, Look, Segments, Size};
use crucible_proto::{Pull, PullAct, PullDetail, PullState, Verdict};
use crucible_theme::{font, icons};
use rune::{Color, El, Icon, KeyEvent, TextEdit, TextStyle, Tx, col, icon, row, spacer, text};
use rune_kit::{Menu, MenuItem, Placement, Popover, TextArea};

use super::{actions, small};
use crate::app::App;
use crate::desk::talk::dock;
use crate::desk::words;
use crate::pulls::{Armed, PullTab};
use crate::views::GAP;

/// The one over a button, which is the only one for a review.
pub const FIELD: &str = "pull-composer-field";
/// The one for a comment below what was said.
const BAR: &str = "pull-comment-field";
const SIDE: f32 = 32.0;

fn verdicts(pull: &Pull) -> &'static [Verdict] {
    // Nobody decides about what they wrote themselves.
    if pull.mine {
        &[Verdict::Comment]
    } else {
        &[Verdict::Comment, Verdict::Approve, Verdict::RequestChanges]
    }
}

fn about(it: Verdict, look: &Look) -> (&'static Icon, &'static str) {
    match it {
        Verdict::Comment => (&icons::MESSAGE_SQUARE, look.texts.review_comment),
        Verdict::Approve => (&icons::CHECK, look.texts.review_approve),
        Verdict::RequestChanges => (&icons::CIRCLE_X, look.texts.review_request_changes),
    }
}

/// Whether the field for a comment stands below what was said, instead of behind the button in the corner.
pub fn is_docked(app: &App) -> bool {
    app.pulls.tab == PullTab::Summary && app.pulls.known().is_some_and(|it| it.can.comment)
}

/// Where the comment is written.
pub fn comment_field(app: &App) -> &'static str {
    if is_docked(app) { BAR } else { FIELD }
}

/// How many comments on lines wait, and whether a review was begun.
fn begun(app: &App) -> (usize, bool) {
    let pending = app.pulls.files.comments().len();
    (pending, pending > 0 || !app.pulls.summary.text.trim().is_empty())
}

pub fn compose(
    app: &App,
    pull: &Pull,
    detail: &PullDetail,
    look: &Look,
    at: [f32; 2],
    layer: &mut Vec<El>,
) -> El {
    let texts = look.texts;
    let (pending, begun) = begun(app);
    let can_comment = detail.can.comment;
    let open = app.pulls.composing;
    let said = match pending {
        0 if begun || !can_comment => texts.review_pull.to_owned(),
        0 => texts.comment_pull.to_owned(),
        _ => (texts.review_pull_pending)(pending),
    };
    let button = Button::sign(&icons::MESSAGE_SQUARE, &said)
        .kind(Kind::Glass)
        .size(Size::Usual)
        .round()
        .sign_size(16.0)
        .on(open);
    let button = button.build(look, move |app: &mut App, tx: &mut Tx| {
        (app.pulls.composing, app.pulls.reviews) = (!open, begun || !can_comment);
        tx.focus_when_shown(FIELD, false);
    });
    let count = (pending > 0).then(|| {
        let count = text(pending.to_string()).font(font::even(TextStyle::new(10.0, 600.0).lh(14.0)));
        let count = row().h(14.0).min_w(14.0).px(4.0).center().radius(7.0).child(count.color(Color::WHITE));
        count.key("count").absolute(SIDE - 10.0, -4.0).fill(look.theme.t.info).a11y_hidden()
    });
    let trigger = row().size(SIDE, SIDE).child(button.key("open")).children(count);
    let [wide, high] = at;
    let place = row().key("compose").absolute(wide - 15.0 - SIDE, high - 12.0 - SIDE);
    place.child(composer(app, pull, detail, trigger, (open, can_comment), look, layer))
}

/// The field over `trigger`, which changes between a comment and a review if `both`.
fn composer(
    app: &App,
    pull: &Pull,
    detail: &PullDetail,
    trigger: El,
    (open, both): (bool, bool),
    look: &Look,
    layer: &mut Vec<El>,
) -> El {
    let mut popover = Popover::new("pull-composer")
        .trigger(trigger)
        .label(look.texts.pull_composer)
        .open(open)
        .on_close(|app: &mut App| app.pulls.composing = false)
        .close_on_escape(true)
        .placement(Placement::TopEnd)
        .width(384.0)
        .padding(16.0);
    if open {
        let (pending, reviews) = (begun(app).0, app.pulls.reviews || !both);
        let form = if reviews {
            review(app, pull, pending, look, layer)
        } else {
            let words = &app.pulls.comment;
            let field = field(words, FIELD, (look.texts.comment_pull, look.texts.leave_comment), look);
            let (ending, send) = (ending(app, pull, detail, look), send(app, look));
            let acts = row().key("acts").w_full().gap(8.0).justify_end().center_y();
            let acts = acts.children(ending).child(send);
            col().key("comment").w_full().gap(8.0).child(words::frame(look, field)).child(acts)
        };
        let body = col().key("composer").w_full().gap(12.0);
        popover = popover.child(body.child(head(both, reviews, pending, look)).child(form));
    }
    popover.build(&look.theme.kit, layer)
}

/// The field for a comment below what was said. It is one line until something is written there.
pub fn bar(app: &App, pull: &Pull, detail: &PullDetail, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let words = &app.pulls.comment;
    let written = !words.text.trim().is_empty();
    let unfolded = written || words.focused || (app.pulls.composing && !app.pulls.reviews);
    let field = field(words, BAR, (texts.comment_pull, texts.leave_comment), look);

    let (pending, _) = begun(app);
    let open = app.pulls.composing && app.pulls.reviews;
    let named = match pending {
        0 => texts.review_name.to_owned(),
        _ => texts.review_of.replacen("{}", &pending.to_string(), 1),
    };
    let button = Button::new(&named).kind(Kind::GhostMuted).size(Size::Xs).on(open);
    let button = button.build(look, move |app: &mut App, tx: &mut Tx| {
        (app.pulls.composing, app.pulls.reviews) = (!open, true);
        tx.focus_when_shown(FIELD, false);
    });
    let review = composer(app, pull, detail, button.key("open").keeps_focus(), (open, false), look, layer);
    let posting = matches!(app.pulls.acting, Some(PullAct::Comment { .. }));
    let said = if posting { texts.posting } else { texts.comment_send };
    let can = written && app.pulls.acting.is_none();
    let send = crate::composer::send(
        look,
        crucible_theme::size::SEND,
        (said, &icons::ARROW_UP),
        can,
        App::send_pull_comment,
    );
    let ending = if written { ending(app, pull, detail, look) } else { None };
    let acts = row().children(ending).child(review).child(send);
    dock("compose", field, acts, unfolded, look)
}

fn head(can_comment: bool, reviews: bool, pending: usize, look: &Look) -> El {
    let texts = look.texts;
    let review = if pending > 0 {
        texts.review_of.replacen("{}", &pending.to_string(), 1)
    } else {
        texts.review_name.to_owned()
    };
    let names = [texts.comment_name, review.as_str()];
    let modes = if can_comment {
        Segments::new("composer-mode", texts.composer_mode, &names, Some(usize::from(reviews))).build(
            look,
            |app: &mut App, at, tx: &mut Tx| {
                app.pulls.reviews = at == 1;
                tx.focus_when_shown(FIELD, false);
            },
        )
    } else {
        text(texts.review_pull).font(font::UI_MEDIUM).color(look.theme.t.foreground).role("heading")
    };
    let sign = |glyph, said| Button::sign(glyph, said).kind(Kind::Ghost).size(Size::Xs).sign_size(14.0);
    let discard = (reviews && pending > 0).then(|| {
        let discard = sign(&icons::TRASH_2, texts.discard_comments);
        discard.build(look, |app: &mut App| app.pulls.files.set_comments(Vec::new())).key("discard")
    });
    let close =
        sign(&icons::X, texts.close_composer).build(look, |app: &mut App| app.pulls.composing = false);
    let signs = row().key("signs").gap(4.0).center_y().children(discard).child(close.key("close"));
    row().key("head").w_full().gap(8.0).center_y().child(modes.key("modes")).child(spacer()).child(signs)
}

/// The field for a comment.
fn field(words: &TextEdit, key: &'static str, (label, example): (&str, &str), look: &Look) -> El {
    let lines = if key == BAR { 1 } else { 3 };
    area(words, (label, example), lines, App::pull_comment, App::send_pull_comment, look).key(key)
}

fn area(
    words: &TextEdit,
    (label, example): (&str, &str),
    lines: usize,
    edit: fn(&mut App) -> &mut TextEdit,
    send: fn(&mut App),
    look: &Look,
) -> El {
    TextArea::new(words)
        .plain()
        .label(label)
        .placeholder(example)
        .width(None)
        .auto_grow(lines, 12)
        .return_inserts_newline(true)
        .on_edit(edit)
        .on_key_preview(move |app: &mut App, key: &KeyEvent, _: &mut Tx| {
            if app.completing_key(key) {
                return true;
            }
            let sends = words::is_send(key);
            if sends {
                send(app);
            }
            sends
        })
        .build(&look.theme.kit)
}

/// Closes it with what was written, or opens it again.
fn ending(app: &App, pull: &Pull, detail: &PullDetail, look: &Look) -> Option<El> {
    let texts = look.texts;
    let docked = is_docked(app);
    let can = !app.pulls.comment.text.trim().is_empty() && app.pulls.acting.is_none();
    let button = |said: &'static str, glyph, kind| {
        // Below what was said it is as quiet as the button beside it.
        let kind = if docked { Kind::GhostMuted } else { kind };
        Button::new(said).glyph(glyph).sign_size(14.0).kind(kind).size(Size::Xs).enabled(can)
    };
    let acting = app.pulls.acting.as_ref();
    let open = matches!(pull.state, PullState::Open | PullState::Draft);
    let ending = if open && detail.can.close {
        let said = match acting {
            Some(PullAct::Close { .. }) => texts.closing,
            _ if app.pull_armed(Armed::CloseSaying) => texts.close_sure,
            _ => texts.close_saying,
        };
        let close = button(said, &icons::GIT_PULL_REQUEST_CLOSED, Kind::DestructiveOutline);
        close.build(look, |app: &mut App, tx: &mut Tx| {
            if app.arm_pull(Armed::CloseSaying, tx) {
                let body = app.pulls.comment.text.trim().to_owned();
                app.act_on_pull(PullAct::Close { body });
            }
        })
    } else if pull.state == PullState::Closed && detail.can.reopen {
        let reopening = matches!(acting, Some(PullAct::Reopen { .. }));
        let said = if reopening { texts.reopening } else { texts.reopen_saying };
        let reopen = button(said, &icons::GIT_PULL_REQUEST_ARROW, Kind::Outline);
        reopen.build(look, |app: &mut App| {
            let body = app.pulls.comment.text.trim().to_owned();
            app.act_on_pull(PullAct::Reopen { body });
        })
    } else {
        return None;
    };
    Some(ending.key("ending"))
}

fn send(app: &App, look: &Look) -> El {
    let posting = matches!(app.pulls.acting, Some(PullAct::Comment { .. }));
    let said = if posting { look.texts.posting } else { look.texts.comment_send };
    let can = !app.pulls.comment.text.trim().is_empty() && app.pulls.acting.is_none();
    let send = Button::new(said).glyph(&icons::SEND).sign_size(14.0).kind(Kind::Outline).size(Size::Xs);
    send.enabled(can).build(look, App::send_pull_comment).key("send")
}

fn review(app: &App, pull: &Pull, pending: usize, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let verdict = app.pulls.verdict;
    let optional = pending > 0 || verdict == Verdict::Approve;
    let example = if optional { texts.review_optional } else { texts.review_wanted };
    let words = &app.pulls.summary;
    let field = area(words, (texts.review_summary, example), 3, App::pull_summary, App::send_review, look);
    let field = words::frame(look, field.key(FIELD));
    let offered = verdicts(pull);
    let kinds = (offered.len() > 1).then(|| {
        let (glyph, name) = about(verdict, look);
        let state = &app.pulls.menus[actions::VERDICTS];
        let face = Button::new(name)
            .glyph(glyph)
            .sign_size(12.0)
            .after(&icons::CHEVRONS_UP_DOWN)
            .kind(Kind::Outline)
            .size(Size::Xs)
            .enabled(app.pulls.sent.is_none())
            .on(state.is_open())
            .face(look);
        let menu = Menu::new("pull-verdict")
            .label(texts.review_kind)
            .trigger(face)
            .gutter(GAP)
            .placement(Placement::TopEnd)
            .open_state(state, |app: &mut App| &mut app.pulls.menus[actions::VERDICTS]);
        let menu = offered.iter().fold(menu, |menu, it| {
            let (it, (glyph, name)) = (*it, about(*it, look));
            let sign = icon(glyph, 12.0).color(look.theme.t.muted_foreground).a11y_hidden();
            let item = MenuItem::new(name).key(format!("{it:?}")).lead(sign).radio(it == verdict);
            menu.item(item.on_select(move |app: &mut App| app.pulls.verdict = it))
        });
        menu.build(&look.theme.kit, layer)
    });
    let agent = (pending > 0).then(|| {
        let texts = look.texts;
        let agent = Button::new(texts.review_to_agent).kind(Kind::Ghost).size(Size::Xs);
        agent.build(look, move |app: &mut App| app.pull_comments_to_agent(texts)).key("agent")
    });
    let said = if app.pulls.sent.is_some() { texts.review_sending } else { texts.review_send };
    let send = Button::new(said).kind(Kind::Main).size(Size::Xs).enabled(app.can_send_review());
    let send = send.build(look, App::send_review).key("send");
    let ends = row().key("ends").grow(1.0).gap(8.0).justify_end().children(kinds).child(send);
    let acts = row().key("acts").w_full().gap(8.0).center_y().flex_wrap().children(agent).child(ends);
    let own = pull.mine.then(|| small(texts.review_own, look.theme.t.muted_foreground).wrap().key("own"));
    col().key("review").w_full().gap(8.0).child(field).children(own).child(acts)
}
