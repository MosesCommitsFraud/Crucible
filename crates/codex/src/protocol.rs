//! The lines written to Codex. What it writes is read field by field in `translate`, because new versions
//! add kinds and fields.

use crucible_agent::SessionSpec;
use crucible_proto::{Mode, Model};
use serde_json::{Value, json};

/// Ids of the requests every session starts with. Later ones count up from [`FIRST_ID`].
pub const INITIALIZE: u64 = 0;
pub const MODELS: u64 = 1;
pub const ACCOUNT: u64 = 2;
pub const THREAD: u64 = 3;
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
    match &spec.native {
        Some(native) => {
            params["threadId"] = native.as_str().into();
            // Crucible has the conversation already.
            params["excludeTurns"] = true.into();
            request(THREAD, "thread/resume", &params)
        }
        None => request(THREAD, "thread/start", &params),
    }
}

pub fn input(text: &str) -> Value {
    json!([{ "type": "text", "text": text }])
}

pub fn models(result: &Value) -> Vec<Model> {
    listed(result)
        .filter_map(|it| {
            let id = it["model"].as_str().or(it["id"].as_str())?;
            Some(Model { id: id.into(), name: it["displayName"].as_str().unwrap_or(id).into() })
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
