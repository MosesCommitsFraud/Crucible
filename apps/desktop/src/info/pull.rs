//! The pull request of the thread's branch in the card: how its checks went, and what to do next with it.

use crucible_kit::{Button, Kind, Look, Size};
use crucible_proto::{Check, Checks, Command, LinkKey, ProjectId, Pull, PullDetail, PullState};
use crucible_theme::{font, icons, size};
use rune::{Color, Cursor, El, Icon, ScrollSpec, Tx, col, icon, row, spacer, text};
use rune_kit::{Placement, Popover};

use super::lines::{LABEL, faint, ink, wide};
use crate::app::App;
use crate::beyond::Side;
use crate::pull;
use crate::pull_page::{Stand, asks, describe, ordered};
use crate::toasts::Tone;

/// More checks than this are scrolled.
const HIGH: f32 = 256.0;
const WIDE: f32 = 320.0;

/// What is known of it beside what the thread is told.
#[derive(Default)]
pub struct Own {
    /// As it was when its details were asked for.
    asked: Option<(ProjectId, Pull)>,
    detail: Option<PullDetail>,
    /// Its checks are listed, and those that are done with the others.
    open: bool,
    all: bool,
}

#[cfg(debug_assertions)]
impl Own {
    /// As after a press on how its checks went.
    pub fn list(&mut self) {
        self.open = true;
    }
}

/// What most people want of it as it is now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Next {
    Resolve,
    Ready,
    Fix,
    Merge,
}

impl Next {
    fn of(pull: &Pull) -> Option<Self> {
        match pull.state {
            PullState::Open | PullState::Draft if pull.conflicts => Some(Self::Resolve),
            PullState::Draft => Some(Self::Ready),
            PullState::Open if pull.checks.failed > 0 => Some(Self::Fix),
            PullState::Open if pull.checks.pending == 0 => Some(Self::Merge),
            _ => None,
        }
    }
}

impl App {
    /// Asks for the names of its checks whenever something about it changed.
    pub fn look_into_pull(&mut self) {
        // The pages are about the project's own repository.
        if self.is_beyond() {
            return;
        }
        let Some((project, pull)) = self.project().zip(self.unmerged_pull().cloned()) else { return };
        let own = &mut self.details.own;
        let before = own.asked.as_ref().filter(|it| it.0 == project && it.1.number == pull.number);
        if before.is_some_and(|it| it.1 == pull) {
            return;
        }
        if before.is_none() {
            let of = LinkKey { project, issue: false, number: pull.number };
            *own = Own { detail: self.ahead.pull(of).cloned(), ..Own::default() };
        }
        if let Some(link) = &self.link {
            link.pull_detail(project, pull.number);
        }
        own.asked = Some((project, pull));
    }

    pub fn own_pull_known(&mut self, project: ProjectId, number: u64, detail: &PullDetail) {
        let own = &mut self.details.own;
        if own.asked.as_ref().is_some_and(|it| it.0 == project && it.1.number == number) {
            own.detail = Some(detail.clone());
        }
    }

    fn own_detail(&self) -> Option<&PullDetail> {
        let asked = self.details.own.asked.as_ref()?;
        let same = self.project() == Some(asked.0) && self.shown_pull()?.number == asked.1.number;
        self.details.own.detail.as_ref().filter(|_| same && !self.is_beyond())
    }

    /// Writes what an agent is to do about it below what is written. The user sends it.
    fn hand_own_pull_over(&mut self, next: Next, tx: &mut Tx) {
        let Some(pull) = self.shown_pull() else { return };
        // The page of the pull request hands over what the reviews found.
        let only_checks =
            self.own_detail().map(|it| PullDetail { checks: it.checks.clone(), ..Default::default() });
        let about = asks::About { pull, detail: only_checks.as_ref() };
        let words = if next == Next::Resolve { asks::conflicts(&about) } else { asks::findings(&about) };
        self.info = false;
        self.tell_chat(&words, tx);
        let texts = self.spoken();
        self.say(texts.in_composer.to_owned(), Some(texts.in_composer_detail.to_owned()), Tone::Good);
    }

    fn follow_check(&mut self, name: String) {
        self.details.own.open = false;
        self.info = false;
        self.open_own_pull();
        self.show_check(name);
    }
}

/// Something small to press in the line below the title. It is hit a little above and below what is seen of it.
fn small(key: &str, face: El) -> El {
    row()
        .key(key.to_owned())
        .h(size::TARGET)
        .my((20.0 - size::TARGET) / 2.0)
        .center_y()
        .cursor(Cursor::Pointer)
        .role("button")
        .focusable(true)
        .hover_group()
        .child(face)
}

/// What comes next, and how wide that is.
fn next(side: Side<'_>, pull: &Pull, look: &Look) -> Option<(El, f32)> {
    let texts = look.texts;
    let next = Next::of(pull)?;
    let hands_over = matches!(next, Next::Resolve | Next::Fix);
    if !hands_over && side.leaving.is_none_or(|it| it.busy()) {
        return None;
    }
    let (said, help) = match next {
        Next::Resolve => (texts.resolve, texts.resolve_here),
        Next::Fix => (texts.fix_it, texts.fix_checks_here),
        Next::Ready => (texts.make_ready, ""),
        Next::Merge => (texts.merge, ""),
    };
    let (rest, over, color) = if hands_over {
        let red = look.theme.t.destructive;
        (red.alpha(red.a * 0.1), red.alpha(red.a * 0.16), red)
    } else {
        let over = faint(look);
        (over, over.alpha(over.a * 1.5), ink(look))
    };
    let face = row().h(20.0).px(6.0).center().radius(size::SMALL_ROW_RADIUS).fill(rest).group_fill(over);
    let pill = small("next", face.child(text(said).font(font::SMALL_MEDIUM).color(color)));
    let pill = pill.label(format!("{said}: #{}", pull.number));
    let pill = if help.is_empty() { pill } else { pill.help(help) };
    let within = side.within.map(str::to_owned);
    let pill = pill.on_press(move |app: &mut App, tx: &mut Tx| {
        app.at(within.as_deref(), |app| match next {
            Next::Resolve | Next::Fix => app.hand_own_pull_over(next, tx),
            Next::Ready => app.ready_pull(),
            Next::Merge => app.start_merge(),
        });
    });
    Some((pill, 2.0 * 6.0 + long(said)))
}

fn standing(checks: Checks, look: &Look) -> Option<(&'static Icon, Color, &'static str)> {
    let texts = look.texts;
    if checks.failed > 0 {
        Some((&icons::CIRCLE_X, look.theme.error, texts.some_checks_failed))
    } else if checks.pending > 0 {
        Some((&icons::CIRCLE_DOT, look.theme.attention, texts.some_checks_pending))
    } else {
        let good = pull::tone(PullState::Open, look);
        (checks.passed > 0).then_some((&icons::CIRCLE_CHECK, good, texts.every_check_passed))
    }
}

/// How the checks went, which lists them where they are known by name. In less `room` than their words need only their
/// number is there.
fn checks(side: Side<'_>, pull: &Pull, room: f32, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    let (t, texts, own) = (&look.theme.t, look.texts, &side.app.details.own);
    let (glyph, color, said) = standing(pull.checks, look)?;
    let some = |words: &str, count: u32| {
        let said = words.replacen("{}", &count.to_string(), 1);
        let fits = 2.0 * 6.0 + 14.0 + 4.0 + long(&said) <= room;
        (count > 0).then(|| if fits { said } else { count.to_string() })
    };
    let count = some(texts.checks_out, pull.checks.failed).or(some(texts.checks_run, pull.checks.pending));
    let count = count.map(|it| text(it).font(font::SMALL_MEDIUM).color(t.muted_foreground));
    let face = row()
        .h(size::TARGET)
        .px(6.0)
        .gap(4.0)
        .center_y()
        .radius(size::SMALL_ROW_RADIUS)
        .group_fill(faint(look))
        .child(icon(glyph, 14.0).color(color).a11y_hidden())
        .children(count);
    if side.within.is_some() {
        return Some(face.key("checks").role("status").label(said));
    }
    let trigger = small("checks", face).label(texts.open_checks.replacen("{}", said, 1)).expanded(own.open);
    let trigger = trigger.on_press(|app: &mut App| {
        app.details.own.open = !app.details.own.open;
        app.details.own.all = false;
    });
    let mut popover = Popover::new("own-checks")
        .trigger(trigger)
        .label(texts.checks)
        .open(own.open)
        .placement(Placement::BottomStart)
        .boundary(crate::view::BELOW_BAR)
        .gutter(4.0)
        .padding(16.0)
        .width(WIDE)
        .close_on_escape(true)
        .on_close(|app: &mut App| app.details.own.open = false);
    if own.open {
        let heading = text(said).key("title").font(font::UI_MEDIUM).color(t.foreground);
        let list = match side.app.own_detail() {
            Some(detail) => list(&detail.checks, own.all, look),
            None => vec![note(texts.loading_checks, look)],
        };
        popover = popover.child(col().key("own-checks").w_full().gap(8.0).child(heading).children(list));
    }
    Some(popover.build(&look.theme.kit, layer))
}

fn long(said: &str) -> f32 {
    rune::text::measure(said, &[], font::SMALL_MEDIUM, None).0.ceil()
}

fn note(said: &str, look: &Look) -> El {
    text(said.to_owned()).font(font::SMALL).color(look.theme.t.muted_foreground)
}

fn list(checks: &[Check], all: bool, look: &Look) -> Vec<El> {
    let texts = look.texts;
    if checks.is_empty() {
        return vec![note(texts.checks_none_said, look)];
    }
    let done = checks.iter().filter(|it| Stand::of(it).is_done()).count();
    // Those that went well are only in the way of the others.
    let folds = done > 0 && done < checks.len();
    let shown = ordered(checks).into_iter().filter(|it| all || !folds || !Stand::of(it).is_done());
    let rows = shown.enumerate().map(|(at, it)| check(at, it, look));
    let rows = col().key("list").w_full().max_h(HIGH).gap(4.0).role("list").children(rows);
    let more = folds.then(|| {
        let said = if all { texts.show_less } else { texts.show_all };
        let more = Button::new(said).kind(Kind::Ghost).size(Size::Xs);
        let more = more.build(look, |app: &mut App| app.details.own.all = !app.details.own.all);
        row().key("fold").w_full().child(more.key("more").expanded(all))
    });
    let summary = note(&describe(checks, look), look).key("summary");
    [summary, rows.scroll(ScrollSpec::default())].into_iter().chain(more).collect()
}

fn check(at: usize, it: &Check, look: &Look) -> El {
    let (t, texts, stand, name) = (&look.theme.t, look.texts, Stand::of(it), it.name.clone());
    let details = row()
        .key("details")
        .h(size::TARGET)
        .my((16.0 - size::TARGET) / 2.0)
        .center_y()
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{}: {}", texts.details, it.name))
        .focusable(true)
        .hover_group()
        .child(text(texts.details).font(font::SMALL).color(t.primary))
        .on_press(move |app: &mut App| app.follow_check(name.clone()));
    row()
        .key(format!("check-{at}"))
        .w_full()
        .min_h(16.0)
        .gap(8.0)
        .center_y()
        .role("listitem")
        .label(format!("{}: {}", it.name, stand.words(look)))
        .child(stand.sign(look))
        .child(
            text(it.name.clone())
                .key("name")
                .font(font::SMALL)
                .color(t.foreground)
                .truncate()
                .w(0.0)
                .grow(1.0),
        )
        .child(note(stand.words(look), look))
        .child(details)
}

/// That the agent is woken by what happens to it, and the way to end that.
fn watched(app: &App, pull: &Pull, look: &Look) -> Option<El> {
    let open = matches!(pull.state, PullState::Open | PullState::Draft);
    let thread = app.thread().filter(|it| open && it.watching.is_some())?.id;
    let (ink, texts) = (look.theme.t.muted_foreground, look.texts);
    let sign = |glyph, rest, over| {
        let sign = icon(glyph, 14.0).color(ink).a11y_hidden();
        row().pin(Some(5.0), None, None, Some(3.0)).group_opacity(rest, over).child(sign)
    };
    let eye = row()
        .key("watched")
        .size(20.0, size::TARGET)
        .my((20.0 - size::TARGET) / 2.0)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(texts.stop_watching.replacen("{}", &pull.number.to_string(), 1))
        .help(texts.is_watched)
        .focusable(true)
        .hover_group()
        .child(sign(&icons::EYE, 1.0, 0.0))
        .child(sign(&icons::EYE_OFF, 0.0, 1.0));
    Some(eye.on_press(move |app: &mut App| app.run(Command::Watch { thread, on: false })))
}

/// Its title, which leads to it, and below that how it stands.
pub fn row_of(side: Side<'_>, pull: &Pull, look: &Look, layer: &mut Vec<El>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let (glyph, color, _, label) = pull::signs(pull, look);
    let own = side.within.is_none();
    let help = if own && side.app.settings.opens_pulls { "" } else { texts.pull_open_in_browser };
    let help = format!("{}\n{help}", pull.title).trim_end().to_owned();
    let title = text(pull.title.clone()).key("title").font(LABEL.lh(18.0)).color(ink(look));
    let url = pull.url.clone();
    let head = row()
        .key("head")
        .w_full()
        .min_h(size::DETAIL)
        .px(10.0)
        .pt(5.0)
        .pb(1.0)
        .gap(10.0)
        .items_start()
        .radius(size::CONTROL_RADIUS)
        .hover_fill(faint(look))
        .cursor(Cursor::Pointer)
        .role("link")
        .label(format!("{label}: {}", pull.title))
        .help(help)
        .focusable(true)
        .child(row().h(18.0).center_y().child(icon(glyph, size::ICON).color(color).a11y_hidden()))
        .child(title.wrap().max_lines(2).grow(1.0).shrink().min_w(0.0).a11y_hidden())
        .on_press(move |app: &mut App, tx: &mut Tx| {
            // The pages are about the project's own repository.
            if own { app.follow_own_pull(tx) } else { drop(tx.open_url(&url)) }
        });
    let number = text(format!("#{}", pull.number)).key("number").font(font::SMALL).color(t.muted_foreground);
    let next = next(side, pull, look);
    let eye = own.then(|| watched(side.app, pull, look)).flatten();
    let room = wide(look) - 36.0 - 10.0 - long(&format!("#{}", pull.number)) - 2.0 * 6.0;
    let room = room - next.as_ref().map_or(0.0, |it| it.1 + 6.0) - eye.as_ref().map_or(0.0, |_| 20.0 + 6.0);
    let tells = pull.state == PullState::Open && !pull.conflicts;
    let state = row()
        .key("state")
        .w_full()
        .h(20.0)
        .pl(36.0)
        .pr(10.0)
        .gap(6.0)
        .center_y()
        .child(number.a11y_hidden())
        .children(tells.then(|| checks(side, pull, room, look, layer)).flatten())
        .children(eye)
        .child(spacer())
        .children(next.map(|it| it.0));
    col().key("pull").w_full().pb(6.0).child(head).child(state)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_comes_next_is_what_stands_in_the_way() {
        let of = |state, conflicts, failed, pending| {
            let checks = Checks { failed, pending, passed: 1 };
            Next::of(&Pull { state, conflicts, checks, ..Pull::default() })
        };
        assert_eq!(of(PullState::Draft, true, 1, 0), Some(Next::Resolve));
        assert_eq!(of(PullState::Draft, false, 1, 0), Some(Next::Ready));
        assert_eq!(of(PullState::Open, false, 1, 1), Some(Next::Fix));
        assert_eq!(of(PullState::Open, false, 0, 1), None);
        assert_eq!(of(PullState::Open, false, 0, 0), Some(Next::Merge));
        assert_eq!(of(PullState::Merged, true, 1, 0), None);
    }
}
