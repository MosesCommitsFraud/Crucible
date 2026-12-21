//! The lines written to Codex. What it writes is read field by field in `translate`, because new versions
//! add kinds and fields.

use crucible_agent::{Prompt, SessionSpec};
use crucible_proto::{Mode, Model, Server, ServerState, Skill};
use serde_json::{Value, json};

/// Ids of the requests every session starts with. Later ones count up from [`FIRST_ID`].
pub const INITIALIZE: u64 = 0;
pub const MODELS: u64 = 1;
pub const ACCOUNT: u64 = 2;
pub const THREAD: u64 = 3;
pub const SKILLS: u64 = 4;
pub const LIMITS: u64 = 5;
pub const SERVERS: u64 = 6;
pub const FIRST_ID: u64 = 10;

pub fn request(id: u64, method: &str, params: &Value) -> String {
    format!("{}\n", json!({ "id": id, "method": method, "params": params }))
}

/// Answers a request of Codex. `id` is the JSON it came with.
pub fn reply(id: &Value, result: &Value) -> String {
    format!("{}\n", json!({ "id": id, "result": result }))
}

/// Codex waits for an answer to every request, also to those we do not know.
pub fn unsupported(id: &Value, method: &str) -> String {
    let error = json!({ "code": -32601, "message": format!("Crucible does not handle {method}") });
    format!("{}\n", json!({ "id": id, "error": error }))
}

/// What has to be said before anything else.
pub fn greeting() -> Vec<String> {
    let client = json!({ "name": "crucible", "title": "Crucible", "version": env!("CARGO_PKG_VERSION") });
    vec![
        request(INITIALIZE, "initialize", &json!({ "clientInfo": client })),
        format!("{}\n", json!({ "method": "initialized" })),
        request(MODELS, "model/list", &json!({})),
    ]
}

pub fn list_skills(spec: &SessionSpec) -> String {
    request(SKILLS, "skills/list", &json!({ "cwds": [spec.workdir] }))
}

/// The ones that are switched on.
pub fn skills(result: &Value) -> Vec<Skill> {
    let skills = listed(result).filter_map(|it| it["skills"].as_array()).flatten();
    let skills = skills.filter(|it| it["enabled"] != false).filter_map(|it| {
        let name = it["name"].as_str()?;
        let detail = it["interface"]["shortDescription"].as_str().or(it["description"].as_str());
        let detail = detail.unwrap_or_default().to_owned();
        Some(Skill { name: name.into(), detail, text: format!("${name}"), switched_off: false })
    });
    skills.collect()
}

/// Asks for the MCP servers and their tools. Later changes of their state come as
/// `mcpServer/startupStatus/updated`.
pub fn list_servers() -> String {
    request(SERVERS, "mcpServerStatus/list", &json!({ "detail": "toolsAndAuthOnly" }))
}

pub fn servers(result: &Value) -> Vec<Server> {
    let listed = result["data"].as_array().into_iter().flatten();
    let servers = listed.filter_map(|it| {
        let name = it["name"].as_str()?.to_owned();
        let signed_out = it["authStatus"] == "notLoggedIn";
        let state = match it["runtimeStatus"].as_str() {
            _ if signed_out => ServerState::SignIn,
            Some("authenticationRequired") => ServerState::SignIn,
            Some("connected") => ServerState::Ready,
            Some("notStarted" | "starting") => ServerState::Starting,
            Some("failed" | "cancelled") => ServerState::Failed,
            Some("disabled") => ServerState::Off,
            // Before a thread runs it is known only whether the tools could be listed.
            _ if it["toolsError"].is_string() => ServerState::Failed,
            _ => ServerState::Ready,
        };
        let mut tools: Vec<String> =
            it["tools"].as_object().into_iter().flat_map(|it| it.keys().cloned()).collect();
        tools.sort_unstable();
        let problem = it["toolsError"].as_str().map(str::to_owned);
        Some(Server { name, state, tools, problem, switched_off: false })
    });
    servers.collect()
}

/// A change of one server's state.
pub fn server_state(params: &Value, servers: &mut [Server]) -> bool {
    let Some(server) = servers.iter_mut().find(|it| params["name"] == it.name.as_str()) else { return false };
    server.state = match params["status"].as_str() {
        Some("starting") => ServerState::Starting,
        Some("ready") => ServerState::Ready,
        _ if params["failureReason"] == "reauthenticationRequired" => ServerState::SignIn,
        _ => ServerState::Failed,
    };
    server.problem = params["error"].as_str().map(str::to_owned);
    true
}

/// Asks how much of the subscription is used. Later changes come as `account/rateLimits/updated`.
pub fn read_limits() -> String {
    request(LIMITS, "account/rateLimits/read", &json!({ "excludeResetCreditDetails": true }))
}

/// Starts or continues the thread. What needs the user's consent depends on the mode.
pub fn thread(spec: &SessionSpec) -> String {
    let (policy, sandbox, reviewer) = match spec.mode {
        Mode::ReadOnly => ("never", "read-only", "user"),
        Mode::Supervised => ("untrusted", "read-only", "user"),
        Mode::AcceptEdits => ("on-request", "workspace-write", "user"),
        Mode::Automatic => ("on-request", "workspace-write", "auto_review"),
        Mode::Full => ("never", "danger-full-access", "user"),
    };
    let mut params = json!({
        "cwd": spec.workdir,
        "approvalPolicy": policy,
        "sandbox": sandbox,
        "approvalsReviewer": reviewer,
    });
    if let Some(model) = &spec.model {
        params["model"] = model.as_str().into();
    }
    // The same as `-c mcp_servers.NAME.enabled=false` and so on, for this thread alone.
    let mut config: serde_json::Map<String, Value> =
        // Codex cannot leave out one skill: Crucible offers that only for Claude Code.
        spec.off
            .iter()
            .filter(|it| crucible_agent::server_off(it))
            .map(|it| (format!("mcp_servers.{it}.enabled"), false.into()))
            .collect();
    for server in &spec.servers {
        let (name, mut value) = crucible_agent::set_up(server);
        // Codex knows a server over HTTP by its address alone, and calls what it sends along `http_headers`.
        if let Some(it) = value.as_object_mut() {
            it.remove("type");
            if let Some(headers) = it.remove("headers") {
                it.insert("http_headers".into(), headers);
            }
        }
        config.insert(format!("mcp_servers.{name}"), value);
    }
    if let Some(crucible) = &spec.crucible {
        config.insert(format!("mcp_servers.{}", crucible_agent::Crucible::NAME), crucible.server());
    }
    if !config.is_empty() {
        params["config"] = config.into();
    }
    match (&spec.native, &spec.from) {
        (None, Some(from)) => {
            params["threadId"] = from.native.as_str().into();
            params["lastTurnId"] = from.at.as_str().into();
            params["excludeTurns"] = true.into();
            request(THREAD, "thread/fork", &params)
        }
        (Some(native), _) => {
            params["threadId"] = native.as_str().into();
            // Crucible has the conversation already.
            params["excludeTurns"] = true.into();
            request(THREAD, "thread/resume", &params)
        }
        (None, None) => request(THREAD, "thread/start", &params),
    }
}

pub fn input(prompt: &Prompt) -> Value {
    let words = (!prompt.text.is_empty()).then(|| json!({ "type": "text", "text": prompt.text }));
    let images = prompt.images.iter().map(|it| json!({ "type": "localImage", "path": it.path }));
    words.into_iter().chain(images).collect()
}

pub fn models(result: &Value) -> Vec<Model> {
    listed(result)
        .filter_map(|it| {
            let id = it["model"].as_str().or(it["id"].as_str())?;
            // Older versions do not say it.
            let sees = it["inputModalities"].as_array().is_none_or(|it| it.contains(&"image".into()));
            Some(Model { blind: !sees, ..Model::new(id, it["displayName"].as_str().unwrap_or(id)) })
        })
        .collect()
}

/// What the default model offers.
pub fn efforts(result: &Value) -> Vec<String> {
    let Some(model) = listed(result).find(|it| it["isDefault"] == true) else { return Vec::new() };
    let efforts = model["supportedReasoningEfforts"].as_array().into_iter().flatten();
    efforts.filter_map(|it| it["reasoningEffort"].as_str()).map(str::to_owned).collect()
}

fn listed(result: &Value) -> impl Iterator<Item = &Value> {
    result["data"].as_array().into_iter().flatten().filter(|it| it["hidden"] != true)
}

#[cfg(test)]
mod tests {
    use crucible_agent::prompt::Image;
    use crucible_proto::Blob;

    use super::*;

    #[test]
    fn servers_switched_off_are_left_out_of_the_thread() {
        let spec = SessionSpec {
            thread: "t".into(),
            workdir: "/work".into(),
            native: None,
            from: None,
            model: None,
            effort: None,
            mode: Mode::Supervised,
            off: vec!["docs".into()],
            crucible: None,
            servers: Vec::new(),
        };
        let sent: Value = serde_json::from_str(&thread(&spec)).unwrap();
        assert_eq!(sent["params"]["config"], json!({ "mcp_servers.docs.enabled": false }));
        let plain: Value =
            serde_json::from_str(&thread(&SessionSpec { off: Vec::new(), ..spec.clone() })).unwrap();
        assert!(plain["params"].get("config").is_none());
        let crucible = crucible_agent::Crucible {
            program: "/bin/crucible".into(),
            data: "/data".into(),
            token: "t".into(),
        };
        let own: Value = serde_json::from_str(&thread(&SessionSpec {
            off: Vec::new(),
            crucible: Some(crucible),
            ..spec.clone()
        }))
        .unwrap();
        let server = &own["params"]["config"]["mcp_servers.crucible"];
        assert_eq!(
            (server["command"].as_str(), server["env"]["CRUCIBLE_TOKEN"].as_str()),
            (Some("/bin/crucible"), Some("t"))
        );
        let web = crucible_proto::McpSetup {
            name: "web".into(),
            url: Some("https://example.com/mcp".into()),
            token: Some("t0".into()),
            ..Default::default()
        };
        let docs = crucible_proto::McpSetup {
            name: "docs".into(),
            command: "docs-mcp".into(),
            ..Default::default()
        };
        let set_up = SessionSpec { off: Vec::new(), servers: vec![web, docs], ..spec };
        let sent: Value = serde_json::from_str(&thread(&set_up)).unwrap();
        assert_eq!(
            sent["params"]["config"]["mcp_servers.web"],
            json!({ "url": "https://example.com/mcp", "http_headers": { "Authorization": "Bearer t0" } })
        );
        assert_eq!(sent["params"]["config"]["mcp_servers.docs"]["command"], "docs-mcp");
    }

    #[test]
    fn images_go_by_their_path() {
        let image = Image { path: "/i.png".into(), media: "image/png", data: Blob(vec![1]) };
        let mut prompt = Prompt { text: "look".into(), images: vec![image] };
        let shown = json!({ "type": "localImage", "path": "/i.png" });
        assert_eq!(input(&prompt), json!([{ "type": "text", "text": "look" }, shown]));
        prompt.text.clear();
        assert_eq!(input(&prompt), json!([shown]));
    }

    #[test]
    fn some_models_cannot_see() {
        let model = |name: &str, takes: Value| json!({ "model": name, "inputModalities": takes });
        let list =
            [model("a", json!(["text"])), model("b", json!(["text", "image"])), model("c", Value::Null)];
        let blind: Vec<bool> = models(&json!({ "data": list })).iter().map(|it| it.blind).collect();
        assert_eq!(blind, [true, false, false]);
    }
}
