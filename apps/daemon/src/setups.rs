//! MCP servers set up in Crucible itself, for every session or for those of one project. They go to the agent
//! with each session; the agent's own settings stay as they are.

use std::path::PathBuf;

use crucible_client::Profile;
use crucible_proto::{Failure, FailureKind, McpSetup, ProjectId};

const FILE: &str = "mcp-servers.json";

#[derive(Default)]
pub struct Setups {
    path: Option<PathBuf>,
    all: Vec<McpSetup>,
}

impl Setups {
    pub fn open(profile: &Profile) -> Self {
        let path = profile.data().join(FILE);
        let all =
            std::fs::read(&path).ok().and_then(|it| serde_json::from_slice(&it).ok()).unwrap_or_default();
        Self { path: Some(path), all }
    }

    pub fn all(&self) -> &[McpSetup] {
        &self.all
    }

    /// Those for a session in `project`: the project's own, and those for everywhere that it has no own of.
    pub fn of(&self, project: Option<ProjectId>) -> Vec<McpSetup> {
        let own = self.all.iter().filter(|it| it.project.is_some() && it.project == project);
        let own: Vec<McpSetup> = own.cloned().collect();
        let everywhere = self.all.iter().filter(|it| it.project.is_none());
        let everywhere = everywhere.filter(|it| !own.iter().any(|own| own.name == it.name)).cloned();
        everywhere.chain(own.iter().cloned()).collect()
    }

    /// Adds the server, or replaces the one of the same name for the same place.
    pub fn set(&mut self, server: McpSetup) -> Result<(), Failure> {
        check(&server)?;
        let at = self.all.iter().position(|it| it.name == server.name && it.project == server.project);
        match at {
            Some(at) => self.all[at] = server,
            None => self.all.push(server),
        }
        self.write()
    }

    pub fn remove(&mut self, name: &str, project: Option<ProjectId>) -> Result<(), Failure> {
        self.all.retain(|it| !(it.name == name && it.project == project));
        self.write()
    }

    fn write(&self) -> Result<(), Failure> {
        let Some(path) = &self.path else { return Ok(()) };
        let internal = |error: String| Failure::new(FailureKind::Internal, error);
        let written = serde_json::to_vec_pretty(&self.all).map_err(|error| internal(error.to_string()))?;
        std::fs::write(path, written).map_err(|error| internal(error.to_string()))
    }
}

/// What the agents would refuse or misread.
fn check(server: &McpSetup) -> Result<(), Failure> {
    let invalid = |said: String| Err(Failure::new(FailureKind::Invalid, said));
    let name = &server.name;
    if name.is_empty() || !name.chars().all(|it| it.is_ascii_alphanumeric() || it == '-' || it == '_') {
        return invalid(format!("“{name}” is no name for a server: letters, digits, - and _ only"));
    }
    if name == crucible_agent::Crucible::NAME {
        return invalid(format!("“{name}” is Crucible's own server"));
    }
    match &server.url {
        Some(url) if !(url.starts_with("https://") || url.starts_with("http://")) => {
            invalid(format!("{url} is no address over HTTP"))
        }
        Some(_) if !server.command.is_empty() => {
            invalid("a server has a program or an address, not both".into())
        }
        None if server.command.trim().is_empty() => invalid("a server needs a program or an address".into()),
        _ => match server.env.iter().find(|(name, _)| name.is_empty() || name.contains('=')) {
            Some((name, _)) => invalid(format!("“{name}” is no name for a variable")),
            None => Ok(()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server(name: &str, project: Option<ProjectId>, command: &str) -> McpSetup {
        McpSetup { name: name.into(), project, command: command.into(), ..McpSetup::default() }
    }

    #[test]
    fn a_project_has_its_own_and_those_for_everywhere() {
        let dir = tempfile::tempdir().unwrap();
        let (here, there) = (ProjectId::new(), ProjectId::new());
        let mut setups = Setups::open(&Profile::new(dir.path()));
        setups.set(server("docs", None, "docs-mcp")).unwrap();
        setups.set(server("db", None, "db-mcp")).unwrap();
        setups.set(server("db", Some(here), "db-mcp --read-only")).unwrap();
        let names = |list: Vec<McpSetup>| list.into_iter().map(|it| it.command).collect::<Vec<_>>();
        assert_eq!(names(setups.of(Some(here))), ["docs-mcp", "db-mcp --read-only"]);
        assert_eq!(names(setups.of(Some(there))), ["docs-mcp", "db-mcp"]);
        assert_eq!(names(setups.of(None)), ["docs-mcp", "db-mcp"]);
        // The same name for the same place replaces it, and all of it stays after a restart.
        setups.set(server("docs", None, "docs-mcp --fast")).unwrap();
        setups.remove("db", None).unwrap();
        let again = Setups::open(&Profile::new(dir.path()));
        assert_eq!(names(again.of(Some(there))), ["docs-mcp --fast"]);
        assert_eq!(again.all().len(), 2);
    }

    #[test]
    fn what_an_agent_cannot_start_is_refused() {
        let mut setups = Setups::default();
        assert!(setups.set(server("my docs", None, "x")).is_err());
        assert!(setups.set(server("crucible", None, "x")).is_err());
        assert!(setups.set(server("empty", None, " ")).is_err());
        let web = |url: &str| McpSetup { name: "web".into(), url: Some(url.into()), ..McpSetup::default() };
        assert!(setups.set(web("ftp://example.com")).is_err());
        assert!(setups.set(web("https://example.com/mcp")).is_ok());
        let env = McpSetup { env: vec![("A=B".into(), "c".into())], ..server("env", None, "x") };
        assert!(setups.set(env).is_err());
    }
}
