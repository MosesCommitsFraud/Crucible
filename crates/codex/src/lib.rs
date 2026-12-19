//! Codex as a provider. Each session is one `codex app-server` process with one thread; it keeps its own
//! login, settings and limits.

mod install;
mod items;
mod protocol;
mod translate;

use std::path::PathBuf;

use anyhow::{Context, Result};
use crucible_agent::process::{SharedAccount, start};
use crucible_agent::{Events, Provider, Session, SessionSpec};
use crucible_proto::{Account, Capabilities, Mode};
use tokio::process::Command;

pub use install::find;
use translate::Translator;

pub struct Codex {
    program: Option<PathBuf>,
    account: SharedAccount,
}

impl Codex {
    /// Takes the installed program and looks at its version, login and models in the background.
    pub fn detect(program: Option<PathBuf>) -> Self {
        let account = SharedAccount::new(undetected(program.is_some()));
        if let Some(program) = program.clone() {
            let account = account.clone();
            std::thread::spawn(move || {
                let found = install::inspect(&program);
                let mut account = account.lock();
                account.version = found.version;
                account.problem = found.problem;
                if !found.models.is_empty() {
                    account.models = found.models;
                }
                if !found.efforts.is_empty() {
                    account.capabilities.efforts = found.efforts;
                }
            });
        }
        Self { program, account }
    }
}

impl Provider for Codex {
    fn account(&self) -> Account {
        self.account.lock().clone()
    }

    fn open(&self, spec: &SessionSpec, events: Events) -> Result<Box<dyn Session>> {
        let program = self.program.as_deref().context("Codex is not installed")?;
        let mut command = Command::new(program);
        command.arg("app-server").current_dir(&spec.workdir);
        start(command, "Codex", Translator::new(spec.clone()), events, self.account.clone())
    }
}

fn undetected(installed: bool) -> Account {
    Account {
        id: "codex".into(),
        name: "Codex".into(),
        version: None,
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
