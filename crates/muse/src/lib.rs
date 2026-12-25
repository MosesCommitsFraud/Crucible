//! Muse Code as a provider. A session is one process of `muse serve`, which talks in lines of JSON-RPC.

mod tools;
mod translate;

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result};
use crucible_acp::tools::text;
use crucible_agent::process::{self, MARK, Program, SharedAccount};
use crucible_agent::{Crucible, Environment, Events, Provider, Session, SessionSpec, Setup, SignIn, set_up};
use crucible_proto::{Account, Capabilities, Mode, Model};
use serde_json::{Value, json};
use tokio::process::Command;
pub use translate::Translator;

const NAME: &str = "Muse Code";
/// How long it gets to say what models there are. On Windows it starts through two other programs.
const PATIENCE: Duration = Duration::from_secs(25);
/// Cannot change anything.
const READING: [&str; 2] = ["--disable-shell", "--disable-write"];

const MISSING: &str = "Muse Code is not installed";

pub fn find() -> Option<PathBuf> {
    process::find("muse")
}

pub struct Muse {
    program: Program,
    account: SharedAccount,
}

impl Muse {
    /// Looks at the program in the background.
    pub fn detect(program: Option<PathBuf>) -> Self {
        let muse = Self {
            account: SharedAccount::new(undetected(program.is_some())),
            program: Program::new(program),
        };
        let (program, account) = (muse.program.clone(), muse.account.clone());
        std::thread::spawn(move || look(&program, &account));
        muse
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
        id: "muse".into(),
        name: NAME.into(),
        provider: "muse".into(),
        signs_in: installed,
        only: true,
        missing: !installed,
        problem: (!installed).then(|| MISSING.into()),
        capabilities: Capabilities {
            steer: true,
            resume: true,
            modes: vec![Mode::ReadOnly, Mode::Supervised, Mode::Automatic, Mode::Full],
            ..Capabilities::default()
        },
        ..Account::default()
    }
}

/// Crucible updates it itself, and a key left over from elsewhere must not replace the login.
fn prepared(program: &Path, environment: &Environment) -> std::process::Command {
    let mut command = std::process::Command::new(program);
    command.env("MUSE_NO_AUTO_UPDATE", "1").env_remove("META_API_KEY").envs(environment.clone());
    command
}

fn inspect(program: &Path, environment: &Environment, mut account: Account) -> Account {
    account.missing = false;
    account.signs_in = true;
    let mut quiet = environment.clone();
    quiet.push(("MUSE_NO_AUTO_UPDATE".into(), "1".into()));
    let said = process::ask(program, &["--version"], &quiet);
    account.version = said.as_deref().and_then(|it| {
        let mut words = it.split_whitespace().map(|it| it.trim_start_matches('v'));
        words.find(|it| it.starts_with(|it: char| it.is_ascii_digit())).map(str::to_owned)
    });
    if account.version.is_none() {
        // Its launcher fetches the rest when it runs for the first time, which it must not do from here.
        account.problem = Some("Muse Code does not start. Run it once in a terminal".into());
        return account;
    }
    let mut command = prepared(program, environment);
    command.arg("serve").args(READING).arg("--no-session-log").current_dir(std::env::temp_dir());
    let mut listed = None;
    let answered =
        process::converse(command, NAME, PATIENCE, &[translate::hello(false)], |message, replies| {
            match message["id"].as_u64() {
                Some(translate::HELLO) => {
                    let list = json!({ "jsonrpc": "2.0", "id": 0, "method": "model/list", "params": {} });
                    replies.extend([translate::GREETED.to_owned(), format!("{list}\n")]);
                    message["error"].is_object()
                }
                Some(0) => {
                    listed = message["result"]["models"].is_array().then(|| models(&message["result"]));
                    true
                }
                _ => false,
            }
        });
    account.problem = match listed.filter(|_| answered) {
        None => Some("Muse Code does not say which models it has".into()),
        Some(models) if models.is_empty() => Some("Muse Code is not signed in".into()),
        Some(models) => {
            account.models = models;
            None
        }
    };
    account
}

/// The one it takes by itself comes first.
fn models(listed: &Value) -> Vec<Model> {
    let listed = listed["models"].as_array().into_iter().flatten().filter(|it| it["providerId"] == "meta");
    let mut models: Vec<(bool, Model)> = Vec::new();
    for it in listed {
        let id = text(&it["modelId"]);
        if id.is_empty() || models.iter().any(|(_, it)| it.id == id) {
            continue;
        }
        let efforts = it["variants"].as_array().into_iter().flatten().filter_map(Value::as_str);
        let mut efforts: Vec<String> = efforts.map(str::to_owned).collect();
        if !it["variants"].is_array() {
            efforts = ["low", "medium", "high", "xhigh", "max"].map(str::to_owned).into();
        }
        let label = text(&it["displayLabel"]).trim();
        let name = if label.is_empty() || label == id { named(id) } else { label.to_owned() };
        models.push((it["isDefault"] == true, Model { efforts, ..Model::new(id, name) }));
    }
    models.sort_by_key(|it| !it.0);
    models.into_iter().map(|it| it.1).collect()
}

/// `muse-spark-1.3` as people write it.
fn named(id: &str) -> String {
    let words = id.split('-').map(|it| {
        let mut letters = it.chars();
        letters.next().map(|it| it.to_ascii_uppercase()).into_iter().chain(letters).collect::<String>()
    });
    words.collect::<Vec<_>>().join(" ")
}

impl Provider for Muse {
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
        let environment = self.program.environment();
        Some(SignIn { program: self.program.path()?, arguments: vec!["login".into()], environment })
    }

    fn open(&self, spec: &SessionSpec, events: Events) -> Result<Box<dyn Session>> {
        let program = self.program.path().context(MISSING)?;
        let folder = plain(&spec.workdir);
        let mut command = prepared(&program, &self.program.environment());
        command.arg("serve").args(arguments(spec.mode)).args(self.program.arguments()).current_dir(&folder);
        command.env(MARK, &spec.thread);
        let spec = SessionSpec { workdir: folder, ..spec.clone() };
        process::start(Command::from(command), NAME, Translator::new(spec), events, self.account.clone())
    }
}

fn arguments(mode: Mode) -> Vec<&'static str> {
    match mode {
        Mode::ReadOnly => READING.into(),
        Mode::Full => vec!["--trust-workspace", "--disable-sandbox"],
        _ => vec!["--trust-workspace"],
    }
}

/// The folder as it is really written, which Muse compares. Programs do not start in what Windows makes of it.
fn plain(folder: &Path) -> PathBuf {
    let real = folder.canonicalize().unwrap_or_else(|_| folder.to_owned());
    match real.to_str().and_then(|it| it.strip_prefix(r"\\?\")) {
        Some(rest) => match rest.strip_prefix(r"UNC\") {
            Some(share) => format!(r"\\{share}").into(),
            None => rest.into(),
        },
        None => real,
    }
}

/// The servers of a session. Without them it still works.
fn servers(spec: &SessionSpec) -> Value {
    let own = spec.crucible.iter().map(|it| {
        let mut server = it.server();
        if !spec.note.is_empty() {
            server["env"][Crucible::NOTE] = spec.note.as_str().into();
        }
        (Crucible::NAME.to_owned(), server)
    });
    let servers = spec.servers.iter().map(set_up).chain(own).map(|(name, mut server)| {
        let far = server["url"].is_string();
        if let Some(server) = server.as_object_mut() {
            server.remove("type");
            server.insert("transport".into(), if far { "streamableHttp" } else { "stdio" }.into());
            server.insert("mode".into(), "optional".into());
        }
        (name, server)
    });
    Value::Object(servers.collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_usual_model_comes_first() {
        let listed = json!({ "models": [
            { "modelId": "muse-spark-1.3", "displayLabel": "muse-spark-1.3", "providerId": "meta",
              "isDefault": false, "variants": ["low", "high"] },
            { "modelId": "b", "displayLabel": "The B", "providerId": "meta", "isDefault": true,
              "variants": "unknown" },
            { "modelId": "c", "displayLabel": "C", "providerId": "other", "isDefault": false },
        ] });
        let models = models(&listed);
        let names: Vec<_> = models.iter().map(|it| (it.name.as_str(), it.efforts.len())).collect();
        assert_eq!(names, [("The B", 5), ("Muse Spark 1.3", 2)]);
    }

    #[test]
    fn a_folder_is_written_as_programs_know_it() {
        let folder = plain(&std::env::temp_dir());
        assert!(folder.is_dir() && !folder.to_string_lossy().starts_with(r"\\?"));
        assert_eq!(plain(Path::new("/not/there")), Path::new("/not/there"));
    }
}
