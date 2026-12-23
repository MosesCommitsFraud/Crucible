//! Everything that goes on in the background, one after the other, with its command and what it wrote last.

use crucible_kit::{Button, Kind, Look, Size, duration};
use crucible_proto::{Background, ThreadId, Tool, ToolClass, ToolState};
use crucible_theme::{font, size};
use rune::{El, Tx, col, icon, row, spacer, text};

use super::glyph;
use crate::app::App;
use crate::sheet::Sheet;

impl App {
    pub fn open_background(&mut self) {
        self.background = true;
        self.written.clear();
        self.look_at_written();
    }

    /// With the last task there is nothing left to show.
    pub fn keep_background(&mut self) {
        self.background &= self.thread().is_some_and(|it| !it.background.is_empty());
    }

    /// Reads what the commands write that do so to a file, as nobody tells of it.
    pub fn look_at_written(&self) {
        let (Some(thread), Some(link)) = (self.thread().filter(|_| self.background), &self.link) else {
            return;
        };
        for task in thread.background.iter().filter(|it| it.file.is_some()) {
            link.written(thread.id, &task.id);
        }
    }

    pub fn saw_written(&mut self, thread: ThreadId, task: String, text: String) {
        if self.background && self.open == Some(thread) {
            self.written.insert(task, text);
        }
    }
}

const WIDTH: f32 = 512.0;
/// So many lines of the output are shown, the last ones.
const LINES: usize = 12;

pub fn dialog(app: &App, look: &Look, layer: &mut Vec<El>) {
    let tasks = app.thread().filter(|_| app.background).map_or(&[][..], |it| &it.background);
    if tasks.is_empty() {
        return;
    }
    let title = look.texts.background_title;
    let body = col().w_full().gap(20.0).children(tasks.iter().map(|it| task(app, it, look)));
    let back = |app: &mut App| app.background = false;
    let sheet = Sheet {
        key: "background-work",
        title,
        why: "",
        width: WIDTH,
        body: Some(body),
        buttons: Vec::new(),
        back,
    };
    sheet.long(look, layer);
}

fn task(app: &App, task: &Background, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let call = task.call.as_deref().and_then(|it| app.chat.call(it));
    let helper = call.filter(|_| task.class == ToolClass::Task).map(|it| it.0);
    let tool = call.map(|it| it.1);
    let command = tool.and_then(|it| it.input["command"].as_str());
    let command = command.or((task.class == ToolClass::Command).then_some(task.title.as_str()));
    let title = if command == Some(task.title.as_str()) { texts.background_command } else { &task.title };
    // The end of a turn waits for a subagent. A command is as often a server that never ends.
    let state = if task.class == ToolClass::Task { texts.background_waits } else { texts.background_runs };
    let small = |it: String| text(it).font(font::SMALL).color(t.muted_foreground);
    let kind = match task.class {
        ToolClass::Task => texts.kind_subagent,
        ToolClass::Command => texts.kind_command,
        _ => texts.kind_task,
    };
    let took = (task.since > 0).then(|| {
        let took = (app.now.saturating_sub(task.since) / 1000).max(1) * 1000;
        [small("·".into()).a11y_hidden(), small(duration(texts, took)).key("took")]
    });
    let about = row()
        .key("about")
        .gap(6.0)
        .center_y()
        .child(icon(glyph(task), 14.0).color(t.muted_foreground).a11y_hidden())
        .child(small(kind.to_owned()))
        .children(took.into_iter().flatten());
    let step = helper.and_then(|it| app.chat.agent(it, app.now)?.step.map(str::to_owned));
    let step = step.map(|it| text(it).key("step").font(font::UI).color(t.muted_foreground).wrap());
    let code = |it: &str| text(it.to_owned()).font(font::CODE).color(t.foreground).wrap().wrap_anywhere();
    let command = command.map(|it| {
        col()
            .key("command")
            .w_full()
            .padding(12.0)
            .radius(size::CONTROL_RADIUS)
            .fill(t.muted.alpha(t.muted.a * 0.2))
            .border(1.0, t.border)
            .child(code(it).selectable(true))
    });
    let output = tool
        .and_then(written)
        .or_else(|| last(app.written.get(&task.id)?))
        .map(|it| code(&it).key("output").selectable(true));
    let open = helper.map(|item| {
        let open = Button::new(texts.open_subagent).kind(Kind::Outline).size(Size::Sm);
        let open = open.build(look, move |app: &mut App, _: &mut Tx| {
            app.background = false;
            app.open_helper(item);
        });
        row().child(open.key("open"))
    });
    let head = row()
        .key("head")
        .w_full()
        .gap(12.0)
        .center_y()
        .child(text(title.to_owned()).font(font::UI_MEDIUM).color(t.foreground).wrap().shrink())
        .child(spacer())
        .child(small(state.to_owned()));
    col()
        .key(format!("work-{}", task.id))
        .w_full()
        .gap(8.0)
        .child(head)
        .child(about)
        .children(step)
        .children(command)
        .children(output)
        .children(open)
}

/// The end of what a command wrote that has not come to its own end.
fn written(tool: &Tool) -> Option<String> {
    let runs = tool.class == ToolClass::Command && tool.state == ToolState::Running;
    last(&tool.output).filter(|_| runs)
}

fn last(written: &str) -> Option<String> {
    let lines: Vec<&str> = written.trim_end().lines().collect();
    let last = lines[lines.len().saturating_sub(LINES)..].join("\n");
    Some(last).filter(|it| !it.is_empty())
}
