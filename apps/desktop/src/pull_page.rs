//! One pull request beside the list: who wrote it, what it says, how its checks went and what it changes.

mod actions;
mod activity;
pub mod approve;
mod artifacts;
pub mod asks;
mod checks;
mod code;
pub mod compose;
mod guide;
mod head;
pub mod inline;
mod log;
mod people;
mod rail;
pub mod remarks;
pub mod stands;
mod summary;
mod timeline;

#[cfg(debug_assertions)]
pub use actions::MORE;
use crucible_kit::{Button, Kind, Look, Segments, Size};
use crucible_proto::{Check, CheckEnd, CheckState, Pull, PullAct, PullDetail};
use crucible_theme::{font, icons, size};
use rune::{Color, Cursor, El, Tx, col, icon, row, spacer};

use crate::app::App;
use crate::desk::On;
use crate::desk::panel::{SIDE, ghosts, line, quiet, small, unavailable, who};
use crate::pull_list::row::{good, shade, waits};
use crate::pulls::{Armed, PullTab, is_job};

/// The colour of added lines.
fn grown(look: &Look) -> Color {
    if look.theme.dark { look.theme.diff_dots.0 } else { look.theme.added }
}

pub fn page(app: &App, look: &Look, [wide, high]: [f32; 2], layer: &mut Vec<El>) -> El {
    app.pulls.roomy.set(crate::desk::rail::width(wide).is_some());
    let page = col().key("pull-page").w_full().grow(1.0).min_h(0.0);
    let detail = app.pulls.detail.as_ref();
    let known = detail.and_then(|it| it.as_ref().ok());
    let Some(pull) = app.viewed_pull() else {
        return match detail {
            Some(Err(failure)) => page.child(unavailable(On::Pull, failure, look)),
            _ => page.child(ghosts(look)),
        };
    };
    let body = match (app.pulls.tab, detail) {
        (PullTab::Code, _) => code::code(app, look, layer),
        (PullTab::Guide, _) => guide::guide(app, pull, look, wide),
        (_, None) => ghosts(look),
        (_, Some(Err(failure))) => unavailable(On::Pull, failure, look),
        (PullTab::Summary, Some(Ok(detail))) => summary::summary(app, pull, detail, look, wide, layer),
        (PullTab::Timeline, Some(Ok(detail))) => timeline::timeline(app, pull, detail, look, layer),
        (PullTab::Checks, Some(Ok(detail))) => checks::checks(app, pull, detail, look),
        (PullTab::Artifacts, Some(Ok(_))) => artifacts::artifacts(app, pull, look),
    };
    let compose = known
        .filter(|_| !compose::is_docked(app))
        .map(|it| compose::compose(app, pull, it, look, [wide, high], layer));
    crate::suggest::popup::popup(app, look, layer);
    page.child(head::head(app, pull, known, look, wide, layer))
        .children(code::moved(app, pull, look))
        .child(tabs(app, pull, known, look, wide))
        .child(body)
        .children(compose)
}

fn tabs(app: &App, pull: &Pull, detail: Option<&PullDetail>, look: &Look, wide: f32) -> El {
    let texts = look.texts;
    let mut all = PullTab::ALL.to_vec();
    all.retain(|it| match it {
        PullTab::Guide => app.guides_on(),
        PullTab::Artifacts => detail.is_some_and(|it| it.can.artifacts),
        _ => true,
    });
    let name = |it: &PullTab| match it {
        PullTab::Summary => texts.pull_summary,
        PullTab::Timeline => texts.pull_timeline,
        PullTab::Code => texts.pull_code,
        PullTab::Guide => texts.pull_guide,
        PullTab::Checks => texts.checks,
        PullTab::Artifacts => texts.pull_artifacts,
    };
    let names: Vec<&str> = all.iter().map(name).collect();
    let at = all.iter().position(|it| *it == app.pulls.tab);
    let tabs = Segments::new("pull-tab", texts.pull_tabs, &names, at)
        .quiet()
        .build(look, move |app: &mut App, at, _: &mut Tx| app.show_pull_tab(all[at]));
    let tab = |it: &&str| rune::text::measure(it, &[], font::SMALL_MEDIUM, None).0 + 22.0;
    let room = wide - 2.0 * SIDE - 8.0 - names.iter().map(tab).sum::<f32>();
    let beside = match (app.pulls.tab, detail) {
        (PullTab::Summary, Some(detail)) if detail.can.allow_runs => Some(allow_runs(app, look, room)),
        (PullTab::Summary, Some(detail)) if wide >= 480.0 && !summary::has_rail(app, wide) => {
            Some(standing(&detail.checks, look))
        }
        (PullTab::Timeline, Some(detail)) => Some(timeline::counts(app, pull, detail, look, room)),
        _ => None,
    };
    row()
        .key("tabs")
        .w_full()
        .h(40.0)
        .px(SIDE)
        .pb(12.0)
        .gap(8.0)
        .center_y()
        .child(tabs)
        .child(spacer())
        .children(beside)
}

/// Lets the checks begin that wait for somebody of the repository, once the user is sure.
fn allow_runs(app: &App, look: &Look, room: f32) -> El {
    let texts = look.texts;
    let words = match &app.pulls.acting {
        Some(PullAct::AllowRuns) => texts.allowing_runs,
        _ if app.pull_armed(Armed::Runs) => texts.allow_runs_sure,
        _ => texts.allow_runs,
    };
    let wide = rune::text::measure(words, &[], font::SMALL_MEDIUM, None).0 + 48.0;
    let button =
        if room < wide { Button::sign(&icons::PLAY, words) } else { Button::new(words).glyph(&icons::PLAY) };
    let button = button.sign_size(14.0).kind(Kind::WarningOutline);
    let button = button.size(Size::Xs).enabled(app.pulls.acting.is_none());
    let press = |app: &mut App, tx: &mut Tx| {
        if app.arm_pull(Armed::Runs, tx) {
            app.act_on_pull(PullAct::AllowRuns);
        }
    };
    button.build(look, press).key("allow-runs")
}

/// How the checks went all together, as a way to them.
fn standing(checks: &[Check], look: &Look) -> El {
    let muted = look.theme.t.muted_foreground;
    let said = describe(checks, look);
    let worst = checks.iter().map(Stand::of).min_by_key(|it| it.rank());
    let sign = worst.map(|it| it.sign(look).key("sign"));
    row()
        .key("standing")
        .h(size::TARGET)
        .gap(6.0)
        .center_y()
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{}: {said}", look.texts.checks))
        .focusable(true)
        .focus_ring(2.0, 0.0, look.focus)
        .radius(size::SMALL_RADIUS)
        .children(sign)
        .child(small(said, muted).truncate().shrink())
        .shrink()
        .min_w(size::TARGET)
        .on_press(|app: &mut App| app.show_pull_tab(PullTab::Checks))
}

/// How a check stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stand {
    Failed,
    Cancelled,
    Waits,
    Running,
    Passed,
    Skipped,
    Neutral,
}

impl Stand {
    pub fn of(check: &Check) -> Self {
        match (check.exact, check.state) {
            (Some(CheckEnd::Skipped), _) => Self::Skipped,
            (Some(CheckEnd::Cancelled), _) => Self::Cancelled,
            (Some(CheckEnd::Neutral), _) => Self::Neutral,
            (Some(CheckEnd::Waits), _) => Self::Waits,
            (None, CheckState::Failed) => Self::Failed,
            (None, CheckState::Pending) => Self::Running,
            (None, CheckState::Passed) => Self::Passed,
        }
    }

    fn failed(self) -> bool {
        matches!(self, Self::Failed | Self::Cancelled)
    }

    pub fn is_done(self) -> bool {
        matches!(self, Self::Passed | Self::Skipped | Self::Neutral)
    }

    /// What needs somebody comes first.
    fn rank(self) -> usize {
        match self {
            Self::Failed | Self::Cancelled => 0,
            Self::Waits => 1,
            Self::Running => 2,
            Self::Passed | Self::Skipped | Self::Neutral => 3,
        }
    }

    pub fn words(self, look: &Look) -> &'static str {
        let texts = look.texts;
        match self {
            Self::Failed => texts.check_is_failed,
            Self::Cancelled => texts.cancelled,
            Self::Waits => texts.check_is_waiting,
            Self::Running => texts.check_is_running,
            Self::Passed => texts.check_is_passed,
            Self::Skipped => texts.check_is_skipped,
            Self::Neutral => texts.check_is_neutral,
        }
    }

    pub fn sign(self, look: &Look) -> El {
        let t = &look.theme.t;
        let faint = t.muted_foreground.alpha(t.muted_foreground.a * 0.7);
        let (glyph, color) = match self {
            Self::Failed => (&icons::CIRCLE_X, t.destructive),
            Self::Cancelled => (&icons::OCTAGON_X, faint),
            Self::Waits => (&icons::CIRCLE_DOT, waits(look)),
            Self::Running => {
                let color = shade(look, (0xfe_9a_00, 1.0), (0xfe_9a_00, 1.0));
                return crucible_kit::spinner(look, 14.0, color).a11y_hidden();
            }
            Self::Passed => (&icons::CIRCLE_CHECK, good(look)),
            Self::Skipped => (&icons::CIRCLE_SLASH, faint),
            Self::Neutral => (&icons::CIRCLE_DASHED, faint),
        };
        icon(glyph, 14.0).color(color).a11y_hidden()
    }
}

/// Those that need somebody first.
pub fn ordered(checks: &[Check]) -> Vec<&Check> {
    let mut all: Vec<&Check> = checks.iter().collect();
    all.sort_by_key(|it| Stand::of(it).rank());
    all
}

/// The check that is looked at: the one the user chose, or else the first that failed.
pub fn chosen_check(app: &App) -> Option<&Check> {
    let all = ordered(&app.pulls.known()?.checks);
    let chosen = all.iter().find(|it| Some(&it.name) == app.pulls.check.as_ref());
    chosen.or_else(|| all.iter().find(|it| Stand::of(it).failed())).copied()
}

/// Whether there is a log to read already.
pub fn has_log(check: &Check) -> bool {
    check.url.as_deref().is_some_and(is_job) && !matches!(Stand::of(check), Stand::Running | Stand::Waits)
}

/// How the checks went, in a few words.
pub fn describe(checks: &[Check], look: &Look) -> String {
    let texts = look.texts;
    let of = |words: &str, some: usize| {
        words.replacen("{}", &some.to_string(), 1).replacen("{}", &checks.len().to_string(), 1)
    };
    let count = |fits: fn(Stand) -> bool| checks.iter().filter(|it| fits(Stand::of(it))).count();
    let (failed, running) = (count(Stand::failed), count(|it| it == Stand::Running));
    let (waiting, passed) = (count(|it| it == Stand::Waits), count(|it| it == Stand::Passed));
    let mut parts = Vec::new();
    if running > 0 {
        parts.push(of(texts.checks_of_running, running));
    }
    if waiting > 0 {
        parts.push(of(texts.checks_of_waiting, waiting));
    }
    if failed > 0 {
        parts.push(of(
            if parts.is_empty() { texts.checks_of_failing } else { texts.checks_also_failed },
            failed,
        ));
    }
    if !parts.is_empty() {
        return parts.join(" · ");
    }
    if checks.is_empty() {
        texts.checks_none.to_owned()
    } else if passed == checks.len() {
        texts.checks_all_passed.to_owned()
    } else {
        of(texts.checks_of_passing, passed)
    }
}

/// What the page of a pull request scrolls in.
fn scrolls(key: &str, parts: impl IntoIterator<Item = El>) -> El {
    col()
        .key(key.to_owned())
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(rune::ScrollSpec::default())
        .on_scroll_offset_state(|app: &mut App, at: rune::ScrollPos, _: &mut Tx| {
            app.scrolled_pull(at.offset[1], at.max[1]);
        })
        .children(parts)
}

/// The words to open something where the pull request is.
fn open_on(url: &str, look: &Look) -> String {
    let of = |part: &str| url.contains(part);
    let host = if of("/-/merge_requests/") {
        "GitLab"
    } else if of("/pullrequest/") {
        "Azure DevOps"
    } else {
        "GitHub"
    };
    look.texts.open_on.replacen("{}", host, 1)
}

/// A pull request by its number and its name, for whoever cannot see it.
fn named(pull: &Pull) -> String {
    format!("#{}: {}", pull.number, pull.title)
}
