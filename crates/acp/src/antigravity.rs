//! Antigravity. It names what its tools take in its own way, and may go on after a turn by itself.

use std::collections::HashSet;

use crucible_agent::{SessionSpec, clip};
use crucible_proto::{Account, Mode, Model, Tool, ToolClass, ToolState};
use serde_json::{Value, json};

use crate::agent::{Agent, Lacking, News, Steering, Whose, Wish};
use crate::provider::{Kind, Look};
use crate::tools::text;

/// Stands for the model Antigravity takes by itself. Its models are only known once a session is open.
const USUAL: &str = "default";
/// What it prints instead of an answer when it is not signed in.
const SIGN_IN: &str = "Open the following link to authenticate the ACP server";
/// Its own question to the user comes as a request for permission with such an id.
const QUESTION: &str = "interaction_";
const STEPS: &str = "update_steps";
const SUBAGENTS: [&str; 2] = ["start_subagent", "invoke_subagent"];
const SCHEDULE: &str = "schedule";

/// From here on it serves every client, and takes a message during a turn as a part of it.
const OLDEST: [u32; 3] = [1, 5, 1];
/// From here on the model only finds servers right away that are named to it.
const NAMES_SERVERS: [u32; 3] = [1, 5, 26];

pub static KIND: Kind = Kind {
    id: "antigravity",
    name: "Antigravity",
    program: "agy",
    arguments: |_| &["acp"],
    // An update would replace the program under running sessions.
    variables: &[("AGY_CLI_DISABLE_AUTO_UPDATE", "true")],
    modes: &[Mode::Supervised, Mode::AcceptEdits, Mode::Automatic, Mode::Full],
    sign_in: &["acp", "--login"],
    sign_out: &[],
    agent: |_| Box::new(Antigravity::default()),
    look,
    history: None,
    more: None,
};

fn look(_: &Look, account: &mut Account) {
    if account.version.as_deref().and_then(version).is_some_and(|it| it < OLDEST) {
        let [major, minor, patch] = OLDEST;
        account.problem = Some(format!("Antigravity {major}.{minor}.{patch} or newer is needed"));
    }
    if account.models.is_empty() {
        account.models.push(usual());
    }
}

fn usual() -> Model {
    Model::new(USUAL, "Antigravity")
}

fn version(said: &str) -> Option<[u32; 3]> {
    let said = said.trim().trim_start_matches("agy_acp_server_").trim_start_matches('v');
    let mut parts = said.splitn(3, '.');
    let mut next = || {
        let part = parts.next()?;
        part[..part.find(|it: char| !it.is_ascii_digit()).unwrap_or(part.len())].parse().ok()
    };
    Some([next()?, next()?, next()?])
}

/// What its tools call something, and what the protocol's own examples call it.
const NAMES: [(&str, &[&str]); 3] = [
    ("command", &["CommandLine", "command_line", "commandLine"]),
    ("cwd", &["Cwd", "WorkingDirectory", "working_dir", "workingDir"]),
    (
        "path",
        &["TargetFile", "target_file", "AbsolutePath", "absolute_path", "Path", "File", "DirectoryPath"],
    ),
];

#[derive(Default)]
struct Antigravity {
    session: String,
    /// The subagents whose call is known.
    children: HashSet<String>,
    /// The calls that only change its list of steps.
    steps: HashSet<String>,
}

/// The tool a title such as "Running start_subagent" or "Run start_subagent?" is about.
fn named(title: &str) -> &str {
    let name = title.strip_prefix("Running ").or_else(|| title.strip_prefix("Run ")).unwrap_or_default();
    name.trim_end_matches('?')
}

/// Whether a call starts subagents. The tools of a server may have the same names.
fn starts(call: &Value) -> bool {
    let input = &call["rawInput"];
    let name = named(text(&call["title"]));
    call["_meta"]["is_mcp_tool_call"] != true
        && (SUBAGENTS.contains(&name) || name == "swarm" && input["action"] == "add")
}

impl Antigravity {
    /// The subagent a call belongs to. It is a part of the call's id.
    fn child(&self, call: &str) -> Option<String> {
        let (child, rest) = call.split_once(':')?;
        let id = child.len() == 36 && child.chars().all(|it| it.is_ascii_hexdigit() || it == '-');
        (id && !rest.trim().is_empty() && !child.eq_ignore_ascii_case(&self.session))
            .then(|| child.to_owned())
    }
}

impl Agent for Antigravity {
    fn name(&self) -> &'static str {
        KIND.name
    }

    fn login(&self, hello: &Value) -> Option<String> {
        let offered = hello["authMethods"].as_array().into_iter().flatten();
        let google = "oauth-personal";
        let mut offered = offered.filter_map(|it| it["id"].as_str());
        let first = offered.clone().next().unwrap_or(google);
        Some(offered.find(|it| *it == google).unwrap_or(first).to_owned())
    }

    fn refused(&self, line: &str) -> Option<String> {
        line.contains(SIGN_IN).then(|| "Antigravity is not signed in".to_owned())
    }

    fn session(&self, hello: &Value, note: &str) -> Value {
        let mut own = serde_json::Map::new();
        let version = hello["agentInfo"]["version"].as_str().and_then(version);
        if version.is_some_and(|it| it >= NAMES_SERVERS) {
            own.insert("eagerMcpServers".into(), json!([crucible_agent::Crucible::NAME]));
        }
        if self.appends(hello) && !note.is_empty() {
            own.insert("systemPrompt".into(), json!({ "append": note }));
        }
        if own.is_empty() { Value::Null } else { json!({ "antigravity": own }) }
    }

    fn appends(&self, hello: &Value) -> bool {
        hello["agentCapabilities"]["_meta"]["antigravity"]["systemPrompt"]["append"] == true
    }

    fn opened(&mut self, native: &str) {
        self.session = native.to_owned();
    }

    fn http(&self) -> bool {
        true
    }

    fn wishes(&self, spec: &SessionSpec) -> Vec<Wish> {
        // An older name of a model may not be listed, but is still taken.
        let model = spec.model.clone().filter(|it| it != USUAL);
        let model = model.map(|it| Wish::new("model", it).or(Lacking::TryKnown));
        let mut wishes: Vec<Wish> = model.into_iter().collect();
        wishes.extend(spec.effort.clone().map(|it| Wish::new("thought_level", it)));
        // It refuses the modes that go further, so Crucible answers for the user there.
        let modes: &[&str] = if spec.mode == Mode::Automatic { &["auto", "default"] } else { &["default"] };
        wishes.push(Wish::any("mode", modes.iter().map(|it| (*it).to_owned()).collect()).or(Lacking::Fail));
        wishes
    }

    fn usual(&self) -> Option<Model> {
        Some(usual())
    }

    fn thinking(&self) -> Option<&'static str> {
        Some("thought_level")
    }

    fn steering(&self, _: &Value) -> Option<Steering> {
        Some(Steering::Prompt(Value::Null))
    }

    fn mixes_prompts(&self) -> bool {
        true
    }

    fn wakes(&self, _: &Value) -> bool {
        true
    }

    /// A command it waits for, or a time. A daemon may never end.
    fn outlives(&self, tool: &Tool) -> bool {
        named(&tool.name) == SCHEDULE || tool.class == ToolClass::Command && tool.input["IsDaemon"] != true
    }

    fn stopped(&self, reason: &str) -> Option<&'static str> {
        (reason == "refusal").then_some("The quota of Antigravity is used up for now")
    }

    fn see(&mut self, update: &mut Value) -> (Whose, Option<News>) {
        if !matches!(text(&update["sessionUpdate"]), "tool_call" | "tool_call_update") {
            return (Whose::Own, None);
        }
        let call = text(&update["toolCallId"]).to_owned();
        if let Some(child) = self.child(&call) {
            // Without the call that started it there is no place for what it does.
            let known = self.children.contains(&child);
            return (if known { Whose::Child(child) } else { Whose::Nobody }, None);
        }
        if named(text(&update["title"])) == STEPS && matches!(text(&update["kind"]), "" | "other") {
            self.steps.insert(call.clone());
        }
        if self.steps.contains(&call) {
            if matches!(text(&update["status"]), "completed" | "failed") {
                self.steps.remove(&call);
            }
            let Some(steps) = update["rawInput"]["steps"].as_array() else { return (Whose::Nobody, None) };
            let steps = steps.iter().filter(|it| it["title"].is_string()).map(|it| {
                let done = it["status"] == "done";
                let status = if done { &json!("completed") } else { &it["status"] };
                json!({ "content": it["title"], "status": status })
            });
            *update = json!({ "sessionUpdate": "plan", "entries": steps.collect::<Value>() });
            return (Whose::Own, None);
        }
        // One of a swarm says who it is, the others are only known by their call.
        if let Some(child) = update["rawOutput"]["conversation_id"].as_str() {
            self.children.insert(child.to_owned());
            return (Whose::Starts(child.to_owned()), None);
        }
        (if starts(update) { Whose::Starts(call) } else { Whose::Own }, None)
    }

    fn tidy(&self, update: &Value) -> Value {
        let mut update = update.clone();
        if let Some(input) = update["rawInput"].as_object_mut() {
            for (name, others) in NAMES {
                // Its own name counts, even if the model added the other one.
                let filled = |it: &&&str| text(&input.get(**it).cloned().unwrap_or_default()).trim() != "";
                if let Some(value) = others.iter().find(filled).copied().and_then(|it| input.remove(it)) {
                    input.insert(name.into(), value);
                }
            }
            // The change is shown as such.
            input.remove("CodeContent");
        }
        update
    }

    fn asker(&self, call: &Value) -> Whose {
        self.child(text(&call["toolCallId"])).map_or(Whose::Own, Whose::Child)
    }

    fn questions(&self, params: &Value) -> bool {
        text(&params["toolCall"]["toolCallId"]).starts_with(QUESTION)
    }

    fn call(&self, tool: &mut Tool, update: &Value) {
        let input = &tool.input;
        if !input["command"].is_null() && tool.class == ToolClass::Other {
            tool.class = ToolClass::Command;
        }
        if tool.class == ToolClass::Task {
            let launches = input["Subagents"].as_array().map_or(std::slice::from_ref(input), Vec::as_slice);
            let roles: Vec<&str> = launches.iter().filter_map(|it| it["Role"].as_str()).collect();
            if !roles.is_empty() {
                tool.title = roles.join(", ");
            }
        }
        let output = &update["rawOutput"];
        let said = output["combinedOutput"].as_str().or(output["combined_output"].as_str());
        if let Some(said) = said {
            tool.output = clip(said.trim_end());
        }
        // It calls a command done even if that failed.
        let code = output["exitCode"].as_i64().or(output["exit_code"].as_i64());
        if tool.state == ToolState::Done && tool.class == ToolClass::Command && code.is_some_and(|it| it != 0)
        {
            tool.state = ToolState::Failed;
        }
    }
}

#[cfg(test)]
mod tests;
