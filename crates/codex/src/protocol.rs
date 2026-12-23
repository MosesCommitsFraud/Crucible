//! The lines written to Codex. What it writes is read field by field in `translate`, because new versions
//! add kinds and fields.

use crucible_agent::{Prompt, SessionSpec};
use crucible_proto::{Extra, LimitReset, Mode, Model, Offer, Pick, Server, ServerState, Skill, SkillSource};
use serde_json::{Value, json};

use crate::items::text;

/// Ids of the requests every session starts with. Later ones count up from [`FIRST_ID`].
pub const INITIALIZE: u64 = 0;
pub const MODELS: u64 = 1;
pub const ACCOUNT: u64 = 2;
pub const THREAD: u64 = 3;
pub const SKILLS: u64 = 4;
pub const LIMITS: u64 = 5;
pub const SERVERS: u64 = 6;
pub const RESET: u64 = 7;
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
    // Without them it refuses rights that are more than one word, see `thread`.
    let abilities = json!({ "experimentalApi": true });
    vec![
        request(INITIALIZE, "initialize", &json!({ "clientInfo": client, "capabilities": abilities })),
        format!("{}\n", json!({ "method": "initialized" })),
        request(MODELS, "model/list", &json!({})),
    ]
}

pub fn list_skills(spec: &SessionSpec) -> String {
    request(SKILLS, "skills/list", &json!({ "cwds": [spec.workdir] }))
}

pub fn skill(name: &str, source: SkillSource) -> Skill {
    Skill {
        name: name.to_owned(),
        detail: String::new(),
        text: format!("${name}"),
        switched_off: false,
        source: Some(source),
    }
}

/// The ones that are switched on.
pub fn skills(result: &Value) -> Vec<Skill> {
    let skills = listed(result).filter_map(|it| it["skills"].as_array()).flatten();
    let skills = skills.filter(|it| it["enabled"] != false).filter_map(|it| {
        let name = it["name"].as_str()?;
        let detail = it["interface"]["shortDescription"].as_str().or(it["description"].as_str());
        let detail = detail.unwrap_or_default().to_owned();
        let plugin = text(&it["path"]).replace('\\', "/").contains("/plugins/");
        let source = match text(&it["scope"]) {
            _ if plugin => SkillSource::App,
            "user" => SkillSource::Personal,
            "repo" => SkillSource::Repo,
            "system" => SkillSource::System,
            _ => SkillSource::Other,
        };
        Some(Skill { detail, ..skill(name, source) })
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

/// The same with the credits that start the limits over.
pub fn read_limits_and_credits() -> String {
    request(LIMITS, "account/rateLimits/read", &json!({}))
}

/// Uses up one of these credits. The same `key` never uses up a second one.
pub fn use_credit(key: &str) -> String {
    request(RESET, "account/rateLimitResetCredit/consume", &json!({ "idempotencyKey": key }))
}

/// What the answer to [`use_credit`] means.
pub fn used_credit(result: &Value) -> Option<LimitReset> {
    Some(match result["outcome"].as_str() {
        Some("reset") => LimitReset::Done,
        Some("nothingToReset") => LimitReset::Nothing,
        Some("noCredit") => LimitReset::NoCredit,
        Some("alreadyRedeemed") => LimitReset::Again,
        _ => return None,
    })
}

/// Starts or continues the thread. What needs the user's consent depends on the mode.
pub fn thread(spec: &SessionSpec) -> String {
    // Under `never` Codex also refuses what an MCP server wants to know, without a word to the user.
    let only_servers = json!({ "granular": {
        "mcp_elicitations": true, "request_permissions": false, "rules": false, "sandbox_approval": false,
        "skill_approval": false,
    } });
    let (policy, sandbox, reviewer) = match spec.mode {
        Mode::ReadOnly => ("never".into(), "read-only", "user"),
        Mode::Supervised => ("untrusted".into(), "read-only", "user"),
        Mode::AcceptEdits => ("on-request".into(), "workspace-write", "user"),
        Mode::Automatic => ("on-request".into(), "workspace-write", "auto_review"),
        Mode::Full => (only_servers, "danger-full-access", "user"),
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
    if let Some(speed) = spec.extras.get(&Extra::Speed) {
        params["serviceTier"] = speed.as_str().into();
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
        let mut server = crucible.server();
        // Some of its tools wait for the user, who has ten minutes. Codex would give up after one.
        server["tool_timeout_sec"] = 660.into();
        config.insert(format!("mcp_servers.{}", crucible_agent::Crucible::NAME), server);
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

/// What Codex is told beside a message. As instructions of the thread it would take the place of the user's own.
/// Codex tells the model only when it is new, and older versions do not know it.
pub fn beside(note: &str) -> Value {
    json!({ "crucible": { "kind": "application", "value": note } })
}

pub fn input(prompt: &Prompt) -> Value {
    let words = (!prompt.text.is_empty()).then(|| json!({ "type": "text", "text": prompt.text }));
    let images = prompt.images.iter().map(|it| json!({ "type": "localImage", "path": it.path }));
    words.into_iter().chain(images).collect()
}

pub fn models(result: &Value) -> Vec<Model> {
    let usual = efforts(result);
    listed(result)
        .filter_map(|it| {
            let id = it["model"].as_str().or(it["id"].as_str())?;
            // Older versions do not say it.
            let sees = it["inputModalities"].as_array().is_none_or(|it| it.contains(&"image".into()));
            let own = efforts_of(it);
            Some(Model {
                blind: !sees,
                steady: own.is_empty() && !usual.is_empty(),
                efforts: if own == usual { Vec::new() } else { own },
                offers: speeds(it).into_iter().collect(),
                ..Model::new(id, it["displayName"].as_str().unwrap_or(id))
            })
        })
        .collect()
}

/// The speeds besides the usual one, which can be chosen too: the user's own settings may say another.
fn speeds(model: &Value) -> Option<Offer> {
    let pick = |id: &str, name: &str, detail: &str| Pick {
        id: id.to_owned(),
        name: name.to_owned(),
        detail: detail.to_owned(),
    };
    let tiers = model["serviceTiers"].as_array().into_iter().flatten().filter_map(|it| {
        let id = it["id"].as_str().filter(|it| *it != USUAL_SPEED)?;
        Some(pick(id, it["name"].as_str().unwrap_or(id), it["description"].as_str().unwrap_or_default()))
    });
    let mut choices: Vec<Pick> = tiers.collect();
    if choices.is_empty() {
        // Older versions only have their names.
        let names = model["additionalSpeedTiers"].as_array().into_iter().flatten().filter_map(Value::as_str);
        choices = names.map(|it| pick(it, it, "")).collect();
    }
    if choices.is_empty() {
        return None;
    }
    choices.insert(0, pick(USUAL_SPEED, "Standard", ""));
    Some(Offer { extra: Extra::Speed, choices })
}

/// What Codex calls the speed without anything paid for it.
const USUAL_SPEED: &str = "default";

/// What the default model offers.
pub fn efforts(result: &Value) -> Vec<String> {
    listed(result).find(|it| it["isDefault"] == true).map(efforts_of).unwrap_or_default()
}

fn efforts_of(model: &Value) -> Vec<String> {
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
            extras: Default::default(),
            mode: Mode::Supervised,
            off: vec!["docs".into()],
            crucible: None,
            servers: Vec::new(),
            asks_to_compact: false,
            goal: None,
            unsigned: false,
            note: String::new(),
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
        assert_eq!(server["tool_timeout_sec"], 660);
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
        let mut prompt = Prompt { images: vec![image], ..Prompt::from("look") };
        let shown = json!({ "type": "localImage", "path": "/i.png" });
        assert_eq!(input(&prompt), json!([{ "type": "text", "text": "look" }, shown]));
        prompt.text.clear();
        assert_eq!(input(&prompt), json!([shown]));
    }

    #[test]
    fn a_model_says_how_hard_and_how_fast_it_can_work() {
        let efforts = |names: &[&str]| -> Value {
            names.iter().map(|it| json!({ "reasoningEffort": it })).collect::<Vec<_>>().into()
        };
        let tier = json!([{ "id": "priority", "name": "Fast", "description": "2x speed, increased usage" }]);
        let list = json!({ "data": [
            { "model": "a", "isDefault": true, "supportedReasoningEfforts": efforts(&["low", "high"]),
              "serviceTiers": tier, "additionalSpeedTiers": ["fast"] },
            { "model": "b", "supportedReasoningEfforts": efforts(&["low", "high"]) },
            { "model": "c", "supportedReasoningEfforts": efforts(&["high"]), "additionalSpeedTiers": ["fast"] },
            { "model": "d", "supportedReasoningEfforts": [] },
        ] });
        let found = models(&list);
        let [a, b, c, d] = found.as_slice() else { panic!("{found:?}") };
        let speeds = |it: &Model| -> Vec<String> {
            it.offers.iter().flat_map(|it| &it.choices).map(|it| it.id.clone()).collect()
        };
        assert_eq!((speeds(a), a.efforts.len()), (vec!["default".into(), "priority".into()], 0));
        assert_eq!(a.offers[0].choices[1].detail, "2x speed, increased usage");
        assert_eq!((speeds(b).len(), b.steady), (0, false));
        assert_eq!(
            (speeds(c), c.efforts.as_slice()),
            (vec!["default".into(), "fast".into()], &["high".to_owned()][..])
        );
        assert!(d.steady);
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
