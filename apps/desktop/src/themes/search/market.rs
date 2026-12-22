//! What Open VSX says about extensions with themes. The rules are those of DevBench, see THIRD_PARTY_NOTICES.md.

use std::thread;

use serde_json::{Map, Value};

use super::Fault;
use super::web::{Stop, Web};
use crate::themes::vscode;

const HOME: &str = "https://open-vsx.org/";
/// How many are asked about, and how many of them are shown.
const ASKED: usize = 16;
const SHOWN: usize = 8;
const SECONDS: u32 = 10;
const SEARCH: usize = 512 * 1024;
const DETAIL: usize = 256 * 1024;
const ICON: usize = 1024 * 1024;
/// The largest package.
pub const PACKAGE: usize = 20 * 1024 * 1024;
/// What may be changed and passed on.
const LICENSES: [&str; 9] =
    ["0BSD", "Apache-2.0", "BSD-2-Clause", "BSD-3-Clause", "CC0-1.0", "ISC", "MIT", "MPL-2.0", "Unlicense"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    #[default]
    Downloads,
    Rating,
    Newest,
    Fitting,
}

impl Sort {
    pub const ALL: [Self; 4] = [Self::Downloads, Self::Rating, Self::Newest, Self::Fitting];

    const fn asked(self) -> &'static str {
        match self {
            Self::Downloads => "downloadCount",
            Self::Rating => "rating",
            Self::Newest => "timestamp",
            Self::Fitting => "relevance",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Extension {
    /// `publisher.name`
    pub id: String,
    pub name: String,
    pub publisher: String,
    pub about: String,
    pub downloads: u64,
    pub version: String,
    pub license: String,
    /// Where its files are.
    pub icon: Option<String>,
    pub package: String,
    pub hash: String,
    manifest: String,
    /// The page of its source.
    pub source: Option<String>,
}

impl Extension {
    /// The collection its themes are in.
    pub fn collection(&self) -> String {
        let id = format!("open-vsx:{}", self.id.to_lowercase());
        let fits = |it: char| it.is_ascii_alphanumeric() || ".:-".contains(it);
        if id.len() <= 128 && id.chars().all(fits) {
            return id;
        }
        format!("open-vsx:{}", super::package::short_hash(&self.id))
    }

    #[cfg(debug_assertions)]
    pub fn still(publisher: &str, name: &str, about: &str, downloads: u64) -> Self {
        Self {
            id: format!("{publisher}.{}", name.to_lowercase()),
            name: name.into(),
            publisher: publisher.into(),
            about: about.into(),
            downloads,
            version: "1.0.0".into(),
            license: "MIT".into(),
            icon: None,
            package: HOME.into(),
            hash: HOME.into(),
            manifest: HOME.into(),
            source: Some(HOME.into()),
        }
    }

    /// `None` if its license does not allow it to be used here.
    fn read(detail: &Value) -> Result<Option<Self>, Fault> {
        let said =
            |name: &str| detail.get(name).and_then(Value::as_str).unwrap_or_default().trim().to_owned();
        let file = |name: &str| trusted(detail.get("files")?.get(name)?);
        let (publisher, name, version) = (said("namespace"), said("name"), said("version"));
        let (Some(manifest), Some(hash), Some(package)) =
            (file("manifest"), file("sha256"), file("download"))
        else {
            return Err(Fault::Unreadable);
        };
        if publisher.is_empty() || name.is_empty() || version.is_empty() {
            return Err(Fault::Unreadable);
        }
        let license = said("license");
        if !LICENSES.contains(&license.as_str()) {
            return Ok(None);
        }
        let source = ["repository", "homepage", "url"].iter().find_map(|it| public(detail.get(it)?));
        let shown = said("displayName");
        Ok(Some(Self {
            id: format!("{publisher}.{name}"),
            name: if shown.is_empty() { name } else { shown },
            publisher,
            about: said("description"),
            downloads: detail.get("downloadCount").and_then(Value::as_f64).unwrap_or(0.0) as u64,
            version,
            license,
            icon: file("icon"),
            package,
            hash,
            manifest,
            source,
        }))
    }
}

/// An address on Open VSX itself.
fn trusted(value: &Value) -> Option<String> {
    let url = value.as_str()?;
    (url.starts_with(HOME) && !url.contains(|it: char| it.is_control() || it == ' ')).then(|| url.to_owned())
}

/// An address anybody may open.
fn public(value: &Value) -> Option<String> {
    let url = value.as_str().or_else(|| value.get("url")?.as_str())?;
    let host = url.strip_prefix("https://")?.split(['/', '?', '#']).next()?;
    let odd = |it: char| it.is_control() || it.is_whitespace();
    (!host.is_empty() && !host.contains('@') && !url.contains(odd)).then(|| url.to_owned())
}

/// As a part of an address.
fn encoded(words: &str) -> String {
    let mut made = String::new();
    for byte in words.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            made.push(char::from(byte));
        } else {
            made.push_str(&format!("%{byte:02X}"));
        }
    }
    made
}

/// The themes a manifest names.
pub fn themes(manifest: &Map<String, Value>) -> Vec<&Map<String, Value>> {
    let themes = manifest.get("contributes").and_then(|it| it.get("themes")).and_then(Value::as_array);
    themes.into_iter().flatten().filter_map(Value::as_object).collect()
}

pub fn has_license(manifest: &Map<String, Value>, license: &str) -> bool {
    let said = manifest.get("license").and_then(Value::as_str);
    said.is_some_and(|it| it.trim().eq_ignore_ascii_case(license))
}

pub fn manifest(web: &dyn Web, extension: &Extension, stop: &Stop) -> Result<Map<String, Value>, Fault> {
    let said = web.get(&extension.manifest, DETAIL, SECONDS, stop)?;
    vscode::object(&String::from_utf8_lossy(&said)).ok_or(Fault::Unreadable)
}

/// Extensions with themes that can be used, those Open VSX puts first at the top.
pub fn search(web: &dyn Web, words: &str, sort: Sort, stop: &Stop) -> Result<Vec<Extension>, Fault> {
    let url = format!(
        "{HOME}api/-/search?query={}&category=Themes&sortBy={}&sortOrder=desc&size={ASKED}",
        encoded(words),
        sort.asked()
    );
    let said = web.get(&url, SEARCH, SECONDS, stop)?;
    let said: Value = serde_json::from_slice(&said).map_err(|_| Fault::Unreadable)?;
    let found = said.get("extensions").and_then(Value::as_array).ok_or(Fault::Unreadable)?;
    let named = found.iter().filter_map(|it| {
        let part = |name: &str| it.get(name)?.as_str().filter(|it| !it.is_empty()).map(encoded);
        Some(format!("{HOME}api/{}/{}", part("namespace")?, part("name")?))
    });
    let urls: Vec<String> = named.take(ASKED).collect();
    let asked: Vec<_> = thread::scope(|scope| {
        let asking: Vec<_> = urls.iter().map(|url| scope.spawn(|| usable(web, url, stop))).collect();
        asking.into_iter().map(|it| it.join().unwrap_or(Err(Fault::Unreadable))).collect()
    });
    if !asked.is_empty() && asked.iter().all(Result::is_err) {
        // A program that is missing is missing for all.
        return Err(match asked.into_iter().next() {
            Some(Err(fault @ (Fault::Program(_) | Fault::Slow))) => fault,
            _ => Fault::Details,
        });
    }
    Ok(asked.into_iter().filter_map(|it| it.ok().flatten()).take(SHOWN).collect())
}

/// One of them, unless it has no themes, no license that fits, or is far too large.
fn usable(web: &dyn Web, url: &str, stop: &Stop) -> Result<Option<Extension>, Fault> {
    let said = web.get(url, DETAIL, SECONDS, stop)?;
    let detail = serde_json::from_slice(&said).map_err(|_| Fault::Unreadable)?;
    let Some(extension) = Extension::read(&detail)? else { return Ok(None) };
    let manifest = manifest(web, &extension, stop)?;
    if themes(&manifest).is_empty() || !has_license(&manifest, &extension.license) {
        return Ok(None);
    }
    let large = |it: Option<u64>| it.is_some_and(|it| it > PACKAGE as u64);
    let there = web.size(&extension.package, SECONDS, stop).is_ok_and(|it| !large(it));
    Ok(there.then_some(extension))
}

pub fn icon(web: &dyn Web, url: &str, stop: &Stop) -> Option<Vec<u8>> {
    web.get(url, ICON, SECONDS, stop).ok()
}
