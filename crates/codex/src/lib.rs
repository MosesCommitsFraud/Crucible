//! Codex as a provider. Each session is one `codex app-server` process with one thread; it keeps its own
//! login, settings and limits.

mod install;
mod items;
mod protocol;
mod translate;

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result};
use crucible_agent::process::{MARK, SharedAccount, start};
use crucible_agent::{Environment, Events, Login, Provider, Session, SessionSpec, SignIn};
use crucible_proto::{Account, Capabilities, Mode};
use tokio::process::Command;

pub use install::find;
use translate::Translator;

/// Names the folder with the settings, the login and the conversations.
const FOLDER: &str = "CODEX_HOME";

pub struct Codex {
    program: Option<PathBuf>,
    login: Option<Login>,
    account: SharedAccount,
}

impl Codex {
    /// Takes the installed program and looks at its version, login and models in the background.
    pub fn detect(program: Option<PathBuf>) -> Self {
        let codex = Self::new(program, None);
        codex.check_later();
        codex
    }

    fn new(program: Option<PathBuf>, login: Option<Login>) -> Self {
        let account = undetected(program.is_some());
        let account = SharedAccount::new(match &login {
            Some(login) => Account { id: login.id.clone(), name: login.name.clone(), own: true, ..account },
            None => account,
        });
        Self { program, login, account }
    }

    fn environment(&self) -> Environment {
        self.login.as_ref().map(|it| (FOLDER, it.folder.clone()))
    }

    fn check_later(&self) {
        std::thread::spawn(self.look());
    }

    fn look(&self) -> impl FnOnce() + Send + use<> {
        let (program, environment, account) =
            (self.program.clone(), self.environment(), self.account.clone());
        move || {
            let Some(program) = program else { return };
            let found = install::inspect(&program, &environment);
            let mut account = account.lock();
            account.version = found.version;
            account.problem = found.problem;
            if !found.models.is_empty() {
                account.models = found.models;
            }
            if !found.efforts.is_empty() {
                account.capabilities.efforts = found.efforts;
            }
        }
    }
}

impl Provider for Codex {
    fn account(&self) -> Account {
        self.account.lock().clone()
    }

    fn check(&self) {
        self.look()();
    }

    fn sign_in(&self) -> Option<SignIn> {
        let arguments = vec!["login".to_owned()];
        Some(SignIn { program: self.program.clone()?, arguments, environment: self.environment() })
    }

    fn another(&self, login: Login) -> Option<Arc<dyn Provider>> {
        let codex = Self::new(self.program.clone(), Some(login));
        codex.check_later();
        Some(Arc::new(codex))
    }

    fn open(&self, spec: &SessionSpec, events: Events) -> Result<Box<dyn Session>> {
        let program = self.program.as_deref().context("Codex is not installed")?;
        let mut command = Command::new(program);
        command.arg("app-server").current_dir(&spec.workdir).envs(self.environment());
        command.env(MARK, &spec.thread);
        start(command, "Codex", Translator::new(spec.clone()), events, self.account.clone())
    }
}

fn undetected(installed: bool) -> Account {
    Account {
        id: "codex".into(),
        name: "Codex".into(),
        version: None,
        provider: "codex".into(),
        own: false,
        signs_in: installed,
        unchecked: None,
        problem: (!installed).then(|| "Codex is not installed".into()),
        capabilities: Capabilities {
            steer: true,
            resume: true,
            modes: vec![Mode::ReadOnly, Mode::Supervised, Mode::AcceptEdits, Mode::Automatic, Mode::Full],
            efforts: ["low", "medium", "high"].map(str::to_owned).to_vec(),
        },
        models: Vec::new(),
    }
}
