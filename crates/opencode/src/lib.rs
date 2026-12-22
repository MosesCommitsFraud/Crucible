//! OpenCode as a provider. Version 2 is driven over the HTTP server that `opencode serve` starts, one for each
//! session. Version 1 speaks the Agent Client Protocol. It keeps its own logins and settings.

mod first;
mod http;
mod local;
mod parts;
mod question;
mod rights;
mod server;
mod talk;

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, Result};
use crucible_acp::Translator;
use crucible_agent::process::{self, MARK, Program, SharedAccount, ask, start};
use crucible_agent::question::{Answering, Question};
use crucible_agent::{Events, Provider, Session, SessionSpec};
use crucible_proto::{Account, Capabilities, Mode, Model};
use tokio::process::Command;

pub use local::llama_from;

/// How often the models are asked for. They are still being looked up right after the start.
const TRIES: u32 = 20;
const PAUSE: Duration = Duration::from_millis(500);

pub struct OpenCode {
    program: Program,
    account: SharedAccount,
}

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

    /// Version 1 would leave a conversation behind.
    fn question(&self, question: Question) -> Option<Answering> {
        let program = self.program.path().filter(|_| self.account.lock().capabilities.writes)?;
        Some(Box::pin(async move {
            let mut environment = Vec::new();
            offer_local(&mut environment);
            question::answer(&program, environment, &question).await
        }))
    }

    fn open(&self, spec: &SessionSpec, events: Events) -> Result<Box<dyn Session>> {
        let program = self.program.path().context("OpenCode is not installed")?;
        // A session may open before the first look is over.
        let known = self.account.lock().version.clone();
        let version = known.or_else(|| version(&program)).context("OpenCode does not start")?;
        let mut environment = if first(&version) { rights::environment(spec.mode) } else { Vec::new() };
        offer_local(&mut environment);
        environment.push((MARK, spec.thread.clone()));
        if !first(&version) {
            return server::open(&program, environment, spec.clone(), events, self.account.clone());
        }
        let mut command = Command::new(program);
        command.arg("acp").current_dir(&spec.workdir).envs(environment);
        let translator = Translator::new(Box::new(first::First), spec.clone());
        start(command, "OpenCode", translator, events, self.account.clone())
    }
}

/// Offers the models that run on this computer.
fn offer_local(environment: &mut Vec<(&'static str, String)>) {
    let (address, models) = local::models();
    local::add(environment, local::PROVIDER, local::provider(&address, &models));
    local::add(environment, local::LLAMA, local::llama_provider(local::llama()));
}

fn version(program: &Path) -> Option<String> {
    ask(program, &["--version"], &None)?.split_whitespace().last().map(|it| it.trim_start_matches('v').into())
}

/// Whether this version still has the old server.
fn first(version: &str) -> bool {
    matches!(version.split('.').next(), Some("0" | "1"))
}

/// Nothing here opens a project.
fn inspect(program: &Path, account: &SharedAccount) {
    let Some(version) = version(program) else {
        let mut account = account.lock();
        account.missing = false;
        account.problem = Some("OpenCode does not start".into());
        return;
    };
    let first = first(&version);
    {
        // It can be used while the models are looked up, which takes longer.
        let mut account = account.lock();
        account.missing = false;
        account.version = Some(version);
        account.capabilities.steer = !first;
        account.capabilities.fork = !first;
        account.capabilities.writes = !first;
    }
    let models = if first { Ok(printed(program)) } else { served(program) };
    let mut account = account.lock();
    match models {
        Ok(models) => {
            account.problem = models.is_empty().then(|| "OpenCode has no model to use".into());
            // A session of version 1 that was faster knows better names.
            if !first || account.models.is_empty() {
                account.models = models;
            }
        }
        Err(error) => account.problem = Some(format!("{error:#}")),
    }
}

/// The models that version 1 prints.
fn printed(program: &Path) -> Vec<Model> {
    let printed = ask(program, &["models"], &None).unwrap_or_default();
    let names = printed.lines().map(str::trim).filter(|it| it.contains('/') && !it.contains(' '));
    let mut models: Vec<Model> = names.map(|it| Model::new(it, it)).collect();
    // Those of Ollama come with every session, as a provider of their own.
    let (_, local) = local::models();
    models.extend(
        local.iter().map(|it| Model::new(format!("{}/{it}", local::PROVIDER), format!("{it} (Ollama)"))),
    );
    models
}

/// The models that a server of version 2 has.
fn served(program: &Path) -> Result<Vec<Model>> {
    let mut environment = Vec::new();
    offer_local(&mut environment);
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    runtime.block_on(server::with(program, environment, async |place| {
        let ask = |path: &str| http::Ask { method: "GET", path: path.into(), ..http::Ask::default() };
        for _ in 0..TRIES {
            let models = place.ask(&ask("/api/model")).await.map_err(anyhow::Error::msg)?;
            let mut models: Vec<Model> = parts::models(&models).into_iter().map(|(it, _)| it).collect();
            if !models.is_empty() {
                let default = place.ask(&ask("/api/model/default")).await.unwrap_or_default();
                parts::default_first(&mut models, &default);
                return Ok(models);
            }
            tokio::time::sleep(PAUSE).await;
        }
        Ok(Vec::new())
    }))?
}

fn undetected(installed: bool) -> Account {
    Account {
        id: "opencode".into(),
        name: "OpenCode".into(),
        version: None,
        provider: "opencode".into(),
        own: false,
        signs_in: false,
        only: false,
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
            writes: false,
        },
        models: Vec::new(),
        limits: Vec::new(),
        limits_at: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_first_versions_speak_the_old_protocol() {
        assert!(first("1.19.6") && first("0.9.0"));
        assert!(!first("2.6.6") && !first("10.0.0"));
    }
}
