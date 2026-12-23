#![allow(clippy::unwrap_used)]

use crucible_agent::process::{Dialect, Step};
use crucible_agent::{Ended, ProviderEvent};
use crucible_proto::{Answer, ItemKind, RequestKind};

use super::*;
use crate::replay::{items, spec, texts, tools};
use crate::translate::Translator;

const CHILD: &str = "0f8fad5b-d9cb-469f-a165-70867728950e";

fn read(agent: &mut Translator, line: Value) -> Step {
    let step = agent.read(&line.to_string());
    assert_eq!(step.fatal, None);
    step
}

fn parsed(lines: &[String]) -> Vec<Value> {
    lines.iter().map(|it| serde_json::from_str(it).unwrap()).collect()
}

/// Answers everything until it is ready, and returns what was asked for with it.
fn opened(spec: SessionSpec) -> (Translator, Vec<Value>, Vec<Model>) {
    let mut agent = Translator::new(Box::new(Antigravity::default()), spec);
    let mut waiting = parsed(&agent.start());
    let (mut said, mut models) = (Vec::new(), Vec::new());
    while let Some(line) = waiting.pop() {
        let result = match text(&line["method"]) {
            "initialize" => json!({ "agentInfo": { "version": "agy_acp_server_1.5.30" },
                "authMethods": [{ "id": "api-key" }, { "id": "oauth-personal" }],
                "agentCapabilities": { "sessionCapabilities": { "resume": {} } } }),
            "session/new" => json!({ "sessionId": "own", "configOptions": [
                { "id": "model", "category": "model", "currentValue": "flash",
                  "options": [{ "value": "flash", "name": "Flash" }, { "value": "pro", "name": "Pro" }] },
                { "id": "think", "category": "thought_level", "currentValue": "low",
                  "options": [{ "value": "low" }, { "value": "high" }] },
                { "id": "mode", "category": "mode", "currentValue": "plan",
                  "options": [{ "value": "plan" }, { "value": "default" }, { "value": "auto" }] }] }),
            _ => json!({}),
        };
        let step = read(&mut agent, json!({ "id": line["id"], "result": result }));
        waiting.extend(parsed(&step.replies));
        if let Some(listed) = step.models.filter(|_| models.is_empty()) {
            models = listed;
        }
        said.push(line);
    }
    (agent, said, models)
}

fn update(agent: &mut Translator, update: Value) -> Vec<ProviderEvent> {
    let params = json!({ "sessionId": "own", "update": update });
    read(agent, json!({ "method": "session/update", "params": params })).events
}

fn says(agent: &mut Translator, words: &str) -> Vec<ProviderEvent> {
    update(agent, json!({ "sessionUpdate": "agent_message_chunk", "content": { "text": words } }))
}

/// A session in the middle of a turn, and the id of its prompt.
fn working(mode: Mode) -> (Translator, Value) {
    let (mut agent, ..) = opened(spec(mode));
    let prompt = parsed(&agent.send("go".into())).remove(0);
    says(&mut agent, "I");
    (agent, prompt["id"].clone())
}

fn ends(agent: &mut Translator, prompt: &Value, reason: &str) -> Vec<ProviderEvent> {
    read(agent, json!({ "id": prompt, "result": { "stopReason": reason } })).events
}

#[test]
fn it_is_told_where_it_runs_if_it_takes_that() {
    let own = |takes: bool| {
        let hello = json!({ "agentCapabilities": { "_meta": { "antigravity": { "systemPrompt": { "append": takes } } } } });
        Antigravity::default().session(&hello, "In Crucible.")
    };
    assert_eq!(own(true), json!({ "antigravity": { "systemPrompt": { "append": "In Crucible." } } }));
    assert_eq!(own(false), Value::Null);
}

#[test]
fn versions_have_three_numbers() {
    assert_eq!(version("agy_acp_server_1.5.26"), Some([1, 5, 26]));
    assert_eq!(version("v1.5.1-beta"), Some([1, 5, 1]));
    assert_eq!(version("1.5"), None);
}

#[test]
fn a_session_signs_in_and_takes_the_settings() {
    let chosen =
        SessionSpec { model: Some("pro-high".into()), effort: Some("high".into()), ..spec(Mode::Automatic) };
    let (_, said, models) = opened(chosen);
    let methods: Vec<_> = said.iter().map(|it| text(&it["method"])).collect();
    let set = "session/set_config_option";
    assert_eq!(methods, ["initialize", "authenticate", "session/new", set, set, set]);
    assert_eq!(said[1]["params"]["methodId"], "oauth-personal");
    assert_eq!(said[2]["params"]["_meta"]["antigravity"]["eagerMcpServers"], json!(["crucible"]));
    let values: Vec<_> = said[3..].iter().map(|it| text(&it["params"]["value"])).collect();
    assert_eq!(values, ["pro-high", "high", "auto"]);
    let known: Vec<_> = models.iter().map(|it| (it.id.as_str(), it.efforts.len())).collect();
    assert_eq!(known, [(USUAL, 0), ("flash", 2), ("pro", 0)]);
}

#[test]
fn its_own_choice_of_a_model_is_left_to_it() {
    let (_, said, _) = opened(SessionSpec { model: Some(USUAL.into()), ..spec(Mode::Full) });
    let values: Vec<_> = said[3..].iter().map(|it| text(&it["params"]["value"])).collect();
    assert_eq!(values, ["default"], "that is the mode, Crucible answers what it asks");
}

#[test]
fn without_a_login_it_ends() {
    let (mut agent, ..) = opened(spec(Mode::Full));
    let step = agent.read(&format!("{SIGN_IN}: https://accounts.example"));
    assert_eq!(step.fatal.as_deref(), Some("Antigravity is not signed in"));
}

#[test]
fn commands_are_shown_with_their_output_and_how_they_ended() {
    let (mut agent, _) = working(Mode::Full);
    let input = json!({ "CommandLine": "cargo test", "Cwd": "/work" });
    let mut events = update(
        &mut agent,
        json!({ "sessionUpdate": "tool_call", "toolCallId": "c", "title": "Running run_command",
            "kind": "execute", "status": "in_progress", "rawInput": input }),
    );
    let output = json!({ "combinedOutput": "one failed\n", "exitCode": 101 });
    events.extend(update(
        &mut agent,
        json!({ "sessionUpdate": "tool_call_update", "toolCallId": "c", "status": "completed",
            "rawOutput": output }),
    ));
    let items = items(&events);
    let command = tools(&items)[0];
    assert_eq!((command.class, command.title.as_str()), (ToolClass::Command, "cargo test"));
    assert_eq!((command.state, command.output.as_str()), (ToolState::Failed, "one failed"));
}

#[test]
fn an_edit_outside_the_folder_is_asked_for() {
    let folder = tempfile::tempdir().unwrap();
    let (mut agent, _) = {
        let spec = SessionSpec { workdir: folder.path().into(), ..spec(Mode::AcceptEdits) };
        let (mut agent, ..) = opened(spec);
        let prompt = parsed(&agent.send("go".into())).remove(0);
        (agent, prompt)
    };
    let mut ask = |id: u64, input: Value| {
        let call = json!({ "toolCallId": format!("e{id}"), "title": "Run write_to_file?", "kind": "edit",
            "rawInput": input });
        let options =
            json!([{ "optionId": "yes", "kind": "allow_once" }, { "optionId": "no", "kind": "reject_once" }]);
        let params = json!({ "sessionId": "own", "toolCall": call, "options": options });
        read(&mut agent, json!({ "id": id, "method": "session/request_permission", "params": params }))
    };
    let inside = folder.path().join("a.txt");
    assert_eq!(ask(1, json!({ "TargetFile": inside })).replies.len(), 1);
    let outside = std::env::temp_dir().join("a.txt");
    let step = ask(2, json!({ "TargetFile": outside, "path": inside }));
    assert!(step.replies.is_empty(), "the other name must not hide where it goes");
    assert!(step.events.iter().any(|it| matches!(it, ProviderEvent::RequestOpened { .. })));
}

#[test]
fn its_questions_are_answered_with_an_option() {
    let (mut agent, _) = working(Mode::Full);
    let options = json!([{ "optionId": "1", "name": "Red" }, { "optionId": "2", "name": "Blue" }]);
    let call = json!({ "toolCallId": "interaction_4", "title": "Which colour?" });
    let params = json!({ "sessionId": "own", "toolCall": call, "options": options });
    let step = read(&mut agent, json!({ "id": 9, "method": "session/request_permission", "params": params }));
    let [ProviderEvent::RequestOpened { native, kind: RequestKind::Question { questions }, .. }] =
        &step.events[..]
    else {
        panic!("{step:?}")
    };
    assert_eq!((questions[0].text.as_str(), questions[0].options.len()), ("Which colour?", 2));
    let answer = parsed(&agent.answer(native, &Answer::Choices { choices: vec![vec!["Blue".into()]] }));
    assert_eq!(answer[0]["result"]["outcome"]["optionId"], "2");
}

#[test]
fn its_steps_are_a_plan() {
    let (mut agent, _) = working(Mode::Full);
    let steps = json!([{ "title": "Look", "status": "done" }, { "title": "Write", "status": "in_progress" }]);
    let events = update(
        &mut agent,
        json!({ "sessionUpdate": "tool_call", "toolCallId": "s", "title": "Run update_steps",
            "rawInput": { "steps": steps } }),
    );
    let items = items(&events);
    assert_eq!((tools(&items)[0].class, tools(&items)[0].title.as_str()), (ToolClass::Todo, "Write"));
    assert!(tools(&items)[0].output.starts_with("- [x] Look"));
    let end = json!({ "sessionUpdate": "tool_call_update", "toolCallId": "s", "status": "completed" });
    assert!(update(&mut agent, end).is_empty());
}

#[test]
fn what_a_subagent_does_belongs_to_its_call() {
    let (mut agent, _) = working(Mode::Full);
    let call = |id: String| json!({ "sessionUpdate": "tool_call", "toolCallId": id, "title": "Read" });
    assert!(update(&mut agent, call(format!("{CHILD}:1"))).is_empty(), "nothing says whose that is");
    let launch = json!({ "sessionUpdate": "tool_call", "toolCallId": "w", "title": "Run swarm",
        "rawInput": { "action": "add", "Role": "Reviewer" }, "rawOutput": { "conversation_id": CHILD } });
    let mut events = update(&mut agent, launch);
    events.extend(update(&mut agent, call(format!("{CHILD}:2"))));
    let items = items(&events);
    let [task, read] = tools(&items)[..] else { panic!("{items:?}") };
    assert_eq!((task.class, task.title.as_str()), (ToolClass::Task, "Reviewer"));
    assert_eq!(read.parent.as_ref(), Some(&task.call));
}

#[test]
fn a_command_outlives_the_turn_and_wakes_the_agent() {
    let (mut agent, prompt) = working(Mode::Full);
    let call = json!({ "sessionUpdate": "tool_call", "toolCallId": "c", "title": "Running run_command",
        "kind": "execute", "status": "in_progress", "rawInput": { "CommandLine": "sleep 9" } });
    update(&mut agent, call);
    let events = ends(&mut agent, &prompt, "end_turn");
    let title = events.iter().find_map(|it| match it {
        ProviderEvent::Background(tasks) => Some(tasks[0].title.clone()),
        _ => None,
    });
    assert_eq!(title.as_deref(), Some("sleep 9"));
    assert!(agent.busy() && matches!(events.last(), Some(ProviderEvent::TurnEnded { .. })));

    let done = json!({ "sessionUpdate": "tool_call_update", "toolCallId": "c", "status": "completed" });
    assert_eq!(update(&mut agent, done), [ProviderEvent::Background(Vec::new())]);
    assert!(!agent.busy());
    let events = says(&mut agent, "It is done.");
    let ProviderEvent::OwnTurn { turn } = events[0] else { panic!("{events:?}") };
    assert_eq!(texts(&items(&events)), ["It is done."]);
    let events = update(&mut agent, json!({ "sessionUpdate": "usage_update", "used": 5 }));
    let Some(ProviderEvent::OwnTurnEnded { turn: ended, how, .. }) = events.last() else {
        panic!("{events:?}")
    };
    assert_eq!((*ended, how), (turn, &Ended::Finished));
}

#[test]
fn a_turn_of_its_own_can_be_stopped_or_taken_over() {
    let (mut agent, prompt) = working(Mode::Full);
    ends(&mut agent, &prompt, "end_turn");
    says(&mut agent, "And");
    let added = parsed(&agent.steer("wait".into()));
    let events = ends(&mut agent, &added[0]["id"], "end_turn");
    assert!(matches!(events.last(), Some(ProviderEvent::OwnTurnEnded { .. })), "{events:?}");

    says(&mut agent, "Now");
    assert_eq!(parsed(&agent.interrupt())[0]["method"], "session/cancel");
    assert!(agent.due().is_some(), "nothing may answer that");
    let events = update(&mut agent, json!({ "sessionUpdate": "usage_update" }));
    let stopped = |it: &ProviderEvent| matches!(it, ProviderEvent::OwnTurnEnded { how: Ended::Stopped, .. });
    assert!(events.iter().any(stopped) && agent.due().is_none());
    assert!(says(&mut agent, "late").is_empty());
}

#[test]
fn an_added_message_waits_until_the_first_one_is_read() {
    let (mut agent, ..) = opened(spec(Mode::Full));
    agent.send("go".into());
    assert!(agent.steer("and this".into()).is_empty());
    let params = json!({ "sessionId": "own", "update": { "sessionUpdate": "agent_thought_chunk",
        "content": { "text": "Hm" } } });
    let step = read(&mut agent, json!({ "method": "session/update", "params": params }));
    assert_eq!(parsed(&step.replies)[0]["params"]["prompt"][0]["text"], "and this");
    assert!(
        step.events
            .iter()
            .any(|it| matches!(it, ProviderEvent::Item { kind: ItemKind::Thinking { .. }, .. }))
    );
}

#[test]
fn a_used_up_quota_is_named() {
    let (mut agent, prompt) = working(Mode::Full);
    let events = ends(&mut agent, &prompt, "refusal");
    let Some(ProviderEvent::TurnEnded { how: Ended::Failed(why), .. }) = events.last() else {
        panic!("{events:?}")
    };
    assert!(why.contains("quota"));
}
