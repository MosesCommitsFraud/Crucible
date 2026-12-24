//! The libraries that are linked into the programs, as Cargo tells of them, and the licenses beside their code.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use serde::Deserialize;

/// What the packages of Crucible hold.
const PROGRAMS: [&str; 4] = ["crucible-desktop", "crucibled", "crucible-cli", "crucible-setup"];

#[derive(Debug)]
pub struct Library {
    pub name: String,
    pub version: String,
    pub license: String,
    pub source: Option<String>,
    pub files: Vec<PathBuf>,
}

#[derive(Deserialize)]
struct Metadata {
    packages: Vec<Package>,
    resolve: Resolve,
}

#[derive(Deserialize)]
struct Package {
    id: String,
    name: String,
    version: String,
    license: Option<String>,
    license_file: Option<PathBuf>,
    repository: Option<String>,
    /// None for those of Crucible itself.
    source: Option<String>,
    manifest_path: PathBuf,
}

#[derive(Deserialize)]
struct Resolve {
    nodes: Vec<Node>,
}

#[derive(Deserialize)]
struct Node {
    id: String,
    deps: Vec<Dependency>,
}

#[derive(Deserialize)]
struct Dependency {
    pkg: String,
    dep_kinds: Vec<Kind>,
}

#[derive(Deserialize)]
struct Kind {
    /// None for what is linked, unlike what only builds or tests it.
    kind: Option<String>,
}

/// By name, and the manifests of Crucible itself.
pub fn linked(root: &Path, cargo: &Path, target: &str) -> Result<(Vec<Library>, Vec<PathBuf>)> {
    let args = ["metadata", "--locked", "--format-version", "1", "--filter-platform", target];
    let out = Command::new(cargo).args(args).current_dir(root).output().context("could not start cargo")?;
    if !out.status.success() {
        bail!("cargo metadata: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    let metadata: Metadata = serde_json::from_slice(&out.stdout)?;
    let manifests = metadata.packages.iter().filter(|it| it.source.is_none());
    let manifests = manifests.map(|it| it.manifest_path.clone()).collect();
    let mut all = Vec::new();
    // Libraries of one repository that is no registry are one work with one license, such as those of Rune.
    let mut together: BTreeMap<&str, Vec<&Package>> = BTreeMap::new();
    for package in metadata.linked() {
        match package.source.as_deref().and_then(|it| it.strip_prefix("git+")) {
            Some(source) => together.entry(source).or_default().push(package),
            None if package.source.is_some() => all.push(package.alone()?),
            None => {}
        }
    }
    for (source, packages) in together {
        all.push(joined(source, &packages)?);
    }
    all.sort_by_key(|it| (it.name.to_lowercase(), it.version.clone()));
    Ok((all, manifests))
}

impl Metadata {
    fn linked(&self) -> Vec<&Package> {
        let nodes: HashMap<&str, &Node> = self.resolve.nodes.iter().map(|it| (it.id.as_str(), it)).collect();
        let programs = self.packages.iter().filter(|it| it.source.is_none());
        let programs = programs.filter(|it| PROGRAMS.contains(&it.name.as_str()));
        let mut open: Vec<&str> = programs.map(|it| it.id.as_str()).collect();
        let mut seen = BTreeSet::new();
        while let Some(id) = open.pop() {
            if seen.insert(id) {
                let deps = nodes.get(id).into_iter().flat_map(|it| &it.deps);
                let deps = deps.filter(|it| it.dep_kinds.iter().any(|it| it.kind.is_none()));
                open.extend(deps.map(|it| it.pkg.as_str()));
            }
        }
        self.packages.iter().filter(|it| seen.contains(it.id.as_str())).collect()
    }
}

impl Package {
    fn folder(&self) -> &Path {
        self.manifest_path.parent().unwrap_or(&self.manifest_path)
    }

    fn alone(&self) -> Result<Library> {
        let folder = self.folder();
        let mut files = licenses(folder, false)?;
        // It may be called anything.
        files.extend(self.license_file.iter().map(|it| folder.join(it)).filter(|it| it.is_file()));
        files.sort();
        files.dedup();
        Ok(Library {
            name: self.name.clone(),
            version: self.version.clone(),
            // The older way to write it.
            license: self.license.as_deref().unwrap_or("See below").replace('/', " OR "),
            source: self.repository.clone(),
            files,
        })
    }
}

/// `source` is an address with a commit, such as `https://x.org/a/b?rev=1#1`.
fn joined(source: &str, packages: &[&Package]) -> Result<Library> {
    let (address, commit) = source.split_once('#').unwrap_or((source, ""));
    let address = address.split('?').next().unwrap_or(address).trim_end_matches(".git");
    let mut files = BTreeSet::new();
    for package in packages {
        files.extend(licenses(package.folder(), true)?);
        let above = package.folder().ancestors().find(|it| it.join(".git").exists());
        files.extend(above.map(|it| licenses(it, false)).transpose()?.unwrap_or_default());
    }
    let licenses = packages.iter().filter_map(|it| it.license.as_deref());
    // All of them hold at once.
    let licenses: BTreeSet<&str> = licenses
        .flat_map(|it| if it.contains(" OR ") { vec![it] } else { it.split(" AND ").collect() })
        .collect();
    Ok(Library {
        name: address.rsplit('/').next().unwrap_or(address).to_owned(),
        version: commit.chars().take(7).collect(),
        license: licenses.into_iter().collect::<Vec<_>>().join(" AND "),
        source: Some(address.to_owned()),
        files: files.into_iter().collect(),
    })
}

/// The files in a folder that hold a license or name whose work it is, with `deep` also those in the folders in it.
fn licenses(folder: &Path, deep: bool) -> Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).with_context(|| format!("could not read {}", folder.display()))? {
        let path = entry?.path();
        if path.is_dir() {
            if deep {
                found.extend(licenses(&path, true)?);
            }
        } else if path.file_name().and_then(|it| it.to_str()).is_some_and(is_license) {
            found.push(path);
        }
    }
    found.sort();
    Ok(found)
}

fn is_license(name: &str) -> bool {
    const WORDS: [&str; 7] = ["license", "licence", "copying", "copyright", "unlicense", "notice", "ofl"];
    const CODE: [&str; 6] = [".rs", ".toml", ".json", ".html", ".py", ".sh"];
    let name = name.to_lowercase();
    if CODE.iter().any(|it| name.ends_with(it)) {
        return false;
    }
    // Such as `LICENSE-MIT`, `IBMPlexMono-LICENSE.txt`, `THIRD_PARTY_NOTICES.md` and `license-apache-2.0`.
    let stem = name.split(['-', '_', '.', ' ']);
    stem.into_iter().any(|it| WORDS.contains(&it.strip_suffix('s').unwrap_or(it)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn licenses_are_known_by_their_name() {
        for it in [
            "LICENSE",
            "LICENSE-MIT",
            "license.txt",
            "LICENCE.md",
            "COPYING",
            "THIRD_PARTY_NOTICES.md",
            "IBMPlexMono-LICENSE.txt",
            "FONT_NOTICE.txt",
            "OFL.txt",
            "UNLICENSE",
        ] {
            assert!(is_license(it), "{it}");
        }
        for it in ["license.rs", "README.md", "licensed.txt", "Cargo.toml", "notices.json"] {
            assert!(!is_license(it), "{it}");
        }
    }

    fn package(name: &str, license: &str, folder: &Path) -> Package {
        Package {
            id: name.into(),
            name: name.into(),
            version: "0.1.0".into(),
            license: Some(license.into()),
            license_file: None,
            repository: None,
            source: Some("git+https://x.org/a/rune?rev=abcdef123#abcdef123".into()),
            manifest_path: folder.join("Cargo.toml"),
        }
    }

    #[test]
    fn parts_of_one_repository_are_one_work() {
        let root = tempfile::tempdir().unwrap();
        let [one, two] = ["one", "two"].map(|it| root.path().join("crates").join(it));
        for it in [&one, &two.join("assets"), &root.path().join(".git")] {
            fs::create_dir_all(it).unwrap();
        }
        fs::write(root.path().join("LICENSE"), "MIT").unwrap();
        fs::write(two.join("assets/OFL.txt"), "OFL").unwrap();
        let packages = [package("one", "MIT", &one), package("two", "MIT AND OFL-1.1", &two)];
        let all = joined("https://x.org/a/rune?rev=abcdef123#abcdef123", &packages.each_ref()).unwrap();
        assert_eq!((all.name.as_str(), all.version.as_str()), ("rune", "abcdef1"));
        assert_eq!(all.license, "MIT AND OFL-1.1");
        assert_eq!(all.source.as_deref(), Some("https://x.org/a/rune"));
        assert_eq!(all.files, [root.path().join("LICENSE"), two.join("assets/OFL.txt")]);
    }

    #[test]
    fn only_what_is_linked_counts() {
        let said = r#"{
            "packages": [
                {"id": "w", "name": "crucible-desktop", "version": "1", "source": null, "manifest_path": "w/Cargo.toml"},
                {"id": "a", "name": "a", "version": "1", "source": "registry", "manifest_path": "a/Cargo.toml"},
                {"id": "b", "name": "b", "version": "1", "source": "registry", "manifest_path": "b/Cargo.toml"},
                {"id": "t", "name": "t", "version": "1", "source": "registry", "manifest_path": "t/Cargo.toml"}
            ],
            "resolve": {"nodes": [
                {"id": "w", "deps": [
                    {"pkg": "a", "dep_kinds": [{"kind": "build"}, {"kind": null}]},
                    {"pkg": "t", "dep_kinds": [{"kind": "dev"}]}
                ]},
                {"id": "a", "deps": [{"pkg": "b", "dep_kinds": [{"kind": null}]}]},
                {"id": "b", "deps": []},
                {"id": "t", "deps": []}
            ]}
        }"#;
        let metadata: Metadata = serde_json::from_str(said).unwrap();
        let names: Vec<_> = metadata.linked().iter().map(|it| it.name.clone()).collect();
        assert_eq!(names, ["crucible-desktop", "a", "b"]);
    }
}
