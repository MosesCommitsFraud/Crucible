//! The programs of the system that source control goes through.

use std::process::Stdio;
use std::time::Duration;

use crucible_proto::Installed;
use tokio::process::Command;

/// Git itself, and the programs of GitHub, GitLab, Forgejo, Gitea and Azure DevOps for issues and pull requests, with
/// how each is asked for its version. Another program is called `gt` too, and it does not know `version`. `az` looks for
/// updates on `--version`.
const KNOWN: [(&str, &[&str]); 6] = [
    ("git", &["--version"]),
    ("gh", &["--version"]),
    ("glab", &["--version"]),
    ("fj", &["version"]),
    ("gt", &["version"]),
    ("az", &["version", "--output", "tsv"]),
];
/// `az` takes seconds to start. One that takes longer than this is of no use.
const PATIENCE: Duration = Duration::from_secs(10);

/// Each of them, with its version if it is installed.
pub async fn all() -> Vec<Installed> {
    let asked = KNOWN.map(|(id, how)| (id, tokio::spawn(version(id, how))));
    let mut tools = Vec::with_capacity(KNOWN.len());
    for (id, version) in asked {
        tools.push(Installed { id: id.into(), version: version.await.ok().flatten() });
    }
    tools
}

async fn version(program: &'static str, how: &'static [&str]) -> Option<String> {
    // On Windows it is a script, which is only found by its whole name.
    let program = if cfg!(windows) && program == "az" { "az.cmd" } else { program };
    let mut command = Command::new(program);
    command.args(how).stdin(Stdio::null()).stderr(Stdio::null()).kill_on_drop(true);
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
        assert_eq!(named("2.67.0\t2.67.0\t1.1.0\n").as_deref(), Some("2.67.0"));
        assert_eq!(named("no number here"), None);
        assert_eq!(named(""), None);
    }
}
