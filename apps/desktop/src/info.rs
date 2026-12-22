//! What there is to know about the open thread: where it works, what it changed, what is still to do and who
//! else works on it. A column beside the chat, or a menu where there is no room for one.

use crucible_chat::{Agent, Mark, Todo, gutter};
use crucible_kit::{
    KeepsFocus, Look, Texts, change_bars, counts, duration, file_name, icon_button, meter, working,
};
use crucible_proto::{Background, Context, PullState, ThreadId, Time, ToolState};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Icon, ScrollSpec, Tx, col, el, icon, row, spacer, text};
use rune_kit::{Menu, MenuItem, Placement, Popover, Switch};

use crate::app::App;
use crate::emblem::agent as sign;
use crate::{picker, pull};

/// What stays free between the lines of the chat and the box.
const CLEAR: f32 = 32.0;
/// The lines of the chat get no narrower beside it.
const LINES: f32 = 640.0;

/// Whether the box fits beside the lines of a chat this wide.
pub fn fits(pane: f32) -> bool {
    lines_end(pane) - gutter(pane) >= LINES
}

/// Whether the user wants it beside the open thread.
pub fn shown(app: &App) -> bool {
    app.open.is_some_and(|it| !app.bare.contains(&it))
}

fn lines_end(pane: f32) -> f32 {
    pane - size::INFO - size::INFO_GAP - CLEAR
}

/// How much of the pane the chat is centred in, so that its lines, at most `most` wide, end before the box. That is
/// all of it as long as they do anyway.
pub fn lane(pane: f32, most: f32) -> f32 {
    let (side, end) = (gutter(pane), lines_end(pane));
    let lines = most.min(end - side);
    2.0 * ((pane - lines) / 2.0).min(end - lines) + lines
}

/// A box of its own above the right side of a chat this wide and high, as high as what is in it.
pub fn column(app: &App, look: &Look, pane: f32, high: f32, layer: &mut Vec<El>) -> El {
    let theme = &look.theme;
    let content = col().key("scroll").w_full().min_h(0.0).shrink().scroll(ScrollSpec::default());
    let card = col()
        .key("info")
        .w(size::INFO)
        .min_h(0.0)
        .shrink()
        .radius(size::BOX_RADIUS)
        .clip_rounded(size::BOX_RADIUS)
        .fill(theme.panel)
        .border(1.0, theme.line)
        .role("complementary")
        .label(look.texts.info)
        .child(content.child(sections(app, look, layer)));
    col()
        .key("info-side")
        .absolute(pane - size::INFO - size::INFO_GAP, size::INFO_GAP)
        .w(size::INFO)
        .h((high - 2.0 * size::INFO_GAP).max(0.0))
        .child(card)
}

/// The same as a menu at `button`, where there is no room beside the chat.
pub fn menu(app: &App, look: &Look, button: El, layer: &mut Vec<El>) -> El {
    // What it opens in turn lies above it.
    let mut above = Vec::new();
    let content = col()
        .key("info")
        .w_full()
        .max_h(480.0)
        .min_h(0.0)
        .shrink()
        .scroll(ScrollSpec::default())
        .child(sections(app, look, &mut above));
    let menu = Popover::new("info-menu")
        .label(look.texts.info)
        .trigger(button)
        .open(app.info)
        .on_close(|app: &mut App| app.info = false)
        .close_on_escape(true)
        .placement(Placement::BottomEnd)
        .width(size::INFO)
        .child(content)
        .build(&look.theme.kit, layer);
    layer.extend(above);
    menu
}

fn sections(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let todos = app.chat.todos();
    let agents = app.chat.agents(app.now);
    let parts = [
        Some(place(app, look, layer)),
        git(app, look),
        runner(app, look).map(|it| it.key("runner")),
        running(app, look),
        (!todos.is_empty()).then(|| {
            let done = todos.iter().filter(|it| it.mark == Mark::Done).count();
            let count = format!("{done}/{}", todos.len());
            let lines =
                todos.iter().enumerate().map(|(index, it)| todo(app, it, look).key(index.to_string()));
            let full = done as f32 / todos.len() as f32;
            let progress = row()
                .key("done")
                .w_full()
                .px(8.0)
                .pt(6.0)
                .pb(4.0)
                .child(meter(look, full, look.theme.accent).key("bar"));
            group(look.texts.todo, &count, std::iter::once(progress).chain(lines).collect(), look)
                .key("todos")
        }),
        (!agents.is_empty()).then(|| {
            let count = agents.len().to_string();
            let lines = agents.iter().map(|it| agent(it, look)).collect();
            group(look.texts.subagents, &count, lines, look).key("agents")
        }),
        tasks(app, look, layer),
        files(app, look).map(|it| it.key("changed")),
    ];
    let line = |at: usize| el().key(format!("line-{at}")).w_full().h(1.0).fill(look.theme.line);
    let parts = parts.into_iter().flatten().enumerate().flat_map(|(at, part)| {
        let part = part.px(8.0).py(8.0);
        (at > 0).then(|| line(at)).into_iter().chain([part])
    });
    col().key("sections").w_full().children(parts)
}

/// Who gave this thread its task, and the tasks it gave, each leading to its thread.
fn tasks(app: &App, look: &Look, layer: &mut Vec<El>) -> Option<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let open = app.open?;
    let name = |thread: ThreadId| {
        let title = app.state.threads.get(&thread).map(|it| it.title.as_str()).unwrap_or_default();
        if title.is_empty() { texts.new_thread.to_owned() } else { title.to_owned() }
    };
    let to = |thread: ThreadId, glyph: &'static Icon, said: String, key: String| {
        let label = texts.open_task.replacen("{}", &name(thread), 1);
        let busy = app.state.turns.values().any(|it| it.thread == thread && it.state.is_active());
        let line = line(glyph, &said, look).children(busy.then(|| working(look, theme.muted).key("busy")));
        pressed(line, label, look).key(key).on_press(move |app: &mut App, _: &mut Tx| app.open(thread))
    };
    let from = app.tasks.get(&open).map(|parent| {
        let said = texts.task_from.replacen("{}", &name(*parent), 1);
        to(*parent, &icons::ARROW_UP, said, "from".into()).help(texts.task_given)
    });
    let mut given: Vec<ThreadId> = app.tasks.iter().filter(|it| *it.1 == open).map(|it| *it.0).collect();
    given.sort();
    let count = given.len();
    let given = given.into_iter().map(|child| to(child, &icons::ROBOT, name(child), format!("task-{child}")));
    // Known once the daemon said it.
    let advisor = app.advised.as_ref().map(|advised| {
        let on = advised.contains(&open);
        let switch = Switch::new(on)
            .key("switch")
            .label(texts.with_advisor)
            .hide_label()
            .on_toggle(move |app: &mut App| app.advise(open, !on))
            .build(&theme.kit)
            .min_h(size::TARGET)
            .center_y();
        line(&icons::BRAIN, texts.with_advisor, look)
            .key("advisor")
            .help(texts.with_advisor_detail)
            .child(spacer())
            .child(switch)
    });
    // Known with the advisors.
    let team = app.advised.as_ref().map(|_| {
        let now = app.teams.get(&open).copied();
        let own = app.templated.get(&open);
        let name = |team: Option<crucible_proto::Team>| match team {
            None => texts.team_alone,
            Some(crucible_proto::Team::Frugal) => texts.team_frugal,
            Some(crucible_proto::Team::Balanced) => texts.team_balanced,
            Some(crucible_proto::Team::Thorough) => texts.team_thorough,
        };
        let trigger = pressed(line(&icons::GIT_FORK, texts.team, look), texts.team.into(), look)
            .help(texts.team_detail)
            .child(spacer())
            .child(
                text(own.cloned().unwrap_or_else(|| name(now).to_owned()))
                    .key("now")
                    .font(font::UI)
                    .color(theme.muted),
            )
            .child(icon(&icons::CHEVRON_DOWN, 12.0).color(theme.muted).a11y_hidden());
        let menu = Menu::new("team")
            .label(texts.team)
            .trigger(trigger)
            .open_state(&app.team_menu, |app: &mut App| &mut app.team_menu);
        let all = std::iter::once(None).chain(crucible_proto::Team::ALL.map(Some));
        let menu = all.fold(menu, |menu, team| {
            let key = team.map_or("alone".to_owned(), |it| format!("{it:?}").to_lowercase());
            let item = MenuItem::new(name(team)).key(key).checked(own.is_none() && team == now);
            menu.item(item.on_select(move |app: &mut App| app.lead(open, team, None)))
        });
        crate::templates::usable(app, open)
            .into_iter()
            .fold(menu, |menu, template| {
                let (name, base) = (template.name.clone(), template.base);
                let item =
                    MenuItem::new(&template.name).key(format!("own-{name}")).checked(own == Some(&name));
                menu.item(item.on_select(move |app: &mut App| app.lead(open, Some(base), Some(name.clone()))))
            })
            .build(&theme.kit, layer)
    });
    let lines: Vec<El> = advisor.into_iter().chain(team).chain(from).chain(given).collect();
    let count = if count > 0 { count.to_string() } else { String::new() };
    (!lines.is_empty()).then(|| group(texts.tasks, &count, lines, look).key("tasks"))
}

/// Lines below what they are about.
fn group(name: &str, count: &str, lines: Vec<El>, look: &Look) -> El {
    let word = |it: &str, font| text(it.to_owned()).font(font).color(look.theme.muted);
    let heading = row()
        .key("heading")
        .w_full()
        .h(20.0)
        .px(8.0)
        .center_y()
        .child(word(name, font::SMALL_MEDIUM).key("name"))
        .child(spacer())
        .child(word(count, font::SMALL).key("count"));
    col().w_full().gap(4.0).child(heading).child(col().key("lines").w_full().children(lines))
}

/// Who works here, with which model, and how full its memory of the conversation is.
fn runner(app: &App, look: &Look) -> Option<El> {
    let theme = &look.theme;
    let account = app.account()?;
    let word = |it: String| text(it).font(font::UI).color(theme.muted).truncate().shrink();
    let model = picker::current(app).map(|it| it.name.clone());
    let effort = app.setup().effort.map(|it| picker::effort_name(Some(&it), look.texts));
    let works = model.into_iter().chain(effort).collect::<Vec<_>>().join(" · ");
    let who = row()
        .key("who")
        .w_full()
        .h(size::ROW)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .child(sign(&account.provider, look, 18.0))
        .child(text(account.name.clone()).key("name").font(font::UI).color(theme.text).truncate().shrink())
        .child(spacer())
        .child(word(works).key("works"));
    let context = app.chat.context().map(|it| context(it, look).key("context"));
    Some(group(look.texts.agent, "", std::iter::once(who).chain(context).collect(), look))
}

/// How full the model's memory of the conversation is. It is a colour of its own once little is left.
fn context(context: Context, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let word = |it: String| text(it).font(font::SMALL).color(theme.muted);
    let used = tokens(context.used, texts);
    let size = context.size.filter(|it| *it > 0);
    let said = size.map_or(used.clone(), |size| format!("{used} {} {}", texts.of, tokens(size, texts)));
    let full = size.map(|size| (context.used as f32 / size as f32).min(1.0));
    let color = |full: f32| if full > 0.8 { theme.attention } else { theme.accent };
    col()
        .w_full()
        .px(8.0)
        .pt(4.0)
        .pb(8.0)
        .gap(6.0)
        .radius(size::CONTROL_RADIUS)
        .hover_fill(theme.raised)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{}: {said}", texts.context))
        .focusable(true)
        .on_press(|app: &mut App| {
            app.info = false;
            app.toggle_context();
        })
        .child(
            row()
                .key("said")
                .w_full()
                .child(word(texts.context.to_owned()).key("name"))
                .child(spacer())
                .child(word(said).key("count")),
        )
        .children(full.map(|it| meter(look, it, color(it)).key("bar")))
}

/// The files that this thread changed, each of which leads to its changes.
fn files(app: &App, look: &Look) -> Option<El> {
    const MOST: usize = 8;
    let files = app.review.files();
    let count = files.len();
    let mut lines: Vec<El> = files
        .take(MOST)
        .enumerate()
        .map(|(index, (path, added, removed))| {
            row()
                .key(format!("file-{index}"))
                .w_full()
                .h(size::STEP)
                .px(8.0)
                .gap(6.0)
                .center_y()
                .radius(size::CONTROL_RADIUS)
                .hover(look.theme.raised)
                .cursor(Cursor::Pointer)
                .role("button")
                .label(format!("{path} +{added} −{removed}"))
                .help(path.to_owned())
                .focusable(true)
                .hover_group()
                .on_press(move |app: &mut App, tx: &mut Tx| {
                    app.info = false;
                    if !app.reviewing {
                        app.toggle_review();
                    }
                    app.review.go_to(index, tx);
                })
                .children(file_name(look, path))
                .child(spacer())
                .child(change_bars(look, added, removed))
        })
        .collect();
    if count > MOST {
        let said = format!("{} {}", count - MOST, look.texts.more_files);
        let more = text(said).key("more").font(font::SMALL).color(look.theme.muted).px(8.0).py(4.0);
        lines.push(more);
    }
    (count > 0).then(|| group(look.texts.changes, &count.to_string(), lines, look))
}

/// As short as it can be said: `950`, `123k` or `1.2M`.
pub fn tokens(count: u64, texts: &Texts) -> String {
    match count {
        0..1_000 => count.to_string(),
        1_000..9_950 => {
            let tenths = (count + 50) / 100;
            match tenths % 10 {
                0 => format!("{}k", tenths / 10),
                rest => format!("{}{}{rest}k", tenths / 10, texts.decimal_point),
            }
        }
        9_950..999_500 => format!("{}k", (count + 500) / 1_000),
        _ => {
            let tenths = (count + 50_000) / 100_000;
            match tenths % 10 {
                0 => format!("{}M", tenths / 10),
                rest => format!("{}{}{rest}M", tenths / 10, texts.decimal_point),
            }
        }
    }
}

fn line(glyph: &'static Icon, said: &str, look: &Look) -> El {
    bare(glyph, look).child(title(said, look).truncate().shrink())
}

fn title(said: &str, look: &Look) -> El {
    text(said.to_owned()).key("said").font(font::UI_MEDIUM).color(look.theme.text)
}

fn bare(glyph: &'static Icon, look: &Look) -> El {
    row()
        .w_full()
        .h(size::DETAIL)
        .px(10.0)
        .gap(10.0)
        .center_y()
        .radius(size::CONTROL_RADIUS)
        .child(icon(glyph, size::ICON).color(look.theme.muted).key("sign").a11y_hidden())
}

fn pressed(line: El, label: String, look: &Look) -> El {
    line.hover_fill(look.theme.raised).cursor(Cursor::Pointer).role("button").label(label).focusable(true)
}

/// A line with a menu at its end, for the other things that can be done there. They light up as one.
fn split(key: &str, line: El, menu: El) -> El {
    row()
        .key(key.to_owned())
        .w_full()
        .center_y()
        .child(line.key("main").w(0.0).grow(1.0).min_w(0.0))
        .child(menu)
}

fn more(look: &Look, label: &str) -> El {
    row()
        .size(size::DETAIL, size::DETAIL)
        .center()
        .radius(size::CONTROL_RADIUS)
        .hover_fill(look.theme.raised)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(label.to_owned())
        .help(label.to_owned())
        .focusable(true)
        .child(icon(&icons::CHEVRON_DOWN, 14.0).color(look.theme.muted).a11y_hidden())
}

/// Where the thread works, and what can be started there.
fn place(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let thread = app.thread();
    let own = thread.is_some_and(|it| it.branch.is_some());
    let folder = line(&icons::FOLDER, if own { texts.own_worktree } else { texts.project_folder }, look);
    let folder = match thread {
        Some(thread) => folder.help(thread.workdir.clone()),
        None => folder,
    };
    let away = thread.filter(|it| app.can_move_thread(it.id)).map(|it| {
        let id = it.id;
        icon_button(look, &icons::ARROWS_EXCHANGE, texts.move_thread)
            .key("move")
            .size(size::DETAIL, size::DETAIL)
            .on_press(move |app: &mut App| app.ask_to_move(id))
    });
    let over = thread.filter(|it| app.can_hand_over(it.id)).map(|it| {
        let id = it.id;
        icon_button(look, &icons::SERVER, texts.hand_over_thread)
            .key("hand-over")
            .size(size::DETAIL, size::DETAIL)
            .on_press(move |app: &mut App| app.ask_to_hand_over(id))
    });
    let folder = folder.pr(0.0).child(spacer()).children(away).children(over);
    col()
        .key("place")
        .w_full()
        .child(folder.key("folder"))
        .children(app.elsewhere().is_none().then(|| opener(app, look, layer)))
        .children(app.acts_in().map(|_| acts(app, look, layer)))
}

/// Opens the folder in the editor that was chosen last.
fn opener(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let Some(editor) = app.editor() else {
        return pressed(line(&icons::EXTERNAL_LINK, texts.open_folder, look), texts.open_folder.into(), look)
            .key("open")
            .on_press(|app: &mut App, tx: &mut Tx| app.open_folder(None, tx));
    };
    let said = texts.open_with.replace("{}", editor.kind.name());
    let main = pressed(line(&icons::CODE, &said, look), said.clone(), look)
        .on_press(|app: &mut App, tx: &mut Tx| app.open_folder(app.editor().map(|it| it.kind), tx));
    let menu = Menu::new("open-with")
        .label(texts.open_in)
        .trigger(more(look, texts.open_in))
        .open_state(&app.editor_menu, |app: &mut App| &mut app.editor_menu);
    let menu = app.editors.iter().fold(menu, |menu, it| {
        let kind = it.kind;
        let open = move |app: &mut App, tx: &mut Tx| app.open_folder(Some(kind), tx);
        menu.item(MenuItem::new(kind.name()).key(kind.name()).on_select_tx(open))
    });
    let folder = MenuItem::new(texts.open_folder).key("folder");
    let menu = menu
        .separator()
        .item(folder.on_select_tx(|app: &mut App, tx: &mut Tx| app.open_folder(None, tx)))
        .build(&look.theme.kit, layer);
    split("open", main, menu)
}

/// Starts the first action of the project, with the others in a menu.
fn acts(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let texts = look.texts;
    let Some(first) = app.actions().first() else {
        return pressed(line(&icons::PLUS, texts.add_action, look), texts.add_action.into(), look)
            .key("act")
            .on_press(|app: &mut App, tx: &mut Tx| app.edit_own_actions(tx));
    };
    let main = pressed(line(&icons::TERMINAL_2, &first.name, look), first.name.clone(), look)
        .help(first.command.clone())
        .on_press(|app: &mut App, tx: &mut Tx| app.run_action(0, tx));
    let menu = Menu::new("actions")
        .label(texts.project_actions)
        .trigger(more(look, texts.project_actions))
        .open_state(&app.action_menu, |app: &mut App| &mut app.action_menu);
    let menu = app.actions().iter().enumerate().fold(menu, |menu, (at, it)| {
        let run = move |app: &mut App, tx: &mut Tx| app.run_action(at, tx);
        menu.item(MenuItem::new(it.name.clone()).key(format!("action-{at}")).on_select_tx(run))
    });
    let edit = MenuItem::new(texts.edit_actions).key("edit");
    let menu = menu
        .separator()
        .item(edit.on_select_tx(|app: &mut App, tx: &mut Tx| app.edit_own_actions(tx)))
        .build(&look.theme.kit, layer);
    split("act", main, menu)
}

/// The branch, its pull request, and what has not left the folder yet.
fn git(app: &App, look: &Look) -> Option<El> {
    let (theme, texts) = (&look.theme, look.texts);
    let thread = app.thread()?;
    let project = thread.project;
    let shared = project.and_then(|it| app.repositories.get(&it)?.as_ref()?.branch.as_deref());
    let branch = thread.branch.as_deref().or(shared).map(|it| {
        let name = it.to_owned();
        pressed(line(&icons::GIT_BRANCH, it, look), format!("{}: {it}", texts.copy_branch), look)
            .key("branch")
            .help(format!("{it}\n{}", texts.copy_branch))
            .on_press(move |_: &mut App, tx: &mut Tx| tx.copy(name.clone()))
    });
    let changes = app.review.totals().map(|(added, removed)| {
        let said = if added + removed == 0 { texts.no_changes } else { texts.changes };
        let base = thread.branch.as_ref().and(thread.base.as_deref().or(shared));
        let base = base.filter(|_| added + removed > 0).map(|it| format!("{} {it}", texts.against));
        // What the changes are compared with stands beside them where it fits, and is said on hover otherwise.
        let words = |it: &str| rune::text::measure(it, &[], font::UI, None).0;
        let counted = words(&format!("+{added} −{removed}")) + 16.0;
        let fits = base.as_deref().is_some_and(|it| words(said) + words(it) + counted + 64.0 <= size::INFO);
        let help = base.clone().filter(|_| !fits);
        let base = base.filter(|_| fits).map(|it| text(it).key("base").font(font::UI).color(theme.muted));
        let face = pressed(
            bare(&icons::FILE_TEXT, look).child(title(said, look)),
            format!("{} +{added} −{removed}", texts.changes),
            look,
        );
        let face = match help {
            Some(help) => face.help(help),
            None => face,
        };
        face.key("changes")
            .on_press(|app: &mut App| {
                app.info = false;
                app.toggle_review();
            })
            .children(base)
            .child(spacer())
            .children(counts(look, added, removed))
    });
    let lines: Vec<El> =
        [branch, pull::line(app, look), leaving(app, look), changes].into_iter().flatten().collect();
    (!lines.is_empty()).then(|| col().key("git").w_full().children(lines))
}

/// What comes next on the way to the server: a commit, or a push.
fn leaving(app: &App, look: &Look) -> Option<El> {
    let texts = look.texts;
    let leaving = app.leaving.as_ref()?;
    let found = &leaving.found;
    found.branch.as_ref()?;
    if found.uncommitted {
        let line = line(&icons::CHECK, texts.commit, look).key("commit");
        let ready = app.can_commit();
        return Some(if ready {
            pressed(line, texts.commit.into(), look).on_press(App::start_commit)
        } else {
            line.opacity(0.5)
        });
    }
    found.remote.as_ref()?;
    let count = found.commits.len();
    let line = line(&icons::ARROW_UP, texts.push, look).key("push");
    let signed = found.commits.iter().any(|it| it.credits_agent);
    // Once everything is there, the pull request is next.
    if app.can_open_pull() && !leaving.busy {
        let line = self::line(&icons::GIT_PULL_REQUEST, texts.create_pull, look).key("create-pull");
        return Some(pressed(line, texts.create_pull.into(), look).on_press(App::start_pull));
    }
    if count == 0 && !leaving.busy && app.unmerged_pull().is_some_and(|it| it.state == PullState::Open) {
        let line = self::line(&icons::GIT_MERGE, texts.merge, look).key("merge");
        return Some(pressed(line, texts.merge.into(), look).on_press(App::start_merge));
    }
    if count == 0 || signed || leaving.busy {
        return Some(line.opacity(0.5));
    }
    let many = text(count.to_string()).key("count").font(font::UI).color(look.theme.muted);
    Some(pressed(line, (texts.unpushed)(count), look).on_press(App::push).child(spacer()).child(many))
}

fn todo(app: &App, todo: &Todo<'_>, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let circle = || el().size(12.0, 12.0).radius(6.0).border(1.5, theme.muted);
    let (mark, state) = match todo.mark {
        Mark::Done => (icon(&icons::CHECK, size::ICON).color(theme.muted), texts.todo_done),
        Mark::Current if app.chat.working() => (working(look, theme.accent), texts.todo_current),
        Mark::Current | Mark::Open => (circle(), texts.todo_open),
    };
    // Agents write Markdown here too, of which only the marks for code occur.
    let said = todo.text.replace('`', "");
    let color = if todo.mark == Mark::Done { theme.muted } else { theme.text };
    row()
        .w_full()
        .px(8.0)
        .py(4.0)
        .gap(8.0)
        .role("listitem")
        .label(format!("{state}: {said}"))
        .child(row().key("mark").size(size::ICON, 20.0).center().child(mark).a11y_hidden())
        .child(text(said).key("text").font(font::UI).color(color).wrap().grow(1.0).shrink())
}

fn agent(agent: &Agent<'_>, look: &Look) -> El {
    let theme = &look.theme;
    let muted = |it: &str| text(it.to_owned()).font(font::SMALL).color(theme.muted);
    let mark = match agent.state {
        ToolState::Running => working(look, theme.accent),
        ToolState::Failed => {
            icon(&icons::ALERT_TRIANGLE, size::ICON).color(theme.error).label(look.texts.failed)
        }
        ToolState::Cancelled => icon(&icons::X, size::ICON).color(theme.muted).label(look.texts.cancelled),
        ToolState::Done => icon(&icons::CHECK, size::ICON).color(theme.muted).label(look.texts.todo_done),
    };
    let task = text(agent.task.to_owned()).key("task").font(font::UI).color(theme.text).truncate().shrink();
    let said = row()
        .key("line")
        .w_full()
        .gap(8.0)
        .child(task)
        .child(spacer())
        .children(agent.took.map(|it| muted(&duration(look.texts, it)).key("time")));
    let step = agent.step.filter(|_| agent.state == ToolState::Running);
    row()
        .key(agent.call.to_owned())
        .w_full()
        .px(8.0)
        .py(4.0)
        .gap(8.0)
        .child(row().key("mark").size(size::ICON, 20.0).center().child(mark))
        .child(
            col()
                .key("about")
                .grow(1.0)
                .min_w(0.0)
                .child(said)
                .children(step.map(|it| muted(it).key("step").truncate())),
        )
}

/// What goes on in the background, and servers that were started in another way.
fn running(app: &App, look: &Look) -> Option<El> {
    let tasks = app.thread().map_or(&[][..], |it| &it.background);
    // A server on another computer is not reached by an address of this one.
    let far = app.elsewhere().is_some();
    let owners: Vec<Option<usize>> = app.servers.iter().map(|it| started_by(tasks, it.since)).collect();
    let tasks = tasks.iter().enumerate().map(|(index, task)| {
        let own = app.servers.iter().zip(&owners).filter(|it| *it.1 == Some(index));
        let ports: Vec<u16> = own.flat_map(|it| it.0.ports.iter().copied()).filter(|_| !far).collect();
        let time = (ports.is_empty() && task.since > 0)
            .then(|| duration(look.texts, app.now.saturating_sub(task.since)));
        let id = task.id.clone();
        going_on(&task.id, &task.title, &ports, time, look, move |app| app.stop_background(id.clone()))
    });
    let others = app.servers.iter().zip(&owners).filter(|it| it.1.is_none()).map(|(program, _)| {
        let (key, it) = (format!("program-{}", program.pid), program.clone());
        let ports = if far { &[][..] } else { &program.ports };
        going_on(&key, &program.name, ports, None, look, move |app| app.end_program(&it))
    });
    let lines: Vec<El> = tasks.chain(others).collect();
    let count = lines.len().to_string();
    (!lines.is_empty()).then(|| group(look.texts.in_background, &count, lines, look).key("background"))
}

/// The task that a program most likely belongs to: the one that began closest to it. Agents do not say it.
fn started_by(tasks: &[Background], since: Time) -> Option<usize> {
    let near = |it: &Background| since + 3_000 >= it.since && since <= it.since + 15_000;
    let near = tasks.iter().enumerate().filter(|it| near(it.1));
    near.min_by_key(|it| it.1.since.abs_diff(since)).map(|it| it.0)
}

/// Something that runs, where it can be reached, and a button that ends it.
fn going_on(
    key: &str,
    name: &str,
    ports: &[u16],
    time: Option<String>,
    look: &Look,
    stop: impl Fn(&mut App) + 'static,
) -> El {
    let theme = &look.theme;
    let stop = row()
        .key("stop")
        .size(size::TARGET, size::TARGET)
        .center()
        .radius(4.0)
        .hover(theme.raised)
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{}: {name}", look.texts.stop))
        .help(look.texts.stop)
        .keeps_focus()
        .child(icon(&icons::X, 14.0).color(theme.muted).a11y_hidden())
        .on_press(stop);
    let ports = ports.iter().map(|port| {
        let port = *port;
        row()
            .key(format!("port-{port}"))
            .h(size::TARGET)
            .px(4.0)
            .center_y()
            .radius(4.0)
            .hover(theme.raised)
            .cursor(Cursor::Pointer)
            .role("link")
            .label(format!("{}: {port}", look.texts.open_port))
            .help(look.texts.open_port)
            .focusable(true)
            .child(text(format!(":{port}")).font(font::SMALL).color(theme.text))
            .on_press(move |app: &mut App, tx: &mut Tx| {
                app.open_in_browser(format!("http://localhost:{port}"), tx)
            })
    });
    row()
        .key(key.to_owned())
        .w_full()
        .h(size::STEP)
        .pl(8.0)
        .pr(6.0)
        .gap(8.0)
        .center_y()
        .role("listitem")
        .child(row().key("mark").size(size::ICON, 20.0).center().child(working(look, theme.accent)))
        .child(
            text(name.to_owned()).key("title").font(font::UI).color(theme.text).truncate().grow(1.0).shrink(),
        )
        .children(ports)
        .children(time.map(|it| text(it).key("time").font(font::SMALL).color(theme.muted)))
        .child(stop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_belongs_to_the_task_that_began_with_it() {
        let task = |since| Background { id: String::new(), title: String::new(), since };
        let tasks = [task(10_500), task(13_000), task(90_000)];
        // The start of a program is only known to the second.
        assert_eq!(started_by(&tasks, 10_000), Some(0));
        assert_eq!(started_by(&tasks, 14_000), Some(1));
        assert_eq!(started_by(&tasks, 60_000), None);
    }

    #[test]
    fn tokens_are_said_in_short() {
        let german = Texts::of(Some("de"));
        let cases = [
            (950, "950"),
            (1_499, "1,5k"),
            (1_020, "1k"),
            (9_960, "10k"),
            (123_456, "123k"),
            (999_500, "1M"),
            (1_240_000, "1,2M"),
        ];
        for (count, said) in cases {
            assert_eq!(tokens(count, german), said);
        }
    }
}
