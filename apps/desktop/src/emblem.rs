//! What a project is recognised by: its own icon, or a tile with its first letter.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};

use crucible_kit::Look;
use crucible_proto::Project;
use crucible_theme::{font, size};
use rune::{El, Image, ImageCache, SurfaceFit, Waker, row, text};

use crate::app::App;

/// Says which one it is, where the others would be wrong.
const OWN: [&str; 2] = [".crucible/icon.svg", ".crucible/icon.png"];
const NAMES: [&str; 11] = [
    "favicon.svg",
    "favicon.png",
    "favicon.ico",
    "icon.svg",
    "icon.png",
    "icon.ico",
    "app-icon.svg",
    "app-icon.png",
    "logo.svg",
    "logo.png",
    "apple-touch-icon.png",
];
/// Where they usually are, below the project or one of its packages.
const PLACES: [&str; 13] = [
    "",
    "public",
    "static",
    "app",
    "src/app",
    "src",
    "assets",
    "src/assets",
    "resources",
    "images",
    "src-tauri/icons",
    "docs",
    ".github",
];
/// Folders that hold several packages.
const PACKAGES: [&str; 3] = ["apps", "packages", "web"];
/// Of one folder, so that a huge one costs no time.
const ENTRIES: usize = 60;
const BYTES: u64 = 4 << 20;
/// In pixels, enough for the largest place on a dense screen.
const KEPT: f32 = 64.0;

/// The folder of a project and the icon in it.
type Found = (String, PathBuf);

/// The icons of the projects. Each is looked for once, away from the window's thread.
pub struct Emblems {
    start: Option<(ImageCache, Waker)>,
    asked: RefCell<HashSet<String>>,
    images: HashMap<String, Image>,
    found: (Sender<Found>, Receiver<Found>),
    ready: usize,
}

impl Default for Emblems {
    fn default() -> Self {
        Self { start: None, asked: RefCell::default(), images: HashMap::new(), found: channel(), ready: 0 }
    }
}

impl Emblems {
    pub fn start(&mut self, waker: Waker) {
        self.start = Some((ImageCache::new(waker.clone()), waker));
    }

    /// Nothing of a project is read before the user trusts it.
    fn get(&self, project: &Project) -> Option<&Image> {
        let (_, waker) = self.start.as_ref().filter(|_| project.trusted)?;
        if self.asked.borrow_mut().insert(project.root.clone()) {
            let (root, found, waker) = (project.root.clone(), self.found.0.clone(), waker.clone());
            std::thread::spawn(move || {
                if let Some(path) = find(Path::new(&root)) {
                    let _ = found.send((root, path));
                    waker();
                }
            });
        }
        self.images.get(&project.root).filter(|it| it.is_ready() && it.error().is_none())
    }

    /// Whether there is one more to show.
    pub fn arrived(&mut self) -> bool {
        if let Some((cache, _)) = &self.start {
            for (root, path) in self.found.1.try_iter() {
                self.images.insert(root, cache.file_scaled(&path, KEPT, 1.0));
            }
        }
        let ready = self.images.values().filter(|it| it.is_ready()).count();
        std::mem::replace(&mut self.ready, ready) != ready
    }
}

/// Never outside of the project, not even through a link.
fn find(root: &Path) -> Option<PathBuf> {
    let root = root.canonicalize().ok()?;
    let usable = |path: PathBuf| {
        let path = path.canonicalize().ok().filter(|it| it.starts_with(&root))?;
        let about = path.metadata().ok()?;
        (about.is_file() && (1..=BYTES).contains(&about.len())).then_some(path)
    };
    if let Some(own) = OWN.iter().find_map(|it| usable(root.join(it))) {
        return Some(own);
    }
    let packages = PACKAGES.iter().flat_map(|it| folders(&root.join(it)));
    let bases: Vec<PathBuf> = std::iter::once(root.clone()).chain(packages).collect();
    let web = bases.iter().flat_map(|base| PLACES.iter().map(|it| base.join(it)));
    let web = web.filter(|it| it.is_dir()).flat_map(|it| NAMES.map(|name| it.join(name)));
    web.into_iter().find_map(usable).or_else(|| {
        // An app for Apple's systems has it in several sizes.
        let sets = folders(&root).into_iter().chain([root.clone()]);
        let sets = sets.map(|it| it.join("Assets.xcassets/AppIcon.appiconset"));
        let sizes =
            sets.flat_map(|it| entries(&it)).filter(|it| it.extension().is_some_and(|it| it == "png"));
        sizes.filter_map(usable).max_by_key(|it| it.metadata().map(|it| it.len()).unwrap_or_default())
    })
}

fn entries(folder: &Path) -> Vec<PathBuf> {
    let read = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let mut entries: Vec<_> = read.take(ENTRIES).map(|it| it.path()).collect();
    entries.sort();
    entries
}

fn folders(folder: &Path) -> Vec<PathBuf> {
    entries(folder).into_iter().filter(|it| it.is_dir()).collect()
}

/// Square, `side` points wide. Its project is named next to it.
pub fn emblem(app: &App, project: &Project, look: &Look, side: f32) -> El {
    let tile = row().key("emblem").size(side, side).center().a11y_hidden();
    let radius = side * size::EMBLEM_ROUND;
    if let Some(image) = app.emblems.get(project) {
        return tile.clip_rounded(radius).pixels_fit(image.pixels(), SurfaceFit::Fit);
    }
    let letter = project.name.chars().find(|it| it.is_alphanumeric()).map(|it| it.to_uppercase().to_string());
    let (top, bottom, ink) = look.theme.tile(&project.name);
    tile.radius(radius)
        .gradient(top, bottom)
        .child(text(letter.unwrap_or_default()).font(font::tile(side)).color(ink))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn the_icon_of_a_project_is_found_where_it_usually_is() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let put = |path: &str, bytes: usize| {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, vec![0; bytes]).unwrap();
            path
        };
        assert_eq!(find(&root), None);
        put("Notes/Assets.xcassets/AppIcon.appiconset/32.png", 10);
        let large = put("Notes/Assets.xcassets/AppIcon.appiconset/256.png", 20);
        put("Notes/Assets.xcassets/AppIcon.appiconset/Contents.json", 30);
        assert_eq!(find(&root), Some(large));
        let package = put("apps/web/public/favicon.ico", 10);
        assert_eq!(find(&root), Some(package));
        put("favicon.svg", 0);
        let public = put("public/favicon.svg", 10);
        assert_eq!(find(&root), Some(public), "an empty one is none");
        let own = put(".crucible/icon.png", 10);
        assert_eq!(find(&root), Some(own));
    }

    #[cfg(unix)]
    #[test]
    fn a_link_does_not_lead_out_of_the_project() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("project");
        std::fs::create_dir(&root).unwrap();
        std::fs::write(dir.path().join("secret.png"), "secret").unwrap();
        std::os::unix::fs::symlink(dir.path().join("secret.png"), root.join("icon.png")).unwrap();
        assert_eq!(find(&root), None);
    }
}
