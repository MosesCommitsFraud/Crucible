//! Codex as a provider. Each session is one `codex app-server` process with one thread; it keeps its own
//! login, settings and limits.

mod goal;
mod history;
mod install;
mod items;
mod past;
mod protocol;
mod question;
mod shadow;
mod translate;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use anyhow::{Context, Result};
use crucible_agent::history::History;
use crucible_agent::process::{MARK, Program, SharedAccount, start};
use crucible_agent::question::{Answering, Question};
use crucible_agent::{Environment, Events, Login, Provider, Session, SessionSpec, Setup, SignIn, skills};
use crucible_proto::{Account, Capabilities, CommandId, LimitReset, Mode, Model, Skill, SkillSource};
use tokio::process::Command;

pub use install::find;
use translate::Translator;

const MISSING: &str = "Codex is not installed";
/// Names the folder with the settings, the login and the conversations.
const FOLDER: &str = "CODEX_HOME";

#[derive(Clone)]
pub struct Codex {
    program: Program,
    login: Option<Login>,
    account: SharedAccount,
    /// What the use of a credit is known by, until it is known what came of it. So trying again uses up no other.
    /// Held meanwhile, so that there is one at a time.
    credit: Arc<Mutex<Option<String>>>,
}

impl Codex {
    /// Takes the installed program and looks at its version, login and models in the background.
    pub fn detect(program: Option<PathBuf>) -> Self {
        let codex = Self::new(Program::new(program), None);
        codex.check_later();
        codex
    }

    fn new(program: Program, login: Option<Login>) -> Self {
        let account = undetected(program.path().is_some());
        let account = SharedAccount::new(match &login {
            Some(login) => Account { id: login.id.clone(), name: login.name.clone(), own: true, ..account },
            None => account,
        });
        Self { program, login, account, credit: Arc::default() }
    }

    fn environment(&self) -> Environment {
        let mut environment = self.program.environment();
        // Last, so that nothing else takes an account to the login of another.
        environment.extend(self.own_folder().map(|it| (FOLDER.into(), it.into())));
        environment
    }

    /// If it is not where the program has it by itself.
    fn own_folder(&self) -> Option<PathBuf> {
        let folder = || self.login.as_ref().map(|it| it.folder.clone()).or_else(|| self.program.home());
        self.program.shadow().or_else(folder)
    }

    /// Where its settings and conversations are.
    fn folder(&self) -> Option<PathBuf> {
        self.own_folder().or_else(usual)
    }

    /// Lays out the folder that shares all but the login with another one, if the user wants that.
    fn lay_out(&self) -> Result<()> {
        let Some(own) = self.program.shadow() else { return Ok(()) };
        let shared = self.program.home().or_else(usual).context("there is no home folder")?;
        shadow::lay_out(&shared, &own)
    }

    fn check_later(&self) {
        let it = self.clone();
        std::thread::spawn(move || it.look());
    }

    fn look(&self) {
        let _turn = self.program.turn();
        let Some(program) = self.program.path() else { return self.account.gone(MISSING) };
        if let Err(error) = self.lay_out() {
            let mut account = self.account.lock();
            account.missing = false;
            account.problem = Some(format!("{error:#}"));
            return;
        }
        let found = install::inspect(&program, &self.environment());
        let mut account = self.account.lock();
        account.signs_in = true;
        account.missing = false;
        account.version = found.version;
        account.problem = found.problem;
        account.who = found.who;
        account.plan = found.plan;
        account.email = found.email;
        if !found.models.is_empty() {
            account.models = found.models;
        }
        if !found.efforts.is_empty() {
            account.capabilities.efforts = found.efforts;
        }
        if !found.limits.is_empty() {
            account.limits = found.limits;
            account.limits_at = Some(crucible_agent::now());
        }
        account.resets = found.resets;
    }
}

/// Codex may need a moment until it tells the new limits.
const LOOKS: [u64; 4] = [0, 1, 2, 4];

impl Codex {
    fn use_credit(&self, program: &Path) -> Result<LimitReset> {
        let mut credit = self.credit.lock().unwrap_or_else(PoisonError::into_inner);
        let key = credit.get_or_insert_with(|| CommandId::new().to_string()).clone();
        let outcome = install::reset(program, &self.environment(), &key);
        let outcome = outcome.context("Codex could not use the reset credit")?;
        *credit = None;
        Ok(outcome)
    }
}

impl Provider for Codex {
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
        self.look();
    }

    /// The app server says it when asked, together with what it says at the start anyway.
    fn check_limits(&self) {
        if !self.account.lock().missing {
            self.look();
        }
    }

    fn reset_limits(&self) -> Option<Result<LimitReset>> {
        let program = self.program.path()?;
        let outcome = match self.use_credit(&program) {
            Ok(outcome) => outcome,
            error => return Some(error),
        };
        let before = self.account.lock().limits_at;
        for wait in LOOKS {
            std::thread::sleep(Duration::from_secs(wait));
            self.look();
            if outcome != LimitReset::Done || self.account.lock().limits_at != before {
                return Some(Ok(outcome));
            }
        }
        Some(Ok(LimitReset::Unconfirmed))
    }

    fn sign_in(&self) -> Option<SignIn> {
        let arguments = vec!["login".to_owned()];
        Some(SignIn { program: self.program.path()?, arguments, environment: self.environment() })
    }

    /// Usually the browser comes back to a server that the program opens on its own computer. With this it shows a code.
    fn sign_in_from_afar(&self) -> Option<SignIn> {
        let mut how = self.sign_in()?;
        how.arguments.push("--device-auth".to_owned());
        Some(how)
    }

    fn sign_out(&self) -> Option<SignIn> {
        let arguments = vec!["logout".to_owned()];
        Some(SignIn { program: self.program.path()?, arguments, environment: self.environment() })
    }

    fn server_sign_in(&self, server: &str) -> Option<SignIn> {
        let arguments = ["mcp", "login", server].map(str::to_owned).to_vec();
        Some(SignIn { program: self.program.path()?, arguments, environment: self.environment() })
    }

    fn projects(&self) -> Vec<PathBuf> {
        let read = self.folder().and_then(|it| std::fs::read_to_string(it.join("config.toml")).ok());
        read.map(|it| install::projects(&it)).unwrap_or_default()
    }

    fn skills(&self, root: Option<&Path>) -> Vec<Skill> {
        let own = self.folder().map(|it| it.join("skills"));
        let folders = [
            own.clone().map(|it| (it, SkillSource::Personal)),
            std::env::home_dir().map(|it| (it.join(".agents/skills"), SkillSource::Personal)),
            root.map(|it| (it.join(".agents/skills"), SkillSource::Repo)),
            own.map(|it| (it.join(".system"), SkillSource::System)),
        ];
        let found = folders.into_iter().flatten().flat_map(|(folder, source)| {
            let found = skills::read(&folder).into_iter();
            found.map(move |it| Skill {
                detail: it.detail,
                ..protocol::skill(it.name.as_deref().unwrap_or(&it.folder), source)
            })
        });
        found.collect()
    }

    fn history(&self) -> Option<History> {
        // The conversations are in the shared folder, which the agent's own login has read already.
        if self.login.is_some() && self.program.shadow().is_some() {
            return None;
        }
        let folder = self.folder()?;
        Some(History {
            folders: ["sessions", "archived_sessions"].map(|it| folder.join(it)).to_vec(),
            reader: || Box::new(history::Codex::default()),
            price: Arc::new(history::price),
            teller: Some(|| Box::new(past::Codex::default())),
        })
    }

    fn another(&self, login: Login) -> Option<Arc<dyn Provider>> {
        let codex = Self::new(self.program.another(), Some(login));
        codex.check_later();
        Some(Arc::new(codex))
    }

    fn question(&self, question: Question) -> Option<Answering> {
        let (program, environment) = (self.program.path()?, self.environment());
        let version = self.account.lock().version.clone().unwrap_or_default();
        Some(Box::pin(async move { question::answer(&program, &environment, &version, &question).await }))
    }

    fn open(&self, spec: &SessionSpec, events: Events) -> Result<Box<dyn Session>> {
        let program = self.program.path().context(MISSING)?;
        self.lay_out()?;
        let mut command = Command::new(program);
        command.arg("app-server");
        // Before those of the user, so that theirs win.
        command.args(self.program.shadow().iter().flat_map(|it| shadow::arguments(it)));
        command.args(self.program.arguments());
        command.current_dir(&spec.workdir).envs(self.environment());
        command.env(MARK, &spec.thread);
        start(command, "Codex", Translator::new(spec.clone()), events, self.account.clone())
    }
}

/// Where Codex keeps its things unless it is told otherwise.
fn usual() -> Option<PathBuf> {
    std::env::var_os(FOLDER).map(PathBuf::from).or_else(|| Some(std::env::home_dir()?.join(".codex")))
}

fn undetected(installed: bool) -> Account {
    Account {
        id: "codex".into(),
        name: "Codex".into(),
        version: None,
        provider: "codex".into(),
        own: false,
        signs_in: installed,
        only: false,
        missing: !installed,
        unchecked: None,
        who: None,
        same_as: None,
        signed_out: false,
        plan: None,
        email: None,
        endpoint: None,
        signs_out: false,
        setup: None,
        problem: (!installed).then(|| MISSING.into()),
        capabilities: Capabilities {
            steer: true,
            reads: false,
            resume: true,
            fork: true,
            modes: vec![Mode::ReadOnly, Mode::Supervised, Mode::AcceptEdits, Mode::Automatic, Mode::Full],
            efforts: ["low", "medium", "high"].map(str::to_owned).to_vec(),
            writes: true,
            studies: true,
            lists: false,
            forgets: false,
        },
        models: Vec::new(),
        limits: Vec::new(),
        limits_at: None,
        resets: None,
    }
}
