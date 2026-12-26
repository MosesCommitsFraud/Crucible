//! Where the pull request stands, in one sentence below its name, with what to do about it.

use std::borrow::Cow;

use crucible_kit::{Look, Texts};
use crucible_proto::{CheckState, Checks, MergeState, Pull, PullDetail, PullState, Reviewed};
use crucible_theme::{font, icons};
use rune::{El, icon, row, text};

use super::{Stand, actions};
use crate::app::App;
use crate::pull_list::need::{Need, trouble};
use crate::pull_list::order::outcome;

/// How high it is at least, how round, and how narrow its words get before the buttons go below them.
const HIGH: f32 = 44.0;
const ROUND: f32 = 12.0;
const WORDS: f32 = 192.0;

/// What is known of it all together: its page knows more than the lists, but not always whom it waits for.
pub fn whole<'a>(app: &App, pull: &'a Pull, detail: Option<&PullDetail>) -> Cow<'a, Pull> {
    let Some(detail) = detail else { return Cow::Borrowed(pull) };
    let count = |fits: fn(Stand) -> bool| {
        let all = detail.checks.iter().filter(|it| fits(Stand::of(it)));
        u32::try_from(all.count()).unwrap_or(u32::MAX)
    };
    let mut pull = pull.clone();
    if !detail.checks.is_empty() {
        pull.checks = Checks {
            passed: count(Stand::is_done),
            failed: count(Stand::failed),
            pending: count(|it| matches!(it, Stand::Waits | Stand::Running)),
        };
    }
    let conflicts = |it: &crucible_proto::MergeBox| it.state == MergeState::Conflicts;
    pull.conflicts |= detail.merge.as_deref().is_some_and(conflicts);
    pull.mine |= !detail.me.is_empty() && detail.me.eq_ignore_ascii_case(&pull.author);
    let listed = app.pulls.viewing.and_then(|it| app.pull_list.pull(it.0, it.1));
    pull.asked |= listed.is_some_and(|it| it.asked);
    Cow::Owned(pull)
}

/// Why it needs the user if it does, else what it waits for or how it ended.
pub fn sentence(pull: &Pull, texts: &Texts) -> String {
    let of = |words: &str| words.replacen("{}", &pull.base, 1);
    let checks = outcome(pull.checks);
    let need = Need::of(pull);
    if need == Some(Need::Review) && checks == Some(CheckState::Failed) {
        return texts.stands_failing_review.to_owned();
    }
    if let Some(need) = need {
        return need.reason(pull, texts);
    }
    match pull.state {
        PullState::Merged => return of(texts.stands_merged),
        PullState::Closed => return texts.stands_closed.to_owned(),
        PullState::Open | PullState::Draft => {}
    }
    if let Some(trouble) = trouble(pull, texts) {
        return trouble;
    }
    match (checks, pull.review) {
        _ if pull.state == PullState::Draft => texts.stands_draft.to_owned(),
        (Some(CheckState::Pending), _) => texts.stands_running.to_owned(),
        (_, Some(Reviewed::Approved)) => of(texts.stands_approved),
        (_, Some(Reviewed::Needed)) => texts.stands_waiting.to_owned(),
        (Some(CheckState::Passed), None) => of(texts.ready_to_merge_into),
        _ => of(texts.stands_open),
    }
}

pub fn stands(app: &App, pull: &Pull, detail: Option<&PullDetail>, look: &Look, wide: f32) -> El {
    let t = &look.theme.t;
    let whole = whole(app, pull, detail);
    let open = matches!(pull.state, PullState::Open | PullState::Draft);
    let failing = open && outcome(whole.checks) == Some(CheckState::Failed);
    let sign = failing.then(|| icon(&icons::CIRCLE_X, 14.0).color(t.destructive).a11y_hidden());
    let said = text(sentence(&whole, look.texts)).key("said").font(font::UI_MEDIUM).color(t.foreground);
    let words = row()
        .key("words")
        .flex_basis(WORDS)
        .grow(1.0)
        .min_w(0.0)
        .gap(8.0)
        .center_y()
        .children(sign)
        .child(said.wrap().shrink());
    let calls: Vec<El> = if open { actions::calls(app, pull, detail, look, wide, true) } else { Vec::new() };
    let acts = (!calls.is_empty())
        .then(|| row().key("acts").gap(4.0).center_y().justify_end().flex_wrap().children(calls));
    row()
        .key("stands")
        .w_full()
        .min_h(HIGH)
        .pl(12.0)
        .pr(10.0)
        .py(8.0)
        .gap(12.0)
        .center_y()
        .flex_wrap()
        .radius(ROUND)
        .fill(t.foreground.alpha(if look.theme.dark { 0.08 } else { 0.06 }))
        .child(words)
        .children(acts)
}

#[cfg(test)]
mod tests {
    use crucible_kit::ENGLISH;

    use super::*;

    #[test]
    fn one_sentence_says_where_it_stands() {
        let passed = Checks { passed: 2, ..Checks::default() };
        let failed = Checks { failed: 1, ..passed };
        let pull = Pull { base: "main".into(), ..Pull::default() };
        let said = |pull: Pull| sentence(&pull, &ENGLISH);
        assert_eq!(said(pull.clone()), "Open against main");
        let approved = Pull { review: Some(Reviewed::Approved), checks: passed, ..pull.clone() };
        assert_eq!(said(approved.clone()), "Approved, ready to merge into main");
        assert_eq!(said(Pull { mine: true, ..approved.clone() }), "Ready to merge into main");
        let asked = Pull { asked: true, checks: failed, ..pull.clone() };
        assert_eq!(said(asked.clone()), "Checks are failing. Your review is requested.");
        assert_eq!(said(Pull { asked: false, ..asked }), "Checks are failing");
        assert_eq!(said(Pull { state: PullState::Merged, conflicts: true, ..approved }), "Merged into main");
        assert_eq!(said(Pull { state: PullState::Draft, ..pull }), "A draft, not ready for review yet");
    }
}
