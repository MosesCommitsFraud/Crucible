//! Grok Build, the agent of xAI.

mod history;

use std::collections::HashMap;

use crucible_agent::SessionSpec;
use crucible_proto::{
    Account, Answer, Choice, Context, Mode, Model, Question, RequestKind, Tool, ToolClass, ToolState,
};
use serde_json::{Value, json};

use crate::agent::{Agent, Done, Lacking, News, Reply, Steering, Told, Whose, Wish};
use crate::provider::{Kind, Look};
use crate::tools::text;

pub static KIND: Kind = Kind {
    id: "grok",
    name: "Grok Build",
    program: "grok",
    arguments: launch,
    variables: &[],
    modes: &[Mode::Supervised, Mode::AcceptEdits, Mode::Automatic, Mode::Full],
    sign_in: &["login"],
    sign_out: &[],
    agent: |_| Box::new(Grok::default()),
    look,
    history: Some(history::of),
    more: None,
};

const KEY: &str = "XAI_API_KEY";
/// It counts dollars in these.
pub(crate) const TICKS: f64 = 10_000_000_000.0;
/// How the prompts are called that it gives itself once something in the background is through.
const OWN_PROMPTS: [&str; 2] = ["task-completed-", "subagent-completed-"];
/// The first would undo the mode the user chose, the second says nothing here.
const USELESS: [&str; 2] = ["always-approve", "context"];
const EFFORTS: [&str; 7] = ["none", "minimal", "low", "medium", "high", "xhigh", "max"];

/// Said each time, because the user's settings may allow more. It has no mode that accepts changes, so Crucible
/// answers for them.
fn launch(mode: Mode) -> &'static [&'static str] {
    match mode {
        Mode::Full => &["agent", "--always-approve", "stdio"],
        Mode::Automatic => &["--permission-mode", "auto", "agent", "stdio"],
        _ => &["--permission-mode", "default", "agent", "stdio"],
    }
}

fn keyed() -> bool {
    std::env::var(KEY).is_ok_and(|it| !it.trim().is_empty())
}

fn look(look: &Look, account: &mut Account) {
    let out = |said: &str| ["not authenticated", "not logged in"].iter().any(|it| said.contains(it));
    let ask = || look.all(&["models"]).unwrap_or_default();
    let mut said = ask();
    if out(&said.to_lowercase()) && !keyed() {
        // It says so too when the login only has to be renewed, which it does then.
        said = ask();
        if out(&said.to_lowercase()) {
            account.problem = Some("Grok Build is not signed in".into());
        }
    }
    let listed = listed(&said);
    if !listed.is_empty() {
        account.models = listed;
    }
}

/// The models by their names alone, from the list for people.
fn listed(said: &str) -> Vec<Model> {
    let mut models: Vec<(bool, Model)> = Vec::new();
    for line in said.lines() {
        let entry = line.trim_start().strip_prefix("* ").or(line.trim_start().strip_prefix("- "));
        let Some((id, rest)) = entry.map(|it| it.trim().split_once(' ').unwrap_or((it.trim(), ""))) else {
            continue;
        };
        if !id.is_empty() && models.iter().all(|it| it.1.id != id) {
            models.push((rest.contains("(default)"), Model::new(id, id)));
        }
    }
    models.sort_by_key(|it| !it.0);
    models.into_iter().map(|it| it.1).collect()
}

/// The models as it tells programs about them. The current one comes first.
fn models(state: &Value) -> Vec<Model> {
    let known = state["availableModels"].as_array().into_iter().flatten().filter_map(|it| {
        let id = it["modelId"].as_str()?.trim();
        let name = Some(text(&it["name"]).trim()).filter(|it| !it.is_empty()).unwrap_or(id);
        let about = &it["_meta"];
        let efforts = about["reasoningEfforts"].as_array().into_iter().flatten();
        let efforts = efforts.filter_map(|it| it["value"].as_str().or(it["id"].as_str()).or(it.as_str()));
        let mut efforts: Vec<String> = efforts.map(str::to_owned).collect();
        if about["supportsReasoningEffort"] == false {
            efforts.clear();
        }
        // It names the longest first.
        efforts.sort_by_key(|it| EFFORTS.iter().position(|known| known == it));
        Some(Model { efforts, ..Model::new(id, name) })
    });
    let mut models: Vec<Model> = known.collect();
    models.sort_by_key(|it| state["currentModelId"] != *it.id);
    models
}

#[derive(Default)]
struct Grok {
    /// Its models, and which one is used if nobody chose.
    models: Value,
    /// The calls that began something in the background, by its name.
    tasks: HashMap<String, String>,
    /// What a call is about to stop.
    stops: HashMap<String, Vec<String>>,
}

/// The name of what a call left running in the background.
fn began(out: &Value) -> Option<String> {
    let name = match text(&out["type"]) {
        "BackgroundTaskStarted" => out["task_id"].as_str(),
        "Monitor" => out["taskId"].as_str().or(out["task_id"].as_str()),
        _ => {
            let said = text(&out["text"]);
            let helper = said.contains("ubagent started in background");
            helper.then(|| said.lines().find_map(|it| it.trim().strip_prefix("subagent_id:")))?
        }
    };
    name.map(|it| it.trim().to_owned()).filter(|it| !it.is_empty())
}

/// What a call came to, in words.
fn outcome(out: &Value) -> Option<String> {
    let bytes = |it: &Value| {
        let bytes: Option<Vec<u8>> =
            it.as_array()?.iter().map(|it| u8::try_from(it.as_u64()?).ok()).collect();
        Some(String::from_utf8_lossy(&bytes?).into_owned())
    };
    let words = |it: &Value| it.as_str().map(str::to_owned);
    let result = if out["Result"].is_object() { &out["Result"] } else { &out["result"] };
    let server = &out["output"];
    let said = [&out["text"], &out["output_for_prompt"], &result["output"], &result["text"]];
    let said = said.into_iter().find_map(words).or_else(|| words(&server["Error"]));
    said.or_else(|| words(&server["OkayOutput"])).or_else(|| words(server)).or_else(|| bytes(server))
}

/// A subagent's answer without the line for the model, by which it could go on.
fn answer(said: &str) -> String {
    let lines = said.lines().filter(|it| !it.trim_start().starts_with("Agent ID:"));
    lines.collect::<Vec<_>>().join("\n").trim().to_owned()
}

/// Requests of its own come wrapped at times.
fn bare(params: &Value) -> &Value {
    if params["params"].is_object() { &params["params"] } else { params }
}

fn questions(params: &Value) -> Vec<Question> {
    let questions = bare(params)["questions"].as_array().into_iter().flatten().map(|it| {
        let options = it["options"].as_array().into_iter().flatten().map(|it| Choice {
            label: text(&it["label"]).into(),
            description: text(&it["description"]).into(),
        });
        Question {
            header: String::new(),
            text: text(&it["question"]).into(),
            multiple: it["multiSelect"] == true,
            options: options.collect(),
        }
    });
    questions.collect()
}

fn chosen(params: &Value, answer: Option<&Answer>) -> Value {
    let Some(Answer::Choices { choices }) = answer else { return json!({ "outcome": "cancelled" }) };
    let (mut answers, mut notes) = (json!({}), json!({}));
    let asked = bare(params)["questions"].as_array().into_iter().flatten();
    for (question, chosen) in asked.zip(choices) {
        let name = text(&question["question"]);
        let options = question["options"].as_array().into_iter().flatten();
        let labels: Vec<&str> = options.map(|it| text(&it["label"])).collect();
        let (picked, own): (Vec<&str>, Vec<&str>) =
            chosen.iter().map(String::as_str).partition(|it| labels.contains(it));
        let own = own.join("\n");
        if own.trim().is_empty() {
            answers[name] = json!(picked);
        } else {
            answers[name] = if picked.is_empty() { json!(["Other"]) } else { json!(picked) };
            notes[name] = json!({ "notes": own });
        }
    }
    json!({ "outcome": "accepted", "answers": answers, "annotations": notes })
}

fn planned(_: &Value, answer: Option<&Answer>) -> Value {
    match answer {
        Some(Answer::Allow) => json!({ "outcome": "approved" }),
        Some(Answer::Deny { reason }) if !reason.trim().is_empty() => {
            json!({ "outcome": "request_changes", "feedback": reason })
        }
        _ => json!({ "outcome": "abandoned" }),
    }
}

/// How a turn ended, as the answer to its prompt would say.
fn over(prompt: &Value, reason: &Value, result: &Value, usage: &Value) -> Option<Told> {
    let prompt = prompt.as_str()?.to_owned();
    let said = Some(text(result)).filter(|it| !it.is_empty());
    let answer = match text(reason) {
        "rate_limit" => json!({ "error": { "message": "The usage limit of Grok Build is reached" } }),
        "error" => {
            json!({ "error": { "message": said.unwrap_or("Grok Build ended the turn with an error") } })
        }
        _ => {
            let count = |it: &str| usage[it].as_u64().unwrap_or(0);
            let (read, written) = (count("cachedReadTokens"), count("cacheCreationTokens"));
            let usage = json!({
                // It counts those as input too.
                "inputTokens": count("inputTokens").saturating_sub(read + written),
                "outputTokens": count("outputTokens"),
                "cachedReadTokens": read,
                "cachedWriteTokens": written,
            });
            json!({ "result": { "stopReason": reason, "usage": usage } })
        }
    };
    let cost = usage["costUsdTicks"].as_f64().map_or(0.0, |it| it / TICKS);
    Some(Told::Over { prompt, answer, cost })
}

impl Agent for Grok {
    fn name(&self) -> &'static str {
        KIND.name
    }

    /// Any other client is refused what its review does not allow, instead of being asked.
    fn greeting(&self) -> Value {
        json!({ "clientType": "extension" })
    }

    fn login(&self, _: &Value) -> Option<String> {
        Some(if keyed() { "xai.api_key" } else { "cached_token" }.into())
    }

    fn hears(&mut self, said: &Value) {
        let state = [&said["models"], &said["_meta"]["modelState"]];
        if let Some(state) = state.into_iter().find(|it| it["availableModels"].is_array()) {
            self.models = state.clone();
        }
    }

    fn models(&self) -> Option<Vec<Model>> {
        Some(models(&self.models)).filter(|it| !it.is_empty())
    }

    /// A session names them without how long they can think.
    fn lists_models(&self) -> bool {
        false
    }

    fn wishes(&self, spec: &SessionSpec) -> Vec<Wish> {
        let model = spec.model.clone().map(|it| {
            // Older versions only take the effort together with the model.
            Wish { always: spec.effort.is_some(), ..Wish::new("model", it).or(Lacking::Try) }
        });
        let effort = spec.effort.clone().map(|it| Wish::new("thought_level", it));
        model.into_iter().chain(effort).collect()
    }

    fn chooses(&self, spec: &SessionSpec) -> Value {
        spec.effort.as_ref().map_or(Value::Null, |it| json!({ "reasoningEffort": it }))
    }

    fn sees(&self) -> bool {
        true
    }

    fn prompt(&self, name: &str) -> Value {
        json!({ "promptId": name, "requestId": name })
    }

    /// Without it, what runs in the background would wake it again.
    fn stop(&self) -> Value {
        json!({ "cancelTrigger": "ctrl_c" })
    }

    fn loads_silently(&self) -> bool {
        true
    }

    fn steering(&self, _: &Value) -> Option<Steering> {
        Some(Steering::Joins("_x.ai/interject"))
    }

    fn hides(&self, command: &str) -> bool {
        USELESS.contains(&command)
    }

    fn wakes(&self, meta: &Value) -> bool {
        OWN_PROMPTS.iter().any(|it| text(&meta["promptId"]).starts_with(it))
    }

    fn outlives(&self, tool: &Tool) -> bool {
        self.tasks.values().any(|it| *it == tool.call)
    }

    /// It reviews by itself, and asks about what it would not allow.
    fn asks_in(&self, mode: Mode) -> Mode {
        if mode == Mode::Automatic { Mode::Supervised } else { mode }
    }

    fn context(&self, meta: &Value, model: Option<&str>) -> Option<Context> {
        let used = meta["totalTokens"].as_u64()?;
        let model = model.unwrap_or(text(&self.models["currentModelId"]));
        let mut models = self.models["availableModels"].as_array().into_iter().flatten();
        let model = models.find(|it| it["modelId"] == model);
        Some(Context {
            used,
            size: model.and_then(|it| it["_meta"]["totalContextTokens"].as_u64()),
            compacts: None,
        })
    }

    fn see(&mut self, update: &mut Value) -> (Whose, Option<News>) {
        let call = text(&update["toolCallId"]).to_owned();
        if call.is_empty() {
            return (Whose::Own, None);
        }
        if let Some(name) = began(&update["rawOutput"]) {
            // The call is through, but not what it began.
            update["status"] = "in_progress".into();
            self.tasks.insert(name, call);
            return (Whose::Own, None);
        }
        let input = &update["rawInput"];
        if matches!(text(&input["variant"]), "KillTask" | "kill") {
            let one = [&input["task_id"], &input["taskId"]].into_iter();
            let names = input["task_ids"].as_array().into_iter().flatten().chain(one);
            self.stops.insert(call.clone(), names.filter_map(Value::as_str).map(str::to_owned).collect());
        }
        if update["status"] == "completed"
            && let Some(names) = self.stops.remove(&call)
        {
            let out = &update["rawOutput"];
            let how = out["outcome"].as_str().or(out["Result"]["outcome"].as_str());
            if matches!(how, None | Some("killed" | "already_exited")) {
                let calls = names.iter().filter_map(|it| self.tasks.remove(it));
                let done = calls.map(|call| Done { call, failed: false, output: None });
                return (Whose::Own, Some(News::Done(done.collect())));
            }
        }
        (Whose::Own, None)
    }

    fn told(&mut self, method: &str, params: &Value) -> Option<Told> {
        let update = &params["update"];
        match method.trim_start_matches('_') {
            "x.ai/session/prompt_complete" => {
                over(&params["promptId"], &params["stopReason"], &params["agentResult"], &Value::Null)
            }
            "x.ai/task_completed" => {
                let task = &update["task_snapshot"];
                let name = task["task_id"].as_str().or(update["task_id"].as_str())?;
                let failed = task["exit_code"].as_i64().is_some_and(|it| it != 0);
                let output = task["output"].as_str().map(str::to_owned);
                Some(Told::Done(Done { call: self.tasks.remove(name)?, failed, output }))
            }
            _ => match text(&update["sessionUpdate"]) {
                "turn_completed" => {
                    let either = |a: &str, b: &str| {
                        if update[a].is_null() { update[b].clone() } else { update[a].clone() }
                    };
                    let prompt = either("prompt_id", "promptId");
                    let reason = either("stop_reason", "stopReason");
                    over(&prompt, &reason, &update["agent_result"], &update["usage"])
                }
                "subagent_finished" => {
                    let call = self.tasks.remove(text(&update["child_session_id"]))?;
                    let fine = update["status"] == "completed";
                    let said = &update[if fine { "output" } else { "error" }];
                    Some(Told::Done(Done { call, failed: !fine, output: said.as_str().map(answer) }))
                }
                _ => None,
            },
        }
    }

    fn tidy(&self, update: &Value) -> Value {
        let mut update = update.clone();
        let name = text(&update["_meta"]["x.ai/tool"]["name"]).to_owned();
        if let Some(tool) = update["rawInput"]["tool_name"].as_str().filter(|_| name == "use_tool") {
            // A server's tool goes through one of its own.
            let tool = format!("mcp__{tool}");
            update["rawInput"] = update["rawInput"]["tool_input"].take();
            update["name"] = tool.as_str().into();
            update["title"] = tool.into();
        } else if update["name"].is_null() && !name.is_empty() {
            update["name"] = name.into();
        }
        if let Some(input) = update["rawInput"].as_object_mut() {
            input.remove("variant");
        }
        let out = update["rawOutput"].take();
        if update["content"].as_array().is_none_or(Vec::is_empty)
            && let Some(said) = outcome(&out)
        {
            update["content"] = json!([{ "type": "content", "content": { "type": "text", "text": said } }]);
        }
        if out["type"] == "Bash" {
            if update["rawInput"].is_null() && out["command"].is_string() {
                update["rawInput"] = json!({ "command": out["command"] });
            }
            // Some come without saying how they went.
            if update["status"].is_null() && out["exit_code"].is_number() {
                update["status"] = "completed".into();
            }
            if update["status"] == "completed" && out["exit_code"].as_i64().is_some_and(|it| it != 0) {
                update["status"] = "failed".into();
            }
        }
        update
    }

    fn call(&self, tool: &mut Tool, _: &Value) {
        if tool.class == ToolClass::Task {
            tool.output = if tool.state == ToolState::Running { String::new() } else { answer(&tool.output) };
        }
    }

    fn wants(&self, method: &str, params: &Value) -> Option<(RequestKind, Reply)> {
        match method.trim_start_matches('_') {
            "x.ai/ask_user_question" => {
                let questions = questions(params);
                (!questions.is_empty()).then_some((RequestKind::Question { questions }, chosen as Reply))
            }
            "x.ai/exit_plan_mode" => {
                let plan = text(&bare(params)["planContent"]).trim();
                let plan = if plan.is_empty() { "Grok Build wrote no plan" } else { plan };
                Some((RequestKind::Plan { plan: plan.into() }, planned as Reply))
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests;
