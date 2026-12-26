//! Servers that the open thread started, and what else it has going on in the background.

use std::sync::Arc;

use crucible_kit::{Dots, KeepsFocus, Look, so_far, working};
use crucible_proto::{Background, ItemId, Time};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Tx, col, icon, row, text};

use super::lines::{Part, bare, divider, faint, folds, pressed, section, sign, split};
use crate::app::App;
use crate::forwards::Then;

/// More servers than these push nothing out of the card.
const COUNTED: usize = 4;

/// Something that runs, where it can be reached, and how it is ended.
struct Going {
    key: String,
    name: String,
    /// On the computer that it runs on.
    ports: Vec<u16>,
    /// An agent started it.
    of_agent: bool,
    time: Option<String>,
    /// The subagent that it is, whose work a press shows.
    helper: Option<ItemId>,
    does: Dots,
    stop: Box<dyn Fn(&mut App)>,
}

pub fn part(app: &App, look: &Look) -> Option<El> {
    let texts = look.texts;
    let going = going(app, look);
    let (servers, others): (Vec<_>, Vec<_>) = going.into_iter().partition(|it| !it.ports.is_empty());
    let mut servers: Vec<El> = servers.into_iter().flat_map(|it| served(app, it, look)).collect();
    let serving = servers.len();
    if serving > COUNTED {
        let more = col().key("more").w_full().children(servers.split_off(COUNTED));
        servers.push(super::fit::list(app, "servers", more));
    }
    let others: Vec<El> = others.into_iter().map(|it| other(it, look)).collect();
    let part = |key, kind, name, count, lines: Vec<El>| {
        let heading = (count > 0).then(|| folds(app, kind, name, count, None, look));
        let lines = if app.part_folded(kind) { Vec::new() } else { lines };
        section(key, heading.into_iter().chain(lines).collect())
    };
    let servers = part("servers", Part::Servers, texts.servers, serving, servers);
    let running = others.len();
    let others = part("background", Part::Background, texts.in_background, running, others);
    let line = (servers.is_some() && others.is_some()).then(|| divider(look).key("line"));
    let parts: Vec<El> = servers.into_iter().chain(line).chain(others).collect();
    (!parts.is_empty()).then(|| col().w_full().children(parts))
}

fn going(app: &App, look: &Look) -> Vec<Going> {
    let tasks = app.thread().map_or(&[][..], |it| &it.background);
    let owners: Vec<Option<usize>> = app.servers.iter().map(|it| started_by(tasks, it.since)).collect();
    let tasks = tasks.iter().enumerate().map(|(index, task)| {
        let own = app.servers.iter().zip(&owners).filter(|it| *it.1 == Some(index));
        let id = task.id.clone();
        Going {
            key: task.id.clone(),
            name: task.title.clone(),
            ports: own.flat_map(|it| it.0.ports.iter().copied()).collect(),
            of_agent: true,
            time: (task.since > 0).then(|| so_far(look.texts, app.now.saturating_sub(task.since))),
            helper: app.helper_of(task),
            does: app.does_of(task),
            stop: Box::new(move |app| app.stop_background(id.clone())),
        }
    });
    let others = app.servers.iter().zip(&owners).filter(|it| it.1.is_none()).map(|(program, _)| {
        let it = program.clone();
        Going {
            key: format!("program-{}", program.pid),
            name: program.name.clone(),
            ports: program.ports.clone(),
            of_agent: false,
            time: None,
            helper: None,
            does: Dots::Busy,
            stop: Box::new(move |app| app.end_program(&it)),
        }
    });
    tasks.chain(others).collect()
}

/// The task that a program most likely belongs to: the one that began closest to it. Agents do not say it.
fn started_by(tasks: &[Background], since: Time) -> Option<usize> {
    let near = |it: &Background| since + 3_000 >= it.since && since <= it.since + 15_000;
    let near = tasks.iter().enumerate().filter(|it| near(it.1));
    near.min_by_key(|it| it.1.since.abs_diff(since)).map(|it| it.0)
}

/// Ends it. Seen while the pointer or the keyboard is on the line.
fn stop(name: &str, stop: Box<dyn Fn(&mut App)>, look: &Look) -> El {
    let texts = look.texts;
    row()
        .key("stop")
        .size(size::TARGET, size::TARGET)
        .center()
        .radius(size::SMALL_ROW_RADIUS)
        .hover_fill(faint(look))
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{}: {name}", texts.stop_server))
        .help(texts.stop_server)
        .keeps_focus()
        .group_opacity(0.0, 1.0)
        .child(icon(&icons::PLAYER_STOP_FILLED, 12.0).color(look.theme.t.muted_foreground).a11y_hidden())
        .on_press(stop)
}

/// Makes the port one of this computer, or ends that. Always seen while it holds one here.
fn cable(app: &App, of: Arc<str>, port: u16, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let here = app.forwards.get(&of, port).map(|it| it.here);
    let opening = app.forwards.is_opening(&of, port);
    let (name, help) = match here {
        Some(here) => (texts.port_stop, texts.port_is_here.replacen("{}", &here.to_string(), 1)),
        None => (texts.port_new, texts.port_to_here.to_owned()),
    };
    let ink = if here.is_some() { t.primary } else { t.muted_foreground };
    let sign = if opening { working(look, ink) } else { icon(&icons::PORT, 14.0).color(ink).a11y_hidden() };
    let button = row()
        .key("cable")
        .size(size::TARGET, size::TARGET)
        .center()
        .radius(size::SMALL_ROW_RADIUS)
        .hover_fill(faint(look))
        .cursor(Cursor::Pointer)
        .role("button")
        .label(format!("{name}: {port}"))
        .help(help)
        .focusable(true)
        .child(sign)
        .on_press(move |app: &mut App| {
            if here.is_some() || opening {
                app.forwards.end(&of, port);
            } else {
                app.forward(&of, port, Then::Nothing);
            }
        });
    if here.is_some() || opening { button } else { button.group_opacity(0.0, 1.0) }
}

/// A line for each address. The first one also ends the program.
fn served(app: &App, going: Going, look: &Look) -> Vec<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    let Going { key, name, ports, of_agent, stop: end, .. } = going;
    let by = if of_agent { texts.by_agent.replacen("{}", &name, 1) } else { name.clone() };
    let mut end = Some(end);
    let control = if cfg!(target_os = "macos") { "⌘" } else { texts.key_ctrl };
    let how = texts.open_port.replacen("{}", control, 1);
    let far = app.ports_of();
    let line = |port: u16| {
        let here = far.as_ref().and_then(|it| app.forwards.get(it, port)).map(|it| it.here);
        let to = here.map(|it| texts.port_to.replacen("{}", &it.to_string(), 1));
        // First, as the end is what does not fit.
        let by = to.into_iter().chain([by.clone()]).collect::<Vec<_>>().join(" · ");
        let about = col()
            .key("about")
            .grow(1.0)
            .min_w(0.0)
            .gap(2.0)
            .child(super::lines::name(&format!("localhost:{port}"), look))
            .child(text(by).key("by").font(font::TINY).color(t.muted_foreground).truncate());
        let main = bare(sign(&icons::GLOBE, look))
            .key(format!("port-{port}"))
            .h(46.0)
            .w(0.0)
            .grow(1.0)
            .min_w(0.0)
            .cursor(Cursor::Pointer)
            .role("link")
            .label(format!("localhost:{port}"))
            .help(how.clone())
            .focusable(true)
            .child(about.a11y_hidden())
            .on_press(move |app: &mut App, tx: &mut Tx| {
                let url = format!("http://localhost:{port}");
                if tx.mods().cmd { app.open_outside(&url, tx) } else { app.open_in_browser(url, tx) }
            });
        row()
            .key(format!("{key}-{port}"))
            .w_full()
            .pr(4.0)
            .center_y()
            .radius(size::CONTROL_RADIUS)
            .hover_group()
            .hover_fill(faint(look))
            .role("listitem")
            .child(main)
            .children(far.clone().map(|it| cable(app, it, port, look)))
            .children(end.take().map(|it| stop(&name, it, look)))
    };
    ports.into_iter().map(line).collect()
}

fn other(going: Going, look: &Look) -> El {
    let t = &look.theme.t;
    let Going { key, name, time, helper, does, stop: end, .. } = going;
    let mark = row()
        .key("sign")
        .size(size::ICON, size::ICON)
        .center()
        .child(does.live(size::ICON, t.muted_foreground));
    let line = bare(mark)
        .child(super::lines::name(&name, look).grow(1.0).shrink())
        .children(time.map(|it| text(it).key("time").font(font::TINY).color(t.muted_foreground)));
    let stop = stop(&name, end, look);
    let Some(item) = helper else {
        return line.key(key).pr(4.0).hover_group().role("listitem").child(stop);
    };
    let line = pressed(line, look.texts.open_task.replacen("{}", &name, 1), look)
        .help(name)
        .on_press(move |app: &mut App| app.open_helper(item));
    split(&key, line, stop, false, look).pr(4.0).role("listitem")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_belongs_to_the_task_that_began_with_it() {
        let task = |since| Background {
            id: String::new(),
            call: None,
            file: None,
            title: String::new(),
            class: Default::default(),
            since,
        };
        let tasks = [task(10_500), task(13_000), task(90_000)];
        // The start of a program is only known to the second.
        assert_eq!(started_by(&tasks, 10_000), Some(0));
        assert_eq!(started_by(&tasks, 14_000), Some(1));
        assert_eq!(started_by(&tasks, 60_000), None);
    }
}
