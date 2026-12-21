//! The one llama-server that Crucible started on this computer, with the last lines it wrote.

use std::collections::VecDeque;
use std::path::Path;
use std::process::Stdio;
use std::sync::{Arc, Mutex};

use crucible_proto::{LlamaRunning, LlamaStart};
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::process::{Child, Command};

/// How many lines of its log are kept.
const LINES: usize = 50;

struct Run {
    start: LlamaStart,
    child: Child,
    log: Arc<Mutex<VecDeque<String>>>,
}

static RUNNING: Mutex<Option<Run>> = Mutex::new(None);

/// Why it cannot start so, if it cannot.
pub fn check(start: &LlamaStart) -> Result<(), String> {
    let model = Path::new(&start.model);
    if !model.extension().is_some_and(|it| it.eq_ignore_ascii_case("gguf")) {
        return Err(format!("{} is no GGUF file", start.model));
    }
    if !model.is_file() {
        return Err(format!("there is no file {}", start.model));
    }
    if !(512..=1_048_576).contains(&start.context) {
        return Err(format!("{} tokens of context is no size llama-server takes", start.context));
    }
    if start.port != 0 && start.port < 1024 {
        return Err(format!("port {} is reserved for the system", start.port));
    }
    Ok(())
}

/// What llama-server is started with. It listens on this computer only.
pub fn arguments(start: &LlamaStart) -> Vec<String> {
    [
        "-m",
        &start.model,
        "-c",
        &start.context.to_string(),
        "-ngl",
        &start.gpu_layers.to_string(),
        "--host",
        "127.0.0.1",
        "--port",
        &start.port.to_string(),
    ]
    .map(str::to_owned)
    .to_vec()
}

/// The first port from `from` on that nothing on this computer listens on.
fn free_port(from: u16) -> Option<u16> {
    (from..from.saturating_add(50)).find(|it| std::net::TcpListener::bind(("127.0.0.1", *it)).is_ok())
}

pub fn start(mut start: LlamaStart) -> Result<(), String> {
    check(&start)?;
    if start.port == 0 {
        start.port = free_port(8080).ok_or("no port from 8080 to 8129 is free")?;
    }
    let mut running = RUNNING.lock().map_err(|_| "llama-server is out of reach".to_owned())?;
    if let Some(run) = running.as_mut()
        && run.child.try_wait().ok().flatten().is_none()
    {
        return Err(format!("llama-server already runs with {}", run.start.model));
    }
    let mut command = Command::new("llama-server");
    command.args(arguments(&start)).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    // It ends with the daemon.
    command.kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let mut child = command.spawn().map_err(|error| format!("llama-server did not start: {error}"))?;
    let log = Arc::new(Mutex::new(VecDeque::new()));
    if let Some(out) = child.stdout.take() {
        tokio::spawn(keep(out, log.clone()));
    }
    if let Some(out) = child.stderr.take() {
        tokio::spawn(keep(out, log.clone()));
    }
    *running = Some(Run { start, child, log });
    Ok(())
}

pub async fn stop() -> Result<(), String> {
    let run = RUNNING.lock().map_err(|_| "llama-server is out of reach".to_owned())?.take();
    let Some(mut run) = run else { return Err("llama-server does not run".into()) };
    run.child.kill().await.map_err(|error| format!("llama-server did not stop: {error}"))
}

/// What runs, or ran last and how it ended.
pub fn running() -> Option<LlamaRunning> {
    let mut running = RUNNING.lock().ok()?;
    let run = running.as_mut()?;
    let ended = match run.child.try_wait() {
        Ok(Some(status)) => Some(match status.code() {
            Some(code) => format!("ended with code {code}"),
            None => "ended".to_owned(),
        }),
        Ok(None) => None,
        Err(error) => Some(error.to_string()),
    };
    let log = run.log.lock().map(|it| it.iter().cloned().collect()).unwrap_or_default();
    Some(LlamaRunning { start: run.start.clone(), pid: run.child.id(), ended, log })
}

async fn keep(out: impl AsyncRead + Unpin, log: Arc<Mutex<VecDeque<String>>>) {
    let mut lines = BufReader::new(out).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        if let Ok(mut log) = log.lock() {
            remember(&mut log, line);
        }
    }
}

fn remember(log: &mut VecDeque<String>, line: String) {
    if log.len() == LINES {
        log.pop_front();
    }
    log.push_back(line);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wish(model: &str) -> LlamaStart {
        LlamaStart { model: model.into(), context: 8192, gpu_layers: 999, port: 8080, free_gpu: false }
    }

    #[test]
    fn only_a_gguf_file_that_is_there_starts() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("model.gguf");
        std::fs::write(&file, b"").unwrap();
        let file = file.to_string_lossy().into_owned();
        check(&wish(&file)).unwrap();
        assert!(check(&wish("model.bin")).is_err());
        assert!(check(&wish(&dir.path().join("gone.gguf").to_string_lossy())).is_err());
        assert!(check(&LlamaStart { port: 80, ..wish(&file) }).is_err());
        assert!(check(&LlamaStart { context: 10, ..wish(&file) }).is_err());
    }

    #[test]
    fn a_port_in_use_is_passed_over() {
        let taken = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = taken.local_addr().unwrap().port();
        assert_ne!(free_port(port), Some(port));
    }

    #[test]
    fn it_listens_on_this_computer_only() {
        let said = arguments(&wish("m.gguf")).join(" ");
        assert_eq!(said, "-m m.gguf -c 8192 -ngl 999 --host 127.0.0.1 --port 8080");
    }

    #[test]
    fn its_log_keeps_the_last_lines() {
        let mut log = VecDeque::new();
        for at in 0..LINES + 5 {
            remember(&mut log, at.to_string());
        }
        assert_eq!(log.len(), LINES);
        assert_eq!(log.front().map(String::as_str), Some("5"));
    }
}
