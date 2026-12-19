//! Asking Claude Code for its version and login. Nothing here opens a project.

use std::path::{Path, PathBuf};

use crucible_agent::Environment;
use crucible_agent::process::{self, ask};
use serde_json::Value;

pub fn find() -> Option<PathBuf> {
    process::find("claude")
}

pub struct Found {
    pub version: Option<String>,
    pub problem: Option<String>,
}

pub fn inspect(program: &Path, environment: &Environment) -> Found {
    let Some(version) = ask(program, &["--version"], environment) else {
        return Found { version: None, problem: Some("Claude Code does not start".into()) };
    };
    // Fails when signed out but still answers. Older versions cannot tell; then the first turn shows whether the login works. The answer also
    // names the account, which is nobody's business here.
    let login: Option<Value> =
        ask(program, &["auth", "status"], environment).and_then(|answer| serde_json::from_str(&answer).ok());
    let signed_out = login.is_some_and(|it| it["loggedIn"] == false);
    Found {
        version: version.split_whitespace().next().map(str::to_owned),
        problem: signed_out.then(|| "Claude Code is not signed in".into()),
    }
}
