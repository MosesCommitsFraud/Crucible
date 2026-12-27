#![allow(clippy::unwrap_used)]

use crucible_proto::{Extras, Mode, Skill, SkillSource, Tool, ToolState};

use super::*;
use crucible_proto::ServerState;

fn spec() -> SessionSpec {
    SessionSpec {
        thread: "t".into(),
        workdir: "/work".into(),
        from: None,
        native: None,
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
    }
}

fn read(codex: &mut Translator, line: Value) -> Step {
    codex.read(&line.to_string())
}

/// What was asked of Codex: the method and its parameters.
fn asked(line: &str) -> (String, Value) {
    let line: Value = serde_json::from_str(line).unwrap();
    (text(&line["method"]).to_owned(), line["params"].clone())
}

fn note(codex: &mut Translator, method: &str, mut params: Value) -> Vec<ProviderEvent> {
    params["threadId"] = "t".into();
    let step = read(codex, json!({ "method": method, "params": params }));
    assert!(step.replies.is_empty());
    step.events
}

fn thread(codex: &mut Translator) -> Step {
    read(codex, json!({ "id": THREAD, "result": { "thread": { "id": "t" } } }))
}

/// A session with the running turn `u1`.
fn working() -> Translator {
    let mut codex = Translator::new(spec());
    thread(&mut codex);
    codex.send("go".into());
    assert_eq!(
        note(&mut codex, "turn/started", json!({ "turn": { "id": "u1" } })),
        [ProviderEvent::Working, ProviderEvent::Reached { at: "u1".into() }]
    );
    codex
}

fn complete(codex: &mut Translator, turn: &str, status: &str) -> Step {
    let turn = json!({ "id": turn, "status": status, "error": { "message": "no luck" } });
    read(codex, json!({ "method": "turn/completed", "params": { "threadId": "t", "turn": turn } }))
}

fn how(step: &Step) -> Option<&Ended> {
    step.events.iter().find_map(|it| match it {
        ProviderEvent::TurnEnded { how, .. } => Some(how),
        _ => None,
    })
}

fn tool(event: &ProviderEvent) -> &Tool {
    match event {
        ProviderEvent::Item { kind: ItemKind::Tool(tool), .. } => tool,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_message_waits_for_the_thread() {
    let extras: Extras = [(Extra::Speed, "priority".to_owned())].into();
    let mut codex = Translator::new(SessionSpec { effort: Some("high".into()), extras, ..spec() });
    let start = codex.start();
    assert_eq!((start.len(), asked(&start[6]).1["serviceTier"].as_str()), (7, Some("priority")));
    assert!(codex.send("hello".into()).is_empty());
    let step = thread(&mut codex);
    assert_eq!(step.events, [ProviderEvent::Session { native: "t".into() }]);
    let (method, params) = asked(&step.replies[0]);
    assert_eq!(method, "turn/start");
    assert_eq!(params["input"][0]["text"], "hello");
    assert_eq!((&params["effort"], &params["serviceTier"]), (&json!("high"), &json!("priority")));
    assert!(params.get("additionalContext").is_none());
}

#[test]
fn it_is_told_where_it_runs_beside_the_message() {
    let mut codex = Translator::new(SessionSpec { note: "In Crucible.".into(), ..spec() });
    let start = codex.start();
    // The user may have instructions of their own for Codex, which these would replace.
    assert!(asked(start.last().unwrap()).1.get("developerInstructions").is_none());
    codex.send("hello".into());
    let (_, params) = asked(&thread(&mut codex).replies[0]);
    let told = json!({ "crucible": { "kind": "application", "value": "In Crucible." } });
    assert_eq!(params["additionalContext"], told);
}

#[test]
fn a_thread_continues_with_the_rights_of_its_mode() {
    let start = |mode, native: Option<&str>| {
        let spec = SessionSpec { mode, native: native.map(str::to_owned), ..spec() };
        asked(Translator::new(spec).start().last().unwrap())
    };
    let (method, params) = start(Mode::Full, Some("before"));
    assert_eq!((method.as_str(), &params["threadId"]), ("thread/resume", &json!("before")));
    assert_eq!(params["sandbox"], "danger-full-access");
    // A server may still ask the user something.
    assert_eq!(params["approvalPolicy"]["granular"]["mcp_elicitations"], true);
    assert_eq!(params["approvalPolicy"]["granular"]["sandbox_approval"], false);
    let (method, params) = start(Mode::ReadOnly, None);
    assert_eq!(method, "thread/start");
    // Nothing to ask for: it stays in the sandbox.
    assert_eq!((&params["sandbox"], &params["approvalPolicy"]), (&json!("read-only"), &json!("never")));
}

#[test]
fn text_and_thoughts_stream_into_one_item_each() {
    let mut codex = working();
    let reasoning =
        |summary: Value| json!({ "item": { "id": "r", "type": "reasoning", "summary": summary } });
    assert!(note(&mut codex, "item/started", reasoning(json!([]))).is_empty());
    let delta = |text: &str| json!({ "itemId": "r", "delta": text });
    let first = note(&mut codex, "item/reasoning/summaryTextDelta", delta("Look"));
    let ProviderEvent::Item { id: thought, kind: ItemKind::Thinking { done: false, .. } } = &first[0] else {
        panic!("{first:?}")
    };
    let more = note(&mut codex, "item/reasoning/summaryTextDelta", delta(" around"));
    assert_eq!(more, [ProviderEvent::Append { id: *thought, text: " around".into() }]);
    let last = note(&mut codex, "item/completed", reasoning(json!(["Look around"])));
    let kind = ItemKind::Thinking { text: "Look around".into(), done: true };
    assert_eq!(last, [ProviderEvent::Item { id: *thought, kind }]);

    let message = |text: &str| json!({ "item": { "id": "m", "type": "agentMessage", "text": text } });
    let started = note(&mut codex, "item/started", message(""));
    let ProviderEvent::Item { id, .. } = &started[0] else { panic!("{started:?}") };
    let delta = note(&mut codex, "item/agentMessage/delta", json!({ "itemId": "m", "delta": "Hi" }));
    assert_eq!(delta, [ProviderEvent::Append { id: *id, text: "Hi".into() }]);
}

#[test]
fn commands_say_what_they_do() {
    let mut codex = working();
    let mut command = |command: &str, actions: Value, status: &str| {
        let item = json!({ "id": command, "type": "commandExecution", "command": command,
            "commandActions": actions, "status": status, "aggregatedOutput": "out\n" });
        tool(&note(&mut codex, "item/completed", json!({ "item": item }))[0]).clone()
    };
    let test = command("/bin/zsh -lc 'cargo test'", json!([{ "type": "unknown" }]), "failed");
    assert_eq!((test.class, test.title.as_str()), (ToolClass::Command, "cargo test"));
    assert_eq!((test.state, test.output.as_str()), (ToolState::Failed, "out"));
    let read = command("cat a.rs", json!([{ "type": "read", "path": "/work/src/a.rs" }]), "completed");
    assert_eq!((read.class, read.title.as_str()), (ToolClass::Read, "src/a.rs"));
    let search = json!([{ "type": "search", "query": "fn main", "path": "src" }]);
    let search = command("rg 'fn main' src", search, "completed");
    assert_eq!((search.class, search.title.as_str()), (ToolClass::Search, "fn main in src"));
    let refused = command("rm -r x", json!([]), "declined");
    assert_eq!((refused.state, refused.title.as_str()), (ToolState::Cancelled, "rm -r x"));
}

#[test]
fn images_of_tools_are_known() {
    let mut codex = working();
    let content = json!([{ "type": "text", "text": "Taken" }, { "type": "image", "data": "AQI=", "mimeType": "image/png" }]);
    let item = json!({ "id": "m", "type": "mcpToolCall", "server": "page", "tool": "picture", "status": "completed",
        "result": { "content": content } });
    let events = note(&mut codex, "item/completed", json!({ "item": item }));
    let all = vec![crucible_proto::Blob(vec![1, 2])];
    assert_eq!(events[0], ProviderEvent::Pictures { call: "m".into(), all });
    assert_eq!(tool(&events[1]).output, "Taken");

    let item = json!({ "id": "v", "type": "imageView", "path": "/work/shots/a.png", "status": "completed" });
    let events = note(&mut codex, "item/completed", json!({ "item": item }));
    let [image] = &tool(&events[0]).images[..] else { panic!("{events:?}") };
    assert_eq!((image.name.as_str(), image.path.as_str()), ("a.png", "/work/shots/a.png"));
}

#[test]
fn every_changed_file_has_its_own_diff() {
    let mut codex = working();
    let changes = json!([
        { "path": "/work/a.rs", "kind": { "type": "update" }, "diff": "@@ -1 +1 @@\n-old\n+new\n" },
        { "path": "/work/b.rs", "kind": { "type": "add" }, "diff": "one\ntwo\n" },
    ]);
    let item =
        json!({ "item": { "id": "f", "type": "fileChange", "status": "inProgress", "changes": changes } });
    let started = note(&mut codex, "item/started", item.clone());
    assert_eq!(tool(&started[0]).diff.as_deref(), Some("--- a.rs\n+++ a.rs\n@@ -1 +1 @@\n-old\n+new\n"));
    assert_eq!(
        tool(&started[1]).diff.as_deref(),
        Some("--- /dev/null\n+++ b.rs\n@@ -0,0 +1,2 @@\n+one\n+two\n")
    );
    // The same entries when they are done.
    assert_eq!(note(&mut codex, "item/completed", item), started);

    let params = json!({ "threadId": "t", "itemId": "f" });
    let request = json!({ "id": 5, "method": "item/fileChange/requestApproval", "params": params });
    let step = read(&mut codex, request.clone());
    let ProviderEvent::RequestOpened { native, kind: RequestKind::Permission { title, .. }, .. } =
        &step.events[0]
    else {
        panic!("{step:?}")
    };
    assert_eq!(title, "a.rs, b.rs");
    let answer: Value = serde_json::from_str(&codex.answer(native, &Answer::Allow)[0]).unwrap();
    assert_eq!(answer, json!({ "id": 5, "result": { "decision": "accept" } }));
    let native = native.clone();
    read(&mut codex, request);
    let answer: Value = serde_json::from_str(&codex.answer(&native, &Answer::AllowSession)[0]).unwrap();
    assert_eq!(answer["result"]["decision"], "acceptForSession");
}

#[test]
fn questions_are_answered_by_their_ids() {
    let mut codex = working();
    let option = json!({ "label": "Red", "description": "warm" });
    let question = json!({ "id": "q1", "header": "Colour", "question": "Which?", "options": [option] });
    let params = json!({ "threadId": "t", "questions": [question] });
    let request = json!({ "id": "x", "method": "item/tool/requestUserInput", "params": params });
    let step = read(&mut codex, request);
    let ProviderEvent::RequestOpened { native, kind: RequestKind::Question { questions }, .. } =
        &step.events[0]
    else {
        panic!("{step:?}")
    };
    assert_eq!(questions[0].options[0].label, "Red");
    let lines = codex.answer(native, &Answer::Choices { choices: vec![vec!["Red".into()]] });
    let answer: Value = serde_json::from_str(&lines[0]).unwrap();
    assert_eq!(answer, json!({ "id": "x", "result": { "answers": { "q1": { "answers": ["Red"] } } } }));
    assert!(codex.answer(native, &Answer::Allow).is_empty());
    // Already answered, so there is nothing to withdraw.
    assert!(note(&mut codex, "serverRequest/resolved", json!({ "requestId": "x" })).is_empty());
}

#[test]
fn an_mcp_server_asks_through_codex() {
    let leave = json!({ "threadId": "t", "serverName": "computer", "mode": "form", "message": "Use Safari?",
        "_meta": { "app_name": "Safari", "persist": ["session"] },
        "requestedSchema": { "type": "object", "properties": {} } });
    let ask =
        |params: &Value| json!({ "id": 4, "method": "mcpServer/elicitation/request", "params": params });
    let said = |line: &str| serde_json::from_str::<Value>(line).unwrap()["result"].clone();

    let mut codex = working();
    let step = read(&mut codex, ask(&leave));
    let [ProviderEvent::RequestOpened { kind: RequestKind::Permission { tool, title, lasting, .. }, .. }] =
        &step.events[..]
    else {
        panic!("{step:?}")
    };
    assert_eq!((tool.as_str(), title.as_str(), *lasting), ("Safari", "Use Safari?", true));
    let answer = said(&codex.answer("4", &Answer::AllowSession)[0]);
    assert_eq!(answer, json!({ "action": "accept", "content": {}, "_meta": { "persist": "session" } }));

    // Codex would remember a no.
    read(&mut codex, ask(&leave));
    codex.interrupt();
    let lines = codex.answer("4", &Answer::Deny { reason: String::new() });
    assert_eq!(said(&lines[0]), json!({ "action": "cancel" }));

    let mut page = leave.clone();
    page["mode"] = "url".into();
    let step = read(&mut working(), ask(&page));
    assert!(step.events.is_empty() && said(&step.replies[0])["action"] == "cancel");

    // All rights include this one, but not the answers to a form.
    let mut codex = working();
    codex.spec.mode = Mode::Full;
    let step = read(&mut codex, ask(&leave));
    assert!(step.events.is_empty() && said(&step.replies[0])["action"] == "accept");
    let mut form = leave;
    form["requestedSchema"]["properties"] = json!({ "name": { "type": "string" } });
    let step = read(&mut codex, ask(&form));
    assert!(matches!(
        &step.events[..],
        [ProviderEvent::RequestOpened { kind: RequestKind::Question { .. }, .. }]
    ));
}

#[test]
fn only_crucibles_own_tools_can_be_allowed_for_good() {
    let ask = |server: &str, tool: &str| {
        json!({ "id": 4, "method": "mcpServer/elicitation/request", "params": {
            "threadId": "t", "serverName": server, "mode": "form", "message": "Allow it?",
            "_meta": { "codex_approval_kind": "mcp_tool_call", "tool_name": tool, "persist": ["session", "always"] },
            "requestedSchema": { "type": "object", "properties": {} } } })
    };
    let offered = |own: bool, line: Value| {
        let mut codex = working();
        codex.spec.crucible =
            own.then(|| Crucible { program: "it".into(), data: "/data".into(), token: "t".into() });
        let step = read(&mut codex, line);
        let [ProviderEvent::RequestOpened { kind: RequestKind::Permission { always, .. }, .. }] =
            &step.events[..]
        else {
            panic!("{step:?}")
        };
        always.clone()
    };
    assert_eq!(offered(true, ask("crucible", "start_thread")).as_deref(), Some("start_thread"));
    assert_eq!(offered(true, ask("computer", "start_thread")), None);
    assert_eq!(offered(true, ask("crucible", "start thread")), None);
    assert_eq!(offered(false, ask("crucible", "start_thread")), None);
}

#[test]
fn a_refusal_passes_its_reason_on() {
    let mut codex = working();
    let params = json!({ "threadId": "t", "command": "rm -r x" });
    let request = json!({ "id": 7, "method": "item/commandExecution/requestApproval", "params": params });
    read(&mut codex, request);
    let lines = codex.answer("7", &Answer::Deny { reason: "Keep it".into() });
    assert!(lines[0].contains("decline"));
    let (method, params) = asked(&lines[1]);
    assert_eq!((method.as_str(), &params["input"][0]["text"]), ("turn/steer", &json!("Keep it")));
}

#[test]
fn unknown_requests_get_an_error() {
    let step = read(&mut working(), json!({ "id": 9, "method": "new/thing", "params": {} }));
    assert!(step.events.is_empty() && step.replies[0].contains("-32601"));
}

#[test]
fn a_turn_ends_as_finished_failed_or_stopped() {
    let usage = |input, cached, output, total| {
        let last = json!({ "inputTokens": input, "cachedInputTokens": cached, "outputTokens": output, "reasoningOutputTokens": output / 2, "totalTokens": input + output });
        json!({ "tokenUsage": { "last": last, "total": { "totalTokens": total }, "modelContextWindow": 1000 } })
    };
    let mut codex = working();
    note(&mut codex, "thread/tokenUsage/updated", usage(100, 80, 5, 105));
    note(&mut codex, "thread/tokenUsage/updated", usage(100, 80, 5, 105));
    note(&mut codex, "thread/tokenUsage/updated", usage(50, 0, 1, 156));
    let context = Some(Context { used: 51, size: Some(1000), compacts: None });
    let usage = Usage { input: 70, output: 6, thinking: 2, cache_read: 80, context, ..Usage::default() };
    let ended = ProviderEvent::TurnEnded { how: Ended::Finished, usage: Some(usage) };
    assert_eq!(complete(&mut codex, "u1", "completed").events, [ended]);
    assert_eq!(how(&complete(&mut working(), "u1", "failed")), Some(&Ended::Failed("no luck".into())));
    assert_eq!(how(&complete(&mut working(), "u1", "interrupted")), Some(&Ended::Stopped));
}

#[test]
fn a_stop_reaches_a_turn_that_has_no_name_yet() {
    let mut codex = Translator::new(spec());
    thread(&mut codex);
    let start: Value = serde_json::from_str(&codex.send("go".into())[0]).unwrap();
    assert!(codex.interrupt().is_empty());
    let step = read(&mut codex, json!({ "id": start["id"], "result": { "turn": { "id": "u1" } } }));
    let (method, params) = asked(&step.replies[0]);
    assert_eq!((method.as_str(), &params["turnId"]), ("turn/interrupt", &json!("u1")));

    let mut codex = Translator::new(spec());
    codex.send("go".into());
    codex.interrupt();
    let step = thread(&mut codex);
    assert!(step.replies.is_empty());
    assert_eq!(how(&step), Some(&Ended::Stopped));
}

#[test]
fn a_steering_message_that_comes_too_late_is_not_lost() {
    let mut codex = working();
    let steer: Value = serde_json::from_str(&codex.steer("and this".into())[0]).unwrap();
    assert_eq!(how(&complete(&mut codex, "u1", "completed")), None);
    let step = read(&mut codex, json!({ "id": steer["id"], "error": { "message": "no active turn" } }));
    assert_eq!(how(&step), None);
    let (method, params) = asked(&step.replies[0]);
    assert_eq!((method.as_str(), &params["input"][0]["text"]), ("turn/start", &json!("and this")));
    note(&mut codex, "turn/started", json!({ "turn": { "id": "u2" } }));
    assert_eq!(how(&complete(&mut codex, "u2", "completed")), Some(&Ended::Finished));
}

#[test]
fn what_other_threads_do_stays_out_of_this_one() {
    let mut codex = working();
    let params = json!({ "threadId": "other", "turn": { "id": "u1", "status": "completed" } });
    assert_eq!(read(&mut codex, json!({ "method": "turn/completed", "params": params })), Step::default());
    assert_eq!(codex.read("not json"), Step::default());
}

#[test]
fn a_thread_that_does_not_open_ends_the_session() {
    let mut codex = Translator::new(spec());
    let step = read(&mut codex, json!({ "id": THREAD, "error": { "message": "no rollout found" } }));
    assert_eq!(step.fatal.as_deref(), Some("no rollout found"));
    assert!(!step.lost, "there was none to continue");

    let lost = |said: &str| {
        let mut codex = Translator::new(SessionSpec { native: Some("t1".into()), ..spec() });
        read(&mut codex, json!({ "id": THREAD, "error": { "message": said } })).lost
    };
    assert!(lost("no rollout found for thread id t1"));
    assert!(!lost("thread t1 already has an active writer") && !lost("not signed in"));
}

#[test]
fn the_shell_around_a_command_is_left_out() {
    assert_eq!(items::shell(r"/bin/bash -lc 'echo '\''hi'\'''"), "echo 'hi'");
    assert_eq!(items::shell("bash -lc ls"), "ls");
    assert_eq!(items::shell("python -m x -c y"), "python -m x -c y");
}

#[test]
fn commands_and_agents_that_outlive_their_turn_are_background_work() {
    let mut codex = working();
    let command = json!({ "item": { "type": "commandExecution", "id": "c1", "command": "npm run dev" } });
    note(&mut codex, "item/started", command.clone());
    complete(&mut codex, "u1", "completed");
    assert!(codex.busy());
    note(&mut codex, "item/completed", command);
    assert!(!codex.busy());

    let params = json!({ "threadId": "other", "turn": { "id": "o1", "status": "completed" } });
    read(&mut codex, json!({ "method": "turn/started", "params": params }));
    assert!(codex.busy());
    read(&mut codex, json!({ "method": "turn/completed", "params": params }));
    assert!(!codex.busy());
}

#[test]
fn an_agent_goes_on_after_the_turn_that_began_it() {
    let mut codex = working();
    let of_agent = |codex: &mut Translator, method: &str, mut params: Value| {
        params["threadId"] = "other".into();
        read(codex, json!({ "method": method, "params": params })).events
    };
    let turn = |id: &str| json!({ "turn": { "id": id } });
    let spawn = json!({ "type": "collabAgentToolCall", "tool": "spawnAgent", "id": "s1", "status": "completed",
        "prompt": "Look for it.\nCarefully.", "receiverThreadIds": ["other"] });
    note(&mut codex, "item/completed", json!({ "item": spawn }));
    assert_eq!(of_agent(&mut codex, "turn/started", turn("o1")), []);
    let command = |status: &str| json!({ "item": { "type": "commandExecution", "id": "c1", "command": "ls", "status": status } });
    let begun = of_agent(&mut codex, "item/started", command("inProgress"));
    let ProviderEvent::Item { id, .. } = begun[0] else { panic!("{begun:?}") };

    let step = complete(&mut codex, "u1", "completed");
    let [ProviderEvent::Background(beyond), ProviderEvent::TurnEnded { .. }] = &step.events[..] else {
        panic!("{step:?}")
    };
    let task = &beyond[0];
    assert_eq!(
        (task.id.as_str(), task.call.as_deref(), task.title.as_str()),
        ("other", Some("s1"), "Look for it.")
    );
    let ended = of_agent(&mut codex, "item/completed", command("failed"));
    assert!(matches!(ended[0], ProviderEvent::Item { id: it, .. } if it == id), "{ended:?}");
    assert_eq!(tool(&ended[0]).state, ToolState::Failed);

    // What it asks is answered, also now.
    let params = json!({ "threadId": "other", "command": "rm a" });
    let request = json!({ "id": 7, "method": "item/commandExecution/requestApproval", "params": params });
    let [ProviderEvent::RequestOpened { id: opened, .. }] = read(&mut codex, request).events[..] else {
        panic!("nobody is asked")
    };
    let resolved = of_agent(&mut codex, "serverRequest/resolved", json!({ "requestId": 7 }));
    assert_eq!(resolved, [ProviderEvent::RequestClosed { id: opened }]);

    let (method, params) = asked(&codex.stop_background("other")[0]);
    assert_eq!(
        (method.as_str(), &params["threadId"], &params["turnId"]),
        ("turn/interrupt", &json!("other"), &json!("o1"))
    );
    assert_eq!(of_agent(&mut codex, "turn/completed", turn("o1")), [ProviderEvent::Background(Vec::new())]);
    assert!(!codex.busy() && codex.stop_background("other").is_empty());
    // It is given more to do while the agent that began it rests.
    let again = of_agent(&mut codex, "turn/started", turn("o2"));
    assert!(matches!(&again[..], [ProviderEvent::Background(it)] if it[0].id == "other"), "{again:?}");
}

#[test]
fn what_an_agent_of_codex_does_belongs_to_the_call_that_began_it() {
    let mut codex = working();
    let of_agent =
        |item: Value| json!({ "method": "item/completed", "params": { "threadId": "other", "item": item } });
    let said = json!({ "type": "agentMessage", "id": "m1", "text": "Nothing found." });
    assert!(read(&mut codex, of_agent(said.clone())).events.is_empty(), "nobody knows whose it is");
    let spawn = json!({ "type": "collabAgentToolCall", "tool": "spawnAgent", "id": "s1", "status": "completed",
        "prompt": "Look for it.", "receiverThreadIds": ["other"] });
    note(&mut codex, "item/completed", json!({ "item": spawn }));
    let events = read(&mut codex, of_agent(said)).events;
    let [ProviderEvent::Item { kind: ItemKind::Said { text, parent }, .. }] = &events[..] else {
        panic!("{events:?}")
    };
    assert_eq!((text.as_str(), parent.as_str()), ("Nothing found.", "s1"));
    let command = json!({ "type": "commandExecution", "id": "c1", "command": "ls", "status": "completed" });
    let events = read(&mut codex, of_agent(command)).events;
    let [ProviderEvent::Item { kind: ItemKind::Tool(tool), .. }] = &events[..] else { panic!("{events:?}") };
    assert_eq!(tool.parent.as_deref(), Some("s1"));
}

#[test]
fn the_conversation_is_summed_up_on_request() {
    let mut codex = Translator::new(spec());
    thread(&mut codex);
    let lines = codex.send(COMPACT.into());
    assert_eq!(asked(&lines[0]), ("thread/compact/start".into(), json!({ "threadId": "t" })));
    // The answer does not name the turn yet.
    assert!(read(&mut codex, json!({ "id": FIRST_ID + 1, "result": {} })).events.is_empty());
    assert_eq!(
        note(&mut codex, "turn/started", json!({ "turn": { "id": "u1" } })),
        [ProviderEvent::Working, ProviderEvent::Reached { at: "u1".into() }]
    );
    assert_eq!(how(&complete(&mut codex, "u1", "completed")), Some(&Ended::Finished));
}

#[test]
fn skills_are_reported_unless_they_are_switched_off() {
    let mut codex = Translator::new(spec());
    assert!(codex.start().iter().any(|it| asked(it).0 == "skills/list"));
    let skill =
        |name: &str, enabled: bool| json!({ "name": name, "description": "Long", "enabled": enabled });
    let mut pdf = skill("pdf:pdf", true);
    pdf["interface"] = json!({ "shortDescription": "Short" });
    pdf["scope"] = "user".into();
    let data = json!([{ "cwd": "/work", "errors": [], "skills": [pdf, skill("off", false)] }]);
    let step = read(&mut codex, json!({ "id": SKILLS, "result": { "data": data } }));
    let skill = Skill {
        name: "pdf:pdf".into(),
        detail: "Short".into(),
        text: "$pdf:pdf".into(),
        switched_off: false,
        source: Some(SkillSource::Personal),
    };
    assert_eq!(step.events, [ProviderEvent::Skills(vec![skill])]);
    assert!(read(&mut codex, json!({ "id": SKILLS, "error": { "message": "?" } })).events.is_empty());
}

#[test]
fn the_limits_of_the_subscription_come_with_the_usage_of_a_turn() {
    let mut codex = working();
    let report = |codex: &mut Translator, limits: Value| {
        let step = read(
            codex,
            json!({ "method": "account/rateLimits/updated", "params": { "rateLimits": limits } }),
        );
        assert!(step.events.is_empty() && step.replies.is_empty());
    };
    let window = |percent, minutes, resets| json!({ "usedPercent": percent, "windowDurationMins": minutes, "resetsAt": resets });
    report(
        &mut codex,
        json!({ "limitId": "codex", "primary": window(42, 300, json!(1_800_000_000)), "secondary": window(9, 10_080, json!(1_800_500_000)) }),
    );
    // A later report leaves out what did not change, and a bucket of its own is named after it.
    report(&mut codex, json!({ "primary": { "usedPercent": 100, "windowDurationMins": 300 } }));
    report(&mut codex, json!({ "limitId": "gpt-6", "primary": window(3, 1440, Value::Null) }));
    let usage = |step: &Step| match step.events.as_slice() {
        [ProviderEvent::TurnEnded { usage: Some(usage), .. }] => usage.limits.clone(),
        other => panic!("{other:?}"),
    };
    let limits = usage(&complete(&mut codex, "u1", "completed"));
    let minutes = |it: Time| Some(it * 60 * 1000);
    let limit = |window: &str, lasts, used, resets, reached| Limit {
        window: window.into(),
        lasts,
        used: Some(used),
        resets,
        warned: false,
        reached,
    };
    assert_eq!(
        limits,
        [
            limit("five_hour", minutes(300), 1.0, Some(1_800_000_000_000), true),
            limit("seven_day", minutes(10_080), 0.09, Some(1_800_500_000_000), false),
            limit("1440_minutes_gpt-6", minutes(1440), 0.03, None, false),
        ]
    );
}

#[test]
fn the_limits_are_asked_for_at_the_start_in_every_bucket() {
    let mut codex = Translator::new(spec());
    assert!(codex.start().iter().any(|it| asked(it).0 == "account/rateLimits/read"));
    let window = |percent, minutes| json!({ "usedPercent": percent, "windowDurationMins": minutes, "resetsAt": 1_800_000_000 });
    let codex_bucket =
        json!({ "limitId": "codex", "primary": window(10, 300), "secondary": window(20, 10_080) });
    let other = json!({ "limitId": "spark", "primary": window(30, 300) });
    let result = json!({ "rateLimits": codex_bucket, "rateLimitsByLimitId": { "codex": codex_bucket, "spark": other } });
    assert!(read(&mut codex, json!({ "id": protocol::LIMITS, "result": result })).events.is_empty());
    thread(&mut codex);
    codex.send("go".into());
    note(&mut codex, "turn/started", json!({ "turn": { "id": "u1" } }));
    let step = complete(&mut codex, "u1", "completed");
    let Some(ProviderEvent::TurnEnded { usage: Some(usage), .. }) = step.events.first() else {
        panic!("{step:?}")
    };
    let mut windows: Vec<_> = usage.limits.iter().map(|it| it.window.as_str()).collect();
    windows.sort_unstable();
    assert_eq!(windows, ["five_hour", "five_hour_spark", "seven_day"]);
    // Older versions do not know the request; nothing is made up then.
    let mut old = Translator::new(spec());
    read(&mut old, json!({ "id": protocol::LIMITS, "error": { "code": -32601, "message": "unknown" } }));
    assert!(old.limits.is_empty());
}

#[test]
fn the_mcp_servers_are_asked_for_and_follow_their_state() {
    let mut codex = Translator::new(spec());
    assert!(codex.start().iter().any(|it| asked(it).0 == "mcpServerStatus/list"));
    let result = json!({ "data": [
        { "name": "docs", "authStatus": "unsupported", "tools": { "search": {}, "read": {} }, "resources": [], "resourceTemplates": [] },
        { "name": "mail", "authStatus": "notLoggedIn", "tools": {}, "resources": [], "resourceTemplates": [] },
    ] });
    let step = read(&mut codex, json!({ "id": protocol::SERVERS, "result": result }));
    let [ProviderEvent::Servers(servers)] = step.events.as_slice() else { panic!("{step:?}") };
    assert_eq!(servers[0].tools, ["read", "search"]);
    assert_eq!((servers[0].state, servers[1].state), (ServerState::Ready, ServerState::SignIn));
    let failed = json!({ "method": "mcpServer/startupStatus/updated", "params": { "name": "docs", "status": "failed", "error": "no such program" } });
    let step = read(&mut codex, failed);
    let [ProviderEvent::Servers(servers)] = step.events.as_slice() else { panic!("{step:?}") };
    assert_eq!(
        (servers[0].state, servers[0].problem.as_deref()),
        (ServerState::Failed, Some("no such program"))
    );
    let unknown = json!({ "method": "mcpServer/startupStatus/updated", "params": { "name": "else", "status": "ready" } });
    assert!(read(&mut codex, unknown).events.is_empty());
}

#[test]
fn a_thread_branches_off_after_a_turn() {
    let from = Some(crucible_proto::Point { native: "before".into(), at: "u7".into() });
    let (method, params) =
        asked(Translator::new(SessionSpec { from: from.clone(), ..spec() }).start().last().unwrap());
    assert_eq!(method, "thread/fork");
    assert_eq!((&params["threadId"], &params["lastTurnId"]), (&json!("before"), &json!("u7")));
    // Once it has a thread of its own, that one goes on.
    let spec = SessionSpec { from, native: Some("own".into()), ..spec() };
    let (method, params) = asked(Translator::new(spec).start().last().unwrap());
    assert_eq!((method.as_str(), &params["threadId"]), ("thread/resume", &json!("own")));
}

fn goal(state: &str) -> Value {
    json!({ "objective": "all tests pass", "status": state, "tokensUsed": 1200, "timeUsedSeconds": 90 })
}

fn known(state: GoalState) -> Goal {
    let (tokens, seconds) = (Some(1200), Some(90));
    Goal { objective: "all tests pass".into(), state, tokens, budget: None, seconds, checks: None }
}

/// The answer to the last of these requests.
fn answered(codex: &mut Translator, lines: &[String], result: Value) -> Step {
    let line: Value = serde_json::from_str(lines.last().unwrap()).unwrap();
    read(codex, json!({ "id": line["id"], "result": result }))
}

/// A session that works toward a goal in the turn `u1`.
fn pursuing() -> Translator {
    let mut codex = Translator::new(spec());
    thread(&mut codex);
    let lines = codex.send("/goal all tests pass".into());
    assert_eq!(asked(&lines[0]).0, "thread/goal/get");
    let step = answered(&mut codex, &lines, json!({ "goal": null }));
    // It rests until our turn runs, or else Codex would begin one of its own.
    let (method, params) = asked(&step.replies[0]);
    assert_eq!((method.as_str(), &params["status"]), ("thread/goal/set", &json!("paused")));
    assert_eq!(params["objective"], "all tests pass");
    assert!(note(&mut codex, "thread/goal/updated", json!({ "goal": goal("paused") })).is_empty());
    let step = answered(&mut codex, &step.replies, json!({ "goal": goal("paused") }));
    let (method, params) = asked(&step.replies[0]);
    assert_eq!(method, "turn/start");
    assert!(text(&params["input"][0]["text"]).ends_with("Start working on it now: all tests pass"));
    let turn = json!({ "threadId": "t", "turn": { "id": "u1" } });
    let step = read(&mut codex, json!({ "method": "turn/started", "params": turn }));
    assert_eq!(step.events.last(), Some(&ProviderEvent::Goal(Some(known(GoalState::Active)))));
    assert_eq!(asked(&step.replies[0]).1["status"], "active");
    let step = answered(&mut codex, &step.replies, json!({ "goal": goal("active") }));
    assert_eq!(step, Step::default());
    codex
}

#[test]
fn the_turns_toward_a_goal_are_one_until_it_is_reached() {
    let mut codex = pursuing();
    assert_eq!(complete(&mut codex, "u1", "completed"), Step::default());
    let begun = note(&mut codex, "turn/started", json!({ "turn": { "id": "u2" } }));
    assert_eq!(begun, [ProviderEvent::Working, ProviderEvent::Reached { at: "u2".into() }]);
    let reached = note(&mut codex, "thread/goal/updated", json!({ "goal": goal("complete") }));
    assert_eq!(reached, [ProviderEvent::Goal(Some(known(GoalState::Complete)))]);
    assert_eq!(how(&complete(&mut codex, "u2", "completed")), Some(&Ended::Finished));

    // It may also end between two turns.
    let mut codex = pursuing();
    complete(&mut codex, "u1", "completed");
    let ended = note(&mut codex, "thread/goal/updated", json!({ "goal": goal("budgetLimited") }));
    assert!(matches!(ended[..], [ProviderEvent::Goal(_), ProviderEvent::TurnEnded { .. }]));
}

#[test]
fn a_stop_rests_the_goal_and_it_can_go_on_later() {
    let mut codex = pursuing();
    let lines = codex.interrupt();
    assert_eq!(asked(&lines[0]).1["status"], "paused");
    assert_eq!(asked(&lines[1]).0, "turn/interrupt");
    let paused = answered(&mut codex, &lines[..1], json!({ "goal": goal("paused") }));
    assert_eq!(paused.events, [ProviderEvent::Goal(Some(known(GoalState::Paused)))]);
    assert_eq!(how(&complete(&mut codex, "u1", "interrupted")), Some(&Ended::Stopped));

    let lines = codex.send("/goal resume".into());
    let step = answered(&mut codex, &lines, json!({ "goal": goal("paused") }));
    assert_eq!(
        asked(&step.replies[0]),
        ("turn/start".into(), json!({ "threadId": "t", "input": [], "summary": "auto" }))
    );
    let turn = json!({ "threadId": "t", "turn": { "id": "u2" } });
    let step = read(&mut codex, json!({ "method": "turn/started", "params": turn }));
    assert_eq!(asked(&step.replies[0]).1["status"], "active");

    // Between two turns there is none to stop.
    complete(&mut codex, "u2", "completed");
    let lines = codex.interrupt();
    assert_eq!(lines.len(), 1);
    let step = answered(&mut codex, &lines, json!({ "goal": goal("paused") }));
    assert_eq!(how(&step), Some(&Ended::Stopped));
}

#[test]
fn a_goal_is_shown_and_dropped_without_the_agent() {
    let mut codex = pursuing();
    let lines = codex.steer("/goal clear".into());
    let step = answered(&mut codex, &lines, json!({ "goal": goal("active") }));
    assert_eq!(asked(&step.replies[0]).0, "thread/goal/clear");
    let step = answered(&mut codex, &step.replies, json!({ "cleared": true }));
    assert_eq!(step.events, [ProviderEvent::Goal(None)]);
    assert_eq!(how(&complete(&mut codex, "u1", "completed")), Some(&Ended::Finished));

    let lines = codex.send("/goal".into());
    let step = answered(&mut codex, &lines, json!({ "goal": null }));
    let [ProviderEvent::Item { kind: ItemKind::Notice { text }, .. }, ProviderEvent::TurnEnded { .. }] =
        &step.events[..]
    else {
        panic!("{:?}", step.events)
    };
    assert_eq!(text, NO_GOAL);
    let long = codex.send(format!("/goal {}", "x".repeat(5000)).as_str().into());
    let step = answered(&mut codex, &long, json!({ "goal": null }));
    assert!(matches!(how(&step), Some(Ended::Failed(_))) && step.replies.is_empty());
}

#[test]
fn a_message_joins_the_turn_that_codex_begins_for_the_goal_of_a_former_session() {
    let former = || SessionSpec { native: Some("t".into()), goal: Some(known(GoalState::Active)), ..spec() };
    let mut codex = Translator::new(former());
    codex.send("also the docs".into());
    let step = thread(&mut codex);
    assert_eq!(asked(&step.replies[0]).0, "thread/goal/get");
    note(&mut codex, "turn/started", json!({ "turn": { "id": "u5" } }));
    let step = answered(&mut codex, &step.replies, json!({ "goal": goal("active") }));
    let (method, params) = asked(&step.replies[0]);
    assert_eq!((method.as_str(), &params["input"][0]["text"]), ("turn/steer", &json!("also the docs")));

    // One that is stopped before the thread is there is never said, and the goal rests.
    let mut codex = Translator::new(former());
    codex.send("also the docs".into());
    assert!(codex.interrupt().is_empty(), "there is no thread to name");
    let step = thread(&mut codex);
    let (method, params) = asked(&step.replies[0]);
    assert_eq!(
        (method.as_str(), &params["threadId"], step.replies.len()),
        ("thread/goal/set", &json!("t"), 1)
    );
    assert_eq!((&params["status"], how(&step)), (&json!("paused"), None));
    let step = answered(&mut codex, &step.replies, json!({ "goal": goal("paused") }));
    assert_eq!((how(&step), step.replies.len()), (Some(&Ended::Stopped), 0));

    // Without such a turn, the message begins one.
    let mut codex = Translator::new(former());
    codex.send("also the docs".into());
    let step = thread(&mut codex);
    let step = answered(&mut codex, &step.replies, json!({ "goal": goal("active") }));
    assert_eq!(asked(&step.replies[0]).0, "turn/start");
}

#[test]
fn a_turn_that_codex_begins_by_itself_is_one_of_its_own() {
    let mut codex = Translator::new(spec());
    thread(&mut codex);
    let begun = note(&mut codex, "turn/started", json!({ "turn": { "id": "u1" } }));
    let Some(ProviderEvent::OwnTurn { turn }) = begun.first() else { panic!("{begun:?}") };
    let ended = complete(&mut codex, "u1", "completed").events;
    assert!(matches!(&ended[..], [ProviderEvent::OwnTurnEnded { turn: it, .. }] if it == turn));
}

#[test]
fn a_provider_that_does_not_answer_is_asked_again_visibly() {
    let mut codex = working();
    let of = |events: Vec<ProviderEvent>| match &events[..] {
        [ProviderEvent::Item { id, kind: ItemKind::Retry(retry) }, ..] => (*id, retry.clone()),
        other => panic!("{other:?}"),
    };
    let error = |message: &str, info: Value| {
        let error =
            json!({ "message": message, "codexErrorInfo": info, "additionalDetails": "stream closed" });
        json!({ "turnId": "u1", "willRetry": true, "error": error })
    };
    let lost = json!({ "responseStreamDisconnected": { "httpStatusCode": 502 } });
    let (id, first) = of(note(&mut codex, "error", error("Reconnecting... 2/5", lost)));
    assert_eq!((first.attempt, first.most, first.limited), (2, Some(5), false));
    assert_eq!(first.why, "stream closed");
    let limited = json!({ "responseTooManyFailedAttempts": { "httpStatusCode": 429 } });
    let second = of(note(&mut codex, "error", error("Waiting for the network", limited)));
    assert_eq!((second.0, second.1.attempt, second.1.most, second.1.limited), (id, 3, None, true));
    let thinks = json!({ "itemId": "r", "delta": "so" });
    let answered = of(note(&mut codex, "item/reasoning/textDelta", thinks));
    assert_eq!((answered.0, answered.1.state), (id, ToolState::Done));
}
