//! What a project is recognised by: its own icon, or two letters of its name in a colour of its own.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};

use crucible_kit::Look;
use crucible_proto::{Account, Project, ProjectIcon};
use crucible_theme::{icon_named, icons, size};
use rune::{Color, El, Icon, Image, ImageCache, Shadow, SurfaceFit, TextStyle, Waker, el, icon, row, text};

use crate::agents::coloring::color;
use crate::app::App;
use crate::others::Thing;

mod tile;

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
const ANTIGRAVITY: u32 = 0x3186ff;
const KIRO: u32 = 0x9046ff;
const META: u32 = 0x0081fb;

/// How much of a project's colour lies behind its letters.
pub const TINT: f32 = 0.17;

/// An icon that was found.
struct Found {
    /// The folder of its project, or the file itself.
    key: String,
    path: PathBuf,
    tile: Option<Vec<u8>>,
}

impl Found {
    fn read(key: String, path: PathBuf) -> Self {
        Self { key, tile: tile::read(&path), path }
    }
}

/// The icons of the projects. Each is looked for once, away from the window's thread.
pub struct Emblems {
    start: Option<(ImageCache, Waker)>,
    asked: RefCell<HashSet<String>>,
    images: HashMap<String, Image>,
    /// Those that have a box, as a whole tile.
    tiles: HashMap<String, Image>,
    found: (Sender<Found>, Receiver<Found>),
    ready: usize,
}

impl Default for Emblems {
    fn default() -> Self {
        Self {
            start: None,
            asked: RefCell::default(),
            images: HashMap::new(),
            tiles: HashMap::new(),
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
        let (key, chosen) = place(project);
        if self.asked.borrow_mut().insert(key.clone()) {
            let (key, root) = (key.clone(), project.root.clone());
            let (found, waker) = (self.found.0.clone(), waker.clone());
            std::thread::spawn(move || {
                let path = match chosen {
                    Some(path) => path.metadata().is_ok_and(|it| is_small(&it)).then_some(path),
                    None => find(Path::new(&root)),
                };
                if let Some(path) = path {
                    let _ = found.send(Found::read(key, path));
                    waker();
                }
            });
        }
        self.images.get(&key).filter(|it| it.is_ready() && it.error().is_none())
    }

    fn tile(&self, project: &Project) -> Option<&Image> {
        self.tiles.get(&place(project).0).filter(|it| it.is_ready())
    }

    /// Pictures of a project, wherever they are in it.
    pub fn load(&self, paths: Vec<PathBuf>) {
        let Some((_, waker)) = &self.start else { return };
        let mut asked = self.asked.borrow_mut();
        let new: Vec<_> =
            paths.into_iter().filter(|it| asked.insert(it.to_string_lossy().into_owned())).collect();
        if new.is_empty() {
            return;
        }
        let (found, waker) = (self.found.0.clone(), waker.clone());
        std::thread::spawn(move || {
            for path in new.into_iter().filter(|it| it.metadata().is_ok_and(|it| is_small(&it))) {
                let _ = found.send(Found::read(path.to_string_lossy().into_owned(), path));
            }
            waker();
        });
    }

    pub fn loaded(&self, path: &Path) -> Option<&Image> {
        self.images.get(path.to_string_lossy().as_ref()).filter(|it| it.is_ready() && it.error().is_none())
    }

    /// Whether there is one more to show.
    pub fn arrived(&mut self) -> bool {
        if let Some((cache, _)) = &self.start {
            for it in self.found.1.try_iter() {
                self.images.insert(it.key.clone(), cache.file_scaled(&it.path, KEPT, 1.0));
                if let Some(tile) = it.tile {
                    let side = tile::TILE as u32;
                    self.tiles.insert(it.key, cache.rgba(side, side, tile));
                }
            }
        }
        let ready = self.images.values().chain(self.tiles.values()).filter(|it| it.is_ready()).count();
        std::mem::replace(&mut self.ready, ready) != ready
    }

    /// For the made up projects of the demos, as if it had been found.
    #[cfg(debug_assertions)]
    pub fn show(&mut self, root: &str, path: Option<PathBuf>) {
        use std::collections::BTreeMap;
        use std::sync::{Mutex, PoisonError};
        // Many scenes show the same one, and reading it takes longer than all else in a scene.
        static READ: Mutex<BTreeMap<PathBuf, Option<Vec<u8>>>> = Mutex::new(BTreeMap::new());
        if let Some(path) = path {
            let mut read = READ.lock().unwrap_or_else(PoisonError::into_inner);
            let tile = read.entry(path.clone()).or_insert_with(|| tile::read(&path)).clone();
            let _ = self.found.0.send(Found { key: root.to_owned(), path, tile });
        }
    }
}

/// What the icon of a project is kept as, and the file if the user chose one. That is another picture than what is
/// found in the folder.
fn place(project: &Project) -> (String, Option<PathBuf>) {
    match &project.icon {
        Some(ProjectIcon::File { path }) => {
            let path = Path::new(&project.root).join(path);
            (path.to_string_lossy().into_owned(), Some(path))
        }
        _ => (project.root.clone(), None),
    }
}

/// Two signs that stand for a name: where it begins, and the number in it or where its last word begins. A name
/// of one word ends them, so that `website` and `webapp` are told apart.
pub fn letters(name: &str) -> String {
    let mut words: Vec<Vec<char>> = Vec::new();
    let mut before: Option<char> = None;
    for sign in name.chars() {
        if !sign.is_alphanumeric() {
            before = None;
            continue;
        }
        let goes_on = before.is_some_and(|it| !(it.is_lowercase() && sign.is_uppercase()));
        match words.last_mut().filter(|_| goes_on) {
            Some(word) => word.push(sign),
            None => words.push(vec![sign]),
        }
        before = Some(sign);
    }
    let Some(first) = words.first().map(|it| it[0]) else { return "?".into() };
    let digit = name.chars().skip_while(|it| *it != first).skip(1).find(|it| it.is_numeric());
    let last = words.last().filter(|_| words.len() > 1).map(|it| it[0]);
    let end = words[0].last().copied().filter(|_| words[0].len() > 1);
    let second = digit.or(last).or(end);
    [Some(first), second].into_iter().flatten().flat_map(char::to_uppercase).collect()
}

fn is_small(about: &std::fs::Metadata) -> bool {
    about.is_file() && (1..=BYTES).contains(&about.len())
}

/// Never outside of the project, not even through a link.
fn find(root: &Path) -> Option<PathBuf> {
    let root = root.canonicalize().ok()?;
    let usable = |path: PathBuf| {
        let path = path.canonicalize().ok().filter(|it| it.starts_with(&root))?;
        let about = path.metadata().ok()?;
        is_small(&about).then_some(path)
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

/// Whose picture a project has. Without one of its own it has that of another one of the same repository.
fn pictured<'a>(app: &'a App, project: &'a Project) -> &'a Project {
    let picture = |it: &Project| match it.icon {
        Some(ProjectIcon::File { .. }) | None => {
            app.others.homes.of(Thing::Project(it.id)).is_none() && app.emblems.get(it).is_some()
        }
        Some(_) => true,
    };
    Some(project)
        .filter(|it| picture(it))
        .or_else(|| app.alike(project.id).into_iter().find(|it| picture(it)))
        .unwrap_or(project)
}

/// The letters of a project that has no picture, and their colour.
pub fn letters_of(app: &App, project: &Project, look: &Look) -> Option<(String, Color)> {
    let project = pictured(app, project);
    match &project.icon {
        Some(ProjectIcon::Icon { .. } | ProjectIcon::Emoji { .. }) => None,
        Some(ProjectIcon::Letters { text, color }) => Some((text.clone(), look.theme.hue(color))),
        Some(ProjectIcon::File { .. }) | None => {
            let here = app.others.homes.of(Thing::Project(project.id)).is_none();
            let drawn = here && app.emblems.get(project).is_some();
            (!drawn).then(|| (letters(&project.name), look.theme.named(&project.name)))
        }
    }
}

/// Square, `side` points wide. Its project is named next to it.
pub fn emblem(app: &App, project: &Project, look: &Look, side: f32) -> El {
    let place = row().key("emblem").size(side, side).center().a11y_hidden();
    let project = pictured(app, project);
    match &project.icon {
        Some(ProjectIcon::Icon { name, color }) => {
            let glyph = icon_named(name).unwrap_or(&icons::FOLDER_CODE);
            return place.child(icon(glyph, side).color(look.theme.hue(color)));
        }
        Some(ProjectIcon::Emoji { emoji }) => {
            let style = TextStyle::new(side * 0.8, 400.0).lh(side);
            return place.child(text(emoji.clone()).font(style));
        }
        Some(ProjectIcon::Letters { text, color }) => {
            return lettered(text.clone(), look.theme.hue(color), side).key("emblem");
        }
        Some(ProjectIcon::File { .. }) | None => {}
    }
    // Its folder is not on this computer.
    let here = app.others.homes.of(Thing::Project(project.id)).is_none();
    if let Some(image) = app.emblems.get(project).filter(|_| here) {
        return place.clip_rounded(side * size::EMBLEM_ROUND).pixels_fit(image.pixels(), SurfaceFit::Fit);
    }
    let color = look.theme.named(&project.name);
    lettered(letters(&project.name), color, side).key("emblem")
}

/// The icon of a project as a whole tile, if it has a box that can be one.
pub fn tile(app: &App, project: &Project) -> Option<El> {
    let project = pictured(app, project);
    let own = matches!(project.icon, Some(ProjectIcon::File { .. }) | None);
    let here = own && app.others.homes.of(Thing::Project(project.id)).is_none();
    let image = app.emblems.tile(project).filter(|_| here)?;
    let tile = el().key("emblem").size(size::RAIL_TILE, size::RAIL_TILE).a11y_hidden();
    Some(tile.clip_rounded(size::RAIL_RADIUS).pixels_fit(image.pixels(), SurfaceFit::Fit))
}

/// Letters on a square of their colour, `side` points wide.
pub fn lettered(signs: String, color: Color, side: f32) -> El {
    let square = row().size(side, side).center().a11y_hidden().radius(side * size::EMBLEM_ROUND);
    square.fill(color.alpha(TINT)).child(written(signs, color, side))
}

pub fn written(signs: String, color: Color, side: f32) -> El {
    let height = side * 0.515;
    text(signs).font(TextStyle::new(height, 700.0).mono().lh(side)).color(color).a11y_hidden()
}

/// The logo of an agent, and its colour if it has one.
pub fn logo(provider: &str) -> (&'static Icon, Option<Color>) {
    match provider {
        "antigravity" => (&icons::ANTIGRAVITY, Some(Color::srgb(ANTIGRAVITY))),
        "anthropic" => (&icons::ANTHROPIC, None),
        "claude" => (&icons::CLAUDE, Some(Color::srgb(CLAUDE))),
        "codex" | "openai" => (&icons::OPENAI, None),
        "ollama" => (&icons::OLLAMA, None),
        "openrouter" => (&icons::OPENROUTER, None),
        crucible_proto::OTHER_GENERATOR => (&icons::SERVER, None),
        "fx" => (&icons::FX, None),
        "grok" => (&icons::GROK, None),
        "kiro" => (&icons::KIRO, Some(Color::srgb(KIRO))),
        "muse" => (&icons::META, Some(Color::srgb(META))),
        "pi" => (&icons::PI, None),
        "opencode" => (&icons::OPENCODE, None),
        _ => (&icons::TERMINAL_2, None),
    }
}

pub fn agent(provider: &str, look: &Look, side: f32) -> El {
    agent_in(provider, look.theme.text, side)
}

/// The same, in `ink` unless the logo has a colour of its own.
pub fn agent_in(provider: &str, ink: Color, side: f32) -> El {
    let (glyph, color) = logo(provider);
    let color = color.unwrap_or(ink);
    icon(glyph, side).key("agent").color(color).a11y_hidden()
}

/// The same without any colour, as a hint at agents that are not here.
pub fn agent_grey(provider: &str, ink: Color, side: f32) -> El {
    let (glyph, color) = logo(provider);
    let grey = |it: Color| Color { r: it.luminance(), g: it.luminance(), b: it.luminance(), a: it.a };
    let color = color.map_or(ink, grey);
    icon(glyph, side).key("agent").color(color).a11y_hidden()
}

/// The logo of an account, with two letters of its name where another one has the same logo or it has a color of
/// its own. It stands on `ground`.
pub fn account_sign(app: &App, account: &Account, ground: Color, look: &Look, side: f32) -> El {
    let logo = agent(&account.provider, look, side);
    if told_apart(app, account) { tagged(logo, account, ground, look, side) } else { logo }
}

/// Whether the logo alone does not say which account it is.
pub fn told_apart(app: &App, account: &Account) -> bool {
    let all = app.accounts_here().iter().chain(&app.generators.accounts);
    let project = app.project();
    let same = all.filter(|it| it.provider == account.provider && it.expected(project));
    color(account).is_some() || same.count() > 1
}

/// The sign of whose thread it is in the list, quieter than elsewhere.
pub fn thread_sign(app: &App, account: &Account, ink: Color, look: &Look, side: f32) -> El {
    let logo = agent_in(&account.provider, ink, side).opacity(0.6);
    if told_apart(app, account) { tagged(logo, account, look.theme.t.card, look, side) } else { logo }
}

/// The same where the name of the account is said beside it.
pub fn dotted_sign(app: &App, account: &Account, ink: Color, side: f32) -> El {
    /// The color of the account, in the corner of the logo.
    const DOT: f32 = 8.0;
    let logo = agent_in(&account.provider, ink, side).opacity(0.6);
    let Some(color) = color(account).filter(|_| told_apart(app, account)) else { return logo };
    let dot = el().size(DOT - 2.0, DOT - 2.0).radius(DOT / 2.0 - 1.0).fill(color);
    let (at, middle) = (side - DOT + 1.0, side - DOT / 2.0);
    let logo = logo.cutout_circle([middle, middle], DOT / 2.0 - 0.5, DOT / 2.0 + 0.5);
    row().key("agent").size(side, side).child(logo).child(dot.absolute(at, at).key("color").a11y_hidden())
}

/// The same, where its name stands beside it: only its color says more then.
pub fn named_sign(account: &Account, ground: Color, look: &Look, side: f32) -> El {
    let logo = agent(&account.provider, look, side);
    if color(account).is_none() { logo } else { tagged(logo, account, ground, look, side) }
}

/// With letters in the corner of the logo.
fn tagged(logo: El, account: &Account, ground: Color, look: &Look, side: f32) -> El {
    /// How far it goes beyond the logo.
    const BEYOND: f32 = 2.0;
    let t = &look.theme.t;
    let (fill, ink) = match color(account) {
        Some(it) => (it, if it.luminance() > 0.179 { Color::BLACK } else { Color::WHITE }),
        None => (t.card, t.muted_foreground),
    };
    // Over a picture an edge in the colour of the window would be a dark line around it.
    let edge = if look.theme.scene.is_some() { Color::TRANSPARENT } else { ground };
    let shade = Shadow { y: 1.0, blur: 3.0, color: Color::BLACK.alpha(0.1), ..Shadow::default() };
    let tag = row()
        .key("letters")
        .h(12.0)
        .min_w(12.0)
        .px(3.0)
        .center()
        .radius(6.0)
        .fill(fill)
        .border(1.0, edge)
        .box_shadow(shade)
        .child(text(initials(&account.name)).font(TextStyle::new(7.0, 600.0).lh(7.0)).color(ink));
    let room = side + BEYOND;
    let corner = row().key("corner").absolute(0.0, 0.0).size(room, room).justify_end().items_end().child(tag);
    row().key("agent").size(side, side).child(logo).child(corner.a11y_hidden())
}

/// Where the first two words of a name begin, or its first two letters if it is only one.
fn initials(name: &str) -> String {
    let apart = |it: char| it.is_whitespace() || it.is_ascii_punctuation() && it != '\'';
    let split = |it: &str| -> Vec<String> {
        let words = it.split(apart).map(|it| it.trim_matches('\'').to_owned());
        words.filter(|it| !it.is_empty()).collect()
    };
    let mut words = split(name);
    if let [only] = &words[..] {
        let mut humps = String::new();
        for it in only.chars() {
            if it.is_uppercase() && humps.ends_with(char::is_lowercase) {
                humps.push(' ');
            }
            humps.push(it);
        }
        words = split(&humps);
    }
    let letters: String = match &words[..] {
        [only] => only.chars().take(2).collect(),
        words => words.iter().take(2).filter_map(|it| it.chars().next()).collect(),
    };
    letters.to_uppercase()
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
    fn a_project_without_an_icon_gets_two_letters() {
        let cases = [
            ("crucible", "CE"),
            ("website", "WE"),
            ("webapp", "WP"),
            ("t3code", "T3"),
            ("my-app", "MA"),
            ("rune_kit", "RK"),
            ("openCode", "OC"),
            ("Mein Projekt 2", "M2"),
            ("x", "X"),
            ("über uns", "ÜU"),
            ("--", "?"),
        ];
        for (name, letters) in cases {
            assert_eq!(super::letters(name), letters, "{name}");
        }
    }

    #[test]
    fn an_account_is_told_apart_by_its_words() {
        let cases = [
            ("Codex (hub)", "CH"),
            ("Theo's Codex", "TC"),
            ("ClaudeProx", "CP"),
            ("ClaudeProx Work", "CW"),
            ("work", "WO"),
            ("Büro", "BÜ"),
            ("...", ""),
        ];
        for (name, letters) in cases {
            assert_eq!(initials(name), letters, "{name}");
        }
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
