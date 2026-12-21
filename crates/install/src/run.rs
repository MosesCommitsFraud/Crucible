//! Runs a tool that installs or updates something.

use std::collections::VecDeque;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use crucible_agent::process::quiet;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::Command;

/// The last lines are kept to say why it failed.
const KEPT: usize = 200;
/// A longer line helps nobody.
const LONG: usize = 200;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub(crate) program: PathBuf,
    pub(crate) arguments: Vec<String>,
    /// Set, or taken away.
    pub(crate) variables: Vec<(&'static str, Option<String>)>,
    /// How a user would type it.
    pub shown: String,
}

impl Run {
    pub(crate) fn new(program: impl AsRef<Path>, arguments: &[&str]) -> Self {
        let program = program.as_ref();
        let word = |it: &str| if it.contains([' ', '\'']) { format!("\"{it}\"") } else { it.to_owned() };
        let words = std::iter::once(word(&program.to_string_lossy()));
        let shown: Vec<String> = words.chain(arguments.iter().map(|it| word(it))).collect();
        Self {
            program: program.into(),
            arguments: arguments.iter().map(|it| (*it).into()).collect(),
            variables: Vec::new(),
            shown: shown.join(" "),
        }
    }

    pub(crate) fn with(mut self, name: &'static str, value: &str) -> Self {
        self.variables.push((name, Some(value.into())));
        self
    }

    pub(crate) fn without(mut self, name: &'static str) -> Self {
        self.variables.push((name, None));
        self
    }
}

pub(crate) fn command(program: impl AsRef<OsStr>) -> std::process::Command {
    let mut command = std::process::Command::new(program);
    quiet(&mut command);
    command
}

/// Ends when the tool does and never stops it, because half an installation is worse than a slow one. `said` gets
/// its lines, and the error is the one that tells why it failed.
pub async fn run(run: &Run, said: impl Fn(&str)) -> Result<(), String> {
    let mut command: Command = command(&run.program).into();
    command.args(&run.arguments).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    if let Some(home) = std::env::home_dir() {
        command.current_dir(home);
    }
    for (name, value) in &run.variables {
        match value {
            Some(value) => command.env(name, value),
            None => command.env_remove(name),
        };
    }
    let mut child = command.spawn().map_err(|error| error.to_string())?;
    let (out, err) = tokio::join!(read(child.stdout.take(), &said), read(child.stderr.take(), &said));
    let status = child.wait().await.map_err(|error| error.to_string())?;
    if status.success() {
        return Ok(());
    }
    Err(reason(&err).or_else(|| reason(&out)).unwrap_or_else(|| status.to_string()))
}

/// The lines a tool prints. One that draws its progress over the same line counts as many.
async fn read(from: Option<impl AsyncRead + Unpin>, said: &impl Fn(&str)) -> VecDeque<String> {
    let (mut kept, mut rest) = (VecDeque::new(), Vec::new());
    let Some(mut from) = from else { return kept };
    let mut chunk = vec![0; 8 * 1024];
    let mut line = |bytes: &[u8]| {
        let line = tidy(&String::from_utf8_lossy(bytes));
        if line.is_empty() {
            return;
        }
        said(&line);
        if kept.len() == KEPT {
            kept.pop_front();
        }
        kept.push_back(line);
    };
    while let Ok(count @ 1..) = from.read(&mut chunk).await {
        rest.extend_from_slice(&chunk[..count]);
        while let Some(end) = rest.iter().position(|it| b"\r\n".contains(it)) {
            line(&rest[..end]);
            rest.drain(..=end);
        }
    }
    line(&rest);
    kept
}

/// Without colours and other orders to a terminal.
fn tidy(line: &str) -> String {
    let (mut plain, mut signs) = (String::new(), line.chars());
    while let Some(sign) = signs.next() {
        if sign == '\u{1b}' {
            if signs.next() == Some('[') {
                signs.by_ref().find(|it| ('@'..='~').contains(it));
            }
        } else if plain.chars().count() < LONG {
            plain.push(if sign.is_control() { ' ' } else { sign });
        }
    }
    plain.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The line that says most about an error. npm says it after a code and before much else.
fn reason(lines: &VecDeque<String>) -> Option<String> {
    let npm = |it: &&String| it.starts_with("npm error ") || it.starts_with("npm ERR! ");
    let details = ["code", "syscall", "path", "dest", "errno", "file", "A complete log"];
    let detail = |it: &str| details.iter().any(|detail| it.starts_with(detail));
    let said = lines.iter().filter(npm).filter_map(|it| it.splitn(3, ' ').nth(2));
    let told = said.into_iter().find(|it| !detail(it)).map(str::to_owned);
    let error = |it: &&String| {
        let it = it.to_lowercase();
        it.contains("error") || it.contains("fail")
    };
    told.or_else(|| lines.iter().rev().find(error).or(lines.back()).cloned())
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    fn shell(script: &str) -> Run {
        if cfg!(windows) { Run::new("cmd", &["/c", script]) } else { Run::new("/bin/sh", &["-c", script]) }
    }

    #[tokio::test]
    async fn a_run_tells_its_lines_and_why_it_failed() {
        let lines = RefCell::new(Vec::new());
        let said = |line: &str| lines.borrow_mut().push(line.to_owned());
        assert_eq!(run(&shell("echo one&& echo two"), said).await, Ok(()));
        assert_eq!(*lines.borrow(), ["one", "two"]);
        let failed = run(&shell("echo Error: no space&& echo Try again&& exit 3"), |_| {}).await;
        assert_eq!(failed, Err("Error: no space".into()));
        assert!(run(&Run::new("no-such-program-here", &[]), |_| {}).await.is_err());
    }

    #[tokio::test]
    async fn variables_are_set_and_taken_away() {
        let show = if cfg!(windows) { "echo %ONE%" } else { "echo $ONE" };
        let lines = RefCell::new(Vec::new());
        let set = shell(show).with("ONE", "here").without("PATHEXT");
        run(&set, |line| lines.borrow_mut().push(line.to_owned())).await.unwrap();
        assert_eq!(*lines.borrow(), ["here"]);
    }

    #[test]
    fn the_line_that_helps_is_found() {
        let lines = |text: &str| text.lines().map(str::to_owned).collect::<VecDeque<_>>();
        let npm = "npm error code EACCES\nnpm error syscall mkdir\nnpm error Error: EACCES: permission denied\n\
                   npm error A complete log of this run can be found in: a.log";
        assert_eq!(reason(&lines(npm)).as_deref(), Some("Error: EACCES: permission denied"));
        assert_eq!(
            reason(&lines("Download failed: 404\nTry the doctor")).as_deref(),
            Some("Download failed: 404")
        );
        assert_eq!(reason(&lines("a\nb")).as_deref(), Some("b"));
        assert_eq!(reason(&lines("")), None);
    }

    #[test]
    fn lines_lose_what_is_for_a_terminal() {
        assert_eq!(tidy("\u{1b}[32m  50 %\u{1b}[0m\tdone"), "50 % done");
        assert_eq!(tidy(&"a".repeat(500)).len(), LONG);
    }
}
