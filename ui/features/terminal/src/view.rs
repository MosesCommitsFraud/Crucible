use std::sync::atomic::Ordering;
use std::time::Duration;

use crucible_kit::{Button, Kind, Link, Look, Size};
use crucible_term::{Button as Mouse, Held, Part, Press, Select, Shape};
use crucible_theme::{font, icons, size};
use rune::{
    Anim, Cursor, Drag, El, KeyEvent, Mods, Phase, PointerPress, TextStyle, Tx, WheelEvent, col, el, grid,
    row, text,
};

use crate::draw::Marks;
use crate::glide::MARKED;
use crate::keys::{Now, System, To, Wish, wish};
use crate::{Pane, find};

/// Around the screen. At the sides, text starts where that of the tabs does.
const EDGES: (f32, f32) = (4.0, 4.0);
/// How high the buttons over the last lines are.
const FLOAT: f32 = 32.0;

/// The key of what has the keyboard.
pub const SCREEN: &str = "screen";

/// How the view finds its state within the window's.
pub struct Access<S> {
    /// The element's, which tells it from others. [`SCREEN`] is in it.
    pub key: &'static str,
    pub read: fn(&S) -> Option<&Pane>,
    pub write: fn(&mut S) -> Option<&mut Pane>,
    /// The selected text should go into the message to the agent.
    pub quote: fn(&mut S, String, &mut Tx),
    /// Shows a file or an address that is mentioned.
    pub follow: fn(&mut S, Link, &mut Tx),
}

impl<S> Clone for Access<S> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S> Copy for Access<S> {}

/// `ended` says that its program could not run, and with which code.
pub fn terminal<S: 'static>(state: &S, look: &Look, access: Access<S>, ended: Option<Option<u32>>) -> El {
    let Access { key: name, read, write, quote, follow } = access;
    let theme = &look.theme;
    let body = col().key(name).w_full().grow(1.0).min_h(0.0).px(EDGES.0).py(EDGES.1);
    let Some(pane) = read(state) else { return body };
    // What arrives from here on is news again.
    pane.shared.told.store(false, Ordering::Release);
    let font = theme.fonts.terminal;
    let cell = cell(font);
    let (width, height) = cell;
    let (ink, back) = (theme.terminal.text, theme.terminal.back);
    let shown = pane.shared.with(|screen| {
        let hits = pane.finding.as_ref().map(|it| screen.hits(&it.text)).unwrap_or_default();
        let marked = if hits.current.is_some() { theme.found.current_bg } else { theme.t.terminal_selection };
        let marks = |row| {
            let found = hits.parts.iter().filter(|it| i32::from(it.row) == row);
            let found = found.map(|it| (it.columns.clone(), theme.found.bg)).collect();
            Marks { found, selected: screen.selected_in(row) }
        };
        let mut drawn = pane.drawn.borrow_mut();
        let (first, above, below) =
            pane.glide.borrow_mut().follow(screen, cell, |line, row| drawn.shows(line, &screen.row(row)));
        let seen = -i32::from(above)..i32::from(screen.rows()) + i32::from(below);
        let selected = seen.clone().filter_map(|row| Some((row, screen.selected_in(row)?)));
        let selected: Vec<El> = selected
            .map(|(row, columns)| {
                let line = first + i64::from(row);
                el().key(format!("selected-{line}"))
                    .absolute(f32::from(columns.start) * width, line as f32 * height)
                    .size(columns.len() as f32 * width, height)
                    .fill(marked)
                    .frame_motion(MARKED)
            })
            .collect();
        let rows = seen.filter_map(|it| Some((screen.beyond(it)?, marks(it)))).collect();
        let start = first - i64::from(above);
        let rows = drawn.rows(theme, font, cell, start, rows);
        let cursor = screen.cursor();
        let mut shown = grid(screen.columns(), width, height, rows)
            .key("grid")
            .absolute(0.0, start as f32 * height)
            .frame_motion(Anim::INSTANT)
            .font(font)
            .color(theme.text);
        if let Some(cursor) = cursor {
            shown = shown.grid_caret(cursor.column, cursor.row + above);
        }
        let shown = selected.into_iter().chain([shown]).collect();
        Shown { shown, first, cursor, scrolled: screen.scrolled() > 0, hits: (hits.current, hits.count) }
    });
    let Shown { shown, first, cursor, scrolled, hits } = shown.unwrap_or_default();
    let mark = theme.t.terminal_cursor;
    let caret = cursor.map(|cursor| {
        let (left, top) = (f32::from(cursor.column) * width, f32::from(cursor.row) * height);
        let place = el().key("caret").size(width, height);
        // With what is above the end in view, it goes along with the lines.
        let place = if scrolled {
            place.absolute(left, first as f32 * height + top).frame_motion(Anim::INSTANT)
        } else {
            pane.glide.borrow_mut().caret(place.absolute(0.0, 0.0), [left, top])
        };
        if !pane.focused {
            return place.border(1.0, theme.muted);
        }
        let place = place.ime_cursor();
        if !pane.composing.is_empty() {
            let words = text(pane.composing.clone()).font(font).color(theme.card).nowrap();
            return place.w(FONT_ROOM).child(row().fill(theme.text).child(words));
        }
        match cursor.shape {
            Shape::Block => place.fill(mark.alpha(mark.a * 0.5)),
            Shape::Underline => place.child(el().absolute(0.0, height - 2.0).size(width, 2.0).fill(mark)),
            Shape::Beam => place.child(el().absolute(0.0, 0.0).size(2.0, height).fill(mark)),
        }
    });
    let link = pane.over();
    let over = !link.is_empty();
    let lines = link.into_iter().map(|Part { row, columns }| {
        let (left, top) = (f32::from(columns.start) * width, f32::from(row) * height);
        el().key(format!("link-{row}"))
            .absolute(left, first as f32 * height + top + height - 2.0)
            .size(columns.len() as f32 * width, 1.0)
            .fill(theme.text)
            .frame_motion(Anim::INSTANT)
    });
    let (along, caret) = if scrolled { (caret, None) } else { (None, caret) };
    let page = pane
        .glide
        .borrow()
        .page(el().key("page"))
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .children(shown)
        .children(lines)
        .children(along);
    // The program hears of another font or theme as it does of another size: its key makes this a new element.
    let room = el()
        .key(format!("room-{width}-{height}-{ink:?}-{back:?}"))
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .on_layout(move |state: &mut S, [_, _, w, h]| {
            if let Some(pane) = write(state) {
                pane.paint(ink, back);
                pane.fit((w / width).floor().max(1.0) as u16, (h / height).floor().max(1.0) as u16);
            }
        });
    let screen = el()
        .key(SCREEN)
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .clip_corners([0.0; 4])
        .cursor(if over { Cursor::Pointer } else { Cursor::Text })
        .label(look.texts.terminal)
        .focusable(true)
        .no_focus_ring()
        .on_focus_change(move |state: &mut S, focused, _| {
            if let Some(pane) = write(state) {
                pane.focus(focused);
            }
        })
        .on_key_preview(move |state: &mut S, event: &KeyEvent, tx| key(state, access, event, tx))
        .on_secondary_press(move |state: &mut S, press: PointerPress, _: &mut Tx| {
            if let Some(pane) = write(state) {
                pane.menu = Some(press);
            }
        })
        .on_wheel(move |state: &mut S, event: WheelEvent, _| {
            write(state).is_some_and(|it| {
                it.wheel(&event, at(event.x, event.y, cell), height);
                true
            })
        })
        .on_pointer_move_local(move |state: &mut S, pointer, tx| {
            let (column, row, _) = at(pointer.x, pointer.y, cell);
            point(state, write, Some((column, row)), tx);
        })
        .on_hover_change(move |state: &mut S, inside, tx| {
            if !inside {
                point(state, write, None, tx);
            }
        })
        .on_drag(move |state: &mut S, drag: &mut Drag, tx: &mut Tx| {
            let Some(pane) = write(state) else { return };
            match pane.drag(drag, tx.mods(), cell) {
                Dragged::Link(link) => follow(state, link, tx),
                Dragged::On => {
                    pane.pull(tx);
                }
                Dragged::Same => tx.live_only(),
            }
        })
        .child(room)
        .child(page)
        .children(caret);
    // Beneath the screen these would take lines from the program, which draws anew then and drops the selection.
    let selected = pane.selected().filter(|_| pane.held.is_none());
    let float = (selected.is_some() || scrolled).then(|| {
        let quoted = selected.map(|words| {
            Button::new(look.texts.to_the_agent)
                .kind(Kind::Glass)
                .size(Size::Sm)
                .build(look, move |state: &mut S, tx: &mut Tx| quote(state, words.clone(), tx))
                .key("quote")
        });
        let end = scrolled.then(|| {
            Button::sign(&icons::CHEVRON_DOWN, look.texts.to_the_end)
                .kind(Kind::Glass)
                .size(Size::Sm)
                .build(look, move |state: &mut S| {
                    if let Some(pane) = write(state) {
                        pane.shared.with(|it| it.scroll_to_end());
                    }
                })
                .key("end")
        });
        let acts = row().key("acts").gap(8.0).center_y().children(quoted).children(end);
        row().key("float").w_full().h(0.0).px(8.0).justify_end().child(acts.h(FLOAT).mt(-FLOAT - 8.0))
    });
    let foot = ended.map(|code| {
        let code = code.map_or(String::new(), |it| format!(" ({it})"));
        let said = text(format!("{}{code}", look.texts.terminal_ended)).font(font::SMALL).color(theme.muted);
        row().key("foot").w_full().padding(4.0).center_y().child(said).min_h(size::ROW)
    });
    body.children(find::bar(pane, look, hits, access)).child(screen).children(float).children(foot)
}

/// What is drawn of a screen.
#[derive(Default)]
struct Shown {
    shown: Vec<El>,
    /// The line of the page that is the first in view.
    first: i64,
    cursor: Option<crucible_term::Cursor>,
    scrolled: bool,
    hits: (Option<usize>, usize),
}

/// A screen that only shows something, as high as its rows.
pub fn still(pane: &Pane, look: &Look) -> Option<El> {
    let font = look.theme.fonts.terminal;
    let cell = cell(font);
    let (columns, rows) = pane.shared.with(|screen| {
        (screen.columns(), (0..screen.rows()).map(|it| (screen.row(it), Marks::default())).collect())
    })?;
    let rows = pane.drawn.borrow_mut().rows(&look.theme, font, cell, 0, rows);
    Some(grid(columns, cell.0, cell.1, rows).key("grid").font(font).color(look.theme.text))
}

/// Words that are being put together may be longer than the rest of the row.
const FONT_ROOM: f32 = 400.0;

/// How wide and high one character is.
fn cell(font: TextStyle) -> (f32, f32) {
    const MANY: usize = 64;
    let (width, _) = rune::text::measure(&"0".repeat(MANY), &[], font, None);
    (width / MANY as f32, font.line_height)
}

/// Where a point is: column, row and whether on the right half of the column.
fn at(x: f32, y: f32, (width, height): (f32, f32)) -> (u16, u16, bool) {
    let column = x.max(0.0) / width;
    (column as u16, (y.max(0.0) / height) as u16, column.fract() >= 0.5)
}

fn point<S: 'static>(
    state: &mut S,
    write: fn(&mut S) -> Option<&mut Pane>,
    to: Option<(u16, u16)>,
    tx: &mut Tx,
) {
    let Some(pane) = write(state) else { return };
    let was = pane.over();
    (pane.pointed, pane.linking) = (to, tx.mods().cmd);
    if pane.over() == was {
        // Nothing looks different.
        tx.live_only();
    }
}

fn held(mods: Mods) -> Held {
    Held { shift: mods.shift, alt: mods.alt, control: mods.ctrl }
}

fn key<S: 'static>(
    state: &mut S,
    Access { key: name, write, .. }: Access<S>,
    event: &KeyEvent,
    tx: &mut Tx,
) -> bool {
    let Some(pane) = write(state) else { return false };
    let full = pane.shared.with(|it| it.is_full()) == Some(true);
    let cmd = pane.shared.with(|it| at_cmd(it.title())) == Some(true);
    let now = Now { system: System::HERE, selected: pane.selected().is_some(), full, cmd };
    match wish(event, tx.key_base(), now) {
        Some(Wish::Key(key, held)) => pane.key(key, held),
        Some(Wish::Write(words)) => pane.write(&words),
        Some(Wish::Copy) => {
            if let Some(words) = pane.selected() {
                tx.copy(words);
            }
        }
        Some(Wish::CopyOnce) => {
            if let Some(words) = pane.selected() {
                tx.copy(words);
            }
            pane.shared.with(|it| it.select_nothing());
        }
        Some(Wish::SelectAll) => drop(pane.shared.with(|it| it.select_all())),
        Some(Wish::Look(to)) => pane.look(&to),
        Some(Wish::Paste) => paste(write, tx),
        Some(Wish::Find) => pane.find(name, tx),
        None => return false,
    }
    true
}

/// Writes what was copied last, as if it was typed.
pub(crate) fn paste<S: 'static>(write: fn(&mut S) -> Option<&mut Pane>, tx: &mut Tx) {
    tx.read_clipboard(move |state: &mut S, found, _| {
        if let Some(pane) = write(state).filter(|_| !found.text().is_empty()) {
            pane.paste(found.text());
        }
    });
}

/// What came of a drag.
enum Dragged {
    Link(Link),
    On,
    /// It is where it was.
    Same,
}

/// Whether the shell of Windows waits for a command. While one runs, its name stands behind this.
fn at_cmd(title: &str) -> bool {
    let title = title.to_ascii_lowercase();
    title == "cmd" || title.ends_with("cmd.exe")
}

impl Pane {
    fn look(&mut self, to: &To) {
        self.shared.with(|it| {
            let page = i32::from(it.rows());
            match to {
                To::PageUp => it.scroll(page),
                To::PageDown => it.scroll(-page),
                To::Start => it.scroll(i32::try_from(it.above()).unwrap_or(i32::MAX)),
                To::End => it.scroll_to_end(),
            }
        });
    }

    fn wheel(&mut self, event: &WheelEvent, (column, row, _): (u16, u16, bool), high: f32) {
        self.wheel += event.dy / high;
        let lines = self.wheel.trunc();
        self.wheel -= lines;
        if lines == 0.0 {
            return;
        }
        let lines = lines as i32;
        let sent = self.shared.with(|it| {
            let sent = it.wheel(lines, column, row, held(event.mods));
            if sent.is_none() {
                it.scroll(lines);
            }
            sent
        });
        if let Some(bytes) = sent.flatten() {
            self.pass(crucible_proto::TerminalData::Bytes(bytes));
        }
    }

    /// Selects, or goes to a program that wants the mouse. With Shift it always selects. A click on a link returns it
    /// to be followed, with the command key, or Control where there is none, even from such a program.
    fn drag(&mut self, drag: &Drag, mods: Mods, cell: (f32, f32)) -> Dragged {
        let (column, row, right) = at(drag.x, drag.y, cell);
        let begins = matches!(drag.phase, Phase::Down);
        if begins {
            let link = if mods.cmd { self.link((column, row)) } else { None };
            self.followed = link.is_some();
            if let Some((_, link)) = link {
                return Dragged::Link(link);
            }
        }
        if self.followed {
            return Dragged::On;
        }
        if begins {
            self.pressed = !mods.shift && self.shared.with(|it| it.wants_mouse()) == Some(true);
        }
        if self.pressed {
            let press = match drag.phase {
                Phase::Down => Press::Down,
                Phase::Move => Press::Drag,
                Phase::Up => Press::Up,
            };
            let bytes = self.shared.with(|it| it.mouse(Mouse::Left, press, column, row, held(mods)));
            if let Some(bytes) = bytes.flatten() {
                self.pass(crucible_proto::TerminalData::Bytes(bytes));
            }
            return Dragged::On;
        }
        match drag.phase {
            Phase::Down => {
                let link = (drag.clicks <= 1 && !mods.shift).then(|| self.link((column, row))).flatten();
                self.pressing = link.map(|(_, link)| ((column, row), link));
            }
            Phase::Move => self.pressing = self.pressing.take().filter(|it| it.0 == (column, row)),
            Phase::Up => {
                (self.pulling, self.held) = (0.0, None);
                if let Some((_, link)) = self.pressing.take().filter(|it| it.0 == (column, row)) {
                    return Dragged::Link(link);
                }
                return Dragged::On;
            }
        }
        let beyond = if drag.y < 0.0 { drag.y } else { (drag.y - drag.h).max(0.0) };
        self.pulling = if begins { 0.0 } else { beyond / cell.1 };
        let before = self.held.replace((column, row, right));
        if !begins && before == self.held && self.pulling == 0.0 {
            return Dragged::Same;
        }
        self.shared.with(|it| {
            if begins {
                let kind = match drag.clicks {
                    0 | 1 => Select::Letters,
                    2 => Select::Words,
                    _ => Select::Lines,
                };
                return it.select(kind, column, row, right);
            }
            it.select_to(column, row, right);
        });
        Dragged::On
    }

    /// Beyond the edges there may be more to select. It comes in for as long as the button is held there, faster the
    /// farther away that is. Called whenever the window polls; returns whether something changed.
    pub fn pull(&mut self, tx: &mut Tx) -> bool {
        let Some((column, row, right)) = self.held.filter(|_| self.pulling != 0.0) else { return false };
        let (now, pace) = (tx.clock(), f64::from(0.06 / self.pulling.abs().clamp(1.0, 6.0)));
        let due = now >= self.pulled;
        if due {
            self.pulled = now + pace;
            let lines = if self.pulling < 0.0 { 1 } else { -1 };
            self.shared.with(|it| {
                it.scroll(lines);
                it.select_to(column, row, right);
            });
        }
        tx.wake_after(Duration::from_secs_f64((self.pulled - now).max(0.0)));
        due
    }
}
