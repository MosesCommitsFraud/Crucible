//! One pull request beside the list: who wrote it, what it says, how its checks went and what it changes.

mod actions;
pub mod asks;
mod checks;
mod code;
mod compose;
mod head;
mod log;
mod numbers;
mod people;
mod remarks;
mod summary;
mod timeline;

#[cfg(debug_assertions)]
pub use actions::MORE;
use crucible_kit::{Button, Kind, Look, Segments, Size, skeleton};
use crucible_proto::{Check, CheckEnd, CheckState, Failure, Pull, PullDetail};
use crucible_theme::{font, icons, size};
use rune::{Color, Cursor, El, Icon, Tx, col, icon, row, spacer, text};
use rune_kit::SplitPane;

use crate::app::App;
use crate::pull::signs;
use crate::pull_list::row::{good, shade, waits};
use crate::pulls::{PullTab, is_job};
use crate::reason;
use crate::way::Board;

/// The colour of added lines.
fn grown(look: &Look) -> Color {
    if look.theme.dark { look.theme.diff_dots.0 } else { look.theme.added }
}

/// How narrow the list and the pull request get beside each other.
const LIST: f32 = 320.0;
const LEAST: f32 = 400.0;
const SIDE: f32 = 16.0;

impl App {
    /// Whether a pull request stands beside the list.
    pub fn beside_pulls(&self) -> bool {
        self.board == Some(Board::Pulls) && self.pulls.viewing.is_some()
    }
}

/// How wide the pull request gets on a card this wide.
fn wide(app: &App, room: f32) -> f32 {
    if app.pulls.large || room < LIST + LEAST {
        return room;
    }
    app.pulls.wide.unwrap_or(app.wide.get() / 2.0).clamp(LEAST, room - LIST)
}

/// How wide the list stays.
pub fn beside(app: &App, room: f32) -> f32 {
    if room < LIST + LEAST { room } else { room - wide(app, room) }
}

/// What the window's own buttons take at the left and at the right, and how high the window is.
pub struct Frame {
    pub lights: f32,
    pub buttons: f32,
    pub high: f32,
}

/// The list with the pull request next to it, or the pull request alone if there is no room for both.
pub fn split(app: &App, look: &Look, list: El, room: f32, frame: &Frame, layer: &mut Vec<El>) -> El {
    let wide = wide(app, room);
    let page = page(app, look, wide - 1.0, frame.high - look.bar, layer);
    let alone = wide >= room;
    let start = if alone && !crate::sidebar::shown(app) { crate::sidebar::signs(frame.lights) } else { 8.0 };
    let panel = col()
        .key("pull-panel")
        .w_full()
        .h_full()
        .min_w(0.0)
        .fill(look.theme.card)
        .child(strip(app, look, start, frame.buttons))
        .child(page);
    // The list, which says what went wrong otherwise, is out of sight then.
    if alone {
        return panel.children(crate::trouble::banner(app, look, wide));
    }
    // The line between both takes one point of it.
    let room = room - 1.0;
    SplitPane::horizontal((room + 1.0 - wide) / room, list, panel)
        .key("pull-split")
        .min_sizes(LIST, LEAST)
        .divider_color(look.theme.line)
        .label(look.texts.resize)
        .on_change(move |app: &mut App, ratio| app.pulls.wide = Some((1.0 - ratio) * room + 1.0))
        .on_double_press(|app: &mut App| app.pulls.wide = None)
        .build(&look.theme.kit)
}

/// The row at the top: which pull request it is, and how much of the window it takes.
fn strip(app: &App, look: &Look, start: f32, buttons: f32) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let number = app.pulls.viewing.map_or(0, |it| it.1);
    let (glyph, color) =
        app.viewed_pull().map_or((&icons::GIT_PULL_REQUEST_ARROW, t.muted_foreground), |it| {
            let (glyph, color, _, _) = signs(it, look);
            (glyph, color)
        });
    let name = format!("#{number}");
    let sign = |glyph: &'static Icon, color, rest, over| {
        icon(glyph, 12.0).absolute(6.0, 6.0).color(color).group_opacity(rest, over).a11y_hidden()
    };
    let close = row()
        .key("close")
        .size(size::TARGET, size::TARGET)
        .hover_group()
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{} {name}", texts.close))
        .focusable(true)
        .focus_ring(2.0, -2.0, look.focus)
        .radius(size::SMALL_ROW_RADIUS)
        .child(sign(glyph, color, 1.0, 0.0).key("state"))
        .child(sign(&icons::X, t.foreground, 0.0, 1.0).key("x"))
        .on_press(App::leave_pull);
    let tab = row()
        .key("tab")
        .h(size::TARGET)
        .pl(2.0)
        .pr(8.0)
        .center_y()
        .radius(size::SMALL_ROW_RADIUS)
        .fill(t.foreground.alpha(0.10))
        .child(close)
        .child(text(name).key("name").font(font::SMALL).color(t.foreground).ml(-2.0));
    let ink = t.foreground.alpha(0.8);
    let large = app.pulls.large;
    let (glyph, said) = if large {
        (&icons::MINIMIZE_2, texts.restore_panel)
    } else {
        (&icons::MAXIMIZE_2, texts.maximize_panel)
    };
    let size = Button::sign(glyph, said).ink(ink).build(look, move |app: &mut App| app.pulls.large = !large);
    let away = Button::sign(&icons::PANEL_RIGHT, texts.close_panel).ink(ink).on(true);
    row()
        .key("strip")
        .w_full()
        .h(look.bar)
        .pl(start)
        .pr(crate::header::inset(buttons))
        .gap(4.0)
        .center_y()
        .window_drag()
        .child(tab)
        .child(spacer())
        .child(size.key("size"))
        .child(away.build(look, App::leave_pull).key("away"))
}

/// The lines between the parts.
fn line(look: &Look) -> Color {
    let border = look.theme.t.border;
    border.alpha(border.a * 0.6)
}

fn small(said: impl Into<String>, color: Color) -> El {
    text(said.into()).font(font::SMALL).color(color)
}

/// A button without a ground, as they stand beside what they act on.
fn quiet<'a>(words: &'a str, glyph: &'static Icon) -> Button<'a> {
    Button::new(words).glyph(glyph).sign_size(12.0).kind(Kind::Ghost).size(Size::Xs)
}

fn page(app: &App, look: &Look, wide: f32, high: f32, layer: &mut Vec<El>) -> El {
    let page = col().key("pull-page").w_full().grow(1.0).min_h(0.0);
    let detail = app.pulls.detail.as_ref();
    let known = detail.and_then(|it| it.as_ref().ok());
    let Some(pull) = app.viewed_pull() else {
        return match detail {
            Some(Err(failure)) => page.child(unavailable(failure, look)),
            _ => page.child(ghosts(look)),
        };
    };
    let body = match (app.pulls.tab, detail) {
        (PullTab::Code, _) => code::code(app, look, layer),
        (_, None) => ghosts(look),
        (_, Some(Err(failure))) => unavailable(failure, look),
        (PullTab::Summary, Some(Ok(detail))) => summary::summary(app, pull, detail, look, layer),
        (PullTab::Timeline, Some(Ok(detail))) => timeline::timeline(app, pull, detail, look, layer),
        (PullTab::Checks, Some(Ok(detail))) => checks::checks(app, pull, detail, look),
    };
    let compose = known.map(|it| compose::compose(app, pull, it, look, [wide, high], layer));
    page.child(head::head(app, pull, known, look, wide, layer))
        .children(code::moved(app, pull, look))
        .child(tabs(app, known, look, wide))
        .child(body)
        .children(compose)
}

fn tabs(app: &App, detail: Option<&PullDetail>, look: &Look, wide: f32) -> El {
    let texts = look.texts;
    let names = [texts.pull_summary, texts.pull_timeline, texts.pull_code, texts.checks];
    let at = PullTab::ALL.iter().position(|it| *it == app.pulls.tab);
    let tabs = Segments::new("pull-tab", texts.pull_tabs, &names, at)
        .build(look, |app: &mut App, at, _: &mut Tx| app.show_pull_tab(PullTab::ALL[at]));
    let beside = match (app.pulls.tab, detail) {
        (PullTab::Summary, Some(detail)) if wide >= 480.0 => Some(standing(&detail.checks, look)),
        (PullTab::Timeline, Some(detail)) => {
            let tab = |it: &&str| rune::text::measure(it, &[], font::UI_MEDIUM, None).0 + 24.0;
            let room = wide - 2.0 * SIDE - 10.0 - names.iter().map(tab).sum::<f32>();
            Some(timeline::counts(app, detail, look, room))
        }
        _ => None,
    };
    row()
        .key("tabs")
        .w_full()
        .h(46.0)
        .px(SIDE)
        .gap(8.0)
        .center_y()
        .border_sides([1.0, 0.0, 1.0, 0.0], line(look))
        .child(tabs)
        .child(spacer())
        .children(beside)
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
enum Stand {
    Failed,
    Cancelled,
    Waits,
    Running,
    Passed,
    Skipped,
    Neutral,
}

impl Stand {
    fn of(check: &Check) -> Self {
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

    /// What needs somebody comes first.
    fn rank(self) -> usize {
        match self {
            Self::Failed | Self::Cancelled => 0,
            Self::Waits => 1,
            Self::Running => 2,
            Self::Passed | Self::Skipped | Self::Neutral => 3,
        }
    }

    fn words(self, look: &Look) -> &'static str {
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

    fn sign(self, look: &Look) -> El {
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
fn ordered(checks: &[Check]) -> Vec<&Check> {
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
fn describe(checks: &[Check], look: &Look) -> String {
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

fn ghosts(look: &Look) -> El {
    let bar = |share: f32, high: f32| {
        let bar = skeleton(look, high).w(0.0).grow(share);
        row().w_full().child(bar).child(row().w(0.0).grow(1.0 - share))
    };
    let lines = [(0.3, 12.0), (0.6, 20.0), (0.4, 12.0), (0.9, 12.0), (0.8, 12.0), (0.5, 12.0)];
    col()
        .key("ghosts")
        .w_full()
        .grow(1.0)
        .px(SIDE)
        .py(12.0)
        .gap(12.0)
        .role("status")
        .label(look.texts.loading)
        .children(lines.map(|(share, high)| bar(share, high)))
}

fn unavailable(failure: &Failure, look: &Look) -> El {
    let texts = look.texts;
    let retry = Button::new(texts.retry).glyph(&icons::REFRESH).sign_size(14.0).size(Size::Sm);
    let retry = retry.build(look, App::refresh_pull).key("retry");
    let said = reason::said(failure, texts);
    let empty =
        crucible_kit::empty(look, &icons::GIT_PULL_REQUEST_ARROW, texts.pull_unavailable, &said, Some(retry));
    col().key("unavailable").w_full().grow(1.0).center().child(empty)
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

/// The name of whoever did something, also if there is no account any more.
fn who(login: &str) -> &str {
    if login.is_empty() { "ghost" } else { login }
}

/// The words to open something where the pull request is.
fn open_on(url: &str, look: &Look) -> String {
    let of = |part: &str| url.contains(part);
    let host = if of("/-/merge_requests/") {
        "GitLab"
    } else if of("/pull-requests/") {
        "Bitbucket"
    } else if of("/pullrequest/") {
        "Azure DevOps"
    } else if of("/pulls/") {
        "Forgejo"
    } else {
        "GitHub"
    };
    look.texts.open_on.replacen("{}", host, 1)
}

/// A pull request by its number and its name, for whoever cannot see it.
fn named(pull: &Pull) -> String {
    format!("#{}: {}", pull.number, pull.title)
}
