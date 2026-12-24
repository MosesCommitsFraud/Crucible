//! Where the user puts the parts of a thread's row in the sidebar.

use std::collections::HashMap;

use crucible_kit::{Button, Kind, Look, Size};
use crucible_theme::{font, icons};
use rune::{El, Key as Pressed, KeyEvent, LiveRegion, Tx, col, row, spacer, text};
use rune_kit::MenuState;

use crate::app::App;
use crate::settings::lines::{line_with, put_back};
use crate::sheet::Sheet;
use crate::sidebar::Layout;
use crate::sidebar::layout::{Key, Line, Part};

mod height;
mod lanes;
mod preview;
mod sample;

const WIDTH: f32 = 768.0;
const BUTTON: f32 = 160.0;

/// What the dialog about it is at.
#[derive(Default)]
pub struct Arranging {
    open: bool,
    /// The samples are on several computers, if the user chose that or not.
    several: Option<bool>,
    /// What the samples are mixed by. The first ones show every state.
    seed: Option<u32>,
    chosen: Option<usize>,
    /// How wide the samples are, unless that is as wide as the sidebar.
    wide: Option<f32>,
    title: MenuState,
    machine: MenuState,
    branch: MenuState,
    dragged: Option<Key>,
    /// Where the dragged one would go now.
    goes: Option<(Line, usize)>,
    /// Where the pieces and the lines are in the window. Nothing of it moves during a drag.
    pieces: HashMap<Key, [f32; 4]>,
    lanes: HashMap<Line, [f32; 4]>,
}

/// The line about it on the page.
pub fn line(app: &App, look: &Look) -> El {
    let texts = look.texts;
    let reset = (!app.list.layout.is_usual()).then(|| put_back(look, |app, _| app.reset_rows()));
    let change =
        Button::new(texts.customize).kind(Kind::Outline).size(Size::Sm).build(look, App::arrange_rows);
    line_with(look, texts.thread_rows, Some(texts.thread_rows_detail), reset)
        .key("thread-rows")
        .child(change.key("change").w(BUTTON).justify_center())
}

pub fn dialog(app: &App, look: &Look, layer: &mut Vec<El>) {
    if !app.arranging.open {
        return;
    }
    let (t, texts) = (&look.theme.t, look.texts);
    // Its menus open above the dialog.
    let mut above = Vec::new();
    let add = Button::new(texts.row_spacer)
        .kind(Kind::GhostMuted)
        .size(Size::Xs)
        .glyph(&icons::PLUS)
        .build(look, |app: &mut App| app.list.layout.add_spacer());
    let layout = heading(texts.row_layout, look).child(add.key("add"));
    let why = text(texts.row_status_note).key("status").font(font::SMALL).color(t.muted_foreground).wrap();
    let lanes = col()
        .key("layout")
        .w_full()
        .gap(8.0)
        .child(layout)
        .child(lanes::lanes(app, look, &mut above))
        .child(why);
    let body = col()
        .w_full()
        .gap(20.0)
        .child(preview::preview(app, look))
        .child(lanes)
        .child(height::choice(app, look));
    let reset = Button::new(texts.reset)
        .kind(Kind::Ghost)
        .enabled(!app.list.layout.is_usual())
        .build(look, |app: &mut App, tx: &mut Tx| {
            app.reset_rows();
            // It cannot be pressed again, so it would lose the focus to nothing.
            tx.focus("done", false);
        })
        .key("reset");
    let done = Button::new(texts.done_choosing).kind(Kind::Main).build(look, close).key("done");
    Sheet {
        key: "rows",
        title: texts.thread_rows,
        why: texts.thread_rows_why,
        width: WIDTH,
        body: Some(body),
        buttons: vec![reset, done],
        back: close,
    }
    .closable(look, layer);
    layer.append(&mut above);
}

fn close(app: &mut App) {
    app.arranging = Arranging::default();
}

/// What a part of the dialog is, with room for buttons at its end.
fn heading(said: &str, look: &Look) -> El {
    let said = text(said.to_owned()).font(font::SMALL).color(look.theme.t.muted_foreground);
    row().key("heading").w_full().gap(4.0).center_y().child(said).child(spacer())
}

impl App {
    pub fn arrange_rows(&mut self) {
        self.arranging = Arranging { open: true, ..Arranging::default() };
    }

    pub fn reset_rows(&mut self) {
        self.list.layout = Layout::default();
    }

    /// The arrows move the piece that has the focus.
    fn move_piece(&mut self, key: Key, pressed: &KeyEvent, tx: &mut Tx) -> bool {
        let layout = &mut self.list.layout;
        let Some((line, at)) = layout.find(key) else { return false };
        let beside = |by: isize| Line::ALL.get((line as usize).checked_add_signed(by)?).copied();
        let last = layout.on(line).len() - 1;
        let to = match pressed.key {
            Pressed::Left => at.checked_sub(1).map(|at| (line, at)),
            Pressed::Right => (at < last).then_some((line, at + 1)),
            Pressed::Up => beside(-1).map(|it| (it, at)),
            Pressed::Down => beside(1).map(|it| (it, at)),
            _ => return false,
        };
        let Some((to, place)) = to.filter(|it| Layout::takes(it.0, key)) else { return true };
        layout.put(key, to, place);
        let (now, left) = (layout.find(key), layout.on(line));
        let next = left.get(at).or(left.last()).map(|it| lanes::key(it.key()));
        let count = layout.on(to).len();
        let texts = self.spoken();
        let name = lanes::name(key.0, texts);
        let said = match now {
            Some((_, at)) => texts
                .row_part_moved
                .replacen("{}", name, 1)
                .replacen("{}", lanes::name_of(to, texts), 1)
                .replacen("{}", &(at + 1).to_string(), 1)
                .replacen("{}", &count.to_string(), 1),
            // A hidden spacer is gone, so what is in its place now goes on with the focus.
            None => texts.row_part_removed.replacen("{}", name, 1),
        };
        tx.announce(said, LiveRegion::Polite);
        if let Some(next) = if now.is_some() { Some(lanes::key(key)) } else { next } {
            tx.focus_when_shown(next, tx.focus_visible());
        }
        true
    }

    /// The pointer drags a piece over a line.
    fn drag_piece(&mut self, line: Line, [x, y]: [f32; 2]) {
        let Some(key) = self.arranging.dragged.filter(|it| Layout::takes(line, *it)) else { return };
        let before = |it: Key| {
            self.arranging
                .pieces
                .get(&it)
                .is_some_and(|[left, top, wide, high]| top + high < y || (*top <= y && left + wide / 2.0 < x))
        };
        let others = self.list.layout.on(line).iter().map(|it| it.key()).filter(|it| *it != key);
        let goes = (line, others.filter(|it| before(*it)).count());
        self.arranging.goes = Some(goes);
    }

    fn drop_piece(&mut self) {
        let arranging = &mut self.arranging;
        if let (Some(key), Some((line, at))) = (arranging.dragged.take(), arranging.goes.take()) {
            self.list.layout.put(key, line, at);
        }
    }

    fn menu_of(&mut self, part: Part) -> &mut MenuState {
        match part {
            Part::Title => &mut self.arranging.title,
            Part::Branch => &mut self.arranging.branch,
            _ => &mut self.arranging.machine,
        }
    }
}
