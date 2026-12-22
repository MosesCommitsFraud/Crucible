#![allow(clippy::unwrap_used)]

use crucible_agent::process::{Dialect, Step};
use crucible_agent::{Ended, ProviderEvent};
use crucible_proto::ItemKind;

use super::*;
use crate::replay::{items, spec, texts, tools};
use crate::translate::Translator;

const TASK: &str = "01a0d660-f98d-7ef3-a291-97af1c2b6455";

fn state() -> Value {
    let model = |id: &str, efforts: &[&str]| {
        let efforts: Value = efforts.iter().map(|it| json!({ "id": it, "value": it, "label": it })).collect();
        json!({ "modelId": id, "name": id, "_meta": { "supportsReasoningEffort": true,
            "reasoningEfforts": efforts, "totalContextTokens": 1000 } })
    };
    let fast = model("grok-4.6-fast", &["high", "low"]);
    json!({ "currentModelId": "grok-4.6", "availableModels": [fast, model("grok-4.6", &["xhigh", "low"])] })
}

fn parsed(lines: &[String]) -> Vec<Value> {
    lines.iter().map(|it| serde_json::from_str(it).unwrap()).collect()
}

fn read(agent: &mut Translator, line: &Value) -> Step {
    let step = agent.read(&line.to_string());
    assert_eq!(step.fatal, None);
    step
}

/// Answers everything until it is ready, and returns what was asked for with it.
fn opened(spec: SessionSpec, options: &Value) -> (Translator, Vec<Value>, Vec<ProviderEvent>) {
    let mut agent = Translator::new(Box::new(Grok::default()), spec);
    let mut waiting = parsed(&agent.start());
    let (mut said, mut events) = (Vec::new(), Vec::new());
    while let Some(line) = waiting.pop() {
        let commands = json!([{ "name": "review", "description": "Reviews" }, { "name": "always-approve" }]);
        let result = match text(&line["method"]) {
            "initialize" => json!({ "_meta": { "modelState": state(), "availableCommands": commands } }),
            "session/new" => json!({ "sessionId": "own", "models": state(), "configOptions": options }),
            _ => json!({}),
        };
        let step = read(&mut agent, &json!({ "id": line["id"], "result": result }));
        waiting.extend(parsed(&step.replies));
        events.extend(step.events);
        said.push(line);
    }
    (agent, said, events)
}

fn update(agent: &mut Translator, update: Value) -> Vec<ProviderEvent> {
    tells(agent, "session/update", json!({ "update": update }))
}

fn tells(agent: &mut Translator, method: &str, mut params: Value) -> Vec<ProviderEvent> {
    params["sessionId"] = "own".into();
    read(agent, &json!({ "method": method, "params": params })).events
}

/// A session in the middle of a turn, and its prompt.
fn working(mode: Mode) -> (Translator, Value) {
    let (mut agent, ..) = opened(spec(mode), &Value::Null);
    let prompt = parsed(&agent.send("go".into())).remove(0);
    (agent, prompt)
}

fn says(words: &str) -> Value {
    json!({ "sessionUpdate": "agent_message_chunk", "content": { "text": words } })
}

fn ended(events: &[ProviderEvent]) -> Option<&Ended> {
    events.iter().find_map(|it| match it {
        ProviderEvent::TurnEnded { how, .. } | ProviderEvent::OwnTurnEnded { how, .. } => Some(how),
        _ => None,
    })
}

#[test]
fn models_are_read_from_either_list() {
    let known = models(&state());
    let known: Vec<_> = known.iter().map(|it| (it.id.as_str(), it.efforts.join(" "))).collect();
    assert_eq!(known, [("grok-4.6", "low xhigh".into()), ("grok-4.6-fast", "low high".into())]);
    let said = "You are logged in\n\nModels:\n  - a\n  * b (default)\n  - a\n";
    assert_eq!(listed(said).iter().map(|it| it.id.as_str()).collect::<Vec<_>>(), ["b", "a"]);
}

#[test]
fn the_model_and_the_effort_are_set() {
    let chosen =
        SessionSpec { model: Some("grok-4.6".into()), effort: Some("low".into()), ..spec(Mode::Supervised) };
    let methods = |said: &[Value]| said.iter().map(|it| text(&it["method"]).to_owned()).collect::<Vec<_>>();
    let (_, said, events) = opened(chosen.clone(), &Value::Null);
    assert_eq!(methods(&said), ["initialize", "authenticate", "session/new", "session/set_model"]);
    assert_eq!(said[0]["params"]["_meta"]["clientType"], "extension");
    assert_eq!(said[3]["params"]["_meta"], json!({ "reasoningEffort": "low" }));
    let skills = events.iter().find_map(|it| match it {
        ProviderEvent::Skills(skills) => Some(skills.iter().map(|it| it.text.as_str()).collect::<Vec<_>>()),
        _ => None,
    });
    assert_eq!(skills.unwrap(), ["/review"]);
    // Later versions have a setting for it.
    let option = |id: &str, category: &str, now: &str, other: &str| {
        json!({ "id": id, "category": category, "currentValue": now,
            "options": [{ "value": now }, { "value": other }] })
    };
    let options = json!([
        option("model", "model", "grok-4.6", "b"),
        option("reasoning_effort", "thought_level", "xhigh", "low")
    ]);
    let (_, said, _) = opened(chosen, &options);
    let set = said[3..].iter().map(|it| (text(&it["params"]["configId"]), text(&it["params"]["value"])));
    assert_eq!(set.collect::<Vec<_>>(), [("model", "grok-4.6"), ("reasoning_effort", "low")]);
}

#[test]
fn a_turn_ends_with_whichever_word_comes_first() {
    let (mut agent, prompt) = working(Mode::Full);
    let name = &prompt["params"]["_meta"]["promptId"];
    let meta = json!({ "totalTokens": 70 });
    tells(&mut agent, "session/update", json!({ "update": says("Hi"), "_meta": meta }));
    let usage = json!({ "inputTokens": 50, "cachedReadTokens": 40, "outputTokens": 5,
        "costUsdTicks": 5_000_000_000_u64 });
    let done = json!({ "sessionUpdate": "turn_completed", "prompt_id": name, "stop_reason": "end_turn",
        "usage": usage });
    let events = tells(&mut agent, "_x.ai/session_notification", json!({ "update": done }));
    let Some(ProviderEvent::TurnEnded { how: Ended::Finished, usage: Some(usage) }) = events.last() else {
        panic!("{events:?}")
    };
    assert_eq!((usage.input, usage.cache_read, usage.output, usage.cost), (10, 40, 5, Some(0.5)));
    assert_eq!(usage.context, Some(Context { used: 70, size: Some(1000), compacts: None }));
    // The answer to the prompt comes too late.
    let late = json!({ "id": prompt["id"], "result": { "stopReason": "end_turn" } });
    assert!(read(&mut agent, &late).events.is_empty());

    let (mut agent, prompt) = working(Mode::Full);
    let name = &prompt["params"]["_meta"]["promptId"];
    let events = tells(
        &mut agent,
        "x.ai/session/prompt_complete",
        json!({ "promptId": name, "stopReason": "rate_limit" }),
    );
    assert!(matches!(ended(&events), Some(Ended::Failed(why)) if why.contains("usage limit")));
}

#[test]
fn commands_go_on_in_the_background() {
    let (mut agent, prompt) = working(Mode::Full);
    let call = json!({ "sessionUpdate": "tool_call", "toolCallId": "c", "title": "run", "kind": "execute",
        "rawInput": { "variant": "Bash", "command": "sleep 9" } });
    update(&mut agent, call);
    let out = json!({ "type": "BackgroundTaskStarted", "task_id": TASK });
    update(
        &mut agent,
        json!({ "sessionUpdate": "tool_call_update", "toolCallId": "c",
        "status": "completed", "rawOutput": out }),
    );
    let events =
        read(&mut agent, &json!({ "id": prompt["id"], "result": { "stopReason": "end_turn" } })).events;
    assert_eq!(ended(&events), Some(&Ended::Finished));
    assert!(agent.busy());
    let snapshot = json!({ "task_id": TASK, "exit_code": 0, "output": "done" });
    tells(&mut agent, "_x.ai/task_completed", json!({ "update": { "task_snapshot": snapshot } }));
    assert!(!agent.busy());

    // It hears of that by itself, in a turn that nobody asked for.
    let meta = json!({ "promptId": "task-completed-1" });
    let events = tells(&mut agent, "session/update", json!({ "update": says("It ended"), "_meta": meta }));
    assert!(matches!(events[0], ProviderEvent::OwnTurn { .. }), "{events:?}");
    let done = json!({ "sessionUpdate": "turn_completed", "prompt_id": "task-completed-1",
        "stop_reason": "end_turn" });
    let events = tells(&mut agent, "session/update", json!({ "update": done }));
    assert_eq!(ended(&events), Some(&Ended::Finished));
    // Anything else after a turn belongs to nothing.
    assert!(update(&mut agent, says("late")).is_empty());
}

#[test]
fn a_subagent_is_through_once_it_says_so() {
    let (mut agent, _) = working(Mode::Full);
    let input = json!({ "description": "Look around", "prompt": "Look.", "subagent_type": "general" });
    let mut events = update(
        &mut agent,
        json!({ "sessionUpdate": "tool_call", "toolCallId": "s",
        "title": "spawn_subagent", "rawInput": input }),
    );
    let said = format!("Subagent started in background.\nsubagent_id: {TASK}\ntype: general");
    events.extend(update(
        &mut agent,
        json!({ "sessionUpdate": "tool_call_update", "toolCallId": "s",
        "status": "completed", "rawOutput": { "type": "Text", "text": said } }),
    ));
    let shown = items(&events);
    assert_eq!((tools(&shown)[0].class, tools(&shown)[0].state), (ToolClass::Task, ToolState::Running));
    events.extend(tells(
        &mut agent,
        "_x.ai/session/update",
        json!({ "update": {
        "sessionUpdate": "subagent_finished", "child_session_id": TASK, "status": "completed",
        "output": format!("35 files\nAgent ID: {TASK} (resume supported)") } }),
    ));
    let shown = items(&events);
    let tool = tools(&shown)[0];
    assert_eq!((tool.title.as_str(), tool.output.as_str()), ("Look around", "35 files"));
    assert_eq!(tool.state, ToolState::Done);
}

#[test]
fn calls_are_shown_with_what_they_did() {
    let (mut agent, _) = working(Mode::Full);
    let meta = json!({ "x.ai/tool": { "name": "use_tool" } });
    let mut events = update(
        &mut agent,
        json!({ "sessionUpdate": "tool_call", "toolCallId": "m",
        "title": "use_tool", "rawInput": { "tool_name": "pencil__browser", "tool_input": { "url": "a" } },
        "_meta": meta }),
    );
    events.extend(update(
        &mut agent,
        json!({ "sessionUpdate": "tool_call_update", "toolCallId": "m",
        "status": "failed", "rawOutput": { "type": "MCP", "output": { "Error": "Page not found" } } }),
    ));
    let out = json!({ "type": "Bash", "output": [104, 105], "exit_code": 2, "command": "ls" });
    events.extend(update(
        &mut agent,
        json!({ "sessionUpdate": "tool_call", "toolCallId": "b",
        "title": "Tool", "kind": "execute", "rawOutput": out }),
    ));
    let shown = items(&events);
    let [server, command] = tools(&shown)[..] else { panic!("{shown:?}") };
    assert_eq!((server.name.as_str(), server.output.as_str()), ("mcp__pencil__browser", "Page not found"));
    assert_eq!(server.input, json!({ "url": "a" }));
    assert_eq!((command.title.as_str(), command.output.as_str()), ("ls", "hi"));
    assert_eq!((server.state, command.state), (ToolState::Failed, ToolState::Failed));
}

#[test]
fn questions_and_plans_are_the_users() {
    let (mut agent, _) = working(Mode::Full);
    let question = |text: &str, multiple: bool| json!({ "question": text, "multiSelect": multiple, "options": [{ "label": "A" }, { "label": "B" }] });
    let params = json!({ "sessionId": "own", "toolCallId": "q", "mode": "default",
        "questions": [question("One?", false), question("More?", true)] });
    let method = "_x.ai/ask_user_question";
    let wrapped = json!({ "id": 7, "method": method, "params": { "method": method, "params": params } });
    let events = read(&mut agent, &wrapped).events;
    let Some(ProviderEvent::RequestOpened { native, kind: RequestKind::Question { questions }, .. }) =
        events.last()
    else {
        panic!("{events:?}")
    };
    assert!(!questions[0].multiple && questions[1].multiple);
    let choices = vec![vec!["my own".to_owned()], vec!["A".into(), "B".into()]];
    let reply = parsed(&agent.answer(native, &Answer::Choices { choices })).remove(0);
    assert_eq!(
        reply["result"],
        json!({ "outcome": "accepted",
        "answers": { "One?": ["Other"], "More?": ["A", "B"] },
        "annotations": { "One?": { "notes": "my own" } } })
    );

    let plan = json!({ "id": 8, "method": "x.ai/exit_plan_mode",
        "params": { "sessionId": "own", "toolCallId": "p", "planContent": "# Plan" } });
    let events = read(&mut agent, &plan).events;
    let Some(ProviderEvent::RequestOpened { native, kind: RequestKind::Plan { plan }, .. }) = events.last()
    else {
        panic!("{events:?}")
    };
    assert_eq!(plan, "# Plan");
    let reply = parsed(&agent.answer(native, &Answer::Deny { reason: "shorter".into() })).remove(0);
    assert_eq!(reply["result"], json!({ "outcome": "request_changes", "feedback": "shorter" }));
}

#[test]
fn a_message_joins_the_turn_or_follows_it() {
    let (mut agent, prompt) = working(Mode::Full);
    let one = parsed(&agent.steer("one".into())).remove(0);
    assert_eq!((&one["method"], &one["params"]["text"]), (&json!("_x.ai/interject"), &json!("one")));
    read(&mut agent, &json!({ "id": one["id"], "result": { "result": { "status": "queued" } } }));
    let two = parsed(&agent.steer("two".into())).remove(0);
    read(&mut agent, &json!({ "id": two["id"], "error": { "message": "no turn" } }));
    let step = read(&mut agent, &json!({ "id": prompt["id"], "result": { "stopReason": "end_turn" } }));
    let next = parsed(&step.replies);
    assert_eq!(next[0]["params"]["prompt"], json!([{ "type": "text", "text": "two" }]));
    assert_eq!(parsed(&agent.interrupt())[0]["params"]["_meta"]["cancelTrigger"], "ctrl_c");
}

#[test]
fn a_session_is_loaded_once_it_falls_silent() {
    let mut agent = Translator::new(
        Box::new(Grok::default()),
        SessionSpec { native: Some("own".into()), ..spec(Mode::Full) },
    );
    let greeting = parsed(&agent.start()).remove(0);
    let able = json!({ "agentCapabilities": { "loadSession": true } });
    let login = parsed(&read(&mut agent, &json!({ "id": greeting["id"], "result": able })).replies).remove(0);
    let load = parsed(&read(&mut agent, &json!({ "id": login["id"], "result": {} })).replies).remove(0);
    assert_eq!(load["method"], "session/load");
    agent.send("go".into());
    assert!(agent.due().is_none());
    assert!(update(&mut agent, says("from before")).is_empty());
    assert!(agent.wake().replies.is_empty() && agent.due().is_some());
    std::thread::sleep(std::time::Duration::from_millis(2100));
    let step = agent.wake();
    assert_eq!(parsed(&step.replies)[0]["method"], "session/prompt");
    // The answer after all changes nothing.
    let step = read(&mut agent, &json!({ "id": load["id"], "result": {} }));
    assert!(step.replies.is_empty() && step.events.is_empty());
    let events = update(&mut agent, says("new"));
    assert_eq!(texts(&items(&events)), ["new"]);
    assert!(items(&events).iter().all(|it| matches!(it, ItemKind::Text { .. })));
}
