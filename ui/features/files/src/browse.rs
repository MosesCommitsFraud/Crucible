//! All files as a tree, and the field that looks for one.

use std::collections::HashSet;

use crucible_kit::{Button, Kind, Look, Size, tree_item, tree_style};
use crucible_proto::Failure;
use crucible_theme::{font, icons};
use rune::{Cursor, DragPayload, El, TextStyle, Tx, col, row, text};
use rune_kit::{FileNode, TextInput, Tree};

use crate::view::{Access, NAMES, more};
use crate::{Browser, contents};

/// A file or a folder that is dragged out of the tree, by its path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dragged(pub String);

impl Browser {
    /// Whether every folder that is listed is open.
    fn all_open(&self) -> bool {
        self.folders().all(|it| self.tree.is_expanded(it))
    }

    fn fold_all(&mut self, open: bool) {
        if open { self.tree.expand_all() } else { self.tree.collapse_all() }
    }

    fn has_folders(&self) -> bool {
        self.folders().next().is_some()
    }

    fn folders(&self) -> impl Iterator<Item = &str> {
        let mut left: Vec<&str> = self.tree.children(None).collect();
        std::iter::from_fn(move || {
            while let Some(it) = left.pop() {
                if self.tree.is_branch(it) {
                    left.extend(self.tree.children(Some(it)));
                    return Some(it);
                }
            }
            None
        })
    }
}

pub(crate) fn pane<S: 'static>(state: &S, look: &Look, access: Access<S>) -> El {
    let browser = (access.read)(state);
    let project = (access.project)(state);
    let failed = browser.unlisted.as_ref().map(|it| unlisted(it, look, access));
    let body = match &browser.files {
        _ if browser.contents.on => contents::found(browser, look, access),
        None if failed.is_some() => col().key("list").w_full().grow(1.0),
        None => said(look, look.texts.files_loading),
        Some(_) if browser.tree.is_empty() => said(look, look.texts.no_files),
        Some(files) => {
            let more = files.cut.then(|| more(look, look.texts.files_cut));
            let tree = tree(state, look, access, &project);
            col()
                .key("list")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .child(col().key("tree").w_full().grow(1.0).min_h(0.0).px(16.0).child(tree))
                .children(more)
        }
    };
    col()
        .key("all")
        .w_full()
        .h_full()
        .min_h(0.0)
        .child(head(browser, look, access, &project))
        .children(failed)
        .child(body)
}

/// Says why there is no list, or only an old one. A press asks again, where that is possible.
fn unlisted<S: 'static>(failure: &Failure, look: &Look, access: Access<S>) -> El {
    let (t, texts) = (&look.theme.t, look.texts);
    let why = (access.said)(failure, texts);
    let said = if access.refresh.is_some() { texts.press_to_retry.replacen("{}", &why, 1) } else { why };
    let words = text(said.clone()).key("words").w_full().font(TextStyle::new(12.0, 400.0).lh(20.0));
    let row = row().key("unlisted").w_full().padding(16.0).child(words.color(t.destructive).wrap());
    match access.refresh {
        Some(refresh) => row
            .role("button")
            .label(said)
            .cursor(Cursor::Pointer)
            .focusable(true)
            .focus_ring(2.0, -2.0, look.focus)
            .on_press(move |state: &mut S| refresh(state)),
        None => row.role("alert"),
    }
}

/// One sentence instead of the tree.
fn said(look: &Look, words: &str) -> El {
    let words = text(words.to_owned()).key("words").font(font::SMALL).color(look.theme.t.muted_foreground);
    row().key("said").w_full().grow(1.0).items_start().px(12.0).py(4.0).role("status").child(words.wrap())
}

fn head<S: 'static>(browser: &Browser, look: &Look, access: Access<S>, project: &str) -> El {
    let (theme, texts, write) = (&look.theme, look.texts, access.write);
    let small = |glyph, said: &'static str| {
        Button::sign(glyph, said).kind(Kind::GhostMuted).size(Size::Xs).sign_size(14.0).help(said)
    };
    let refresh = access.refresh.map(|refresh| {
        small(&icons::REFRESH_CW, texts.refresh_files).build(look, move |state: &mut S| refresh(state))
    });
    let inside = browser.contents.on;
    let (label, hint) = if inside {
        (texts.find_contents.to_owned(), texts.find_contents)
    } else {
        (texts.search_files_of.replace("{}", project), texts.search_files)
    };
    let field = TextInput::new(&browser.search)
        .plain()
        .label(label)
        .placeholder(hint)
        .width(None)
        .on_edit(move |state: &mut S| &mut write(state).search)
        .on_change(move |state: &mut S, _| {
            write(state).plant();
            (access.search)(state);
        })
        .build(&theme.kit)
        .key(NAMES);
    let names = inside.then(|| {
        Button::sign(&icons::X, texts.search_files)
            .kind(Kind::GhostMuted)
            .size(Size::Xs)
            .help(texts.search_files)
            .build(look, move |state: &mut S, tx: &mut Tx| {
                let browser = write(state);
                browser.contents.on = false;
                browser.plant();
                tx.focus(NAMES, tx.focus_visible());
            })
            .key("names")
    });
    let ring = theme.t.ring;
    let field = row()
        .key("find-file")
        .w(0.0)
        .grow(1.0)
        .h(28.0)
        .pr(if inside { 4.0 } else { 0.0 })
        .gap(4.0)
        .center_y()
        .radius(8.0)
        .focus_within_ring(2.0, -2.0, ring)
        .child(field.w(0.0).grow(1.0))
        .children(inside.then(|| contents::options(browser, look, access)))
        .children(names);
    let folds = (!inside && browser.has_folders()).then(|| {
        let open = browser.all_open();
        let (glyph, said) = if open {
            (&icons::CHEVRONS_DOWN_UP, texts.close_folders)
        } else {
            (&icons::CHEVRONS_UP_DOWN, texts.open_folders)
        };
        small(glyph, said).build(look, move |state: &mut S| write(state).fold_all(!open)).key("folds")
    });
    row()
        .key("find-bar")
        .w_full()
        .h(40.0)
        .pb(4.0)
        .px(8.0)
        .gap(4.0)
        .center_y()
        .children(refresh.map(|it| it.key("refresh")))
        .child(field)
        .children(folds)
}

fn tree<S: 'static>(state: &S, look: &Look, access: Access<S>, project: &str) -> El {
    let (theme, write) = (look.theme.clone(), access.write);
    let browser = (access.read)(state);
    let changed: HashSet<String> =
        browser.texts.iter().filter(|it| it.1.changed()).map(|it| it.0.clone()).collect();
    let style = tree_style(&theme);
    let tree = Tree::new(
        move |state: &S| &(access.read)(state).tree,
        move |state: &mut S| &mut write(state).tree,
        FileNode::label,
    )
    .name(look.texts.files_of.replace("{}", project))
    .row(move |node, _| {
        let item = tree_item(&theme, node);
        if changed.contains(&node.path) { item.dot(theme.text) } else { item }
    })
    .style(style)
    .open_on_click(true)
    .on_open(move |state: &mut S, path, tx| (access.open)(state, path, None, tx));
    // Only what may be changed has a menu and can be renamed.
    let tree = if !access.writable {
        tree
    } else {
        tree.on_menu(move |state: &mut S, path, at, _| write(state).managing.show(Some(path.to_owned()), at))
            .on_background_menu(move |state: &mut S, at, _| write(state).managing.show(None, at))
            .on_rename(move |state: &mut S, path, name, _| {
                if let Some(change) = write(state).named_as(path, name) {
                    (access.change)(state, change);
                }
            })
            .on_rename_cancel(move |state: &mut S, _, _| write(state).plant())
            .on_drag_payload(|_: &S, path| Some(DragPayload::new(Dragged(path.to_owned()))))
    };
    tree.build(state, &look.theme.kit).grow(1.0).min_h(0.0)
}
