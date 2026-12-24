//! Approving a pull request without writing a review.

use crucible_kit::{Button, Kind, Look, Size};
use crucible_proto::{Pull, PullDetail, PullState, Verdict};
use crucible_theme::{font, icons, size};
use rune::{El, Tx, icon, row, text};

use super::people::approved_by_user;
use crate::app::App;
use crate::pulls::Armed;

/// An approval that was sent from here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Approval {
    #[default]
    None,
    Sending,
    /// It arrived, but what is known of the pull request is from before that.
    Given,
}

/// Whether the user has said yes to it already.
pub fn has_approved(app: &App, detail: &PullDetail) -> bool {
    app.pulls.approval == Approval::Given || approved_by_user(detail)
}

/// `calls` says that nothing else in the row asks for attention.
pub fn approve(
    app: &App,
    pull: &Pull,
    detail: &PullDetail,
    calls: bool,
    words: bool,
    look: &Look,
) -> Option<El> {
    let texts = look.texts;
    let other = !detail.me.is_empty() && !detail.me.eq_ignore_ascii_case(&pull.author);
    if pull.state != PullState::Open || !other || !detail.can.comment {
        return None;
    }
    let note = |said: &str| {
        let advises = detail.can.only_advises;
        if advises { format!("{said}\n{}", texts.approval_only_advises) } else { said.to_owned() }
    };
    let kind = if calls && !detail.can.only_advises { Kind::Main } else { Kind::Outline };
    // A review that was begun is finished where it is written, so that nothing of it is left behind.
    if !app.pulls.files.comments().is_empty() || !app.pulls.summary.text.trim().is_empty() {
        let said = texts.finish_review;
        let glyph = &icons::MESSAGE_SQUARE;
        let button =
            if words { Button::new(said).glyph(glyph).sign_size(14.0) } else { Button::sign(glyph, said) };
        let button = button.size(Size::Xs).kind(kind).help(said);
        let button = button.build(look, |app: &mut App| {
            (app.pulls.composing, app.pulls.reviews) = (true, true);
        });
        return Some(button.key("approve"));
    }
    if has_approved(app, detail) {
        let said = texts.you_approved;
        let t = &look.theme.t;
        let shown = row()
            .key("approve")
            .h(24.0)
            .min_w(24.0)
            .px(8.0)
            .gap(4.0)
            .center()
            .radius(size::CONTROL_RADIUS)
            .fill(if look.theme.dark { t.input.alpha(t.input.a * 0.32) } else { t.background })
            .border(1.0, t.input)
            .role("img")
            .label(said)
            .help(note(said))
            .child(icon(&icons::CHECK, 14.0).color(t.foreground).a11y_hidden())
            .children(words.then(|| text(said).font(font::SMALL_MEDIUM).color(t.foreground)));
        return Some(shown);
    }
    let sending = app.pulls.approval == Approval::Sending;
    let sure = app.pull_armed(Armed::Approve);
    let said = match (sending, sure) {
        (true, _) => texts.approving,
        (_, true) => texts.approve_sure,
        _ => texts.review_approve,
    };
    let button = if words || sending || sure {
        Button::new(said).glyph(&icons::CHECK).sign_size(14.0)
    } else {
        Button::sign(&icons::CHECK, said)
    };
    let help = note(said);
    let button = button.size(Size::Xs).kind(kind).enabled(!sending).help(&help);
    let button = button.build(look, |app: &mut App, tx: &mut Tx| {
        if app.arm_pull(Armed::Approve, tx) {
            app.approve_pull();
        }
    });
    Some(button.key("approve"))
}

impl App {
    /// Says of the newest commit in sight that it may be merged, and nothing else.
    pub fn approve_pull(&mut self) {
        let (Some((project, number)), Some(head), Some(link)) =
            (self.pulls.viewing, self.seen_head(), &self.link)
        else {
            return;
        };
        link.review_pull(project, number, head, Verdict::Approve, String::new(), Vec::new());
        self.pulls.approval = Approval::Sending;
    }
}
