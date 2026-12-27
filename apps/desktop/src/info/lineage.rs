//! Who gave the open thread its task and who works for it, and the team it leads.

use crucible_chat::Agent;
use crucible_kit::{Button, Dots, Kind, Look, Size, duration, so_far, working};
use crucible_proto::{Team, Thread, ThreadId, ToolState, TurnState};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Icon, Tx, col, icon, row, spacer, text};
use rune_kit::{Menu, MenuItem, Placement, Switch};

use super::lines::{NOTE, Part, bare, faint, folds, line, name, pressed, section, sign, split, wide};
use crate::app::App;
use crate::carry::{Carried, carries};
use crate::picker::effort_name;
use crate::tabs::Tab;
use crate::usage::model_name;

/// How high a line is that says something more below its name.
const TWO: f32 = 44.0;

/// The threads and the subagents around the open one. Those that are done are folded away.
pub fn threads(app: &App, look: &Look) -> Option<El> {
    let texts = look.texts;
    let open = app.open?;
    let works =
        |thread: ThreadId| app.state.turns.values().any(|it| it.thread == thread && it.state.is_active());
    // Those that belong to the open one can be shown beside it.
    let thread = |id: ThreadId, of: Option<ThreadId>, glyph: &'static Icon, key: String| {
        let known = app.state.threads.get(&id);
        let title = known.map_or(texts.new_thread, |it| crate::aside::title(app, it, look));
        let mark = if works(id) { running(Dots::Busy, look) } else { sign(glyph, look) };
        let account = known.and_then(|it| app.account_of(it));
        // What works for the open one says with what.
        let with = known.filter(|_| of == Some(open)).map(|it| {
            let model = model_name(account, it.model.as_deref(), texts);
            let effort = it.effort.as_deref().map(|it| effort_name(Some(it), texts));
            [Some(model), effort].into_iter().flatten().collect::<Vec<_>>().join(" · ")
        });
        let line = two(mark, name(title, look).shrink(), None, with, look);
        pressed(line, texts.open_task.replacen("{}", title, 1), look).key(key).on_press(
            move |app: &mut App, tx: &mut Tx| {
                if of.is_some() { app.open_aside(id, tx.mods()) } else { app.open(id) }
            },
        )
    };
    let parent = app
        .tasks
        .get(&open)
        .map(|it| thread(*it, None, &icons::CORNER_LEFT_UP, "from".into()).help(texts.task_given));
    let beside = app.thread().and_then(|it| it.side).filter(|it| app.state.threads.contains_key(it));
    let beside = beside.map(|it| thread(it, None, &icons::CORNER_LEFT_UP, "beside".into()));
    let from = app.branched_from().map(|it| {
        let line = thread(it.id, None, &icons::GIT_FORK, "origin".into());
        split("branched-from", line, merge_back(app, it, look), false, look)
    });
    let mut given: Vec<ThreadId> = app.tasks.iter().filter(|it| *it.1 == open).map(|it| *it.0).collect();
    given.sort();
    let (busy, done): (Vec<_>, Vec<_>) = given.into_iter().partition(|it| works(*it));
    let task = |id: ThreadId| {
        let line = thread(id, Some(open), &icons::AGENT, format!("task-{id}"));
        if works(id) { split(&format!("works-{id}"), line, stop(app, id, look), false, look) } else { line }
    };
    let agents = app.chat.agents(app.now);
    let (now, before): (Vec<_>, Vec<_>) = agents.iter().partition(|it| it.state == ToolState::Running);
    let count = busy.len() + now.len();
    let mut lines: Vec<El> = parent.into_iter().chain(from).chain(beside).collect();
    let branches = crate::bringing_back::branches(app, open).into_iter();
    lines.extend(branches.map(|it| thread(it, None, &icons::GIT_FORK, format!("branch-{it}"))));
    lines.extend(busy.into_iter().map(task));
    lines.extend(now.iter().map(|it| agent(it, look)));
    let previous = done.len() + before.len();
    if previous > 0 {
        let shown = app.details.previous;
        let count = text(previous.to_string()).key("count").font(font::SMALL);
        let chevron = if shown { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_RIGHT };
        let head = line(&icons::AGENT, texts.previous_agents, look)
            .child(spacer())
            .child(count.color(look.theme.t.muted_foreground))
            .child(icon(chevron, 14.0).color(look.theme.t.muted_foreground).a11y_hidden());
        lines.push(
            pressed(head, texts.previous_agents.to_owned(), look)
                .key("previous")
                .expanded(shown)
                .on_press(|app: &mut App| app.details.previous = !app.details.previous),
        );
        if shown {
            lines.extend(done.into_iter().map(task));
            lines.extend(before.iter().map(|it| agent(it, look)));
        }
    }
    let sides = app.side_chats(open).into_iter();
    lines.extend(sides.map(|it| thread(it, Some(open), &icons::MESSAGES_SQUARE, format!("side-{it}"))));
    if lines.is_empty() {
        return None;
    }
    let said = match count {
        0 => texts.lineage.to_owned(),
        count => texts.lineage_running.replacen("{}", &count.to_string(), 1),
    };
    let all = app.has_subagents().then(|| {
        let shown = app.panel.open && app.panel.shown == Tab::Subagents;
        let label = if shown { texts.close_panel } else { texts.show_subagents };
        let button =
            Button::sign(&icons::PANEL_RIGHT, label).kind(Kind::GhostMuted).size(Size::Xs).sign_size(14.0);
        let toggle = |app: &mut App| app.toggle_tab(Tab::Subagents);
        button.help(label).build(look, toggle).key("subagents").expanded(shown)
    });
    let heading = folds(app, Part::Lineage, &said, lines.len(), all, look);
    let lines = if app.part_folded(Part::Lineage) { Vec::new() } else { lines };
    section("lineage", std::iter::once(heading).chain(lines).collect())
}

/// At the end of the line of a thread that works for the open one, while the pointer is on it.
fn stop(app: &App, id: ThreadId, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    if app.state.turns.get(&id).is_some_and(|it| it.state == TurnState::Stopping) {
        return row().size(size::DETAIL, size::DETAIL).center().child(working(look, t.muted_foreground));
    }
    let sign = Button::sign(&icons::PLAYER_STOP_FILLED, texts.stop_subagent).kind(Kind::GhostMuted);
    let sign = sign.size(Size::Xs).ink(t.destructive).sign_size(12.0).help(texts.stop_subagent);
    let stop = sign.build(look, move |app: &mut App| app.stop_thread(id));
    stop.key("stop").group_opacity(0.0, 1.0)
}

/// At the end of the line of the thread that the open one branched off from.
fn merge_back(app: &App, to: &Thread, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let title = crate::aside::title(app, to, look);
    let face = row()
        .key("merge-back")
        .size(size::DETAIL, size::DETAIL)
        .center()
        .radius(size::CONTROL_RADIUS)
        .role("button")
        .label(texts.merge_back_to.replacen("{}", title, 1))
        .child(icon(&icons::GIT_MERGE, 12.0).color(t.muted_foreground).a11y_hidden());
    if !app.can_merge_back() {
        let face = face.opacity(size::OFF).cursor(Cursor::NotAllowed).disabled(true);
        return face.help(texts.merge_back_later);
    }
    face.hover_fill(faint(look))
        .cursor(Cursor::Pointer)
        .focusable(true)
        .help(texts.merge_back_help.replacen("{}", title, 1))
        .on_press(App::merge_back)
}

/// The light says what it does.
fn running(does: Dots, look: &Look) -> El {
    let mark = row().key("sign").size(size::ICON, size::ICON).center();
    mark.child(does.live(size::ICON, look.theme.t.muted_foreground)).a11y_hidden()
}

/// A subagent, with what it does now.
fn agent(agent: &Agent<'_>, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let (mark, state) = match agent.state {
        ToolState::Running => (running(agent.does, look), agent.step.unwrap_or(texts.todo_current)),
        ToolState::Failed => {
            let sign = Dots::Failed.still(size::ICON, theme.error);
            (sign, texts.failed)
        }
        ToolState::Cancelled => (Dots::Stopped.still(size::ICON, theme.t.muted_foreground), texts.cancelled),
        ToolState::Done => (Dots::Done.still(size::ICON, theme.t.muted_foreground), texts.todo_done),
    };
    let small = |it: String| text(it).font(font::TINY).color(theme.t.muted_foreground);
    let lasted = if agent.state == ToolState::Running { so_far } else { duration };
    let time = agent.took.map(|it| small(lasted(texts, it)).key("time"));
    let item = agent.item;
    let effort = agent.effort.map(|it| effort_name(Some(it), texts));
    let with = [agent.model.map(str::to_owned), effort, agent.step.map(str::to_owned)];
    let with = with.into_iter().flatten().collect::<Vec<_>>().join(" · ");
    let line = two(mark, name(agent.task, look).shrink(), time, (!with.is_empty()).then_some(with), look);
    let line = pressed(line, format!("{}: {state}", agent.task), look)
        .key(agent.call.to_owned())
        .on_press(move |app: &mut App| app.open_helper(item))
        .help(agent.task.to_owned());
    carries(line, Carried::Helper(item, agent.task.to_owned()), look)
}

/// A name with something at the end of its line, and below it what more there is to say.
fn two(mark: El, name: El, end: Option<El>, below: Option<String>, look: &Look) -> El {
    let Some(below) = below else {
        return bare(mark).child(name).children(end.map(|it| row().grow(1.0).justify_end().child(it)));
    };
    let first = row().w_full().gap(8.0).center_y().child(name).child(spacer()).children(end);
    let ink = look.theme.t.muted_foreground;
    let below = text(below).key("below").font(font::TINY).color(ink).truncate();
    bare(mark).h(TWO).child(col().key("lines").w(0.0).grow(1.0).min_w(0.0).gap(1.0).child(first).child(below))
}

/// Whether the thread may ask an advisor, and the team it leads. Known once the daemon said it.
pub fn team(app: &App, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let open = app.open?;
    let advised = app.advised.as_ref()?;
    let on = advised.contains(&open);
    let switch = Switch::new(on)
        .key("switch")
        .label(texts.with_advisor)
        .hide_label()
        .on_toggle(move |app: &mut App| app.advise(open, !on))
        .build(&theme.kit)
        .min_h(size::TARGET)
        .center_y();
    let advisor = line(&icons::BRAIN, texts.with_advisor, look)
        .key("advisor")
        .help(texts.with_advisor_detail)
        .child(spacer())
        .child(switch);
    let now = app.teams.get(&open).copied();
    let own = app.templated.get(&open);
    let said = |team: Option<Team>| match team {
        None => texts.team_alone,
        Some(Team::Frugal) => texts.team_frugal,
        Some(Team::Balanced) => texts.team_balanced,
        Some(Team::Thorough) => texts.team_thorough,
    };
    let current = own.cloned().unwrap_or_else(|| said(now).to_owned());
    let current = text(current).key("now").font(NOTE).color(theme.t.muted_foreground);
    let trigger = pressed(line(&icons::GIT_FORK, texts.team, look), texts.team.into(), look)
        .help(texts.team_detail)
        .child(spacer())
        .child(current.truncate().shrink())
        .child(icon(&icons::CHEVRON_DOWN, size::ICON).color(theme.t.muted_foreground).a11y_hidden());
    let menu = Menu::new("team")
        .label(texts.team)
        .trigger(trigger)
        .open_state(&app.team_menu, |app: &mut App| &mut app.team_menu)
        .placement(Placement::BottomEnd)
        .gutter(4.0)
        .min_width(wide(look))
        .max_width(wide(look));
    let all = std::iter::once(None).chain(Team::ALL.map(Some));
    let menu = all.fold(menu, |menu, team| {
        let key = team.map_or("alone".to_owned(), |it| format!("{it:?}").to_lowercase());
        let item = MenuItem::new(said(team)).key(key).checked(own.is_none() && team == now);
        menu.item(item.on_select(move |app: &mut App| app.lead(open, team, None)))
    });
    let menu = crate::templates::usable(app, open).into_iter().fold(menu, |menu, template| {
        let (name, base) = (template.name.clone(), template.base);
        let item = MenuItem::new(&template.name).key(format!("own-{name}")).checked(own == Some(&name));
        menu.item(item.on_select(move |app: &mut App| app.lead(open, Some(base), Some(name.clone()))))
    });
    section("team", vec![advisor, menu.build(&theme.kit, layer)])
}
