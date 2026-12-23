//! Remembers the processes of open sessions. A daemon that is killed cannot end them, and two agents of one thread
//! must never work in the same folder.

use std::path::PathBuf;

use crucible_agent::process::{MARK, end_group};
use crucible_client::Profile;
use crucible_proto::ThreadId;
use crucible_running::Now;
use serde::{Deserialize, Serialize};

const FILE: &str = "agents.json";

/// One process, with the second since 1970 it was started in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Agent {
    thread: ThreadId,
    pid: u32,
    since: u64,
}

pub struct Leftovers {
    path: PathBuf,
    agents: Vec<Agent>,
}

impl Leftovers {
    /// Ends what the last daemon left running.
    pub fn end(profile: &Profile) -> Self {
        let path = profile.data().join(FILE);
        let left: Vec<Agent> =
            std::fs::read(&path).ok().and_then(|it| serde_json::from_slice(&it).ok()).unwrap_or_default();
        for Agent { thread, pid, since } in &left {
            match crucible_running::is_still((MARK, &thread.to_string()), *pid, *since) {
                Ok(Now::Same) => {
                    log::warn!("thread {thread}: ending the agent that the last daemon left behind");
                    end_group(*pid);
                }
                Ok(Now::Gone) => {
                    log::info!("thread {thread}: its agent of the last daemon, process {pid}, is gone")
                }
                Ok(Now::Another) => {
                    log::info!(
                        "thread {thread}: process {pid} is no longer the agent of the last daemon, so it stays"
                    );
                }
                Err(error) => {
                    log::warn!("thread {thread}: an agent of the last daemon may still run: {error:#}");
                }
            }
        }
        let new = Self { path, agents: Vec::new() };
        if !left.is_empty() {
            new.save();
        }
        new
    }

    pub fn add(&mut self, thread: ThreadId, pid: u32) {
        let since = crucible_agent::now() / 1000;
        self.agents.push(Agent { thread, pid, since });
        self.save();
    }

    /// Keeps only what belongs to these sessions.
    pub fn keep(&mut self, open: impl Fn(ThreadId, u32) -> bool) {
        let before = self.agents.len();
        self.agents.retain(|it| open(it.thread, it.pid));
        if self.agents.len() != before {
            self.save();
        }
    }

    fn save(&self) {
        let saved = serde_json::to_vec(&self.agents).map_err(std::io::Error::from);
        if let Err(error) = saved.and_then(|it| std::fs::write(&self.path, it)) {
            log::warn!("{}: {error}", self.path.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use std::process::{Command, Stdio};

    use super::*;

    /// Not a test, but the agent that is left behind: this binary once more.
    #[test]
    fn agent() {
        if std::env::var_os("CRUCIBLE_TEST_LEFT").is_some() {
            std::thread::sleep(std::time::Duration::from_secs(60));
        }
    }

    #[test]
    fn an_agent_that_outlived_its_daemon_is_ended_and_no_other_process() {
        let folder = tempfile::tempdir().unwrap();
        let profile = Profile::new(folder.path());
        let start = |thread: ThreadId| {
            let mut command = Command::new(std::env::current_exe().unwrap());
            command.args(["leftovers::tests::agent", "--exact"]).stdout(Stdio::null()).stderr(Stdio::null());
            command.env("CRUCIBLE_TEST_LEFT", "1").env(MARK, thread.to_string());
            #[cfg(unix)]
            std::os::unix::process::CommandExt::process_group(&mut command, 0);
            command.spawn().unwrap()
        };
        let [mine, closed] = [(); 2].map(|()| ThreadId::new());
        let mut last = Leftovers::end(&profile);
        // Noted at once, as the daemon does it: the time counts too.
        let mut agents = [mine, closed].map(|thread| {
            let agent = start(thread);
            last.add(thread, agent.id());
            agent
        });
        // The number was given to somebody else meanwhile.
        let other = start(ThreadId::new());
        last.add(ThreadId::new(), other.id());
        last.keep(|thread, _| thread != closed);

        Leftovers::end(&profile);
        assert!(!agents[0].wait().unwrap().success());
        let [_, closed] = agents;
        for mut agent in [closed, other] {
            assert!(agent.try_wait().unwrap().is_none());
            agent.kill().unwrap();
            agent.wait().unwrap();
        }
        assert_eq!(std::fs::read_to_string(folder.path().join(FILE)).unwrap(), "[]");
    }
}
