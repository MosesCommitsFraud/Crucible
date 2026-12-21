#![allow(clippy::unwrap_used)]

use crucible_agent::prompt::Image;
use crucible_proto::Blob;

use super::*;

const AGENT: Agent = Agent { name: "OpenCode", read_only: "crucible-read-only" };

fn spec() -> SessionSpec {
    SessionSpec {
        thread: "t".into(),
        workdir: "/work".into(),
        from: None,
        native: None,
        model: None,
        effort: None,
        mode: Mode::Supervised,
        off: Vec::new(),
        crucible: None,
        servers: Vec::new(),
    }
}

fn read(agent: &mut Translator, line: Value) -> Step {
    agent.read(&line.to_string())
}

fn parsed(line: &str) -> Value {
    serde_json::from_str(line).unwrap()
}

/// The answer to `initialize` of a version that can do everything.
fn hello(agent: &mut Translator) -> Step {
    let abilities = json!({
        "loadSession": true,
        "sessionCapabilities": { "resume": {} },
        "promptCapabilities": { "image": true },
    });
    read(agent, json!({ "id": INITIALIZE, "result": { "agentCapabilities": abilities } }))
}

fn session(agent: &mut Translator) -> Step {
    let select = |category: &str, now: &str, options: Value| json!({ "id": category, "category": category, "currentValue": now, "options": options });
    let models = json!([{ "value": "a/one", "name": "One" }, { "value": "a/two", "name": "Two" }]);
    let modes = json!([{ "value": "build" }, { "value": AGENT.read_only }]);
    let options = [select("model", "a/one", models), select("mode", "build", modes)];
    read(agent, json!({ "id": SESSION, "result": { "sessionId": "s", "configOptions": options } }))
}

/// A session that answers a prompt, and the id of that prompt.
fn working() -> (Translator, Value) {
    let mut agent = Translator::new(AGENT, spec());
    hello(&mut agent);
    session(&mut agent);
    let prompt = parsed(&agent.send("go".into())[0]);
    assert_eq!(prompt["method"], "session/prompt");
    (agent, prompt["id"].clone())
}

fn update(agent: &mut Translator, update: Value) -> Vec<ProviderEvent> {
    let params = json!({ "sessionId": "s", "update": update });
    read(agent, json!({ "method": "session/update", "params": params })).events
}

fn chunk(agent: &mut Translator, kind: &str, text: &str) -> Vec<ProviderEvent> {
    update(agent, json!({ "sessionUpdate": kind, "content": { "type": "text", "text": text } }))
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
fn a_message_waits_for_the_session_and_its_settings() {
    let spec = SessionSpec { model: Some("a/two".into()), mode: Mode::ReadOnly, ..spec() };
    let mut agent = Translator::new(AGENT, spec);
    assert_eq!(agent.start().len(), 1);
    assert!(agent.send("hello".into()).is_empty());
    assert_eq!(parsed(&hello(&mut agent).replies[0])["method"], "session/new");
    let step = session(&mut agent);
    assert_eq!(step.models.unwrap().len(), 2);
    assert!(step.events.is_empty());
    let settings: Vec<Value> = step.replies.iter().map(|it| parsed(it)).collect();
    let wanted: Vec<_> = settings.iter().map(|it| it["params"]["value"].as_str().unwrap()).collect();
    assert_eq!(wanted, ["a/two", AGENT.read_only]);
    let confirm = |agent: &mut Translator, index: usize| {
        read(agent, json!({ "id": settings[index]["id"], "result": {} }))
    };
    assert_eq!(confirm(&mut agent, 0), Step::default());
    let step = confirm(&mut agent, 1);
    assert_eq!(step.events, [ProviderEvent::Session { native: "s".into() }]);
    assert_eq!(parsed(&step.replies[0])["params"]["prompt"][0]["text"], "hello");
}

#[test]
fn nothing_starts_with_more_rights_than_chosen() {
    let mut agent = Translator::new(AGENT, SessionSpec { mode: Mode::ReadOnly, ..spec() });
    agent.send("hello".into());
    hello(&mut agent);
    let step = read(&mut agent, json!({ "id": SESSION, "result": { "sessionId": "s" } }));
    assert!(step.fatal.is_some() && step.replies.is_empty());

    let mut agent = Translator::new(AGENT, SessionSpec { mode: Mode::ReadOnly, ..spec() });
    agent.send("hello".into());
    hello(&mut agent);
    let setting = parsed(&session(&mut agent).replies[0]);
    let step = read(&mut agent, json!({ "id": setting["id"], "error": { "message": "unknown mode" } }));
    assert_eq!(step.fatal.as_deref(), Some("unknown mode"));
    assert!(step.replies.is_empty());
}

#[test]
fn a_session_continues_the_way_the_version_offers() {
    let before = || Translator::new(AGENT, SessionSpec { native: Some("old".into()), ..spec() });
    let resume = parsed(&hello(&mut before()).replies[0]);
    assert_eq!(
        (&resume["method"], &resume["params"]["sessionId"]),
        (&json!("session/resume"), &json!("old"))
    );
    let answer = |abilities: Value| json!({ "id": INITIALIZE, "result": { "agentCapabilities": abilities } });
    let step = read(&mut before(), answer(json!({ "loadSession": true })));
    assert_eq!(parsed(&step.replies[0])["method"], "session/load");
    assert!(read(&mut before(), answer(json!({}))).fatal.is_some());
}

#[test]
fn text_and_thoughts_become_separate_items() {
    let (mut agent, _) = working();
    let first = chunk(&mut agent, "agent_thought_chunk", "Look");
    assert_eq!(first[0], ProviderEvent::Working);
    let ProviderEvent::Item { id, kind: ItemKind::Thinking { done: false, .. } } = &first[1] else {
        panic!("{first:?}")
    };
    let more = chunk(&mut agent, "agent_thought_chunk", " here");
    assert_eq!(more, [ProviderEvent::Append { id: *id, text: " here".into() }]);
    let answer = chunk(&mut agent, "agent_message_chunk", "Hi");
    let thought = ItemKind::Thinking { text: "Look here".into(), done: true };
    assert_eq!(answer[0], ProviderEvent::Item { id: *id, kind: thought });
    assert!(matches!(&answer[1], ProviderEvent::Item { kind: ItemKind::Text { text }, .. } if text == "Hi"));
}

#[test]
fn a_call_stays_one_entry_until_it_is_done() {
    let (mut agent, _) = working();
    let start = json!({ "sessionUpdate": "tool_call", "toolCallId": "c", "title": "bash", "kind": "execute",
        "status": "pending", "rawInput": {} });
    let started = update(&mut agent, start);
    assert_eq!((tool(&started[1]).name.as_str(), tool(&started[1]).class), ("bash", ToolClass::Command));
    let content = json!([{ "type": "content", "content": { "type": "text", "text": "ok\n" } }]);
    let done = json!({ "sessionUpdate": "tool_call_update", "toolCallId": "c", "status": "completed",
        "title": "Runs the tests", "rawInput": { "command": "cargo test" }, "content": content });
    let ended = update(&mut agent, done.clone());
    let ended = tool(&ended[0]);
    assert_eq!((ended.name.as_str(), ended.title.as_str()), ("bash", "cargo test"));
    assert_eq!((ended.output.as_str(), ended.state), ("ok", ToolState::Done));
    // Nothing new, nothing to say.
    assert!(update(&mut agent, done).is_empty());
}

#[test]
fn an_edit_shows_what_changed() {
    let (mut agent, _) = working();
    let change = json!([{ "type": "diff", "path": "/work/a.rs", "oldText": "one\ntwo\nthree\n",
        "newText": "one\n2\nthree\n" }]);
    let call = json!({ "sessionUpdate": "tool_call", "toolCallId": "c", "title": "edit", "kind": "edit",
        "status": "completed", "rawInput": { "filePath": "/work/a.rs", "newString": "2" }, "content": change });
    let events = update(&mut agent, call);
    let edit = tool(&events[1]);
    assert_eq!(edit.title, "a.rs");
    assert_eq!(edit.diff.as_deref(), Some("--- a.rs\n+++ a.rs\n@@ -2,1 +2,1 @@\n-two\n+2\n"));
    assert_eq!(edit.input, json!({ "filePath": "/work/a.rs" }));
}

#[test]
fn a_permission_is_answered_with_an_option_for_this_call() {
    let options = json!([
        { "optionId": "a", "kind": "allow_always" },
        { "optionId": "o", "kind": "allow_once" },
        { "optionId": "r", "kind": "reject_once" },
    ]);
    let call =
        json!({ "toolCallId": "c", "title": "bash", "kind": "execute", "rawInput": { "command": "ls" } });
    let params = json!({ "sessionId": "s", "toolCall": call, "options": options });
    let request = json!({ "id": 4, "method": "session/request_permission", "params": params });
    for (answer, option) in [(Answer::Allow, "o"), (Answer::Deny { reason: String::new() }, "r")] {
        let (mut agent, _) = working();
        let step = read(&mut agent, request.clone());
        let Some(ProviderEvent::RequestOpened { native, kind, .. }) = step.events.last() else {
            panic!("{step:?}")
        };
        assert!(matches!(kind, RequestKind::Permission { title, .. } if title == "ls"));
        let line = parsed(&agent.answer(native, &answer)[0]);
        assert_eq!((&line["id"], &line["result"]["outcome"]["optionId"]), (&json!(4), &json!(option)));
        assert!(agent.answer(native, &answer).is_empty());
    }
    // Only offered for good: that is more than the user agreed to.
    assert_eq!(
        outcome(&json!([{ "optionId": "a", "kind": "allow_always" }]), true)["outcome"]["outcome"],
        "cancelled"
    );

    let (mut agent, _) = working();
    read(&mut agent, request);
    let lines = agent.interrupt();
    assert_eq!(parsed(&lines[0])["method"], "session/cancel");
    assert_eq!(parsed(&lines[1])["result"]["outcome"]["outcome"], "cancelled");
}

#[test]
fn a_turn_ends_as_finished_failed_or_stopped() {
    let end = |reason: &str| {
        let (mut agent, prompt) = working();
        let step = read(&mut agent, json!({ "id": prompt, "result": { "stopReason": reason } }));
        how(&step).unwrap().clone()
    };
    assert_eq!(end("end_turn"), Ended::Finished);
    assert_eq!(end("cancelled"), Ended::Stopped);
    assert!(matches!(end("refusal"), Ended::Failed(_)));
    let (mut agent, prompt) = working();
    let error = json!({ "message": "Internal error", "data": { "message": "no credit left" } });
    let step = read(&mut agent, json!({ "id": prompt, "error": error }));
    assert_eq!(how(&step), Some(&Ended::Failed("no credit left".into())));
}

#[test]
fn a_turn_costs_what_was_added_to_the_session() {
    let mut agent = Translator::new(AGENT, spec());
    hello(&mut agent);
    session(&mut agent);
    let cost = |amount: f64| json!({ "sessionUpdate": "usage_update", "used": 900, "size": 1000, "cost": { "amount": amount, "currency": "USD" } });
    update(&mut agent, cost(1.0));
    let mut turn = |total: f64| {
        let prompt = parsed(&agent.send("go".into())[0]);
        update(&mut agent, cost(total));
        let usage = json!({ "inputTokens": 3, "outputTokens": 2, "thoughtTokens": 1, "cachedReadTokens": 9 });
        let end = json!({ "id": prompt["id"], "result": { "stopReason": "end_turn", "usage": usage } });
        match read(&mut agent, end).events.pop() {
            Some(ProviderEvent::TurnEnded { usage: Some(usage), .. }) => usage,
            other => panic!("{other:?}"),
        }
    };
    let first = turn(1.5);
    assert_eq!((first.cost, first.input, first.output, first.cache_read), (Some(0.5), 3, 3, 9));
    assert_eq!(first.context, Some(Context { used: 900, size: Some(1000) }));
    assert_eq!(turn(1.75).cost, Some(0.25));
}

#[test]
fn a_stop_before_the_session_is_there_counts() {
    let mut agent = Translator::new(AGENT, spec());
    agent.send("go".into());
    hello(&mut agent);
    assert!(agent.interrupt().is_empty());
    let step = session(&mut agent);
    assert!(step.replies.is_empty());
    assert_eq!(how(&step), Some(&Ended::Stopped));
}

#[test]
fn what_is_not_about_this_turn_is_ignored() {
    let (mut agent, _) = working();
    let content = json!({ "type": "text", "text": "hi" });
    let update = json!({ "sessionUpdate": "agent_message_chunk", "content": content });
    let params = json!({ "sessionId": "child", "update": update });
    assert_eq!(read(&mut agent, json!({ "method": "session/update", "params": params })), Step::default());
    assert_eq!(agent.read("not json"), Step::default());
    let step = read(&mut agent, json!({ "id": 8, "method": "fs/read_text_file", "params": {} }));
    assert!(step.replies[0].contains("-32601"));
}

#[test]
fn images_are_sent_unless_the_agent_is_blind() {
    let image = Image { path: "/i.png".into(), media: "image/png", data: Blob(vec![1, 2, 3]) };
    let mut agent = Translator::new(AGENT, spec());
    let content = agent.prompt(&Prompt { text: "look".into(), images: vec![image] });
    assert_eq!(
        parsed(&content)["params"]["prompt"],
        json!([
            { "type": "text", "text": "look" },
            { "type": "image", "mimeType": "image/png", "data": "AQID" },
        ])
    );
    hello(&mut agent);
    assert!(!agent.blind);
    read(&mut agent, json!({ "id": INITIALIZE, "result": { "agentCapabilities": { "loadSession": true } } }));
    assert!(agent.blind);
}

#[test]
fn commands_are_known_before_the_first_message() {
    let mut agent = Translator::new(AGENT, spec());
    hello(&mut agent);
    session(&mut agent);
    let commands = json!([{ "name": "compact", "description": "Compact" }, { "name": "notes", "description": "Writes" }]);
    let events = update(
        &mut agent,
        json!({ "sessionUpdate": "available_commands_update", "availableCommands": commands }),
    );
    let skill =
        Skill { name: "notes".into(), detail: "Writes".into(), text: "/notes".into(), switched_off: false };
    assert_eq!(events, [ProviderEvent::Skills(vec![skill])]);
}

#[test]
fn crucibles_own_server_comes_with_the_session() {
    let crucible = crucible_agent::Crucible {
        program: "/opt/crucible".into(),
        data: "/data".into(),
        token: "t0k".into(),
    };
    let mut agent = Translator::new(AGENT, SessionSpec { crucible: Some(crucible), ..spec() });
    let step = hello(&mut agent);
    let new = parsed(&step.replies[0]);
    assert_eq!(new["method"], "session/new");
    let server = &new["params"]["mcpServers"][0];
    assert_eq!(
        (server["name"].as_str(), server["command"].as_str()),
        (Some("crucible"), Some("/opt/crucible"))
    );
    assert_eq!(server["args"], json!(["mcp"]));
    assert_eq!(server["env"][1], json!({ "name": "CRUCIBLE_TOKEN", "value": "t0k" }));
    // Without it, the list is empty.
    let mut plain = Translator::new(AGENT, spec());
    assert_eq!(parsed(&hello(&mut plain).replies[0])["params"]["mcpServers"], json!([]));
}

#[test]
fn servers_set_up_in_crucible_come_with_the_session() {
    let docs = crucible_proto::McpSetup {
        name: "docs".into(),
        command: "docs-mcp".into(),
        env: vec![("KEY".into(), "v".into())],
        ..Default::default()
    };
    let web = crucible_proto::McpSetup {
        name: "web".into(),
        url: Some("https://example.com/mcp".into()),
        ..Default::default()
    };
    let with = SessionSpec { servers: vec![docs, web], ..spec() };
    let mut agent = Translator::new(AGENT, with.clone());
    let servers = parsed(&hello(&mut agent).replies[0])["params"]["mcpServers"].clone();
    // This agent did not say it reaches servers over HTTP.
    assert_eq!(
        servers,
        json!([{ "name": "docs", "command": "docs-mcp", "args": [], "env": [{ "name": "KEY", "value": "v" }] }])
    );
    let mut agent = Translator::new(AGENT, with);
    let abilities = json!({ "loadSession": true, "mcpCapabilities": { "http": true } });
    let step = read(&mut agent, json!({ "id": INITIALIZE, "result": { "agentCapabilities": abilities } }));
    let servers = parsed(&step.replies[0])["params"]["mcpServers"].clone();
    assert_eq!(
        servers[1],
        json!({ "type": "http", "name": "web", "url": "https://example.com/mcp", "headers": [] })
    );
}
