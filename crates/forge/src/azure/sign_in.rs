//! Who asks. `az` has the sign-in, or the token is in the variable that `az` reads it from too.

use std::path::Path;
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use crucible_proto::{Failure, Reason};
use tokio::process::Command;

use crate::read::failed;
use crate::run::{Trouble, run};

/// `az` gives passes that hold for at least five more minutes.
const HOLDS: Duration = Duration::from_secs(4 * 60);
/// What Azure DevOps is called among all that `az` signs in to.
const SERVER: &str = "499b84ac-1321-427f-aa17-267ca6975798";
/// On Windows it is a script.
const PROGRAM: &str = if cfg!(windows) { "az.cmd" } else { "az" };

pub async fn header() -> Result<String, Failure> {
    if let Some(token) = std::env::var("AZURE_DEVOPS_EXT_PAT").ok().filter(|it| !it.is_empty()) {
        return Ok(format!("Authorization: Basic {}", STANDARD.encode(format!(":{token}"))));
    }
    static KNOWN: OnceLock<Mutex<Option<(Instant, String)>>> = OnceLock::new();
    let known = KNOWN.get_or_init(Mutex::default);
    let held = known.lock().unwrap_or_else(PoisonError::into_inner).clone();
    if let Some((_, header)) = held.filter(|it| it.0.elapsed() < HOLDS) {
        return Ok(header);
    }
    let header = format!("Authorization: Bearer {}", pass(Path::new(PROGRAM)).await?);
    *known.lock().unwrap_or_else(PoisonError::into_inner) = Some((Instant::now(), header.clone()));
    Ok(header)
}

async fn pass(program: &Path) -> Result<String, Failure> {
    let mut command = Command::new(program);
    command.args(["account", "get-access-token", "--resource", SERVER]);
    command.args(["--query", "accessToken", "--output", "tsv", "--only-show-errors"]);
    let said = run(command, &std::env::temp_dir(), "").await.map_err(|trouble| match trouble {
        Trouble::Missing => Reason::NoAzureProgram.into(),
        Trouble::Failed(said) => failed(said),
    })?;
    let pass = said.out.trim();
    if said.fine && !pass.is_empty() && !pass.contains(char::is_whitespace) {
        return Ok(pass.to_owned());
    }
    let error = said.error.trim();
    Err(if error.contains("az login") { Reason::NoAzureLogin.into() } else { failed(format!("az: {error}")) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn without_the_program_it_says_what_is_missing() {
        let failure = pass(Path::new("no-such-program-here")).await.unwrap_err();
        assert_eq!(failure.reason, Some(Reason::NoAzureProgram));
    }
}
