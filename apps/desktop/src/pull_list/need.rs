//! What a pull request needs from the user: why, in words, and the one thing to do about it from its line.

use crucible_kit::{Button, Kind, Look, Size, Texts, spinner};
use crucible_proto::{CheckState, Pull, PullState, Reviewed, Time};
use crucible_theme::font;
use rune::{Curve, Easing, El, Tx, row};

use super::order::outcome;
use super::quick::{Deed, Of};
use crate::app::App;
use crate::pulls::{SURE, TWICE};

/// How long the button takes to show, and what it covers to go.
const FADES: Curve = Curve::tween(0.1, Easing::EASE_OUT);
/// How far it is from the end of its line.
pub const END: f32 = 8.0;
/// What a button of this size has around its words.
const AROUND: f32 = 18.0;

/// In the order in which they are listed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Need {
    /// The user's own, and something is in its way.
    Fix,
    /// The user's own, and nothing is.
    Merge,
    /// Somebody else's, who waits for the user's review.
    Review,
}

impl Need {
    /// `None` if it waits for somebody or something else.
    pub fn of(pull: &Pull) -> Option<Self> {
        let draft = pull.state == PullState::Draft;
        if !draft && pull.state != PullState::Open {
            return None;
        }
        if !pull.mine {
            return (pull.asked && !draft).then_some(Self::Review);
        }
        let checks = outcome(pull.checks);
        if pull.conflicts || pull.review == Some(Reviewed::Refused) || checks == Some(CheckState::Failed) {
            return Some(Self::Fix);
        }
        let ready = match pull.review {
            Some(Reviewed::Approved) => checks != Some(CheckState::Pending),
            // Nobody has to approve of it.
            None => checks == Some(CheckState::Passed),
            Some(_) => false,
        };
        (ready && !draft).then_some(Self::Merge)
    }

    pub fn reason(self, pull: &Pull, texts: &Texts) -> String {
        match self {
            Self::Fix => trouble(pull, texts).unwrap_or_default(),
            Self::Merge => texts.ready_to_merge_into.replacen("{}", &pull.base, 1),
            Self::Review => texts.waits_on_your_review.to_owned(),
        }
    }

    /// What its button says.
    fn words(self, texts: &Texts) -> &'static str {
        match self {
            Self::Fix => texts.open_it,
            Self::Merge => texts.merge,
            Self::Review => texts.review_it,
        }
    }

    /// How wide its button is, and how wide it gets when it asks once more.
    pub fn wide(self, texts: &Texts) -> [f32; 2] {
        let wide = |it: &str| rune::text::measure(it, &[], font::SMALL_MEDIUM, None).0.ceil() + AROUND;
        let rest = wide(self.words(texts));
        [rest, if self == Self::Merge { rest.max(wide(texts.merge_sure)) } else { rest }]
    }

    /// What every line that has one of them keeps free at its end, so that what stands before it is in one column.
    pub fn room(texts: &Texts) -> f32 {
        [Self::Fix, Self::Merge, Self::Review].iter().map(|it| it.wide(texts)[0]).fold(0.0, f32::max)
    }
}

/// What is in its way, all in one sentence.
pub fn trouble(pull: &Pull, texts: &Texts) -> Option<String> {
    let refused = pull.review == Some(Reviewed::Refused);
    let failing = outcome(pull.checks) == Some(CheckState::Failed);
    let said = match (refused, pull.conflicts, failing) {
        (true, true, true) => texts.trouble_all,
        (true, true, false) => texts.trouble_refused_conflicts,
        (true, false, true) => texts.trouble_refused_failing,
        (true, false, false) => texts.review_refused,
        (false, true, true) => texts.trouble_conflicts_failing,
        (false, true, false) => texts.trouble_conflicts,
        (false, false, true) => texts.trouble_failing,
        (false, false, false) => return None,
    };
    Some(said.replacen("{}", &pull.base, 1))
}

/// Shows while the pointer or the keyboard is on the line, and goes again after.
fn shows(it: El, rest: f32, over: f32) -> El {
    it.group_opacity(rest, over).group_motion(FADES, FADES)
}

/// What the button of a line lies on, which makes room for it.
pub struct Cover {
    /// From the end of what stands in the line.
    wide: f32,
    /// It is there without the pointer.
    stays: bool,
}

impl Cover {
    pub fn new(app: &App, need: Need, of: Of, texts: &Texts) -> Self {
        let stays = app.sure_to_merge(of) || app.pull_list.quick.merges(of);
        Self { wide: need.wide(texts)[usize::from(stays)], stays }
    }

    /// How wide what stands before the end has to be for the title to end before the button.
    pub fn wide(&self) -> f32 {
        self.wide
    }

    /// `far` is how far from the end the part begins.
    pub fn over(&self, it: El, far: f32) -> El {
        match self {
            _ if far >= self.wide => it,
            Self { stays: true, .. } => it.opacity(0.0),
            _ => shows(it, 1.0, 0.0),
        }
    }
}

/// The one thing to do, at the end of the line. It lies over what stands there, so that nothing moves.
pub fn button(app: &App, need: Need, of: Of, look: &Look) -> Option<El> {
    let (texts, quick) = (look.texts, &app.pull_list.quick);
    let merges = need == Need::Merge && quick.merges(of);
    // What can be done with every line is in its place.
    if quick.held || quick.sweeps(of) || (quick.does(of) && !merges) {
        return None;
    }
    let sure = app.sure_to_merge(of);
    let words = if sure { texts.merge_sure } else { need.words(texts) };
    let said = format!("{words} #{}", of.1);
    let kind = if need == Need::Merge { Kind::Main } else { Kind::Outline };
    let button = Button::new(words).said(&said).kind(kind).size(Size::Xs).enabled(!merges);
    let button =
        if merges { button.before(spinner(look, 12.0, look.theme.t.primary_foreground)) } else { button };
    let button = button.build(look, move |app: &mut App, tx: &mut Tx| match need {
        Need::Merge => app.merge_from_line(of, tx),
        Need::Fix | Need::Review => app.visit_pull(of.0, of.1),
    });
    let place = row().key("need").pin(None, Some(6.0), Some(END), None).child(button.key("do"));
    Some(if merges || sure { place } else { shows(place, 0.0, 1.0) })
}

/// The button that merges it, where it always stands. It asks once more, as the one in a line does.
pub fn merge(app: &App, of: Of, look: &Look) -> El {
    let (texts, merges) = (look.texts, app.pull_list.quick.merges(of));
    let words = if app.sure_to_merge(of) { texts.merge_sure } else { texts.merge };
    let said = format!("{words} #{}", of.1);
    let button = Button::new(words).said(&said).kind(Kind::Main).size(Size::Xs);
    let button = button.enabled(!app.pull_list.quick.does(of));
    let button =
        if merges { button.before(spinner(look, 12.0, look.theme.t.primary_foreground)) } else { button };
    button.build(look, move |app: &mut App, tx: &mut Tx| app.merge_from_line(of, tx))
}

/// The one that is merged with a second press, and when the first was.
pub type Sure = Option<(Of, Time)>;

impl App {
    fn sure_to_merge(&self, of: Of) -> bool {
        let sure = self.pull_list.quick.sure;
        sure.is_some_and(|(it, at)| it == of && (self.clock)().saturating_sub(at) < SURE)
    }

    fn merge_from_line(&mut self, of: Of, tx: &mut Tx) {
        if self.sure_to_merge(of) {
            if self.pull_list.quick.sure.is_some_and(|(_, at)| (self.clock)().saturating_sub(at) < TWICE) {
                return;
            }
            self.pull_list.quick.sure = None;
            self.do_quickly(of, Deed::Merge);
        } else {
            self.pull_list.quick.sure = Some((of, (self.clock)()));
            tx.wake_after(std::time::Duration::from_millis(SURE));
        }
    }
}

#[cfg(test)]
mod tests {
    use crucible_kit::ENGLISH;
    use crucible_proto::Checks;

    use super::*;

    #[test]
    fn only_what_waits_for_the_user_needs_them() {
        let passed = Checks { passed: 1, ..Checks::default() };
        let mine = Pull { mine: true, base: "main".into(), checks: passed, ..Pull::default() };
        let failed = Checks { failed: 1, ..passed };
        let approved = Pull { review: Some(Reviewed::Approved), ..mine.clone() };
        assert_eq!(Need::of(&mine), Some(Need::Merge), "nobody has to approve of it");
        assert_eq!(Need::of(&Pull { checks: Checks::default(), ..mine.clone() }), None);
        assert_eq!(Need::of(&Pull { review: Some(Reviewed::Needed), ..mine.clone() }), None);
        assert_eq!(Need::of(&approved), Some(Need::Merge));
        let running = Checks { pending: 1, ..passed };
        assert_eq!(Need::of(&Pull { checks: running, ..approved.clone() }), None);
        assert_eq!(Need::of(&Pull { state: PullState::Draft, ..approved.clone() }), None);
        assert_eq!(Need::of(&Pull { state: PullState::Merged, conflicts: true, ..approved.clone() }), None);
        assert_eq!(
            Need::of(&Pull { state: PullState::Draft, conflicts: true, ..mine.clone() }),
            Some(Need::Fix)
        );
        let asked = Pull { asked: true, checks: failed, ..Pull::default() };
        assert_eq!(Need::of(&asked), Some(Need::Review));
        assert_eq!(Need::of(&Pull { asked: false, ..asked }), None);

        let all = Pull { conflicts: true, checks: failed, review: Some(Reviewed::Refused), ..mine };
        let said = Need::Fix.reason(&all, &ENGLISH);
        assert_eq!(said, "Changes requested, conflicts with main, and failing checks");
        assert_eq!(Need::Merge.reason(&approved, &ENGLISH), "Ready to merge into main");
    }
}
