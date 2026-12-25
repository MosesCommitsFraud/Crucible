//! Pi as a provider. A session is one process in its RPC mode, which talks in lines of JSON.

mod tools;
mod translate;

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use anyhow::{Context, Result};
use crucible_acp::tools::text;
use crucible_agent::process::{self, Lost, MARK, Program, SharedAccount};
use crucible_agent::{Environment, Events, Provider, Session, SessionSpec, Setup, SignIn, set_up};
use crucible_proto::{Account, Capabilities, Mode, Model};
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::process::Command;
pub use translate::Translator;

const NAME: &str = "Pi";
/// How long it gets to say what models there are. It may ask their makers.
const PATIENCE: Duration = Duration::from_secs(30);
/// Earlier ones do not say how much of the context is used, and may not start at all.
const OLDEST: [u32; 3] = [0, 84, 3];

const EXTENSION: &str = include_str!("extension.ts");
/// How far it can think, from little to much. The last two only where a model says so.
const LEVELS: [&str; 7] = ["off", "minimal", "low", "medium", "high", "xhigh", "max"];

const MISSING: &str = "Pi is not installed";

pub fn find() -> Option<PathBuf> {
    process::find("pi")
}

pub struct Pi {
    program: Program,
    account: SharedAccount,
    /// Where the extension is, which only this user may write to.
    folder: Mutex<Option<TempDir>>,
}

impl Pi {
    /// Looks at the program in the background.
    pub fn detect(program: Option<PathBuf>) -> Self {
        let pi = Self {
            account: SharedAccount::new(undetected(program.is_some())),
            program: Program::new(program),
            folder: Mutex::new(None),
        };
        let (program, account) = (pi.program.clone(), pi.account.clone());
        std::thread::spawn(move || look(&program, &account));
        pi
    }

    fn extension(&self) -> Result<PathBuf> {
        let mut folder = self.folder.lock().unwrap_or_else(PoisonError::into_inner);
        let path = |it: &TempDir| it.path().join("crucible.ts");
        // Something may tidy up such folders.
        if let Some(path) = folder.as_ref().map(path).filter(|it| it.is_file()) {
            return Ok(path);
        }
        let new = tempfile::Builder::new().prefix("crucible-pi-").tempdir()?;
        let path = path(&new);
        std::fs::write(&path, EXTENSION).context("the extension for Pi cannot be written")?;
        *folder = Some(new);
        Ok(path)
    }
}

fn look(program: &Program, account: &SharedAccount) {
    let _turn = program.turn();
    let Some(path) = program.path() else { return account.gone(MISSING) };
    let looked = inspect(&path, &program.environment(), account.lock().clone());
    *account.lock() = looked;
}

fn undetected(installed: bool) -> Account {
    Account {
        id: "pi".into(),
        name: NAME.into(),
        provider: "pi".into(),
        signs_in: installed,
        only: true,
        missing: !installed,
        problem: (!installed).then(|| MISSING.into()),
        capabilities: Capabilities {
            steer: true,
            resume: true,
            fork: true,
            modes: vec![Mode::ReadOnly, Mode::Supervised, Mode::AcceptEdits, Mode::Full],
            ..Capabilities::default()
        },
        ..Account::default()
    }
}

fn inspect(program: &Path, environment: &Environment, mut account: Account) -> Account {
    account.missing = false;
    account.signs_in = true;
    let said = process::ask(program, &["--version"], environment);
    let version = said.as_deref().and_then(|it| {
        let words = it.split_whitespace().map(|it| it.trim_start_matches('v'));
        words.into_iter().find(|it| it.starts_with(|it: char| it.is_ascii_digit())).map(str::to_owned)
    });
    account.version.clone_from(&version);
    account.problem = match &version {
        None => Some("Pi does not start".into()),
        Some(it) if number(it).is_some_and(|it| it < OLDEST) => {
            let [major, minor, patch] = OLDEST;
            Some(format!("Pi {major}.{minor}.{patch} or newer is needed"))
        }
        _ => None,
    };
    if account.problem.is_none() {
        // Looking at it starts nothing of the user's, unless there is no model without it.
        let found = models_of(program, environment, true).filter(|it| !it.is_empty());
        match found.or_else(|| models_of(program, environment, false)) {
            Some(models) if models.is_empty() => {
                account.models.clear();
                account.problem = Some("Pi is not signed in. Type /login there".into());
            }
            Some(models) => account.models = models,
            None => account.problem = Some("Pi does not answer".into()),
        }
    }
    account
}

fn number(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.splitn(3, '.');
    let mut next = || {
        let part = parts.next()?;
        part[..part.find(|it: char| !it.is_ascii_digit()).unwrap_or(part.len())].parse().ok()
    };
    Some([next()?, next()?, next()?])
}

/// The models it has a login for. The one it takes by itself comes first.
fn models_of(program: &Path, environment: &Environment, plain: bool) -> Option<Vec<Model>> {
    let mut command = std::process::Command::new(program);
    // Online it may renew a login, which must not be cut off.
    command.args(["--mode", "rpc", "--no-session", "--offline"]).current_dir(std::env::temp_dir());
    command.envs(environment.clone());
    if plain {
        command.arg("--no-extensions");
    }
    let first =
        ["get_state", "get_available_models"].map(|it| json!({ "type": it, "id": it }).to_string() + "\n");
    let (mut usual, mut listed) = (None, None);
    process::converse(command, NAME, PATIENCE, &first, |message, _| {
        match text(&message["id"]) {
            "get_state" => usual = Some(id(&message["data"]["model"])),
            "get_available_models" => listed = Some(models(&message["data"]["models"])),
            _ => {}
        }
        usual.is_some() && listed.is_some()
    });
    let mut models = listed?;
    models.sort_by_key(|it| Some(&it.id) != usual.as_ref().and_then(Option::as_ref));
    Some(models)
}

/// The name Crucible knows a model by. Both parts may have a slash themselves.
fn id(model: &Value) -> Option<String> {
    Some(format!("{}/{}", model["provider"].as_str()?, model["id"].as_str()?))
}

fn models(listed: &Value) -> Vec<Model> {
    let mut models: Vec<Model> = Vec::new();
    for it in listed.as_array().into_iter().flatten() {
        let Some(id) = id(it).filter(|id| models.iter().all(|it| it.id != *id)) else { continue };
        let name = it["name"].as_str().unwrap_or(&id).to_owned();
        let sees = it["input"].as_array().is_none_or(|it| it.contains(&"image".into()));
        models.push(Model { blind: !sees, efforts: efforts(it), ..Model::new(id, name) });
    }
    models
}

fn efforts(model: &Value) -> Vec<String> {
    if model["reasoning"] != true {
        return Vec::new();
    }
    let named = &model["thinkingLevelMap"];
    let able = |level: &&&str| match named.get(**level) {
        Some(it) => !it.is_null(),
        None => !matches!(**level, "xhigh" | "max"),
    };
    LEVELS.iter().filter(able).map(|it| (*it).to_owned()).collect()
}

impl Provider for Pi {
    fn account(&self) -> Account {
        self.account.lock().clone()
    }

    fn recall(&self, models: Vec<Model>) {
        self.account.recall(models);
    }

    fn set_up(&self, setup: Setup) {
        self.program.set_up(setup);
    }

    fn check(&self) {
        self.program.look(find);
        look(&self.program, &self.account);
    }

    fn sign_in(&self) -> Option<SignIn> {
        Some(SignIn {
            program: self.program.path()?,
            arguments: Vec::new(),
            environment: self.program.environment(),
        })
    }

    fn open(&self, spec: &SessionSpec, events: Events) -> Result<Box<dyn Session>> {
        let program = self.program.path().context(MISSING)?;
        // Pi would begin an empty one in its place and say nothing. Its names for them are paths.
        let kept = spec.from.as_ref().map(|it| &it.native).or(spec.native.as_ref());
        if kept.is_some_and(|it| !spec.workdir.join(it).is_file()) {
            return Err(Lost.into());
        }
        let mut command = Command::new(program);
        command.args(["--mode", "rpc"]).args(self.program.arguments());
        command.current_dir(&spec.workdir).envs(self.program.environment());
        match (&spec.from, &spec.native) {
            (Some(from), _) => drop(command.args(["--fork", &from.native])),
            (None, Some(native)) => drop(command.args(["--session", native])),
            (None, None) => {}
        }
        command.arg("--extension").arg(self.extension()?);
        command.env(MARK, &spec.thread).env("CRUCIBLE_PI", told(spec).to_string());
        process::start(command, NAME, Translator::new(spec.clone()), events, self.account.clone())
    }
}

/// What the extension has to know.
fn told(spec: &SessionSpec) -> Value {
    let own = spec.crucible.iter().map(|it| (crucible_agent::Crucible::NAME.to_owned(), it.server()));
    let servers = spec.servers.iter().map(set_up).chain(own).map(|(name, mut server)| {
        server["name"] = name.into();
        server
    });
    let asks = spec.mode != Mode::Full;
    json!({ "asks": asks, "servers": servers.collect::<Value>(), "note": spec.note })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_model_says_how_far_it_can_think() {
        let listed = json!([
            { "provider": "openrouter", "id": "a/b", "name": "B", "reasoning": true, "input": ["text"],
              "thinkingLevelMap": { "off": "none", "minimal": null, "xhigh": "xhigh" } },
            { "provider": "openai", "id": "c", "input": ["text", "image"] },
            { "provider": "openai", "id": "c" },
        ]);
        let models = models(&listed);
        assert_eq!(models.len(), 2);
        assert_eq!((models[0].id.as_str(), models[0].blind), ("openrouter/a/b", true));
        assert_eq!(models[0].efforts, ["off", "low", "medium", "high", "xhigh"]);
        assert_eq!(
            (models[1].name.as_str(), models[1].blind, models[1].efforts.len()),
            ("openai/c", false, 0)
        );
    }

    #[test]
    fn versions_are_compared_by_their_numbers() {
        assert!(number("0.84.10").unwrap() > OLDEST && number("0.84.2-beta").unwrap() < OLDEST);
        assert_eq!(number("next"), None);
    }
}
