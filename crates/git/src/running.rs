//! Runs Git to its end, but not forever.

use std::process::{ExitStatus, Output, Stdio};
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use tokio::io::{AsyncReadExt, copy, sink};
use tokio::process::{Child, Command};

/// Long enough for a large repository on a slow disk. A filter, a helper or a drive in the network that never answers
/// must not hold up a thread for good.
pub(crate) const LONGEST: Duration = Duration::from_secs(10 * 60);

/// Getting many files takes as long as it takes, so this is only for what hangs.
const LONGEST_FOR_FILES: Duration = Duration::from_secs(2 * 60 * 60);
const FOR_FILES: [&str; 5] = ["fetch", "worktree", "submodule", "switch", "bundle"];

/// All of it is in memory, so more than this is an error.
const MOST: u64 = 1024 * 1024 * 1024;
/// The same for what Git complains about. The rest of that is dropped.
pub(crate) const MOST_SAID: u64 = 1024 * 1024;

pub(crate) async fn finished(command: Command) -> Result<Output> {
    let for_files = command.as_std().get_args().any(|it| FOR_FILES.iter().any(|name| it == *name));
    let longest = if for_files { LONGEST_FOR_FILES } else { LONGEST };
    let (output, whole) = within(command, longest, MOST).await?;
    ensure!(whole, "git gave more than fits into memory");
    Ok(output)
}

/// Like [`Command::output`], but ends everything that was started once it takes longer than `longest`, and stops
/// after `most` bytes. Then the second is `false`, and nobody knows how it would have ended.
pub(crate) async fn within(mut command: Command, longest: Duration, most: u64) -> Result<(Output, bool)> {
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(unix)]
    command.process_group(0);
    let child = command.spawn().context("could not run git")?;
    let mut running = Running {
        #[cfg(windows)]
        job: job::Job::with(&child),
        child,
    };
    let ended = tokio::time::timeout(longest, running.read(most)).await;
    ended.context("git took too long and was ended")?.context("could not run git")
}

/// Ends with everything it started, unless it is over.
struct Running {
    child: Child,
    /// All that it starts, also what is left when the one that started it has ended.
    #[cfg(windows)]
    job: Option<job::Job>,
}

impl Running {
    async fn read(&mut self, most: u64) -> std::io::Result<(Output, bool)> {
        let (Some(mut out), Some(mut errors)) = (self.child.stdout.take(), self.child.stderr.take()) else {
            return Err(std::io::ErrorKind::BrokenPipe.into());
        };
        let said = async {
            let mut stdout = Vec::new();
            (&mut out).take(most.saturating_add(1)).read_to_end(&mut stdout).await?;
            std::io::Result::Ok(stdout)
        };
        let complaints = async {
            let mut stderr = Vec::new();
            (&mut errors).take(MOST_SAID).read_to_end(&mut stderr).await?;
            copy(&mut errors, &mut sink()).await?;
            std::io::Result::Ok(stderr)
        };
        tokio::pin!(said, complaints);
        let (stdout, stderr) = tokio::select! {
            stdout = &mut said => (stdout?, None),
            stderr = &mut complaints => (said.await?, Some(stderr?)),
        };
        if stdout.len() as u64 > most {
            // It waits for somebody to read the rest.
            let output = Output { status: ExitStatus::default(), stdout, stderr: stderr.unwrap_or_default() };
            return Ok((output, false));
        }
        let stderr = match stderr {
            Some(it) => it,
            None => complaints.await?,
        };
        Ok((Output { status: self.child.wait().await?, stdout, stderr }, true))
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let Some(pid) = self.child.id() else { return };
        #[cfg(windows)]
        if self.job.as_ref().is_some_and(job::Job::end) {
            return;
        }
        #[cfg(unix)]
        let mut end = {
            let mut end = std::process::Command::new("kill");
            end.args(["-KILL", "--", &format!("-{pid}")]);
            end
        };
        #[cfg(windows)]
        let mut end = {
            use std::os::windows::process::CommandExt;
            let mut end = std::process::Command::new("taskkill");
            end.args(["/PID", &pid.to_string(), "/T", "/F"]).creation_flags(0x0800_0000); // CREATE_NO_WINDOW
            end
        };
        let _ = end.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
    }
}

#[cfg(windows)]
mod job {
    #![expect(unsafe_code, reason = "Windows offers this only as C functions")]

    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::ptr::null;

    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, TerminateJobObject,
    };

    /// A program with everything it starts. When this is dropped, they go on: Git leaves some work to a program of
    /// its own that may take longer.
    pub struct Job(OwnedHandle);

    impl Job {
        /// It joins right after its start, long before Git has read what it is to start itself. `None` if Windows
        /// does not allow it.
        pub fn with(child: &tokio::process::Child) -> Option<Self> {
            let process = child.raw_handle()?;
            // SAFETY: neither a name nor rights are given, which the call allows.
            let job = unsafe { CreateJobObjectW(null(), null()) };
            if job.is_null() {
                return None;
            }
            // SAFETY: the handle was just made, and nobody else has it.
            let job = Self(unsafe { OwnedHandle::from_raw_handle(job) });
            // SAFETY: both handles are open, that of the process as long as `child` is there.
            let joined = unsafe { AssignProcessToJobObject(job.0.as_raw_handle(), process) } != 0;
            joined.then_some(job)
        }

        /// Ends all of them, and says whether that went well.
        pub fn end(&self) -> bool {
            // SAFETY: the handle is open.
            unsafe { TerminateJobObject(self.0.as_raw_handle(), 1) != 0 }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::time::Instant;

    use super::*;
    use crate::git;
    use crate::tests::{repository_in, say};

    /// Git with a filter that goes on for longer than any test waits, as the shell runs it. It shows that it lives.
    async fn hanging(root: &Path) -> Command {
        repository_in(root).await;
        say(root, &["config", "filter.slow.clean", FILTER]).await;
        std::fs::write(root.join(".gitattributes"), "big filter=slow\n").unwrap();
        std::fs::write(root.join("big"), "big").unwrap();
        let mut command = git(root);
        command.args(["add", "big"]);
        command
    }

    const FILTER: &str = "for it in $(seq 600); do echo on >> alive; sleep 0.1; done";

    fn alive(root: &Path) -> u64 {
        std::fs::metadata(root.join("alive")).map_or(0, |it| it.len())
    }

    /// Those that were ended may take a moment to be gone.
    async fn is_quiet(root: &Path) {
        let ended = Instant::now();
        loop {
            let last = alive(root);
            tokio::time::sleep(Duration::from_secs(1)).await;
            if alive(root) == last {
                return;
            }
            assert!(ended.elapsed() < Duration::from_secs(10), "it still runs");
        }
    }

    /// Leaves without waiting for whoever still reads. On Windows, the `sleep` of the filter outlives the shell that
    /// started it, and keeps the pipe open to its end.
    fn run(test: impl Future<Output = ()>) {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        runtime.block_on(test);
        runtime.shutdown_background();
    }

    #[test]
    fn what_hangs_is_ended_with_all_it_started() {
        run(ended_with_all_it_started());
    }

    /// A filter or a hook may leave something behind that nobody waits for. Whoever started it is gone then.
    #[test]
    fn what_was_left_behind_is_ended_too() {
        run(async {
            let dir = tempfile::tempdir().unwrap();
            let _ = hanging(dir.path()).await;
            let filter = format!("sh -c '({FILTER}) &'; sleep 60");
            say(dir.path(), &["config", "filter.slow.clean", &filter]).await;
            let mut command = git(dir.path());
            command.args(["add", "big"]);
            let runs = async {
                while alive(dir.path()) == 0 {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            };
            tokio::select! {
                _ = within(command, Duration::from_secs(50), MOST) => panic!("it cannot end by itself"),
                () = runs => {}
            }
            is_quiet(dir.path()).await;
        });
    }

    async fn ended_with_all_it_started() {
        let dir = tempfile::tempdir().unwrap();
        let command = hanging(dir.path()).await;
        // Until the filter runs, there is nothing to end.
        let limit = async {
            while alive(dir.path()) == 0 {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        };
        tokio::select! {
            _ = within(command, Duration::from_secs(50), MOST) => panic!("it cannot end by itself"),
            () = limit => {}
        }
        is_quiet(dir.path()).await;
        // Nothing holds on to the folder any more either.
        crate::clone::remove(dir.path()).await.unwrap();
    }

    #[test]
    fn too_long_and_too_much_are_noticed() {
        run(too_long_and_too_much());
    }

    async fn too_long_and_too_much() {
        let dir = tempfile::tempdir().unwrap();
        let command = hanging(dir.path()).await;
        let error = within(command, Duration::from_millis(300), MOST).await.unwrap_err();
        assert!(error.to_string().contains("too long"), "{error:#}");

        let show = |arguments: &[&str]| {
            let mut command = git(dir.path());
            command.args(arguments);
            command
        };
        let object = say(dir.path(), &["rev-parse", "HEAD:file"]).await;
        let all = within(show(&["cat-file", "blob", &object]), LONGEST, 3).await.unwrap();
        assert!(all.1 && all.0.status.success() && all.0.stdout == b"one");
        let part = within(show(&["cat-file", "blob", &object]), LONGEST, 2).await.unwrap();
        assert!(!part.1);
        // What Git says about a failure is there as before.
        let failed = finished(show(&["cat-file", "blob", "nothing"])).await.unwrap();
        assert!(!failed.status.success() && !failed.stderr.is_empty());
    }
}
