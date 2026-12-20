//! What there is to know about the open thread: where it works, what it changed, what is still to do and who
//! else works on it. A column beside the chat, or a menu where there is no room for one.

use crucible_chat::{Agent, Mark, Todo, duration};
use crucible_kit::{Look, Texts, change_bars, counts, file_name, icon_button, meter, working};
use crucible_proto::{Background, Context, Time, ToolState};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Icon, ScrollSpec, Tx, col, el, icon, row, spacer, text};
use rune_kit::{Placement, Popover};

use crate::app::App;
use crate::emblem::agent as sign;
use crate::picker;

/// Whether the column fits beside the chat on a card this wide.
pub fn fits(app: &App, room: f32) -> bool {
    app.open.is_some() && !app.reviewing && room >= size::INFO_FROM
}

pub fn column(app: &App, look: &Look) -> El {
    col()
        .key("info")
        .w(size::INFO)
        .h_full()
        .px(10.0)
        .pt(8.0)
        .pb(24.0)
        .scroll(ScrollSpec::default())
        .role("complementary")
        .label(look.texts.info)
        .child(sections(app, look))
}

/// The button for the menu, and the menu while it is open.
pub fn menu(app: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let content = col()
        .key("info")
        .w_full()
        .max_h(480.0)
        .min_h(0.0)
        .shrink()
        .scroll(ScrollSpec::default())
        .child(sections(app, look));
    Popover::new("info-menu")
        .label(look.texts.info)
        .trigger(icon_button(look, &icons::INFO_CIRCLE, look.texts.info).on_press(App::toggle_info))
        .open(app.info)
        .on_close(|app: &mut App| app.info = false)
        .close_on_escape(true)
        .placement(Placement::BottomEnd)
        .width(size::INFO)
        .child(content)
        .build(&look.theme.kit, layer)
}

fn sections(app: &App, look: &Look) -> El {
    let todos = app.chat.todos();
    let agents = app.chat.agents(app.now);
    let parts = [
        Some(group(look.texts.environment, "", vec![place(app, look)], look).key("place")),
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
        files(app, look).map(|it| it.key("changed")),
    ];
    col().key("sections").w_full().gap(20.0).children(parts.into_iter().flatten())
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

/// Where the thread works, and what is different there.
fn place(app: &App, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let line = |glyph: &'static Icon, said: &str| {
        row()
            .w_full()
            .h(size::STEP)
            .px(8.0)
            .gap(8.0)
            .center_y()
            .child(icon(glyph, size::ICON).color(theme.muted).a11y_hidden())
            .child(text(said.to_owned()).key("said").font(font::UI).color(theme.text).truncate().shrink())
    };
    let thread = app.thread();
    let own = thread.and_then(|it| it.branch.as_deref());
    let project = thread.and_then(|it| it.project);
    let shared = project.and_then(|it| app.repositories.get(&it)?.as_ref()?.branch.as_deref());
    let folder = line(&icons::FOLDER, if own.is_some() { texts.own_worktree } else { texts.project_folder });
    let folder = match thread {
        Some(thread) => folder.help(thread.workdir.clone()),
        None => folder,
    };
    let away = thread.filter(|it| app.can_move_thread(it.id)).map(|it| {
        let id = it.id;
        row()
            .key("move")
            .size(size::TARGET, size::TARGET)
            .center()
            .radius(4.0)
            .hover(theme.raised)
            .cursor(Cursor::Pointer)
            .role("button")
            .label(texts.move_thread)
            .help(texts.move_thread)
            .focusable(true)
            .child(icon(&icons::ARROWS_EXCHANGE, 14.0).color(theme.muted).a11y_hidden())
            .on_press(move |app: &mut App| app.ask_to_move(id))
    });
    let folder = folder.pr(6.0).child(spacer()).children(away);
    let changes = app.review.totals().map(|(added, removed)| {
        line(&icons::FILE_TEXT, if added + removed == 0 { texts.no_changes } else { texts.changes })
            .key("changes")
            .radius(size::CONTROL_RADIUS)
            .hover_fill(theme.raised)
            .cursor(Cursor::Pointer)
            .role("button")
            .label(format!("{} +{added} −{removed}", texts.changes))
            .focusable(true)
            .on_press(|app: &mut App| {
                app.info = false;
                app.toggle_review();
            })
            .child(spacer())
            .children(counts(look, added, removed))
    });
    col()
        .key("where")
        .w_full()
        .child(folder.key("folder"))
        .children(own.or(shared).map(|it| line(&icons::GIT_BRANCH, it).help(it.to_owned()).key("branch")))
        .children(changes)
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
        .children(agent.time.as_deref().map(|it| muted(it).key("time")));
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
    let owners: Vec<Option<usize>> = app.servers.iter().map(|it| started_by(tasks, it.since)).collect();
    let tasks = tasks.iter().enumerate().map(|(index, task)| {
        let own = app.servers.iter().zip(&owners).filter(|it| *it.1 == Some(index));
        let ports: Vec<u16> = own.flat_map(|it| it.0.ports.iter().copied()).collect();
        let time =
            duration(app.now.saturating_sub(task.since)).filter(|_| ports.is_empty() && task.since > 0);
        let id = task.id.clone();
        going_on(&task.id, &task.title, &ports, time, look, move |app| app.stop_background(id.clone()))
    });
    let others = app.servers.iter().zip(&owners).filter(|it| it.1.is_none()).map(|(program, _)| {
        let (key, it) = (format!("program-{}", program.pid), program.clone());
        going_on(&key, &program.name, &program.ports, None, look, move |app| app.end_program(&it))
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
        .focusable(true)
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
            .on_press(move |_: &mut App, tx: &mut Tx| drop(tx.open_url(&format!("http://localhost:{port}"))))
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
