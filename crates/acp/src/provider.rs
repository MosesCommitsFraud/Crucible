//! A program that speaks the protocol, as a provider.

use std::future::Future;
use std::path::PathBuf;
use std::process::{Output, Stdio};
use std::time::Duration;

use anyhow::{Context, Result};
use crucible_agent::process::{self, MARK, Program, SharedAccount};
use crucible_agent::{Environment, Events, Provider, Session, SessionSpec, Setup, SignIn};
use crucible_proto::{Account, Capabilities, Mode};
use serde_json::Value;
use tokio::process::Command;

use crate::agent::Agent;
use crate::translate::{Translator, hello};

/// How long a program gets to answer a question about itself.
const PATIENCE: Duration = Duration::from_secs(20);

/// What is known of a program before it is looked at.
pub struct Kind {
    pub id: &'static str,
    pub name: &'static str,
    pub program: &'static str,
    /// Make it speak the protocol.
    pub arguments: fn(Mode) -> &'static [&'static str],
    /// What it finds in its environment besides the user's own.
    pub variables: &'static [(&'static str, &'static str)],
    pub modes: &'static [Mode],
    pub sign_in: &'static [&'static str],
    /// Empty where it is not known how.
    pub sign_out: &'static [&'static str],
    pub agent: fn() -> Box<dyn Agent>,
    /// Looks at the login and the models. A problem means that it cannot be used.
    pub look: fn(&Look, &mut Account),
}

/// A program that is asked about itself.
pub struct Look {
    program: PathBuf,
    variables: &'static [(&'static str, &'static str)],
    environment: Environment,
}

impl Look {
    /// What it prints, whether it succeeds or not.
    pub fn ask(&self, arguments: &[&str], variables: &[(&str, &str)]) -> Option<String> {
        let text = String::from_utf8(self.run(arguments, variables)?.stdout).ok()?;
        (!text.trim().is_empty()).then_some(text)
    }

    /// What it prints, with what it says beside that. Nothing if it fails.
    pub fn all(&self, arguments: &[&str]) -> Option<String> {
        let output = self.run(arguments, &[]).filter(|it| it.status.success())?;
        let texts = [&output.stdout, &output.stderr].map(|it| String::from_utf8_lossy(it));
        Some(texts.join("\n"))
    }

    fn run(&self, arguments: &[&str], variables: &[(&str, &str)]) -> Option<Output> {
        let mut command = self.command(arguments);
        command.envs(variables.iter().copied()).stdin(Stdio::null());
        wait(async { command.output().await.ok() })
    }

    pub fn json(&self, arguments: &[&str], variables: &[(&str, &str)]) -> Option<Value> {
        let said = self.ask(arguments, variables)?;
        // Some add a line for people below.
        let first = said.trim_start().lines().next()?;
        serde_json::from_str(&said).or_else(|_| serde_json::from_str(first)).ok()
    }

    fn command(&self, arguments: &[&str]) -> Command {
        let mut command = std::process::Command::new(&self.program);
        process::quiet(&mut command);
        let mut command = Command::from(command);
        command.args(arguments).current_dir(std::env::temp_dir()).kill_on_drop(true);
        command.envs(self.variables.iter().copied()).envs(self.environment.clone());
        command
    }

    /// What it says about itself when it is greeted. That opens no session.
    fn greet(&self, kind: &Kind) -> Option<Value> {
        let command = self.command((kind.arguments)(Mode::Supervised));
        let agent = (kind.agent)();
        wait(async move {
            let mut child = process::spawn(command, kind.name).ok()?;
            let pid = child.id();
            let answer = hello(&mut child, &*agent, kind.name).await;
            process::end(&mut child, pid);
            answer
        })
    }
}

/// Only for threads that may wait.
fn wait<T>(answer: impl Future<Output = Option<T>>) -> Option<T> {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().ok()?;
    runtime.block_on(async { tokio::time::timeout(PATIENCE, answer).await.ok().flatten() })
}

#[derive(Clone)]
pub struct Speaker {
    kind: &'static Kind,
    program: Program,
    account: SharedAccount,
}

impl Speaker {
    /// Looks for the program, and at it in the background.
    pub fn detect(kind: &'static Kind) -> Self {
        Self::of(kind, process::find(kind.program))
    }

    pub fn of(kind: &'static Kind, program: Option<PathBuf>) -> Self {
        let account = SharedAccount::new(undetected(kind, program.is_some()));
        let speaker = Self { kind, program: Program::new(program), account };
        let it = speaker.clone();
        std::thread::spawn(move || it.look());
        speaker
    }

    fn look(&self) {
        let _turn = self.program.turn();
        let (variables, environment) = (self.kind.variables, self.program.environment());
        match self.program.path() {
            Some(program) => {
                inspect(self.kind, &Look { program, variables, environment }, &self.account);
            }
            None => self.account.gone(&missing(self.kind)),
        }
    }
}

fn inspect(kind: &Kind, look: &Look, shared: &SharedAccount) {
    let mut account = shared.lock().clone();
    account.missing = false;
    account.signs_in = true;
    let version = look.ask(&["--version"], &[]);
    account.version = version.as_deref().and_then(number);
    account.problem = version.is_none().then(|| format!("{} does not start", kind.name));
    if version.is_some() {
        (kind.look)(look, &mut account);
    }
    // One that is not signed in may not even answer.
    if account.problem.is_none() {
        match look.greet(kind) {
            Some(hello) => {
                let mut agent = (kind.agent)();
                agent.hears(&hello);
                let able = &hello["agentCapabilities"];
                account.capabilities.steer = agent.steering(&hello).is_some();
                account.capabilities.fork = agent.fork(&hello, "").is_some();
                account.capabilities.resume =
                    able["loadSession"] == true || !able["sessionCapabilities"]["resume"].is_null();
                account.models = agent.models().unwrap_or(account.models);
                let blind = able["promptCapabilities"]["image"] != true && !agent.sees();
                account.models.iter_mut().for_each(|it| it.blind = blind);
            }
            None => account.problem = Some(format!("{} does not answer", kind.name)),
        }
    }
    *shared.lock() = account;
}

/// The first word that looks like a version.
fn number(said: &str) -> Option<String> {
    let words = said.split_whitespace().map(|it| it.trim_start_matches('v'));
    words
        .into_iter()
        .find(|it| it.starts_with(|it: char| it.is_ascii_digit()) && it.contains('.'))
        .map(str::to_owned)
}

impl Provider for Speaker {
    fn account(&self) -> Account {
        self.account.lock().clone()
    }

    fn set_up(&self, setup: Setup) {
        self.program.set_up(setup);
    }

    fn check(&self) {
        self.program.look(|| process::find(self.kind.program));
        self.look();
    }

    fn sign_in(&self) -> Option<SignIn> {
        let arguments = self.kind.sign_in.iter().map(|it| (*it).to_owned()).collect();
        Some(SignIn { program: self.program.path()?, arguments, environment: self.program.environment() })
    }

    fn sign_out(&self) -> Option<SignIn> {
        let arguments: Vec<_> = self.kind.sign_out.iter().map(|it| (*it).to_owned()).collect();
        let program = self.program.path().filter(|_| !arguments.is_empty())?;
        Some(SignIn { program, arguments, environment: self.program.environment() })
    }

    fn open(&self, spec: &SessionSpec, events: Events) -> Result<Box<dyn Session>> {
        let name = self.kind.name;
        let program = self.program.path().with_context(|| missing(self.kind))?;
        let mut command = Command::new(program);
        command.args((self.kind.arguments)(spec.mode)).args(self.program.arguments());
        command.current_dir(&spec.workdir).envs(self.kind.variables.iter().copied());
        command.envs(self.program.environment()).env(MARK, &spec.thread);
        let translator = Translator::new((self.kind.agent)(), spec.clone());
        process::start(command, name, translator, events, self.account.clone())
    }
}

fn missing(kind: &Kind) -> String {
    format!("{} is not installed", kind.name)
}

fn undetected(kind: &Kind, installed: bool) -> Account {
    Account {
        id: kind.id.into(),
        name: kind.name.into(),
        provider: kind.id.into(),
        signs_in: installed,
        only: true,
        missing: !installed,
        problem: (!installed).then(|| missing(kind)),
        capabilities: Capabilities { resume: true, modes: kind.modes.to_vec(), ..Capabilities::default() },
        ..Account::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_found_among_other_words() {
        assert_eq!(number("kiro-cli 2.33.1\n").as_deref(), Some("2.33.1"));
        assert_eq!(number("fx v0.0.18 (abc)").as_deref(), Some("0.0.18"));
        assert_eq!(number("unknown"), None);
    }
}
