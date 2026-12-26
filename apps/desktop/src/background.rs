//! What goes on beside the conversation: commands and subagents.

use crucible_kit::{Dots, Look, so_far};
use crucible_proto::{Background, ItemId, ToolClass};
use crucible_theme::{font, icons, size};
use rune::{El, Icon, TextStyle, icon, row, spacer, text};

use crate::app::App;
use crate::banner::{Note, act, plain};
use crate::pill::pressed;

mod details;

pub use details::dialog;

/// A command between small words.
const CODE: TextStyle = TextStyle::new(12.0, 400.0).mono().lh(16.0);
/// So many are listed before the rest is only counted.
const SHOWN: usize = 5;
/// A name of more letters needs a wide pill.
const LONG: usize = 26;

impl App {
    /// The subagent that goes on there, by its call.
    pub fn helper_of(&self, task: &Background) -> Option<ItemId> {
        let call = task.call.as_deref().filter(|_| task.class == ToolClass::Task)?;
        self.chat.call(call).map(|it| it.0)
    }

    /// What goes on there, seen from up close: of a subagent, what it does itself.
    pub fn does_of(&self, task: &Background) -> Dots {
        let helper = self.helper_of(task).and_then(|it| self.chat.agent(it, self.now));
        helper.map_or_else(|| dots(task), |it| it.does)
    }

    fn stop_all_background(&mut self) {
        let tasks = self.thread().map(|it| it.background.clone()).unwrap_or_default();
        for task in tasks {
            self.stop_background(task.id);
        }
    }
}

fn all(app: &App) -> &[Background] {
    app.thread().map_or(&[][..], |it| &it.background)
}

/// How long it has gone on.
fn took(app: &App, task: &Background, look: &Look) -> Option<String> {
    (task.since > 0).then(|| so_far(look.texts, app.now.saturating_sub(task.since)))
}

/// What goes on: the one command or subagent itself, or how many there are.
pub fn note(app: &App, look: &Look) -> Option<Note> {
    let texts = look.texts;
    let tasks = all(app);
    let (sign, said, name, took) = match tasks {
        [] => return None,
        [one] => (
            glyph(one),
            texts.goes_on.trim_end_matches([' ', '·']),
            Some(name(one, look)),
            took(app, one, look),
        ),
        _ => (&icons::CIRCLE_DASHED, "", None, None),
    };
    let said = if name.is_some() {
        said.to_owned()
    } else {
        texts.several_go_on.replace("{}", &counted(tasks, look))
    };
    let took = took.map(|it| quiet(&it, look).key("took"));
    let about = name.map(|it| {
        let about = row().key("task").gap(8.0).center_y().child(it.min_w(0.0)).children(took);
        opens(app, &tasks[0], about.radius(6.0), look)
    });
    let does = match tasks {
        [one, rest @ ..] if rest.iter().all(|it| it.class == one.class) => dots(one),
        _ => Dots::Busy,
    };
    let note = Note {
        sign: does.live(14.0, look.theme.t.foreground),
        ..Note::new("background", plain(look, sign), said)
    };
    let note = note.acts(vec![
        act(look, "details", texts.background_details).on_press(App::open_background),
        act(look, "stop", texts.stop_background).on_press(App::stop_all_background),
    ]);
    Some(Note { about, ..note })
}

/// Whether the list of them has a long name.
pub fn is_long(app: &App) -> bool {
    let tasks = all(app);
    tasks.len() > 1 && tasks.iter().take(SHOWN).any(|it| it.title.chars().count() > LONG)
}

/// Each of several, `below` the line that counts them or at the edge of the list.
pub fn rows(app: &App, look: &Look, below: bool) -> Vec<El> {
    let edge = if below { 27.0 } else { 4.0 };
    let tasks = all(app);
    if tasks.len() < 2 {
        return Vec::new();
    }
    let rows = tasks.iter().take(SHOWN).map(|it| {
        let sign = icon(glyph(it), 14.0).color(look.theme.t.muted_foreground.alpha(0.7)).a11y_hidden();
        let took = took(app, it, look).map(|it| quiet(&it, look).key("took"));
        let row = row().key(format!("task-{}", it.id)).w_full().h(size::STEP).pl(edge).pr(4.0).gap(9.0);
        let row = row.center_y().child(sign).child(name(it, look)).child(spacer()).children(took);
        opens(app, it, row.radius(8.0), look)
    });
    let hidden = tasks.len().saturating_sub(SHOWN);
    let more = (hidden > 0).then(|| {
        let said = quiet(&look.texts.and_more.replace("{}", &hidden.to_string()), look);
        row().key("more").pl(edge + 23.0).pb(6.0).child(said)
    });
    rows.chain(more).collect()
}

/// A press on a subagent shows its work.
fn opens(app: &App, task: &Background, line: El, look: &Look) -> El {
    let Some(item) = app.helper_of(task) else { return line };
    let says = look.texts.open_task.replacen("{}", &task.title, 1);
    pressed(line, look, &says).on_press(move |app: &mut App| app.open_helper(item))
}

fn quiet(said: &str, look: &Look) -> El {
    text(said.to_owned()).font(font::even(font::SMALL)).color(look.theme.t.muted_foreground)
}

fn name(task: &Background, look: &Look) -> El {
    let style = if task.class == ToolClass::Command { CODE } else { font::SMALL };
    text(task.title.clone())
        .key("name")
        .font(style)
        .color(look.theme.t.muted_foreground)
        .truncate()
        .shrink()
        .help_when_truncated(task.title.clone())
}

fn glyph(task: &Background) -> &'static Icon {
    match task.class {
        ToolClass::Command => &icons::TERMINAL,
        ToolClass::Task => &icons::AGENT,
        _ => &icons::CIRCLE_DASHED,
    }
}

/// How many of each kind there are, such as „2 Befehle und 1 Subagent“.
fn counted(tasks: &[Background], look: &Look) -> String {
    let texts = look.texts;
    let of = |class| tasks.iter().filter(|it| it.class == class).count();
    let (agents, commands) = (of(ToolClass::Task), of(ToolClass::Command));
    let kinds = [
        (agents, texts.in_background_agents),
        (commands, texts.in_background_commands),
        (tasks.len() - agents - commands, texts.in_background_others),
    ];
    let mut said: Vec<String> = kinds.iter().filter(|it| it.0 > 0).map(|it| (it.1)(it.0)).collect();
    let last = said.pop().unwrap_or_default();
    if said.is_empty() {
        last
    } else {
        texts.and.replacen("{}", &said.join(", "), 1).replacen("{}", &last, 1)
    }
}

/// What goes on there. A subagent is waited for.
fn dots(task: &Background) -> Dots {
    match task.class {
        ToolClass::Command => Dots::Command,
        ToolClass::Task => Dots::Wait,
        _ => Dots::Busy,
    }
}
