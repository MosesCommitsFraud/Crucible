//! Texts on such a page: as they read, and the fields to write them anew.

use crucible_kit::{Button, Kind, Look, Segments, Size, Sunk};
use crucible_proto::Remark;
use crucible_theme::{icons, size};
use rune::{El, IntoPressHandler, Key, KeyEvent, TextStyle, Tx, col, row};
use rune_kit::{Markdown, TextArea, TextInput};

use super::panel::{line, small};
use super::{Field, On, numbers};
use crate::app::App;

const BODY: TextStyle = TextStyle::new(14.0, 400.0).lh(22.75);
pub const FIELD: &str = "desk-text-field";
pub const TITLE: &str = "desk-title-field";
/// From how long on a remark is cut, until it is unfolded.
const LONG: usize = 2_000;

/// The button to write something anew, seen while the pointer is on what it changes.
pub fn pencil<M>(look: &Look, said: &str, on_press: impl IntoPressHandler<M>) -> El {
    let pencil = Button::sign(&icons::PENCIL, said).kind(Kind::GhostMuted).size(Size::Xs).sign_size(12.0);
    pencil.build(look, on_press).key("edit").group_opacity(0.0, 1.0)
}

/// Opens the field for one of the texts.
pub fn write(app: &mut App, on: On, field: Field, now: &str, tx: &mut Tx) {
    app.desk_mut(on).write(field, now);
    tx.focus_when_shown(FIELD, false);
}

/// Whether this text is being written anew.
pub fn is_writing(app: &App, on: On, field: &Field) -> bool {
    app.desk(on).writing.as_ref().is_some_and(|it| it.0 == *field)
}

/// The frame around a field of several lines.
pub fn frame(look: &Look, field: El) -> El {
    crucible_kit::well(look).key("frame").w_full().px(4.0).child(field.grow(1.0))
}

pub fn is_send(key: &KeyEvent) -> bool {
    key.key == Key::Enter && (key.mods.ctrl || key.mods.cmd) && !key.mods.shift && !key.mods.alt
}

/// The field for the title.
pub fn title(app: &App, on: On, label: &str, look: &Look) -> El {
    let texts = look.texts;
    let Some((_, words)) = &app.desk(on).writing else { return row() };
    let saving = app.is_saving(on);
    let field = TextInput::new(words)
        .label(label)
        .height(28.0)
        .width(None)
        .on_edit(move |app: &mut App| app.desk_mut(on).words())
        .on_submit(move |app: &mut App, _| app.save_writing(on))
        .on_key_preview(move |app: &mut App, key: &KeyEvent, _: &mut Tx| {
            key.key == Key::Escape && !app.is_acting(on) && app.desk_mut(on).writing.take().is_some()
        })
        .build(&look.theme.kit)
        .sunk_line(look)
        .key(TITLE);
    let cancel = Button::new(texts.cancel).kind(Kind::Ghost).size(Size::Xs).enabled(!saving);
    let words = if saving { texts.saving } else { texts.save };
    let save = Button::new(words).size(Size::Xs).enabled(!saving && app.can_save(on));
    row()
        .key("title")
        .w_full()
        .gap(6.0)
        .center_y()
        .child(row().key("field").w(0.0).grow(1.0).child(field.grow(1.0)))
        .child(cancel.build(look, move |app: &mut App| app.desk_mut(on).writing = None).key("cancel"))
        .child(save.build(look, move |app: &mut App| app.save_writing(on)).key("save"))
}

/// The field for a description or a remark, with a look at how it will be.
pub fn editor(app: &App, on: On, look: &Look, label: &str, example: &str) -> El {
    let texts = look.texts;
    let Some((_, words)) = &app.desk(on).writing else { return row() };
    let saving = app.is_saving(on);
    let preview = app.desk(on).preview;
    let names = [texts.markdown_write, texts.markdown_preview];
    let modes = Segments::new("markdown-mode", texts.markdown_mode, &names, Some(usize::from(preview)))
        .build(look, move |app: &mut App, at, tx: &mut Tx| {
            app.desk_mut(on).preview = at == 1;
            if at == 0 {
                tx.focus_when_shown(FIELD, false);
            }
        });
    let field = if preview {
        let empty = words.text.trim().is_empty();
        let muted = look.theme.t.muted_foreground;
        let body = if empty {
            small(texts.preview_nothing, muted)
        } else {
            body(app, on, "preview", &words.text, look)
        };
        let frame = col().key("preview").w_full().px(13.0).py(9.0).radius(size::CONTROL_RADIUS);
        frame.border(1.0, line(look)).child(body)
    } else {
        let field = TextArea::new(words)
            .plain()
            .label(label)
            .placeholder(example)
            .width(None)
            .auto_grow(6, 24)
            .return_inserts_newline(true)
            .on_edit(move |app: &mut App| app.desk_mut(on).words())
            .on_key_preview(move |app: &mut App, key: &KeyEvent, _: &mut Tx| {
                if on == On::Pull && app.completing_key(key) {
                    return true;
                }
                if is_send(key) {
                    app.save_writing(on);
                    return true;
                }
                key.key == Key::Escape && !app.is_acting(on) && app.desk_mut(on).writing.take().is_some()
            })
            .build(&look.theme.kit)
            .key(FIELD);
        frame(look, field)
    };
    let cancel = Button::new(texts.cancel).kind(Kind::Ghost).size(Size::Xs).enabled(!saving);
    let words = if saving { texts.saving } else { texts.save };
    let save = Button::new(words).size(Size::Xs).enabled(!saving && app.can_save(on));
    let acts = row()
        .key("acts")
        .w_full()
        .gap(8.0)
        .justify_end()
        .child(cancel.build(look, move |app: &mut App| app.desk_mut(on).writing = None).key("cancel"))
        .child(save.build(look, move |app: &mut App| app.save_writing(on)).key("save"));
    col().key("editor").w_full().gap(8.0).child(row().key("modes").child(modes)).child(field).child(acts)
}

/// Markdown of others, as it reads on this page.
pub fn body(app: &App, on: On, key: &str, said: &str, look: &Look) -> El {
    prose(app, on, key, said, look).build(&look.theme.kit)
}

/// The description of a pull request, whose tasks can be ticked.
pub fn tasks(app: &App, key: &str, said: &str, look: &Look) -> El {
    let ticked = |app: &mut App, _: &str, at, done| app.tick_task(at, done);
    prose(app, On::Pull, key, said, look).on_task(ticked).build(&look.theme.kit)
}

fn prose(app: &App, on: On, key: &str, said: &str, look: &Look) -> Markdown {
    let page = app.desk_page(on);
    let color = look.theme.t.foreground;
    let style = look.theme.markdown().body_font(BODY).text(color.alpha(color.a * 0.9));
    crate::pulls::written(key, &numbers::linked(said, page), style, look)
}

/// The words of a remark, or the field to change them.
pub fn words(app: &App, on: On, it: &Remark, look: &Look) -> Option<El> {
    let texts = look.texts;
    let field = Field::Remark(it.id.clone());
    if it.can_edit && is_writing(app, on, &field) {
        return Some(editor(app, on, look, texts.edit_comment, ""));
    }
    let said = it.body.trim();
    if said.is_empty() && !it.can_edit {
        return None;
    }
    let part = format!("whole-{}", it.id);
    let long = said.chars().count() > LONG;
    let open = app.desk(on).is_open(&part, false);
    let shown: String = if long && !open { said.chars().take(LONG).collect() } else { said.to_owned() };
    let more = long.then(|| {
        let words = if open { texts.show_less } else { texts.show_more_text };
        let more = Button::new(words).kind(Kind::GhostMuted).size(Size::Xs);
        more.build(look, move |app: &mut App| app.desk_mut(on).turn(&part)).key("more")
    });
    let now = it.body.clone();
    let edit = it.can_edit.then(|| {
        pencil(look, texts.edit_comment, move |app: &mut App, tx: &mut Tx| {
            write(app, on, field.clone(), &now, tx);
        })
    });
    let said = body(app, on, &format!("remark-{}", it.id), &shown, look);
    let said = col().key("said").grow(1.0).w(0.0).gap(4.0).items_start().child(said.w_full()).children(more);
    Some(row().key("words").w_full().gap(4.0).items_start().child(said).children(edit))
}
