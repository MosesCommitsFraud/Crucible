//! The registry of agents that speak the Agent Client Protocol. What it says is only taken where it is what it should
//! be, for others write it. Nothing of it runs before the user added it.

mod install;

use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use crucible_client::Profile;
use crucible_forge::web::{Asked, send_for};
use crucible_proto::{AcpForm, AcpListed, Failure, FailureKind, Reason};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const ADDRESS: &str = "https://cdn.agentclientprotocol.com/registry/v1/latest/registry.json";
/// What was read last, for when it cannot be reached.
const FILE: &str = "acp-registry.json";
/// It is not that long. More is something else.
const LARGEST: usize = 1 << 20;
const PATIENCE: Duration = Duration::from_secs(30);
/// How long an answer is good for.
const FRESH: Duration = Duration::from_secs(300);

/// One that can run here.
#[derive(Clone, Debug, PartialEq)]
struct Entry {
    listed: AcpListed,
    authors: String,
    how: How,
    arguments: Vec<String>,
    variables: Vec<(String, String)>,
}

#[derive(Clone, Debug, PartialEq)]
enum How {
    /// The program is below the folder the archive is unpacked to.
    Binary {
        target: &'static str,
        archive: String,
        program: PathBuf,
        sha256: Option<String>,
    },
    Npx {
        package: String,
    },
    Uvx {
        package: String,
    },
}

/// How one starts.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Start {
    pub name: String,
    pub version: String,
    /// Empty if it was not fetched.
    pub program: String,
    pub arguments: Vec<String>,
    pub variables: Vec<(String, String)>,
}

pub struct Registry {
    address: String,
    file: PathBuf,
    /// Where the agents go.
    folder: PathBuf,
    /// The programs that fetch packages, if they are here.
    tools: fn(&str) -> Option<PathBuf>,
    read: Mutex<Option<(Instant, Vec<Entry>)>>,
    /// One is fetched at a time.
    turn: tokio::sync::Mutex<()>,
}

impl Registry {
    pub fn new(profile: &Profile) -> Self {
        let (file, folder) = (profile.data().join(FILE), profile.data().join("agents"));
        let (read, turn) = (Mutex::default(), tokio::sync::Mutex::default());
        Self { address: ADDRESS.into(), file, folder, tools: crucible_agent::process::find, read, turn }
    }

    /// Those that match best come first, or all by their names without a word to look for.
    pub async fn search(&self, query: &str) -> Result<Vec<AcpListed>, Failure> {
        let mut found: Vec<_> = self.all().await?;
        found.retain(|it| rank(it, query).is_some());
        found.sort_by_cached_key(|it| (rank(it, query), it.listed.name.to_lowercase()));
        Ok(found.into_iter().map(|it| it.listed).collect())
    }

    /// How it starts, once it is here. Without `fetch` it is not brought here if it is not.
    pub async fn start(&self, id: &str, fetch: bool) -> Result<Start, Failure> {
        let all = self.all().await?;
        let entry = all.into_iter().find(|it| it.listed.id == id).ok_or(Reason::NoAcp)?;
        let program = if fetch {
            let _turn = self.turn.lock().await;
            let failed = |error: anyhow::Error| Failure::new(FailureKind::Internal, format!("{error:#}"));
            install::install(&entry, &self.folder, self.tools).await.map_err(failed)?
        } else {
            PathBuf::new()
        };
        Ok(Start {
            name: entry.listed.name,
            version: entry.listed.version,
            program: program.to_string_lossy().into_owned(),
            arguments: entry.arguments,
            variables: entry.variables,
        })
    }

    pub async fn listed(&self, id: &str) -> Result<AcpListed, Failure> {
        let found = self.all().await?.into_iter().find(|it| it.listed.id == id);
        Ok(found.ok_or(Reason::NoAcp)?.listed)
    }

    async fn all(&self) -> Result<Vec<Entry>, Failure> {
        let known = self.read.lock().unwrap_or_else(PoisonError::into_inner).clone();
        if let Some((_, all)) = known.filter(|it| it.0.elapsed() < FRESH) {
            return Ok(all);
        }
        let asked = Asked { method: "GET", url: &self.address, headers: &[], body: None };
        let answer = send_for(asked, PATIENCE).await.ok().filter(|it| it.status == 200);
        let new = answer.map(|it| it.text).filter(|it| it.len() <= LARGEST);
        let new = new.and_then(|it| Some((entries(&it, self.tools)?, it)));
        let all = match new {
            Some((all, text)) => {
                if let Err(error) = std::fs::write(&self.file, text) {
                    log::warn!("the registry of agents is not kept: {error}");
                }
                all
            }
            None => {
                let kept = std::fs::read_to_string(&self.file).ok();
                kept.and_then(|it| entries(&it, self.tools)).ok_or(Reason::NoAcpRegistry)?
            }
        };
        *self.read.lock().unwrap_or_else(PoisonError::into_inner) = Some((Instant::now(), all.clone()));
        Ok(all)
    }
}

/// How the registry calls computers like this one, the best first.
fn targets() -> &'static [&'static str] {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => &["windows-x86_64"],
        // Windows runs these there too.
        ("windows", "aarch64") => &["windows-aarch64", "windows-x86_64"],
        ("macos", "aarch64") => &["darwin-aarch64"],
        ("macos", "x86_64") => &["darwin-x86_64"],
        ("linux", "x86_64") => &["linux-x86_64", "linux-x86_64-musl"],
        ("linux", "aarch64") => &["linux-aarch64", "linux-aarch64-musl"],
        _ => &[],
    }
}

/// `None` if this is no registry. An entry that is not right is left out.
fn entries(text: &str, tools: fn(&str) -> Option<PathBuf>) -> Option<Vec<Entry>> {
    let said: Value = serde_json::from_str(text).ok()?;
    let has = |name| tools(name).is_some();
    let (npm, uv) = (has("npm"), has("uv"));
    let mut all: Vec<Entry> = Vec::new();
    for entry in said["agents"].as_array()?.iter().filter_map(|it| entry(it, npm, uv)) {
        if all.iter().all(|it| it.listed.id != entry.listed.id) {
            all.push(entry);
        }
    }
    Some(all)
}

fn entry(said: &Value, npm: bool, uv: bool) -> Option<Entry> {
    let words = |key: &str, most: usize| {
        let words = said[key].as_str().unwrap_or_default().trim();
        (words.chars().count() <= most && !words.contains(char::is_control)).then(|| words.to_owned())
    };
    let id = words("id", 128).filter(|it| is_id(it))?;
    let version = words("version", 128).filter(|it| is_version(it))?;
    let name = words("name", 160).filter(|it| !it.is_empty())?;
    let link = |key| said[key].as_str().filter(|it| is_address(it)).map(str::to_owned);
    let offered = &said["distribution"];
    let binary = targets().iter().find_map(|target| binary(target, &offered["binary"][*target]));
    let package = |kind: &str, here: bool| {
        let package = offered[kind]["package"].as_str().filter(|it| here && is_package(it, kind == "uvx"))?;
        Some((package.to_owned(), &offered[kind]))
    };
    let (form, how, from) = binary
        .map(|(how, from)| (AcpForm::Binary, how, from))
        .or_else(|| package("npx", npm).map(|(package, from)| (AcpForm::Npx, How::Npx { package }, from)))
        .or_else(|| package("uvx", uv).map(|(package, from)| (AcpForm::Uvx, How::Uvx { package }, from)))?;
    let authors = said["authors"].as_array().into_iter().flatten().filter_map(Value::as_str);
    let arguments = from["args"].as_array().into_iter().flatten();
    let variables = from["env"].as_object().into_iter().flatten();
    Some(Entry {
        listed: AcpListed {
            id,
            name,
            version,
            description: words("description", 1024).unwrap_or_default(),
            website: link("website"),
            repository: link("repository"),
            form,
            added: false,
        },
        authors: authors.collect::<Vec<_>>().join(" ").to_lowercase(),
        how,
        arguments: arguments.map(|it| it.as_str().map(str::to_owned)).collect::<Option<_>>()?,
        variables: variables
            .map(|(name, it)| Some((name.clone(), it.as_str()?.into())))
            .collect::<Option<_>>()?,
    })
}

fn binary<'a>(target: &'static str, said: &'a Value) -> Option<(How, &'a Value)> {
    let archive = said["archive"].as_str().filter(|it| is_address(it))?.to_owned();
    let program = inside(said["cmd"].as_str()?)?;
    let sha256 = match &said["sha256"] {
        Value::Null => None,
        Value::String(it) if it.len() == 64 && it.bytes().all(|it| it.is_ascii_hexdigit()) => {
            Some(it.to_lowercase())
        }
        _ => return None,
    };
    Some((How::Binary { target, archive, program, sha256 }, said))
}

/// A path that stays in the folder it begins in.
fn inside(path: &str) -> Option<PathBuf> {
    let path = path.replace('\\', "/");
    let mut parts = PathBuf::new();
    for part in Path::new(&path).components() {
        match part {
            Component::CurDir => {}
            Component::Normal(it) if !it.to_string_lossy().contains(':') => parts.push(it),
            _ => return None,
        }
    }
    (!parts.as_os_str().is_empty()).then_some(parts)
}

fn is_id(id: &str) -> bool {
    let fits = |it: char| it.is_ascii_lowercase() || it.is_ascii_digit();
    id.starts_with(fits) && id.chars().all(|it| fits(it) || "._-".contains(it))
}

fn is_version(version: &str) -> bool {
    version.starts_with(|it: char| it.is_ascii_alphanumeric())
        && version.chars().all(|it| it.is_ascii_alphanumeric() || "._+-".contains(it))
}

fn is_address(url: &str) -> bool {
    let host = url.strip_prefix("https://").and_then(|it| it.split(['/', '?', '#']).next());
    let fine = |it: char| it.is_ascii_graphic() && !"\"'<>\\^`{|}".contains(it);
    url.len() <= 2048 && url.chars().all(fine) && host.is_some_and(|it| !it.is_empty() && !it.contains('@'))
}

/// The name of a package and what comes behind it.
fn named(package: &str) -> Option<(&str, &str)> {
    let at = package.get(1..)?.find(['@', '='])? + 1;
    Some((&package[..at], package[at..].trim_start_matches(['@', '='])))
}

/// Only one exact version, so that what was looked at is what comes.
fn is_package(package: &str, python: bool) -> bool {
    let Some((name, version)) = named(package) else { return false };
    let word = |it: &str| {
        it.starts_with(|it: char| it.is_ascii_alphanumeric())
            && it.chars().all(|it| it.is_ascii_alphanumeric() || "._-".contains(it))
    };
    let name = match name.strip_prefix('@').filter(|_| !python) {
        Some(scoped) => scoped.split_once('/').is_some_and(|(scope, name)| word(scope) && word(name)),
        None => word(name),
    };
    name && is_version(version)
        && version.starts_with(|it: char| it.is_ascii_digit())
        && version.contains('.')
}

/// How well it fits, the smaller the better.
fn rank(entry: &Entry, query: &str) -> Option<u8> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return Some(0);
    }
    let (id, name) = (entry.listed.id.to_lowercase(), entry.listed.name.to_lowercase());
    let both = format!("{id} {name}");
    let about = entry.listed.description.to_lowercase();
    let words = |text: &str| query.split_whitespace().all(|it| text.contains(it));
    let begins = |text: &str| {
        let parts: Vec<&str> = text.split(|it: char| !it.is_alphanumeric()).collect();
        query.split_whitespace().all(|word| parts.iter().any(|it| it.starts_with(word)))
    };
    match () {
        () if id == query || name == query => Some(0),
        () if id.starts_with(&query) || name.starts_with(&query) => Some(10),
        () if begins(&both) => Some(20),
        () if words(&both) => Some(30),
        () if words(&entry.authors) => Some(40),
        () if words(&about) => Some(50),
        () => None,
    }
}

#[cfg(test)]
#[path = "registry/tests.rs"]
mod tests;
