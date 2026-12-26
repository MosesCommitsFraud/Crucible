//! A queue on a card: how far it is, the branches as lines, and what can be done with each.

use crucible_kit::{Button, Dots, Kind, Look, Size, Tone, badge, panel};
use crucible_proto::{MergeQueue, ProjectId, QueueAct, QueueStep, QueueStop, QueuedPull};
use crucible_theme::{font, icons, size};
use rune::{Color, Cursor, El, Icon, Tx, col, el, icon, row, text};
use rune_kit::{Menu, MenuItem, Placement};

use super::track;
use crate::app::App;
use crate::pull_list::quick::Deed;
use crate::pull_page::asks;
use crate::pulls::Start;
use crate::reason;
use crate::views::{GAP, rule};

/// From how wide a card on the lines stand beside the list, and which part of it they get.
const BESIDE: f32 = 760.0;
const SHARE: f32 = 0.46;
const INSIDE: f32 = 12.0;
/// How many are shown at once, and how high a line is.
const SHOWN: usize = 5;
const HIGH: f32 = 36.0;
/// From how wide a line on it says how many commits and lines there are.
const COMMITS: f32 = 480.0;
const LINES: f32 = 380.0;

/// One for each project in sight that has something in its queue.
pub fn cards(app: &App, look: &Look, wide: f32, layer: &mut Vec<El>) -> Vec<El> {
    let places: Vec<ProjectId> = app.pull_places().collect();
    let several = places.len() > 1;
    let all = places.into_iter().filter_map(|it| Some((it, app.merges.of(it)?)));
    let all: Vec<_> = all.filter(|it| !it.1.pulls.is_empty()).collect();
    all.into_iter().map(|(project, queue)| card(app, project, queue, several, (wide, look), layer)).collect()
}

/// The first of those that are shown while there is not room for all. One that is done stays in sight before the one
/// that is worked on.
fn first(queue: &MergeQueue) -> usize {
    let count = queue.pulls.len();
    let at = queue.pulls.iter().position(|it| it.step != QueueStep::Merged).unwrap_or(count);
    at.saturating_sub(1).min(count.saturating_sub(SHOWN))
}

fn card(
    app: &App,
    project: ProjectId,
    queue: &MergeQueue,
    several: bool,
    (wide, look): (f32, &Look),
    layer: &mut Vec<El>,
) -> El {
    let from = first(queue);
    let some = &queue.pulls[from..(from + SHOWN).min(queue.pulls.len())];
    let beside = wide >= BESIDE;
    let room = wide - 2.0 * INSIDE - 2.0;
    let (left, right) = if beside {
        let left = (room * SHARE).floor();
        (left, room - left - INSIDE)
    } else {
        (room, room)
    };
    let ground = look.theme.t.foreground.alpha(0.03);
    let track = row().key("lanes").radius(size::CONTROL_RADIUS).fill(ground);
    let track = track.child(track::track(some, from, left, look));
    let whole = app.merges.whole.contains(&project);
    let (start, rows) = if whole { (0, &queue.pulls[..]) } else { (from, some) };
    let rows: Vec<El> = rows
        .iter()
        .enumerate()
        .map(|(at, it)| line(app, (project, queue), start + at, it, (right, look), layer))
        .collect();
    let more = (queue.pulls.len() > SHOWN).then(|| {
        let texts = look.texts;
        let said = if whole { texts.show_less } else { texts.show_all };
        let button = Button::new(said).kind(Kind::Ghost).size(Size::Xs);
        let button = button.build(look, move |app: &mut App| {
            if !app.merges.whole.remove(&project) {
                app.merges.whole.insert(project);
            }
        });
        row().key("more").child(button.expanded(whole))
    });
    let list =
        col().key("list").w(right).role("list").label(look.texts.merge_queue).children(rows).children(more);
    let body = if beside { row() } else { col() };
    let body = body.key("body").w_full().gap(INSIDE).child(track).child(list);
    let inside = col()
        .key("inside")
        .w_full()
        .px(INSIDE)
        .py(INSIDE)
        .gap(10.0)
        .child(head(app, project, queue, several, look, layer))
        .child(body);
    panel(look, [inside]).key(format!("merge-queue-{project}"))
}

/// How far it is, in words and as a sign.
fn stand(queue: &MergeQueue, look: &Look) -> (El, String, Color) {
    let (theme, texts) = (&look.theme, look.texts);
    let count = queue.pulls.len();
    let at = queue.pulls.iter().position(|it| it.step != QueueStep::Merged);
    let of = |words: &str, at: usize| {
        words.replacen("{}", &(at + 1).to_string(), 1).replacen("{}", &count.to_string(), 1)
    };
    match at {
        None => (Dots::Done.still(size::ICON, theme.added), (texts.queue_merged)(count), theme.muted),
        Some(at) if queue.pulls[at].step == QueueStep::Stopped => {
            (Dots::Failed.still(size::ICON, theme.error), of(texts.queue_stopped_at, at), theme.error)
        }
        Some(at) => (Dots::Busy.live(size::ICON, theme.accent), of(texts.queue_at, at), theme.muted),
    }
}

fn head(
    app: &App,
    project: ProjectId,
    queue: &MergeQueue,
    several: bool,
    look: &Look,
    layer: &mut Vec<El>,
) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let (sign, said, color) = stand(queue, look);
    let name = several.then(|| app.state.projects.get(&project)).flatten().map(|it| {
        text(it.name.clone()).key("project").font(font::SMALL).color(theme.muted).truncate().shrink()
    });
    let state = &app.merges.menus.get(&(project, None)).cloned().unwrap_or_default();
    let face = Button::sign(&icons::ELLIPSIS, texts.queue_more).kind(Kind::GhostMuted).size(Size::Xs);
    let face = face.sign_size(16.0).on(state.is_open()).face(look);
    let on = !queue.fresh;
    let fresh = MenuItem::new(texts.queue_fresh)
        .key("fresh")
        .description(texts.queue_fresh_why)
        .checked(queue.fresh)
        .on_select(move |app: &mut App| app.act_on_queue(project, QueueAct::Fresh { on }));
    let merged = queue.pulls.iter().any(|it| it.step == QueueStep::Merged);
    let clear = MenuItem::new(texts.queue_clear)
        .key("clear")
        .lead(glyph(&icons::CHECK, look))
        .disabled(!merged)
        .on_select(move |app: &mut App| app.act_on_queue(project, QueueAct::Clear));
    let menu = Menu::new(format!("queue-{project}"))
        .label(texts.queue_more)
        .trigger(face)
        .gutter(GAP)
        .placement(Placement::BottomEnd)
        .open_state(state, move |app: &mut App| app.merges.menus.entry((project, None)).or_default())
        .item(fresh)
        .custom(rule(look))
        .item(clear)
        .build(&look.theme.kit, layer);
    row()
        .key("head")
        .w_full()
        .gap(8.0)
        .center_y()
        .child(sign.key("sign"))
        .child(text(texts.merge_queue).key("title").font(font::UI_MEDIUM).color(theme.text))
        .children(name)
        .child(el().grow(1.0))
        .child(text(said).key("stand").font(font::even(font::SMALL)).color(color))
        .child(menu)
}

fn glyph(it: &'static Icon, look: &Look) -> El {
    icon(it, 16.0).color(look.theme.t.muted_foreground).a11y_hidden()
}

/// What it is at, in one or two words.
fn step(it: &QueuedPull, look: &Look) -> (Tone, &'static str) {
    let texts = look.texts;
    match (it.step, it.stop) {
        (QueueStep::Waits, _) => (Tone::Secondary, texts.merge_is_queued),
        (QueueStep::Updates, _) => (Tone::Info, texts.queue_updates),
        (QueueStep::Checks, _) => (Tone::Info, texts.queue_checks),
        (QueueStep::Merges, _) => (Tone::Info, texts.queue_merges),
        (QueueStep::Merged, _) => (Tone::Success, texts.pulls_merged),
        (QueueStep::Stopped, Some(QueueStop::Conflicts)) => (Tone::Error, texts.queue_conflicts),
        (QueueStep::Stopped, _) => (Tone::Error, texts.queue_stopped),
    }
}

/// Why it is stopped, in a sentence.
fn why(it: &QueuedPull, look: &Look) -> Option<String> {
    let texts = look.texts;
    let said = match it.stop? {
        QueueStop::Changed => texts.queue_changed.to_owned(),
        QueueStop::Conflicts => texts.pull_conflicts.replacen("{}", &it.base, 1),
        QueueStop::Checks => texts.some_checks_failed.to_owned(),
        QueueStop::Blocked => texts.queue_blocked.to_owned(),
        QueueStop::Behind => texts.queue_behind.to_owned(),
        QueueStop::Draft => texts.queue_draft.to_owned(),
        QueueStop::Closed => texts.queue_closed.to_owned(),
        QueueStop::Refused => match &it.failure {
            Some(failure) => reason::said(failure, texts),
            None => texts.queue_refused.to_owned(),
        },
    };
    (it.step == QueueStep::Stopped).then_some(said)
}

fn line(
    app: &App,
    (project, queue): (ProjectId, &MergeQueue),
    at: usize,
    it: &QueuedPull,
    (room, look): (f32, &Look),
    layer: &mut Vec<El>,
) -> El {
    let (theme, texts, number) = (&look.theme, look.texts, it.number);
    let small = |said: String, color| text(said).font(font::even(font::SMALL)).color(color);
    let (tone, words) = step(it, look);
    let sign = if it.step == QueueStep::Merged { &icons::GIT_MERGE } else { &icons::GIT_BRANCH };
    let quiet = matches!(it.step, QueueStep::Waits | QueueStep::Merged);
    let commits = (room >= COMMITS && it.commits > 0)
        .then(|| small((texts.commits_count)(it.commits as usize), theme.muted).key("commits"));
    let lines = (room >= LINES && it.added + it.removed > 0).then(|| {
        row()
            .key("lines")
            .gap(4.0)
            .child(small(format!("+{}", it.added), theme.added))
            .child(small(format!("−{}", it.removed), theme.removed))
    });
    let title = text(it.title.clone())
        .key("title")
        .font(font::UI)
        .color(if quiet { theme.muted } else { theme.text })
        .truncate_fade()
        .shrink();
    // Whoever waits is quieter than the one at work.
    let pill = match it.step {
        QueueStep::Waits => row().px(4.0).child(small(words.to_owned(), theme.muted)),
        _ => badge(look, tone, words, false),
    };
    let face = row()
        .key("face")
        .w(0.0)
        .grow(1.0)
        .h(HIGH)
        .px(8.0)
        .gap(10.0)
        .center_y()
        .radius(6.0)
        .hover_fill(theme.calm.rest)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{} #{number}: {}, {words}", texts.pull_request, it.title))
        .focusable(true)
        .focus_ring(1.0, -1.0, look.focus)
        .on_press(move |app: &mut App| app.visit_pull(project, number))
        .child(icon(sign, 14.0).color(track::color(it, at, look)).a11y_hidden())
        .child(
            row()
                .key("name")
                .w(0.0)
                .grow(1.0)
                .gap(8.0)
                .center_y()
                .child(title)
                .child(small(format!("#{number}"), theme.muted).key("number")),
        )
        .children(commits)
        .children(lines)
        .child(pill.key("step"));
    let menu = (it.step != QueueStep::Merged).then(|| menu(app, (project, queue), at, it, look, layer));
    let end = row().key("end").w(24.0).children(menu);
    let whole = row().key("whole").w_full().gap(4.0).center_y().child(face).child(end);
    col()
        .key(format!("queued-{number}"))
        .w_full()
        .role("listitem")
        .child(whole)
        .children(why(it, look).map(|said| trouble(app, project, it, said, look)))
}

/// Why it does not go on, with what helps.
fn trouble(app: &App, project: ProjectId, it: &QueuedPull, said: String, look: &Look) -> El {
    let (texts, number) = (look.texts, it.number);
    let of = (project, number);
    let busy = app.pull_list.quick.does(of);
    let resolve = (it.stop == Some(QueueStop::Conflicts)).then(|| {
        let button = Button::new(texts.resolve_conflicts).glyph(&icons::GIT_MERGE).sign_size(12.0);
        let button = button.kind(Kind::DestructiveOutline).size(Size::Xs);
        button
            .build(look, move |app: &mut App, tx: &mut Tx| {
                app.go_to_pull(project, number);
                app.hand_pull_over(Start::Work, asks::conflicts, tx);
            })
            .key("resolve")
    });
    let go_on = Button::new(texts.queue_go_on).help(texts.queue_go_on_why).size(Size::Xs).enabled(!busy);
    let go_on = go_on.kind(Kind::Outline).build(look, move |app: &mut App| app.do_quickly(of, Deed::Queue));
    row()
        .key("trouble")
        .w_full()
        .pl(32.0)
        .pr(8.0)
        .pb(8.0)
        .gap(8.0)
        .center_y()
        .flex_wrap()
        .child(text(said).key("why").font(font::SMALL).color(look.theme.error).wrap().min_w(120.0).shrink())
        .children(resolve)
        .child(go_on.key("go-on"))
}

fn menu(
    app: &App,
    (project, queue): (ProjectId, &MergeQueue),
    at: usize,
    it: &QueuedPull,
    look: &Look,
    layer: &mut Vec<El>,
) -> El {
    let (texts, number) = (look.texts, it.number);
    let state = &app.merges.menus.get(&(project, Some(number))).cloned().unwrap_or_default();
    let said = texts.queue_actions.replacen("{}", &number.to_string(), 1);
    let face = Button::sign(&icons::ELLIPSIS, &said).kind(Kind::GhostMuted).size(Size::Xs);
    let face = face.sign_size(16.0).on(state.is_open()).face(look);
    let first = queue.pulls.iter().take_while(|it| it.step == QueueStep::Merged).count();
    let merges = queue.pulls.iter().any(|it| it.step == QueueStep::Merges);
    let moves = |name: &'static str, key: &str, sign, to: Option<usize>| {
        let to = to.filter(|_| !merges);
        MenuItem::new(name).key(key.to_owned()).lead(glyph(sign, look)).disabled(to.is_none()).on_select(
            move |app: &mut App| {
                if let Some(to) = to {
                    app.act_on_queue(project, QueueAct::Move { number, to });
                }
            },
        )
    };
    let up = moves(texts.move_up, "up", &icons::ARROW_UP, (at > first).then(|| at - 1));
    let down =
        moves(texts.move_down, "down", &icons::ARROW_DOWN, (at + 1 < queue.pulls.len()).then_some(at + 1));
    let out = MenuItem::new(texts.queue_take_out)
        .key("out")
        .lead(glyph(&icons::X, look))
        .disabled(it.step == QueueStep::Merges)
        .on_select(move |app: &mut App| app.act_on_queue(project, QueueAct::Remove { number }));
    Menu::new(format!("queued-{project}-{number}"))
        .label(&*said)
        .trigger(face)
        .gutter(GAP)
        .placement(Placement::BottomEnd)
        .open_state(state, move |app: &mut App| app.merges.menus.entry((project, Some(number))).or_default())
        .item(up)
        .item(down)
        .custom(rule(look))
        .item(out)
        .build(&look.theme.kit, layer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_one_at_work_is_in_sight() {
        let pull = |step| QueuedPull {
            number: 1,
            title: String::new(),
            branch: String::new(),
            base: String::new(),
            head: String::new(),
            how: crucible_proto::Merging::Squash,
            added: 0,
            removed: 0,
            commits: 0,
            step,
            since: 0,
            stop: None,
            failure: None,
        };
        let queue = |merged: usize, waits: usize| {
            let steps = std::iter::repeat_n(QueueStep::Merged, merged);
            let steps = steps.chain(std::iter::repeat_n(QueueStep::Waits, waits));
            MergeQueue { pulls: steps.map(pull).collect(), fresh: false }
        };
        assert_eq!(first(&queue(0, 3)), 0);
        assert_eq!(first(&queue(2, 9)), 1);
        assert_eq!(first(&queue(9, 1)), 5);
        assert_eq!(first(&queue(3, 0)), 0);
    }
}
