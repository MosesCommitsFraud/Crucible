//! The way to what is shown, and what else is in the folders on it.

use std::collections::BTreeMap;

use crucible_kit::{KeepsFocus, Look, file_sign};
use crucible_theme::{font, icons, size};
use rune::{Cursor, El, Tx, icon, row, text};
use rune_kit::{Menu, MenuItem, MenuState, Placement, natural_cmp};

use crate::Browser;
use crate::view::Access;

const WIDEST: f32 = 160.0;

/// A folder on the way or what it leads to. The folder of the project has no path.
#[derive(Debug, PartialEq)]
struct Crumb<'a> {
    name: &'a str,
    path: &'a str,
}

/// What is directly in a folder.
#[derive(Debug, PartialEq)]
struct Child {
    name: String,
    path: String,
    folder: bool,
}

/// The menus of the folders on the way.
#[derive(Default)]
pub(crate) struct Menus {
    all: Vec<MenuState>,
    /// The folder further in that the open one has gone to.
    inside: Option<String>,
}

/// Whether a path begins at a disk or in the user's folder, and so is none of the project.
pub fn is_outside(path: &str) -> bool {
    path.starts_with('/') || path.starts_with("~/") || path.as_bytes().get(1) == Some(&b':')
}

fn crumbs<'a>(project: &'a str, trail: &'a str) -> Vec<Crumb<'a>> {
    let root = (!is_outside(trail)).then_some(Crumb { name: project, path: "" });
    let ends = trail.match_indices('/').map(|it| it.0).chain([trail.len()]);
    let mut start = 0;
    let parts = ends.filter_map(|end| {
        let name = &trail[start..end];
        start = end + 1;
        (!name.is_empty()).then_some(Crumb { name, path: &trail[..end] })
    });
    root.into_iter().chain(parts).collect()
}

/// Folders first, and numbers in names as people count.
fn children(paths: &[String], folder: &str) -> Vec<Child> {
    let mut found = BTreeMap::new();
    for path in paths {
        let rest = match folder {
            "" => Some(path.as_str()),
            _ => path.strip_prefix(folder).and_then(|it| it.strip_prefix('/')),
        };
        let Some(rest) = rest else { continue };
        let (name, deeper) = rest.split_once('/').map_or((rest, false), |it| (it.0, true));
        *found.entry(name).or_default() |= deeper;
    }
    let path = |name: &str| if folder.is_empty() { name.to_owned() } else { format!("{folder}/{name}") };
    let child = |(name, folder): (&str, bool)| Child { name: name.to_owned(), path: path(name), folder };
    let mut all: Vec<_> = found.into_iter().map(child).collect();
    all.sort_by(|a, b| b.folder.cmp(&a.folder).then_with(|| natural_cmp(&a.name, &b.name)));
    all
}

fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |it| it.0)
}

impl Browser {
    /// Shows what is in a folder of the project. The way further in stays, if there was one.
    pub fn go_to_folder(&mut self, path: &str, tx: &mut Tx) {
        let on_the_way =
            path.is_empty() || self.trail.strip_prefix(path).is_some_and(|it| it.starts_with('/'));
        if !on_the_way {
            self.trail = path.to_owned();
        }
        self.close();
        self.folder = Some(path.to_owned());
        if !path.is_empty() {
            self.tree.reveal(path, tx);
            self.tree.set_expanded(path, true);
        }
        self.close_menus();
    }

    /// The folder that was gone to.
    pub fn gone_to(&self) -> Option<&str> {
        self.folder.as_deref()
    }

    pub(crate) fn close_menus(&mut self) {
        let count = crumbs("", &self.trail).len();
        self.menus = Menus { all: (0..count).map(|_| MenuState::new()).collect(), inside: None };
    }

    /// What the bar leads to, if it leads anywhere.
    pub(crate) fn place(&self) -> Option<&str> {
        self.open.as_deref().or(self.folder.as_deref())
    }
}

pub(crate) fn way<S: 'static>(
    browser: &Browser,
    project: &str,
    look: &Look,
    access: Access<S>,
    layer: &mut Vec<El>,
) -> El {
    let theme = &look.theme;
    let here = browser.place().unwrap_or_default();
    let all = crumbs(project, &browser.trail);
    let last = all.len().saturating_sub(1);
    let outside = is_outside(&browser.trail);
    let mut past = false;
    let mut line = row().key("way").h_full().center_y().role("navigation").label(look.texts.file_path);
    for (at, crumb) in all.iter().enumerate() {
        let current = crumb.path == here;
        let ink = match (current, past) {
            (true, _) => theme.t.foreground,
            (false, false) => theme.t.muted_foreground,
            (false, true) => theme.t.muted_foreground.alpha(0.7),
        };
        past |= current;
        let style = if current { font::SMALL_MEDIUM } else { font::SMALL };
        let name = text(crumb.name.to_owned()).key("name").font(style).color(ink).truncate();
        // It is hit over more than its letters, without taking more room.
        let name = row()
            .key("crumb")
            .h(size::TARGET)
            .mx(-2.0)
            .px(4.0)
            .max_w(WIDEST + 4.0)
            .radius(4.0)
            .center_y()
            .child(name);
        let name = if current || outside {
            name
        } else {
            let path = crumb.path.to_owned();
            let file = browser.files.as_ref().is_some_and(|it| it.paths.contains(&path));
            name.role("button")
                .label(crumb.name.to_owned())
                .cursor(Cursor::Pointer)
                .hover_fill(theme.t.accent)
                .keeps_focus()
                .on_press(move |state: &mut S, tx: &mut Tx| {
                    if file {
                        (access.open)(state, &path, None, tx);
                    } else {
                        (access.folder)(state, &path, tx);
                    }
                })
        };
        let name = if crumb.name == crumb.path { name } else { name.help(crumb.path.to_owned()) };
        let after = (at != last).then(|| {
            if outside {
                return row().px(4.0).child(arrow(look));
            }
            folder_menu(browser, at, crumb, look, access, layer)
        });
        line = line.child(row().key(format!("at-{at}")).center_y().child(name).children(after));
    }
    row().key("trail").w(0.0).grow(1.0).h_full().scroll_x().child(line)
}

fn arrow(look: &Look) -> El {
    icon(&icons::CHEVRON_RIGHT, 14.0).color(look.theme.t.muted_foreground.alpha(0.6)).a11y_hidden()
}

/// What is in a folder on the way. A folder in it takes its place in the same menu.
fn folder_menu<S: 'static>(
    browser: &Browser,
    at: usize,
    crumb: &Crumb<'_>,
    look: &Look,
    access: Access<S>,
    layer: &mut Vec<El>,
) -> El {
    let (texts, write) = (look.texts, access.write);
    let said = texts.browse_folder.replace("{}", crumb.name);
    let trigger = row()
        .key("more")
        .mx(-2.0)
        .size(size::TARGET, size::TARGET)
        .center()
        .radius(4.0)
        .role("button")
        .label(said.clone())
        .cursor(Cursor::Pointer)
        .hover_fill(look.theme.t.accent)
        .keeps_focus()
        .child(arrow(look));
    let closed = MenuState::new();
    let state = browser.menus.all.get(at).unwrap_or(&closed);
    let menu = Menu::new(format!("folder-{at}"))
        .label(said)
        .trigger(trigger)
        .placement(Placement::BottomStart)
        .open_state(state, move |state: &mut S| {
            let all = &mut write(state).menus.all;
            // There are as many as folders, unless the way has just become another.
            if all.len() <= at {
                all.resize_with(at + 1, MenuState::new);
            }
            &mut all[at]
        })
        .on_toggle(move |state: &mut S| write(state).menus.inside = None);
    if !state.is_open() {
        return menu.build(&look.theme.kit, layer);
    }
    let folder = browser.menus.inside.as_deref().unwrap_or(crumb.path);
    let go = move |to: String| move |state: &mut S| write(state).menus.inside = Some(to.clone());
    let menu = if folder == crumb.path {
        menu
    } else {
        let back = parent(folder);
        let name = if back.is_empty() { crumb.name } else { back.rsplit('/').next().unwrap_or(back) };
        menu.item(
            MenuItem::new(texts.back_to_folder.replace("{}", name))
                .key("back")
                .icon(&icons::ARROW_LEFT)
                .close_on_select(false)
                .on_select(go(back.to_owned())),
        )
        .separator()
    };
    let files = browser.files.as_ref();
    let found = files.map(|it| children(&it.paths, folder)).unwrap_or_default();
    let menu = if found.is_empty() {
        menu.item(MenuItem::new(texts.folder_empty).key("empty").disabled(true))
    } else {
        found.into_iter().fold(menu, |menu, child| {
            let Child { name, path, folder } = child;
            let item = MenuItem::new(name).key(format!("in-{}", path.replace('/', ":")));
            menu.item(if folder {
                item.icon(&icons::FOLDER).shortcut("›").close_on_select(false).on_select(go(path))
            } else {
                item.lead(file_sign(look, &path, 14.0))
                    .on_select_tx(move |state: &mut S, tx| (access.open)(state, &path, None, tx))
            })
        })
    };
    let menu = if files.is_some_and(|it| it.cut) {
        menu.separator().item(MenuItem::new(texts.files_partial).key("partial").disabled(true))
    } else {
        menu
    };
    menu.build(&look.theme.kit, layer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_is_a_way_from_the_project() {
        let way = |trail| crumbs("harbor", trail).iter().map(|it| (it.name, it.path)).collect::<Vec<_>>();
        assert_eq!(
            way("src/a/b.rs"),
            [("harbor", ""), ("src", "src"), ("a", "src/a"), ("b.rs", "src/a/b.rs")]
        );
        assert_eq!(way(""), [("harbor", "")]);
        assert_eq!(way("C:/x"), [("C:", "C:"), ("x", "C:/x")]);
        assert_eq!(way("/x"), [("x", "/x")]);
    }

    #[test]
    fn a_folder_has_its_folders_first() {
        let paths = ["src/a10.rs", "src/a9.rs", "src/z/deep/x", "srcs/no", "top"].map(str::to_owned);
        let names =
            |folder| children(&paths, folder).into_iter().map(|it| (it.path, it.folder)).collect::<Vec<_>>();
        let own = |all: &[(&str, bool)]| all.iter().map(|it| (it.0.to_owned(), it.1)).collect::<Vec<_>>();
        assert_eq!(names("src"), own(&[("src/z", true), ("src/a9.rs", false), ("src/a10.rs", false)]));
        assert_eq!(names(""), own(&[("src", true), ("srcs", true), ("top", false)]));
    }

    #[test]
    fn the_way_further_in_stays() {
        let (mut browser, mut tx) = (Browser::default(), Tx::default());
        browser.open("src/a/b.rs", None, &mut tx);
        browser.go_to_folder("src", &mut tx);
        assert_eq!(
            (browser.place(), browser.trail.as_str(), browser.opened()),
            (Some("src"), "src/a/b.rs", None)
        );
        browser.go_to_folder("", &mut tx);
        assert_eq!((browser.place(), browser.trail.as_str()), (Some(""), "src/a/b.rs"));
        browser.go_to_folder("docs", &mut tx);
        assert_eq!(browser.trail, "docs");
        browser.open("top", None, &mut tx);
        assert_eq!((browser.place(), browser.trail.as_str()), (Some("top"), "top"));
    }
}
