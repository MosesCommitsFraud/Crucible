//! The programs of the system that source control goes through.

use std::process::Stdio;
use std::time::Duration;

use crucible_proto::Installed;
use tokio::process::Command;

/// Git itself, and the programs of GitHub, GitLab, Forgejo and Gitea for issues and pull requests, with how each is
/// asked for its version. Another program is called `gt` too, and it does not know `version`.
const KNOWN: [(&str, &str); 5] =
    [("git", "--version"), ("gh", "--version"), ("glab", "--version"), ("fj", "version"), ("gt", "version")];
/// One that takes longer to say its version is of no use.
const PATIENCE: Duration = Duration::from_secs(5);

/// Each of them, with its version if it is installed.
pub async fn all() -> Vec<Installed> {
    let mut tools = Vec::with_capacity(KNOWN.len());
    for (id, how) in KNOWN {
        tools.push(Installed { id: id.into(), version: version(id, how).await });
    }
    tools
}

async fn version(program: &str, how: &str) -> Option<String> {
    let mut command = Command::new(program);
    command.arg(how).stdin(Stdio::null()).stderr(Stdio::null()).kill_on_drop(true);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    let output = tokio::time::timeout(PATIENCE, command.output()).await.ok()?.ok()?;
    output.status.success().then(|| named(&String::from_utf8_lossy(&output.stdout))).flatten()
}

/// The number in what a program says about itself, such as `git version 2.47.0`.
fn named(said: &str) -> Option<String> {
    let mut words = said.lines().next()?.split_whitespace().map(|it| it.trim_start_matches('v'));
    words.find(|it| it.starts_with(|sign: char| sign.is_ascii_digit())).map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_is_the_first_number_a_program_names() {
        assert_eq!(named("git version 2.47.0.windows.1\n").as_deref(), Some("2.47.0.windows.1"));
        assert_eq!(named("gh version 2.60.1 (2026-10-25)\nhttps://example.org\n").as_deref(), Some("2.60.1"));
        assert_eq!(named("fj v0.6.0\n").as_deref(), Some("0.6.0"));
        assert_eq!(named("no number here"), None);
        assert_eq!(named(""), None);
    }
}
