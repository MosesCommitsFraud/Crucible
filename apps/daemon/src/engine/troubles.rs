//! MCP servers that did not start for an agent, and those the user keeps from all of them.

use std::collections::BTreeSet;
use std::path::Path;

use crucible_agent::Crucible;
use crucible_proto::{Failure, McpTrouble, ProjectId, Reply, Server, ServerState, ThreadId};

use super::Worker;
use super::wanted::OF_CLAUDE;

/// The agents that take a server out of a session when they are told to.
const LISTENING: [&str; 3] = ["claude", "codex", "opencode"];

/// What the agent of a session said about its servers last.
pub struct Heard {
    pub thread: ThreadId,
    pub servers: Vec<Server>,
}

/// Codex is told about a server by a key with its name in it.
fn can_go(provider: &str, name: &str) -> bool {
    LISTENING.contains(&provider) && (provider != "codex" || !name.contains('.'))
}

impl Worker {
    pub(super) fn mcp_troubles(&self) -> Reply {
        let mut troubles = Vec::new();
        for (of, heard) in &self.servers {
            let (account, project) = of;
            let Some(provider) = self.agent_of(account) else { continue };
            for it in self.marked(of, heard.servers.clone()) {
                let signs_in = it.state == ServerState::SignIn;
                let failed = signs_in || it.state == ServerState::Failed;
                // Crucible's own is no matter of the user's settings.
                let own = it.name == Crucible::NAME;
                if !failed || it.switched_off || own || it.name.starts_with(OF_CLAUDE) {
                    continue;
                }
                troubles.push(McpTrouble {
                    can_go: can_go(&provider, &it.name),
                    name: it.name,
                    account: account.clone(),
                    project: *project,
                    thread: heard.thread,
                    signs_in,
                    problem: it.problem,
                });
            }
        }
        troubles.sort_by(|one, other| (&one.name, &one.account).cmp(&(&other.name, &other.account)));
        Reply::McpTroubles { barred: self.off.barred(), troubles }
    }

    pub(super) fn bar_server(&mut self, name: &str, barred: bool) -> Result<Reply, Failure> {
        self.off.bar(name, barred)?;
        Ok(self.mcp_troubles())
    }

    /// What a server did under its old settings says nothing about it any more.
    pub(super) fn forget_server(&mut self, name: &str) {
        self.servers.values_mut().for_each(|it| it.servers.retain(|it| it.name != name));
    }

    /// Says of each server of the account in the project whether it is off.
    pub(super) fn marked(&self, of: &(String, Option<ProjectId>), servers: Vec<Server>) -> Vec<Server> {
        let (account, project) = of;
        let there = self.setups.all().iter().filter(|it| !it.off);
        let there = there.filter(|it| it.project.is_none() || it.project == *project);
        let own: Vec<String> = there.map(|it| it.name.clone()).collect();
        self.off.mark(account, servers, &own)
    }

    fn agent_of(&self, account: &str) -> Option<String> {
        self.providers.get(account).map(|it| it.account().provider)
    }

    /// What a session of the account goes without. A server set up in Crucible is no server of the agent's own.
    pub(super) fn servers_off(
        &self,
        account: &str,
        project: Option<ProjectId>,
        workdir: &Path,
    ) -> Vec<String> {
        let mut off: BTreeSet<String> = self.off.of(account).into_iter().collect();
        let mut barred = self.off.barred();
        if barred.is_empty() {
            return off.into_iter().collect();
        }
        let own: Vec<String> = self.setups.ready(project).into_iter().map(|it| it.name).collect();
        barred.retain(|it| !own.contains(it));
        match self.agent_of(account).as_deref() {
            // Codex refuses a session that switches off a server it has no settings of.
            Some("codex") => {
                let known = crate::setups::found::of_codex(self.tuning.home(account), workdir);
                barred.retain(|it| known.contains(it) && can_go("codex", it));
            }
            Some(it) if LISTENING.contains(&it) => {}
            _ => barred.clear(),
        }
        off.extend(barred);
        off.into_iter().collect()
    }
}
