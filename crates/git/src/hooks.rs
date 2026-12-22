//! What the user's hooks do and say while a commit or a push waits for them.

use std::io::{Read, Seek, SeekFrom};
use std::process::{Output, Stdio};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use anyhow::{Context, Result};
use tempfile::NamedTempFile;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWriteExt, BufReader};
use tokio::process::Command;

/// How often it is looked whether another hook runs. Git writes that to a file.
const LOOK: Duration = Duration::from_millis(100);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Heard {
    /// This hook began, such as `pre-commit`.
    Hook(String),
    /// The one that began last ended.
    HookEnded,
    /// A line of what is said meanwhile.
    Said(String),
}

/// Is told what happens.
pub type Ear<'a> = &'a (dyn Fn(Heard) + Send + Sync);

/// Hears nothing.
pub fn nobody(_: Heard) {}

/// Runs a command of Git to its end like [`Command::output`], and tells of its hooks as they come and go. `input` is
/// what it reads.
pub(crate) async fn heard(mut command: Command, input: Option<&str>, ear: Ear<'_>) -> Result<Output> {
    // Without a file only the names of the hooks are missing.
    let trace = NamedTempFile::new().ok().map(Trace::of);
    if let Some(trace) = &trace {
        command.env("GIT_TRACE2_EVENT", trace.file.path());
    }
    let trace = Mutex::new(trace);
    let look = || trace.lock().unwrap_or_else(PoisonError::into_inner).iter_mut().for_each(|it| it.look(ear));
    // A hook may speak before the next look. Its name comes first.
    let said = |it| {
        look();
        ear(it);
    };
    if input.is_some() {
        command.stdin(Stdio::piped());
    }
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn().context("could not run git")?;
    let (stdout, stderr) = (child.stdout.take(), child.stderr.take());
    let stdin = child.stdin.take();
    let write = async {
        if let (Some(mut stdin), Some(input)) = (stdin, input) {
            // If it ended early, what it says about that tells more.
            let _ = stdin.write_all(input.as_bytes()).await;
        }
    };
    let reading = async {
        let ((), stdout, stderr, status) =
            tokio::join!(write, lines(stdout, &said), lines(stderr, &said), child.wait());
        (stdout, stderr, status)
    };
    tokio::pin!(reading);
    let (stdout, stderr, status) = loop {
        tokio::select! {
            ended = &mut reading => break ended,
            () = tokio::time::sleep(LOOK) => look(),
        }
    };
    // Git may end before the next look, right after its last hook.
    look();
    Ok(Output { status: status.context("could not run git")?, stdout, stderr })
}

/// All that comes, and each line of it to `ear` at once.
async fn lines(from: Option<impl AsyncRead + Unpin>, ear: Ear<'_>) -> Vec<u8> {
    let mut all = Vec::new();
    let Some(from) = from else { return all };
    let mut from = BufReader::new(from);
    loop {
        let begin = all.len();
        // What cannot be read any more ends it like the end does.
        if !matches!(from.read_until(b'\n', &mut all).await, Ok(1..)) {
            return all;
        }
        let line = String::from_utf8_lossy(&all[begin..]);
        // A line that is written over again and again counts as it is last.
        let line = plain(line.trim_end().rsplit('\r').next().unwrap_or_default());
        if !line.is_empty() {
            ear(Heard::Said(line));
        }
    }
}

/// Without what only colors it in a terminal.
fn plain(line: &str) -> String {
    let mut plain = String::with_capacity(line.len());
    let mut rest = line.chars().peekable();
    while let Some(letter) = rest.next() {
        if letter == '\u{1b}' {
            if rest.next_if_eq(&'[').is_some() {
                let _ = rest.by_ref().find(|it| ('@'..='~').contains(it));
            }
        } else if letter == '\t' {
            plain.push(' ');
        } else if !letter.is_control() {
            plain.push(letter);
        }
    }
    plain.trim().to_owned()
}

/// What Git writes down about the programs it starts, one JSON object in each line.
struct Trace {
    file: NamedTempFile,
    read: u64,
    /// The start of a line that is not whole yet.
    rest: Vec<u8>,
    /// The hook that runs, as Git numbers it.
    runs: Option<(String, u64)>,
}

impl Trace {
    fn of(file: NamedTempFile) -> Self {
        Self { file, read: 0, rest: Vec::new(), runs: None }
    }

    fn look(&mut self, ear: Ear<'_>) {
        let from = SeekFrom::Start(self.read);
        let mut new = Vec::new();
        let Ok(mut file) = self.file.reopen() else { return };
        if file.seek(from).and_then(|_| file.read_to_end(&mut new)).is_err() {
            return;
        }
        self.read += new.len() as u64;
        self.rest.extend(new);
        while let Some(end) = self.rest.iter().position(|it| *it == b'\n') {
            let line: Vec<u8> = self.rest.drain(..=end).collect();
            self.event(&line, ear);
        }
    }

    fn event(&mut self, line: &[u8], ear: Ear<'_>) {
        let Ok(event) = serde_json::from_slice::<serde_json::Value>(line) else { return };
        // A program of Git in the hook writes here too, and numbers its own from the start.
        let said = |name: &str| event[name].as_str().map(str::to_owned);
        let (Some(by), Some(child)) = (said("sid"), event["child_id"].as_u64()) else { return };
        match said("event").as_deref() {
            Some("child_start") if said("child_class").as_deref() == Some("hook") => {
                let Some(name) = said("hook_name") else { return };
                self.runs = Some((by, child));
                ear(Heard::Hook(name));
            }
            Some("child_exit") if self.runs.as_ref() == Some(&(by, child)) => {
                self.runs = None;
                ear(Heard::HookEnded);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::commit_all;
    use crate::tests::repository_in;

    #[test]
    fn colors_are_left_out() {
        assert_eq!(plain("\u{1b}[1;32m✓\u{1b}[0m all\tgood\u{7}"), "✓ all good");
        assert_eq!(plain("\u{1b}[2K"), "");
    }

    #[tokio::test]
    async fn a_commit_tells_which_hook_runs_and_what_it_says() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path();
        repository_in(folder).await;
        let hook = folder.join(".git/hooks/pre-commit");
        std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
        // It speaks at once, starts another Git, whose own programs are no hooks of this commit, and waits to be seen.
        let script = "#!/bin/sh\necho 'begins' >&2\ngit status >/dev/null\nsleep 1\necho 'checking file' >&2\nsleep 1\n";
        std::fs::write(&hook, script).unwrap();
        #[cfg(unix)]
        std::fs::set_permissions(&hook, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        std::fs::write(folder.join("file"), "two").unwrap();
        let told = Mutex::new(Vec::new());
        commit_all(folder, "Change it", &|it| told.lock().unwrap().push(it)).await.unwrap();
        let hook = Heard::Hook("pre-commit".into());
        assert_eq!(
            told.into_inner().unwrap(),
            [hook, Heard::Said("begins".into()), Heard::Said("checking file".into()), Heard::HookEnded]
        );
    }
}
