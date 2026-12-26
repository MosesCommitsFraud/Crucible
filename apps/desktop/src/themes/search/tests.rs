//! An Open VSX of our own, whose answers and packages are made here.

use std::collections::HashMap;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::Fault;
use super::market::{self, Sort};
use super::package::fetch;
use super::web::{Stop, Web};
use crate::themes::file::Theme;

/// What is at each address.
#[derive(Default)]
pub struct Pages(HashMap<String, Vec<u8>>);

impl Web for Pages {
    fn get(&self, url: &str, most: usize, _: u32, _: &Stop) -> Result<Vec<u8>, Fault> {
        let page = self.0.get(url).ok_or(Fault::Unavailable)?;
        if page.len() > most { Err(Fault::TooLarge) } else { Ok(page.clone()) }
    }

    fn size(&self, url: &str, _: u32, _: &Stop) -> Result<Option<u64>, Fault> {
        self.0.get(url).map(|it| Some(it.len() as u64)).ok_or(Fault::Unavailable)
    }
}

/// An archive whose files are not packed any smaller.
pub fn zip(files: &[(&str, &str)]) -> Vec<u8> {
    let sum = |content: &[u8]| {
        !content.iter().fold(u32::MAX, |sum, byte| {
            (0..8).fold(sum ^ u32::from(*byte), |sum, _| (sum >> 1) ^ (0xedb8_8320 * (sum & 1)))
        })
    };
    let (mut made, mut list) = (Vec::new(), Vec::new());
    for (name, content) in files {
        let (at, size) = (made.len() as u32, content.len() as u32);
        let mut about = vec![20, 0, 0, 0, 0, 0, 0, 0, 0x21, 0];
        about.extend(sum(content.as_bytes()).to_le_bytes());
        about.extend(size.to_le_bytes());
        about.extend(size.to_le_bytes());
        about.extend((name.len() as u16).to_le_bytes());
        about.extend([0; 2]);
        made.extend(b"PK\x03\x04");
        made.extend(&about);
        made.extend(name.as_bytes());
        made.extend(content.as_bytes());
        list.extend(b"PK\x01\x02\x14\x00");
        list.extend(&about);
        list.extend([0; 10]);
        list.extend(at.to_le_bytes());
        list.extend(name.as_bytes());
    }
    let (from, count) = (made.len() as u32, files.len() as u16);
    made.extend(&list);
    made.extend(b"PK\x05\x06\0\0\0\0");
    made.extend(count.to_le_bytes());
    made.extend(count.to_le_bytes());
    made.extend((list.len() as u32).to_le_bytes());
    made.extend(from.to_le_bytes());
    made.extend([0; 2]);
    made
}

pub fn manifest(name: &str, themes: Value) -> Value {
    json!({
        "publisher": "demo", "name": name, "version": "1.2.0", "license": "MIT",
        "contributes": {"themes": themes},
    })
}

fn at(name: &str, file: &str) -> String {
    format!("https://open-vsx.org/api/demo/{name}/1.2.0/file/{file}")
}

impl Pages {
    /// Offers an extension with this manifest and package.
    pub fn offer(&mut self, name: &str, about: Value, manifest: &Value, package: Vec<u8>) {
        let mut detail = json!({
            "namespace": "demo", "name": name, "displayName": format!("{name} themes"), "version": "1.2.0",
            "license": "MIT", "downloadCount": 1_250_000, "description": "Calm colors",
            "repository": "https://example.org/demo",
            "files": {
                "manifest": at(name, "package.json"), "sha256": at(name, "a.sha256"),
                "download": at(name, "a.vsix"), "icon": "https://example.org/icon.png",
            },
        });
        for (name, value) in about.as_object().into_iter().flatten() {
            detail[name] = value.clone();
        }
        let hash: String = Sha256::digest(&package).iter().map(|it| format!("{it:02x}")).collect();
        let api = format!("https://open-vsx.org/api/demo/{name}");
        self.0.insert(api, detail.to_string().into());
        self.0.insert(at(name, "package.json"), manifest.to_string().into());
        self.0.insert(at(name, "a.sha256"), format!("{hash}  a.vsix\n").into());
        self.0.insert(at(name, "a.vsix"), package);
    }

    /// Finds these for `words`.
    pub fn find(&mut self, words: &str, sort: &str, names: &[&str]) {
        let found: Vec<_> = names.iter().map(|it| json!({"namespace": "demo", "name": it})).collect();
        let url = format!(
            "https://open-vsx.org/api/-/search?query={words}&category=Themes&sortBy={sort}&sortOrder=desc&size=16"
        );
        self.0.insert(url, json!({"extensions": found}).to_string().into());
    }

    /// One extension with two themes that belong together, and one more that builds on another file.
    pub fn quiet() -> Self {
        let themes = json!([
            {"label": "Quiet Light", "uiTheme": "vs", "path": "./themes/light.json"},
            {"label": "Quiet Dark", "uiTheme": "vs-dark", "path": "./themes/dark.json"},
            {"label": "Quiet Storm", "uiTheme": "vs-dark", "path": "themes/deep/storm.json"},
        ]);
        let manifest = manifest("quiet", themes);
        let package = zip(&[
            ("extension.vsixmanifest", "<x/>"),
            ("extension/package.json", &manifest.to_string()),
            ("extension/themes/light.json", r##"{"colors": {"editor.background": "#fafafa"}}"##),
            (
                "extension/themes/dark.json",
                "{ // the ground\n\"colors\": {\"editor.background\": \"#101418\", \"focusBorder\": \"#8fb4ff\",}}",
            ),
            (
                "extension/themes/deep/storm.json",
                r##"{"include": "../dark.json", "colors": {"editor.background": "#201418"}}"##,
            ),
        ]);
        let mut pages = Self::default();
        pages.offer("quiet", json!({}), &manifest, package);
        pages.find("quiet", "downloadCount", &["quiet"]);
        pages
    }
}

fn look_for(pages: &Pages, words: &str) -> Result<Vec<market::Extension>, Fault> {
    market::search(pages, words, Sort::Downloads, &Stop::default())
}

fn fetched(pages: &Pages) -> Result<Vec<Theme>, Fault> {
    let found = look_for(pages, "quiet").expect("found");
    fetch(pages, &found[0], &Stop::default())
}

#[test]
fn only_extensions_that_can_be_used_are_found() {
    let mut pages = Pages::quiet();
    let themes = json!([{"label": "A", "path": "a.json"}]);
    let good = manifest("a", themes.clone());
    pages.offer("a", json!({"displayName": "", "repository": "git@example.org:a"}), &good, zip(&[]));
    pages.offer("closed", json!({"license": "Proprietary"}), &manifest("closed", themes.clone()), zip(&[]));
    pages.offer("empty", json!({}), &manifest("empty", json!([])), zip(&[]));
    pages.offer("large", json!({}), &manifest("large", themes), vec![0; market::PACKAGE + 1]);
    pages.find("so%20quiet%26", "downloadCount", &["closed", "a", "empty", "gone", "quiet", "large"]);
    let found = look_for(&pages, "so quiet&").expect("found");
    let said: Vec<_> = found.iter().map(|it| (it.id.as_str(), it.name.as_str())).collect();
    assert_eq!(said, [("demo.a", "a"), ("demo.quiet", "quiet themes")]);
    assert_eq!(found[0].source, None, "a page that nobody can open");
    assert_eq!(found[1].source.as_deref(), Some("https://example.org/demo"));
    assert_eq!((found[1].downloads, &found[1].icon), (1_250_000, &None), "nothing is loaded from elsewhere");

    pages.find("gone", "downloadCount", &["gone"]);
    assert_eq!(look_for(&pages, "gone"), Err(Fault::Details));
    assert_eq!(look_for(&pages, "never"), Err(Fault::Unavailable));
}

#[test]
fn the_themes_of_an_extension_come_out_of_its_package() {
    let themes = fetched(&Pages::quiet()).expect("themes");
    let names: Vec<_> = themes.iter().map(|it| it.name.as_str()).collect();
    assert_eq!(names, ["Quiet", "Quiet Storm"], "light and dark are one");
    let ground = |at: usize, dark: bool| {
        themes[at].half(dark).map(|it| it.get(crucible_theme::Role::Canvas).to_string()).unwrap_or_default()
    };
    assert_eq!((ground(0, false).as_str(), ground(0, true).as_str()), ("#fafafa", "#101418"));
    assert_eq!((ground(1, false).as_str(), ground(1, true).as_str()), ("", "#201418"));
    let accent = |at: usize| themes[at].half(true).map(|it| it.get(crucible_theme::Role::Accent));
    assert_eq!(accent(0), accent(1), "what it includes counts too");
    for theme in &themes {
        assert!(theme.key.starts_with("ovx-theme-") && theme.key.len() == 22, "{}", theme.key);
        let collection = theme.collection.as_ref().expect("a collection");
        assert_eq!(
            (collection.id.as_str(), collection.label.as_str()),
            ("open-vsx:demo.quiet", "quiet themes")
        );
        // It is kept as any other theme.
        assert_eq!(Theme::read(&theme.file().expect("a file")).as_ref(), Ok(theme));
    }
}

#[test]
fn a_package_that_is_not_as_promised_is_refused() {
    let vsix = at("quiet", "a.vsix");
    let with = |change: &dyn Fn(&mut Pages)| {
        let mut pages = Pages::quiet();
        change(&mut pages);
        fetched(&pages)
    };
    assert_eq!(with(&|it| it.0.get_mut(&vsix).expect("it")[40] ^= 1), Err(Fault::Hash));
    assert_eq!(with(&|it| drop(it.0.remove(&at("quiet", "a.sha256")))), Err(Fault::Hash));

    let theme = json!([{"label": "A", "path": "a.json"}]);
    let good = manifest("quiet", theme.clone());
    let packed = |files: &[(&str, &str)]| {
        with(&|it| {
            it.offer("quiet", json!({}), &good, zip(files));
        })
    };
    let ground = r##"{"colors": {"editor.background": "#101418"}}"##;
    let inside = good.to_string();
    let manifest_file = ("extension/package.json", inside.as_str());
    assert!(packed(&[manifest_file, ("extension/a.json", ground)]).is_ok());
    assert_eq!(packed(&[manifest_file]), Err(Fault::Theme), "its theme is missing");
    assert_eq!(packed(&[manifest_file, ("extension/a.json", "{}")]), Err(Fault::Theme));
    let circle = r#"{"include": "./a.json"}"#;
    assert_eq!(packed(&[manifest_file, ("extension/a.json", circle)]), Err(Fault::Theme));
    let out = r#"{"include": "../../a.json"}"#;
    assert_eq!(packed(&[manifest_file, ("extension/a.json", out), ("a.json", ground)]), Err(Fault::Theme));
    let large = format!("{ground}{}", " ".repeat(300 * 1024));
    assert_eq!(packed(&[manifest_file, ("extension/a.json", &large)]), Err(Fault::Theme));
    let other = manifest("loud", theme.clone()).to_string();
    assert_eq!(packed(&[("extension/package.json", &other)]), Err(Fault::Other));
    let mut closed = manifest("quiet", theme);
    closed["license"] = "GPL-3.0".into();
    assert_eq!(packed(&[("extension/package.json", &closed.to_string())]), Err(Fault::License));
    assert_eq!(with(&|it| it.offer("quiet", json!({}), &good, b"no archive".to_vec())), Err(Fault::Package));
}

#[test]
fn an_archive_that_would_fill_the_memory_is_not_opened() {
    let sound = zip(&[("a", "abc"), ("b", "")]);
    let listed = super::package::listed(&sound).expect("sound");
    assert_eq!((listed["a"], listed["b"], listed.len()), (3, 0, 2));
    let list = sound.len() - 22 - 2 * 47;
    let change = |at: usize, bytes: &[u8]| {
        let mut other = sound.clone();
        other[at..at + bytes.len()].copy_from_slice(bytes);
        super::package::listed(&other).is_some()
    };
    assert!(change(list + 24, &600_u32.to_le_bytes()));
    assert!(!change(list + 24, &601_u32.to_le_bytes()), "packed far too well");
    assert!(!change(list + 24, &u32::MAX.to_le_bytes()));
    assert!(!change(list, b"XK"));
    assert!(!change(list + 46, b"b"), "two of one name");
    assert!(super::package::listed(&zip(&vec![("a", ""); 5_001])).is_none());
    let mut comment = sound.clone();
    let end = comment.len();
    comment[end - 2] = 4;
    comment.extend(b"PK\x05\x06");
    assert!(super::package::listed(&comment).is_some());
}

/// Loads no package.
#[test]
#[ignore = "asks open-vsx.org, start it by hand"]
fn the_real_open_vsx_answers() {
    for sort in Sort::ALL {
        let found = market::search(&super::Curl, "tokyo night", sort, &Stop::default()).expect("an answer");
        assert!(!found.is_empty());
        for it in found {
            println!("{sort:?} {} {} {} {:?} {:?}", it.id, it.downloads, it.license, it.source, it.icon);
        }
    }
}

#[test]
fn an_installation_that_failed_is_said_also_without_words() {
    let mut app = crate::app::App::new();
    app.themes.adding = Some(Default::default());
    let of = look_for(&Pages::quiet(), "quiet").expect("found").remove(0);
    let (search, port) = app.searching().unwrap();
    search.installing = Some(super::Installing { of, before: Vec::new(), work: port.work(|_, _, _| {}) });
    app.installed_themes(Err(Fault::Download));
    assert!(app.searching().unwrap().0.fault.is_some());
}
