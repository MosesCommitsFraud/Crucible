//! Rules for dependencies: versions live in one place, Git pins are complete and agree, downloads have
//! hashes, actions are pinned, nothing outside the interface reaches Rune, and every library has a license to show.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use anyhow::Result;
use serde::Deserialize;
use toml::{Table, Value};

use crate::{output, report, root};

/// Only packages below these folders may depend on Rune.
const INTERFACE: [&str; 3] = ["apps/desktop", "apps/setup", "ui"];

pub fn verify() -> Result<()> {
    let root = root();
    let mut problems = Vec::new();
    let metadata: Metadata =
        serde_json::from_str(&output(&root, "cargo", &["metadata", "--locked", "--format-version", "1"])?)?;

    let manifest: Table = fs::read_to_string(root.join("Cargo.toml"))?.parse()?;
    problems.extend(git_pins(&manifest));
    for package in metadata.members() {
        let manifest: Table = fs::read_to_string(&package.manifest_path)?.parse()?;
        problems.extend(own_versions(&package.name, &manifest));
    }
    problems.extend(metadata.interface_leaks(&root));
    problems.extend(built_twice(&root)?);
    problems.extend(licenses(&root, &fs::read_to_string(root.join("deny.toml"))?.parse()?)?);
    problems.extend(tools(&fs::read_to_string(root.join("tools/versions.toml"))?.parse()?));
    if let Ok(workflows) = fs::read_dir(root.join(".github/workflows")) {
        for file in workflows.flatten() {
            let text = fs::read_to_string(file.path())?;
            problems.extend(actions(&file.file_name().to_string_lossy(), &text));
        }
    }
    report("dependencies", &problems)
}

/// What is built and tested on its own most often. All of it shares its libraries with a build of everything.
const ALONE: [&str; 4] = ["crucible-desktop", "crucibled", "crucible-chat", "crucible-theme"];

/// Libraries that get other features when one of these is built alone, which compiles them and all above them twice.
fn built_twice(root: &Path) -> Result<Vec<String>> {
    let features = |selected: &[&str]| -> Result<BTreeMap<String, BTreeSet<String>>> {
        let fixed = ["tree", "--locked", "--target", "x86_64-pc-windows-msvc", "--edges", "no-dev"];
        let shown = ["--prefix", "none", "--format", "{p}|{f}"];
        let tree = output(root, "cargo", &[&fixed[..], &shown, selected].concat())?;
        let mut found = BTreeMap::<_, BTreeSet<_>>::new();
        for line in tree.lines() {
            let Some((library, on)) = line.trim_end_matches(" (*)").split_once('|') else { continue };
            found.entry(library.to_owned()).or_default().insert(on.to_owned());
        }
        Ok(found)
    };
    // The setup has the small Rune on purpose.
    let all = features(&["--workspace", "--exclude", "crucible-setup"])?;
    let mut problems = Vec::new();
    for package in ALONE {
        for (library, on) in features(&["--package", package])? {
            if all.get(&library).is_some_and(|it| !on.is_subset(it)) {
                problems.push(format!(
                    "{library} has other features for {package} alone and is built twice, see crates/alike/Cargo.toml"
                ));
            }
        }
    }
    Ok(problems)
}

/// The build only sees those of its own system.
fn licenses(root: &Path, deny: &Table) -> Result<Vec<String>> {
    let systems = deny.get("graph").and_then(|it| it.get("targets")).and_then(Value::as_array);
    let (mut problems, mut helped) = (Vec::new(), BTreeSet::new());
    for system in systems.into_iter().flatten().filter_map(Value::as_str) {
        match crucible_licenses::gather(root, Path::new("cargo"), system) {
            Ok(it) => helped.extend(it.helped),
            Err(error) => problems.push(format!("{system}: {error:#}")),
        }
    }
    if problems.is_empty() {
        let config = crucible_licenses::Config::read(root)?;
        let idle = config.repositories().filter(|it| !helped.contains(*it));
        problems
            .extend(idle.map(|it| format!("{}: no library needs {it} any more", crucible_licenses::CONFIG)));
    }
    Ok(problems)
}

fn is_hex(text: &str, length: usize) -> bool {
    text.len() == length && text.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Every Git dependency names a full commit, and one repository is used at one commit.
fn git_pins(manifest: &Table) -> Vec<String> {
    let mut problems = Vec::new();
    let mut revisions: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    let workspace = manifest.get("workspace").and_then(|it| it.get("dependencies"));
    let patches = manifest.get("patch").and_then(Value::as_table).into_iter().flat_map(Table::values);
    for (name, dependency) in workspace.into_iter().chain(patches).filter_map(Value::as_table).flatten() {
        let Some(url) = dependency.get("git").and_then(Value::as_str) else { continue };
        match dependency.get("rev").and_then(Value::as_str) {
            Some(rev) if is_hex(rev, 40) => {
                revisions.entry(url).or_default().insert(rev);
            }
            _ => problems.push(format!("{name}: Git dependency without a full commit in `rev`")),
        }
    }
    for (url, revisions) in revisions {
        if revisions.len() > 1 {
            problems.push(format!("{url}: used at {} different commits", revisions.len()));
        }
    }
    problems
}

/// Members inherit every external version from the workspace.
fn own_versions(package: &str, manifest: &Table) -> Vec<String> {
    const KINDS: [&str; 3] = ["dependencies", "dev-dependencies", "build-dependencies"];
    let targets = manifest.get("target").and_then(Value::as_table).into_iter().flat_map(Table::values);
    let tables = targets.filter_map(Value::as_table).chain([manifest]);
    tables
        .flat_map(|table| KINDS.iter().filter_map(|kind| table.get(*kind)?.as_table()))
        .flatten()
        .filter(|(_, value)| value.get("workspace").and_then(Value::as_bool) != Some(true))
        .map(|(name, _)| format!("{package}: `{name}` does not use `workspace = true`"))
        .collect()
}

fn tools(versions: &Table) -> Vec<String> {
    let mut problems = Vec::new();
    for tool in versions.get("tool").and_then(Value::as_array).into_iter().flatten() {
        let name = tool.get("name").and_then(Value::as_str).unwrap_or("unnamed tool");
        if tool.get("version").and_then(Value::as_str).is_none() {
            problems.push(format!("{name}: no version"));
        }
        for artifact in tool.get("artifact").and_then(Value::as_array).into_iter().flatten() {
            let hash = artifact.get("sha256").and_then(Value::as_str).unwrap_or_default();
            if !is_hex(hash, 64) {
                let platform = artifact.get("platform").and_then(Value::as_str).unwrap_or("unknown platform");
                problems.push(format!("{name} for {platform}: no valid sha256"));
            }
        }
    }
    problems
}

/// Actions are pinned to a commit and name the release in a comment.
fn actions(file: &str, workflow: &str) -> Vec<String> {
    workflow
        .lines()
        .filter_map(|line| line.trim().trim_start_matches("- ").strip_prefix("uses:"))
        .map(str::trim)
        .filter(|action| !action.starts_with("./"))
        .filter(|action| {
            let (reference, release) = action.split_once(" #").unwrap_or((action, ""));
            let pinned = reference.trim().rsplit_once('@').is_some_and(|(_, commit)| is_hex(commit, 40));
            !pinned || release.trim().is_empty()
        })
        .map(|action| format!("{file}: `{action}` is not pinned to a commit with its release as a comment"))
        .collect()
}

#[derive(Deserialize)]
struct Metadata {
    packages: Vec<Package>,
    workspace_members: BTreeSet<String>,
    resolve: Resolve,
}

#[derive(Deserialize)]
struct Package {
    id: String,
    name: String,
    manifest_path: String,
    source: Option<String>,
}

#[derive(Deserialize)]
struct Resolve {
    nodes: Vec<Node>,
}

#[derive(Deserialize)]
struct Node {
    id: String,
    dependencies: Vec<String>,
}

impl Metadata {
    fn members(&self) -> impl Iterator<Item = &Package> {
        self.packages.iter().filter(|package| self.workspace_members.contains(&package.id))
    }

    /// Packages outside the interface whose dependencies reach the Rune repository.
    fn interface_leaks(&self, root: &Path) -> Vec<String> {
        let edges: BTreeMap<&str, &[String]> =
            self.resolve.nodes.iter().map(|node| (node.id.as_str(), node.dependencies.as_slice())).collect();
        let rune: BTreeSet<&str> = self
            .packages
            .iter()
            .filter(|package| {
                package.source.as_deref().is_some_and(|it| it.contains("github.com/anomalyco/rune"))
            })
            .map(|package| package.id.as_str())
            .collect();
        self.members()
            .filter(|package| {
                let path = Path::new(&package.manifest_path);
                !INTERFACE.iter().any(|folder| path.starts_with(root.join(folder)))
            })
            .filter(|package| {
                let mut seen = BTreeSet::new();
                let mut open = vec![package.id.as_str()];
                while let Some(id) = open.pop() {
                    if rune.contains(id) {
                        return true;
                    }
                    if seen.insert(id) {
                        open.extend(edges.get(id).copied().unwrap_or_default().iter().map(String::as_str));
                    }
                }
                false
            })
            .map(|package| format!("{}: depends on Rune outside the interface", package.name))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

    #[test]
    fn git_pins_must_be_complete_and_agree() {
        let manifest = |x: &str, y: &str| -> Table {
            format!(
                "[workspace.dependencies]\nx = {{ git = 'u', rev = '{x}' }}\n[patch.crates-io]\ny = {{ git = 'u', rev = '{y}' }}"
            )
            .parse()
            .unwrap()
        };
        assert!(git_pins(&manifest(A, A)).is_empty());
        assert_eq!(git_pins(&manifest(A, B)).len(), 1);
        assert_eq!(git_pins(&manifest(A, "abc123")).len(), 1);
    }

    #[test]
    fn members_may_not_name_versions() {
        let manifest: Table =
            "[dependencies]\na.workspace = true\nb = '1'\n[target.'cfg(unix)'.dependencies]\nc = '2'"
                .parse()
                .unwrap();
        assert_eq!(own_versions("p", &manifest).len(), 2);
    }

    #[test]
    fn actions_need_a_commit_and_its_release() {
        let file = format!("- uses: a/b@{A} # v1.2.3\n- uses: ./local\n- uses: a/b@v1\n  uses: a/b@{A}\n");
        assert_eq!(actions("ci.yml", &file).len(), 2);
    }

    #[test]
    fn downloads_need_a_hash() {
        let versions: Table =
            "[[tool]]\nname = 'x'\nversion = '1'\n[[tool.artifact]]\nplatform = 'p'\nsha256 = 'nope'"
                .parse()
                .unwrap();
        assert_eq!(tools(&versions).len(), 1);
    }
}
