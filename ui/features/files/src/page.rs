//! What is in the open file.

use crucible_kit::{Button, Kind, Look, Size, button, diagram, no_preview, placeholder, split_path};
use crucible_proto::{Failure, Reason};
use crucible_theme::{Theme, font, icons, size};
use rune::{
    Align, Color, Cursor, El, Key, KeyEvent, ScrollSpec, TextHighlight, TextStyle, Tx, col, icon, row, text,
};
use rune_kit::code_editor::CodeEditor;
use rune_kit::syntax::lang_for_path;
use rune_kit::{GutterLineFill, Kit};

use crate::habits::Reads;
use crate::view::{Access, Programs};
use crate::{Browser, CODE, Marking, Other, Text, find, image, is_outside, notebook, prose, table};

/// `room` is how wide it is.
pub(crate) fn page<S: 'static>(
    state: &S,
    path: &str,
    room: f32,
    look: &Look,
    access: Access<S>,
    programs: Option<&Programs<'_>>,
) -> El {
    let browser = (access.read)(state);
    let texts = look.texts;
    let page = browser.texts.get(path);
    let shown = match (page, &browser.other) {
        (Some(page), _) if browser.is_rendered() => match browser.reads() {
            Some(Reads::Table(between)) => {
                let written = &page.edit.text;
                let table = browser.table.of(path, page.edit.content_revision(), written, between);
                let sight = (browser.table.sight, room);
                table::table(path, split_path(path).1, table, sight, look, access.write)
            }
            Some(Reads::Diagram) => drawn(path, page, room, look, access),
            Some(Reads::Notebook) => {
                let written = (page.edit.content_revision(), page.edit.text.as_str());
                notebook::view(state, look, access, path, written)
            }
            Some(Reads::Page) => (access.preview)(state, look, path, &page.version, room)
                .unwrap_or_else(|| code(path, page, browser, look, access)),
            // A picture that cannot be shown still has its text.
            Some(Reads::Picture) => image::picture(state, look, access, path, &page.version)
                .unwrap_or_else(|| code(path, page, browser, look, access)),
            _ => prose::rendered(state, path, page, look, access),
        },
        (Some(page), _) => code(path, page, browser, look, access),
        (None, Some(other @ (Other::Binary(version) | Other::Large(version)))) => {
            (access.preview)(state, look, path, version, room)
                .or_else(|| image::picture(state, look, access, path, version))
                .unwrap_or_else(|| {
                    if matches!(other, Other::Large(_)) {
                        placeholder(look, texts.file_large)
                    } else {
                        unseen(look, path)
                    }
                })
        }
        (None, Some(Other::Failed(failure))) => failed(state, path, failure, look, access, programs),
        (None, None) => placeholder(look, texts.file_loading),
    };
    let failed = page.is_none() && matches!(browser.other, Some(Other::Failed(_)));
    col()
        .key("file")
        .w_full()
        .h_full()
        .min_w(0.0)
        .min_h(0.0)
        .children(find::bar(browser, look, access))
        .children(page.filter(|it| it.newer.is_some()).map(|_| newer(look, access)))
        .children((is_outside(path) && !failed).then(|| outside(path, look, access, programs)))
        .child(shown)
}

/// Opens a file in the program that was taken last, or shows it in its folder.
fn ways<S: 'static>(path: &str, look: &Look, access: Access<S>, programs: &Programs<'_>) -> [El; 2] {
    let (usual, opened, shown) = (programs.usual, path.to_owned(), path.to_owned());
    let small = |said: &'static str| Button::new(said).kind(Kind::Outline).size(Size::Xs);
    let open = small(look.texts.open_in_editor).build(look, move |state: &mut S, tx: &mut Tx| {
        (access.open_with)(state, &opened, usual, tx);
    });
    let show = small(look.texts.show_in_folder)
        .build(look, move |state: &mut S, tx: &mut Tx| (access.reveal)(state, &shown, tx));
    [open.key("in-editor"), show.key("in-folder")]
}

/// Says of a file that it is none of the project, which is why it cannot be changed here.
fn outside<S: 'static>(path: &str, look: &Look, access: Access<S>, programs: Option<&Programs<'_>>) -> El {
    let theme = &look.theme;
    let ways = programs.map(|it| ways(path, look, access, it));
    row()
        .key("outside")
        .w_full()
        .px(16.0)
        .py(6.0)
        .gap(8.0)
        .center_y()
        .child(icon(&icons::LOCK, size::ICON).color(theme.muted).a11y_hidden())
        .child(
            text(look.texts.outside_read_only).font(font::SMALL).color(theme.muted).wrap().grow(1.0).shrink(),
        )
        .children(ways.into_iter().flatten())
}

/// Says why a file cannot be read, and where it was looked for.
fn failed<S: 'static>(
    state: &S,
    path: &str,
    failure: &Failure,
    look: &Look,
    access: Access<S>,
    programs: Option<&Programs<'_>>,
) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let style = TextStyle::new(12.0, 400.0).lh(20.0);
    let line = |key: &'static str, said: String, ink: Color| {
        text(said).key(key).w_full().font(style).color(ink).align(Align::Center).wrap()
    };
    let native = |path: String| {
        // One of another computer may be joined with the signs of this one.
        if path.starts_with('/') {
            path.replace('\\', "/")
        } else if path.contains('\\') {
            path.replace('/', "\\")
        } else {
            path
        }
    };
    let whole = native((access.full_path)(state, path));
    let tried = text(whole)
        .key("path")
        .w_full()
        .font(TextStyle { size: 12.0, line_height: 20.0, ..look.theme.fonts.code })
        .color(t.foreground)
        .align(Align::Center)
        .wrap()
        .wrap_anywhere()
        .selectable(true);
    let tried = col()
        .key("tried")
        .w_full()
        .child(line("said", texts.path_tried.to_owned(), t.muted_foreground))
        .child(tried);
    // Another program may still do something with whatever is there.
    let there = failure.reason != Some(Reason::NoFile)
        && (is_outside(path) || matches!(failure.reason, Some(Reason::OutsideProject | Reason::IsFolder)));
    let ways = programs.filter(|_| there).map(|it| {
        row().key("ways").w_full().justify_center().gap(8.0).children(ways(path, look, access, it))
    });
    let folder = (!there && !is_outside(path)).then(|| (access.root)(state)).flatten().map(|folder| {
        line("folder", texts.folder_tried.replacen("{}", &native(folder), 1), t.muted_foreground)
            .wrap_anywhere()
            .selectable(true)
    });
    col()
        .key("unread")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .justify_center()
        .px(24.0)
        .py(24.0)
        .gap(12.0)
        .role("alert")
        .child(line("why", (access.said)(failure, texts), t.destructive))
        .child(tried)
        .children(folder)
        .children(ways)
}

/// Says of a file that is no text which programs could show it.
fn unseen(look: &Look, path: &str) -> El {
    let name = split_path(path).1;
    let texts = look.texts;
    let end = name.rsplit_once('.').map(|it| it.1).filter(|it| !it.is_empty());
    no_preview(
        look,
        &end.map_or_else(
            || texts.save_for_kind.to_owned(),
            |it| texts.save_for_ending.replacen("{}", &format!(".{}", it.to_lowercase()), 1),
        ),
    )
}

/// How wide a digit of the font for code is, as a share of its size.
const DIGIT: f32 = 0.6;

/// The kit with the colour that lines are numbered in.
pub(crate) fn numbered(theme: &Theme) -> Kit {
    let mut kit = theme.kit.clone();
    kit.c.text_faint = theme.page.number;
    (kit.c.layer_01, kit.c.border_muted) = (Color::TRANSPARENT, theme.code);
    kit
}

/// What the editor has no setting for: the numbers stand at the right of their column, for which their text
/// has to wrap, and the line the cursor is in has a colour of its own.
fn touch_up(part: &mut El, line: Color) {
    if part.text.as_ref().is_some_and(|it| it.align == Align::End) {
        part.set_wrap();
    }
    if part.key.as_deref().is_some_and(|it| it.ends_with("active-line")) {
        part.set_fill(line);
    }
    part.children.iter_mut().for_each(|it| touch_up(it, line));
}

/// Where the text of a file is.
pub fn place(path: &str) -> String {
    format!("code-{path}")
}

fn code<S: 'static>(path: &str, page: &Text, browser: &Browser, look: &Look, access: Access<S>) -> El {
    let (theme, write, leaving) = (&look.theme, access.write, browser.leaving);
    let marks: Vec<TextHighlight> = browser.marks(look);
    let lines = page.edit.text.bytes().filter(|it| *it == b'\n').count() + 1;
    let digit = theme.fonts.code.size * DIGIT;
    let wide = (lines.max(10).ilog10() + 4) as f32 * digit + 2.0;
    let above = page.edit.text.as_bytes()[..page.edit.focus.min(page.edit.text.len())].iter();
    let here = above.filter(|it| **it == b'\n').count();
    let mut editor = CodeEditor::new(&page.edit)
        .plain()
        .key(CODE)
        // Tab indents, so the keyboard needs another way out of the text: Escape, then Tab. The first Escape
        // stays in the text and says so in the bar; a second one lets go of the keyboard as it always did.
        .indent_with_tab(!leaving)
        .on_key(move |state: &mut S, key: &KeyEvent, _: &mut Tx| {
            let browser = write(state);
            // The first one lets go of what is offered for the marked lines.
            if key.key == Key::Escape && access.writable && browser.marked().is_some() {
                browser.marking = Marking::Dismissed;
                return true;
            }
            let armed = browser.leaving;
            browser.leaving = match key.key {
                Key::Escape => !armed,
                Key::Tab => armed,
                _ => false,
            };
            key.key == Key::Escape && !armed
        })
        .on_blur(move |state: &mut S, _: &mut Tx| write(state).leaving = false)
        // The same lines may be marked once more, which is no change.
        .on_input_press(move |state: &mut S, _, tx: &mut Tx| {
            write(state).marks_on(tx);
            false
        })
        .on_input_selection(move |state: &mut S, tx: &mut Tx| write(state).marks_on(tx))
        .label(split_path(path).1)
        .language_opt(lang_for_path(path).map(str::to_owned))
        .syntax_theme(theme.syntax)
        .style(theme.fonts.code)
        .wrap_anywhere(true)
        .wrap(browser.wrap.unwrap_or(look.wrap))
        .gutter_width(wide.round())
        .padding(digit, 8.0)
        .gutter_line_fill(GutterLineFill::line(here).number_color(theme.page.picked.number))
        .reveal_caret_on_focus(true)
        .read_only(!access.writable || !browser.may_write())
        .text_highlights(marks)
        .on_change(move |state: &mut S, tx: &mut Tx| {
            write(state).look();
            write(state).typed_now(tx);
        })
        .on_edit_opt(move |state: &mut S| {
            let browser = write(state);
            browser.texts.get_mut(browser.open.as_ref()?).map(|it| &mut it.edit)
        })
        .build(&numbered(theme));
    touch_up(&mut editor, theme.page.here);
    col()
        .key(place(path))
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .fill(theme.code)
        .scroll(ScrollSpec::default())
        .child(editor)
}

/// A diagram, smaller where it has less room than it needs. Without one, its text is still there.
fn drawn<S: 'static>(path: &str, page: &Text, room: f32, look: &Look, access: Access<S>) -> El {
    const AROUND: f32 = 24.0;
    let source = page.edit.text.clone();
    let room = [(room - 2.0 * AROUND).max(1.0), f32::INFINITY];
    let Some(drawn) = diagram(&look.theme, &source, room) else {
        return placeholder(look, look.texts.no_diagram);
    };
    let drawn = row()
        .key("drawn")
        .w_full()
        .justify_center()
        .radius(6.0)
        .cursor(Cursor::ZoomIn)
        .role("button")
        .label(look.texts.expand_diagram)
        .focusable(true)
        .on_press(move |state: &mut S| (access.enlarge_diagram)(state, source.clone()))
        .child(drawn.el);
    col()
        .key(format!("drawn-{path}"))
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .padding(AROUND)
        .scroll(ScrollSpec::default())
        .child(drawn)
}

/// The file was changed by someone else too, and the user has to choose.
fn newer<S: 'static>(look: &Look, access: Access<S>) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let choose = move |mine| move |state: &mut S, tx: &mut Tx| (access.write)(state).settle(mine, tx);
    row()
        .key("newer")
        .w_full()
        .px(16.0)
        .py(8.0)
        .gap(8.0)
        .center_y()
        .role("alert")
        .child(icon(&icons::ALERT_TRIANGLE, size::ICON).color(theme.muted).a11y_hidden())
        .child(text(texts.because_moved).font(font::UI).color(theme.text).wrap().grow(1.0).shrink())
        .child(button(look, texts.take_theirs, false, true, choose(false)).key("theirs"))
        .child(button(look, texts.keep_mine, false, true, choose(true)).key("mine"))
}
