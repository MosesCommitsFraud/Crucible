//! Asking Claude Code for its version and login. Nothing here opens a project.

use std::path::{Path, PathBuf};

use crucible_agent::Environment;
use crucible_agent::process::{self, ask};
use serde_json::Value;

pub fn find() -> Option<PathBuf> {
    process::find("claude")
}

/// The folders it keeps notes about. The rest of the file is nobody's business here.
pub fn projects(settings: &str) -> Vec<PathBuf> {
    let settings: Value = serde_json::from_str(settings).unwrap_or_default();
    settings["projects"].as_object().into_iter().flat_map(|it| it.keys()).map(PathBuf::from).collect()
}

pub struct Found {
    pub version: Option<String>,
    pub problem: Option<String>,
    /// See [`Account::who`](crucible_proto::Account::who).
    pub who: Option<u64>,
}

pub fn inspect(program: &Path, environment: &Environment) -> Found {
    let Some(version) = ask(program, &["--version"], environment) else {
        return Found { version: None, problem: Some("Claude Code does not start".into()), who: None };
    };
    // Fails when signed out but still answers. Older versions cannot tell; then the first turn shows whether the login works. The answer also
    // names the account, which is nobody's business here: only whether it is the same as another.
    let login: Option<Value> =
        ask(program, &["auth", "status"], environment).and_then(|answer| serde_json::from_str(&answer).ok());
    let signed_out = login.as_ref().is_some_and(|it| it["loggedIn"] == false);
    // One person may belong to several organizations, each with limits of its own.
    let who = login.and_then(|it| process::who(it["email"].as_str(), it["orgId"].as_str()));
    Found {
        version: version.split_whitespace().next().map(str::to_owned),
        problem: signed_out.then(|| "Claude Code is not signed in".into()),
        who: who.filter(|_| !signed_out),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_folders_are_taken_from_the_settings() {
        let settings = r#"{"projects": {"/code/a": {"lastCost": 1}, "/code/b": {}}, "userID": "x"}"#;
        assert_eq!(projects(settings), ["/code/a", "/code/b"].map(PathBuf::from));
        assert!(projects("not JSON").is_empty());
        assert!(projects("{}").is_empty());
    }
}
