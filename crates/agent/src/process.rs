//! One process of a provider that talks in lines, and the task that looks after it. An adapter only adds
//! the [`Dialect`].

use std::ffi::OsString;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow};
use crucible_proto::{Account, Answer, Model};

use crate::Prompt;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::{mpsc, watch};

use crate::{Environment, Events, ProviderEvent, Session, Setup, SignIn};

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// A longer line is skipped, so that one runaway result cannot take the daemon's memory.
const LONGEST_LINE: usize = 32 * 1024 * 1024;
/// How much of the error output is kept to explain a crash.
const ERROR_OUTPUT: usize = 4 * 1024;

/// An account that running sessions know more about than its detection did.
#[derive(Clone)]
pub struct SharedAccount(Arc<Mutex<Account>>);

impl SharedAccount {
    pub fn new(account: Account) -> Self {
        Self(Arc::new(Mutex::new(account)))
    }

    pub fn lock(&self) -> HeldAccount<'_> {
        HeldAccount { account: self.0.lock().unwrap_or_else(PoisonError::into_inner), before: None }
    }

    /// Takes the models it had when Crucible last ran, until the program has said which there are now.
    pub fn recall(&self, models: Vec<Model>) {
        let mut account = self.lock();
        if account.version.is_none() && !account.missing {
            account.models = models;
        }
    }

    /// The program it needs is not there any more.
    pub fn gone(&self, problem: &str) {
        let mut account = self.lock();
        (account.missing, account.signs_in) = (true, false);
        (account.version, account.who) = (None, None);
        (account.plan, account.email, account.endpoint) = (None, None, None);
        account.problem = Some(problem.to_owned());
    }
}

/// Counts how often something became known about any account, apart from what is left of its limits.
static CHANGES: LazyLock<watch::Sender<u64>> = LazyLock::new(|| watch::Sender::new(0));

/// Tells when more is known about an account. That is often a while after the start, since the programs are slow.
pub fn changes() -> watch::Receiver<u64> {
    CHANGES.subscribe()
}

/// An account that nobody else changes meanwhile. Letting go of it tells [`changes`] if it is another one now.
pub struct HeldAccount<'a> {
    account: MutexGuard<'a, Account>,
    before: Option<Box<Account>>,
}

impl Deref for HeldAccount<'_> {
    type Target = Account;

    fn deref(&self) -> &Account {
        &self.account
    }
}

impl DerefMut for HeldAccount<'_> {
    fn deref_mut(&mut self) -> &mut Account {
        self.before.get_or_insert_with(|| Box::new(self.account.clone()));
        &mut self.account
    }
}

impl HeldAccount<'_> {
    fn has_news(&mut self) -> bool {
        let Some(before) = &mut self.before else { return false };
        // These change with every turn, and whoever shows them asks.
        before.limits.clone_from(&self.account.limits);
        before.limits_at = self.account.limits_at;
        before.resets.clone_from(&self.account.resets);
        **before != *self.account
    }
}

impl Drop for HeldAccount<'_> {
    fn drop(&mut self) {
        if self.has_news() {
            CHANGES.send_modify(|it| *it += 1);
        }
    }
}

/// Where a provider's program is, and how one of its accounts starts it.
#[derive(Clone)]
pub struct Program {
    /// Its accounts share this, because it may be installed at any time.
    found: Arc<Mutex<Option<PathBuf>>>,
    setup: Arc<Mutex<Setup>>,
    turn: Arc<Mutex<()>>,
}

impl Program {
    pub fn new(path: Option<PathBuf>) -> Self {
        Self { found: Arc::new(Mutex::new(path)), setup: Arc::default(), turn: Arc::default() }
    }

    /// The same program for another account.
    pub fn another(&self) -> Self {
        Self { found: self.found.clone(), setup: Arc::default(), turn: Arc::default() }
    }

    pub fn path(&self) -> Option<PathBuf> {
        let wanted = locked(&self.setup).program.clone();
        // One that is not there says so when it is started.
        let wanted = wanted.map(|it| find(&it).unwrap_or_else(|| expanded(&it)));
        wanted.or_else(|| locked(&self.found).clone())
    }

    /// Looks for it again unless it is still where it was.
    pub fn look(&self, find: impl Fn() -> Option<PathBuf>) {
        let gone = locked(&self.found).as_ref().is_none_or(|it| !it.is_file());
        if gone {
            let found = find();
            *locked(&self.found) = found;
        }
    }

    /// Held while the account is looked at, from before it is asked how. So the last look is one with the last setup.
    pub fn turn(&self) -> MutexGuard<'_, ()> {
        locked(&self.turn)
    }

    pub fn set_up(&self, setup: Setup) {
        *locked(&self.setup) = setup;
    }

    /// Where the user has the settings and conversations of the program.
    pub fn home(&self) -> Option<PathBuf> {
        locked(&self.setup).home.as_ref().map(|it| expanded(&it.to_string_lossy()))
    }

    /// Where its login is instead, if only that is kept apart.
    pub fn shadow(&self) -> Option<PathBuf> {
        locked(&self.setup).shadow.as_ref().map(|it| expanded(&it.to_string_lossy()))
    }

    pub fn arguments(&self) -> Vec<String> {
        locked(&self.setup).arguments.clone()
    }

    pub fn environment(&self) -> Environment {
        let setup = locked(&self.setup);
        setup.variables.iter().map(|(name, value)| (name.into(), value.into())).collect()
    }
}

fn locked<T>(it: &Mutex<T>) -> MutexGuard<'_, T> {
    it.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A path as people write it, with `~` for their own folder.
pub fn expanded(path: &str) -> PathBuf {
    let rest = path.strip_prefix('~').filter(|it| it.is_empty() || it.starts_with(['/', '\\']));
    match rest.zip(std::env::home_dir()) {
        Some((rest, home)) => home.join(rest.trim_start_matches(['/', '\\'])),
        None => path.into(),
    }
}

/// What something the provider said leads to.
#[derive(Debug, Default, PartialEq)]
pub struct Step<Reply = String> {
    pub events: Vec<ProviderEvent>,
    /// For the provider: lines, where it talks in lines.
    pub replies: Vec<Reply>,
    /// The models this login offers, if the line says so.
    pub models: Option<Vec<Model>>,
    /// Why the session cannot go on.
    pub fatal: Option<String>,
    /// With `fatal`: only this session cannot be continued, so a new one may well work.
    pub lost: bool,
}

/// Why there is no session: the provider has nothing left of the one to continue.
#[derive(Debug)]
pub struct Lost;

impl std::fmt::Display for Lost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the agent no longer has this session")
    }
}

impl std::error::Error for Lost {}

/// Translates between a provider's lines and [`ProviderEvent`]s. Does no input or output, so recorded
/// sessions can be replayed. The lines it returns are written in order and include their line end.
pub trait Dialect: Send + 'static {
    /// What to say first.
    fn start(&mut self) -> Vec<String>;
    fn send(&mut self, prompt: Prompt) -> Vec<String>;
    fn steer(&mut self, prompt: Prompt) -> Vec<String>;
    /// Nothing if the request was withdrawn.
    fn answer(&mut self, native: &str, answer: &Answer) -> Vec<String>;
    fn interrupt(&mut self) -> Vec<String>;
    /// Ends something in the background, by the id it was reported with.
    fn stop_background(&mut self, _id: &str) -> Vec<String> {
        Vec::new()
    }
    fn read(&mut self, line: &str) -> Step;
    /// Whether something goes on in the background, see [`Session::busy`].
    fn busy(&self) -> bool {
        false
    }
    /// When to [`wake`](Self::wake) it, unless something changes before.
    fn due(&self) -> Option<Instant> {
        None
    }
    fn wake(&mut self) -> Step {
        Step::default()
    }
    /// Whether the last words of a program that ended mean that it does not have the session to continue.
    fn lost(&self, _said: &str) -> bool {
        false
    }
}

/// A program on the search path, or where its installers put it: a daemon started by the desktop often has
/// a shorter path than a terminal.
pub fn find(name: &str) -> Option<PathBuf> {
    let names =
        if cfg!(windows) { vec![format!("{name}.exe"), format!("{name}.cmd")] } else { vec![name.into()] };
    let path = std::env::var_os("PATH").unwrap_or_default();
    let mut folders: Vec<PathBuf> = std::env::split_paths(&path).filter(|it| it.is_absolute()).collect();
    if let Some(home) = std::env::home_dir() {
        folders.push(home.join(".local").join("bin"));
        folders.push(home.join(format!(".{name}")).join("bin"));
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).filter(|_| cfg!(windows)) {
        folders.push(local.join(r"Programs\OpenAI\Codex\bin"));
        folders.push(local.join(r"agy\bin"));
    }
    if cfg!(unix) {
        folders.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    }
    folders.iter().flat_map(|folder| names.iter().map(|name| folder.join(name))).find(|it| it.is_file())
}

/// Keeps Windows from opening a console for a program that has none.
pub fn quiet(command: &mut std::process::Command) {
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(command, CREATE_NO_WINDOW);
    #[cfg(not(windows))]
    let _ = command;
}

/// A number that stands for whoever a login names. `more` tells apart what one name is used for.
pub fn who(name: Option<&str>, more: Option<&str>) -> Option<u64> {
    let mut hash = DefaultHasher::new();
    [name?, more.unwrap_or_default()].iter().for_each(|it| it.to_lowercase().hash(&mut hash));
    Some(hash.finish())
}

/// Runs a program outside any project and returns what it prints, whether it succeeds or not.
pub fn ask(program: &Path, arguments: &[&str], environment: &Environment) -> Option<String> {
    let mut command = std::process::Command::new(program);
    command.args(arguments).current_dir(std::env::temp_dir()).stdin(Stdio::null()).stderr(Stdio::null());
    command.envs(environment.clone());
    quiet(&mut command);
    let output = command.output().ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    (!text.trim().is_empty()).then_some(text)
}

/// Runs what a program does by itself outside any project, such as to forget its login. Fails if it does.
pub async fn run_alone(how: SignIn) -> Result<()> {
    const PATIENCE: Duration = Duration::from_secs(30);
    let mut command = std::process::Command::new(&how.program);
    quiet(&mut command);
    let mut command = Command::from(command);
    command.args(how.arguments).envs(how.environment).current_dir(std::env::temp_dir());
    command.stdin(Stdio::null()).kill_on_drop(true);
    let output = tokio::time::timeout(PATIENCE, command.output()).await.context("it took too long")??;
    if output.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&output.stderr);
    Err(anyhow!("{}", said.lines().rfind(|it| !it.trim().is_empty()).unwrap_or("it failed").trim()))
}

/// The variable that says which thread a program belongs to.
pub const MARK: &str = "CRUCIBLE_THREAD";

/// Asks a program that talks in lines of JSON something outside a session, and ends it then. `hear` gets what it says,
/// may reply, and says when it knows enough. Returns whether it got that far.
pub fn converse(
    command: std::process::Command,
    name: &'static str,
    patience: Duration,
    first: &[String],
    mut hear: impl FnMut(&serde_json::Value, &mut Vec<String>) -> bool,
) -> bool {
    let mut command = Command::from(command);
    command.kill_on_drop(true);
    let talk = async {
        let mut child = spawn(command, name).ok()?;
        let pid = child.id();
        let (mut input, output) = (child.stdin.take()?, child.stdout.take()?);
        // Nobody reads its errors, but it must not wait for that.
        tokio::spawn(tail(child.stderr.take()?));
        let (lines, mut said) = mpsc::channel(64);
        tokio::spawn(read_lines(output, lines, name));
        let talk = async {
            let mut replies = first.to_vec();
            loop {
                for line in replies.drain(..) {
                    input.write_all(line.as_bytes()).await.ok()?;
                }
                input.flush().await.ok()?;
                let line = said.recv().await?;
                if hear(&serde_json::from_str(&line).unwrap_or_default(), &mut replies) {
                    return Some(());
                }
            }
        };
        let answered = tokio::time::timeout(patience, talk).await.ok().flatten();
        end(&mut child, pid);
        let _ = child.wait().await;
        answered
    };
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build();
    runtime.is_ok_and(|it| it.block_on(talk).is_some())
}

/// What a [`Handle`] passes on to the task that looks after the session.
pub enum Call {
    Send(Prompt),
    Steer(Prompt),
    Answer(String, Answer),
    Interrupt,
    StopBackground(String),
    Kill,
}

/// The daemon's end of a session that a task looks after.
pub struct Handle {
    name: &'static str,
    calls: mpsc::UnboundedSender<Call>,
    busy: Arc<AtomicBool>,
    pid: Option<u32>,
}

impl Handle {
    /// Also where its calls arrive, and where the task says whether something goes on in the background.
    pub fn new(name: &'static str, child: &Child) -> (Self, mpsc::UnboundedReceiver<Call>, Arc<AtomicBool>) {
        let (calls, inbox) = mpsc::unbounded_channel();
        let busy = Arc::new(AtomicBool::new(false));
        (Self { name, calls, busy: busy.clone(), pid: child.id() }, inbox, busy)
    }

    fn call(&self, call: Call) -> Result<()> {
        self.calls.send(call).map_err(|_| anyhow!("{} has ended", self.name))
    }
}

impl Session for Handle {
    fn pid(&self) -> Option<u32> {
        self.pid
    }

    fn send(&mut self, prompt: Prompt) -> Result<()> {
        self.call(Call::Send(prompt))
    }

    fn steer(&mut self, prompt: Prompt) -> Result<()> {
        self.call(Call::Steer(prompt))
    }

    fn answer(&mut self, native: &str, answer: &Answer) -> Result<()> {
        self.call(Call::Answer(native.into(), answer.clone()))
    }

    fn interrupt(&mut self) -> Result<()> {
        self.call(Call::Interrupt)
    }

    fn stop_background(&mut self, id: &str) -> Result<()> {
        self.call(Call::StopBackground(id.into()))
    }

    fn busy(&self) -> bool {
        self.busy.load(Ordering::Relaxed)
    }

    fn kill(&mut self) {
        let _ = self.calls.send(Call::Kill);
    }
}

/// Starts `command` and speaks `dialect` with it until it ends. `name` is the provider's, for messages.
pub fn start(
    command: Command,
    name: &'static str,
    dialect: impl Dialect,
    events: Events,
    account: SharedAccount,
) -> Result<Box<dyn Session>> {
    let child = spawn(command, name)?;
    let (handle, inbox, busy) = Handle::new(name, &child);
    tokio::spawn(run(child, name, dialect, inbox, events, account, busy));
    Ok(Box::new(handle))
}

/// Starts a program so that [`end`] reaches everything it starts.
pub fn spawn(mut command: Command, name: &str) -> Result<Child> {
    command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    // Its own group, so that ending it reaches the commands it started.
    #[cfg(unix)]
    command.process_group(0);
    #[cfg(windows)]
    command.creation_flags(CREATE_NO_WINDOW);
    command.spawn().with_context(|| match command.as_std().get_current_dir() {
        Some(folder) if !folder.is_dir() => format!("the folder {} does not exist", folder.display()),
        _ => format!("{name} does not start"),
    })
}

/// A program that ends with everything it started once nobody waits for it any more.
pub struct Running {
    pub child: Child,
    pid: Option<u32>,
}

impl Running {
    pub fn new(child: Child) -> Self {
        Self { pid: child.id(), child }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        end(&mut self.child, self.pid);
    }
}

/// Why a program that nobody ended is gone. `said` is the end of its error output.
pub fn ended(name: &str, said: &str, status: std::io::Result<std::process::ExitStatus>) -> String {
    match (said.trim(), status) {
        ("", Ok(status)) => format!("{name} ended unexpectedly ({status})"),
        ("", Err(error)) => format!("{name} ended unexpectedly ({error})"),
        (said, _) => said.to_owned(),
    }
}

async fn run(
    mut child: Child,
    name: &'static str,
    mut dialect: impl Dialect,
    mut inbox: mpsc::UnboundedReceiver<Call>,
    events: Events,
    account: SharedAccount,
    busy: Arc<AtomicBool>,
) {
    let pid = child.id();
    let (Some(mut stdin), Some(stdout), Some(stderr)) =
        (child.stdin.take(), child.stdout.take(), child.stderr.take())
    else {
        return;
    };
    let (lines, mut output) = mpsc::channel(64);
    tokio::spawn(read_lines(stdout, lines, name));
    let errors = tokio::spawn(tail(stderr));
    // Writing must not keep us from reading: it may wait for us to read before it reads on.
    let (writes, mut queue) = mpsc::unbounded_channel::<String>();
    tokio::spawn(async move {
        while let Some(line) = queue.recv().await {
            if stdin.write_all(line.as_bytes()).await.is_err() || stdin.flush().await.is_err() {
                return;
            }
        }
    });
    let write = |lines: Vec<String>| lines.into_iter().for_each(|line| drop(writes.send(line)));
    write(dialect.start());
    let mut killed = false;
    let (mut reason, mut gone) = (None, false);
    loop {
        let due = dialect.due();
        let mut step = Step::default();
        tokio::select! {
            call = inbox.recv(), if !killed => {
                match call {
                    Some(Call::Send(prompt)) => write(dialect.send(prompt)),
                    Some(Call::Steer(prompt)) => write(dialect.steer(prompt)),
                    Some(Call::Answer(native, answer)) => write(dialect.answer(&native, &answer)),
                    Some(Call::Interrupt) => write(dialect.interrupt()),
                    Some(Call::StopBackground(id)) => write(dialect.stop_background(&id)),
                    Some(Call::Kill) | None => {
                        killed = true;
                        end(&mut child, pid);
                    }
                }
            }
            line = output.recv() => {
                let Some(line) = line else { break };
                step = dialect.read(&line);
            }
            () = tokio::time::sleep_until(due.unwrap_or_else(Instant::now).into()), if due.is_some() => {
                step = dialect.wake();
            }
        }
        let Step { events: news, replies, models, fatal, lost } = step;
        busy.store(dialect.busy(), Ordering::Relaxed);
        if let Some(models) = models {
            let mut account = account.lock();
            account.models = with_efforts(models, &account.models);
        }
        write(replies);
        for event in news {
            if events.send(event).await.is_err() && !killed {
                killed = true;
                end(&mut child, pid);
            }
        }
        if fatal.is_some() && !killed {
            (reason, gone) = (fatal, lost);
            break;
        }
    }
    if reason.is_some() {
        end(&mut child, pid);
    }
    // The output is closed: the process has ended or is about to.
    drop(writes);
    let status = child.wait().await;
    let error = if killed || reason.is_some() {
        reason
    } else {
        // What it left running belongs to a session that is gone.
        end(&mut child, pid);
        let said = errors.await.unwrap_or_default();
        gone = dialect.lost(&said);
        Some(ended(name, &said, status))
    };
    let end = if gone { ProviderEvent::Lost { error } } else { ProviderEvent::Exited { error } };
    let _ = events.send(end).await;
}

/// Some sessions only know the efforts of the model they use. What an earlier one said of the others stays.
fn with_efforts(mut models: Vec<Model>, before: &[Model]) -> Vec<Model> {
    for model in models.iter_mut().filter(|it| it.efforts.is_empty()) {
        if let Some(known) = before.iter().find(|it| it.id == model.id) {
            model.efforts.clone_from(&known.efforts);
        }
    }
    models
}

/// A command of the user's, as if it was typed into a terminal. It ends with everything it started once this is
/// dropped.
pub struct Shell {
    child: Child,
    pid: Option<u32>,
}

impl Shell {
    /// Passes on what it prints, until both its outputs are closed.
    pub fn start(
        line: &str,
        folder: &Path,
        variables: &[(OsString, OsString)],
        said: mpsc::Sender<String>,
    ) -> Result<Self> {
        #[cfg(unix)]
        let mut command = {
            // The user's own knows where their programs are.
            let own = std::env::var_os("SHELL").map(PathBuf::from).filter(|it| it.is_absolute());
            let mut command = Command::new(own.filter(|it| it.is_file()).unwrap_or("/bin/sh".into()));
            command.args(["-l", "-c", line]).process_group(0);
            command
        };
        #[cfg(windows)]
        let mut command = {
            let mut command = Command::new("cmd.exe");
            command.raw_arg(format!("/D /S /C \"{line}\"")).creation_flags(CREATE_NO_WINDOW);
            command
        };
        command.current_dir(folder).envs(variables.iter().cloned()).kill_on_drop(true);
        command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = command.spawn().context("the shell does not start")?;
        let pid = child.id();
        if let (Some(output), Some(errors)) = (child.stdout.take(), child.stderr.take()) {
            tokio::spawn(pass_on(output, said.clone()));
            tokio::spawn(pass_on(errors, said));
        }
        Ok(Self { child, pid })
    }

    pub async fn wait(&mut self) -> Result<std::process::ExitStatus> {
        let status = self.child.wait().await?;
        // Nothing it left running may keep its outputs open.
        end(&mut self.child, self.pid.take());
        Ok(status)
    }
}

impl Drop for Shell {
    fn drop(&mut self) {
        if self.pid.is_some() {
            end(&mut self.child, self.pid);
        }
    }
}

async fn pass_on(mut output: impl AsyncRead + Unpin, said: mpsc::Sender<String>) {
    let (mut bytes, mut part) = (Vec::new(), [0; 8 * 1024]);
    loop {
        let read = output.read(&mut part).await.unwrap_or(0);
        bytes.extend_from_slice(&part[..read]);
        // A letter may come in two parts.
        let whole = match std::str::from_utf8(&bytes) {
            Err(error) if error.error_len().is_none() && read > 0 => error.valid_up_to(),
            _ => bytes.len(),
        };
        let text = String::from_utf8_lossy(&bytes[..whole]).into_owned();
        bytes.drain(..whole);
        if !text.is_empty() && said.send(text).await.is_err() || read == 0 {
            return;
        }
    }
}

/// Ends the process and everything it started.
pub fn end(child: &mut Child, pid: Option<u32>) {
    // On Unix the group keeps its number while any of its processes lives, so this cannot hit another one.
    if let Some(pid) = pid.filter(|_| cfg!(unix) || child.id().is_some()) {
        end_group(pid);
    }
    let _ = child.start_kill();
}

/// Ends the process with this number, which must be one from [`spawn`], and everything it started.
pub fn end_group(pid: u32) {
    #[cfg(unix)]
    {
        let _ = std::process::Command::new("kill")
            .args(["-KILL", "--", &format!("-{pid}")])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        /// What it says if there is no such process, or none any more.
        const GONE: i32 = 128;
        // A computer with too much to do may fail to start it or to answer it. An agent that lives on would work in
        // the same folder as the next one.
        for wait in [100, 400, 0] {
            let ended = std::process::Command::new("taskkill")
                .args(["/PID", &pid.to_string(), "/T", "/F"])
                .creation_flags(CREATE_NO_WINDOW)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            match ended {
                Ok(status) if matches!(status.code(), Some(0 | GONE)) => return,
                Ok(status) => log::warn!("process {pid} could not be ended: {status}"),
                Err(error) => log::warn!("process {pid} could not be ended: {error}"),
            }
            std::thread::sleep(Duration::from_millis(wait));
        }
    }
}

/// Passes on what it prints, line by line.
pub async fn read_lines(output: impl AsyncRead + Unpin, lines: mpsc::Sender<String>, name: &str) {
    let mut output = BufReader::new(output);
    let mut line = Vec::new();
    let mut skipping = false;
    loop {
        let (used, complete) = match output.fill_buf().await {
            Ok([]) | Err(_) => return,
            Ok(bytes) => {
                let end = bytes.iter().position(|byte| *byte == b'\n');
                let part = &bytes[..end.unwrap_or(bytes.len())];
                if line.len() + part.len() > LONGEST_LINE {
                    skipping = true;
                    line.clear();
                }
                if !skipping {
                    line.extend_from_slice(part);
                }
                (end.map_or(bytes.len(), |end| end + 1), end.is_some())
            }
        };
        output.consume(used);
        if complete {
            if skipping {
                log::warn!("skipped a line of {name} that was too long");
            } else if lines.send(String::from_utf8_lossy(&line).into_owned()).await.is_err() {
                return;
            }
            line.clear();
            skipping = false;
        }
    }
}

/// The end of the error output. Reads all of it, so that the process never waits for us.
pub async fn tail(mut output: impl AsyncRead + Unpin) -> String {
    let mut kept = Vec::new();
    let mut bytes = [0; 1024];
    while let Ok(read @ 1..) = output.read(&mut bytes).await {
        kept.extend_from_slice(&bytes[..read]);
        let extra = kept.len().saturating_sub(ERROR_OUTPUT);
        kept.drain(..extra);
    }
    String::from_utf8_lossy(&kept).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_known_of_a_model_stays() {
        let model = |id: &str, efforts: &[&str]| {
            let efforts = efforts.iter().map(|it| (*it).to_owned()).collect();
            Model { efforts, ..Model::new(id, id) }
        };
        let before = [model("a", &["low"]), model("b", &["high"]), model("gone", &[])];
        let now = with_efforts(vec![model("a", &[]), model("b", &["max"]), model("c", &[])], &before);
        assert_eq!(now, [model("a", &["low"]), model("b", &["max"]), model("c", &[])]);
    }

    #[test]
    fn a_program_can_be_installed_later_and_moved() {
        let folder = tempfile::tempdir().unwrap();
        let [first, second] = ["first", "second"].map(|it| folder.path().join(it));
        let program = Program::new(None);
        let shared = program.clone();
        program.look(|| None);
        assert_eq!(shared.path(), None);
        std::fs::write(&first, "").unwrap();
        program.look(|| Some(first.clone()));
        assert_eq!(shared.path(), Some(first.clone()));
        program.look(|| Some(second.clone()));
        assert_eq!(shared.path(), Some(first.clone()), "it is still there");
        std::fs::remove_file(&first).unwrap();
        program.look(|| Some(second.clone()));
        assert_eq!(shared.path(), Some(second.clone()));
    }

    #[test]
    fn only_what_is_new_about_an_account_is_told() {
        let account = SharedAccount::new(Account::default());
        let tells = |change: fn(&mut Account)| {
            let mut held = account.lock();
            change(&mut held);
            held.has_news()
        };
        assert!(!tells(|_| {}));
        assert!(!tells(|it| it.limits_at = Some(crate::now())));
        assert!(tells(|it| it.models = vec![Model::new("a", "A")]));
        assert!(!tells(|it| it.models = vec![Model::new("a", "A")]));
        assert!(!account.lock().has_news(), "it was only read");
    }
}
