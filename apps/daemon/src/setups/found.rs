//! The MCP servers that the agents load from their own settings, so that one of them can be set up for all. These
//! files are only read. What is written there as a value may be a secret, so only its name is told.

use std::path::{Path, PathBuf};

use crucible_proto::{McpFound, McpSetup, McpSource};
use serde_json::Value;

/// What decides where the agents keep their settings.
pub struct Homes {
    /// The folder of the user.
    pub user: PathBuf,
    /// The folders the user set for the logins of Claude Code and Codex themselves.
    pub claude: Option<PathBuf>,
    pub codex: Option<PathBuf>,
    pub variable: fn(&str) -> Option<String>,
}

struct Stated {
    setup: McpSetup,
    unsupported: bool,
    dropped: Vec<String>,
    off: bool,
    /// The folder of the only project it is for.
    project: Option<String>,
}

type Read = fn(&str) -> Vec<Stated>;

impl Homes {
    fn files(&self) -> [(&'static str, PathBuf, Read); 5] {
        let set = |name: &str| (self.variable)(name).filter(|it| !it.trim().is_empty()).map(PathBuf::from);
        let of = |own: &Option<PathBuf>, name: &str, usual: &str| {
            own.clone().or_else(|| set(name)).unwrap_or_else(|| self.user.join(usual))
        };
        [
            ("claude", of(&self.claude, "CLAUDE_CONFIG_DIR", "").join(".claude.json"), claude),
            ("codex", of(&self.codex, "CODEX_HOME", ".codex").join("config.toml"), codex),
            ("kiro", self.user.join(".kiro/settings/mcp.json"), servers),
            ("antigravity", self.user.join(".gemini/antigravity/mcp_config.json"), servers),
            ("fx", of(&None, "FX_HOME", ".fx").join("mcp.json"), servers),
        ]
    }

    /// As a person writes it.
    fn short(&self, path: &Path) -> String {
        match path.strip_prefix(&self.user) {
            Ok(rest) => format!("~/{}", rest.to_string_lossy().replace('\\', "/")),
            Err(_) => path.to_string_lossy().into_owned(),
        }
    }
}

/// Every server is there once, with all the places that name it. A file that is missing or broken names none.
pub fn found(homes: &Homes) -> Vec<McpFound> {
    let mut all: Vec<McpFound> = Vec::new();
    for (agent, path, read) in homes.files() {
        let Ok(said) = std::fs::read_to_string(&path) else { continue };
        for it in read(&said) {
            let source = McpSource {
                agent: agent.into(),
                file: homes.short(&path),
                project: it.project.map(|it| homes.short(Path::new(&it))),
                off: it.off,
            };
            let same = |known: &&mut McpFound| known.setup == it.setup && known.unsupported == it.unsupported;
            match all.iter_mut().find(same) {
                Some(known) => {
                    known.from.push(source);
                    let more = it.dropped.into_iter().filter(|it| !known.dropped.contains(it));
                    let more: Vec<String> = more.collect();
                    known.dropped.extend(more);
                }
                None => all.push(McpFound {
                    setup: it.setup,
                    unsupported: it.unsupported,
                    dropped: it.dropped,
                    from: vec![source],
                }),
            }
        }
    }
    all
}

/// The names of those that Codex has settings of in a session there, wherever these are.
pub fn of_codex(home: Option<PathBuf>, workdir: &Path) -> Vec<String> {
    let set = || std::env::var_os("CODEX_HOME").filter(|it| !it.is_empty()).map(PathBuf::from);
    let usual = || Some(std::env::home_dir()?.join(".codex"));
    let own = home.or_else(set).or_else(usual).map(|it| it.join("config.toml"));
    let of_projects = workdir.ancestors().map(|it| it.join(".codex/config.toml"));
    let said = own.into_iter().chain(of_projects).filter_map(|it| std::fs::read_to_string(it).ok());
    said.flat_map(|it| codex(&it)).map(|it| it.setup.name).collect()
}

/// A name that stands for a value of the environment, alone or behind how it signs in. Anything else beside it may
/// be the secret itself, as in `${TOKEN:-abc}`.
fn refers(value: &str) -> bool {
    let bare = ["Bearer ", "Basic ", "Token "].iter().find_map(|it| value.strip_prefix(it)).unwrap_or(value);
    let name = bare.strip_prefix("${").and_then(|it| it.strip_suffix('}'));
    let name = name.map(|it| it.strip_prefix("env:").unwrap_or(it));
    name.is_some_and(|it| {
        !it.starts_with(|it: char| it.is_ascii_digit())
            && !it.is_empty()
            && it.chars().all(|it| it.is_ascii_alphanumeric() || it == '_')
    })
}

fn string(value: &Value) -> Option<String> {
    value.as_str().map(str::to_owned)
}

fn strings(value: &Value) -> Vec<String> {
    value.as_array().into_iter().flatten().filter_map(string).collect()
}

/// Variables or headers, and which of them have a value that stays here.
fn values(said: &Value, secrets: &mut Vec<String>) -> Vec<(String, String)> {
    let mut all = Vec::new();
    for (name, value) in said.as_object().into_iter().flatten() {
        let Some(value) = value.as_str() else { continue };
        if refers(value) {
            all.push((name.clone(), value.to_owned()));
        } else {
            secrets.push(name.clone());
            all.push((name.clone(), String::new()));
        }
    }
    all
}

/// What stands there that Crucible has no place for.
fn dropped(entry: &Value, known: &[&str]) -> Vec<String> {
    let names = entry.as_object().into_iter().flat_map(|it| it.keys());
    names.filter(|it| !known.contains(&it.as_str())).cloned().collect()
}

/// The form that all of them but Codex share.
fn stated(name: &str, entry: &Value) -> Option<Stated> {
    const KNOWN: [&str; 10] =
        ["type", "command", "args", "env", "url", "serverUrl", "httpUrl", "headers", "disabled", "enabled"];
    let mut setup = McpSetup { name: name.to_owned(), ..McpSetup::default() };
    if let Some(command) = string(&entry["command"]) {
        (setup.command, setup.args) = (command, strings(&entry["args"]));
        setup.env = values(&entry["env"], &mut setup.secrets);
    } else {
        setup.url = Some(["url", "serverUrl", "httpUrl"].iter().find_map(|it| string(&entry[*it]))?);
        setup.headers = values(&entry["headers"], &mut setup.secrets);
    }
    Some(Stated {
        unsupported: setup.url.is_some() && entry["type"] == "sse",
        setup,
        dropped: dropped(entry, &KNOWN),
        off: entry["disabled"] == true || entry["enabled"] == false,
        project: None,
    })
}

fn listed(said: &Value) -> impl Iterator<Item = Stated> {
    said["mcpServers"].as_object().into_iter().flatten().filter_map(|(name, it)| stated(name, it))
}

fn servers(said: &str) -> Vec<Stated> {
    serde_json::from_str(said).map(|it: Value| listed(&it).collect()).unwrap_or_default()
}

/// Its own file names those for everywhere, and those of each project.
fn claude(said: &str) -> Vec<Stated> {
    let Ok(said) = serde_json::from_str::<Value>(said) else { return Vec::new() };
    let mut all: Vec<Stated> = listed(&said).collect();
    for (folder, project) in said["projects"].as_object().into_iter().flatten() {
        all.extend(listed(project).map(|it| Stated { project: Some(folder.clone()), ..it }));
    }
    all
}

fn codex(said: &str) -> Vec<Stated> {
    const KNOWN: [&str; 9] = [
        "command",
        "args",
        "env",
        "env_vars",
        "url",
        "bearer_token_env_var",
        "http_headers",
        "env_http_headers",
        "enabled",
    ];
    let Ok(said) = toml::from_str::<Value>(said) else { return Vec::new() };
    let all = said["mcp_servers"].as_object().into_iter().flatten();
    let all = all.filter_map(|(name, entry)| {
        let mut setup = McpSetup { name: name.clone(), ..McpSetup::default() };
        let mut more = Vec::new();
        // Codex goes on without one that is not set, so an empty value stands for it.
        let from = |name: &str| format!("${{{name}:-}}");
        if let Some(command) = string(&entry["command"]) {
            (setup.command, setup.args) = (command, strings(&entry["args"]));
            setup.env = values(&entry["env"], &mut setup.secrets);
            more.extend(strings(&entry["env_vars"]).into_iter().map(|it| (it.clone(), from(&it))));
            more.retain(|new| !setup.env.iter().any(|it| it.0 == new.0));
            setup.env.append(&mut more);
        } else {
            setup.url = Some(string(&entry["url"])?);
            setup.headers = values(&entry["http_headers"], &mut setup.secrets);
            let bearer = string(&entry["bearer_token_env_var"]);
            more.extend(bearer.map(|it| ("Authorization".to_owned(), format!("Bearer ${{{it}}}"))));
            let named = entry["env_http_headers"].as_object().into_iter().flatten();
            more.extend(named.filter_map(|(header, it)| Some((header.clone(), from(it.as_str()?)))));
            more.retain(|new| !setup.headers.iter().any(|it| it.0.eq_ignore_ascii_case(&new.0)));
            setup.headers.append(&mut more);
        }
        let off = entry["enabled"] == false;
        Some(Stated { setup, unsupported: false, dropped: dropped(entry, &KNOWN), off, project: None })
    });
    all.collect()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn homes(user: &Path) -> Homes {
        Homes { user: user.to_owned(), claude: None, codex: None, variable: |_| None }
    }

    fn write(at: &Path, said: &str) {
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, said).unwrap();
    }

    #[test]
    fn a_server_is_found_once_with_all_who_name_it_and_without_its_secrets() {
        let dir = tempfile::tempdir().unwrap();
        let docs =
            r#"{ "command": "npx", "args": ["-y", "docs"], "env": { "KEY": "s3cret", "HOST": "${HOST}" } }"#;
        let shop = dir.path().join("shop").to_string_lossy().replace('\\', "/");
        write(
            &dir.path().join(".claude.json"),
            &format!(
                r#"{{ "mcpServers": {{ "docs": {docs} }},
                     "projects": {{ "{shop}": {{ "mcpServers": {{ "old": {{ "type": "sse", "url": "https://a.example" }} }} }} }} }}"#
            ),
        );
        let more = docs.replacen('{', r#"{ "disabled": true, "timeout": 5, "#, 1);
        write(
            &dir.path().join(".kiro/settings/mcp.json"),
            &format!(r#"{{ "mcpServers": {{ "docs": {more} }} }}"#),
        );
        write(&dir.path().join(".fx/mcp.json"), "{ broken");
        let all = found(&homes(dir.path()));
        assert_eq!(all.len(), 2);
        let docs = &all[0];
        assert_eq!((docs.setup.command.as_str(), docs.setup.args.len()), ("npx", 2));
        assert_eq!(docs.setup.secrets, ["KEY"]);
        let env = [("HOST".to_owned(), "${HOST}".to_owned()), ("KEY".to_owned(), String::new())];
        assert!(env.iter().all(|it| docs.setup.env.contains(it)));
        let from: Vec<_> = docs.from.iter().map(|it| (it.agent.as_str(), it.file.as_str(), it.off)).collect();
        assert_eq!(from, [("claude", "~/.claude.json", false), ("kiro", "~/.kiro/settings/mcp.json", true)]);
        assert_eq!(docs.dropped, ["timeout"]);
        assert!(all[1].unsupported);
        assert_eq!(all[1].from[0].project.as_deref(), Some("~/shop"));
        assert!(!serde_json::to_string(&all).unwrap().contains("s3cret"));
    }

    #[test]
    fn what_codex_takes_from_its_environment_comes_along() {
        let said = r#"
            [mcp_servers.web]
            url = "https://mcp.example.com"
            bearer_token_env_var = "WEB_TOKEN"
            http_headers = { "X-Team" = "blue" }
            env_http_headers = { "X-Who" = "WHO" }
            [mcp_servers.local]
            command = "local-mcp"
            env_vars = ["PATH_TO"]
            enabled = false
            startup_timeout_sec = 20
        "#;
        let all = codex(said);
        let web = all.iter().find(|it| it.setup.name == "web").unwrap();
        assert_eq!(web.setup.secrets, ["X-Team"]);
        let named = |name: &str| web.setup.headers.iter().find(|it| it.0 == name).map(|it| it.1.as_str());
        assert_eq!(named("Authorization"), Some("Bearer ${WEB_TOKEN}"));
        assert_eq!((named("X-Who"), named("X-Team")), (Some("${WHO:-}"), Some("")));
        let local = all.iter().find(|it| it.setup.name == "local").unwrap();
        assert_eq!(local.setup.env, [("PATH_TO".to_owned(), "${PATH_TO:-}".to_owned())]);
        assert!(local.off && local.dropped == ["startup_timeout_sec"]);
    }

    #[test]
    fn only_a_plain_reference_is_told() {
        assert!(refers("${TOKEN}") && refers("Bearer ${env:TOKEN}"));
        assert!(!refers("${TOKEN:-sk-1}") && !refers("abc${TOKEN}") && !refers("${}") && !refers("sk-1"));
    }
}
