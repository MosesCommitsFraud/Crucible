use crucible_agent::prompt::Image;
use crucible_proto::Blob;

use super::*;
use crucible_proto::{Model, ServerState};

struct Run(Translator);

impl Run {
    fn new() -> Self {
        let mut translator = Translator::new("/work".into(), &[], Default::default());
        translator.send("m1", &"go".into());
        Self(translator)
    }

    fn read(&mut self, line: Value) -> Step {
        self.0.read(&line.to_string())
    }

    fn stream(&mut self, event: Value) -> Vec<ProviderEvent> {
        self.read(json!({ "type": "stream_event", "event": event, "parent_tool_use_id": null })).events
    }

    fn message(&mut self, id: &str) {
        self.stream(json!({ "type": "message_start", "message": { "id": id } }));
    }

    fn block(&mut self, start: Value, deltas: &[Value]) -> Vec<ProviderEvent> {
        let mut events =
            self.stream(json!({ "type": "content_block_start", "index": 0, "content_block": start }));
        for delta in deltas {
            events.extend(self.stream(json!({ "type": "content_block_delta", "index": 0, "delta": delta })));
        }
        events.extend(self.stream(json!({ "type": "content_block_stop", "index": 0 })));
        events
    }

    fn tool(&mut self, call: &str, name: &str, input: &Value) -> Tool {
        let input = input.to_string();
        let (start, end) = input.split_at(input.len() / 2);
        let part = |json: &str| json!({ "type": "input_json_delta", "partial_json": json });
        let start_block = json!({ "type": "tool_use", "id": call, "name": name, "input": {} });
        last_tool(&self.block(start_block, &[part(start), part(end)]))
    }

    fn tool_result(&mut self, call: &str, content: Value, error: bool, structured: Value) -> Tool {
        let block =
            json!({ "type": "tool_result", "tool_use_id": call, "content": content, "is_error": error });
        let message = json!({ "role": "user", "content": [block] });
        let line = json!({ "type": "user", "message": message, "tool_use_result": structured, "uuid": "x" });
        last_tool(&self.read(line).events)
    }

    fn result(&mut self, fields: Value) -> Vec<ProviderEvent> {
        let mut line = json!({ "type": "result", "subtype": "success", "is_error": false });
        line.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
        self.read(line).events
    }
}

fn last_tool(events: &[ProviderEvent]) -> Tool {
    match events.last() {
        Some(ProviderEvent::Item { kind: ItemKind::Tool(tool), .. }) => tool.clone(),
        other => panic!("{other:?}"),
    }
}

fn ended(events: &[ProviderEvent]) -> (&Ended, &Usage) {
    match events {
        [ProviderEvent::TurnEnded { how, usage: Some(usage) }] => (how, usage),
        other => panic!("{other:?}"),
    }
}

fn ask(name: &str, input: Value) -> Value {
    let request = json!({ "subtype": "can_use_tool", "tool_name": name, "input": input });
    json!({ "type": "control_request", "request_id": "r1", "request": request })
}

#[test]
fn text_and_thinking_stream_into_one_item_each() {
    let mut run = Run::new();
    run.message("a");
    let thinking = |text: &str| json!({ "type": "thinking_delta", "thinking": text });
    let events = run.block(json!({ "type": "thinking" }), &[thinking(""), thinking("Let"), thinking(" me")]);
    let [
        ProviderEvent::Item { id, .. },
        ProviderEvent::Append { id: more, .. },
        ProviderEvent::Item { id: end, kind },
    ] = &events[..]
    else {
        panic!("{events:?}")
    };
    assert!(id == more && id == end);
    assert_eq!(*kind, ItemKind::Thinking { text: "Let me".into(), done: true });
    assert_eq!(run.block(json!({ "type": "thinking" }), &[thinking("")]), []);

    let text = |text: &str| json!({ "type": "text_delta", "text": text });
    assert_eq!(run.block(json!({ "type": "text" }), &[text("Hi"), text(" there")]).len(), 3);
    // The snapshot of a streamed message says nothing new.
    let content = json!([{ "type": "text", "text": "Hi there" }]);
    assert_eq!(
        run.read(json!({ "type": "assistant", "message": { "id": "a", "content": content } })).events,
        []
    );
}

#[test]
fn an_edit_shows_its_diff_once() {
    let mut run = Run::new();
    run.message("a");
    let input = json!({ "file_path": "/work/src/a.rs", "old_string": "one", "new_string": "two" });
    let tool = run.tool("t1", "Edit", &input);
    assert_eq!((tool.title.replace('\\', "/").as_str(), tool.class), ("src/a.rs", ToolClass::Edit));
    let hunk =
        json!({ "oldStart": 3, "oldLines": 1, "newStart": 3, "newLines": 1, "lines": ["-one", "+two"] });
    let done = run.tool_result("t1", "updated".into(), false, json!({ "structuredPatch": [hunk] }));
    assert!(done.diff.unwrap().ends_with("@@ -3,1 +3,1 @@\n-one\n+two\n"));
    assert_eq!((done.output.as_str(), done.state), ("", ToolState::Done));
    assert!(done.input.get("old_string").is_none());

    run.tool("t2", "Write", &json!({ "file_path": "/elsewhere/b", "content": "x\ny\n" }));
    let done =
        run.tool_result("t2", "created".into(), false, json!({ "type": "create", "content": "x\ny\n" }));
    assert_eq!(done.diff.unwrap(), "--- /dev/null\n+++ /elsewhere/b\n@@ -0,0 +1,2 @@\n+x\n+y\n");
}

#[test]
fn a_failed_command_keeps_its_output() {
    let mut run = Run::new();
    run.message("a");
    let tool = run.tool("t1", "Bash", &json!({ "command": "cargo test\n", "description": "Runs tests" }));
    assert_eq!(tool.title, "cargo test");
    let content = json!([{ "type": "text", "text": "<tool_use_error>exit 1</tool_use_error>" }]);
    let done = run.tool_result("t1", content, true, Value::Null);
    assert_eq!((done.output.as_str(), done.state), ("exit 1", ToolState::Failed));

    run.tool("t2", "Bash", &json!({ "command": "yes" }));
    let done = run.tool_result("t2", "ü".repeat(100_000).into(), false, Value::Null);
    assert!(done.output.len() < 70_000 && done.output.ends_with("more bytes"));
}

#[test]
fn the_images_a_tool_gave_back_come_before_it() {
    let mut run = Run::new();
    run.message("a");
    run.tool("t1", "Read", &json!({ "file_path": "a.png" }));
    let source = json!({ "type": "base64", "media_type": "image/png", "data": "AQI=" });
    let content = json!([{ "type": "image", "source": source }, { "type": "text", "text": "[1x1]" }]);
    let result = json!({ "type": "tool_result", "tool_use_id": "t1", "content": content });
    let events = run.read(json!({ "type": "user", "message": { "content": [result] } })).events;
    let all = vec![crucible_proto::Blob(vec![1, 2])];
    assert_eq!(events[0], ProviderEvent::Pictures { call: "t1".into(), all });
    assert_eq!(last_tool(&events).output, "[1x1]");
}

#[test]
fn the_tools_of_a_subagent_name_their_parent() {
    let mut run = Run::new();
    let content = json!([
        { "type": "text", "text": "for the other agent" },
        { "type": "tool_use", "id": "t9", "name": "Grep", "input": { "pattern": "fn main", "path": "/work/src" } },
    ]);
    let message = json!({ "id": "sub", "content": content });
    let step = run.read(json!({ "type": "assistant", "message": message, "parent_tool_use_id": "t1" }));
    let [ProviderEvent::Item { kind: ItemKind::Said { text, parent }, .. }, _] = &step.events[..] else {
        panic!("{:?}", step.events)
    };
    assert_eq!((text.as_str(), parent.as_str()), ("for the other agent", "t1"));
    let tool = last_tool(&step.events);
    assert_eq!((tool.parent.as_deref(), tool.title.as_str()), (Some("t1"), "fn main in src"));
}

#[test]
fn permissions_questions_and_plans_are_answered_as_claude_expects() {
    let mut run = Run::new();
    let step = run.read(ask("Bash", json!({ "command": "rm -r build" })));
    let [ProviderEvent::RequestOpened { native, kind: RequestKind::Permission { title, .. }, .. }] =
        &step.events[..]
    else {
        panic!("{step:?}")
    };
    assert_eq!((native.as_str(), title.as_str()), ("r1", "rm -r build"));
    let reply = |line: Option<String>| -> Value {
        serde_json::from_str::<Value>(&line.unwrap()).unwrap()["response"]["response"].clone()
    };
    let allowed = reply(run.0.answer("r1", &Answer::Allow));
    assert_eq!(allowed, json!({ "behavior": "allow", "updatedInput": { "command": "rm -r build" } }));
    assert_eq!(run.0.answer("r1", &Answer::Allow), None);

    // Allowed for the session, it keeps the rules Claude suggests, but not another mode.
    let mut request = ask("Edit", json!({}));
    let rule = json!({ "type": "addDirectories", "directories": ["/b"], "destination": "localSettings" });
    let mode = json!({ "type": "setMode", "mode": "acceptEdits", "destination": "session" });
    request["request"]["permission_suggestions"] = json!([mode, rule]);
    run.read(request);
    let kept = reply(run.0.answer("r1", &Answer::AllowSession));
    let rule = json!({ "type": "addDirectories", "directories": ["/b"], "destination": "session" });
    assert_eq!(kept["updatedPermissions"], json!([rule]));
    run.read(ask("Edit", json!({})));
    let kept = reply(run.0.answer("r1", &Answer::AllowSession));
    assert_eq!(kept["updatedPermissions"][0]["rules"], json!([{ "toolName": "Edit" }]));

    let options = json!([{ "label": "Red" }, { "label": "Blue", "description": "calm" }]);
    let question =
        json!({ "question": "Which?", "header": "Colour", "multiSelect": true, "options": options });
    let step = run.read(ask("AskUserQuestion", json!({ "questions": [question] })));
    assert!(
        matches!(&step.events[..], [ProviderEvent::RequestOpened { kind: RequestKind::Question { questions }, .. }]
        if questions[0].multiple && questions[0].options[1].description == "calm")
    );
    let chosen = Answer::Choices { choices: vec![vec!["Red".into(), "Blue".into()]] };
    assert_eq!(
        reply(run.0.answer("r1", &chosen))["updatedInput"]["answers"],
        json!({ "Which?": "Red, Blue" })
    );

    run.read(ask("ExitPlanMode", json!({ "plan": "1. Do it" })));
    let denied = reply(run.0.answer("r1", &Answer::Deny { reason: "Smaller steps".into() }));
    assert_eq!(denied, json!({ "behavior": "deny", "message": "Smaller steps" }));
}

#[test]
fn a_withdrawn_request_closes_and_an_unknown_one_gets_an_error() {
    let mut run = Run::new();
    run.read(ask("Bash", json!({})));
    let step = run.read(json!({ "type": "control_cancel_request", "request_id": "r1" }));
    assert!(matches!(step.events[..], [ProviderEvent::RequestClosed { .. }]));
    let step =
        run.read(json!({ "type": "control_request", "request_id": "r2", "request": { "subtype": "new" } }));
    assert!(step.replies[0].contains("\"error\"") && step.replies[0].contains("r2"));
}

#[test]
fn a_message_moves_the_command_it_waits_for_aside() {
    let mut run = Run::new();
    run.message("a");
    run.block(json!({ "type": "tool_use", "id": "c1", "name": "Bash" }), &[]);
    assert!(run.0.aside.due().is_some() && !run.0.waits_for_call());
    run.0.steer("s", &"Hurry".into());
    assert!(run.0.waits_for_call());

    // First the user has to let the command run.
    run.read(ask("Bash", json!({})));
    assert!(!run.0.waits_for_call());
    run.0.answer("r1", &Answer::Allow);
    assert!(run.0.waits_for_call());

    let result = json!({ "type": "tool_result", "tool_use_id": "c1", "content": "running" });
    run.read(json!({ "type": "user", "message": { "content": [result] } }));
    assert_eq!(run.0.aside.due(), None);
    run.read(json!({ "type": "user", "uuid": "s", "message": { "content": "Hurry" } }));
    assert!(!run.0.waits_for_call());

    // The calls of a subagent do not keep Claude from reading.
    let call = json!({ "type": "tool_use", "id": "c2", "name": "Bash", "input": {} });
    let message = json!({ "id": "b", "content": [call] });
    run.read(json!({ "type": "assistant", "parent_tool_use_id": "c1", "message": message }));
    assert_eq!(run.0.aside.due(), None);
}

#[test]
fn an_mcp_server_asks_through_claude() {
    let ask = |more: Value| {
        let mut request =
            json!({ "subtype": "elicitation", "mcp_server_name": "deploy", "message": "Where to?" });
        request.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        json!({ "type": "control_request", "request_id": "r1", "request": request })
    };
    let said = |line: &str| serde_json::from_str::<Value>(line).unwrap()["response"]["response"].clone();
    let place = json!({ "type": "string", "enum": ["test", "live"] });
    let form = json!({ "type": "object", "properties": { "place": place }, "required": ["place"] });
    let form = ask(json!({ "mode": "form", "requested_schema": form }));

    let mut run = Run::new();
    let step = run.read(form.clone());
    assert!(matches!(
        &step.events[..],
        [ProviderEvent::RequestOpened { kind: RequestKind::Question { questions }, .. }]
            if questions[0].options.len() == 2
    ));
    let answer = Answer::Choices { choices: vec![vec!["test".into()]] };
    let answer = said(&run.0.answer("r1", &answer).unwrap());
    assert_eq!(answer, json!({ "action": "accept", "content": { "place": "test" } }));

    let step = run.read(ask(json!({ "display_name": "Deploy" })));
    assert!(matches!(
        &step.events[..],
        [ProviderEvent::RequestOpened { kind: RequestKind::Permission { tool, .. }, .. }] if tool == "Deploy"
    ));
    run.0.interrupt("i");
    let refused = run.0.answer("r1", &Answer::Deny { reason: "Stopped".into() }).unwrap();
    assert_eq!(said(&refused), json!({ "action": "cancel" }));

    // Nobody could open the page or see a question between turns.
    let step = Run::new().read(ask(json!({ "mode": "url", "url": "https://a.b" })));
    assert!(step.events.is_empty() && said(&step.replies[0])["action"] == "cancel");
    let step = Translator::default().read(&form.to_string());
    assert!(step.events.is_empty() && said(&step.replies[0])["action"] == "cancel");
}

#[test]
fn a_turn_ends_as_finished_failed_or_stopped() {
    let mut run = Run::new();
    let thought = json!({ "thinking_tokens": 4 });
    let usage = json!({ "input_tokens": 5, "output_tokens": 7, "output_tokens_details": thought, "cache_read_input_tokens": 11 });
    let events = run.result(json!({ "usage": usage, "total_cost_usd": 0.5 }));
    let (how, used) = ended(&events);
    assert_eq!(
        (how, used.input, used.output, used.thinking, used.cache_read, used.cost),
        (&Ended::Finished, 5, 7, 4, 11, Some(0.5))
    );

    run.0.send("m2", &"again".into());
    let events = run.result(json!({ "is_error": true, "result": "Out of credit", "total_cost_usd": 0.75 }));
    let (how, used) = ended(&events);
    assert_eq!((how, used.cost), (&Ended::Failed("Out of credit".into()), Some(0.25)));

    run.0.send("m3", &"again".into());
    run.0.interrupt("i1");
    let events = run.result(json!({ "is_error": true, "terminal_reason": "aborted_tools" }));
    assert_eq!(ended(&events).0, &Ended::Stopped);
    // Finished before the stop arrived.
    run.0.send("m4", &"again".into());
    run.0.interrupt("i2");
    assert_eq!(ended(&run.result(json!({}))).0, &Ended::Finished);
}

#[test]
fn work_claude_started_itself_is_a_turn_of_its_own() {
    let mut run = Run::new();
    run.result(json!({}));
    let begun = run.stream(json!({ "type": "message_start", "message": { "id": "own" } }));
    let [ProviderEvent::OwnTurn { turn }, ProviderEvent::Working] = begun[..] else { panic!("{begun:?}") };
    // A second message belongs to the same turn, and so does what the user adds.
    assert_eq!(run.stream(json!({ "type": "message_start", "message": { "id": "b" } })).len(), 1);
    run.0.steer("s1", &"and this".into());
    assert_eq!(run.result(json!({})), []);
    run.read(json!({ "type": "user", "uuid": "s1", "isReplay": true, "message": { "content": "and this" } }));
    run.0.interrupt("i1");
    let events = run.result(json!({ "is_error": true, "terminal_reason": "aborted_tools" }));
    assert!(
        matches!(&events[..], [ProviderEvent::OwnTurnEnded { turn: it, how: Ended::Stopped, .. }] if *it == turn)
    );
    run.0.send("m2", &"a new question".into());
    assert_eq!(ended(&run.result(json!({}))).0, &Ended::Finished);
}

#[test]
fn work_claude_started_itself_does_not_end_the_next_turn() {
    let mut run = Run::new();
    ended(&run.result(json!({})));
    run.message("own");
    run.0.send("m2", &"a new question".into());
    assert_eq!(run.result(json!({})), []);
    run.message("b");
    assert_eq!(ended(&run.result(json!({}))).0, &Ended::Finished);
    assert_eq!(run.result(json!({})), []);
}

#[test]
fn a_turn_goes_on_until_claude_has_taken_every_steering_message() {
    let mut run = Run::new();
    assert!(run.0.steer("s1", &"and this".into()).contains("\"priority\":\"next\""));
    assert_eq!(run.result(json!({ "usage": { "output_tokens": 1 } })), []);
    let heard =
        json!({ "type": "user", "uuid": "s1", "isReplay": true, "message": { "content": "and this" } });
    assert_eq!(run.read(heard).events, [ProviderEvent::Read]);
    assert_eq!(ended(&run.result(json!({ "usage": { "output_tokens": 2 } }))).1.output, 3);
}

#[test]
fn the_session_is_reported_when_it_changes_and_models_without_the_default() {
    let mut run = Run::new();
    let init = |id: &str| json!({ "type": "system", "subtype": "init", "session_id": id });
    assert_eq!(run.read(init("n1")).events, [ProviderEvent::Session { native: "n1".into() }]);
    assert_eq!(run.read(init("n1")).events, []);
    assert_eq!(run.read(init("n2")).events.len(), 1);

    let models =
        json!([{ "value": "default", "displayName": "Default" }, { "value": "opus", "displayName": "Opus" }]);
    let response =
        json!({ "subtype": "success", "request_id": INITIALIZE, "response": { "models": models } });
    let step = run.read(json!({ "type": "control_response", "response": response }));
    assert_eq!(step.models.unwrap(), [Model::new("opus", "Opus")]);
}

#[test]
fn foreign_output_and_messages_claude_code_writes_itself_do_no_harm() {
    let mut run = Run::new();
    for line in [
        "",
        "not json",
        "[1]",
        "{}",
        r#"{"type":"news"}"#,
        r#"{"type":"stream_event"}"#,
        r#"{"type":"user"}"#,
    ] {
        assert_eq!(run.0.read(line), Step::default(), "{line}");
    }
    let message = json!({ "id": "synthetic", "content": [{ "type": "text", "text": "Please sign in" }] });
    assert_eq!(run.read(json!({ "type": "assistant", "message": message })).events.len(), 1);
}

#[test]
fn background_work_is_known_until_the_list_is_empty() {
    let mut run = Run::new();
    let mut tasks = |tasks: Value| {
        let line = json!({ "type": "system", "subtype": "background_tasks_changed", "tasks": tasks });
        let events = run.read(line).events;
        let [ProviderEvent::Background(now)] = &events[..] else { panic!("{events:?}") };
        assert_eq!(run.0.background, !now.is_empty());
        now.iter().map(|it| format!("{} {} {:?}", it.id, it.title, it.class)).collect::<Vec<_>>()
    };
    let task = json!({ "task_id": "b1", "task_type": "local_bash", "description": "npm run dev" });
    assert_eq!(tasks(json!([{ "task_id": "w", "ambient": true }, task])), ["b1 npm run dev Command"]);
    assert!(
        tasks(json!([{ "task_id": "w", "ambient": true }, { "task_id": "r", "off_host": true }])).is_empty()
    );
    assert!(tasks(json!([])).is_empty());
    let stop = protocol::stop_task("i", "b1");
    assert!(stop.contains("\"subtype\":\"stop_task\"") && stop.contains("\"task_id\":\"b1\""));
}

#[test]
fn work_in_the_background_gets_its_answer_after_the_turn() {
    let mut run = Run::new();
    let tasks = json!([{ "task_id": "a1", "task_type": "local_agent", "description": "Look" }]);
    run.read(json!({ "type": "system", "subtype": "background_tasks_changed", "tasks": tasks }));
    run.read(ask("Bash", json!({ "command": "ls" })));
    run.read(json!({ "type": "result", "subtype": "success", "is_error": false }));
    let answer = run.0.answer("r1", &Answer::Allow).unwrap();
    assert!(answer.contains(r#""updatedInput":{"command":"ls"}"#), "{answer}");
}

#[test]
fn a_subagent_in_the_background_tells_how_its_steps_end_after_the_turn() {
    let mut run = Run::new();
    run.message("a");
    let start = |run: &mut Run, call: &str, parent: &str| {
        let content =
            json!([{ "type": "tool_use", "id": call, "name": "Bash", "input": { "command": "ls" } }]);
        let message = json!({ "id": format!("m-{call}"), "content": content });
        run.read(json!({ "type": "assistant", "parent_tool_use_id": parent, "message": message }));
    };
    for (call, task) in [("c1", "a1"), ("c2", "a2")] {
        run.tool(call, "Agent", &json!({ "prompt": "Look" }));
        run.read(
            json!({ "type": "system", "subtype": "task_started", "task_id": task, "tool_use_id": call }),
        );
        start(&mut run, &format!("{call}-step"), call);
    }
    run.tool("own", "Bash", &json!({ "command": "ls" }));
    let tasks = json!([{ "task_id": "a1", "task_type": "local_agent", "description": "Look" }]);
    run.read(json!({ "type": "system", "subtype": "background_tasks_changed", "tasks": tasks }));
    run.result(json!({}));

    let step = run.tool_result("c1-step", "Exit code 1".into(), true, Value::Null);
    assert_eq!((step.state, step.parent.as_deref()), (ToolState::Failed, Some("c1")));
    // The others ended with the turn.
    for call in ["c2-step", "own"] {
        let result = json!({ "type": "tool_result", "tool_use_id": call, "content": "late" });
        let line = json!({ "type": "user", "message": { "content": [result] } });
        assert_eq!(run.read(line).events, [], "{call}");
    }
}

#[test]
fn a_command_in_the_background_says_which_file_it_writes_to() {
    let folder = std::env::temp_dir().join("tasks");
    let file = |id: &str| folder.join(format!("{id}.output")).to_string_lossy().into_owned();
    let said = |id: &str, how: &str| {
        format!("Command {how}. Output is being written to: {}. You will be notified.", file(id))
    };
    let mut run = Run::new();
    run.message("a");
    let known = |events: &[ProviderEvent]| {
        let known = events.iter().find_map(|it| match it {
            ProviderEvent::Background(tasks) => Some(tasks.iter().map(|it| it.file.clone()).collect()),
            _ => None,
        });
        known.unwrap_or_else(Vec::new)
    };
    let tasks = |ids: &[&str]| {
        let tasks: Vec<_> = ids
            .iter()
            .map(|it| json!({ "task_id": it, "task_type": "local_bash", "description": "x" }))
            .collect();
        json!({ "type": "system", "subtype": "background_tasks_changed", "tasks": tasks })
    };
    let begin = |run: &mut Run, call: &str, id: &str| {
        run.tool(call, "Bash", &json!({ "command": "npm run dev" }));
        run.read(json!({ "type": "system", "subtype": "task_started", "task_id": id, "tool_use_id": call }));
    };
    let ends = |run: &mut Run, call: &str, content: String| {
        let result = json!({ "type": "tool_result", "tool_use_id": call, "content": content });
        run.read(json!({ "type": "user", "message": { "content": [result] } })).events
    };
    // The list may come before the result or after it.
    begin(&mut run, "c1", "b1");
    assert_eq!(known(&run.read(tasks(&["b1"])).events), [None]);
    assert_eq!(
        known(&ends(&mut run, "c1", said("b1", "running in background with ID: b1"))),
        [Some(file("b1"))]
    );
    begin(&mut run, "c2", "b2");
    ends(&mut run, "c2", said("b2", "was moved to the background (ID: b2) after running for 180s"));
    assert_eq!(known(&run.read(tasks(&["b1", "b2"])).events), [Some(file("b1")), Some(file("b2"))]);
    // Any command can print that, also with the name of another task.
    begin(&mut run, "c3", "b3");
    let printed = ["b2", "b4"].map(|it| said(it, "says")).join("\n");
    assert_eq!(known(&ends(&mut run, "c3", printed)), []);
    let elsewhere = "Output is being written to: secrets/b3.output.".to_owned();
    begin(&mut run, "c4", "b3");
    assert_eq!(known(&ends(&mut run, "c4", elsewhere)), []);
}

#[test]
fn a_workflow_tells_of_its_phases_and_agents() {
    let mut run = Run::new();
    run.message("a");
    run.tool("w", "Workflow", &json!({ "script": "phase('Read')" }));
    let system = |subtype: &str, more: Value| {
        let mut line = json!({ "type": "system", "subtype": subtype, "task_id": "t", "tool_use_id": "w" });
        line.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        line
    };
    let flow = |events: Vec<ProviderEvent>| match <[_; 1]>::try_from(events) {
        Ok([ProviderEvent::Item { id, kind: ItemKind::Flow(flow) }]) => (id, flow),
        other => panic!("{other:?}"),
    };
    let about =
        json!({ "task_type": "local_workflow", "workflow_name": "audit", "description": "Look at all" });
    let (id, begun) = flow(run.read(system("task_started", about)).events);
    assert_eq!((&*begun.name, &*begun.about, &*begun.script), ("audit", "Look at all", "phase('Read')"));
    // Its call says no more than that it began.
    let result = json!({ "type": "tool_result", "tool_use_id": "w", "content": "Workflow launched." });
    assert_eq!(run.read(json!({ "type": "user", "message": { "content": [result] } })).events, []);

    let phase = json!({ "type": "workflow_phase", "index": 1, "title": "Read" });
    let agent = |index: u32, state: &str, more: Value| {
        let mut entry = json!({ "type": "workflow_agent", "index": index, "label": "one", "state": state, "phaseIndex": 1 });
        entry.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        entry
    };
    let progress = |entries: Value| system("task_progress", json!({ "workflow_progress": entries }));
    let first = json!([
        phase,
        agent(1, "start", json!({ "startedAt": 5, "promptPreview": "do" })),
        agent(2, "start", json!({}))
    ]);
    let (same, now) = flow(run.read(progress(first.clone())).events);
    let states = |flow: &crucible_proto::Flow| flow.agents.iter().map(|it| it.state).collect::<Vec<_>>();
    assert_eq!((same, states(&now)), (id, vec![Some(ToolState::Running), None]));
    assert_eq!(run.read(progress(first.clone())).events, [], "nothing new");
    let done = agent(1, "done", json!({ "lastProgressAt": 9, "resultPreview": "all read" }));
    let (_, now) = flow(run.read(progress(json!([done]))).events);
    let one = &now.agents[0];
    assert_eq!((one.started, one.ended, &*one.task, &*one.result), (Some(5), Some(9), "do", "all read"));
    // A line that comes late does not take that back, a new attempt does.
    assert_eq!(run.read(progress(first)).events, []);
    let again = agent(1, "start", json!({ "startedAt": 20, "attempt": 2 }));
    let (_, now) = flow(run.read(progress(json!([again]))).events);
    assert_eq!((now.agents[0].state, now.agents[0].ended), (Some(ToolState::Running), None));

    // It goes on after the turn, and those that are stopped with it did not fail.
    run.result(json!({}));
    let failed = json!([agent(1, "error", json!({ "attempt": 2 }))]);
    let end = system("task_notification", json!({ "status": "stopped", "workflow_progress": failed }));
    let (same, over) = flow(run.read(end.clone()).events);
    assert_eq!((same, over.state), (id, ToolState::Cancelled));
    assert_eq!(states(&over), [Some(ToolState::Cancelled); 2]);
    assert_eq!(run.read(end).events, []);
}

#[test]
fn a_turn_says_for_how_long_the_provider_keeps_the_conversation() {
    let mut run = Run::new();
    let mut kept = |written: Value| {
        run.0.send("next", &"go on".into());
        let usage = json!({ "input_tokens": 10, "cache_creation": written });
        let message = json!({ "id": "a", "model": "opus", "usage": usage });
        run.stream(json!({ "type": "message_start", "message": message }));
        let events = run.result(json!({}));
        ended(&events).1.kept.map(|it| (it - crucible_agent::now() - 1).div_euclid(60_000) + 1)
    };
    assert_eq!(kept(json!({})), None);
    assert_eq!(kept(json!({ "ephemeral_5m_input_tokens": 9 })), Some(5));
    assert_eq!(kept(json!({ "ephemeral_1h_input_tokens": 9, "ephemeral_5m_input_tokens": 0 })), Some(60));
    // One that only reads keeps it as long again.
    assert_eq!(kept(json!({ "ephemeral_1h_input_tokens": 0, "ephemeral_5m_input_tokens": 0 })), Some(60));
}

#[test]
fn a_turn_says_how_full_the_context_is() {
    let mut run = Run::new();
    let usage =
        json!({ "input_tokens": 10, "cache_read_input_tokens": 200, "cache_creation_input_tokens": 30 });
    let message = json!({ "id": "a", "model": "opus", "usage": usage });
    run.stream(json!({ "type": "message_start", "message": message }));
    run.stream(json!({ "type": "message_delta", "usage": { "output_tokens": 5 } }));
    let models = json!({ "haiku": { "contextWindow": 9 }, "opus[1m]": { "contextWindow": 1000 } });
    let events = run.result(json!({ "modelUsage": models }));
    assert_eq!(ended(&events).1.context, Some(Context { used: 245, size: Some(1000), compacts: None }));

    // From then on also while it runs, and with the size as long as the model is the same.
    for (model, size) in [("opus", Some(1000)), ("haiku", None)] {
        run.0.send("next", &"go on".into());
        let message = json!({ "id": model, "model": model, "usage": { "input_tokens": 300 } });
        run.stream(json!({ "type": "message_start", "message": message }));
        let events = run.stream(json!({ "type": "message_delta", "usage": { "output_tokens": 7 } }));
        assert_eq!(events, [ProviderEvent::Context(Context { used: 307, size, compacts: None })]);
    }
}

#[test]
fn the_list_of_things_to_do_is_always_whole() {
    let mut run = Run::new();
    run.message("a");
    let mut call = |name: &str, input: Value, said: &str| {
        run.tool("c", name, &input);
        run.tool_result("c", said.into(), false, Value::Null).output
    };
    let made = |id: u32| format!("Task #{id} created successfully: x");
    call("TaskCreate", json!({ "subject": "Read" }), &made(1));
    assert_eq!(call("TaskCreate", json!({ "subject": "Write" }), &made(2)), "- [ ] Read\n- [ ] Write");
    let update = json!({ "taskId": "1", "status": "completed" });
    assert_eq!(call("TaskUpdate", update, "Updated task #1 status"), "- [x] Read\n- [ ] Write");
    let update = json!({ "taskId": "2", "status": "in_progress", "subject": "Write it" });
    assert_eq!(call("TaskUpdate", update, "Updated task #2 status"), "- [x] Read\n- [~] Write it");
    let update = json!({ "taskId": "1", "status": "deleted" });
    assert_eq!(call("TaskUpdate", update, "Updated task #1 deleted"), "- [~] Write it");
    // Made by an earlier process.
    let update = json!({ "taskId": "9", "status": "completed" });
    assert_eq!(call("TaskUpdate", update, "Updated task #9 status"), "Updated task #9 status");
    let todos = json!({ "todos": [{ "content": "Test", "status": "pending", "activeForm": "Testing" }] });
    assert_eq!(call("TodoWrite", todos, "ok"), "- [ ] Test");
}

#[test]
fn images_come_before_the_words() {
    let image = Image { path: "/i.png".into(), media: "image/png", data: Blob(vec![1, 2, 3]) };
    let mut prompt = Prompt { images: vec![image], ..Prompt::from("look") };
    let content = |prompt: &Prompt| {
        let line: Value = serde_json::from_str(&protocol::user("m1", prompt, false)).unwrap();
        line["message"]["content"].clone()
    };
    let source = json!({ "type": "base64", "media_type": "image/png", "data": "AQID" });
    let shown = json!({ "type": "image", "source": source });
    assert_eq!(content(&prompt), json!([shown, { "type": "text", "text": "look" }]));
    prompt.text.clear();
    assert_eq!(content(&prompt), json!([shown]));

    // A skill is called by the last text, which has to begin with it.
    let calls = Prompt { calls: Some(4), ..Prompt::from("Use /notes for 1.0") };
    let text = |it: &str| json!({ "type": "text", "text": it });
    assert_eq!(content(&calls), json!([text("Use /notes for 1.0"), text("/notes for 1.0")]));
}

#[test]
fn what_claude_brings_along_is_asked_once_and_told_apart() {
    let mut run = Run::new();
    let init = json!({ "type": "system", "subtype": "init", "session_id": "s" });
    let asked = run.read(init.clone()).replies;
    assert!(asked.len() == 1 && asked[0].contains("get_context_usage"), "{asked:?}");
    assert!(run.read(init).replies.is_empty());

    let category = |id: &str, kind: &str, tokens: u64| json!({ "id": id, "kind": kind, "tokens": tokens });
    let said = json!({
        "categories": [
            category("system_prompt", "used", 3000),
            category("system_tools_deferred", "deferred", 22000),
            category("mcp_tools", "used", 500),
            category("memory_files", "used", 40),
            category("skills", "used", 900),
            category("messages", "used", 1500),
            category("free_space", "free", 900000),
        ],
        "toolSearch": { "enabled": true },
        "isAutoCompactEnabled": true,
        "autoCompactThreshold": 967_000,
        "mcpTools": [
            { "name": "mcp__files__read", "serverName": "files", "tokens": 500, "isLoaded": true },
            { "name": "mcp__files__later", "serverName": "files", "tokens": 800, "isLoaded": false },
        ],
        "memoryFiles": [{ "path": "/work/CLAUDE.md", "type": "Project", "tokens": 40 }],
        "skills": { "skillFrontmatter": [{ "name": "small", "tokens": 1 }, { "name": "large", "tokens": 9 }] },
    });
    let response = json!({ "subtype": "success", "request_id": "context", "response": said });
    let events = run.read(json!({ "type": "control_response", "response": response })).events;
    let [ProviderEvent::Setup(setup)] = &events[..] else { panic!("{events:?}") };
    let told: Vec<_> = setup
        .iter()
        .map(|it| (it.kind, it.tokens, it.pieces.iter().map(|it| it.name.as_str()).collect::<Vec<_>>()))
        .collect();
    let expected = [
        (ShareKind::System, 3000, vec![]),
        (ShareKind::Mcp, 500, vec!["files: read"]),
        (ShareKind::Rules, 40, vec!["CLAUDE.md"]),
        (ShareKind::Skills, 900, vec!["large", "small"]),
    ];
    assert_eq!(told, expected);

    assert_eq!(run.0.compacts, Some(967_000));

    let refused = json!({ "subtype": "error", "request_id": "context", "error": "unknown" });
    assert!(run.read(json!({ "type": "control_response", "response": refused })).events.is_empty());
}

#[test]
fn skills_are_told_from_commands() {
    let mut run = Run::new();
    let commands = json!([{ "name": "notes", "description": "Writes (user)", "argumentHint": "" }, { "name": "clear" }, { "name": "init", "description": "Begins" }]);
    let response =
        json!({ "subtype": "success", "request_id": INITIALIZE, "response": { "commands": commands } });
    run.read(json!({ "type": "control_response", "response": response }));
    let init = json!({ "type": "system", "subtype": "init", "skills": ["notes", "hidden"] });
    let named = |name: &str, detail: &str, source| Skill { detail: detail.into(), source, ..skill(name) };
    // What starts a session over is up to Crucible.
    let expected = vec![named("notes", "Writes", Some(SkillSource::Personal)), named("init", "Begins", None)];
    assert_eq!(run.read(init.clone()).events, [ProviderEvent::Skills(expected)]);
    // It comes with every turn.
    assert_eq!(run.read(init).events, []);
}

#[test]
fn the_limits_of_the_subscription_come_with_the_usage_of_a_turn() {
    let mut run = Run::new();
    // Nothing reported: nothing is made up.
    assert!(ended(&run.result(json!({}))).1.limits.is_empty());

    run.0.send("m2", &"again".into());
    let event = |info: Value| json!({ "type": "rate_limit_event", "rate_limit_info": info, "uuid": "r" });
    run.read(event(json!({
        "status": "allowed_warning", "rateLimitType": "five_hour", "utilization": 0.82, "resetsAt": 1_800_000_000,
        // Every window it knows, under some name of its own.
        "windows": { "seven_day": { "status": "allowed", "utilization": 0.31, "resetsAt": 1_800_400_000 } },
    })));
    // Later the five hours are used up and say nothing new about when they start over.
    run.read(event(json!({ "status": "rejected", "rateLimitType": "five_hour", "utilization": 1.0 })));
    run.read(event(json!({ "status": "allowed", "rateLimitType": "overage" })));
    let limits = ended(&run.result(json!({}))).1.limits.clone();
    let five = Limit {
        window: "five_hour".into(),
        lasts: Some(5 * 60 * 60 * 1000),
        used: Some(1.0),
        resets: Some(1_800_000_000_000),
        warned: false,
        reached: true,
    };
    let week = Limit {
        window: "seven_day".into(),
        lasts: Some(7 * 24 * 60 * 60 * 1000),
        used: Some(0.31),
        resets: Some(1_800_400_000_000),
        warned: false,
        reached: false,
    };
    assert_eq!(limits, [five, week]);

    // The next turn knows them still, until they are reported anew.
    run.0.send("m3", &"again".into());
    assert_eq!(ended(&run.result(json!({}))).1.limits.len(), 2);
}

#[test]
fn the_plugins_come_with_the_id_of_their_marketplace() {
    let mut run = Run::new();
    let plugins = json!([
        { "name": "notes", "path": "/srv/claude/plugins/cache/market/notes/1.0.0" },
        { "name": "local", "path": "C:\\work\\local" },
    ]);
    let init = json!({ "type": "system", "subtype": "init", "plugins": plugins });
    let plugin = |name: &str, id: &str| Plugin { name: name.into(), id: id.into(), switched_off: false };
    let expected = vec![plugin("notes", "notes@market"), plugin("local", "local")];
    assert_eq!(run.read(init.clone()).events, [ProviderEvent::Plugins(expected)]);
    assert_eq!(run.read(init).events, []);
}

#[test]
fn the_mcp_servers_come_with_their_state_and_tools() {
    let mut run = Run::new();
    let init = json!({
        "type": "system", "subtype": "init", "session_id": "s",
        "tools": ["Read", "mcp__docs__search", "mcp__docs__read", "mcp__other__x"],
        "mcp_servers": [{ "name": "docs", "status": "connected" }, { "name": "mail", "status": "needs-auth" }],
    });
    let servers = |events: &[ProviderEvent]| {
        events.iter().find_map(|it| match it {
            ProviderEvent::Servers(it) => Some(it.clone()),
            _ => None,
        })
    };
    let found = servers(&run.read(init.clone()).events).unwrap();
    assert_eq!(found.len(), 2);
    assert_eq!(
        (found[0].state, found[0].tools.clone()),
        (ServerState::Ready, vec!["search".into(), "read".into()])
    );
    assert_eq!((found[1].state, found[1].tools.len()), (ServerState::SignIn, 0));
    // The same again says nothing new.
    assert_eq!(servers(&run.read(init).events), None);
}

#[test]
fn a_turn_ends_at_the_last_message_of_the_agent_itself() {
    let mut run = Run::new();
    let mut says = |uuid: &str, parent: Option<&str>| {
        let message = json!({ "id": uuid, "content": [{ "type": "text", "text": "x" }] });
        run.read(
            json!({ "type": "assistant", "uuid": uuid, "parent_tool_use_id": parent, "message": message }),
        );
    };
    says("a", None);
    says("b", None);
    says("inner", Some("call"));
    let reached = |events: &[ProviderEvent]| {
        events.iter().find_map(|it| match it {
            ProviderEvent::Reached { at } => Some(at.clone()),
            _ => None,
        })
    };
    let ended = run.result(json!({}));
    assert_eq!(reached(&ended).as_deref(), Some("b"));
    assert!(matches!(ended.last(), Some(ProviderEvent::TurnEnded { .. })));
    // Nothing was said since.
    assert_eq!(reached(&run.result(json!({}))), None);
}

#[test]
fn a_provider_that_does_not_answer_is_asked_again_visibly() {
    let mut run = Run::new();
    let line = |attempt: u32| {
        json!({
            "type": "system", "subtype": "api_retry", "attempt": attempt, "max_retries": 10,
            "retry_delay_ms": 1200, "error_status": 529, "error": "server_error",
        })
    };
    let of = |step: Step| match &step.events[..] {
        [ProviderEvent::Item { id, kind: ItemKind::Retry(retry) }, ..] => (*id, retry.clone()),
        other => panic!("{other:?}"),
    };
    let (id, first) = of(run.read(line(1)));
    assert_eq!((first.attempt, first.most, first.wait), (1, Some(10), Some(1200)));
    assert_eq!((first.why.as_str(), first.state), ("Claude API server error.", ToolState::Running));
    let second = of(run.read(line(2)));
    assert_eq!((second.0, second.1.attempt), (id, 2), "it stays one line");
    // What Claude Code writes itself is no answer.
    let own = json!({ "id": "own", "model": "<synthetic>", "content": [] });
    assert!(run.read(json!({ "type": "assistant", "message": own })).events.is_empty());
    let start = json!({ "type": "message_start", "message": { "id": "m", "model": "claude", "usage": {} } });
    let answered = of(run.read(json!({ "type": "stream_event", "event": start })));
    assert_eq!((answered.0, answered.1.state), (id, ToolState::Done));
}

#[test]
fn after_a_long_rest_it_asks_whether_to_sum_up() {
    let ask = |run: &mut Run| {
        let payload = json!({ "sessionAgeMinutes": 65.4, "estimatedTokens": 412_345 });
        let request =
            json!({ "subtype": "request_user_dialog", "dialog_kind": "resume_return", "payload": payload });
        let step = run.read(json!({ "type": "control_request", "request_id": "d1", "request": request }));
        let Some(ProviderEvent::RequestOpened { kind: RequestKind::Question { questions }, .. }) =
            step.events.into_iter().next()
        else {
            panic!("it asks")
        };
        questions
    };
    let boundary = |run: &mut Run| {
        let events = run.read(json!({ "type": "system", "subtype": "compact_boundary" })).events;
        let Some(ProviderEvent::Item { kind: ItemKind::Notice { text }, .. }) = events.into_iter().next()
        else {
            panic!("it says so")
        };
        text
    };
    let mut run = Run::new();
    let question = &ask(&mut run)[0];
    assert_eq!(
        question.text,
        "This session is 1h 5m old and uses 412,345 tokens. Compact it before continuing?"
    );
    let choices = vec![vec![question.options[0].label.clone()]];
    let line = run.0.answer("d1", &Answer::Choices { choices }).unwrap();
    assert!(line.contains(r#""result":"compact""#) && line.contains(r#""behavior":"completed""#), "{line}");
    assert_eq!(crucible_proto::compacted_in(&boundary(&mut run)), Some(Some("1h 5m")));
    assert_eq!(crucible_proto::compacted_in(&boundary(&mut run)), Some(None));

    let question = &ask(&mut run)[0];
    let choices = vec![vec![question.options[1].label.clone()]];
    let line = run.0.answer("d1", &Answer::Choices { choices }).unwrap();
    assert!(line.contains(r#""result":"continue""#), "{line}");
    ask(&mut run);
    let line = run.0.answer("d1", &Answer::Deny { reason: String::new() }).unwrap();
    assert!(line.contains(r#""behavior":"cancelled""#), "{line}");
}

#[test]
fn only_who_wants_to_be_asked_is() {
    assert!(protocol::begin("a", true).contains("resume_return"));
    assert!(!protocol::begin("a", false).contains("supportedDialogKinds"));
}

/// What Claude Code 2.1.358 writes about a limit and a subagent in the background.
struct Refusals(Time);

impl Refusals {
    const SAID: &str = "You've hit your 5-hour limit · resets 9:20pm (Europe/Berlin)";

    fn status(&self, status: &str) -> Value {
        let info = json!({ "status": status, "resetsAt": self.0 / 1000, "rateLimitType": "five_hour" });
        json!({ "type": "rate_limit_event", "rate_limit_info": info })
    }

    fn halted(task: &str) -> Value {
        let summary = format!("Agent terminated early due to an API error: {}", Self::SAID);
        json!({
            "type": "system", "subtype": "task_notification", "task_id": task, "tool_use_id": "c",
            "status": "failed", "summary": summary, "failure": { "message": Self::SAID },
        })
    }

    fn started(task: &str) -> Value {
        json!({ "type": "system", "subtype": "task_started", "task_id": task, "tool_use_id": "c" })
    }

    fn own() -> Value {
        let content = json!([{ "type": "text", "text": Self::SAID }]);
        let message = json!({ "id": "s", "model": "<synthetic>", "content": content });
        json!({ "type": "assistant", "error": "rate_limit", "message": message, "parent_tool_use_id": null })
    }

    /// Whether these end with a turn that this limit stopped.
    fn stop(&self, events: &[ProviderEvent]) -> bool {
        let [.., ProviderEvent::OwnTurn { turn }, ProviderEvent::OwnTurnEnded { turn: ended, how, usage }] =
            events
        else {
            return false;
        };
        let limits = &usage.as_ref().unwrap().limits;
        assert!(turn == ended && limits.len() == 1, "{events:?}");
        assert!(limits[0].reached && limits[0].resets == Some(self.0), "{limits:?}");
        assert_eq!(*how, Ended::Failed(Self::SAID.into()));
        true
    }
}

#[test]
fn subagents_that_a_limit_stops_after_the_turn_stop_the_thread_once() {
    let limit = Refusals((crucible_agent::now() / 1000 + 3600) * 1000);
    let mut run = Run::new();
    run.result(json!({}));
    run.read(limit.status("rejected"));
    assert!(limit.stop(&run.read(Refusals::halted("a1")).events));
    assert_eq!(run.read(Refusals::halted("a2")).events, []);
    // Claude Code tries it itself for the next one, and is refused.
    assert_eq!(run.read(Refusals::own()).events, []);
    assert_eq!(run.result(json!({ "is_error": true })), []);

    // As long as they wait, the end of a turn does not mean that all is done.
    run.0.send("m2", &"how is it going?".into());
    run.read(limit.status("allowed"));
    assert!(limit.stop(&run.result(json!({}))));
    // Sent on, they no longer wait.
    run.0.send("m3", &"go on".into());
    run.read(Refusals::started("a1"));
    run.read(Refusals::started("a2"));
    ended(&run.result(json!({})));
}

#[test]
fn a_subagent_that_a_limit_stops_during_the_turn_stops_the_thread_at_its_end() {
    let limit = Refusals((crucible_agent::now() / 1000 + 3600) * 1000);
    let mut run = Run::new();
    run.read(limit.status("rejected"));
    assert_eq!(run.read(Refusals::halted("a1")).events, []);
    assert!(limit.stop(&run.result(json!({}))));

    // If the limit stops the turn too, that says it all.
    run.0.send("m2", &"go on".into());
    run.read(Refusals::halted("a1"));
    ended(&run.result(json!({ "is_error": true, "result": Refusals::SAID })));
    assert_eq!(run.read(Refusals::halted("a2")).events, []);
}

#[test]
fn only_a_limit_that_still_counts_stops_a_thread_without_a_turn() {
    let over = Refusals((crucible_agent::now() / 1000 - 60) * 1000);
    let mut run = Run::new();
    run.result(json!({}));
    assert_eq!(run.read(Refusals::halted("a1")).events, []);
    run.read(over.status("rejected"));
    assert_eq!(run.read(Refusals::halted("a1")).events, []);

    // Another reason to fail is for Claude to look at.
    let limit = Refusals((crucible_agent::now() / 1000 + 3600) * 1000);
    run.read(limit.status("rejected"));
    let mut other = Refusals::halted("a1");
    other["failure"]["message"] = "The agent crashed".into();
    assert_eq!(run.read(other).events, []);
    // Claude wanted to go on by itself after a command.
    assert!(limit.stop(&run.read(Refusals::own()).events));
}
