//! The MCP servers the user switched off, by account. The agents' own settings stay as they are: a session of
//! that account starts with the server's tools left out.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use crucible_agent::SKILL;
use crucible_client::Profile;
use crucible_proto::{Failure, FailureKind, Plugin, Server, ServerState, Skill};

const FILE: &str = "servers-off.json";
/// Stands for every account. None has such an id.
const ALL: &str = "";

#[derive(Clone, Default)]
pub struct Off {
    path: Option<PathBuf>,
    by_account: BTreeMap<String, BTreeSet<String>>,
}

impl Off {
    /// What was kept. A file that cannot be read counts as none switched off.
    pub fn open(profile: &Profile) -> Self {
        let path = profile.data().join(FILE);
        let by_account = crate::private::load(&path).unwrap_or_default();
        Self { path: Some(path), by_account }
    }

    /// The names of the servers that are off for all accounts, sorted.
    pub fn barred(&self) -> Vec<String> {
        self.of(ALL)
    }

    pub fn bar(&mut self, name: &str, barred: bool) -> Result<(), Failure> {
        let mut new = self.clone();
        new.set(ALL, name, !barred);
        new.keep()?;
        *self = new;
        Ok(())
    }

    /// The names of the account's servers that are off, sorted.
    pub fn of(&self, account: &str) -> Vec<String> {
        self.by_account.get(account).map(|it| it.iter().cloned().collect()).unwrap_or_default()
    }

    /// One that is off for all and comes back for this account stays off for the `others`.
    pub fn switch(&mut self, account: &str, name: &str, on: bool, others: &[String]) -> Result<(), Failure> {
        let mut new = self.clone();
        if on && self.barred().iter().any(|it| it == name) {
            new.set(ALL, name, true);
            others.iter().filter(|it| *it != account).for_each(|it| new.set(it, name, false));
        }
        new.set(account, name, on);
        new.keep()?;
        *self = new;
        Ok(())
    }

    fn set(&mut self, account: &str, name: &str, on: bool) {
        let names = self.by_account.entry(account.to_owned()).or_default();
        if on {
            names.remove(name);
        } else {
            names.insert(name.to_owned());
        }
        self.by_account.retain(|_, it| !it.is_empty());
    }

    fn keep(&self) -> Result<(), Failure> {
        let Some(path) = &self.path else { return Ok(()) };
        serde_json::to_vec_pretty(&self.by_account)
            .map_err(|error| Failure::new(FailureKind::Internal, error.to_string()))
            .and_then(|it| {
                crate::private::write(path, &it)
                    .map_err(|error| Failure::new(FailureKind::Internal, error.to_string()))
            })
    }

    /// Marks the plugins that are off.
    pub fn mark_plugins(&self, account: &str, mut plugins: Vec<Plugin>) -> Vec<Plugin> {
        let off = self.of(account);
        for plugin in &mut plugins {
            plugin.switched_off =
                off.iter().any(|it| it.strip_prefix(crucible_agent::PLUGIN) == Some(&plugin.id));
        }
        plugins
    }

    /// Marks the skills that are off.
    pub fn mark_skills(&self, account: &str, mut skills: Vec<Skill>) -> Vec<Skill> {
        let off = self.of(account);
        for skill in &mut skills {
            skill.switched_off = off.iter().any(|it| it.strip_prefix(SKILL) == Some(&skill.name));
        }
        skills
    }

    /// Marks what is off, and adds those that the agent no longer names because they are off. `own` are the names of
    /// those set up in Crucible, which are never off for all accounts.
    pub fn mark(&self, account: &str, mut servers: Vec<Server>, own: &[String]) -> Vec<Server> {
        let mut barred = self.barred();
        barred.retain(|it| !own.contains(it));
        for server in &mut servers {
            server.switched_off = barred.contains(&server.name);
        }
        let off: Vec<String> =
            self.of(account).into_iter().filter(|it| crucible_agent::server_off(it)).collect();
        for server in &mut servers {
            server.switched_off |= off.contains(&server.name);
        }
        for name in off {
            if !servers.iter().any(|it| it.name == name) {
                let state = ServerState::Off;
                servers.push(Server { name, state, tools: Vec::new(), problem: None, switched_off: true });
            }
        }
        servers
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_switched_off_stays_off_and_is_marked() {
        let dir = tempfile::tempdir().unwrap();
        let profile = Profile::new(dir.path());
        let mut off = Off::open(&profile);
        off.switch("codex-1", "docs", false, &[]).unwrap();
        off.switch("codex-1", "tracker", false, &[]).unwrap();
        off.switch("codex-1", "tracker", true, &[]).unwrap();
        let again = Off::open(&profile);
        assert_eq!(again.of("codex-1"), ["docs"]);
        assert_eq!(again.of("claude-1"), Vec::<String>::new());
        let ready = Server {
            name: "tracker".into(),
            state: ServerState::Ready,
            tools: Vec::new(),
            problem: None,
            switched_off: false,
        };
        let marked = again.mark("codex-1", vec![ready], &[]);
        let said: Vec<_> = marked.iter().map(|it| (it.name.as_str(), it.switched_off)).collect();
        assert_eq!(said, [("tracker", false), ("docs", true)]);
    }

    #[test]
    fn what_is_off_for_all_can_come_back_for_one() {
        let dir = tempfile::tempdir().unwrap();
        let mut off = Off::open(&Profile::new(dir.path()));
        off.bar("docs", true).unwrap();
        assert_eq!((off.barred(), off.of("codex")), (vec!["docs".to_owned()], Vec::new()));
        let docs_beside = |off: &Off, account: &str, own: &[String]| {
            let state = ServerState::Failed;
            let docs =
                Server { name: "docs".into(), state, tools: Vec::new(), problem: None, switched_off: false };
            off.mark(account, vec![docs], own)[0].switched_off
        };
        let docs = |off: &Off, account: &str| docs_beside(off, account, &[]);
        assert!(docs(&off, "codex") && docs(&off, "claude"));
        assert!(!docs_beside(&off, "codex", &["docs".into()]), "one set up in Crucible is another one");
        off.switch("codex", "docs", true, &["claude".into(), "codex".into()]).unwrap();
        let off = Off::open(&Profile::new(dir.path()));
        assert!(!docs(&off, "codex") && docs(&off, "claude") && off.barred().is_empty());
    }

    #[test]
    fn a_skill_that_is_off_is_marked_and_no_server() {
        let dir = tempfile::tempdir().unwrap();
        let mut off = Off::open(&Profile::new(dir.path()));
        off.switch("claude-1", "skill:deploy", false, &[]).unwrap();
        let skill = |name: &str| Skill {
            source: None,
            name: name.into(),
            detail: String::new(),
            text: format!("/{name}"),
            switched_off: false,
        };
        let marked = off.mark_skills("claude-1", vec![skill("deploy"), skill("notes")]);
        assert_eq!(marked.iter().map(|it| it.switched_off).collect::<Vec<_>>(), [true, false]);
        assert!(off.mark("claude-1", Vec::new(), &[]).is_empty(), "a skill is no server");
        off.switch("claude-1", "plugin:notes@market", false, &[]).unwrap();
        let plugin = Plugin { name: "notes".into(), id: "notes@market".into(), switched_off: false };
        assert!(off.mark_plugins("claude-1", vec![plugin])[0].switched_off);
        assert!(off.mark("claude-1", Vec::new(), &[]).is_empty(), "a plugin is no server");
        assert_eq!(off.of("claude-1"), ["plugin:notes@market", "skill:deploy"]);
    }
}
