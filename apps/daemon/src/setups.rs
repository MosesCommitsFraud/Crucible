//! MCP servers set up in Crucible itself, for every session or for those of one project. They go to the agent
//! with each session; the agent's own settings stay as they are. Secrets stay here: a window only learns that there
//! is one.

pub mod found;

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
        let all: Vec<McpSetup> = crate::private::load(&path).unwrap_or_default();
        Self { path: Some(path), all: all.into_iter().map(with_headers).collect() }
    }

    /// As a window sees them.
    pub fn told(&self) -> Vec<McpSetup> {
        let told = |it: &McpSetup| {
            let mut told = it.clone();
            let secret = |value: &&mut (String, String)| it.secrets.contains(&value.0);
            told.env.iter_mut().chain(&mut told.headers).filter(secret).for_each(|it| it.1.clear());
            if let Some(client) = &mut told.client {
                client.kept = !client.secret.is_empty();
                client.secret.clear();
            }
            told
        };
        self.all.iter().map(told).collect()
    }

    /// All of them with their secrets, for what the daemon does itself.
    pub fn all(&self) -> &[McpSetup] {
        &self.all
    }

    /// Those for a session in `project`, with what they need from the daemon's own environment. One that needs
    /// something that is not there is left out.
    pub fn ready(&self, project: Option<ProjectId>) -> Vec<McpSetup> {
        let on = self.of(project).into_iter().filter(|it| !it.off);
        let filled = on.filter_map(|mut it| {
            for (name, value) in it.env.iter_mut().chain(&mut it.headers) {
                match filled(value, |it| std::env::var(it).ok()) {
                    Ok(said) => *value = said,
                    Err(missing) => {
                        log::warn!(
                            "MCP server {} is left out: {name} needs {missing}, which is not set",
                            it.name
                        );
                        return None;
                    }
                }
            }
            Some(it)
        });
        filled.collect()
    }

    /// Those for a session in `project`: the project's own, and those for everywhere that it has no own of.
    fn of(&self, project: Option<ProjectId>) -> Vec<McpSetup> {
        let own = self.all.iter().filter(|it| it.project.is_some() && it.project == project);
        let own: Vec<McpSetup> = own.cloned().collect();
        let everywhere = self.all.iter().filter(|it| it.project.is_none());
        let everywhere = everywhere.filter(|it| !own.iter().any(|own| own.name == it.name)).cloned();
        everywhere.chain(own.iter().cloned()).collect()
    }

    /// Adds the server, or replaces the one of the same name for the same place.
    pub fn set(&mut self, server: McpSetup) -> Result<(), Failure> {
        let mut server = with_headers(server);
        let at = self.all.iter().position(|it| it.name == server.name && it.project == server.project);
        if let Some(old) = at.map(|at| &self.all[at]) {
            let secret = |it: &&mut (String, String)| it.1.is_empty() && server.secrets.contains(&it.0);
            for it in server.env.iter_mut().chain(&mut server.headers).filter(secret) {
                let mut known = old.env.iter().chain(&old.headers);
                let known = known.find(|known| known.0 == it.0 && old.secrets.contains(&known.0));
                it.1 = known.map(|it| it.1.clone()).unwrap_or_default();
            }
            if let (Some(client), Some(old)) = (&mut server.client, &old.client)
                && client.kept
                && client.secret.is_empty()
            {
                client.secret = old.secret.clone();
            }
        }
        check(&server)?;
        let mut all = self.all.clone();
        match at {
            Some(at) => all[at] = server,
            None => all.push(server),
        }
        self.keep(all)
    }

    pub fn remove(&mut self, name: &str, project: Option<ProjectId>) -> Result<(), Failure> {
        let mut all = self.all.clone();
        all.retain(|it| !(it.name == name && it.project == project));
        self.keep(all)
    }

    /// Nothing counts that could not be written down.
    fn keep(&mut self, all: Vec<McpSetup>) -> Result<(), Failure> {
        if let Some(path) = &self.path {
            let internal = |error: String| Failure::new(FailureKind::Internal, error);
            let written = serde_json::to_vec_pretty(&all).map_err(|error| internal(error.to_string()))?;
            crate::private::write(path, &written).map_err(|error| internal(error.to_string()))?;
        }
        self.all = all;
        Ok(())
    }
}

/// Its token is one of the headers, and a secret.
fn with_headers(mut server: McpSetup) -> McpSetup {
    const HEADER: &str = "Authorization";
    if server.token.is_some() {
        server.headers = server.sent();
        server.token = None;
        server.secrets.push(HEADER.into());
    }
    server
}

/// With `${NAME}` and `${NAME:-otherwise}` replaced by what is `known`, or the name of what is missing.
fn filled(said: &str, known: impl Fn(&str) -> Option<String>) -> Result<String, String> {
    let (mut all, mut rest) = (String::new(), said);
    while let Some((before, after)) = rest.split_once("${") {
        let Some((inside, behind)) = after.split_once('}') else { break };
        let inside = inside.strip_prefix("env:").unwrap_or(inside);
        let (name, usual) = inside.split_once(":-").map_or((inside, None), |it| (it.0, Some(it.1)));
        let value = known(name).filter(|it| usual.is_none() || !it.is_empty());
        let value = value.or_else(|| usual.map(str::to_owned)).ok_or_else(|| name.to_owned())?;
        all.push_str(before);
        all.push_str(&value);
        rest = behind;
    }
    all.push_str(rest);
    Ok(all)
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
        _ if server.client.as_ref().is_some_and(|it| it.id.trim().is_empty()) => {
            invalid("a client needs an ID".into())
        }
        None if server.command.trim().is_empty() => invalid("a server needs a program or an address".into()),
        _ => {
            let bad =
                |name: &str| name.is_empty() || name.contains(|it: char| it == '=' || it.is_whitespace());
            let header = |name: &str| bad(name) || name.contains(':');
            let env = server.env.iter().find(|it| bad(&it.0));
            match env.or_else(|| server.headers.iter().find(|it| header(&it.0))) {
                Some((name, _)) => invalid(format!("“{name}” is no name for a variable or a header")),
                None => Ok(()),
            }
        }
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
        assert_eq!(again.told().len(), 2);
        // One that is off for the project takes the place of the one for everywhere, and no agent gets it.
        let mut again = again;
        again.set(McpSetup { off: true, ..server("docs", Some(here), "docs-mcp") }).unwrap();
        assert_eq!(names(again.ready(Some(here))), ["db-mcp --read-only"]);
        assert_eq!(names(again.ready(Some(there))), ["docs-mcp --fast"]);
    }

    #[test]
    fn a_secret_stays_with_the_daemon() {
        let dir = tempfile::tempdir().unwrap();
        // As it was kept before there were headers.
        let old = r#"[{ "name": "web", "url": "https://example.com", "token": "t0" }]"#;
        std::fs::write(dir.path().join(FILE), old).unwrap();
        let mut setups = Setups::open(&Profile::new(dir.path()));
        let told = setups.told().remove(0);
        let header = |value: &str| vec![("Authorization".to_owned(), value.to_owned())];
        assert_eq!((told.token.clone(), told.headers.clone()), (None, header("")));
        assert_eq!(told.secrets, ["Authorization"]);
        // Sent back as it was told, it stays. A new one takes its place.
        setups.set(McpSetup { off: true, ..told.clone() }).unwrap();
        assert_eq!(setups.of(None)[0].headers, header("Bearer t0"));
        assert!(setups.ready(None).is_empty());
        setups.set(McpSetup { headers: header("Bearer t1"), ..told }).unwrap();
        let again = Setups::open(&Profile::new(dir.path()));
        assert_eq!(again.ready(None)[0].headers, header("Bearer t1"));
    }

    #[test]
    fn a_value_is_taken_from_the_environment() {
        let known = |name: &str| (name == "TOKEN").then(|| "t0".to_owned());
        let filled = |said: &str| filled(said, known);
        assert_eq!(filled("Bearer ${TOKEN}").as_deref(), Ok("Bearer t0"));
        assert_eq!(filled("${env:TOKEN}/${OTHER:-x}").as_deref(), Ok("t0/x"));
        assert_eq!(filled("${OTHER}"), Err("OTHER".to_owned()));
        assert_eq!(filled("a ${ b").as_deref(), Ok("a ${ b"));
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
