//! What OpenCode may do without asking. It takes its rules from the environment; the last one that fits
//! counts, and `*` sorts before every name.

use crucible_proto::Mode;
use serde_json::{Value, json};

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

/// `base`, and everything that only looks at things.
fn look(base: &Value) -> Value {
    let mut rules = base.clone();
    for tool in
        ["codesearch", "glob", "grep", "list", "lsp", "todoread", "todowrite", "webfetch", "websearch"]
    {
        rules[tool] = "allow".into();
    }
    let secrets = if base["*"] == "deny" { "deny" } else { "ask" };
    rules["read"] = json!({ "*": "allow", "*.env": secrets, "*.env.*": secrets, "*.env.example": "allow" });
    // There is no way to answer one over this protocol.
    rules["question"] = "deny".into();
    rules
}
