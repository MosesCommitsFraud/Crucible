//! Lines that name an agent as an author, and messages without them.

/// Words in the names agents sign with. People are called Claude too.
const AGENTS: [&str; 8] =
    ["claude", "anthropic", "codex", "openai", "opencode", "copilot", "cursoragent", "gemini"];
/// What may stand beside them in the name of an agent, as versions do. With any other word it is a person.
const BESIDE: [&str; 24] = [
    "agent",
    "ai",
    "assistant",
    "bot",
    "by",
    "chatgpt",
    "cli",
    "code",
    "coding",
    "context",
    "cursor",
    "fable",
    "flash",
    "github",
    "google",
    "gpt",
    "haiku",
    "opus",
    "preview",
    "pro",
    "sonnet",
    "swe",
    "via",
    "with",
];
/// The accounts they have at GitHub like anybody else. Those of apps end with `[bot]`.
const ACCOUNTS: [&str; 3] = ["claude", "copilot", "cursoragent"];
/// Who makes them. People work there as well.
const MAKERS: [&str; 6] =
    ["anthropic.com", "claude.ai", "claude.com", "cursor.com", "openai.com", "opencode.ai"];

/// The addresses they sign with. A person may well be called like one of them.
const ADDRESSES: [&str; 6] = [
    "noreply@anthropic.com",
    "claude@anthropic.com",
    "noreply@openai.com",
    "codex@openai.com",
    "cursoragent@cursor.com",
    "copilot@github.com",
];
const PROGRAMS: [&str; 10] = [
    "claude",
    "claude code",
    "codex",
    "cursor",
    "github copilot",
    "copilot",
    "opencode",
    "grok",
    "antigravity",
    "gemini",
];

fn words(said: &str) -> impl Iterator<Item = &str> + Clone {
    said.split(|it: char| !it.is_alphanumeric()).filter(|it| !it.is_empty())
}

/// Whether only an agent has this name: `claude opus 4.6 (1m context)`, but not `claude monet`.
fn is_agents(name: &str) -> bool {
    let is_beside = |it: &str| BESIDE.contains(&it) || it.starts_with(|it: char| it.is_ascii_digit());
    let mut words = words(name);
    words.clone().any(|it| AGENTS.contains(&it)) && words.all(|it| AGENTS.contains(&it) || is_beside(it))
}

/// Whether an agent stands behind a name, an address, or both: `Claude <noreply@anthropic.com>`.
pub(crate) fn names_agent(person: &str) -> bool {
    // There may be several on one line.
    person.to_lowercase().split('>').any(|person| {
        let (name, address) = match person.rsplit_once('<') {
            Some((name, address)) => (name, address.trim()),
            None if person.contains('@') => ("", person.trim()),
            None => (person, ""),
        };
        let (login, server) = address.split_once('@').unwrap_or((address, ""));
        let (hosted, made) = (server == "users.noreply.github.com", MAKERS.contains(&server));
        // The number of the account stands before it.
        let login = login.split_once('+').filter(|_| hosted).map_or(login, |it| it.1);
        let app = login.strip_suffix("[bot]");
        let app = app
            .is_some_and(|it| words(it).any(|it| AGENTS.contains(&it) || ["cursor", "devin"].contains(&it)));
        let silent = ["noreply", "no-reply"].contains(&login);
        if app
            || ADDRESSES.contains(&address)
            || (made && (silent || is_agents(login)))
            || (hosted && ACCOUNTS.contains(&login))
        {
            return true;
        }
        // Somebody called Claude has an address where they can be reached.
        let own = !silent && !made && server.contains('.');
        let mut parts = name.split(['(', ')', '[', ']', '/', '&', '+']);
        parts.any(|it| is_agents(it) && !(own && it.trim() == "claude"))
    })
}

/// Whether the line, in small letters, says that an agent made it.
fn is_made_by_agent(line: &str) -> bool {
    let Some((_, with)) = line.split_once("generated with") else { return false };
    let (with, by) = with.split_once(" by ").unwrap_or((with, ""));
    words(with).any(|it| AGENTS.contains(&it)) || names_agent(by)
}

/// Whether a message has a line that names an agent as an author. Writing about one is fine, and so are people who
/// are called like one.
pub fn credits_agent(message: &str) -> bool {
    message
        .lines()
        .map(|line| line.trim().to_lowercase())
        .any(|line| line.strip_prefix("co-authored-by:").is_some_and(names_agent) || is_made_by_agent(&line))
}

/// The message without the lines in which agents sign. People stay, and so does what stands in a block of code.
pub fn without_credits(message: &str) -> String {
    let mut fence: Option<(char, usize)> = None;
    let mut kept: Vec<&str> = Vec::new();
    let mut gone = false;
    for line in message.lines() {
        let inner = line.trim_start_matches(' ');
        let code = line.len() - inner.len() >= 4 || line.starts_with('\t');
        let sign = inner.chars().next().filter(|it| ['`', '~'].contains(it) && !code);
        let long = sign.map_or(0, |sign| inner.chars().take_while(|it| *it == sign).count());
        if let Some(sign) = sign.filter(|_| long >= 3) {
            let rest = inner[long..].trim();
            match fence {
                None if sign == '~' || !rest.contains('`') => fence = Some((sign, long)),
                Some((open, least)) if open == sign && long >= least && rest.is_empty() => fence = None,
                _ => {}
            }
            kept.push(line);
        } else if fence.is_none() && !code && signs(line) {
            gone = true;
        } else {
            kept.push(line);
        }
    }
    if !gone {
        return message.to_owned();
    }
    while kept.last().is_some_and(|it| it.trim().is_empty()) {
        kept.pop();
    }
    kept.join("\n")
}

/// Whether an agent signs with the line, and nobody else.
fn signs(line: &str) -> bool {
    let line = line.trim();
    let line = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")).unwrap_or(line).trim();
    let lower = line.to_lowercase();
    if let Some(person) = lower.strip_prefix("co-authored-by:") {
        let Some((name, address)) = person.strip_suffix('>').and_then(|it| it.rsplit_once('<')) else {
            return false;
        };
        let bot = address.strip_suffix("+copilot@users.noreply.github.com");
        // People have GitHub's own address too.
        let shared = address == "noreply@github.com" && ["copilot", "github copilot"].contains(&name.trim());
        return ADDRESSES.contains(&address)
            || shared
            || bot.is_some_and(|it| !it.is_empty() && it.bytes().all(|it| it.is_ascii_digit()));
    }
    let said = lower.strip_prefix('🤖').unwrap_or(&lower).trim_start();
    let Some(by) = said.strip_prefix("generated with ").or_else(|| said.strip_prefix("generated by ")) else {
        return false;
    };
    let by = by.trim();
    // `[Claude Code](https://…)`. An address may end with a full stop of its own only outside of it.
    let by = by.strip_suffix(['.', '!']).unwrap_or(by);
    let name = match by.strip_prefix('[').and_then(|it| it.split_once("](https://")) {
        Some((name, address)) if address.ends_with(')') && !address.contains([' ', '[']) => name,
        Some(_) => return false,
        None => by,
    };
    PROGRAMS.contains(&name.trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn people_are_told_apart_from_agents_that_are_called_alike() {
        for person in [
            "Claude Monet <claude@example.org>",
            "Claude <claude.martin@example.org>",
            "Claude <12345+cmartin@users.noreply.github.com>",
            "Jean-Claude Dupont <jc@example.org>",
            "Marie Claude <marie@example.org>",
            "Claudette Colbert <claudette@example.org>",
            "Claude Monet",
            "Devin Smith <devin@example.org>",
            "Devin <12345+devin@users.noreply.github.com>",
            "Cursor Miller <cursor@example.org>",
            "Gemini Ganesan <gemini@example.org>",
            "Anna <anna@copilot-travel.example.org>",
            "Anna <anna@anthropic.com>",
            "Anna <anna@openai.com>",
            "GitHub <noreply@github.com>",
            "dependabot[bot] <49699333+dependabot[bot]@users.noreply.github.com>",
            "precursor[bot] <1+precursor[bot]@users.noreply.github.com>",
            "",
        ] {
            assert!(!names_agent(person), "{person}");
            assert!(!credits_agent(&format!("Fix it\n\nCo-authored-by: {person}")), "{person}");
        }
        for agent in [
            "Claude",
            "Claude <noreply@anthropic.com>",
            "Claude <noreply@example.invalid>",
            "Claude <claude@localhost>",
            "Claude <81847+claude@users.noreply.github.com>",
            "claude[bot] <209825114+claude[bot]@users.noreply.github.com>",
            "Claude Opus <noreply@anthropic.com>",
            "Claude Opus 4.6 (1M context) <noreply@anthropic.com>",
            "Claude Sonnet 4.5 <me@example.org>",
            "Claude Code <me@example.org>",
            "Anna <noreply@anthropic.com>",
            "Anna (Claude Code) <anna@example.org>",
            "aider (claude-3-5-sonnet) <aider@aider.chat>",
            "Codex <codex@openai.com>",
            "OpenAI Codex <me@example.org>",
            "GPT-5 Codex <me@example.org>",
            "chatgpt-codex-connector[bot] <1+chatgpt-codex-connector[bot]@users.noreply.github.com>",
            "Copilot <175728472+Copilot@users.noreply.github.com>",
            "Copilot <noreply@github.com>",
            "copilot-swe-agent[bot] <198982749+Copilot@users.noreply.github.com>",
            "Cursor <cursoragent@cursor.com>",
            "cursor[bot] <206951365+cursor[bot]@users.noreply.github.com>",
            "devin-ai-integration[bot] <158243242+devin-ai-integration[bot]@users.noreply.github.com>",
            "gemini-cli <me@example.org>",
            "opencode <noreply@opencode.ai>",
            "claude@anthropic.com",
            "Claude <noreply@anthropic.com>, Anna <anna@example.org>",
        ] {
            assert!(names_agent(agent), "{agent}");
            assert!(credits_agent(&format!("Fix it\n\nCo-Authored-By: {agent}")), "{agent}");
        }
    }

    #[test]
    fn what_an_agent_made_is_told_apart_from_what_a_person_made() {
        for line in [
            "🤖 Generated with [Claude Code](https://claude.com/claude-code)",
            "Generated with Claude Code",
            "Generated with the help of OpenAI's Codex",
            "Generated with love by Claude",
        ] {
            assert!(credits_agent(line), "{line}");
        }
        for line in [
            "Generated with love by Claude Monet",
            "Generated with claudette",
            "Drive Claude Code over stream-json",
            "Thanks to Claude",
        ] {
            assert!(!credits_agent(line), "{line}");
        }
    }

    #[test]
    fn only_agents_are_left_out() {
        let message = "Read the port\n\n* Keep `Generated with Codex` as it is\n\n\
            Co-authored-by: Anna <anna@example.org>\n\
            Co-Authored-By: Claude Opus <noreply@anthropic.com>\n\
            Co-authored-by: copilot-swe-agent <198982749+Copilot@users.noreply.github.com>\n\
            Co-authored-by: Copilot <noreply@github.com>\n\n\
            🤖 Generated with [Claude Code](https://claude.com/claude-code)\n";
        let left = "Read the port\n\n* Keep `Generated with Codex` as it is\n\n\
            Co-authored-by: Anna <anna@example.org>";
        assert_eq!(without_credits(message), left);
    }

    #[test]
    fn people_and_code_stay() {
        for message in [
            "Co-authored-by: Claude Monet <claude@example.org>\n",
            "Co-authored-by: Anna <noreply@github.com>\n",
            "Co-authored-by: Claude\n",
            "Generated with love\n",
            "This was generated with Codex and then rewritten\n",
            "    Generated with Codex\n",
            "```\nGenerated with Codex\n```\n",
            "~~~~\n~~~\nGenerated with Codex\n~~~~\n",
            "generated with [Codex](https://a.org) and more\n",
            "One\n\n\n",
        ] {
            assert_eq!(without_credits(message), message);
        }
        assert_eq!(without_credits("```\na\n```\n- Generated by Codex.\n"), "```\na\n```");
        assert_eq!(without_credits("Generated with Claude Code"), "");
    }
}
