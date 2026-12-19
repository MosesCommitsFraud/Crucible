//! One `claude` process and the task that looks after it.

use std::path::Path;
use std::process::Stdio;

use anyhow::{Context, Result, anyhow};
use crucible_agent::{Events, ProviderEvent, Session, SessionSpec};
use crucible_proto::{Answer, Mode};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::translate::{INITIALIZE, Step, Translator};
use crate::{Shared, lock, protocol};

#[cfg(windows)]
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// A longer line is skipped, so that one runaway result cannot take the daemon's memory.
const LONGEST_LINE: usize = 32 * 1024 * 1024;
/// How much of the error output is kept to explain a crash.
const ERROR_OUTPUT: usize = 4 * 1024;

/// What may look at things but change nothing.
const READ_ONLY_TOOLS: &str = "Read,Grep,Glob,WebFetch,WebSearch,AskUserQuestion,TodoWrite";

pub fn arguments(spec: &SessionSpec) -> Vec<String> {
    let mut arguments: Vec<String> = [
        "-p",
        "--output-format",
        "stream-json",
        "--input-format",
        "stream-json",
        "--verbose",
        "--include-partial-messages",
        // Says when Claude has taken a message.
        "--replay-user-messages",
        // Permission requests arrive as control requests.
        "--permission-prompt-tool",
        "stdio",
        "--thinking-display",
        "summarized",
    ]
    .map(str::to_owned)
    .to_vec();
    let mut add = |flag: &str, value: &str| arguments.extend([flag.to_owned(), value.to_owned()]);
    if let Some(native) = &spec.native {
        add("--resume", native);
    }
    if let Some(model) = &spec.model {
        add("--model", model);
    }
    if let Some(effort) = &spec.effort {
        add("--effort", effort);
    }
    match spec.mode {
        Mode::ReadOnly => {
            add("--tools", READ_ONLY_TOOLS);
            arguments.push("--strict-mcp-config".into());
        }
        Mode::Supervised => add("--permission-mode", "manual"),
        Mode::AcceptEdits => add("--permission-mode", "acceptEdits"),
        Mode::Automatic => add("--permission-mode", "auto"),
        Mode::Full => add("--permission-mode", "bypassPermissions"),
    }
    arguments
}

enum Call {
    Send(String),
    Steer(String),
    Answer(String, Answer),
    Interrupt,
    Kill,
}

pub struct Handle {
    calls: mpsc::UnboundedSender<Call>,
}

impl Handle {
    fn call(&self, call: Call) -> Result<()> {
        self.calls.send(call).map_err(|_| anyhow!("Claude Code has ended"))
    }
}

impl Session for Handle {
    fn send(&mut self, text: &str) -> Result<()> {
        self.call(Call::Send(text.into()))
    }

    fn steer(&mut self, text: &str) -> Result<()> {
        self.call(Call::Steer(text.into()))
    }

    fn answer(&mut self, native: &str, answer: &Answer) -> Result<()> {
        self.call(Call::Answer(native.into(), answer.clone()))
    }

    fn interrupt(&mut self) -> Result<()> {
        self.call(Call::Interrupt)
    }

    fn kill(&mut self) {
        let _ = self.calls.send(Call::Kill);
    }
}

pub fn start(program: &Path, spec: &SessionSpec, events: Events, account: Shared) -> Result<Handle> {
    let mut command = Command::new(program);
    command
        .args(arguments(spec))
        .current_dir(&spec.workdir)
        // Set if the daemon was started from within Claude Code, which would change how it behaves.
        .env_remove("CLAUDECODE")
        .env_remove("CLAUDE_CODE_ENTRYPOINT")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    // Its own group, so that ending it reaches the commands it started.
    #[cfg(unix)]
    command.process_group(0);
    #[cfg(windows)]
    command.creation_flags(CREATE_NO_WINDOW);
    let child = command.spawn().with_context(|| {
        if spec.workdir.is_dir() {
            "Claude Code does not start".to_owned()
        } else {
            format!("the folder {} does not exist", spec.workdir.display())
        }
    })?;
    let (calls, inbox) = mpsc::unbounded_channel();
    let translator = Translator::new(spec.workdir.clone());
    tokio::spawn(run(child, translator, inbox, events, account));
    Ok(Handle { calls })
}

async fn run(
    mut child: Child,
    mut translator: Translator,
    mut inbox: mpsc::UnboundedReceiver<Call>,
    events: Events,
    account: Shared,
) {
    let pid = child.id();
    let (Some(mut stdin), Some(stdout), Some(stderr)) =
        (child.stdin.take(), child.stdout.take(), child.stderr.take())
    else {
        return;
    };
    let (lines, mut output) = mpsc::channel(64);
    tokio::spawn(read_lines(stdout, lines));
    let errors = tokio::spawn(tail(stderr));
    // Writing must not keep us from reading: Claude may wait for us to read before it reads on.
    let (writes, mut queue) = mpsc::unbounded_channel::<String>();
    tokio::spawn(async move {
        while let Some(line) = queue.recv().await {
            if stdin.write_all(line.as_bytes()).await.is_err() || stdin.flush().await.is_err() {
                return;
            }
        }
    });
    let _ = writes.send(protocol::control(INITIALIZE, "initialize"));
    let mut killed = false;
    loop {
        tokio::select! {
            call = inbox.recv(), if !killed => {
                let id = Uuid::now_v7().to_string();
                let line = match call {
                    Some(Call::Send(text)) => Some(translator.send(&id, &text)),
                    Some(Call::Steer(text)) => Some(translator.steer(&id, &text)),
                    Some(Call::Answer(native, answer)) => translator.answer(&native, &answer),
                    Some(Call::Interrupt) => Some(translator.interrupt(&id)),
                    Some(Call::Kill) | None => {
                        killed = true;
                        end(&mut child, pid);
                        None
                    }
                };
                if let Some(line) = line {
                    let _ = writes.send(line);
                }
            }
            line = output.recv() => {
                let Some(line) = line else { break };
                let Step { events: news, replies, models } = translator.read(&line);
                if let Some(models) = models {
                    lock(&account).models = models;
                }
                for reply in replies {
                    let _ = writes.send(reply);
                }
                for event in news {
                    if events.send(event).await.is_err() && !killed {
                        killed = true;
                        end(&mut child, pid);
                    }
                }
            }
        }
    }
    // The output is closed: the process has ended or is about to.
    drop(writes);
    let status = child.wait().await;
    let error = if killed {
        None
    } else {
        // What it left running belongs to a session that is gone.
        end(&mut child, pid);
        let said = errors.await.unwrap_or_default();
        Some(match (said.trim(), status) {
            ("", Ok(status)) => format!("Claude Code ended unexpectedly ({status})"),
            ("", Err(error)) => format!("Claude Code ended unexpectedly ({error})"),
            (said, _) => said.to_owned(),
        })
    };
    let _ = events.send(ProviderEvent::Exited { error }).await;
}

/// Ends the process and everything it started.
fn end(child: &mut Child, pid: Option<u32>) {
    #[cfg(unix)]
    if let Some(pid) = pid {
        // The group keeps its number while any of its processes lives, so this cannot hit another one.
        let _ = std::process::Command::new("kill")
            .args(["-KILL", "--", &format!("-{pid}")])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    #[cfg(windows)]
    if let Some(pid) = pid.filter(|_| child.id().is_some()) {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .creation_flags(CREATE_NO_WINDOW)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = child.start_kill();
}

async fn read_lines(output: impl AsyncRead + Unpin, lines: mpsc::Sender<String>) {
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
                log::warn!("skipped a line of Claude Code that was too long");
            } else if lines.send(String::from_utf8_lossy(&line).into_owned()).await.is_err() {
                return;
            }
            line.clear();
            skipping = false;
        }
    }
}

/// The end of the error output. Reads all of it, so that the process never waits for us.
async fn tail(mut output: impl AsyncRead + Unpin) -> String {
    let mut kept = Vec::new();
    let mut bytes = [0; 1024];
    while let Ok(read @ 1..) = output.read(&mut bytes).await {
        kept.extend_from_slice(&bytes[..read]);
        let extra = kept.len().saturating_sub(ERROR_OUTPUT);
        kept.drain(..extra);
    }
    String::from_utf8_lossy(&kept).into_owned()
}
