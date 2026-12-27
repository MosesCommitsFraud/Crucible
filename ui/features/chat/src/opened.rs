//! What a step shows once it is open: a thought, what a tool gave back or what it changed.

use crucible_kit::{Button, Kind, Link, Place, Size, block, counts, file_name, icon_button};
use crucible_proto::{ItemId, Tool, ToolClass, ToolState};
use crucible_theme::{font, icons, size};
use rune::{Cursor, Drag, El, Key, KeyEvent, Phase, ScrollSpec, Tx, col, el, icon, row, spacer, text};
use rune_kit::diff::DiffView;

use crate::view::Rows;
use crate::{Mark, progress};

/// The most of a tool's output that is laid out. The rest is still in the daemon.
const SHOWN_OUTPUT: usize = 20_000;
/// How high the script that a tool ran gets before it scrolls.
const SCRIPT: f32 = 200.0;
/// How high it gets before it scrolls, unless the user made it higher or lower,
const OUTPUT: f32 = 256.0;
/// which is so high at least and at most.
const HEIGHTS: (f32, f32) = (32.0, 640.0);
/// By how much a key does it.
const STEP: f32 = 16.0;
/// A change with more lines than this is cut off at first,
const LONG_CHANGE: usize = 20;
/// at this height.
const CUT_OFF: f32 = 260.0;

impl<S: 'static> Rows<'_, S> {
    /// Quieter than an answer.
    pub(crate) fn thought(&self, id: ItemId, text: &str, done: bool) -> El {
        let theme = &self.look.theme;
        let style = theme.markdown().text(theme.muted);
        let said = self.prose(&id.to_string(), text, !done && self.chat.working(), style).build(&theme.kit);
        col().w_full().pt(2.0).pb(6.0).pl(26.0).pr(8.0).child(said)
    }

    pub(crate) fn todos(&self, tool: &Tool) -> El {
        let theme = &self.look.theme;
        let line = |(at, todo): (usize, crate::Todo<'_>)| {
            let (sign, color) = match todo.mark {
                Mark::Done => (&icons::CIRCLE_CHECK, theme.t.success_foreground),
                Mark::Current => (&icons::CIRCLE_DOT, theme.t.info_foreground),
                Mark::Open => (&icons::CIRCLE, theme.muted),
            };
            let words = text(todo.text.to_owned()).font(font::UI).wrap().shrink();
            let words = words.color(if todo.mark == Mark::Current { theme.text } else { theme.muted });
            row()
                .key(at.to_string())
                .w_full()
                .gap(8.0)
                .child(row().h(20.0).center_y().child(icon(sign, 14.0).color(color).a11y_hidden()))
                .child(words)
        };
        let todos = tool.output.lines().filter_map(progress::todo).enumerate().map(line);
        col().w_full().py(4.0).pl(27.0).gap(4.0).children(todos)
    }

    /// The box around what a tool gave back.
    fn boxed(&self) -> El {
        let t = &self.look.theme.t;
        col().w_full().my(2.0).radius(6.0).fill(t.muted).border(1.0, t.border)
    }

    /// What a tool gave back. A command stands above that as a whole, because its line may have cut it off.
    pub(crate) fn output(&self, state: &S, id: ItemId, tool: &Tool) -> El {
        let (theme, texts) = (&self.look.theme, self.look.texts);
        let shown = end_of(tool.output.trim_end(), SHOWN_OUTPUT);
        let running = tool.state == ToolState::Running;
        let shown =
            if shown.is_empty() && !running && tool.images.is_empty() { texts.no_output } else { shown };
        let font = theme.fonts.output();
        let code = |said: &str, color| {
            text(said.to_owned()).font(font).color(color).wrap().wrap_anywhere().selectable(true)
        };
        let command = (tool.class == ToolClass::Command).then(|| {
            row()
                .key("command")
                .w_full()
                .px(12.0)
                .py(6.0)
                .gap(8.0)
                .child(text("$").font(font).color(theme.muted).a11y_hidden())
                .child(code(&tool.title, theme.text).key("line").grow(1.0).shrink().min_w(0.0))
        });
        // What a script does stands above what came of it. Its title is only the first line.
        let script = script(tool).map(|it| {
            let shown = code(it[..it.floor_char_boundary(SHOWN_OUTPUT)].trim(), theme.text);
            let within = col().w_full().px(12.0).py(6.0).child(shown);
            col().key("script").w_full().max_h(SCRIPT).scroll(ScrollSpec::default()).child(within)
        });
        let line = theme.t.border;
        let said = (!shown.is_empty()).then(|| {
            let edge = if command.is_some() || script.is_some() { 1.0 } else { 0.0 };
            let high = self.chat.heights.get(&id).copied().unwrap_or(OUTPUT);
            col()
                .key("said")
                .w_full()
                .max_h(high)
                .border_sides([0.0, edge, 0.0, 0.0], line)
                .scroll(ScrollSpec::stick_bottom())
                .child(
                    col()
                        .w_full()
                        .px(12.0)
                        .py(6.0)
                        .children(self.rest_comes(id))
                        .child(code(shown, theme.muted)),
                )
        });
        let handle = (shown.lines().count() as f32 * font.line_height > OUTPUT).then(|| self.height_of(id));
        let images = (!tool.images.is_empty()).then(|| self.given(state, &tool.images));
        let output = self.boxed().key(format!("output-{id}")).children(command).children(script);
        let output = output.children(self.rest_failed(id)).children(said);
        output.children(handle).children(images)
    }

    /// What the output is made higher or lower by, below it.
    fn height_of(&self, id: ItemId) -> El {
        let (write, t) = (self.access.write, &self.look.theme.t);
        let line = el().key("line").size(32.0, 2.0).radius(1.0).fill(t.muted_foreground);
        let set = move |state: &mut S, high: f32| {
            write(state).heights.insert(id, high.clamp(HEIGHTS.0, HEIGHTS.1));
        };
        let now = self.chat.heights.get(&id).copied().unwrap_or(OUTPUT);
        row()
            .key("height")
            .w_full()
            .h(12.0)
            .center()
            .hover_group()
            .cursor(Cursor::ResizeRow)
            .role("separator")
            .label(self.look.texts.resize_output)
            .focusable(true)
            .child(line.group_opacity(0.35, 1.0))
            .on_drag(move |state: &mut S, drag: &mut Drag, _: &mut Tx| match drag.phase {
                Phase::Down => drag.data = now,
                Phase::Move => set(state, drag.data + drag.dy),
                Phase::Up => {}
            })
            .on_double_press(move |state: &mut S| {
                write(state).heights.remove(&id);
            })
            .on_key(move |state: &mut S, key: &KeyEvent, _: &mut Tx| {
                match key.key {
                    Key::Up => set(state, now - STEP),
                    Key::Down => set(state, now + STEP),
                    Key::Home => set(state, HEIGHTS.0),
                    Key::End => set(state, HEIGHTS.1),
                    Key::Enter => {
                        write(state).heights.remove(&id);
                    }
                    _ => return false,
                }
                true
            })
    }

    /// How much was changed in a file, and a way to see it beside the chat. Where that cannot show it, it stands here.
    pub(crate) fn change(&self, state: &S, id: ItemId, tool: &Tool) -> El {
        if !(self.access.shows_changes)(state) {
            return self.change_here(state, id, tool);
        }
        let (added, removed) = self.changed(id);
        let (show, path) = (self.access.show_changes, tool.title.clone());
        let turn = self.chat.item(id).map(|it| it.turn);
        let open = Button::new(self.look.texts.open_diff).kind(Kind::GhostMuted).size(Size::Xs);
        let open = open.build(self.look, move |state: &mut S, tx: &mut Tx| {
            if let Some(turn) = turn {
                show(state, turn, Some(&path), tx);
            }
        });
        let line = row().key("change").w_full().h(24.0).gap(8.0).center_y();
        line.child(row().key("counts").gap(4.0).children(counts(self.look, added, removed)))
            .child(open.key("open-diff"))
    }

    /// Lines added and removed by a step.
    fn changed(&self, id: ItemId) -> (usize, usize) {
        let files = self.chat.diff(id).files();
        files.iter().fold((0, 0), |sum, it| (sum.0 + it.additions(), sum.1 + it.deletions()))
    }

    /// The change itself. A long one is cut off until asked for.
    fn change_here(&self, state: &S, id: ItemId, tool: &Tool) -> El {
        let (theme, texts) = (&self.look.theme, self.look.texts);
        let (added, removed) = self.changed(id);
        let (read, write) = (self.access.read, self.access.write);
        let header = row()
            .children(file_name(self.look, &tool.title))
            .child(spacer())
            .children(counts(self.look, added, removed))
            .children(inside(&tool.title).map(|path| {
                let (follow, place) = (self.access.follow, Place { path: path.to_owned(), line: None });
                icon_button(self.look, &icons::EXTERNAL_LINK, texts.open_file)
                    .key("open-file")
                    .on_press(move |state: &mut S, tx: &mut Tx| follow(state, Link::File(place.clone()), tx))
            }));
        let diff = DiffView::new(
            move |state: &S| read(state).diff(id),
            move |state: &mut S| write(state).diff_mut(id),
        )
        .key(format!("diff-{id}"))
        .whole(true)
        .header_height(0.0)
        .look(theme.diff)
        .syntax_theme(theme.syntax)
        .build(state, &theme.kit);
        let long = tool.diff.as_ref().is_some_and(|it| it.lines().count() > LONG_CHANGE);
        if !long {
            return block(self.look, header, Some(diff));
        }
        let key = format!("whole-{id}");
        let whole = self.chat.is_open(&key, false);
        let diff = if whole {
            col().w_full().child(diff)
        } else {
            col().w_full().max_h(CUT_OFF).clip_rounded(0.0).child(diff)
        };
        let more = row()
            .key("more")
            .w_full()
            .h(size::ROW)
            .center()
            .fill(theme.panel)
            .hover(theme.calm.rest)
            .cursor(Cursor::Pointer)
            .role("button")
            .focusable(true)
            .child(
                text(if whole { texts.show_less } else { texts.show_whole })
                    .font(font::SMALL_MEDIUM)
                    .color(theme.text),
            )
            .on_press(move |state: &mut S| write(state).toggle(&key, false));
        block(self.look, header, Some(col().w_full().child(diff.key("diff")).child(more)))
    }

    /// The file in the folder of the thread that a tool was about.
    pub(crate) fn file_of<'a>(&self, tool: &'a Tool) -> Option<&'a str> {
        matches!(tool.class, ToolClass::Read | ToolClass::Edit).then(|| inside(&tool.title)).flatten()
    }

    /// A line that leads to a file.
    pub(crate) fn leads(&self, line: El, path: &str) -> El {
        let (follow, place) = (self.access.follow, Place { path: path.to_owned(), line: None });
        line.hover_group()
            .role("button")
            .label(format!("{}: {path}", self.look.texts.open_file))
            .help(self.look.texts.open_file)
            .focusable(true)
            .cursor(Cursor::Pointer)
            .on_press(move |state: &mut S, tx: &mut Tx| follow(state, Link::File(place.clone()), tx))
    }
}

/// The script that a tool ran, if it runs scripts.
pub(crate) fn script(tool: &Tool) -> Option<&str> {
    let code = tool.input["code"].as_str().filter(|it| !it.trim().is_empty())?;
    (tool.class == ToolClass::Other).then_some(code)
}

/// The last `limit` bytes of `text`, from a whole line on if there is one.
pub(crate) fn end_of(text: &str, limit: usize) -> &str {
    let Some(mut start) = text.len().checked_sub(limit) else { return text };
    while !text.is_char_boundary(start) {
        start += 1;
    }
    let end = &text[start..];
    end.split_once('\n').map_or(end, |it| it.1)
}

/// A path in the folder of the thread. Others are not shown here.
fn inside(path: &str) -> Option<&str> {
    let elsewhere = path.is_empty() || path.starts_with(['/', '\\', '~']) || path.get(1..2) == Some(":");
    (!elsewhere).then_some(path)
}
