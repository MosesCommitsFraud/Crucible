//! The branch of a thread, its pull request, what Git can do next, and how much was changed.

use crucible_kit::{Look, Texts, duration, working};
use crucible_proto::{Command, Commit, Pull, PullState, Underway};
use crucible_theme::{font, icons, programs, size};
use rune::{Cursor, El, Icon, LiveRegion, TextStyle, Tx, col, icon, row, spacer, text};
use rune_kit::{Menu, MenuState, Placement};

use super::items::Item;
use super::lines::{
    LABEL, NOTE, WIDE, bare, closed_more, faint, ink, item, line, more, pressed, select, sign, signed, split,
    title, waiting,
};
use crate::app::App;
use crate::beyond::Side;
use crate::choice::{Of, choice};
use crate::commit::{Act, Did, Doing, Onward, Step};
use crate::pull_page::asks;
use crate::tabs::Tab;
use crate::{commit, pull, workspace};

const COUNT: TextStyle = TextStyle::new(13.0, 500.0).mono().lh(20.0);

/// The branch and its pull request.
pub fn about_branch(app: &App, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let pull = app.side(None).pull.map(|it| pull_request(app.side(None), it, look));
    branch(app, look, layer).into_iter().chain(pull).collect()
}

/// What Git can do, and what was changed.
pub fn steps(app: &App, look: &Look, layer: &mut Vec<El>) -> Vec<El> {
    let wants = |item| app.settings.details.has(item);
    let mut lines = Vec::new();
    if wants(Item::GitActions) {
        match app.lacks_repository() {
            // A folder that only holds repositories is not asked to become one.
            Some(_) if app.reaches_beyond() => {}
            Some(makes) => lines.push(begins(makes, look)),
            None => lines.extend(actions(app.side(None), look, layer)),
        }
    }
    if wants(Item::Changes) {
        lines.extend(changes(app, look));
    }
    lines
}

/// The branch. Where the thread works in the folder of the project, or none is open yet, another one can be taken.
fn branch(app: &App, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    let texts = look.texts;
    if let Some(own) = app.thread().and_then(|it| it.branch.as_deref()) {
        let (name, said) = (own.to_owned(), texts.branch_is.replacen("{}", own, 1));
        return Some(
            pressed(line(&icons::GIT_BRANCH, own, look), said, look)
                .key("branch")
                .description(texts.copy_branch)
                .help(format!("{own}\n{}", texts.copy_branch))
                .on_press(move |_: &mut App, tx: &mut Tx| tx.copy(name.clone())),
        );
    }
    let found = app.repository_in_front()?;
    if app.origin.is_some() && app.open.is_none() {
        return None;
    }
    let said = match app.open {
        Some(_) => found.branch.clone().unwrap_or_else(|| texts.select_ref.to_owned()),
        None => workspace::branch_words(app, look),
    };
    if app.open.is_none() && app.shared_tree().is_some() {
        return Some(line(&icons::GIT_BRANCH, &said, look).key("branch").help(said.clone()));
    }
    let open = app.choosing.as_ref().is_some_and(|it| it.of == Of::Beside);
    let label = texts.branch_is.replacen("{}", &said, 1);
    let trigger =
        select(line(&icons::GIT_BRANCH, &said, look), label, open, look).help(said).role("combobox");
    Some(row().key("branch").w_full().child(choice(app, Of::Beside, trigger, look, layer).grow(1.0)))
}

/// What an open pull request needs next.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Next {
    Resolve,
    Ready,
    Fix,
    Merge,
}

impl Next {
    /// Nothing is left to do while checks run.
    fn of(pull: &Pull) -> Option<Self> {
        match pull.state {
            PullState::Draft | PullState::Open if pull.conflicts => Some(Self::Resolve),
            PullState::Draft => Some(Self::Ready),
            PullState::Open if pull.checks.failed > 0 => Some(Self::Fix),
            PullState::Open => (pull.checks.pending == 0).then_some(Self::Merge),
            _ => None,
        }
    }
}

/// What a press beside the pull request does next with it.
fn next(side: Side<'_>, pull: &Pull, look: &Look) -> Option<El> {
    let texts = look.texts;
    let free = side.leaving.is_some_and(|it| !it.busy());
    let act = Next::of(pull)?;
    let (said, help) = match act {
        Next::Resolve => (texts.resolve, texts.resolve_here),
        Next::Ready => (texts.make_ready, ""),
        Next::Fix => (texts.fix_it, texts.fix_checks_here),
        Next::Merge => (texts.merge, ""),
    };
    let red = act == Next::Fix;
    let tint = look.theme.t.destructive;
    let (rest, over) = if red { (tint.alpha(0.08), tint.alpha(0.08)) } else { (faint(look), faint(look)) };
    let ink = if red { look.theme.error } else { ink(look) };
    let face = row().h(20.0).px(6.0).center().radius(size::SMALL_ROW_RADIUS).fill(rest);
    let face = face.group_fill(over.alpha(over.a * 1.5));
    // It is hit a little above and below what is seen of it.
    let pill = row()
        .key("next")
        .h(size::TARGET)
        .my((20.0 - size::TARGET) / 2.0)
        .center_y()
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{said}: #{}", pull.number))
        .focusable(true)
        .hover_group()
        .child(face.child(text(said).font(font::SMALL_MEDIUM).color(ink)));
    let pill = if help.is_empty() { pill } else { pill.help(help) };
    let asks = matches!(act, Next::Resolve | Next::Fix);
    let within = side.within.map(str::to_owned);
    (free || asks).then(|| {
        pill.on_press(move |app: &mut App, tx: &mut Tx| {
            let within = within.as_deref();
            match act {
                Next::Ready => app.at(within, App::ready_pull),
                Next::Merge => app.at(within, App::start_merge),
                Next::Resolve => app.ask_about_own_pull(within, asks::conflicts, tx),
                Next::Fix => app.ask_about_own_pull(within, asks::findings, tx),
            }
        })
    })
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
pub fn pull_request(side: Side<'_>, pull: &Pull, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let (glyph, color, _, label) = pull::signs(pull, look);
    let own = side.within.is_none();
    let help = if own && side.app.settings.opens_pulls { "" } else { texts.pull_open_in_browser };
    let help = format!("{}\n{help}", pull.title).trim_end().to_owned();
    let title = text(pull.title.clone()).key("title").font(LABEL.lh(18.0)).color(ink(look));
    let head = row()
        .key("head")
        .w_full()
        .min_h(size::DETAIL)
        .px(11.0)
        .pt(7.0)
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
        .child(title.wrap().max_lines(2).grow(1.0).shrink().min_w(0.0).a11y_hidden());
    let url = pull.url.clone();
    // The pages are about the project's own repository.
    let head = head.on_press(
        move |app: &mut App, tx: &mut Tx| {
            if own { app.follow_own_pull(tx) } else { drop(tx.open_url(&url)) }
        },
    );
    let checks = pull.checks;
    let tone = |state| pull::tone(state, look);
    let checked = if checks.failed > 0 {
        Some((&icons::CIRCLE_X, look.theme.error))
    } else if checks.pending > 0 {
        Some((&icons::CIRCLE_DOT, look.theme.attention))
    } else {
        (checks.passed > 0).then(|| (&icons::CIRCLE_CHECK, tone(PullState::Open)))
    };
    let number = text(format!("#{}", pull.number)).key("number").font(font::SMALL).color(t.muted_foreground);
    let state = row()
        .key("state")
        .w_full()
        .h(20.0)
        .pl(36.0)
        .pr(10.0)
        .gap(16.0)
        .center_y()
        .child(number.a11y_hidden())
        .children(checked.map(|(glyph, color)| {
            let failed = (checks.failed > 0).then(|| {
                let said = texts.checks_out.replacen("{}", &checks.failed.to_string(), 1);
                text(said).font(font::SMALL_MEDIUM).color(t.muted_foreground)
            });
            let sign = icon(glyph, 14.0).color(color);
            row().key("checks").gap(4.0).center_y().child(sign).children(failed).a11y_hidden()
        }))
        .child(spacer())
        .children(own.then(|| watched(side.app, pull, look)).flatten())
        .children(next(side, pull, look));
    col().key("pull").w_full().pb(6.0).child(head).child(state)
}

/// Does something with the repository that is looked at.
fn in_it(side: Side<'_>, act: impl Fn(&mut App) + 'static) -> impl Fn(&mut App) + 'static {
    let within = side.within.map(str::to_owned);
    move |app| app.at(within.as_deref(), &act)
}

impl Act {
    fn name(self, texts: &Texts) -> &'static str {
        match self {
            Self::Commit(Onward::Stay) => texts.commit,
            Self::Commit(Onward::Push) => texts.commit_and_push,
            Self::Commit(Onward::Open) => texts.commit_push_pull,
            Self::Push(Onward::Open) => texts.push_pull,
            Self::Push(_) => texts.push,
            Self::Open => texts.create_pull,
            Self::CatchUp => texts.git_pull,
            Self::Publish => texts.publish_repository,
        }
    }

    fn sign(self, github: bool) -> &'static Icon {
        match self {
            Self::Commit(Onward::Stay) => &icons::GIT_COMMIT_HORIZONTAL,
            Self::Commit(Onward::Push) | Self::Push(Onward::Stay | Onward::Push) | Self::Publish => {
                &icons::CLOUD_UPLOAD
            }
            Self::CatchUp => &icons::CLOUD_DOWNLOAD,
            _ if github => &programs::GITHUB,
            _ => &icons::GIT_PULL_REQUEST,
        }
    }
}

/// Makes a repository of the project's folder.
fn begins(makes: bool, look: &Look) -> El {
    let texts = look.texts;
    let said = if makes { texts.git_initializing } else { texts.git_initialize };
    let face = line(&icons::GIT_BRANCH_PLUS, said, look);
    let face = if makes {
        face.opacity(0.64).role("status").label(said).live_region(LiveRegion::Polite)
    } else {
        pressed(face, said.to_owned(), look).on_press(App::init_repository)
    };
    row().key("git").w_full().child(face.key("init"))
}

/// What is under way, and since when. `None` for what the line of the pull request is about.
fn doing(app: &App, doing: Doing, way: &Underway, look: &Look) -> Option<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    let said = match doing.step {
        Step::Commit => texts.doing_commit,
        Step::Push => texts.doing_push,
        Step::Open => texts.doing_pull,
        Step::CatchUp => texts.doing_catch_up,
        Step::Pull => return None,
    };
    let (said, since) = match &way.hook {
        Some((hook, since)) => (texts.doing_hook.replacen("{}", hook, 1), *since),
        None if way.writing => (texts.doing_message.to_owned(), doing.since),
        None => (said.to_owned(), doing.since),
    };
    let since = duration(texts, app.now.saturating_sub(since));
    let since = text(since).key("since").font(font::TINY).color(t.muted_foreground);
    let line = signed(working(look, t.muted_foreground), &said, look).child(spacer()).child(since);
    let output = way.said.as_ref().map(|it| {
        let words = text(it.clone()).key("output").font(font::TINY.lh(14.0)).color(t.muted_foreground);
        // Below the words above it, beside the sign.
        row().w_full().pl(33.0).pr(11.0).pb(6.0).child(words.truncate().w_full().help(it.clone()))
    });
    let line = col().w_full().child(line).children(output);
    let line = line.role("status").label(said).live_region(LiveRegion::Polite).opacity(0.64);
    Some(row().key("git").w_full().radius(size::CONTROL_RADIUS).fill(faint(look)).child(line.key("doing")))
}

/// What went well a moment ago.
fn did(did: &Did, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let short = |it: &Commit| it.id.chars().take(7).collect::<String>();
    let (said, about) = match did {
        Did::Committed(it) => (texts.did_commit.replacen("{}", &short(it), 1), Some(it.title.clone())),
        Did::Pushed(Some(it), to) => {
            let said = texts.did_push_commit.replacen("{}", &short(it), 1);
            (said.replacen("{}", to, 1), Some(it.title.clone()))
        }
        Did::Pushed(None, to) => (texts.did_push.replacen("{}", to, 1), None),
        Did::Opened => (texts.did_pull.to_owned(), None),
        Did::CaughtUp { taken: 0, branch, .. } => {
            (texts.git_up_to_date.to_owned(), Some(texts.git_same.replacen("{}", branch, 1)))
        }
        Did::CaughtUp { branch, upstream, .. } => {
            let about = texts.git_updated.replacen("{}", branch, 1).replacen("{}", upstream, 1);
            (texts.git_pulled.to_owned(), Some(about))
        }
    };
    let about = about.map(|it| {
        text(it).key("about").font(font::TINY.lh(14.0)).color(t.muted_foreground).truncate().pt(2.0)
    });
    let words = col().key("words").w(0.0).min_w(0.0).grow(1.0);
    let words = words.child(title(&said, look).truncate()).children(about);
    let sign = icon(&icons::CHECK, size::ICON).color(t.success).a11y_hidden();
    row()
        .w_full()
        .min_h(size::DETAIL)
        .px(11.0)
        .py(6.0)
        .gap(10.0)
        .items_start()
        .radius(size::CONTROL_RADIUS)
        .child(row().key("sign").h(20.0).center_y().child(sign))
        .role("status")
        .label(said)
        .live_region(LiveRegion::Polite)
        .opacity(0.64)
        .child(words)
}

/// What comes next, with every step in a menu.
pub fn actions(side: Side<'_>, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    let texts = look.texts;
    let leaving = side.leaving?;
    let found = &leaving.found;
    if let Some(row) = leaving.doing.and_then(|it| doing(side.app, it, &leaving.way, look)) {
        return Some(row);
    }
    // Without a branch nothing goes to a server, but it can be committed.
    let detached = found.branch.is_none();
    let (ahead, server) = (!found.commits.is_empty(), found.remote.is_some());
    let behind = found.behind > 0;
    // Nothing half done is committed, and what names an agent as its author stays here.
    let halted = if leaving.busy() {
        Some(texts.git_busy.to_owned())
    } else if found.uncommitted && !side.can_commit() {
        Some(texts.because_running.to_owned())
    } else {
        None
    };
    let kept = commit::kept(leaving, texts);
    let asked = side.unmerged_pull().is_some_and(|it| it.state == PullState::Open);
    let onward = match (server && !behind && kept.is_none(), asked || found.onto.is_none()) {
        (false, _) => Onward::Stay,
        (true, true) => Onward::Push,
        (true, false) => Onward::Open,
    };
    let can_open = side.can_open_pull() && !found.uncommitted && !behind;
    let (act, why) = if detached {
        (Act::Commit(Onward::Stay), Some(texts.git_needs_branch.to_owned()))
    } else if found.uncommitted {
        (Act::Commit(onward), halted.clone())
    } else if !server {
        let empty = found.fresh.then(|| texts.git_no_commits.to_owned());
        (Act::Publish, halted.clone().or(empty).or_else(|| kept.clone()))
    } else if behind {
        (Act::CatchUp, halted.clone().or_else(|| ahead.then(|| texts.git_apart.to_owned())))
    } else if ahead {
        (Act::Push(onward), halted.clone().or_else(|| kept.clone()))
    } else if can_open {
        (Act::Open, halted.clone())
    } else if server && !asked && found.onto.is_some() && found.beyond.is_empty() {
        (Act::Push(Onward::Stay), Some(halted.clone().unwrap_or_else(|| texts.git_no_commits.to_owned())))
    } else {
        (Act::Commit(Onward::Stay), Some(halted.clone().unwrap_or_else(|| texts.git_done.to_owned())))
    };
    let github = found.github;
    let (said, sign_of) = match act {
        Act::CatchUp if ahead => (texts.git_sync, &icons::INFO_CIRCLE),
        _ => (act.name(texts), act.sign(github)),
    };
    let face = line(sign_of, said, look);
    let main = match &why {
        _ if leaving.did.is_some() => did(&leaving.did.as_ref()?.0, look),
        None => pressed(face, said.to_owned(), look).on_press(in_it(side, move |app| app.take_step(act))),
        Some(why) => waiting(face, said.to_owned(), why),
    };

    let not = |can: bool, why: &str| halted.clone().or_else(|| (!can).then(|| why.to_owned()));
    let late = |why: &str| behind.then(|| why.to_owned());
    let push = late(texts.git_behind_push).or_else(|| not(ahead, texts.git_no_commits)).or(kept.clone());
    let open_pull = late(texts.git_behind_pull).or_else(|| not(can_open, texts.git_no_pull));
    let steps = [
        ("commit", Act::Commit(Onward::Stay), not(found.uncommitted, texts.git_clean), true),
        ("push", Act::Push(Onward::Stay), push, server && !detached),
        ("pull", Act::Open, open_pull, server && !detached && !asked),
        ("publish", Act::Publish, not(!found.fresh, texts.git_no_commits).or(kept), !server && !detached),
    ];
    let note = if detached {
        Some(texts.git_detached)
    } else {
        (behind && !found.uncommitted).then_some(texts.git_behind)
    };
    if note.is_none() && steps.iter().all(|it| it.2.is_some() || !it.3) {
        let menu = closed_more(look).opacity(0.64);
        return Some(split("git", main, menu, false, look));
    }
    let (state, change): (_, fn(&mut App) -> &mut MenuState) = match side.within {
        None => (&side.app.details.git, |app| &mut app.details.git),
        Some(_) => (&side.app.beyond.steps, |app| &mut app.beyond.steps),
    };
    let open = state.is_open();
    let menu = Menu::new("git-actions")
        .label(texts.git_options)
        .trigger(more(texts.git_options, open, look))
        .open_state(state, change)
        .placement(Placement::BottomEnd)
        .gutter(4.0)
        .min_width(WIDE)
        .max_width(WIDE);
    let menu = steps.into_iter().filter(|it| it.3).fold(menu, |menu, (key, act, why, _)| {
        let name = if act == Act::Publish { texts.publish_repository_more } else { act.name(texts) };
        let item = item(name, sign(act.sign(github), look)).key(key);
        menu.item(match why {
            Some(why) => item.aria_disabled(true).help(why),
            None if act == Act::Commit(Onward::Stay) => {
                let within = side.within.map(str::to_owned);
                item.on_select_tx(move |app: &mut App, tx: &mut Tx| {
                    app.at(within.as_deref(), |app| app.start_commit(tx));
                })
            }
            None => item.on_select(in_it(side, move |app| app.take_step(act))),
        })
    });
    let menu = note.into_iter().fold(menu, |menu, said| {
        let said = text(said)
            .font(font::SMALL)
            .color(look.theme.t.warning_foreground)
            .wrap()
            .grow(1.0)
            .shrink()
            .min_w(0.0);
        menu.custom(row().key("note").w_full().px(8.0).py(6.0).child(said))
    });
    Some(split("git", main, menu.build(&look.theme.kit, layer), open, look))
}

/// How much was changed, and against what, leading to the changes.
fn changes(app: &App, look: &Look) -> Option<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let thread = app.thread()?;
    let (added, removed) = app.review.totals()?;
    let shared = app.repository_in_front().and_then(|it| it.branch.as_deref());
    let base = match thread.branch {
        Some(_) => thread.base.as_deref().or(shared).map(|it| format!("{} {it}", texts.against)),
        None => Some(texts.changes_here.to_owned()),
    };
    let count = |key: &str, sign: &str, count: usize, color| {
        let color = if count == 0 { theme.t.muted_foreground } else { color };
        text(format!("{sign}{count}")).key(key.to_owned()).font(COUNT).color(color)
    };
    let label = format!("{} +{added} −{removed}", texts.changes);
    let face = pressed(bare(sign(&icons::FILE_DIFF, look)), label, look);
    let face = match &base {
        Some(base) => face.help(base.clone()),
        None => face,
    };
    let said =
        row().key("about").w(0.0).min_w(0.0).grow(1.0).gap(6.0).center_y().child(title(texts.changes, look));
    let said = said.children(
        base.map(|it| text(it).key("base").font(NOTE).color(theme.t.muted_foreground).truncate().shrink()),
    );
    Some(
        face.key("changes")
            .on_press(|app: &mut App| {
                app.info = false;
                app.toggle_tab(Tab::Changes);
            })
            .child(said)
            .child(row().key("counts").gap(8.0).child(count("added", "+", added, theme.added)).child(count(
                "removed",
                "-",
                removed,
                theme.removed,
            ))),
    )
}
