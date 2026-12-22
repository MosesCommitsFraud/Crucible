//! The changed files as a tree beside the changes.

use std::cmp::Ordering;

use crucible_kit::{Button, Kind, Look, Size, tree_item, tree_style};
use crucible_theme::{font, icons};
use rune::{Color, El, Tx, col, el, row, spacer, text};
use rune_kit::diff::FileStatus;
use rune_kit::{FileNode, FileTree, Tree, TreeModel};
use serde::{Deserialize, Serialize};

use crate::view::Access;
use crate::{Review, order};

/// How the user likes to see the files, whatever the changes are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Aside {
    pub tree: bool,
    /// How wide the tree is, once the user moved its edge.
    pub wide: Option<f32>,
    pub hides_tests: bool,
}

pub(crate) type Files = TreeModel<FileNode<FileStatus>>;

/// The files in the order of the changes, with all folders open except those the user had closed.
pub(crate) fn plant<'a>(files: impl Iterator<Item = (&'a str, FileStatus)> + Clone, before: &Files) -> Files {
    let mut tree = FileTree::new().key("tree").build(files.clone().map(|it| (it.0, it.1)));
    let places = order::first_places(files.map(|it| it.0));
    let place = |node: &FileNode<_>| places.get(node.path.as_str()).copied().unwrap_or(usize::MAX);
    tree.sort_by(|a, b| place(a).cmp(&place(b)).then(Ordering::Equal));
    let closed: Vec<String> =
        folders(before).filter(|it| !before.is_expanded(it)).map(str::to_owned).collect();
    tree.expand_all();
    closed.iter().for_each(|it| tree.set_expanded(it, false));
    if let Some(chosen) = before.cursor().filter(|it| tree.contains(it)) {
        tree.select(chosen);
    }
    tree
}

fn folders(tree: &Files) -> impl Iterator<Item = &str> {
    let mut left: Vec<&str> = tree.children(None).collect();
    std::iter::from_fn(move || {
        while let Some(it) = left.pop() {
            if tree.is_branch(it) {
                left.extend(tree.children(Some(it)));
                return Some(it);
            }
        }
        None
    })
}

impl Review {
    pub fn aside(&self) -> Aside {
        self.aside
    }

    pub fn set_aside(&mut self, aside: Aside) {
        let again = self.aside.hides_tests != aside.hides_tests;
        self.aside = aside;
        if again {
            self.sort_again();
        }
    }

    pub(crate) fn hide_tests(&mut self, hides: bool) {
        self.asked = None;
        self.set_aside(Aside { hides_tests: hides, ..self.aside });
    }

    /// Shows the tree, with the keyboard in it.
    pub fn open_files(&mut self, tx: &mut Tx) {
        self.aside.tree = true;
        tx.focus_when_shown("tree", false);
    }

    /// Opens a file and goes to it, also if it is one of the tests that are left out.
    pub(crate) fn reveal(&mut self, path: &str, tx: &mut Tx) {
        let place = |it: &Self| it.diff.files().iter().position(|it| it.path() == path);
        if place(self).is_none() {
            self.asked = Some(path.to_owned());
            self.sort_again();
        }
        let Some(file) = place(self) else { return };
        self.diff.set_collapsed(file, false);
        self.diff.scroll_to_file(file, tx);
        self.tree.expand_to(path);
        self.tree.select(path);
        self.tree.reveal(path, tx);
    }

    fn all_open(&self) -> bool {
        folders(&self.tree).all(|it| self.tree.is_expanded(it))
    }

    fn open_folders(&mut self) {
        if self.all_open() { self.tree.collapse_all() } else { self.tree.expand_all() }
    }
}

/// How a file changed, as a letter in its colour.
fn letter(status: FileStatus, look: &Look) -> (&'static str, Color, &'static str) {
    let (theme, texts) = (&look.theme, look.texts);
    match status {
        FileStatus::Added => ("A", theme.added, texts.file_added),
        FileStatus::Deleted => ("D", theme.removed, texts.file_deleted),
        FileStatus::Renamed => ("R", theme.shades.renamed, texts.file_renamed),
        _ => ("M", theme.shades.modified, texts.file_modified),
    }
}

pub(crate) fn tree<S: 'static>(state: &S, look: &Look, access: Access<S>) -> El {
    let (theme, texts, write) = (&look.theme, look.texts, access.write);
    let review = (access.read)(state);
    let some = folders(&review.tree).next().is_some();
    let open = review.all_open();
    let (glyph, said) = if open {
        (&icons::CHEVRONS_DOWN_UP, texts.close_folders)
    } else {
        (&icons::CHEVRONS_UP_DOWN, texts.open_folders)
    };
    let folds = Button::sign(glyph, said).kind(Kind::GhostMuted).size(Size::Xs).sign_size(14.0);
    let head = row()
        .key("head")
        .w_full()
        .h(28.0)
        .mb(12.0)
        .px(8.0)
        .gap(4.0)
        .center_y()
        .child(text(texts.files_tab).key("name").font(font::SMALL_MEDIUM).color(theme.text).px(4.0))
        .child(spacer())
        .child(
            text(review.diff.files().len().to_string())
                .key("count")
                .font(font::SMALL.features("'tnum' 1"))
                .color(theme.muted),
        )
        .children(
            some.then(|| folds.build(look, move |state: &mut S| write(state).open_folders()).key("folds")),
        );
    let (own, rows) = (look.clone(), look.clone());
    let list = Tree::new(
        move |state: &S| &(access.read)(state).tree,
        move |state: &mut S| &mut write(state).tree,
        FileNode::label,
    )
    .name(texts.changed_files)
    .style(tree_style(theme))
    .row(move |node, _| {
        let item = tree_item(&own.theme, node);
        let lane = || row().w(12.0).center();
        match node.data {
            Some(status) => {
                let (letter, ink, _) = letter(status, &own);
                let letter = text(letter).font(font::SMALL_SEMIBOLD).color(ink);
                item.label_color(ink).trailing(lane().a11y_hidden().child(letter))
            }
            None => {
                let dot = el().size(6.0, 6.0).radius(3.0).fill(own.theme.shades.modified);
                item.trailing(lane().a11y_hidden().child(dot))
            }
        }
    })
    .row_el(move |_, node, _, el| match node.data {
        Some(status) => el.description(letter(status, &rows).2),
        None => el,
    })
    .open_on_click(true)
    .on_open(move |state: &mut S, path, tx| write(state).reveal(path, tx));
    let list = list.build(state, &theme.kit).grow(1.0).min_h(0.0);
    col()
        .key("aside")
        .h_full()
        .min_h(0.0)
        .child(head)
        .child(col().w_full().grow(1.0).min_h(0.0).px(16.0).child(list))
}
