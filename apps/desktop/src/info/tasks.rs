//! The agent's own list of what is to do. Folded, it says only what it is at.

use crucible_chat::{Mark, Todo};
use crucible_kit::Look;
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, ScrollSpec, col, icon, row, text};

use super::lines::{faint, heading, ink, section};
use crate::app::App;

/// More than this is scrolled.
const HIGH: f32 = 192.0;

pub fn part(app: &App, short: bool, look: &Look) -> Option<El> {
    let (t, texts) = (&look.theme.t, look.texts);
    let todos = app.chat.todos();
    if todos.is_empty() {
        return None;
    }
    let all = app.details.all_tasks;
    let done = todos.iter().filter(|it| it.mark == Mark::Done).count();
    let color = if done == todos.len() { look.theme.added } else { t.muted_foreground };
    let count = text(format!("{done}/{}", todos.len())).key("count").font(font::TINY_MEDIUM).color(color);
    let of = |mark| todos.iter().position(|it| it.mark == mark);
    let current = of(Mark::Current).or(of(Mark::Open));
    if short {
        let now = current.map_or(texts.all_done.to_owned(), |it| todos[it].text.replace('`', ""));
        let word = |it: String, ink| text(it).font(font::SMALL).color(ink);
        let line = row()
            .key("now")
            .w_full()
            .h(24.0)
            .px(10.0)
            .gap(8.0)
            .center_y()
            .child(word(texts.tasks.to_owned(), t.muted_foreground))
            .child(word(now, ink(look)).key("text").truncate().w(0.0).grow(1.0))
            .child(count);
        return section("tasks", vec![line]);
    }
    let said = if all { texts.collapse_tasks } else { texts.expand_tasks };
    let said = said.replacen("{}", &done.to_string(), 1).replacen("{}", &todos.len().to_string(), 1);
    let chevron = if all { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_RIGHT };
    let more = row()
        .key("fold")
        .h(size::TARGET)
        .px(6.0)
        .gap(4.0)
        .center_y()
        .mr(-6.0)
        .radius(size::SMALL_ROW_RADIUS)
        .hover_fill(faint(look))
        .cursor(Cursor::Pointer)
        .role("button")
        .label(said)
        .expanded(all)
        .focusable(true)
        .child(count)
        .child(icon(chevron, 12.0).color(t.muted_foreground).a11y_hidden())
        .on_press(|app: &mut App| app.details.all_tasks = !app.details.all_tasks);
    let shown = todos.iter().enumerate().filter(|(at, _)| all || Some(*at) == current);
    let list = col()
        .key("list")
        .w_full()
        .max_h(HIGH)
        .role("list")
        .scroll(ScrollSpec::default())
        .children(shown.map(|(at, it)| todo(it, look).key(at.to_string())))
        .children((!all && current.is_none()).then(|| {
            let ink = t.muted_foreground.alpha(t.muted_foreground.a * 0.6);
            row().key("none").px(10.0).py(4.0).child(text(texts.all_done).font(font::SMALL).color(ink))
        }));
    section("tasks", vec![heading(texts.tasks, Some(more), look), super::fit::list(app, "tasks", list)])
}

fn todo(todo: &Todo<'_>, look: &Look) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let muted = |share: f32| theme.t.muted_foreground.alpha(theme.t.muted_foreground.a * share);
    let ink = theme.t.foreground;
    let (glyph, color, words, state) = match todo.mark {
        Mark::Done => (&icons::CHECK, theme.added, muted(0.6), texts.todo_done),
        Mark::Current => (&icons::CIRCLE_DOT, theme.t.primary, ink.alpha(ink.a * 0.9), texts.todo_current),
        Mark::Open => (&icons::CIRCLE, muted(0.4), muted(1.0), texts.todo_open),
    };
    // Agents write Markdown here too, of which only the marks for code occur.
    let said = todo.text.replace('`', "");
    row()
        .w_full()
        .px(10.0)
        .py(4.0)
        .gap(8.0)
        .items_start()
        .role("listitem")
        .label(format!("{state}: {said}"))
        .child(row().h(16.0).center_y().child(icon(glyph, 14.0).color(color)).a11y_hidden())
        .child(text(said).key("text").font(font::SMALL).color(words).wrap().grow(1.0).shrink())
}
