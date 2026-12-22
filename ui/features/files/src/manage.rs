//! Makes, renames and removes files.

use crucible_kit::{Look, split_path};
use rune::{El, PointerPress, Tx, el};
use rune_kit::{FileNode, MenuEntry, MenuItem, context_menu};

use crate::Browser;
use crate::bar::entries;
use crate::habits::Reads;
use crate::view::{Access, Programs};

/// The name of a new file while the user is writing it.
const NEW: &str = "…";

/// What the daemon should do with a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    Create(String),
    /// Also for a folder with everything in it.
    Move {
        from: String,
        to: String,
    },
}

/// Where the menu is, and the file or folder it is about.
#[derive(Default)]
pub(crate) struct Menu {
    at: Option<(Option<String>, PointerPress)>,
    /// The programs that can open it are shown beside the menu.
    programs: bool,
}

impl Menu {
    pub fn show(&mut self, path: Option<String>, at: PointerPress) {
        *self = Self { at: Some((path, at)), programs: false };
    }
}

fn join(folder: &str, name: &str) -> String {
    if folder.is_empty() { name.to_owned() } else { format!("{folder}/{name}") }
}

/// Whether a path is this one or something in it.
fn within(path: &str, folder: &str) -> bool {
    path.strip_prefix(folder).is_some_and(|it| it.is_empty() || it.starts_with('/'))
}

impl Browser {
    /// Adds a file to the tree that the user has to name first, in this folder or beside this file.
    fn begin_new(&mut self, at: Option<&str>) {
        let folder = match at {
            Some(path) if self.tree.is_branch(path) => path,
            Some(path) => split_path(path).0,
            None => "",
        };
        let path = join(folder, NEW);
        let node = FileNode { name: String::new(), path: path.clone(), dir: false, data: Some(()) };
        self.tree.insert(Some(folder).filter(|it| !it.is_empty()), path.clone(), node);
        self.tree.expand_to(&path);
        self.tree.begin_edit(&path, "");
    }

    fn begin_rename(&mut self, path: &str) {
        self.tree.begin_edit_stem(path, split_path(path).1);
    }

    /// Takes the name the user has written, if there is anything to do with it.
    pub(crate) fn named_as(&mut self, path: &str, name: &str) -> Option<Change> {
        // The tree did not follow the files while the name was written.
        self.plant();
        let (folder, old) = split_path(path);
        let name = if cfg!(windows) { name.replace('\\', "/") } else { name.to_owned() };
        let name = name.trim().trim_matches('/');
        if name.is_empty() || name == old {
            return None;
        }
        let to = join(folder, name);
        Some(if old == NEW { Change::Create(to) } else { Change::Move { from: path.to_owned(), to } })
    }

    /// A file or folder is somewhere else now. What is not saved goes along.
    pub fn moved(&mut self, from: &str, to: &str) {
        let place =
            |path: String| if within(&path, from) { format!("{to}{}", &path[from.len()..]) } else { path };
        self.texts =
            std::mem::take(&mut self.texts).into_iter().map(|(path, it)| (place(path), it)).collect();
        self.open = self.open.take().map(place);
        if let Some(open) = &self.open {
            self.trail.clone_from(open);
        }
    }

    /// A file or folder is gone, because the user wanted that.
    pub fn removed(&mut self, gone: &str) {
        if self.open.as_deref().is_some_and(|it| within(it, gone)) {
            self.close();
        }
        self.texts.retain(|path, _| !within(path, gone));
    }

    /// As if the user had opened the menu of this file.
    pub fn open_menu(&mut self, path: &str, at: PointerPress) {
        self.managing.show(Some(path.to_owned()), at);
    }
}

pub(crate) fn menu<S: 'static>(
    state: &S,
    look: &Look,
    access: Access<S>,
    programs: Option<&Programs<'_>>,
    layer: &mut Vec<El>,
) {
    let browser = (access.read)(state);
    let Some((path, at)) = &browser.managing.at else { return };
    let (texts, write) = (look.texts, access.write);
    let close = move |state: &mut S| write(state).managing.at = None;
    let mut menu = context_menu("file-menu", el(), Some(*at)).label(texts.more).on_close(close);
    if let Some(path) = path {
        for item in about(state, path, look, access, programs) {
            menu = menu.item(item);
        }
        menu = menu.separator();
    }
    let here = path.clone();
    menu = menu.item(MenuItem::new(texts.new_file).key("new-file").on_select(move |state: &mut S| {
        close(state);
        write(state).begin_new(here.as_deref());
    }));
    if let Some(path) = path {
        let (named, gone) = (path.clone(), path.clone());
        menu = menu
            .item(MenuItem::new(texts.rename).key("rename").on_select(move |state: &mut S| {
                close(state);
                write(state).begin_rename(&named);
            }))
            .separator()
            .item(MenuItem::new(texts.to_trash).key("trash").on_select_tx(
                move |state: &mut S, tx: &mut Tx| {
                    close(state);
                    (access.trash)(state, &gone, tx);
                },
            ));
    }
    menu.build_overlay(&look.theme.kit, layer);
}

/// What can be done with a file or folder without changing it.
fn about<S: 'static>(
    state: &S,
    path: &str,
    look: &Look,
    access: Access<S>,
    programs: Option<&Programs<'_>>,
) -> Vec<MenuItem> {
    let (texts, write) = (look.texts, access.write);
    let browser = (access.read)(state);
    let item = |name: &str, key: &str, act: fn(&mut S, &str, Access<S>, &mut Tx)| {
        let path = path.to_owned();
        MenuItem::new(name).key(key).on_select_tx(move |state: &mut S, tx: &mut Tx| {
            write(state).managing.at = None;
            act(state, &path, access, tx);
        })
    };
    let mut all = Vec::new();
    if !browser.tree.is_branch(path) && Reads::of(path).is_some() {
        all.push(item(texts.open_preview, "preview", |state, path, access, tx| {
            (access.open)(state, path, None, tx);
            (access.write)(state).render(true);
        }));
    }
    if let Some(programs) = programs {
        let with = entries(path, look, access, programs);
        let with = with
            .into_iter()
            .map(|it| MenuEntry::item(it.on_select(move |state: &mut S| write(state).managing.at = None)));
        all.push(
            MenuItem::new(texts.open_file_with)
                .key("open-with")
                .submenu(with.collect(), browser.managing.programs)
                .on_submenu(move |state: &mut S, open| write(state).managing.programs = open),
        );
    }
    if !browser.tree.is_branch(path) && access.keep_copy.is_some() {
        all.push(item(texts.download_file, "download", |state, path, access, tx| {
            if let Some(keep) = access.keep_copy {
                keep(state, path, tx);
            }
        }));
    }
    all.push(item(texts.copy_path, "copy-path", |state, path, access, tx| {
        tx.copy((access.full_path)(state, path));
    }));
    all.push(item(texts.copy_mention, "copy-mention", |_, path, access, tx| {
        tx.copy((access.mention)(path));
    }));
    all.push(item(texts.add_to_chat, "add-to-chat", |state, path, access, tx| {
        (access.add_to_chat)(state, path, tx);
    }));
    all
}

#[cfg(test)]
mod tests {
    use crucible_proto::Files;

    use super::*;
    use crate::Edit;

    fn browser(paths: &[&str]) -> Browser {
        let mut browser = Browser::default();
        browser.list(Files { paths: paths.iter().map(|it| (*it).to_owned()).collect(), cut: false });
        browser
    }

    #[test]
    fn names_become_paths() {
        let mut browser = browser(&["a/b/one", "a/two", "three"]);
        let create = |path: &str| Some(Change::Create(path.to_owned()));
        for (at, path) in [
            (Some("a/b"), "a/b/new"),
            (Some("a/b/one"), "a/b/new"),
            (Some("a/two"), "a/new"),
            (Some("three"), "new"),
            (None, "new"),
        ] {
            browser.begin_new(at);
            let editing = browser.tree.editing().unwrap().to_owned();
            assert_eq!(browser.named_as(&editing, " new "), create(path), "{at:?}");
            assert!(browser.tree.editing().is_none() && !browser.tree.contains(&editing));
        }
        browser.begin_new(Some("a/two"));
        // The files are listed again in the meantime, which does not take the name away.
        browser.list(Files { paths: vec!["a/two".into(), "four".into()], cut: false });
        let editing = browser.tree.editing().unwrap().to_owned();
        assert_eq!(browser.named_as(&editing, ""), None);
        assert!(browser.tree.contains("four") && !browser.tree.contains("three"));

        let to = |to: &str| Some(Change::Move { from: "a/two".into(), to: to.into() });
        assert_eq!(browser.named_as("a/two", "2"), to("a/2"));
        assert_eq!(browser.named_as("a/two", "b/2"), to("a/b/2"));
        assert_eq!(browser.named_as("a/two", "two"), None);
    }

    #[test]
    fn what_is_not_saved_goes_along_with_its_file() {
        let mut browser = browser(&["a/one", "ab"]);
        let edit = |text: &str| Edit { text: text.into(), version: "1".into(), saving: None };
        browser.set_edits([("a/one".into(), edit("1")), ("ab".into(), edit("2"))].into());
        browser.open("a/one", None, &mut Tx::default());
        browser.moved("a", "b/c");
        assert_eq!(browser.opened(), Some("b/c/one"));
        assert_eq!(browser.edits().into_keys().collect::<Vec<_>>(), ["ab", "b/c/one"]);
        browser.removed("b");
        assert_eq!(browser.opened(), None);
        assert_eq!(browser.edits().into_keys().collect::<Vec<_>>(), ["ab"]);
    }
}
