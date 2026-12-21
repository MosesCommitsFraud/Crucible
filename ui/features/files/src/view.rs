use std::collections::HashSet;

use crucible_kit::{Look, button, file_name, icon_button, placeholder, split_path};
use crucible_theme::{font, icons, size};
use rune::{
    El, Image, Key, KeyEvent, ScrollSpec, SurfaceFit, TextHighlight, Tx, col, el, icon, row, spacer, text,
};
use rune_kit::code_editor::CodeEditor;
use rune_kit::syntax::lang_for_path;
use rune_kit::{FileNode, Markdown, Menu, MenuItem, TextInput, Tree, TreeItem, TreeStyle};

use crate::{Browser, CODE, Change, Other, Quote, Text, contents, find, manage};

/// With this much room the tree stays beside the file.
pub(crate) const BOTH_FROM: f32 = 640.0;
const TREE: f32 = 220.0;
/// The field that looks for a file.
pub(crate) const NAMES: &str = "find-a-file";

/// How the view finds its state within the window's, and what it cannot do by itself.
pub struct Access<S> {
    pub read: fn(&S) -> &Browser,
    pub write: fn(&mut S) -> &mut Browser,
    /// Opens a file, at this line counted from 1.
    pub open: fn(&mut S, &str, Option<usize>, &mut Tx),
    /// Asks for what [`Browser::wanted`] returns.
    pub search: fn(&mut S),
    pub save: fn(&mut S),
    /// Opens the file with the program at this place, or with the usual one.
    pub open_with: fn(&mut S, Option<usize>, &mut Tx),
    /// Shows the file in its folder.
    pub reveal: fn(&mut S, &mut Tx),
    pub change: fn(&mut S, Change),
    /// Puts a file or folder into the trash of the system.
    pub trash: fn(&mut S, &str, &mut Tx),
    /// The file as an image, if it is one. With another version it has to be loaded again.
    pub picture: fn(&S, &str, &str) -> Option<Image>,
    /// Puts a part of the file into the message that is being written.
    pub quote: fn(&mut S, Quote, &mut Tx),
    /// Says in the language of the app why a file cannot be read.
    pub said: fn(&crucible_proto::Failure, &'static crucible_kit::Texts) -> String,
    /// Whether the files may be changed. Without, they can only be read, and only their names are searched.
    pub writable: bool,
}

impl<S> Clone for Access<S> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S> Copy for Access<S> {}

/// The tree and the open file, next to each other if there is room. `programs` can open a file too,
/// unless it is on another computer.
pub fn browser<S: 'static>(
    state: &S,
    look: &Look,
    access: Access<S>,
    room: f32,
    programs: Option<&[&str]>,
    layer: &mut Vec<El>,
) -> El {
    let browser = (access.read)(state);
    let both = room >= BOTH_FROM;
    if access.writable {
        manage::menu(browser, look, access, layer);
    }
    let body = row().key("files").w_full().grow(1.0).min_h(0.0);
    let Some(path) = browser.open.as_deref() else {
        return body.child(tree(state, look, access).w_full());
    };
    let tree = both.then(|| tree(state, look, access).w(TREE).fill(look.theme.panel));
    let page = browser.texts.get(path);
    let pane = col()
        .key("file")
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .child(bar(browser, path, page, look, access, both, programs, layer))
        .children(find::bar(browser, look, access))
        .children(page.filter(|it| it.newer.is_some()).map(|_| newer(look, access)))
        .child(match (page, &browser.other) {
            (Some(page), _) if browser.rendered && is_markdown(path) => rendered(path, page, look),
            (Some(page), _) => code(path, page, browser.marks(look), browser.leaving, look, access),
            (None, Some(Other::Binary(version))) => picture(state, look, access, path, version)
                .unwrap_or_else(|| placeholder(look, look.texts.file_binary)),
            (None, Some(Other::Large(version))) => picture(state, look, access, path, version)
                .unwrap_or_else(|| placeholder(look, look.texts.file_large)),
            (None, Some(Other::Failed(failure))) => placeholder(look, &(access.said)(failure, look.texts)),
            (None, None) => placeholder(look, look.texts.file_loading),
        });
    body.children(tree).child(pane)
}

fn tree<S: 'static>(state: &S, look: &Look, access: Access<S>) -> El {
    let (theme, texts, write) = (&look.theme, look.texts, access.write);
    let browser = (access.read)(state);
    let inside = browser.contents.on;
    let wanted = if inside { texts.find_contents } else { texts.find_file };
    let search = TextInput::new(&browser.search)
        .plain()
        .label(wanted)
        .placeholder(wanted)
        .width(None)
        .on_edit(move |state: &mut S| &mut write(state).search)
        .on_change(move |state: &mut S, _| {
            write(state).plant();
            (access.search)(state);
        })
        .build(&theme.kit)
        .key(NAMES);
    let search = row()
        .key("find-file")
        .w_full()
        .h(size::HEADER)
        .px(12.0)
        .gap(8.0)
        .center_y()
        .child(icon(&icons::SEARCH, size::ICON).color(theme.muted).a11y_hidden())
        .child(search.grow(1.0).min_w(0.0))
        .children(access.writable.then(|| contents::switch(inside, look, access)));
    let body = match &browser.files {
        _ if inside => contents::found(browser, look, access),
        None => placeholder(look, texts.files_loading),
        Some(_) if browser.tree.is_empty() => placeholder(look, texts.nothing_found),
        Some(files) => {
            let changed: HashSet<String> =
                browser.texts.iter().filter(|it| it.1.changed()).map(|it| it.0.clone()).collect();
            let dot = theme.text;
            let mut style = TreeStyle::from_kit(&theme.kit)
                .label(font::UI, theme.text, theme.text)
                .chevron_colors(theme.muted, theme.muted)
                .radius(size::CONTROL_RADIUS)
                .hover(theme.raised)
                .chevron_only_folders(true);
            (style.row_height, style.selected) = (size::ROW, theme.raised);
            let tree = Tree::new(
                move |state: &S| &(access.read)(state).tree,
                move |state: &mut S| &mut write(state).tree,
                FileNode::label,
            )
            .name(texts.files_tab)
            .row(move |node, row| {
                let item = TreeItem::file(node, row);
                if changed.contains(&node.path) { item.dot(dot) } else { item }
            })
            .style(style)
            .open_on_click(true)
            .on_open(move |state: &mut S, path, tx| (access.open)(state, path, None, tx));
            // Only what may be changed has a menu and can be renamed.
            let tree = if !access.writable {
                tree
            } else {
                tree.on_menu(move |state: &mut S, path, at, _| {
                    write(state).managing.0 = Some((Some(path.to_owned()), at))
                })
                .on_background_menu(move |state: &mut S, at, _| write(state).managing.0 = Some((None, at)))
                .on_rename(move |state: &mut S, path, name, _| {
                    if let Some(change) = write(state).named_as(path, name) {
                        (access.change)(state, change);
                    }
                })
                .on_rename_cancel(move |state: &mut S, _, _| write(state).plant())
            };
            let tree = tree.build(state, &theme.kit).grow(1.0).min_h(0.0);
            let more = files.cut.then(|| more(look, texts.files_cut));
            col()
                .key("list")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .child(col().key("tree").w_full().grow(1.0).min_h(0.0).px(6.0).child(tree))
                .children(more)
        }
    };
    col().key("all").h_full().min_h(0.0).child(search).child(body)
}

#[expect(clippy::too_many_arguments, reason = "each is a different thing to show")]
fn bar<S: 'static>(
    browser: &Browser,
    path: &str,
    page: Option<&Text>,
    look: &Look,
    access: Access<S>,
    both: bool,
    programs: Option<&[&str]>,
    layer: &mut Vec<El>,
) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let back = (!both).then(|| {
        icon_button(look, &icons::ARROW_LEFT, texts.all_files)
            .key("back")
            .on_press(move |state: &mut S| (access.write)(state).close())
    });
    let save = page.filter(|it| it.changed() && it.newer.is_none()).map(|it| {
        let ready = it.saved.is_some() && it.saving.is_none();
        button(look, texts.save, true, ready, move |state: &mut S| (access.save)(state)).key("save")
    });
    let markdown = is_markdown(path).then(|| {
        let rendered = browser.rendered;
        let button = icon_button(look, &icons::EYE, texts.file_rendered).key("rendered").checked(rendered);
        let button = if rendered { button.fill(theme.raised) } else { button };
        button.on_press(move |state: &mut S| (access.write)(state).rendered = !rendered)
    });
    let quote = browser.quote().filter(|_| access.writable).map(|quote| {
        button(look, texts.to_the_agent, false, true, move |state: &mut S, tx: &mut Tx| {
            (access.quote)(state, quote.clone(), tx);
        })
        .key("quote")
        .border(1.0, theme.line)
    });
    let menu = programs.map(|programs| {
        let menu = Menu::new("open-in")
            .label(texts.open_in)
            .trigger(icon_button(look, &icons::EXTERNAL_LINK, texts.open_in))
            .open_state(&browser.menu, move |state: &mut S| &mut (access.write)(state).menu);
        let menu = programs.iter().enumerate().fold(menu, |menu, (place, name)| {
            let item = MenuItem::new(*name).key(format!("program-{place}"));
            menu.item(item.on_select_tx(move |state: &mut S, tx| (access.open_with)(state, Some(place), tx)))
        });
        let menu = if programs.is_empty() { menu } else { menu.separator() };
        menu.item(
            MenuItem::new(texts.usual_program)
                .key("usual")
                .on_select_tx(move |state: &mut S, tx| (access.open_with)(state, None, tx)),
        )
        .item(
            MenuItem::new(texts.show_in_folder)
                .key("reveal")
                .on_select_tx(move |state: &mut S, tx| (access.reveal)(state, tx)),
        )
        .build(&theme.kit, layer)
    });
    row()
        .key("file-bar")
        .w_full()
        .h(size::HEADER)
        .pl(if both { 16.0 } else { 8.0 })
        .pr(8.0)
        .gap(8.0)
        .center_y()
        .children(back)
        .children(file_name(look, path))
        .child(spacer())
        .children(browser.leaving.then(|| {
            text(texts.tab_leaves)
                .key("leaving")
                .font(font::SMALL)
                .color(theme.muted)
                .live_region(rune::LiveRegion::Polite)
        }))
        .children(markdown)
        .children(quote)
        .children(save)
        .children(menu)
}

/// The file was changed by someone else too, and the user has to choose.
fn newer<S: 'static>(look: &Look, access: Access<S>) -> El {
    let (theme, texts) = (&look.theme, look.texts);
    let choose = move |mine| move |state: &mut S| (access.write)(state).settle(mine);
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

/// An image as large as it is, or as there is room for it.
fn picture<S: 'static>(state: &S, look: &Look, access: Access<S>, path: &str, version: &str) -> Option<El> {
    let image = (access.picture)(state, path, version).filter(|it| it.error().is_none())?;
    let [width, height] = image.intrinsic_size().unwrap_or_default();
    let shown = el()
        .key("picture")
        .w_full()
        .h_full()
        .max_w(width)
        .max_h(height)
        .role("img")
        .label(split_path(path).1)
        .pixels_fit(image.pixels(), SurfaceFit::Fit);
    Some(
        col()
            .key("image")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .padding(24.0)
            .center()
            .fill(look.theme.code)
            .child(shown),
    )
}

fn code<S: 'static>(
    path: &str,
    page: &Text,
    marks: Vec<TextHighlight>,
    leaving: bool,
    look: &Look,
    access: Access<S>,
) -> El {
    let theme = &look.theme;
    let write = access.write;
    let editor = CodeEditor::new(&page.edit)
        .plain()
        .key(CODE)
        // Tab indents, so the keyboard needs another way out of the text: Escape, then Tab. The first Escape
        // stays in the text and says so in the bar; a second one lets go of the keyboard as it always did.
        .indent_with_tab(!leaving)
        .on_key(move |state: &mut S, key: &KeyEvent, _: &mut Tx| {
            let browser = write(state);
            let armed = browser.leaving;
            browser.leaving = match key.key {
                Key::Escape => !armed,
                Key::Tab => armed,
                _ => false,
            };
            key.key == Key::Escape && !armed
        })
        .on_blur(move |state: &mut S, _: &mut Tx| write(state).leaving = false)
        .label(split_path(path).1)
        .language_opt(lang_for_path(path).map(str::to_owned))
        .syntax_theme(theme.syntax)
        .style(theme.fonts.code)
        .wrap(look.wrap)
        .reveal_caret_on_focus(true)
        .read_only(!access.writable)
        .text_highlights(marks)
        .on_change(move |state: &mut S, _| write(state).look())
        .on_edit_opt(move |state: &mut S| {
            let browser = write(state);
            browser.texts.get_mut(browser.open.as_ref()?).map(|it| &mut it.edit)
        })
        .build(&theme.kit);
    col()
        .key(format!("code-{path}"))
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(editor)
}

fn is_markdown(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path).to_ascii_lowercase();
    name.ends_with(".md") || name.ends_with(".markdown")
}

/// Markdown as it reads. Links lead nowhere, since they may point anywhere.
fn rendered(path: &str, page: &Text, look: &Look) -> El {
    let said = Markdown::new(page.edit.text.as_str())
        .key("markdown")
        .selectable(true)
        .scroll_wide(true)
        .style(look.theme.markdown().body_font(font::UI))
        .build(&look.theme.kit);
    let said = col().key("said").w_full().max_w(look.chat).px(24.0).py(16.0).child(said);
    col()
        .key(format!("rendered-{path}"))
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .child(row().key("middle").w_full().justify_center().child(said))
}

/// Says below a list that it is not complete.
pub(crate) fn more(look: &Look, words: &str) -> El {
    row()
        .key("more")
        .w_full()
        .px(12.0)
        .py(8.0)
        .child(text(words.to_owned()).font(font::SMALL).color(look.theme.muted).wrap())
}
