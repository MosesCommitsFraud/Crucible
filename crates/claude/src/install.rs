//! Asking Claude Code for its version, login, models and limits. Nothing here opens a project or asks a model.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use crucible_agent::Environment;
use crucible_agent::process::{self, ask};
use crucible_proto::{Limit, Model};
use serde_json::Value;

use crate::translate::INITIALIZE;
use crate::{limits, models, protocol};

/// How long it may take to answer. Its start alone can take seconds.
const PATIENCE: Duration = Duration::from_secs(25);

/// The id of the request for the limits.
const USAGE: &str = "usage";

pub fn find() -> Option<PathBuf> {
    process::find("claude")
}

/// The folders it keeps notes about. The rest of the file is nobody's business here.
pub fn projects(settings: &str) -> Vec<PathBuf> {
    let settings: Value = serde_json::from_str(settings).unwrap_or_default();
    settings["projects"].as_object().into_iter().flat_map(|it| it.keys()).map(PathBuf::from).collect()
}

#[derive(Default)]
pub struct Found {
    pub version: Option<String>,
    pub problem: Option<String>,
    /// See [`Account::who`](crucible_proto::Account::who).
    pub who: Option<u64>,
    /// See [`Account::plan`](crucible_proto::Account::plan).
    pub plan: Option<String>,
    /// Whose login it is, for the user to see.
    pub email: Option<String>,
    /// Empty if it did not say.
    pub models: Vec<Model>,
    /// Empty for older versions and with an API key.
    pub limits: Vec<Limit>,
}

const BASE: &str = "ANTHROPIC_BASE_URL";

/// The host that is asked instead of Anthropic's, from its settings or its environment. Nothing else of the address
/// leaves this place, since it may hold a password.
pub fn endpoint(folder: Option<&Path>, environment: &Environment) -> Option<String> {
    let settings = folder.and_then(|it| std::fs::read(it.join("settings.json")).ok());
    let settings: Value = settings.and_then(|it| serde_json::from_slice(&it).ok()).unwrap_or_default();
    let set = environment.iter().rev().find(|it| it.0 == BASE).map(|it| it.1.clone());
    let set = set.or_else(|| std::env::var_os(BASE)).map(|it| it.to_string_lossy().into_owned());
    host(&settings["env"][BASE].as_str().map(str::to_owned).or(set)?)
}

fn host(address: &str) -> Option<String> {
    let (kind, rest) = address.trim().split_once("://")?;
    let known = ["http", "https"].iter().any(|it| kind.eq_ignore_ascii_case(it));
    let place = rest.split(['/', '?', '#', '\\']).next()?;
    let place = place.rsplit('@').next()?;
    let host = match place.strip_prefix('[') {
        Some(it) => it.split(']').next()?,
        None => place.split(':').next()?,
    };
    let host = host.to_ascii_lowercase();
    (known && !host.is_empty() && host != "api.anthropic.com").then_some(host)
}

/// With an `elsewhere` its own login says nothing about whether it works.
pub fn inspect(program: &Path, environment: &Environment, elsewhere: bool) -> Found {
    let Some(version) = ask(program, &["--version"], environment) else {
        return Found { problem: Some("Claude Code does not start".into()), ..Found::default() };
    };
    // Fails when signed out but still answers. Older versions cannot tell; then the first turn shows whether the login works.
    let login: Option<Value> =
        ask(program, &["auth", "status"], environment).and_then(|answer| serde_json::from_str(&answer).ok());
    let login = login.filter(|_| !elsewhere);
    let signed_out = login.as_ref().is_some_and(|it| it["loggedIn"] == false);
    let plan = login.as_ref().and_then(|it| it["subscriptionType"].as_str()).map(plan);
    // One person may belong to several organizations, each with limits of its own.
    let email = login.as_ref().and_then(|it| it["email"].as_str()).map(str::to_owned);
    let who = login.and_then(|it| process::who(it["email"].as_str(), it["orgId"].as_str()));
    let (models, limits) = if signed_out { Default::default() } else { question(program, environment) };
    Found {
        version: version.split_whitespace().next().map(str::to_owned),
        problem: signed_out.then(|| "Claude Code is not signed in".into()),
        who: who.filter(|_| !signed_out),
        plan: plan.filter(|_| !signed_out),
        email: email.filter(|_| !signed_out),
        models,
        limits,
    }
}

/// What a subscription is called where it is sold.
fn plan(kind: &str) -> String {
    let name = match kind {
        "max20" => "Ultra",
        "max" | "max5" => "Max",
        "pro" => "Pro",
        "team" => "Team",
        "enterprise" => "Enterprise",
        "free" => "Free",
        other => other,
    };
    format!("Claude {name} Subscription")
}

/// Asks a short-lived session for the models and the limits. It gets no message, so nothing reaches a model, and it
/// runs no hook, starts no server and leaves no conversation behind.
pub fn question(program: &Path, environment: &Environment) -> (Vec<Model>, Vec<Limit>) {
    let mut command = Command::new(program);
    command
        .args(["-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose"])
        .args(["--no-session-persistence", "--strict-mcp-config"])
        .args(["--settings", r#"{"disableAllHooks":true}"#])
        .current_dir(std::env::temp_dir())
        .envs(environment.clone())
        .env("ENABLE_CLAUDEAI_MCP_SERVERS", "false")
        .env("CLAUDE_CODE_AUTO_CONNECT_IDE", "0")
        .env_remove("CLAUDECODE")
        .env_remove("CLAUDE_CODE_ENTRYPOINT");
    let first = [protocol::control(INITIALIZE, "initialize"), protocol::usage(USAGE)];
    let mut found = (Vec::new(), Vec::new());
    process::converse(command, "Claude Code", PATIENCE, &first, |line, _| {
        let answer = &line["response"];
        if answer["request_id"] == INITIALIZE {
            found.0 = models::read(&answer["response"]).unwrap_or_default();
        }
        let last = answer["request_id"] == USAGE;
        if last {
            found.1 = limits::asked(&answer["response"]);
        }
        last
    });
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_host_of_an_own_endpoint_is_told() {
        let host = |it: &str| host(it).unwrap_or_default();
        assert_eq!(host("https://user:secret@Proxy.example:8443/v1?key=secret"), "proxy.example");
        assert_eq!(host("http://[::1]:4000/"), "::1");
        for none in ["https://api.anthropic.com/v1", "proxy.example", "file:///tmp/a", "https://", ""] {
            assert_eq!(host(none), "", "{none}");
        }
    }

    #[test]
    fn its_settings_say_more_than_the_environment() {
        let folder = tempfile::tempdir().unwrap();
        let environment = vec![(BASE.into(), "https://one.example".into())];
        let endpoint = || endpoint(Some(folder.path()), &environment);
        assert_eq!(endpoint().as_deref(), Some("one.example"));
        let settings =
            r#"{"env": {"ANTHROPIC_BASE_URL": "https://two.example/x", "ANTHROPIC_AUTH_TOKEN": "t"}}"#;
        std::fs::write(folder.path().join("settings.json"), settings).unwrap();
        assert_eq!(endpoint().as_deref(), Some("two.example"));
    }

    #[test]
    fn only_the_folders_are_taken_from_the_settings() {
        let settings = r#"{"projects": {"/code/a": {"lastCost": 1}, "/code/b": {}}, "userID": "x"}"#;
        assert_eq!(projects(settings), ["/code/a", "/code/b"].map(PathBuf::from));
        assert!(projects("not JSON").is_empty());
        assert!(projects("{}").is_empty());
    }
}
