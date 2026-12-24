//! Whose work is in Crucible, and under which licenses. What `tools/licenses.toml` names comes together with the
//! libraries from `Cargo.lock` and the texts that lie beside their code, as T3 Code does it with its
//! `third-party-licenses.config.json`. The build of the window calls this, and the page about it shows what came out.

mod libraries;
mod plain;

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

pub use plain::plain;

/// Where it is written down what no library says itself.
pub const CONFIG: &str = "tools/licenses.toml";

/// What the window reads.
#[derive(Debug, Default, Serialize)]
pub struct Notices {
    /// Each text once, since many works share theirs.
    pub texts: Vec<String>,
    pub works: Vec<Work>,
}

#[derive(Debug, Serialize)]
pub struct Work {
    pub name: String,
    pub version: Option<String>,
    pub license: String,
    pub source: Option<String>,
    /// Paragraphs about what was taken over, without signs of Markdown.
    pub about: Vec<String>,
    /// Which of the texts belong to it.
    pub texts: Vec<usize>,
    /// Whether it stands on the page About itself.
    pub credit: bool,
}

/// What was gathered for one system, and what that came from.
pub struct Gathered {
    pub notices: Notices,
    /// The files that change it.
    pub read: Vec<PathBuf>,
    /// The repositories of libraries without a text that `tools/licenses.toml` was asked for.
    pub helped: BTreeSet<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    work: Vec<Named>,
    #[serde(default)]
    library: Vec<Library>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Named {
    name: String,
    version: Option<String>,
    license: String,
    source: Option<String>,
    #[serde(default)]
    credit: bool,
    #[serde(default)]
    texts: Vec<Text>,
    about: String,
}

/// What stands in for the texts that the libraries of one repository do not bring.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Library {
    repository: String,
    texts: Vec<Text>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Text {
    file: String,
    #[serde(default)]
    copyright: Vec<String>,
}

impl Config {
    pub fn read(root: &Path) -> Result<Self> {
        let said =
            fs::read_to_string(root.join(CONFIG)).with_context(|| format!("could not read {CONFIG}"))?;
        toml::from_str(&said).with_context(|| format!("{CONFIG} is not as it should be"))
    }

    /// The repositories it has texts for.
    pub fn repositories(&self) -> impl Iterator<Item = &str> {
        self.library.iter().map(|it| it.repository.as_str())
    }

    fn texts_for(&self, repository: &str) -> Option<&Library> {
        self.library.iter().find(|it| {
            repository
                .strip_prefix(&it.repository)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with(['/', '.']))
        })
    }
}

/// Puts texts where each stands once.
#[derive(Default)]
struct Shelf {
    texts: Vec<String>,
    places: HashMap<String, usize>,
}

impl Shelf {
    fn put(&mut self, said: &str) -> usize {
        let said = said.trim_start_matches('\u{feff}').replace("\r\n", "\n");
        let said = said.trim_matches('\n').trim_end();
        // The same words with other breaks are the same text.
        let words = said.split_whitespace().collect::<Vec<_>>().join(" ");
        *self.places.entry(words).or_insert_with(|| {
            self.texts.push(said.to_owned());
            self.texts.len() - 1
        })
    }
}

impl Text {
    fn written(&self, root: &Path, read: &mut Vec<PathBuf>) -> Result<String> {
        /// What the lines of the copyright take the place of.
        const HERE: &str = "{copyright}";
        let path = root.join(&self.file);
        let said =
            fs::read_to_string(&path).with_context(|| format!("{CONFIG}: could not read {}", self.file))?;
        read.push(path);
        let copyright = self.copyright.join("\n");
        match (said.contains(HERE), copyright.is_empty()) {
            (true, true) => bail!("{CONFIG}: {} needs a `copyright`", self.file),
            (true, false) => Ok(said.replace(HERE, &copyright)),
            (false, true) => Ok(said),
            (false, false) => Ok(format!("{copyright}\n\n{said}")),
        }
    }
}

/// Everything that is in the programs for `target`. It fails where a library has no text.
pub fn gather(root: &Path, cargo: &Path, target: &str) -> Result<Gathered> {
    let config = Config::read(root)?;
    let mut read = vec![root.join(CONFIG), root.join("Cargo.lock")];
    let (mut shelf, mut works, mut helped) = (Shelf::default(), Vec::new(), BTreeSet::new());
    for it in &config.work {
        let texts = it.texts.iter().map(|it| Ok(shelf.put(&it.written(root, &mut read)?)));
        works.push(Work {
            name: it.name.clone(),
            version: it.version.clone(),
            license: it.license.clone(),
            source: it.source.clone(),
            about: it.about.split("\n\n").map(str::trim).filter(|it| !it.is_empty()).map(plain).collect(),
            texts: texts.collect::<Result<_>>()?,
            credit: it.credit,
        });
    }
    let (libraries, manifests) = libraries::linked(root, cargo, target)?;
    read.extend(manifests);
    let mut without = Vec::new();
    for it in libraries {
        let mut texts = Vec::new();
        for path in &it.files {
            // Some are older than UTF-8.
            let said = fs::read(path).with_context(|| format!("could not read {}", path.display()))?;
            texts.push(shelf.put(&String::from_utf8_lossy(&said)));
        }
        if texts.is_empty() {
            let Some(found) = it.source.as_deref().and_then(|it| config.texts_for(it)) else {
                without.push(format!("{} {}", it.name, it.version));
                continue;
            };
            helped.insert(found.repository.clone());
            for text in &found.texts {
                texts.push(shelf.put(&text.written(root, &mut read)?));
            }
        }
        let mut seen = BTreeSet::new();
        texts.retain(|it| seen.insert(*it));
        let version = Some(it.version);
        let (name, license, source) = (it.name, it.license, it.source);
        works.push(Work { name, version, license, source, about: Vec::new(), texts, credit: false });
    }
    if !without.is_empty() {
        bail!(
            "no license text comes with {}. Add a `[[library]]` with the one of its repository to {CONFIG}",
            without.join(", ")
        );
    }
    Ok(Gathered { notices: Notices { texts: shelf.texts, works }, read, helped })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_stands_once_however_its_lines_break() {
        let mut shelf = Shelf::default();
        assert_eq!(shelf.put("One\ntwo  three\n"), 0);
        assert_eq!(shelf.put("Four"), 1);
        assert_eq!(shelf.put("\u{feff}One two\r\nthree"), 0);
        assert_eq!(shelf.texts, ["One\ntwo  three", "Four"]);
    }

    #[test]
    fn the_lines_of_the_copyright_find_their_place() {
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join("a.txt"), "MIT\n\n{copyright}\n\nFree.").unwrap();
        fs::write(root.path().join("b.txt"), "Apache").unwrap();
        let said = |file: &str, copyright: &[&str]| {
            let copyright = copyright.iter().map(|it| (*it).to_owned()).collect();
            Text { file: file.into(), copyright }.written(root.path(), &mut Vec::new())
        };
        assert_eq!(said("a.txt", &["(c) A", "(c) B"]).unwrap(), "MIT\n\n(c) A\n(c) B\n\nFree.");
        assert_eq!(said("b.txt", &["(c) A"]).unwrap(), "(c) A\n\nApache");
        assert_eq!(said("b.txt", &[]).unwrap(), "Apache");
        assert!(said("a.txt", &[]).is_err(), "nobody is named");
        assert!(said("c.txt", &[]).is_err(), "there is no such file");
    }

    #[test]
    fn a_repository_is_known_by_its_whole_name() {
        let config: Config = toml::from_str(
            "work = []\n[[library]]\nrepository = 'https://x.org/a/wasm'\ntexts = [{ file = 'a' }]",
        )
        .unwrap();
        for it in ["", ".git", "/tree/main/crates/b"] {
            assert!(config.texts_for(&format!("https://x.org/a/wasm{it}")).is_some(), "{it}");
        }
        assert!(config.texts_for("https://x.org/a/wasm-tools").is_none());
    }
}
