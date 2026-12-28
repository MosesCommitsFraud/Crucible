//! The dialog where the user makes the card with the details of a thread their own.

use crucible_kit::{Button, Kind, Look, Size, Sunk};
use crucible_theme::{font, icons, size};
use rune::{El, Key, KeyEvent, TextEdit, Tx, col, icon, row, spacer, text};
use rune_kit::{Checkbox, TextInput};

use crate::app::App;
use crate::files::EditorKind;
use crate::info::face::Face;
use crate::info::items::{Item, Items};
use crate::info::order::{Block, Order};
use crate::info::place::program;
use crate::settings::lines::{group, setting};
use crate::sheet::Sheet;

const WIDTH: f32 = 640.0;
const LINE: f32 = 36.0;

/// What the dialog is at.
#[derive(Default)]
pub struct Shaping {
    open: bool,
    name: TextEdit,
    command: TextEdit,
}

impl App {
    pub fn shape_details(&mut self) {
        self.info = false;
        self.shaping = Shaping { open: true, ..Shaping::default() };
    }

    fn add_written_program(&mut self, tx: &mut Tx) {
        let (name, command) = (self.shaping.name.text.clone(), self.shaping.command.text.clone());
        if self.add_program(&name, &command) {
            (self.shaping.name, self.shaping.command) = Default::default();
            tx.focus_when_shown("own-name", false);
        }
    }

    /// Past the next one that has a line here.
    fn shift_block(&mut self, block: Block, up: bool) {
        let all: Vec<Block> =
            self.details.order.all().into_iter().filter(|it| !items(*it).is_empty()).collect();
        let Some(at) = all.iter().position(|it| *it == block) else { return };
        let to = if up { at.checked_sub(1) } else { Some(at + 1) };
        if let Some(to) = to.and_then(|it| all.get(it)) {
            self.details.order.put(block, *to, &[]);
        }
    }
}

fn close(app: &mut App) {
    app.shaping = Shaping::default();
}

pub fn dialog(app: &App, look: &Look, layer: &mut Vec<El>) {
    if !app.shaping.open {
        return;
    }
    let texts = look.texts;
    let body = col()
        .w_full()
        .child(face(app, look))
        .child(content(app, look))
        .child(programs(app, look))
        .child(own(app, look));
    let usual = app.has_usual_details();
    let reset = Button::new(texts.reset)
        .kind(Kind::Ghost)
        .enabled(!usual)
        .build(look, |app: &mut App, tx: &mut Tx| {
            app.reset_details();
            // It cannot be pressed again, so it would lose the focus to nothing.
            tx.focus("done", false);
        })
        .key("reset");
    let done = Button::new(texts.done_choosing).kind(Kind::Main).build(look, close).key("done");
    Sheet {
        key: "shape",
        title: texts.info,
        why: texts.shape_why,
        width: WIDTH,
        body: Some(body),
        buttons: vec![reset, done],
        back: close,
    }
    .bare(look, layer);
}

fn face(app: &App, look: &Look) -> El {
    let (texts, face) = (look.texts, &app.settings.face);
    let on = [texts.off, texts.on];
    let width = Face::WIDTHS.iter().position(|it| *it == face.width);
    let extent = Face::EXTENTS.iter().position(|it| *it == face.extent);
    let rows = vec![
        setting(
            look,
            "opens",
            texts.opens_details,
            Some(texts.opens_details_detail),
            &on,
            (Some(usize::from(app.settings.opens_details)), Some(1)),
            |app, at, _| app.open_details_first(at == 1),
        ),
        setting(
            look,
            "width",
            texts.shape_width,
            None,
            &[texts.shape_narrow, texts.shape_medium, texts.shape_wide],
            (width, Some(0)),
            |app, at, _| app.settings.face.width = Face::WIDTHS[at],
        ),
        setting(
            look,
            "extent",
            texts.shape_extent,
            Some(texts.shape_extent_detail),
            &[texts.shape_fitting, texts.shape_full, texts.shape_compact],
            (extent, Some(0)),
            |app, at, _| app.settings.face.extent = Face::EXTENTS[at],
        ),
        setting(
            look,
            "card",
            texts.shape_card,
            Some(texts.shape_card_detail),
            &on,
            (Some(usize::from(!face.bare)), Some(1)),
            |app, at, _| app.settings.face.bare = at == 0,
        ),
        setting(
            look,
            "ruled",
            texts.shape_ruled,
            None,
            &on,
            (Some(usize::from(!face.unruled)), Some(1)),
            |app, at, _| app.settings.face.unruled = at == 0,
        ),
        setting(
            look,
            "signs",
            texts.shape_programs,
            Some(texts.shape_programs_detail),
            &[texts.shape_button, texts.shape_signs],
            (Some(usize::from(face.signs)), Some(0)),
            |app, at, _| app.settings.face.signs = at == 1,
        ),
    ];
    group(look, "face", Some(texts.appearance), rows)
}

/// What decides whether a block is there. Nothing does for one that comes with another.
fn items(block: Block) -> &'static [Item] {
    match block {
        Block::Environment => &[Item::Environment],
        Block::OpenIn => &[Item::OpenIn],
        Block::Scripts => &[Item::Scripts],
        Block::Branch => &[Item::Branch],
        Block::Git => &[Item::GitActions, Item::Changes],
        Block::Repositories => &[],
        Block::Servers => &[Item::Servers],
        Block::Lineage => &[Item::Lineage],
        Block::Team => &[Item::Team],
        Block::Tasks => &[Item::Tasks],
        Block::Usage => &[Item::Usage],
        Block::Course => &[Item::Course],
        Block::Context => &[Item::Context],
        Block::MachineLoad => &[Item::MachineLoad],
    }
}

/// What is on the card, from top to bottom.
fn content(app: &App, look: &Look) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let blocks: Vec<Block> =
        app.details.order.all().into_iter().filter(|it| !items(*it).is_empty()).collect();
    let last = blocks.len() - 1;
    let mut rows = Vec::new();
    for (at, block) in blocks.into_iter().enumerate() {
        for (nth, item) in items(block).iter().enumerate() {
            let on = app.settings.details.has(*item);
            let check = Checkbox::new(on)
                .label(item.name(texts))
                .on_toggle(move |app: &mut App| app.settings.details.set(*item, !on))
                .build(&look.theme.kit)
                .key("shown");
            let arrow = |up: bool, on: bool| {
                let (glyph, said) = if up {
                    (&icons::CHEVRON_UP, texts.shape_up)
                } else {
                    (&icons::CHEVRON_DOWN, texts.shape_down)
                };
                Button::sign(glyph, &said.replacen("{}", block.name(texts), 1))
                    .kind(Kind::GhostMuted)
                    .size(Size::Xs)
                    .enabled(on)
                    .build(look, move |app: &mut App| app.shift_block(block, up))
                    .key(if up { "up" } else { "down" })
            };
            let arrows = (nth == 0).then(|| {
                row().key("arrows").gap(2.0).child(arrow(true, at > 0)).child(arrow(false, at < last))
            });
            rows.push(line(format!("{item:?}").to_lowercase()).child(check).child(spacer()).children(arrows));
        }
    }
    let hint = text(texts.shape_move).key("hint").font(font::SMALL).color(t.muted_foreground).wrap();
    let hint = row().w_full().px(16.0).py(10.0).child(hint.w(0.0).grow(1.0));
    group(look, "content", Some(texts.shape_content), rows.into_iter().chain([hint]).collect())
}

fn line(key: String) -> El {
    row().key(key).w_full().min_h(LINE).pl(16.0).pr(8.0).gap(10.0).center_y()
}

/// Those that are installed, and which of them are offered.
fn programs(app: &App, look: &Look) -> El {
    let (texts, hidden) = (look.texts, &app.details.programs.hidden);
    let known = app.editors.iter().map(|it| it.kind).chain([EditorKind::Folder]);
    let rows = known.map(|kind| {
        let on = !hidden.contains(&kind);
        let check = Checkbox::new(on)
            .label(kind.name(texts))
            .on_toggle(move |app: &mut App| app.show_program(kind, !on))
            .build(&look.theme.kit)
            .key("shown");
        line(format!("{kind:?}").to_lowercase()).child(check).child(spacer()).child(program(
            kind,
            size::ICON,
            look,
        ))
    });
    group(look, "programs", Some(texts.open_in_editor), rows.collect())
}

/// Those of the user, and what adds one.
fn own(app: &App, look: &Look) -> El {
    let (t, texts, kit) = (&look.theme.t, look.texts, &look.theme.kit);
    let mut rows: Vec<El> = Vec::new();
    for it in &app.details.programs.own {
        let name = it.name.clone();
        let remove = Button::sign(&icons::X, &format!("{}: {name}", texts.remove))
            .kind(Kind::GhostMuted)
            .size(Size::Xs)
            .build(look, move |app: &mut App| app.remove_program(&name))
            .key("remove");
        let sign = icon(&icons::TERMINAL, size::ICON).color(t.muted_foreground).a11y_hidden();
        let name = text(it.name.clone()).key("name").font(font::UI_MEDIUM).color(t.foreground).truncate();
        let command = text(it.command.clone()).key("command").font(font::CODE).color(t.muted_foreground);
        let line = line(format!("own-{}", it.name)).child(sign).child(name.shrink());
        rows.push(line.child(command.truncate().shrink()).child(spacer()).child(remove));
    }
    let field =
        |typed: &TextEdit, label: &'static str, hint: &'static str, edit: fn(&mut App) -> &mut TextEdit| {
            TextInput::new(typed)
                .label(label)
                .placeholder(hint)
                .width(None)
                .on_edit(edit)
                .build(kit)
                .sunk_line(look)
        };
    let ready = !app.shaping.name.text.trim().is_empty() && !app.shaping.command.text.trim().is_empty();
    let name = field(&app.shaping.name, texts.name, texts.name, |app| &mut app.shaping.name);
    let command = field(&app.shaping.command, texts.action_command, texts.shape_own_hint, |app| {
        &mut app.shaping.command
    });
    let add = Button::new(texts.add)
        .kind(Kind::Outline)
        .size(Size::Sm)
        .enabled(ready)
        .build(look, App::add_written_program)
        .key("add");
    let form = row()
        .key("form")
        .w_full()
        .px(16.0)
        .py(12.0)
        .gap(8.0)
        .center_y()
        .on_key_preview(|app: &mut App, key: &KeyEvent, tx: &mut Tx| {
            let adds = key.key == Key::Enter;
            if adds {
                app.add_written_program(tx);
            }
            adds
        })
        .child(col().w(0.0).grow(2.0).child(name.key("own-name")))
        .child(col().w(0.0).grow(3.0).child(command.key("own-command")))
        .child(add);
    rows.push(form);
    let why = text(texts.shape_own_detail).key("why").font(font::SMALL).color(t.muted_foreground).wrap();
    rows.push(row().w_full().px(16.0).py(10.0).child(why.w(0.0).grow(1.0)));
    group(look, "own", Some(texts.shape_own), rows)
}

impl App {
    /// What was chosen for single threads was against how it is now, so it goes.
    fn open_details_first(&mut self, on: bool) {
        if self.settings.opens_details != on {
            self.settings.opens_details = on;
            self.bare.clear();
            self.details.away = false;
        }
    }

    pub fn has_usual_details(&self) -> bool {
        self.settings.details.is_usual()
            && self.details.order.is_usual()
            && self.settings.face == Face::default()
            && self.settings.opens_details
    }

    /// The programs of the user stay, as nothing could bring them back.
    pub fn reset_details(&mut self) {
        self.stop_choosing_details();
        self.details.order = Order::default();
        (self.settings.details, self.settings.face) = (Items::default(), Face::default());
        self.open_details_first(true);
    }
}
