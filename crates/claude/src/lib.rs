//! Claude Code as a provider. Each session is one `claude -p` process that speaks stream-json in both
//! directions; it keeps its own login, settings and limits.

mod install;
mod process;
mod protocol;
mod todos;
mod tools;
mod translate;

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result};
use crucible_agent::process::{MARK, SharedAccount, start};
use crucible_agent::{Environment, Events, Login, Provider, Session, SessionSpec, SignIn};
use crucible_proto::{Account, Capabilities, Mode, Model};

pub use install::find;
use translate::Translator;

/// Names the folder with the settings, the login and the conversations.
const FOLDER: &str = "CLAUDE_CONFIG_DIR";

pub struct Claude {
    program: Option<PathBuf>,
    login: Option<Login>,
    account: SharedAccount,
}

impl Claude {
    /// Takes the installed program and looks at its version and login in the background.
    pub fn detect(program: Option<PathBuf>) -> Self {
        let claude = Self::new(program, None);
        claude.check_later();
        claude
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
        }
    }
}

impl Provider for Claude {
    fn account(&self) -> Account {
        self.account.lock().clone()
    }

    fn check(&self) {
        self.look()();
    }

    fn sign_in(&self) -> Option<SignIn> {
        let arguments = ["auth", "login"].map(str::to_owned).to_vec();
        Some(SignIn { program: self.program.clone()?, arguments, environment: self.environment() })
    }

    fn another(&self, login: Login) -> Option<Arc<dyn Provider>> {
        let claude = Self::new(self.program.clone(), Some(login));
        claude.check_later();
        Some(Arc::new(claude))
    }

    fn open(&self, spec: &SessionSpec, events: Events) -> Result<Box<dyn Session>> {
        let program = self.program.as_deref().context("Claude Code is not installed")?;
        let translator = Translator::new(spec.workdir.clone());
        let mut command = process::command(program, spec);
        command.envs(self.environment()).env(MARK, &spec.thread);
        start(command, "Claude Code", translator, events, self.account.clone())
    }
}

fn undetected(installed: bool) -> Account {
    Account {
        id: "claude".into(),
        name: "Claude Code".into(),
        version: None,
        provider: "claude".into(),
        own: false,
        signs_in: installed,
        unchecked: None,
        problem: (!installed).then(|| "Claude Code is not installed".into()),
        capabilities: Capabilities {
            steer: true,
            resume: true,
            modes: vec![Mode::ReadOnly, Mode::Supervised, Mode::AcceptEdits, Mode::Automatic, Mode::Full],
            efforts: ["low", "medium", "high", "xhigh", "max"].map(str::to_owned).to_vec(),
        },
        // Aliases every version knows, until a session has reported the real list.
        models: vec![
            Model::new("opus", "Opus"),
            Model::new("sonnet", "Sonnet"),
            Model::new("haiku", "Haiku"),
        ],
    }
}
