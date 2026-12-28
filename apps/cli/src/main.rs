//! `crucible`: asks the daemon from the command line. It speaks the same protocol as the app and never
//! starts a daemon on its own.

use std::process::ExitCode;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use crucible_client::{Client, ClientError, Profile};
use crucible_proto::message::Status;
use crucible_proto::{BuildFolder, Call, Reply};

mod mcp;

const HELP: &str = "\
Usage: crucible <command>

  status [--json]     Show whether the daemon runs and what it is doing
  logs [--lines <n>]  Show the end of the daemon's log (default: 50)
  storage [--json]    Show the build folders of all projects and worktrees
  storage clean <path>
                      Delete one of them; the next build takes longer
  stop                Stop the daemon; running turns are interrupted
  mcp                 Serve Crucible's own tools to an agent over MCP (stdio);
                      only for agents that Crucible started

The daemon of another data folder is reached with CRUCIBLE_DATA.";

/// The exit code when the daemon does not run, so that scripts can tell it from an error.
const NOT_RUNNING: u8 = 3;
const PATIENCE: Duration = Duration::from_secs(10);
/// Hundreds of gigabytes in small files take their time.
const MEASURING: Duration = Duration::from_secs(30 * 60);

#[derive(Debug, PartialEq)]
enum Action {
    Help,
    Version,
    Status { json: bool },
    Logs { lines: u32 },
    Storage { json: bool },
    Clean { path: String },
    Stop,
    Mcp,
}

fn parse(arguments: &[String]) -> Result<Action> {
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    Ok(match arguments[..] {
        [] | ["help" | "--help" | "-h"] => Action::Help,
        ["--version" | "-V"] => Action::Version,
        ["status"] => Action::Status { json: false },
        ["status", "--json"] => Action::Status { json: true },
        ["logs"] => Action::Logs { lines: 50 },
        ["logs", "--lines" | "-n", lines] => Action::Logs {
            lines: lines.parse().with_context(|| format!("\"{lines}\" is not a number of lines"))?,
        },
        ["storage"] => Action::Storage { json: false },
        ["storage", "--json"] => Action::Storage { json: true },
        ["storage", "clean", path] => {
            Action::Clean { path: std::path::absolute(path)?.to_string_lossy().into_owned() }
        }
        ["stop"] => Action::Stop,
        ["mcp"] => Action::Mcp,
        _ => bail!("unknown command: {}\n\n{HELP}", arguments.join(" ")),
    })
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match run(&arguments).await {
        Ok(code) => code,
        Err(error) => {
            eprintln!("crucible: {error:#}");
            ExitCode::FAILURE
        }
    }
}

async fn run(arguments: &[String]) -> Result<ExitCode> {
    let action = parse(arguments)?;
    let call = match &action {
        Action::Help => {
            println!("{HELP}");
            return Ok(ExitCode::SUCCESS);
        }
        Action::Version => {
            println!("crucible {}", env!("CARGO_PKG_VERSION"));
            return Ok(ExitCode::SUCCESS);
        }
        Action::Status { .. } => Call::Status,
        Action::Logs { lines } => Call::Logs { lines: *lines },
        Action::Storage { .. } => Call::Storage,
        Action::Clean { path } => Call::CleanStorage { path: path.clone() },
        Action::Stop => Call::Shutdown,
        Action::Mcp => {
            mcp::serve().await?;
            return Ok(ExitCode::SUCCESS);
        }
    };
    let (client, _updates) = Client::start(&Profile::from_environment()?, "crucible");
    let patience = match action {
        Action::Storage { .. } | Action::Clean { .. } => MEASURING,
        _ => PATIENCE,
    };
    let reply =
        tokio::time::timeout(patience, client.call(call)).await.context("the daemon does not answer")?;
    let reply = match reply {
        Err(ClientError::Disconnected) => {
            eprintln!("The daemon is not running.");
            return Ok(ExitCode::from(NOT_RUNNING));
        }
        reply => reply?,
    };
    match reply {
        Reply::Status(status) if action == (Action::Status { json: true }) => {
            println!("{}", serde_json::to_string_pretty(&status)?);
        }
        Reply::Status(status) => print!("{}", describe(&status, now())),
        Reply::Logs { lines } => lines.iter().for_each(|line| println!("{line}")),
        Reply::Storage(found) if action == (Action::Storage { json: true }) => {
            println!("{}", serde_json::to_string_pretty(&found.folders)?);
        }
        Reply::Storage(found) => print!("{}", list(&found.folders)),
        Reply::Cleaned { bytes } => println!("Deleted, {} are free again.", size(bytes)),
        Reply::ShuttingDown => println!("The daemon is stopping."),
        _ => bail!("the daemon gave an unexpected answer"),
    }
    Ok(ExitCode::SUCCESS)
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_millis() as u64)
}

fn describe(status: &Status, now: u64) -> String {
    let minutes = now.saturating_sub(status.started) / 60_000;
    let uptime = match (minutes / 1440, minutes / 60 % 24, minutes % 60) {
        (0, 0, minutes) => format!("{minutes} min"),
        (0, hours, minutes) => format!("{hours} h {minutes} min"),
        (days, hours, _) => format!("{days} d {hours} h"),
    };
    format!(
        "crucibled {} (pid {}), running for {uptime}\nThreads:        {}\nActive turns:   {}\nOpen requests:  {}\nTerminals:      {}\n",
        status.version,
        status.pid,
        status.threads,
        status.active_turns,
        status.open_requests,
        status.terminals
    )
}

fn list(folders: &[BuildFolder]) -> String {
    let mut lines: String = folders
        .iter()
        .map(|it| {
            let kept = it.kept.as_ref().map(|it| format!("  (stays: {it})")).unwrap_or_default();
            let parts = it.parts.iter().map(|it| format!("{:>10}    {}\n", size(it.bytes), it.path));
            format!("{:>10}  {}{kept}\n{}", size(it.bytes), it.path, parts.collect::<String>())
        })
        .collect();
    let total = folders.iter().map(|it| it.bytes).sum();
    lines.push_str(&format!("{:>10}  in {} build folders\n", size(total), folders.len()));
    lines
}

fn size(bytes: u64) -> String {
    let bytes = bytes as f64;
    if bytes >= 1e9 { format!("{:.1} GB", bytes / 1e9) } else { format!("{:.1} MB", bytes / 1e6) }
}

#[cfg(test)]
mod tests {
    use crucible_proto::{Failure, FailureKind};

    use super::*;

    fn parsed(line: &str) -> Result<Action> {
        parse(&line.split_whitespace().map(str::to_owned).collect::<Vec<_>>())
    }

    #[test]
    fn commands_are_recognised_and_mistakes_refused() {
        assert_eq!(parsed("").unwrap(), Action::Help);
        assert_eq!(parsed("status --json").unwrap(), Action::Status { json: true });
        assert_eq!(parsed("logs -n 5").unwrap(), Action::Logs { lines: 5 });
        for wrong in ["logs -n many", "logs --lines", "stop now", "start"] {
            assert!(parsed(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn the_uptime_has_two_units() {
        let status = Status {
            version: "1.0.0".into(),
            pid: 7,
            started: 0,
            threads: 2,
            active_turns: 1,
            open_requests: 0,
            terminals: 0,
            agents_paused: false,
            tasks_at_once: 6,
            held: 0,
        };
        for (minutes, text) in [(3, "for 3 min\n"), (125, "for 2 h 5 min\n"), (3000, "for 2 d 2 h\n")] {
            assert!(describe(&status, minutes * 60_000).contains(text), "{text}");
        }
    }

    #[test]
    fn build_folders_are_listed_with_why_they_stay() {
        assert_eq!(parsed("storage --json").unwrap(), Action::Storage { json: true });
        assert!(matches!(parsed("storage clean target").unwrap(), Action::Clean { path } if path.len() > 6));
        assert!(parsed("storage clean").is_err());
        let folder = |path: &str, bytes, kept: Option<&str>| BuildFolder {
            path: path.into(),
            owner: String::new(),
            project: None,
            threads: Vec::new(),
            bytes,
            used: None,
            changed: false,
            kept: kept.map(|it| Failure::new(FailureKind::Conflict, it)),
            parts: Vec::new(),
        };
        let mut folders =
            [folder("/a/target", 2_100_000_000, Some("a build is running")), folder("/b", 5_000_000, None)];
        assert_eq!(
            list(&folders),
            "    2.1 GB  /a/target  (stays: a build is running)\n    5.0 MB  /b\n    2.1 GB  in 2 build folders\n"
        );
        let part = |path: &str, bytes| crucible_proto::BuildPart {
            path: path.into(),
            threads: Vec::new(),
            bytes,
            used: None,
            kept: None,
        };
        folders[1].parts = vec![part("/b/alt", 3_000_000), part("/b/debug", 2_000_000)];
        assert_eq!(list(&folders[1..]).lines().nth(1), Some("    3.0 MB    /b/alt"));
    }
}
