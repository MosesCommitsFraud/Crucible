//! What OpenCode may do without asking. Version 2 gets its rules with the session, version 1 from the
//! environment. The last one that fits counts.

use crucible_agent::{SKILL, SessionSpec, server_off};
use crucible_proto::Mode;
use serde_json::{Value, json};

/// Everything that only looks at things, or at the agent's own notes.
const LOOKS: [&str; 9] =
    ["codesearch", "glob", "grep", "list", "lsp", "todoread", "todowrite", "webfetch", "websearch"];
/// What asks by itself for everything it does. Scripts in `execute` can only call other tools.
const PASSES: [&str; 3] = ["execute", "skill", "subagent"];

/// The rules of a session of version 2. They come after those of the user and the project.
pub fn rules(spec: &SessionSpec) -> Value {
    let rule = |action: &str, resource: &str, effect: &str| json!({ "action": action, "resource": resource, "effect": effect });
    let all = |actions: &[&str]| actions.iter().map(|it| rule(it, "*", "allow")).collect::<Vec<_>>();
    let look = |base: &str| {
        let mut rules = vec![rule("*", "*", base)];
        rules.extend(all(&LOOKS));
        rules.push(rule("read", "*", "allow"));
        rules.extend(["*.env", "*.env.*"].map(|it| rule("read", it, base)));
        rules.push(rule("read", "*.env.example", "allow"));
        rules
    };
    let mut rules = match spec.mode {
        Mode::ReadOnly => look("deny"),
        Mode::Full => vec![rule("*", "*", "allow")],
        Mode::Supervised | Mode::Automatic => [look("ask"), all(&PASSES)].concat(),
        Mode::AcceptEdits => [look("ask"), all(&PASSES), all(&["edit"])].concat(),
    };
    rules.push(rule("question", "*", "allow"));
    let off = spec.off.iter();
    rules.extend(off.filter_map(|it| match it.strip_prefix(SKILL) {
        Some(skill) => Some(rule("skill", skill, "deny")),
        // A server's tools begin with its name.
        None => server_off(it).then(|| rule(&format!("{it}_*"), "*", "deny")),
    }));
    rules.into()
}

/// The agent that can only look. An agent's own rules come after all others, so nothing the user or a
/// project allows gets past them.
pub const READ_ONLY: &str = "crucible-read-only";

pub fn environment(mode: Mode) -> Vec<(&'static str, String)> {
    let agent = || {
        let rules = look(&json!({ "*": "deny" }));
        json!({ "agent": { READ_ONLY: { "mode": "primary", "permission": rules } } })
    };
    match mode {
        Mode::ReadOnly => vec![("OPENCODE_CONFIG_CONTENT", agent().to_string())],
        Mode::AcceptEdits => {
            let mut rules = look(&json!({ "*": "ask", "task": "allow", "skill": "allow" }));
            rules["edit"] = "allow".into();
            vec![("OPENCODE_PERMISSION", rules.to_string())]
        }
        Mode::Full => {
            let rules = json!({
                "*": "allow", "external_directory": "allow", "doom_loop": "allow", "question": "deny"
            });
            vec![("OPENCODE_PERMISSION", rules.to_string())]
        }
        // OpenCode has nothing that decides by itself, so that mode is not offered.
        Mode::Supervised | Mode::Automatic => {
            let rules = look(&json!({ "*": "ask", "task": "allow", "skill": "allow" }));
            vec![("OPENCODE_PERMISSION", rules.to_string())]
        }
    }
}

/// The same for version 1.
fn look(base: &Value) -> Value {
    let mut rules = base.clone();
    for tool in LOOKS {
        rules[tool] = "allow".into();
    }
    let secrets = if base["*"] == "deny" { "deny" } else { "ask" };
    rules["read"] = json!({ "*": "allow", "*.env": secrets, "*.env.*": secrets, "*.env.example": "allow" });
    // There is no way to answer one over this protocol.
    rules["question"] = "deny".into();
    rules
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the last rule that fits says.
    fn effect(rules: &Value, action: &str, resource: &str) -> String {
        let fits = |rule: &str, it: &str| match (rule.strip_prefix('*'), rule.strip_suffix('*')) {
            (Some(""), _) => true,
            (Some(end), _) => it.ends_with(end),
            (_, Some(start)) => it.starts_with(start),
            _ => rule == it,
        };
        let rules = rules.as_array().unwrap().iter().rev();
        let mut rules = rules.filter(|it| {
            fits(it["action"].as_str().unwrap(), action) && fits(it["resource"].as_str().unwrap(), resource)
        });
        rules.next().unwrap()["effect"].as_str().unwrap().to_owned()
    }

    fn of(mode: Mode, off: &[&str]) -> Value {
        rules(&SessionSpec {
            thread: String::new(),
            workdir: "/work".into(),
            native: None,
            from: None,
            model: None,
            effort: None,
            extras: Default::default(),
            mode,
            off: off.iter().map(|it| it.to_string()).collect(),
            crucible: None,
            servers: Vec::new(),
            asks_to_compact: false,
            goal: None,
            unsigned: false,
            note: String::new(),
        })
    }

    #[test]
    fn each_mode_asks_for_what_it_should() {
        let modes = [Mode::ReadOnly, Mode::Supervised, Mode::AcceptEdits, Mode::Full].map(|it| of(it, &[]));
        let each = |action: &str, resource: &str| modes.each_ref().map(|it| effect(it, action, resource));
        assert_eq!(each("shell", "ls"), ["deny", "ask", "ask", "allow"]);
        assert_eq!(each("edit", "a.txt"), ["deny", "ask", "allow", "allow"]);
        assert_eq!(each("external_directory", "/etc/*"), ["deny", "ask", "ask", "allow"]);
        assert_eq!(each("crucible_threads", "*"), ["deny", "ask", "ask", "allow"]);
        assert_eq!(each("read", "a.txt"), ["allow"; 4]);
        assert_eq!(each("read", "x.env"), ["deny", "ask", "ask", "allow"]);
        assert_eq!(each("question", "*"), ["allow"; 4]);
        assert_eq!(each("subagent", "general"), ["deny", "allow", "allow", "allow"]);
    }

    #[test]
    fn what_is_switched_off_stays_off_in_every_mode() {
        let rules = of(Mode::Full, &["docs", "skill:pdf", "plugin:some"]);
        assert_eq!(effect(&rules, "docs_find", "*"), "deny");
        assert_eq!(effect(&rules, "skill", "pdf"), "deny");
        assert_eq!(effect(&rules, "skill", "other"), "allow");
        assert_eq!(effect(&rules, "plugin:some_x", "*"), "allow");
    }
}
