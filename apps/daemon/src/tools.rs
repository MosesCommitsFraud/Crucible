//! The programs of the system that source control goes through.

use std::process::Stdio;
use std::time::Duration;

use crucible_proto::Installed;
use tokio::process::Command;

/// Git itself, and the programs of GitHub and GitLab for issues and pull requests.
const KNOWN: [&str; 3] = ["git", "gh", "glab"];
/// One that takes longer to say its version is of no use.
const PATIENCE: Duration = Duration::from_secs(5);

/// Each of them, with its version if it is installed.
pub async fn all() -> Vec<Installed> {
    let mut tools = Vec::with_capacity(KNOWN.len());
    for id in KNOWN {
        tools.push(Installed { id: id.into(), version: version(id).await });
    }
    tools
}

async fn version(program: &str) -> Option<String> {
    let mut command = Command::new(program);
    command.arg("--version").stdin(Stdio::null()).stderr(Stdio::null()).kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let output = tokio::time::timeout(PATIENCE, command.output()).await.ok()?.ok()?;
    output.status.success().then(|| named(&String::from_utf8_lossy(&output.stdout))).flatten()
}

/// The number in what a program says about itself, such as `git version 2.47.0`.
fn named(said: &str) -> Option<String> {
    let mut words = said.lines().next()?.split_whitespace();
    words.find(|it| it.starts_with(|sign: char| sign.is_ascii_digit())).map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_is_the_first_number_a_program_names() {
        assert_eq!(named("git version 2.47.0.windows.1\n").as_deref(), Some("2.47.0.windows.1"));
        assert_eq!(named("gh version 2.60.1 (2026-10-25)\nhttps://example.org\n").as_deref(), Some("2.60.1"));
        assert_eq!(named("no number here"), None);
        assert_eq!(named(""), None);
    }
}
