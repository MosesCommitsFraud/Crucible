//! Programs that run in a terminal: a Unix pseudoterminal, or ConPTY on Windows. This only carries bytes. What
//! they look like on a screen is decided elsewhere.

use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use anyhow::{Context, Result};
use portable_pty::{Child, ChildKiller, CommandBuilder, MasterPty, PtySize, native_pty_system};

/// How long output may still arrive after the program ended. Something it left running can keep the terminal
/// open forever.
const REST: Duration = Duration::from_millis(500);
/// Pieces of output that may wait.
const WAITING: usize = 16;
/// How long the program has to end by itself when its terminal is closed.
#[cfg(unix)]
const GRACE: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    pub columns: u16,
    pub rows: u16,
}

/// What runs in the terminal, and where.
#[derive(Clone, Debug)]
pub struct Spec {
    /// The user's own shell if there is none.
    pub program: Option<PathBuf>,
    pub arguments: Vec<String>,
    /// Variables the program gets in addition.
    pub environment: Vec<(std::ffi::OsString, std::ffi::OsString)>,
    pub folder: PathBuf,
    pub size: Size,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Output(Vec<u8>),
    /// The last event, with the program's exit code if there is one.
    Ended(Option<u32>),
}

/// They tell of the terminal or program the daemon came from, and would mislead whatever runs in this one.
const OF_OTHERS: [&str; 14] = [
    "TERM_PROGRAM",
    "TERM_PROGRAM_VERSION",
    "COLUMNS",
    "LINES",
    "PORT",
    "ELECTRON_RENDERER_PORT",
    "ELECTRON_RUN_AS_NODE",
    "TMUX",
    "TMUX_PANE",
    "STY",
    "WINDOW",
    "ZELLIJ",
    "ZELLIJ_SESSION_NAME",
    "ZELLIJ_PANE_ID",
];

type Master = Arc<Mutex<Option<Box<dyn MasterPty + Send>>>>;

/// A program in its terminal. Dropping this closes the terminal and ends the program.
pub struct Terminal {
    /// Empty once the program has ended.
    master: Master,
    input: mpsc::Sender<Vec<u8>>,
    killer: Box<dyn ChildKiller + Send + Sync>,
    #[cfg(unix)]
    pid: Option<u32>,
    /// Closed once the program has ended.
    #[cfg(unix)]
    running: mpsc::Receiver<()>,
}

impl Terminal {
    /// `report` is called from a thread of its own, in order.
    pub fn open(spec: &Spec, report: impl FnMut(Event) + Send + 'static) -> Result<Self> {
        let pair = native_pty_system().openpty(spec.size.into()).context("could not open a terminal")?;
        let mut command = spec.program.as_ref().map_or_else(CommandBuilder::new_default_prog, |program| {
            let mut command = CommandBuilder::new(program);
            command.args(&spec.arguments);
            command
        });
        command.cwd(&spec.folder);
        command.env("TERM", "xterm-256color");
        command.env("COLORTERM", "truecolor");
        for (name, value) in &spec.environment {
            command.env(name, value);
        }
        // Set if the daemon itself was started from another terminal.
        for variable in OF_OTHERS {
            command.env_remove(variable);
        }
        let child = pair.slave.spawn_command(command).context("could not start the program")?;
        // Otherwise the terminal would stay open after the program has ended.
        drop(pair.slave);
        let killer = child.clone_killer();
        #[cfg(unix)]
        let pid = child.process_id();
        let (reader, writer) = (pair.master.try_clone_reader()?, pair.master.take_writer()?);
        let master: Master = Arc::new(Mutex::new(Some(pair.master)));

        let (input, keys) = mpsc::channel();
        std::thread::Builder::new().name("terminal input".into()).spawn(move || write(writer, &keys))?;
        // Full while whoever reads this is slower than the program, which then waits too.
        let (output, events) = mpsc::sync_channel(WAITING);
        let ended = output.clone();
        std::thread::Builder::new().name("terminal output".into()).spawn(move || read(reader, &output))?;
        let (_alive, running) = mpsc::channel::<()>();
        let closing = master.clone();
        std::thread::Builder::new().name("terminal end".into()).spawn(move || {
            let code = wait(child);
            drop(_alive);
            // ConPTY hands over the rest of the output only when it is closed.
            close(&closing);
            let _ = ended.send(Message::Ended(code));
        })?;
        std::thread::Builder::new().name("terminal events".into()).spawn(move || forward(&events, report))?;
        #[cfg(not(unix))]
        drop(running);
        Ok(Self {
            master,
            input,
            killer,
            #[cfg(unix)]
            pid,
            #[cfg(unix)]
            running,
        })
    }

    /// Never waits, also if the program does not read.
    pub fn write(&self, bytes: &[u8]) {
        let _ = self.input.send(bytes.to_owned());
    }

    pub fn resize(&self, size: Size) -> Result<()> {
        match &*self.master.lock().unwrap_or_else(PoisonError::into_inner) {
            Some(master) => master.resize(size.into()),
            None => Ok(()),
        }
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        // As if its window was closed. The shell passes this on to what it started.
        #[cfg(unix)]
        if let Some(pid) = self.pid.filter(|_| self.runs(Duration::ZERO)) {
            signal("HUP", pid);
            let running = std::mem::replace(&mut self.running, mpsc::channel().1);
            let mut killer = self.killer.clone_killer();
            let late = move || {
                if running.recv_timeout(GRACE) == Err(RecvTimeoutError::Timeout) {
                    signal("KILL", pid);
                    let _ = killer.kill();
                }
            };
            if std::thread::Builder::new().name("terminal kill".into()).spawn(late).is_ok() {
                return;
            }
        }
        // ConPTY begins with a question and waits for the answer, which nobody gives any more. Without its input, it
        // gives up.
        self.input = mpsc::channel().0;
        let (master, mut killer) = (self.master.clone(), self.killer.clone_killer());
        // On Windows, this ends everything that is attached to the terminal, and waits for that.
        let end = move || {
            close(&master);
            let _ = killer.kill();
        };
        if std::thread::Builder::new().name("terminal close".into()).spawn(end).is_err() {
            let _ = self.killer.kill();
        }
    }
}

/// Nobody else has to wait meanwhile, because ConPTY first hands over the rest of the output.
fn close(master: &Master) {
    let master = master.lock().unwrap_or_else(PoisonError::into_inner).take();
    drop(master);
}

#[cfg(unix)]
impl Terminal {
    /// After the program has ended, its number may belong to another one.
    fn runs(&self, patience: Duration) -> bool {
        self.running.recv_timeout(patience) == Err(RecvTimeoutError::Timeout)
    }
}

/// Reaches the program and its own group. It leads a session, so both have the same number.
#[cfg(unix)]
fn signal(name: &str, pid: u32) {
    let _ = std::process::Command::new("kill")
        .args([format!("-{name}"), "--".into(), format!("-{pid}")])
        .stderr(std::process::Stdio::null())
        .status();
}

impl From<Size> for PtySize {
    fn from(size: Size) -> Self {
        Self { rows: size.rows.max(1), cols: size.columns.max(1), pixel_width: 0, pixel_height: 0 }
    }
}

enum Message {
    Output(Vec<u8>),
    Closed,
    Ended(Option<u32>),
}

fn write(mut writer: Box<dyn Write + Send>, keys: &mpsc::Receiver<Vec<u8>>) {
    while let Ok(bytes) = keys.recv() {
        if writer.write_all(&bytes).and_then(|()| writer.flush()).is_err() {
            return;
        }
    }
}

fn read(mut reader: Box<dyn Read + Send>, output: &mpsc::SyncSender<Message>) {
    let mut buffer = [0; 16 * 1024];
    loop {
        match reader.read(&mut buffer) {
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            // Linux reports an error when the last program has closed the terminal.
            Ok(0) | Err(_) => break,
            Ok(count) => {
                if output.send(Message::Output(buffer[..count].to_owned())).is_err() {
                    return;
                }
            }
        }
    }
    let _ = output.send(Message::Closed);
}

fn wait(mut child: Box<dyn Child + Send + Sync>) -> Option<u32> {
    child.wait().ok().map(|it| it.exit_code())
}

/// Everything in order, and the end last.
fn forward(events: &mpsc::Receiver<Message>, mut report: impl FnMut(Event)) {
    let (mut code, mut closed) = (None, false);
    loop {
        let message = match code {
            None => events.recv().map_err(|_| RecvTimeoutError::Disconnected),
            Some(_) => events.recv_timeout(REST),
        };
        match message {
            Ok(Message::Output(bytes)) => report(Event::Output(bytes)),
            Ok(Message::Closed) => closed = true,
            Ok(Message::Ended(ended)) => code = Some(ended),
            Err(_) => return report(Event::Ended(code.flatten())),
        }
        if let (Some(code), true) = (code, closed) {
            return report(Event::Ended(code));
        }
    }
}

#[cfg(test)]
mod tests;
