//! A program that speaks the protocol, as a provider.

use std::future::Future;
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use anyhow::{Context, Result};
use crucible_agent::history::History;
use crucible_agent::past::Past;
use crucible_agent::process::{self, MARK, Program, SharedAccount};
use crucible_agent::{Environment, Events, Keeper, Provider, Session, SessionSpec, Setup, SignIn};
use crucible_proto::{ACP, Account, AgentSessions, Capabilities, Mode, Model};
use serde_json::{Value, json};
use tokio::process::Command;

use crate::added::{More, know, located, terminal};
use crate::agent::Agent;
use crate::translate::{Translator, asking, hello, probe};

/// How long a program gets to answer a question about itself.
const PATIENCE: Duration = Duration::from_secs(20);
/// One that is not known may load much before it answers.
const LONG: Duration = Duration::from_secs(60);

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
    pub agent: fn(&'static Kind) -> Box<dyn Agent>,
    /// Looks at the login and the models. A problem means that it cannot be used.
    pub look: fn(&Look, &mut Account),
    /// Its own records of its conversations, which are where its environment says.
    pub history: Option<fn(&Environment) -> Option<History>>,
    /// For one the user added, which is only looked at by greeting it.
    pub more: Option<More>,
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
        wait(PATIENCE, async { command.output().await.ok() })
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
    fn greet(&self, kind: &'static Kind) -> Option<Value> {
        let command = self.command((kind.arguments)(Mode::Supervised));
        let agent = (kind.agent)(kind);
        wait(PATIENCE, async move {
            let mut child = process::spawn(command, kind.name).ok()?;
            let pid = child.id();
            let answer = hello(&mut child, &*agent, kind.name).await;
            process::end(&mut child, pid);
            answer
        })
    }

    /// The same, and what a session offers.
    fn probe(&self, kind: &'static Kind, more: &More) -> Option<(Value, Option<Vec<Model>>)> {
        let arguments: Vec<&str> = more.arguments.iter().map(String::as_str).collect();
        let command = self.command(&arguments);
        let agent = (kind.agent)(kind);
        wait(LONG, async move {
            let mut child = process::spawn(command, kind.name).ok()?;
            let pid = child.id();
            let heard = probe(&mut child, &*agent, kind.name).await;
            process::end(&mut child, pid);
            heard
        })
    }
}

/// Only for threads that may wait.
fn wait<T>(patience: Duration, answer: impl Future<Output = Option<T>>) -> Option<T> {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().ok()?;
    runtime.block_on(async { tokio::time::timeout(patience, answer).await.ok().flatten() })
}

/// The words behind its program, and what stands in its environment.
type Door = (Vec<String>, Environment);

#[derive(Clone)]
pub struct Speaker {
    kind: &'static Kind,
    program: Program,
    account: SharedAccount,
    /// How one that was added signs in by a command, once it said so.
    door: Arc<Mutex<Option<Door>>>,
    /// Whether it can be asked to forget its login.
    leaves: Arc<AtomicBool>,
}

/// One that was added, to be asked about its sessions.
struct Asked {
    kind: &'static Kind,
    more: &'static More,
    look: Look,
    leaves: bool,
}

impl Asked {
    fn ask(
        &self,
        root: &Path,
        question: impl FnOnce(&Value) -> Result<(&'static str, Value)>,
        hear: impl FnMut(&Value),
    ) -> Result<Value> {
        let arguments: Vec<&str> = self.more.arguments.iter().map(String::as_str).collect();
        let mut command = self.look.command(&arguments);
        command.current_dir(root);
        let agent = (self.kind.agent)(self.kind);
        let answer = async move {
            let mut child = process::spawn(command, self.kind.name)?;
            let pid = child.id();
            let answer = asking::ask(&mut child, &*agent, self.kind.name, question, hear).await;
            process::end(&mut child, pid);
            answer
        };
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
        let answer = runtime.block_on(async { tokio::time::timeout(LONG, answer).await });
        answer.with_context(|| format!("{} does not answer", self.kind.name))?
    }
}

impl Keeper for Asked {
    fn list(&self, root: &Path, after: Option<&str>) -> Result<AgentSessions> {
        let mut params = json!({ "cwd": root });
        if let Some(after) = after {
            params["cursor"] = after.into();
        }
        Ok(asking::listed(&self.ask(root, |_| Ok(("session/list", params)), |_| {})?))
    }

    fn tell(&self, root: &Path, session: &str) -> Result<Past> {
        let mut listener = asking::Listener::new(crucible_agent::now());
        let params = json!({ "sessionId": session, "cwd": root, "mcpServers": [] });
        let question = |abilities: &Value| match () {
            () if asking::repeats(abilities) => Ok(("session/load", params)),
            // Whether it still knows the session shows all the same.
            () => Ok(("session/resume", params)),
        };
        self.ask(root, question, |update| listener.hear(update))?;
        Ok(Past { native: Some(session.to_owned()), ..listener.end() })
    }

    fn forget(&self, root: &Path, session: &str) -> Result<()> {
        let params = json!({ "sessionId": session });
        self.ask(root, |_| Ok(("session/delete", params)), |_| {}).map(|_| ())
    }

    fn leaves(&self) -> bool {
        self.leaves
    }

    fn sign_out(&self) -> Result<()> {
        self.ask(&std::env::temp_dir(), |_| Ok(("logout", json!({}))), |_| {}).map(|_| ())
    }
}

impl Speaker {
    /// Looks for the program, and at it in the background.
    pub fn detect(kind: &'static Kind) -> Self {
        Self::of(kind, located(kind.program))
    }

    pub fn of(kind: &'static Kind, program: Option<PathBuf>) -> Self {
        let account = SharedAccount::new(undetected(kind, program.is_some()));
        let speaker = Self {
            kind,
            program: Program::new(program),
            account,
            door: Arc::default(),
            leaves: Arc::default(),
        };
        let it = speaker.clone();
        std::thread::spawn(move || it.look());
        speaker
    }

    fn look(&self) {
        let _turn = self.program.turn();
        let (variables, environment) = (self.kind.variables, self.program.environment());
        match self.program.path() {
            Some(program) => {
                let look = Look { program, variables, environment };
                match &self.kind.more {
                    Some(more) => self.meet(more, &look),
                    None => inspect(self.kind, &look, &self.account),
                }
            }
            None => self.account.gone(&missing(self.kind)),
        }
    }

    /// Looks at one of which nothing is known.
    fn meet(&self, more: &More, look: &Look) {
        let mut account = self.account.lock().clone();
        (account.missing, account.problem) = (false, None);
        match look.probe(self.kind, more) {
            Some((hello, models)) => {
                let mut agent = (self.kind.agent)(self.kind);
                agent.hears(&hello);
                let said = hello["agentInfo"]["version"].as_str().map(str::to_owned);
                account.version = more.version.clone().or(said);
                know(&mut account, &hello, models.as_deref(), &*agent);
                able(&mut account, &hello, &*agent);
                let (lists, forgets, leaves) = asking::able(&hello["agentCapabilities"]);
                (account.capabilities.lists, account.capabilities.forgets) = (lists, forgets);
                self.leaves.store(leaves, Ordering::Relaxed);
                let door = terminal(self.kind, &hello);
                account.signs_in = door.is_some();
                *self.door() = door;
            }
            None => account.problem = Some(format!("{} does not answer", self.kind.name)),
        }
        *self.account.lock() = account;
    }

    fn door(&self) -> MutexGuard<'_, Option<Door>> {
        self.door.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Takes from its greeting what it can.
fn able(account: &mut Account, hello: &Value, agent: &dyn Agent) {
    let able = &hello["agentCapabilities"];
    account.capabilities.steer = agent.steering(hello).is_some();
    account.capabilities.fork = agent.fork(hello, "").is_some();
    account.capabilities.resume =
        able["loadSession"] == true || !able["sessionCapabilities"]["resume"].is_null();
    let blind = able["promptCapabilities"]["image"] != true && !agent.sees();
    account.models.iter_mut().for_each(|it| it.blind = blind);
}

fn inspect(kind: &'static Kind, look: &Look, shared: &SharedAccount) {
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
                let mut agent = (kind.agent)(kind);
                agent.hears(&hello);
                account.models = agent.models().unwrap_or(account.models);
                able(&mut account, &hello, &*agent);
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

    fn recall(&self, models: Vec<Model>) {
        self.account.recall(models);
    }

    fn set_up(&self, setup: Setup) {
        self.program.set_up(setup);
    }

    fn check(&self) {
        self.program.look(|| located(self.kind.program));
        self.look();
    }

    fn history(&self) -> Option<History> {
        self.kind.history?(&self.program.environment())
    }

    fn sign_in(&self) -> Option<SignIn> {
        if self.kind.more.is_some() {
            let (arguments, more) = self.door().clone()?;
            let own = self.kind.variables.iter().map(|(name, value)| (name.into(), value.into()));
            let environment = own.chain(self.program.environment()).chain(more).collect();
            return Some(SignIn { program: self.program.path()?, arguments, environment });
        }
        let arguments = self.kind.sign_in.iter().map(|it| (*it).to_owned()).collect();
        Some(SignIn { program: self.program.path()?, arguments, environment: self.program.environment() })
    }

    fn sign_out(&self) -> Option<SignIn> {
        let arguments: Vec<_> = self.kind.sign_out.iter().map(|it| (*it).to_owned()).collect();
        let program = self.program.path().filter(|_| !arguments.is_empty())?;
        Some(SignIn { program, arguments, environment: self.program.environment() })
    }

    fn keeper(&self) -> Option<Box<dyn Keeper>> {
        let more = self.kind.more.as_ref()?;
        let (variables, environment) = (self.kind.variables, self.program.environment());
        let look = Look { program: self.program.path()?, variables, environment };
        Some(Box::new(Asked { kind: self.kind, more, look, leaves: self.leaves.load(Ordering::Relaxed) }))
    }

    fn open(&self, spec: &SessionSpec, events: Events) -> Result<Box<dyn Session>> {
        let name = self.kind.name;
        let program = self.program.path().with_context(|| missing(self.kind))?;
        let mut command = Command::new(program);
        command.args((self.kind.arguments)(spec.mode));
        command.args(self.kind.more.iter().flat_map(|it| &it.arguments)).args(self.program.arguments());
        command.current_dir(&spec.workdir).envs(self.kind.variables.iter().copied());
        command.envs(self.program.environment()).env(MARK, &spec.thread);
        let translator = Translator::new((self.kind.agent)(self.kind), spec.clone());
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
        provider: if kind.more.is_some() { ACP } else { kind.id }.into(),
        own: kind.more.is_some(),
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
