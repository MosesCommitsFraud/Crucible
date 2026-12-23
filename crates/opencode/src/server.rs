//! One `opencode serve` process for each session, and the task that looks after it.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use crucible_agent::process::{
    Call, Handle, Running, SharedAccount, Step, end, ended, read_lines, spawn, tail,
};
use crucible_agent::{Events, ProviderEvent, Session, SessionSpec};
use tokio::process::{Child, Command};
use tokio::sync::mpsc;

use crate::Way;
use crate::http::{Ask, Place};
use crate::talk::Talk;

const NAME: &str = "OpenCode";
/// Longer than this no start takes, not even the first one after an update.
const PATIENCE: Duration = Duration::from_secs(60);
/// What a server says once it can be asked.
const LISTENING: &str = "server listening on http://";
pub const EVENTS: &str = "/api/event";

/// The server's own login. It lives as long as the process and is written nowhere.
fn password() -> String {
    // Each has 74 random bits.
    format!("{}{}", uuid::Uuid::now_v7().simple(), uuid::Uuid::now_v7().simple())
}

fn command(way: &Way, folder: &Path, environment: Vec<(&'static str, String)>) -> (Command, String) {
    let password = password();
    let mut command = way.command();
    command.args(["serve", "--hostname=127.0.0.1", "--port=0"]).args(&way.arguments);
    command.current_dir(folder).envs(environment);
    command.env("OPENCODE_PASSWORD", &password).env_remove("OPENCODE_SERVER_PASSWORD");
    (command, password)
}

/// Host and port, if this line says them.
fn address(line: &str) -> Option<&str> {
    let start = line.find(LISTENING)? + LISTENING.len();
    line[start..].split(|it: char| it.is_whitespace() || it == '/').next().filter(|it| !it.is_empty())
}

pub fn open(
    way: &Way,
    environment: Vec<(&'static str, String)>,
    spec: SessionSpec,
    events: Events,
    account: SharedAccount,
) -> Result<Box<dyn Session>> {
    let (command, password) = command(way, &spec.workdir, environment);
    let child = spawn(command, NAME)?;
    let (handle, inbox, busy) = Handle::new(NAME, &child);
    tokio::spawn(run(child, password, Talk::new(spec), inbox, events, account, busy));
    Ok(Box::new(handle))
}

async fn run(
    mut child: Child,
    password: String,
    mut talk: Talk,
    mut inbox: mpsc::UnboundedReceiver<Call>,
    events: Events,
    account: SharedAccount,
    busy: Arc<AtomicBool>,
) {
    let pid = child.id();
    let (Some(stdout), Some(stderr)) = (child.stdout.take(), child.stderr.take()) else { return };
    let (lines, mut output) = mpsc::channel(64);
    tokio::spawn(read_lines(stdout, lines, NAME));
    let errors = tokio::spawn(tail(stderr));
    let (asks, queue) = mpsc::unbounded_channel::<Ask>();
    let mut queue = Some(queue);
    let (answered, mut answers) = mpsc::unbounded_channel();
    let (said, mut news) = mpsc::channel(256);
    let (mut said, mut answered) = (Some(said), Some(answered));
    let ask = |all: Vec<Ask>| all.into_iter().for_each(|it| drop(asks.send(it)));
    let late = tokio::time::sleep(PATIENCE);
    tokio::pin!(late);
    let (mut listening, mut greeted, mut killed) = (false, false, false);
    let (mut reason, mut gone) = (None, false);
    loop {
        let step = tokio::select! {
            call = inbox.recv(), if !killed => {
                match call {
                    Some(Call::Send(prompt)) => ask(talk.send(prompt)),
                    Some(Call::Steer(prompt)) => ask(talk.steer(prompt)),
                    Some(Call::Answer(native, answer)) => ask(talk.answer(&native, &answer)),
                    Some(Call::Interrupt) => ask(talk.interrupt()),
                    Some(Call::StopBackground(id)) => ask(talk.stop_background(&id)),
                    Some(Call::Kill) | None => {
                        killed = true;
                        end(&mut child, pid);
                    }
                }
                continue;
            }
            line = output.recv() => {
                let Some(line) = line else { break };
                if let Some(address) = address(&line)
                    && let (Some(said), Some(queue), Some(answered)) = (said.take(), queue.take(), answered.take())
                {
                    listening = true;
                    let place = Place::new(address, &password);
                    tokio::spawn(work(place.clone(), queue, answered));
                    tokio::spawn(async move {
                        if let Err(error) = place.events(EVENTS, said).await {
                            log::warn!("OpenCode's events ended: {error:#}");
                        }
                    });
                }
                continue;
            }
            () = &mut late, if !greeted && !killed => {
                Step { fatal: Some("OpenCode takes too long to start".into()), ..Step::default() }
            }
            Some((id, answer)) = answers.recv() => talk.answered(id, answer),
            event = news.recv(), if listening => match event {
                // Nothing said before this could be missed, so now is the time to begin.
                Some(_) if !std::mem::replace(&mut greeted, true) => {
                    ask(talk.start());
                    continue;
                }
                Some(event) => talk.event(&event),
                None => {
                    listening = false;
                    let gone = || "OpenCode stopped telling what it does".to_owned();
                    // Most likely it has ended, and that says more.
                    let quick = Duration::from_secs(2);
                    if tokio::time::timeout(quick, child.wait()).await.is_ok() || killed {
                        continue;
                    }
                    Step { fatal: Some(gone()), ..Step::default() }
                }
            },
        };
        busy.store(talk.busy(), Ordering::Relaxed);
        if let Some(models) = step.models {
            account.lock().models = models;
        }
        ask(step.replies);
        for event in step.events {
            if events.send(event).await.is_err() && !killed {
                killed = true;
                end(&mut child, pid);
            }
        }
        if step.fatal.is_some() && !killed {
            (reason, gone) = (step.fatal, step.lost);
            break;
        }
    }
    let error = if killed || reason.is_some() {
        end(&mut child, pid);
        let _ = child.wait().await;
        reason
    } else {
        let status = child.wait().await;
        end(&mut child, pid);
        Some(ended(NAME, &errors.await.unwrap_or_default(), status))
    };
    let end = if gone { ProviderEvent::Lost { error } } else { ProviderEvent::Exited { error } };
    let _ = events.send(end).await;
}

type Answers = mpsc::UnboundedSender<(u64, Result<serde_json::Value, String>)>;

/// Asks one thing after the other, as each may rest on the one before.
async fn work(place: Place, mut queue: mpsc::UnboundedReceiver<Ask>, answered: Answers) {
    while let Some(ask) = queue.recv().await {
        if ask.apart {
            let (place, answered) = (place.clone(), answered.clone());
            tokio::spawn(async move {
                let answer = place.ask(&ask).await;
                let _ = answered.send((ask.id, answer));
            });
            continue;
        }
        let answer = place.ask(&ask).await;
        if answered.send((ask.id, answer)).is_err() {
            return;
        }
    }
}

/// Starts a server outside any project, only to ask it something. How long that takes is up to the question.
pub async fn with<T>(
    way: &Way,
    environment: Vec<(&'static str, String)>,
    question: impl AsyncFnOnce(Place) -> T,
) -> Result<T> {
    let (command, password) = command(way, &std::env::temp_dir(), environment);
    let mut running = Running::new(spawn(command, NAME)?);
    let child = &mut running.child;
    let stdout = child.stdout.take().context("OpenCode has no output")?;
    let errors = tokio::spawn(tail(child.stderr.take().context("OpenCode has no output")?));
    let (lines, mut output) = mpsc::channel(64);
    tokio::spawn(read_lines(stdout, lines, NAME));
    let listening = async {
        while let Some(line) = output.recv().await {
            if let Some(address) = address(&line) {
                return Ok(Place::new(address, &password));
            }
        }
        bail!("{}", ended(NAME, &errors.await.unwrap_or_default(), child.wait().await))
    };
    let place = tokio::time::timeout(PATIENCE, listening).await;
    let place = place.unwrap_or_else(|_| bail!("OpenCode takes too long to start"))?;
    Ok(question(place).await)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_server_says_where_it_listens() {
        assert_eq!(address("server listening on http://127.0.0.1:4096"), Some("127.0.0.1:4096"));
        assert_eq!(address("opencode server listening on http://127.0.0.1:1/ \r"), Some("127.0.0.1:1"));
        assert_eq!(address("Warning: no password"), None);
    }
}
