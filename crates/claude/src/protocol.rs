//! The lines written to Claude Code. What it writes is read field by field in `translate`, because new
//! versions add kinds and fields.

use crucible_agent::Prompt;
use serde_json::{Value, json};

use crate::returning;

fn line(value: &Value) -> String {
    format!("{value}\n")
}

/// `uuid` comes back when Claude takes the message. A steering message is taken at the next pause of the
/// running turn.
pub fn user(uuid: &str, prompt: &Prompt, steer: bool) -> String {
    let images = prompt.images.iter().map(|it| {
        let source = json!({ "type": "base64", "media_type": it.media, "data": it.data });
        json!({ "type": "image", "source": source })
    });
    // Claude Code calls a skill only where a text begins with it, and only in the last one.
    let called = prompt.calls.and_then(|at| prompt.text.get(at..));
    let words = std::iter::once(prompt.text.as_str()).chain(called);
    let words = words.filter(|it| !it.is_empty()).map(|it| json!({ "type": "text", "text": it }));
    let content: Vec<Value> = images.chain(words).collect();
    let mut message = json!({
        "type": "user",
        "uuid": uuid,
        "session_id": "",
        "message": { "role": "user", "content": content },
        "parent_tool_use_id": null,
    });
    if steer {
        message["priority"] = "next".into();
    }
    line(&message)
}

pub fn control(id: &str, subtype: &str) -> String {
    line(&json!({ "type": "control_request", "request_id": id, "request": { "subtype": subtype } }))
}

/// Starts a session that also tells what its subagents say, not only what they call. With `returns` it may ask
/// after a long rest whether to sum up what was said.
pub fn begin(id: &str, returns: bool) -> String {
    let mut request = json!({ "subtype": "initialize", "forwardSubagentText": true });
    if returns {
        request["supportedDialogKinds"] = json!([returning::KIND]);
    }
    line(&json!({ "type": "control_request", "request_id": id, "request": request }))
}

/// Asks what fills the context. Claude counts it by itself and sends nothing to the model.
pub fn context(id: &str) -> String {
    let request = json!({ "subtype": "get_context_usage", "detail": "full" });
    line(&json!({ "type": "control_request", "request_id": id, "request": request }))
}

/// Asks how much of the limits is used. Sends nothing to the model either.
pub fn usage(id: &str) -> String {
    let request = json!({ "subtype": "get_usage", "skip_behaviors": true });
    line(&json!({ "type": "control_request", "request_id": id, "request": request }))
}

pub fn stop_task(id: &str, task: &str) -> String {
    let request = json!({ "subtype": "stop_task", "task_id": task });
    line(&json!({ "type": "control_request", "request_id": id, "request": request }))
}

/// Lets this call go on in the background, as Ctrl+B does in Claude Code itself.
pub fn background(id: &str, call: &str) -> String {
    let request = json!({ "subtype": "background_tasks", "tool_use_id": call });
    line(&json!({ "type": "control_request", "request_id": id, "request": request }))
}

pub fn allow(id: &str, input: &Value) -> String {
    answer(id, &json!({ "behavior": "allow", "updatedInput": input }))
}

/// Allows it and what these rules say for the rest of the session.
pub fn allow_like(id: &str, input: &Value, rules: &Value) -> String {
    answer(id, &json!({ "behavior": "allow", "updatedInput": input, "updatedPermissions": rules }))
}

pub fn deny(id: &str, message: &str) -> String {
    answer(id, &json!({ "behavior": "deny", "message": message }))
}

/// To what an MCP server or Claude Code itself asked.
pub fn reply(id: &str, reply: &Value) -> String {
    answer(id, reply)
}

/// Claude waits for an answer to every request, also to those we do not know.
pub fn unsupported(id: &str, subtype: &str) -> String {
    let error = format!("Crucible does not handle {subtype}");
    let response = json!({ "subtype": "error", "request_id": id, "error": error });
    line(&json!({ "type": "control_response", "response": response }))
}

fn answer(id: &str, response: &Value) -> String {
    let response = json!({ "subtype": "success", "request_id": id, "response": response });
    line(&json!({ "type": "control_response", "response": response }))
}
