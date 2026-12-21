//! OpenCode as a provider, over the [Agent Client Protocol](https://agentclientprotocol.com). Each session
//! is one `opencode acp` process; it keeps its own logins and settings.

mod local;
mod rights;
mod tools;
mod translate;

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use crucible_agent::process::{self, MARK, Program, SharedAccount, ask, start};
use crucible_agent::{Events, Provider, Session, SessionSpec};
use crucible_proto::{Account, Capabilities, Mode, Model};
use tokio::process::Command;

use translate::Translator;

pub struct OpenCode {
    program: Program,
    account: SharedAccount,
}

pub use local::llama_from;

pub fn find() -> Option<PathBuf> {
    process::find("opencode")
}

impl OpenCode {
    /// Takes the installed program and looks at its version and models in the background.
    pub fn detect(program: Option<PathBuf>) -> Self {
        let account = SharedAccount::new(undetected(program.is_some()));
        if let Some(program) = program.clone() {
            let account = account.clone();
            std::thread::spawn(move || inspect(&program, &account));
        }
        Self { program: Program::new(program), account }
    }
}

impl Provider for OpenCode {
    fn account(&self) -> Account {
        self.account.lock().clone()
    }

    fn check(&self) {
        self.program.look(find);
        if let Some(program) = self.program.path() {
            inspect(&program, &self.account);
        }
    }

    fn open(&self, spec: &SessionSpec, events: Events) -> Result<Box<dyn Session>> {
        let program = self.program.path().context("OpenCode is not installed")?;
        let mut command = Command::new(program);
        // The folder comes as where it runs and with the session: OpenCode 2 knows no `--cwd` any more.
        command.arg("acp").current_dir(&spec.workdir);
        let mut environment = rights::environment(spec.mode);
        let (address, models) = local::models();
        local::add(&mut environment, local::PROVIDER, local::provider(&address, &models));
        local::add(&mut environment, local::LLAMA, local::llama_provider(local::llama()));
        command.envs(environment).env(MARK, &spec.thread);
        start(command, "OpenCode", Translator::new(spec.clone()), events, self.account.clone())
    }
}

/// Nothing here opens a project.
fn inspect(program: &Path, account: &SharedAccount) {
    let Some(version) = ask(program, &["--version"], &None) else {
        let mut account = account.lock();
        account.missing = false;
        account.problem = Some("OpenCode does not start".into());
        return;
    };
    let mut models: Vec<Model> = ask(program, &["models"], &None)
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|it| it.contains('/') && !it.contains(' '))
        .map(|it| Model::new(it, it))
        .collect();
    // Those of Ollama come with every session, as a provider of their own.
    let (_, local) = local::models();
    models.extend(
        local.iter().map(|it| Model::new(format!("{}/{it}", local::PROVIDER), format!("{it} (Ollama)"))),
    );
    let mut account = account.lock();
    account.missing = false;
    account.version = version.split_whitespace().last().map(str::to_owned);
    account.problem = models.is_empty().then(|| "OpenCode has no model to use".into());
    // A session that was faster knows better names.
    if account.models.is_empty() {
        account.models = models;
    }
}

fn undetected(installed: bool) -> Account {
    Account {
        id: "opencode".into(),
        name: "OpenCode".into(),
        version: None,
        provider: "opencode".into(),
        own: false,
        signs_in: false,
        missing: !installed,
        unchecked: None,
        who: None,
        same_as: None,
        problem: (!installed).then(|| "OpenCode is not installed".into()),
        capabilities: Capabilities {
            steer: false,
            fork: false,
            resume: true,
            modes: vec![Mode::ReadOnly, Mode::Supervised, Mode::AcceptEdits, Mode::Full],
            efforts: Vec::new(),
        },
        models: Vec::new(),
        limits: Vec::new(),
        limits_at: None,
    }
}
