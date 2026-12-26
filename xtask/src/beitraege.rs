//! Contributions carry one author and nothing personal: no agent as author or co-author in new commits,
//! no home directory paths in tracked text files.

use std::fs;

use anyhow::Result;

use crate::{output, report, root};

const AGENTS: [&str; 8] =
    ["claude", "anthropic", "codex", "openai", "opencode", "copilot", "cursoragent", "gemini"];
/// Placeholder names that may follow a home folder in examples and tests.
const PLACEHOLDERS: [&str; 8] = ["me", "you", "user", "name", "runner", "a", "ada", "bob"];

pub fn run(range: Option<&str>) -> Result<()> {
    let root = root();
    let mut problems = Vec::new();
    let log = output(
        &root,
        "git",
        &["log", "--format=%h%x1f%an <%ae>%x1f%cn <%ce>%x1f%B%x1e", range.unwrap_or("HEAD")],
    )?;
    for commit in log.split('\x1e').map(str::trim).filter(|commit| !commit.is_empty()) {
        let mut fields = commit.splitn(4, '\x1f');
        let hash = fields.next().unwrap_or_default();
        let people = [fields.next().unwrap_or_default(), fields.next().unwrap_or_default()];
        if people.into_iter().any(names_agent) || fields.next().is_some_and(credits_agent) {
            problems.push(format!("commit {hash} credits an agent"));
        }
    }
    for file in output(&root, "git", &["ls-files"])?.lines() {
        let Ok(text) = fs::read_to_string(root.join(file)) else { continue };
        for (index, line) in text.lines().enumerate() {
            if personal_path(line) {
                problems.push(format!("{file}:{} contains a home directory path", index + 1));
            }
        }
    }
    report("contributions", &problems)
}

fn names_agent(person: &str) -> bool {
    let person = person.to_lowercase();
    AGENTS.iter().any(|agent| person.contains(agent))
}

fn credits_agent(message: &str) -> bool {
    message.lines().map(|line| line.trim().to_lowercase()).any(|line| {
        line.strip_prefix("co-authored-by:").is_some_and(names_agent)
            || (line.contains("generated with") && names_agent(&line))
    })
}

fn personal_path(line: &str) -> bool {
    // Within quotes each backslash stands there twice.
    let line = line.replace("\\\\", "\\");
    ["/Users/", "/home/", "\\Users\\"].iter().any(|home| {
        line.match_indices(home).any(|(at, _)| {
            let name: String = line[at + home.len()..]
                .chars()
                .take_while(|it| it.is_alphanumeric() || matches!(it, '.' | '-' | '_'))
                .collect();
            !name.is_empty() && !PLACEHOLDERS.contains(&name.to_lowercase().as_str())
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_credits_are_found_and_mentions_are_not() {
        assert!(credits_agent("Fix it\n\nCo-Authored-By: Claude <noreply@example.com>"));
        assert!(credits_agent("Fix it\n\nGenerated with [Claude Code](x)"));
        assert!(!credits_agent("Drive Claude Code over stream-json"));
        assert!(!credits_agent("Fix it\n\nCo-authored-by: A Person <a@example.com>"));
    }

    #[test]
    fn home_paths_are_found() {
        let path = |name: &str| format!("cd {}{name}/code", "/Users/");
        assert!(personal_path(&path("someone")));
        assert!(!personal_path(&path("me")));
        // As it is written within quotes.
        let quoted = |name: &str| format!("\"C:{0}Users{0}{name}{0}code\"", "\\".repeat(2));
        assert!(personal_path(&quoted("someone")) && !personal_path(&quoted("me")));
        assert!(!personal_path("GET /users/someone"));
    }
}
