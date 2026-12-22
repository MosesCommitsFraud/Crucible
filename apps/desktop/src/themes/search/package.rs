//! Reads the themes out of the package of an extension, a zip archive that a stranger has made. Its list of files is
//! looked at first, and then only the files that are needed are unpacked, never to the disk. The limits and the order
//! of things are those of DevBench, see THIRD_PARTY_NOTICES.md.

use std::collections::HashMap;
use std::io::Write;
use std::path::Path;
use std::process::Command;

use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

use super::Fault;
use super::market::{self, Extension, PACKAGE};
use super::web::{Stop, Web, run};
use crate::themes::file::{self, Collection, Theme};
use crate::themes::{names, vscode};

const FILES: usize = 5_000;
const UNPACKED: u64 = 100 * 1024 * 1024;
/// How much smaller a file may be packed. Beyond this it is meant to fill the memory.
const RATIO: u64 = 200;
const THEMES: usize = 40;
/// How many files a theme may be made of, one including the next.
const DEEP: usize = 8;
const PATH: usize = 1_024;
const COLOR: usize = 128;

/// Downloads an extension, checks it, and gives its themes.
pub fn fetch(web: &dyn Web, extension: &Extension, stop: &Stop) -> Result<Vec<Theme>, Fault> {
    count(&market::manifest(web, extension, stop)?)?;
    let package = web.get(&extension.package, PACKAGE, 300, stop).map_err(|fault| match fault {
        Fault::Unavailable => Fault::Download,
        fault => fault,
    })?;
    let said = web.get(&extension.hash, 256, 10, stop).map_err(|_| Fault::Hash)?;
    let said = String::from_utf8_lossy(&said).to_lowercase();
    if said.split_whitespace().next().is_none_or(|it| it != hash(&package)) {
        return Err(Fault::Hash);
    }
    read(&package, extension, stop)
}

fn count(manifest: &Map<String, Value>) -> Result<(), Fault> {
    match market::themes(manifest).len() {
        0 => Err(Fault::NoThemes),
        1..=THEMES => Ok(()),
        _ => Err(Fault::TooMany),
    }
}

fn read(package: &[u8], extension: &Extension, stop: &Stop) -> Result<Vec<Theme>, Fault> {
    let sizes = listed(package).ok_or(Fault::Package)?;
    let mut kept = tempfile::NamedTempFile::new().map_err(|_| Fault::Package)?;
    kept.write_all(package).and_then(|()| kept.flush()).map_err(|_| Fault::Package)?;
    // Windows does not let another program read a file that is open for writing.
    let kept = kept.into_temp_path();
    let mut files = Files { archive: &kept, sizes, read: HashMap::new(), stop };

    let manifest = files.object("extension/package.json")?;
    let said = |name: &str| manifest.get(name).and_then(Value::as_str).unwrap_or_default();
    let id = format!("{}.{}", said("publisher"), said("name"));
    if !id.eq_ignore_ascii_case(&extension.id) || said("version") != extension.version {
        return Err(Fault::Other);
    }
    if !market::has_license(&manifest, &extension.license) {
        return Err(Fault::License);
    }
    count(&manifest)?;
    let mut themes = Vec::new();
    for named in market::themes(&manifest) {
        themes.push(files.theme(named, &extension.name)?);
    }
    Ok(settled(themes, extension))
}

/// Themes with the paths of their files, with names that tell them apart and keys that stay the same in the next
/// version of the extension.
fn settled(themes: Vec<(Theme, String)>, extension: &Extension) -> Vec<Theme> {
    let id = extension.id.to_lowercase();
    let key = |of: &str| format!("ovx-theme-{}", short_hash(&format!("{id}:{of}")));
    let paths: Vec<String> = themes.iter().map(|it| it.1.clone()).collect();
    let named = themes.into_iter().map(|(theme, path)| {
        let file = path.rsplit('/').next().unwrap_or_default().to_owned();
        (theme, file)
    });
    let mut themes = names::told_apart(named.collect());
    for (at, theme) in themes.iter_mut().enumerate() {
        // Several can be made of one file.
        theme.key = match paths[..at].iter().filter(|it| **it == paths[at]).count() {
            0 => key(&paths[at]),
            before => key(&format!("{}\0{before}", paths[at])),
        };
    }
    let both = |light: &Theme, dark: &Theme, _: &str| {
        let mut keys = [light.key.as_str(), dark.key.as_str()];
        keys.sort_unstable();
        key(&keys.join(":"))
    };
    let mut themes = names::paired(themes, both);
    let label = names::cut(&extension.name).trim().to_owned();
    for theme in &mut themes {
        theme.collection = Some(Collection { id: extension.collection(), label: label.clone() });
    }
    themes
}

struct Files<'a> {
    archive: &'a Path,
    sizes: HashMap<String, u32>,
    /// The colours of each theme file with those it includes.
    read: HashMap<String, Map<String, Value>>,
    stop: &'a Stop,
}

impl Files<'_> {
    fn theme(&mut self, named: &Map<String, Value>, unnamed: &str) -> Result<(Theme, String), Fault> {
        let said = |name: &str| named.get(name).and_then(Value::as_str);
        let path = said("path").and_then(|it| within(it, "extension/")).ok_or(Fault::Theme)?;
        let colors = self.colors(&path, &mut Vec::new())?;
        let mut file = Map::from_iter([("colors".to_owned(), Value::Object(colors))]);
        let label = said("label").map(str::trim).filter(|it| !it.is_empty()).unwrap_or(unnamed);
        file.insert("displayName".into(), label.into());
        let kind = match said("uiTheme") {
            Some("vs") => Some("light"),
            Some("vs-dark") => Some("dark"),
            it => it.filter(|it| ["hc-black", "hc-light"].contains(it)),
        };
        if let Some(kind) = kind {
            file.insert("type".into(), kind.into());
        }
        Ok((vscode::theme(&file, unnamed).map_err(|_| Fault::Theme)?, path))
    }

    /// `above` are the files that include this one.
    fn colors(&mut self, path: &str, above: &mut Vec<String>) -> Result<Map<String, Value>, Fault> {
        if above.len() >= DEEP || above.iter().any(|it| it == path) || self.read.len() >= THEMES * DEEP {
            return Err(Fault::Theme);
        }
        if let Some(colors) = self.read.get(path) {
            return Ok(colors.clone());
        }
        let mut file = self.object(path)?;
        let mut colors = match file.get("include").and_then(Value::as_str) {
            Some(it) => {
                let other = within(it, path).ok_or(Fault::Theme)?;
                above.push(path.to_owned());
                let colors = self.colors(&other, above)?;
                above.pop();
                colors
            }
            None => Map::new(),
        };
        if let Some(Value::Object(own)) = file.remove("colors") {
            let short = |it: &Value| it.as_str().is_some_and(|it| it.len() <= COLOR);
            colors.extend(own.into_iter().filter(|it| short(&it.1)));
        }
        self.read.insert(path.to_owned(), colors.clone());
        Ok(colors)
    }

    fn object(&self, path: &str) -> Result<Map<String, Value>, Fault> {
        let most = file::LARGEST as usize;
        // To what unpacks it these stand for any name.
        let odd = path.contains(['*', '?', '[', ']', '\\']);
        if odd || self.sizes.get(path).is_none_or(|it| *it as usize > most) {
            return Err(Fault::Theme);
        }
        let content = unpacked(self.archive, path, most, self.stop)?;
        vscode::object(&String::from_utf8_lossy(&content)).ok_or(Fault::Theme)
    }
}

/// One file of an archive.
fn unpacked(archive: &Path, path: &str, most: usize, stop: &Stop) -> Result<Vec<u8>, Fault> {
    // The `tar` of Windows and macOS reads zip archives; GNU tar does not.
    let mut command = Command::new(if cfg!(target_os = "linux") { "unzip" } else { "tar" });
    if cfg!(target_os = "linux") {
        command.arg("-p").arg(archive).arg(path);
    } else {
        command.arg("-xOf").arg(archive).arg(path);
    }
    match run(command, most, stop) {
        Err(Fault::Program(_)) if cfg!(target_os = "linux") => {
            let script = "import sys, zipfile; sys.stdout.buffer.write(zipfile.ZipFile(sys.argv[1]).read(sys.argv[2]))";
            let mut command = Command::new("python3");
            command.args(["-I", "-c", script]).arg(archive).arg(path);
            run(command, most, stop).map_err(|fault| match fault {
                Fault::Program(_) => Fault::Program("unzip".into()),
                _ => Fault::Theme,
            })
        }
        Err(fault @ Fault::Program(_)) => Err(fault),
        it => it.map_err(|_| Fault::Theme),
    }
}

/// Where a path leads that is written in the file `from`. `None` if it leads out of the extension.
fn within(path: &str, from: &str) -> Option<String> {
    let drive = path.as_bytes().get(1) == Some(&b':');
    if path.len() > PATH || path.contains('\0') || path.starts_with('/') || drive {
        return None;
    }
    let mut parts: Vec<&str> = from.split('/').collect();
    parts.pop();
    for part in path.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." if parts.len() <= 1 => return None,
            ".." => drop(parts.pop()),
            part => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

/// The files of an archive and how large they are, as the list at its end has them. `None` if that is not sound or
/// they are too many or too large.
pub fn listed(zip: &[u8]) -> Option<HashMap<String, u32>> {
    const END: usize = 22;
    const ENTRY: usize = 46;
    let two = |at: usize| Some(u16::from_le_bytes(zip.get(at..at + 2)?.try_into().ok()?) as usize);
    let four = |at: usize| Some(u32::from_le_bytes(zip.get(at..at + 4)?.try_into().ok()?));
    let last = zip.len().checked_sub(END)?;
    // A comment may follow the end.
    let is_end = |at: &usize| four(*at) == Some(0x0605_4b50) && two(at + 20) == Some(zip.len() - at - END);
    let end = (last.saturating_sub(usize::from(u16::MAX))..=last).rev().find(is_end)?;
    let (size, from) = (four(end + 12)? as usize, four(end + 16)? as usize);
    if from.checked_add(size)? != end {
        return None;
    }
    let (mut at, mut whole, mut files) = (from, 0, HashMap::new());
    while at < end {
        if four(at)? != 0x0201_4b50 || files.len() >= FILES {
            return None;
        }
        let (packed, size) = (four(at + 20)?, four(at + 24)?);
        whole += u64::from(size);
        let bomb = size > 0 && u64::from(size) > u64::from(packed) * RATIO;
        if packed == u32::MAX || size == u32::MAX || whole > UNPACKED || bomb {
            return None;
        }
        let name = zip.get(at + ENTRY..at + ENTRY + two(at + 28)?)?;
        let name = String::from_utf8_lossy(name).into_owned();
        // Two files of one name could be told apart by nobody.
        if files.insert(name, size).is_some() {
            return None;
        }
        at += ENTRY + two(at + 28)? + two(at + 30)? + two(at + 32)?;
    }
    (at == end).then_some(files)
}

fn hash(of: &[u8]) -> String {
    Sha256::digest(of).iter().map(|it| format!("{it:02x}")).collect()
}

/// Enough of it to tell a few themes apart.
pub fn short_hash(of: &str) -> String {
    hash(of.as_bytes())[..12].to_owned()
}
