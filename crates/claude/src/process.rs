//! How a `claude` process is started and what is said to it.

use std::path::Path;
use std::time::Instant;

use crucible_agent::process::{Dialect, Step};
use crucible_agent::{Crucible, Prompt, SessionSpec};
use crucible_proto::{Answer, Extra, Mode};
use serde_json::json;
use tokio::process::Command;
use uuid::Uuid;

use crate::translate::{INITIALIZE, Translator, is_lost};
use crate::{models, protocol};

/// What may look at things but change nothing.
const READ_ONLY_TOOLS: &str = "Read,Grep,Glob,WebFetch,WebSearch,AskUserQuestion,TodoWrite";

pub fn arguments(spec: &SessionSpec) -> Vec<String> {
    let mut arguments: Vec<String> = [
        "-p",
        "--output-format",
        "stream-json",
        "--input-format",
        "stream-json",
        "--verbose",
        "--include-partial-messages",
        // Says when Claude has taken a message.
        "--replay-user-messages",
        // Permission requests arrive as control requests.
        "--permission-prompt-tool",
        "stdio",
    ]
    .map(str::to_owned)
    .to_vec();
    let chosen = |extra, id| spec.extras.get(&extra).is_some_and(|it| it == id);
    let thinks = !chosen(Extra::Thinking, models::OFF);
    let mut add = |flag: &str, value: &str| arguments.extend([flag.to_owned(), value.to_owned()]);
    if thinks {
        add("--thinking-display", "summarized");
    }
    if let Some(native) = &spec.native {
        add("--resume", native);
    } else if let Some(from) = &spec.from {
        add("--resume", &from.native);
        add("--resume-session-at", &from.at);
    }
    if let Some(model) = &spec.model {
        let large = chosen(Extra::Window, models::LARGE) && !model.ends_with(models::LARGE_NAME);
        add("--model", &format!("{model}{}", if large { models::LARGE_NAME } else { "" }));
    }
    if let Some(effort) = &spec.effort {
        add("--effort", effort);
    }
    let branches = spec.native.is_none() && spec.from.is_some();
    match spec.mode {
        Mode::ReadOnly => {
            add("--tools", READ_ONLY_TOOLS);
            arguments.push("--strict-mcp-config".into());
        }
        Mode::Supervised => add("--permission-mode", "manual"),
        Mode::AcceptEdits => add("--permission-mode", "acceptEdits"),
        Mode::Automatic => add("--permission-mode", "auto"),
        Mode::Full => add("--permission-mode", "bypassPermissions"),
    }
    if branches {
        arguments.push("--fork-session".into());
    }
    if spec.off.iter().any(|it| crucible_agent::plugin_off(it).is_none()) {
        // A rule with only the server's name stands for all of its tools. A skill is denied under any of its names.
        let tools: Vec<_> = spec
            .off
            .iter()
            .filter(|it| crucible_agent::plugin_off(it).is_none())
            .map(|it| match it.strip_prefix(crucible_agent::SKILL) {
                Some(skill) => format!("Skill(skill:{skill})"),
                None => format!("mcp__{}", crate::translate::in_tools(it)),
            })
            .collect();
        add_more(&mut arguments, "--disallowedTools", &tools.join(","));
    }
    // Settings given here come before the user's own files, for this session alone.
    let plugins: serde_json::Map<String, serde_json::Value> = spec
        .off
        .iter()
        .filter_map(|it| crucible_agent::plugin_off(it))
        .map(|it| (it.to_owned(), false.into()))
        .collect();
    let mut settings = serde_json::Map::new();
    if !plugins.is_empty() {
        settings.insert("enabledPlugins".into(), plugins.into());
    }
    if chosen(Extra::Speed, models::FAST) {
        settings.insert("fastMode".into(), true.into());
    }
    if !thinks {
        settings.insert("alwaysThinkingEnabled".into(), false.into());
    }
    if spec.unsigned {
        // Neither the trailer of a commit nor the line and the link below a pull request. Older versions only know
        // the second name.
        settings.insert("attribution".into(), json!({ "commit": "", "pr": "", "sessionUrl": false }));
        settings.insert("includeCoAuthoredBy".into(), false.into());
    }
    if !settings.is_empty() {
        add_more(&mut arguments, "--settings", &serde_json::Value::Object(settings).to_string());
    }
    if !spec.note.is_empty() {
        add_more(&mut arguments, "--append-system-prompt", &spec.note);
    }
    let mut servers: serde_json::Map<String, serde_json::Value> =
        spec.servers.iter().map(crucible_agent::set_up).collect();
    if let Some(crucible) = &spec.crucible {
        let mut server = crucible.server();
        server["type"] = "stdio".into();
        servers.insert(Crucible::NAME.to_owned(), server);
    }
    if !servers.is_empty() {
        let config = serde_json::json!({ "mcpServers": servers });
        add_more(&mut arguments, "--mcp-config", &config.to_string());
    }
    arguments
}

fn add_more(arguments: &mut Vec<String>, flag: &str, value: &str) {
    arguments.extend([flag.to_owned(), value.to_owned()]);
}

pub fn command(program: &Path, spec: &SessionSpec) -> Command {
    let mut command = Command::new(program);
    command
        .args(arguments(spec))
        .current_dir(&spec.workdir)
        // Set if the daemon was started from within Claude Code, which would change how it behaves.
        .env_remove("CLAUDECODE")
        .env_remove("CLAUDE_CODE_ENTRYPOINT");
    command
}

fn id() -> String {
    Uuid::now_v7().to_string()
}

impl Dialect for Translator {
    fn start(&mut self) -> Vec<String> {
        vec![protocol::begin(INITIALIZE, self.asks_to_compact)]
    }

    fn lost(&self, said: &str) -> bool {
        is_lost(said)
    }

    fn send(&mut self, prompt: Prompt) -> Vec<String> {
        vec![Translator::send(self, &id(), &prompt)]
    }

    fn steer(&mut self, prompt: Prompt) -> Vec<String> {
        vec![Translator::steer(self, &id(), &prompt)]
    }

    fn answer(&mut self, native: &str, answer: &Answer) -> Vec<String> {
        Translator::answer(self, native, answer).into_iter().collect()
    }

    fn interrupt(&mut self) -> Vec<String> {
        vec![Translator::interrupt(self, &id())]
    }

    fn stop_background(&mut self, task: &str) -> Vec<String> {
        vec![protocol::stop_task(&id(), task)]
    }

    fn read(&mut self, line: &str) -> Step {
        Translator::read(self, line)
    }

    fn busy(&self) -> bool {
        self.background
    }

    fn due(&self) -> Option<Instant> {
        self.waits_for_call().then(|| self.aside.due()).flatten()
    }

    fn wake(&mut self) -> Step {
        let replies = if self.waits_for_call() { self.aside.wake(Instant::now()) } else { Vec::new() };
        Step { replies, ..Step::default() }
    }
}

#[cfg(test)]
mod tests {
    use crucible_proto::Point;

    use super::*;

    #[test]
    fn a_session_branches_off_until_it_has_its_own_id() {
        let from = Some(Point { native: "before".into(), at: "m7".into() });
        let spec = |native: Option<&str>| SessionSpec {
            thread: "t".into(),
            workdir: "/work".into(),
            native: native.map(str::to_owned),
            from: from.clone(),
            model: None,
            effort: None,
            extras: Default::default(),
            mode: Mode::Supervised,
            off: Vec::new(),
            crucible: None,
            servers: Vec::new(),
            asks_to_compact: false,
            goal: None,
            unsigned: false,
            note: String::new(),
        };
        let has =
            |arguments: &[String], wanted: &[&str]| arguments.windows(wanted.len()).any(|it| it == wanted);
        let crucible =
            Crucible { program: "/bin/crucible".into(), data: "/data".into(), token: "t0k".into() };
        let own = SessionSpec { crucible: Some(crucible), note: "In Crucible.".into(), ..spec(None) };
        let own = arguments(&own);
        assert!(has(&own, &["--append-system-prompt", "In Crucible."]));
        let at = own.iter().position(|it| it == "--mcp-config").expect("Crucible's own server");
        let config: serde_json::Value = serde_json::from_str(&own[at + 1]).unwrap();
        let server = &config["mcpServers"]["crucible"];
        assert_eq!(
            (server["command"].as_str(), server["args"][0].as_str()),
            (Some("/bin/crucible"), Some("mcp"))
        );
        assert_eq!(server["env"]["CRUCIBLE_TOKEN"], "t0k");
        // Servers set up in Crucible come in the same file.
        let docs = crucible_proto::McpSetup {
            name: "docs".into(),
            command: "docs-mcp".into(),
            args: vec!["--fast".into()],
            env: vec![("KEY".into(), "v".into())],
            ..Default::default()
        };
        let web = crucible_proto::McpSetup {
            name: "web".into(),
            url: Some("https://example.com/mcp".into()),
            ..Default::default()
        };
        let signed =
            crucible_proto::McpSetup { name: "signed".into(), token: Some("t0".into()), ..web.clone() };
        let set_up = arguments(&SessionSpec { servers: vec![docs, web, signed], ..spec(None) });
        let at = set_up.iter().position(|it| it == "--mcp-config").expect("the servers set up");
        let config: serde_json::Value = serde_json::from_str(&set_up[at + 1]).unwrap();
        assert_eq!(
            config["mcpServers"]["docs"],
            serde_json::json!({ "type": "stdio", "command": "docs-mcp", "args": ["--fast"], "env": { "KEY": "v" } })
        );
        assert_eq!(
            config["mcpServers"]["web"],
            serde_json::json!({ "type": "http", "url": "https://example.com/mcp" })
        );
        assert_eq!(config["mcpServers"]["signed"]["headers"]["Authorization"], "Bearer t0");
        let off = arguments(&SessionSpec { off: vec!["docs".into(), "tracker".into()], ..spec(None) });
        assert!(has(&off, &["--disallowedTools", "mcp__docs,mcp__tracker"]));
        // Those of the account and of a plugin are called differently in the names of tools.
        let off = vec!["claude.ai Google Drive".into(), "plugin:slack:slack".into(), "plugin:a@b".into()];
        let off = arguments(&SessionSpec { off, ..spec(None) });
        assert!(has(&off, &["--disallowedTools", "mcp__claude_ai_Google_Drive,mcp__plugin_slack_slack"]));
        assert!(off.iter().any(|it| it.contains(r#""enabledPlugins":{"a@b":false}"#)), "{off:?}");
        let skill = arguments(&SessionSpec { off: vec!["docs".into(), "skill:deploy".into()], ..spec(None) });
        assert!(has(&skill, &["--disallowedTools", "mcp__docs,Skill(skill:deploy)"]));
        let plugin = arguments(&SessionSpec { off: vec!["plugin:notes@market".into()], ..spec(None) });
        assert!(has(&plugin, &["--settings", r#"{"enabledPlugins":{"notes@market":false}}"#]));
        assert!(!has(&plugin, &["--disallowedTools"]));
        assert!(!has(&arguments(&spec(None)), &["--disallowedTools"]));
        let extras = [(Extra::Speed, "fast"), (Extra::Thinking, "off"), (Extra::Window, "1m")];
        let extras = extras.map(|(extra, id)| (extra, id.to_owned())).into();
        let told = arguments(&SessionSpec { extras, model: Some("claude-opus-4-6".into()), ..spec(None) });
        assert!(has(&told, &["--settings", r#"{"alwaysThinkingEnabled":false,"fastMode":true}"#]));
        assert!(has(&told, &["--model", "claude-opus-4-6[1m]"]) && !has(&told, &["--thinking-display"]));
        let unsigned = arguments(&SessionSpec { unsigned: true, ..spec(None) });
        let at = unsigned.iter().position(|it| it == "--settings").expect("settings of its own");
        let settings: serde_json::Value = serde_json::from_str(&unsigned[at + 1]).unwrap();
        assert_eq!(settings["attribution"], json!({ "commit": "", "pr": "", "sessionUrl": false }));
        assert_eq!(settings["includeCoAuthoredBy"], false);
        assert!(!has(&arguments(&spec(None)), &["--settings"]));
        let branches = arguments(&spec(None));
        assert!(has(&branches, &["--resume", "before", "--resume-session-at", "m7"]));
        assert!(has(&branches, &["--fork-session"]));
        let goes_on = arguments(&spec(Some("own")));
        assert!(has(&goes_on, &["--resume", "own"]) && !has(&goes_on, &["--fork-session"]));
    }
}
