//! Claude Code as a provider. Each session is one `claude -p` process that speaks stream-json in both
//! directions; it keeps its own login, settings and limits.

mod aside;
mod flows;
mod goal;
mod history;
mod install;
mod keeping;
mod limits;
mod models;
mod past;
mod process;
mod protocol;
mod question;
mod returning;
mod todos;
mod tools;
mod translate;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result};
use crucible_agent::history::History;
use crucible_agent::process::{MARK, Program, SharedAccount, start};
use crucible_agent::question::{Answering, Question};
use crucible_agent::{Environment, Events, Login, Provider, Session, SessionSpec, Setup, SignIn, skills};
use crucible_proto::{Account, Capabilities, Limit, Mode, Model, Skill, SkillSource};

pub use install::find;

use goal::Pursuit;
use translate::Translator;

const MISSING: &str = "Claude Code is not installed";
/// Names the folder with the settings, the login and the conversations.
const FOLDER: &str = "CLAUDE_CONFIG_DIR";

#[derive(Clone)]
pub struct Claude {
    program: Program,
    login: Option<Login>,
    account: SharedAccount,
}

impl Claude {
    /// Takes the installed program and looks at its version, login and models in the background.
    pub fn detect(program: Option<PathBuf>) -> Self {
        let claude = Self::new(Program::new(program), None);
        claude.check_later();
        claude
    }

    fn new(program: Program, login: Option<Login>) -> Self {
        let account = undetected(program.path().is_some());
        let account = SharedAccount::new(match &login {
            Some(login) => Account { id: login.id.clone(), name: login.name.clone(), own: true, ..account },
            None => account,
        });
        Self { program, login, account }
    }

    fn environment(&self) -> Environment {
        let mut environment = self.program.environment();
        // Last, so that nothing else takes an account to the login of another.
        environment.extend(self.own_folder().map(|it| (FOLDER.into(), it.into())));
        environment
    }

    /// If it is not where the program has it by itself.
    fn own_folder(&self) -> Option<PathBuf> {
        self.login.as_ref().map(|it| it.folder.clone()).or_else(|| self.program.home())
    }

    /// Where its settings and conversations are.
    fn folder(&self) -> Option<PathBuf> {
        self.own_folder()
            .or_else(|| std::env::var_os(FOLDER).map(PathBuf::from))
            .or_else(|| Some(std::env::home_dir()?.join(".claude")))
    }

    fn check_later(&self) {
        let it = self.clone();
        std::thread::spawn(move || it.look());
    }

    fn look(&self) {
        let _turn = self.program.turn();
        let Some(program) = self.program.path() else { return self.account.gone(MISSING) };
        let environment = self.environment();
        let endpoint = install::endpoint(self.folder().as_deref(), &environment);
        let found = install::inspect(&program, &environment, endpoint.is_some());
        let mut account = self.account.lock();
        account.signs_in = true;
        account.missing = false;
        account.version = found.version;
        account.problem = found.problem;
        account.who = found.who;
        account.plan = found.plan;
        account.email = found.email;
        account.endpoint = endpoint;
        tell(&mut account, found.models, found.limits);
    }
}

impl Provider for Claude {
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

    fn check_limits(&self) {
        if self.account().problem.is_some() {
            return;
        }
        if let Some(program) = self.program.path() {
            let (models, limits) = install::question(&program, &self.environment());
            tell(&mut self.account.lock(), models, limits);
        }
    }

    fn sign_in(&self) -> Option<SignIn> {
        let arguments = ["auth", "login"].map(str::to_owned).to_vec();
        Some(SignIn { program: self.program.path()?, arguments, environment: self.environment() })
    }

    fn sign_out(&self) -> Option<SignIn> {
        let arguments = ["auth", "logout"].map(str::to_owned).to_vec();
        Some(SignIn { program: self.program.path()?, arguments, environment: self.environment() })
    }

    /// Claude Code signs in at a server only in its own window, after `/mcp`.
    fn server_sign_in(&self, _server: &str) -> Option<SignIn> {
        Some(SignIn { program: self.program.path()?, arguments: Vec::new(), environment: self.environment() })
    }

    fn skills(&self, root: Option<&Path>) -> Vec<Skill> {
        let personal = self.folder().map(|it| (it, SkillSource::Personal));
        let project = root.map(|it| (it.join(".claude"), SkillSource::Project));
        let found = personal.into_iter().chain(project).flat_map(|(folder, source)| {
            let found = skills::read(&folder.join("skills")).into_iter();
            found.map(move |it| Skill {
                detail: it.detail,
                source: Some(source),
                ..translate::skill(&it.folder)
            })
        });
        found.collect()
    }

    fn projects(&self) -> Vec<PathBuf> {
        let folder = self.own_folder().or_else(|| std::env::var_os(FOLDER).map(PathBuf::from));
        let folder = folder.or_else(std::env::home_dir);
        let read = folder.and_then(|it| std::fs::read_to_string(it.join(".claude.json")).ok());
        read.map(|it| install::projects(&it)).unwrap_or_default()
    }

    fn history(&self) -> Option<History> {
        Some(History {
            folders: vec![self.folder()?.join("projects")],
            reader: || Box::new(history::Claude::default()),
            price: Arc::new(history::price),
            teller: Some(|| Box::new(past::Claude::default())),
        })
    }

    fn another(&self, login: Login) -> Option<Arc<dyn Provider>> {
        // Before its program is started for the first time, which may delete some already.
        keeping::keep_long(&login.folder);
        let claude = Self::new(self.program.another(), Some(login));
        claude.check_later();
        Some(Arc::new(claude))
    }

    fn question(&self, question: Question) -> Option<Answering> {
        let (program, environment, folder) = (self.program.path()?, self.environment(), self.folder());
        Some(Box::pin(
            async move { question::answer(&program, &environment, folder.as_deref(), &question).await },
        ))
    }

    fn open(&self, spec: &SessionSpec, events: Events) -> Result<Box<dyn Session>> {
        let program = self.program.path().context(MISSING)?;
        let goal = Pursuit::new(spec.goal.clone());
        let translator = Translator::new(spec.workdir.clone(), &self.account.lock().limits, goal);
        let translator = translator.asking_to_compact(spec.asks_to_compact);
        let mut command = process::command(&program, spec);
        command.args(self.program.arguments()).envs(self.environment()).env(MARK, &spec.thread);
        start(command, "Claude Code", translator, events, self.account.clone())
    }
}

/// What it did not say stays as it was.
fn tell(account: &mut Account, models: Vec<Model>, limits: Vec<Limit>) {
    if !models.is_empty() {
        account.models = models;
    }
    if !limits.is_empty() {
        account.limits = limits;
        account.limits_at = Some(crucible_agent::now());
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
            reads: true,
            resume: true,
            fork: true,
            modes: vec![Mode::ReadOnly, Mode::Supervised, Mode::AcceptEdits, Mode::Automatic, Mode::Full],
            efforts: models::EFFORTS.map(str::to_owned).to_vec(),
            writes: true,
            studies: true,
            lists: false,
            forgets: false,
        },
        // Aliases every version knows, until a session has reported the real list.
        models: vec![
            Model::new("opus", "Opus"),
            Model::new("sonnet", "Sonnet"),
            Model::new("haiku", "Haiku"),
        ],
        limits: Vec::new(),
        limits_at: None,
        resets: None,
    }
}
