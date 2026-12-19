//! Claude Code as a provider. Each session is one `claude -p` process that speaks stream-json in both
//! directions; it keeps its own login, settings and limits.

mod install;
mod process;
mod protocol;
mod tools;
mod translate;

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use anyhow::{Context, Result};
use crucible_agent::{Events, Provider, Session, SessionSpec};
use crucible_proto::{Account, Capabilities, Mode, Model};

pub use install::find;

/// Shared with the sessions: a running one reports the models of this login.
type Shared = Arc<Mutex<Account>>;

pub struct Claude {
    program: Option<PathBuf>,
    account: Shared,
}

impl Claude {
    /// Takes the installed program and looks at its version and login in the background.
    pub fn detect(program: Option<PathBuf>) -> Self {
        let account = Arc::new(Mutex::new(undetected(program.is_some())));
        if let Some(program) = program.clone() {
            let account = account.clone();
            std::thread::spawn(move || {
                let found = install::inspect(&program);
                let mut account = lock(&account);
                account.version = found.version;
                account.problem = found.problem;
            });
        }
        Self { program, account }
    }
}

impl Provider for Claude {
    fn account(&self) -> Account {
        lock(&self.account).clone()
    }

    fn open(&self, spec: &SessionSpec, events: Events) -> Result<Box<dyn Session>> {
        let program = self.program.as_deref().context("Claude Code is not installed")?;
        Ok(Box::new(process::start(program, spec, events, self.account.clone())?))
    }
}

fn lock(account: &Shared) -> MutexGuard<'_, Account> {
    account.lock().unwrap_or_else(PoisonError::into_inner)
}

fn undetected(installed: bool) -> Account {
    let model = |id: &str, name: &str| Model { id: id.into(), name: name.into() };
    Account {
        id: "claude".into(),
        name: "Claude Code".into(),
        version: None,
        problem: (!installed).then(|| "Claude Code is not installed".into()),
        capabilities: Capabilities {
            steer: true,
            resume: true,
            modes: vec![Mode::ReadOnly, Mode::Supervised, Mode::AcceptEdits, Mode::Automatic, Mode::Full],
            efforts: ["low", "medium", "high", "xhigh", "max"].map(str::to_owned).to_vec(),
        },
        // Aliases every version knows, until a session has reported the real list.
        models: vec![model("opus", "Opus"), model("sonnet", "Sonnet"), model("haiku", "Haiku")],
    }
}
