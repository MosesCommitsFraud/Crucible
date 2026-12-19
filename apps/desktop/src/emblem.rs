//! What a project is recognised by: its own icon, or a picture of what kind of project it is.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};

use crucible_kit::Look;
use crucible_proto::Project;
use crucible_theme::{icons, size};
use rune::{Color, El, Icon, Image, ImageCache, SurfaceFit, Waker, icon, row};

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

/// Readable on dark and on light.
const CLAUDE: u32 = 0xd97757;

/// The folder of a project, the icon in it, and what stands for it without one.
type Found = (String, Option<PathBuf>, &'static Icon);

/// The icons of the projects. Each is looked for once, away from the window's thread.
pub struct Emblems {
    start: Option<(ImageCache, Waker)>,
    asked: RefCell<HashSet<String>>,
    images: HashMap<String, Image>,
    kinds: HashMap<String, &'static Icon>,
    found: (Sender<Found>, Receiver<Found>),
    ready: usize,
}

impl Default for Emblems {
    fn default() -> Self {
        Self {
            start: None,
            asked: RefCell::default(),
            images: HashMap::new(),
            kinds: HashMap::new(),
            found: channel(),
            ready: 0,
        }
    }
}

impl Emblems {
    pub fn start(&mut self, waker: Waker) {
        self.start = Some((ImageCache::new(waker.clone()), waker));
    }

    /// A picture runs nothing, so that this does not wait until the user trusts the project.
    fn get(&self, project: &Project) -> Option<&Image> {
        let (_, waker) = self.start.as_ref()?;
        if self.asked.borrow_mut().insert(project.root.clone()) {
            let (root, found, waker) = (project.root.clone(), self.found.0.clone(), waker.clone());
            std::thread::spawn(move || {
                let folder = Path::new(&root);
                if folder.is_dir() {
                    let (path, kind) = (find(folder), kind(folder));
                    let _ = found.send((root, path, kind));
                    waker();
                }
            });
        }
        self.images.get(&project.root).filter(|it| it.is_ready() && it.error().is_none())
    }

    /// Whether there is one more to show.
    pub fn arrived(&mut self) -> bool {
        let before = self.kinds.len();
        if let Some((cache, _)) = &self.start {
            for (root, path, kind) in self.found.1.try_iter() {
                if let Some(path) = path {
                    self.images.insert(root.clone(), cache.file_scaled(&path, KEPT, 1.0));
                }
                self.kinds.insert(root, kind);
            }
        }
        let ready = self.images.values().filter(|it| it.is_ready()).count();
        std::mem::replace(&mut self.ready, ready) != ready || self.kinds.len() != before
    }

    /// For the made up projects of the demos, as if it had been found.
    #[cfg(debug_assertions)]
    pub fn show(&mut self, root: &str, path: Option<PathBuf>, kind: &'static Icon) {
        let _ = self.found.0.send((root.to_owned(), path, kind));
        self.kinds.insert(root.to_owned(), kind);
    }
}

/// What a folder holds, going by the files with which such projects begin.
fn kind(root: &Path) -> &'static Icon {
    let has = |names: &[&str]| names.iter().any(|it| root.join(it).is_file());
    let app = |it: PathBuf| it.extension().is_some_and(|it| it == "xcodeproj" || it == "xcworkspace");
    if has(&["settings.gradle", "settings.gradle.kts"]) || entries(root).into_iter().any(app) {
        &icons::DEVICE_MOBILE
    } else if has(&["Cargo.toml", "go.mod", "CMakeLists.txt", "pyproject.toml", "Package.swift"]) {
        &icons::PACKAGE
    } else if has(&["package.json", "index.html", "composer.json"]) {
        &icons::WORLD
    } else {
        &icons::FOLDER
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
    let others = bases.iter().flat_map(|base| PLACES.iter().map(|it| base.join(it)));
    let others = others.flat_map(|it| entries(&it)).filter(|it| is_mark(it));
    web.into_iter().chain(others).find_map(usable).or_else(|| {
        // An app for Apple's systems has it in several sizes.
        let sets = folders(&root).into_iter().chain([root.clone()]);
        let sets = sets.map(|it| it.join("Assets.xcassets/AppIcon.appiconset"));
        let sizes =
            sets.flat_map(|it| entries(&it)).filter(|it| it.extension().is_some_and(|it| it == "png"));
        sizes.filter_map(usable).max_by_key(|it| it.metadata().map(|it| it.len()).unwrap_or_default())
    })
}

/// Whether this is a variant of an icon, such as `logo-white.svg`. One with words in it is of no use this small.
fn is_mark(path: &Path) -> bool {
    let name = path.file_name().map(|it| it.to_string_lossy().to_lowercase()).unwrap_or_default();
    let Some((stem, kind)) = name.rsplit_once('.') else { return false };
    let starts =
        ["favicon", "icon-", "icon_", "app-icon", "appicon", "logo"].iter().any(|it| stem.starts_with(it));
    let words = ["text", "word", "full", "banner", "horizontal"].iter().any(|it| stem.contains(it));
    starts && !words && ["svg", "png", "ico"].contains(&kind)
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
    let place = row().key("emblem").size(side, side).center().a11y_hidden();
    if let Some(image) = app.emblems.get(project) {
        return place.clip_rounded(side * size::EMBLEM_ROUND).pixels_fit(image.pixels(), SurfaceFit::Fit);
    }
    let kind = app.emblems.kinds.get(&project.root).copied().unwrap_or(&icons::FOLDER);
    place.child(icon(kind, side).color(look.theme.named(&project.name)))
}

/// The logo of an agent.
pub fn agent(provider: &str, look: &Look, side: f32) -> El {
    let (glyph, color) = match provider {
        "claude" => (&icons::CLAUDE, Color::srgb(CLAUDE)),
        "codex" => (&icons::OPENAI, look.theme.text),
        "opencode" => (&icons::OPENCODE, look.theme.text),
        _ => (&icons::TERMINAL_2, look.theme.text),
    };
    icon(glyph, side).key("agent").color(color).a11y_hidden()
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

    #[test]
    fn a_project_without_an_icon_shows_what_it_is() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(kind(dir.path()).name, "tabler-folder");
        std::fs::write(dir.path().join("package.json"), "{}").unwrap();
        assert_eq!(kind(dir.path()).name, "tabler-world");
        std::fs::write(dir.path().join("Cargo.toml"), "").unwrap();
        assert_eq!(kind(dir.path()).name, "tabler-package");
        std::fs::create_dir(dir.path().join("Notes.xcodeproj")).unwrap();
        assert_eq!(kind(dir.path()).name, "tabler-device-mobile");
    }

    #[test]
    fn variants_count_unless_they_hold_words() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::create_dir(root.join("public")).unwrap();
        for name in ["logo-text-white.svg", "logo.ts", "icons.png"] {
            std::fs::write(root.join("public").join(name), "x").unwrap();
        }
        assert_eq!(find(&root), None);
        std::fs::write(root.join("public/logo-white.svg"), "x").unwrap();
        assert_eq!(find(&root), Some(root.join("public/logo-white.svg")));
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
