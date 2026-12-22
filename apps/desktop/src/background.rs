//! What goes on beside the conversation, at its end: one line for each command and subagent.

use crucible_kit::{KeepsFocus, Look, duration};
mod details;

pub use details::dialog;

use crucible_proto::{Background, ToolClass};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Icon, TextStyle, col, el, icon, row, spacer, text};

use crate::app::App;

/// A command between small words.
const CODE: TextStyle = TextStyle::new(12.0, 400.0).mono().lh(16.0);
/// So many are listed before the rest is only counted.
const SHOWN: usize = 5;

impl App {
    fn stop_all_background(&mut self) {
        let tasks = self.thread().map(|it| it.background.clone()).unwrap_or_default();
        for task in tasks {
            self.stop_background(task.id);
        }
    }
}

pub fn lines(app: &App, look: &Look) -> Option<El> {
    let tasks = app.thread().map_or(&[][..], |it| &it.background);
    let texts = look.texts;
    let one = match tasks {
        [] => return None,
        [one] => Some(one),
        _ => None,
    };
    let took = |it: &Background| {
        (it.since > 0).then(|| {
            // Whole seconds, so that it does not jitter.
            let took = (app.now.saturating_sub(it.since) / 1000).max(1) * 1000;
            quiet(&duration(texts, took), look).key("took")
        })
    };
    let title = match one {
        Some(one) => {
            row().key("title").min_w(0.0).shrink().child(quiet(texts.goes_on, look)).child(name(one, look))
        }
        None => quiet(&texts.several_go_on.replace("{}", &counted(tasks, look)), look).key("title"),
    };
    let stop = act("stop", texts.stop_background, look).on_press(App::stop_all_background);
    let details =
        act("details", texts.background_details, look).on_press(|app: &mut App| app.background = true);
    let sign = one.map_or(&icons::CIRCLE_DASHED, glyph);
    let actions =
        row().key("actions").pl(6.0).gap(10.0).children(one.and_then(took)).child(details).child(stop);
    let head = line(sign, 1.0, look).key("head").child(title).child(actions);
    let listed = if one.is_some() { &[][..] } else { &tasks[..tasks.len().min(SHOWN)] };
    let rows = listed.iter().map(|it| {
        let row = line(glyph(it), 0.7, look).key(format!("task-{}", it.id)).pl(24.0);
        row.child(name(it, look)).child(spacer()).children(took(it))
    });
    let hidden = tasks.len().saturating_sub(SHOWN);
    let more = (hidden > 0).then(|| {
        let said = quiet(&texts.and_more.replace("{}", &hidden.to_string()), look);
        row().key("more").pl(44.0).pb(8.0).child(said)
    });
    Some(col().key("background").w_full().child(head).children(rows).children(more))
}

/// What can be done about such a line, as words among the others.
pub fn act(key: &'static str, said: &'static str, look: &Look) -> El {
    let ink = look.theme.t.foreground;
    let under = el().key("under").absolute(0.0, 19.0).w_full().h(1.0).fill(ink).group_opacity(0.0, 1.0);
    row()
        .key(key)
        .hover_group()
        .h(size::TARGET)
        .my(-4.0)
        .center_y()
        .cursor(Cursor::Pointer)
        .role("button")
        .label(said)
        .keeps_focus()
        .child(text(said).font(font::SMALL_MEDIUM).color(ink))
        .child(under)
}

pub fn line(sign: &'static Icon, bright: f32, look: &Look) -> El {
    let ink = look.theme.t.muted_foreground;
    let sign = icon(sign, 14.0).key("sign").color(ink.alpha(ink.a * bright)).a11y_hidden();
    row().w_full().px(4.0).pb(8.0).gap(6.0).center_y().child(sign)
}

pub fn quiet(said: &str, look: &Look) -> El {
    text(said.to_owned()).font(font::even(font::SMALL)).color(look.theme.t.muted_foreground)
}

fn name(task: &Background, look: &Look) -> El {
    let style = if task.class == ToolClass::Command { CODE } else { font::SMALL };
    text(task.title.clone()).key("name").font(style).color(look.theme.t.muted_foreground).truncate().shrink()
}

fn glyph(task: &Background) -> &'static Icon {
    match task.class {
        ToolClass::Command => &icons::TERMINAL,
        ToolClass::Task => &icons::BOT,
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
