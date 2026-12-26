#![allow(clippy::unwrap_used)]

use crucible_agent::prompt::Image;
use crucible_proto::{Blob, Mode, Point, RequestKind};

use super::session::{INITIALIZE, SESSION};
use super::*;
use crate::agent::Lacking;

/// An agent without anything special.
#[derive(Default)]
struct Plain;

const READ_ONLY: &str = "crucible-read-only";

impl Agent for Plain {
    fn name(&self) -> &'static str {
        "OpenCode"
    }

    fn wishes(&self, spec: &SessionSpec) -> Vec<Wish> {
        let model = spec.model.clone().map(|it| Wish::new("model", it).or(Lacking::TryKnown));
        let mode = (spec.mode == Mode::ReadOnly).then(|| Wish::new("mode", READ_ONLY).or(Lacking::Fail));
        model.into_iter().chain(mode).collect()
    }
}

/// One that adds to the protocol what some do.
#[derive(Default)]
struct More {
    steering: Option<Steering>,
}

impl Agent for More {
    fn name(&self) -> &'static str {
        "More"
    }

    fn wishes(&self, spec: &SessionSpec) -> Vec<Wish> {
        let model = spec.model.clone().map(|it| Wish::new("model", it).or(Lacking::Try));
        let effort = spec.effort.clone().map(|it| Wish { late: true, ..Wish::new("effort", it) });
        model.into_iter().chain(effort).collect()
    }

    fn steering(&self, _: &Value) -> Option<Steering> {
        self.steering.clone()
    }

    fn fork(&self, _: &Value, at: &str) -> Option<Value> {
        Some(json!({ "at": at }))
    }

    fn compacts(&self, _: &Value) -> Option<&'static str> {
        Some("_more/compact")
    }

    fn stops_late(&self) -> bool {
        true
    }

    fn see(&mut self, update: &mut Value) -> (Whose, Option<News>) {
        let news = match (text(&update["sessionUpdate"]), text(&update["name"]).to_owned()) {
            ("read", name) => News::Read(name),
            ("prompt", name) => News::Prompt(name),
            _ => return (Whose::Own, None),
        };
        (Whose::Nobody, Some(news))
    }
}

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
    let modes = json!([{ "value": "build" }, { "value": READ_ONLY }]);
    let options = [select("model", "a/one", models), select("mode", "build", modes)];
    read(agent, json!({ "id": SESSION, "result": { "sessionId": "s", "configOptions": options } }))
}

/// A session that answers a prompt, and the id of that prompt.
fn working() -> (Translator, Value) {
    working_with(Plain, spec())
}

fn working_with(agent: impl Agent, spec: SessionSpec) -> (Translator, Value) {
    let mut agent = Translator::new(Box::new(agent), spec);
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
    let mut agent = Translator::new(Box::new(Plain), spec);
    assert_eq!(agent.start().len(), 1);
    assert!(agent.send("hello".into()).is_empty());
    assert_eq!(parsed(&hello(&mut agent).replies[0])["method"], "session/new");
    let step = session(&mut agent);
    assert_eq!(step.models.unwrap().len(), 2);
    assert!(step.events.is_empty());
    // One after another, because the first may change what the second offers.
    let first = parsed(&step.replies[0]);
    assert_eq!((step.replies.len(), &first["params"]["value"]), (1, &json!("a/two")));
    let step = read(&mut agent, json!({ "id": first["id"], "result": {} }));
    let second = parsed(&step.replies[0]);
    assert_eq!((step.events.len(), &second["params"]["value"]), (0, &json!(READ_ONLY)));
    let step = read(&mut agent, json!({ "id": second["id"], "result": {} }));
    assert_eq!(step.events, [ProviderEvent::Session { native: "s".into() }]);
    assert_eq!(parsed(&step.replies[0])["params"]["prompt"][0]["text"], "hello");
}

#[test]
fn nothing_starts_with_more_rights_than_chosen() {
    let mut agent = Translator::new(Box::new(Plain), SessionSpec { mode: Mode::ReadOnly, ..spec() });
    agent.send("hello".into());
    hello(&mut agent);
    let step = read(&mut agent, json!({ "id": SESSION, "result": { "sessionId": "s" } }));
    assert!(step.fatal.is_some() && step.replies.is_empty());

    let mut agent = Translator::new(Box::new(Plain), SessionSpec { mode: Mode::ReadOnly, ..spec() });
    agent.send("hello".into());
    hello(&mut agent);
    let setting = parsed(&session(&mut agent).replies[0]);
    let step = read(&mut agent, json!({ "id": setting["id"], "error": { "message": "unknown mode" } }));
    assert_eq!(step.fatal.as_deref(), Some("unknown mode"));
    assert!(step.replies.is_empty());
}

#[test]
fn a_session_continues_the_way_the_version_offers() {
    let before = || Translator::new(Box::new(Plain), SessionSpec { native: Some("old".into()), ..spec() });
    let resume = parsed(&hello(&mut before()).replies[0]);
    assert_eq!(
        (&resume["method"], &resume["params"]["sessionId"]),
        (&json!("session/resume"), &json!("old"))
    );
    let answer = |abilities: Value| json!({ "id": INITIALIZE, "result": { "agentCapabilities": abilities } });
    let step = read(&mut before(), answer(json!({ "loadSession": true })));
    assert_eq!(parsed(&step.replies[0])["method"], "session/load");
    let step = read(&mut before(), answer(json!({})));
    assert!(step.fatal.is_some() && step.lost);
    let refused = |said: &str| {
        let mut agent = before();
        hello(&mut agent);
        read(&mut agent, json!({ "id": SESSION, "error": { "message": said } })).lost
    };
    assert!(refused("Session not found") && !refused("Sign in first"));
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
    assert!(update(&mut agent, done.clone()).is_empty());
    // An image is, even where no word changes.
    let image = json!({ "type": "image", "data": "AQI=", "mimeType": "image/png" });
    let mut more = done;
    more["content"].as_array_mut().unwrap().push(json!({ "type": "content", "content": image }));
    let events = update(&mut agent, more);
    let all = vec![Blob(vec![1, 2])];
    assert_eq!(events[0], ProviderEvent::Pictures { call: "c".into(), all });
    assert_eq!(tool(&events[1]).output, "ok");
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
    let mut agent = Translator::new(Box::new(Plain), spec());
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
    assert_eq!(first.thinking, 1);
    assert_eq!(first.context, Some(Context { used: 900, size: Some(1000), compacts: None }));
    assert_eq!(turn(1.75).cost, Some(0.25));
}

#[test]
fn a_stop_before_the_session_is_there_counts() {
    let mut agent = Translator::new(Box::new(Plain), spec());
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
    let mut agent = Translator::new(Box::new(Plain), spec());
    let content = agent.prompt(&Prompt { images: vec![image], ..Prompt::from("look") }, &Value::Null).1;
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
    let mut agent = Translator::new(Box::new(Plain), spec());
    hello(&mut agent);
    session(&mut agent);
    let commands = json!([{ "name": "compact", "description": "Compact" }, { "name": "notes", "description": "Writes" }]);
    let events = update(
        &mut agent,
        json!({ "sessionUpdate": "available_commands_update", "availableCommands": commands }),
    );
    let skill = Skill {
        name: "notes".into(),
        detail: "Writes".into(),
        text: "/notes".into(),
        switched_off: false,
        source: None,
    };
    assert_eq!(events, [ProviderEvent::Skills(vec![skill])]);
}

#[test]
fn crucibles_own_server_comes_with_the_session() {
    let crucible = crucible_agent::Crucible {
        program: "/opt/crucible".into(),
        data: "/data".into(),
        token: "t0k".into(),
    };
    let with = SessionSpec { crucible: Some(crucible), note: "In Crucible.".into(), ..spec() };
    let mut agent = Translator::new(Box::new(Plain), with);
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
    assert_eq!(server["env"][2], json!({ "name": "CRUCIBLE_NOTE", "value": "In Crucible." }));
    // Without it, the list is empty.
    let mut plain = Translator::new(Box::new(Plain), spec());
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
    let mut agent = Translator::new(Box::new(Plain), with.clone());
    let servers = parsed(&hello(&mut agent).replies[0])["params"]["mcpServers"].clone();
    // This agent did not say it reaches servers over HTTP.
    assert_eq!(
        servers,
        json!([{ "name": "docs", "command": "docs-mcp", "args": [], "env": [{ "name": "KEY", "value": "v" }] }])
    );
    let mut agent = Translator::new(Box::new(Plain), with);
    let abilities = json!({ "loadSession": true, "mcpCapabilities": { "http": true } });
    let step = read(&mut agent, json!({ "id": INITIALIZE, "result": { "agentCapabilities": abilities } }));
    let servers = parsed(&step.replies[0])["params"]["mcpServers"].clone();
    assert_eq!(
        servers[1],
        json!({ "type": "http", "name": "web", "url": "https://example.com/mcp", "headers": [] })
    );
}

fn asks(agent: &mut Translator, call: Value, options: Value) -> Step {
    let params = json!({ "sessionId": "s", "toolCall": call, "options": options });
    read(agent, json!({ "id": 4, "method": "session/request_permission", "params": params }))
}

#[test]
fn an_option_that_goes_further_is_named() {
    let options = json!([{ "optionId": "a", "kind": "allow_always", "name": "Always" },
        { "optionId": "n", "kind": "reject_once", "name": "No" }]);
    let call = json!({ "toolCallId": "c", "title": "bash", "kind": "execute" });
    for (choice, outcome) in [("Always", json!("a")), ("No", json!("n")), ("Maybe", Value::Null)] {
        let (mut agent, _) = working_with(Plain, SessionSpec { mode: Mode::Full, ..spec() });
        let step = asks(&mut agent, call.clone(), options.clone());
        assert!(step.replies.is_empty(), "nobody agreed to that for good");
        let Some(ProviderEvent::RequestOpened { native, kind: RequestKind::Question { questions }, .. }) =
            step.events.last()
        else {
            panic!("{step:?}")
        };
        assert_eq!(questions[0].options.len(), 2);
        let line = agent.answer(native, &Answer::Choices { choices: vec![vec![choice.into()]] });
        assert_eq!(parsed(&line[0])["result"]["outcome"]["optionId"], outcome);
    }
}

#[test]
fn what_the_mode_allows_is_not_asked_for() {
    let folder = tempfile::tempdir().unwrap();
    let options = json!([{ "optionId": "o", "kind": "allow_once" }]);
    let edit = |path: &str| json!({ "toolCallId": "c", "title": "write", "kind": "edit", "rawInput": { "path": path } });
    let command = json!({ "toolCallId": "c", "title": "bash", "kind": "execute" });
    let unasked = |mode: Mode, call: &Value| {
        let spec = SessionSpec { mode, workdir: folder.path().into(), ..spec() };
        let (mut agent, _) = working_with(More::default(), spec);
        let step = asks(&mut agent, call.clone(), options.clone());
        let opened = step.events.iter().any(|it| matches!(it, ProviderEvent::RequestOpened { .. }));
        assert_ne!(opened, step.replies.len() == 1);
        !opened
    };
    assert!(unasked(Mode::Full, &command) && unasked(Mode::AcceptEdits, &edit("a")));
    assert!(!unasked(Mode::AcceptEdits, &command) && !unasked(Mode::AcceptEdits, &edit("../a")));
    assert!(!unasked(Mode::Supervised, &edit("a")));
}

#[test]
fn a_form_is_asked_as_questions() {
    let schema = json!({ "type": "object", "properties": { "name": { "type": "string", "title": "Name" } } });
    let ask = json!({ "id": 7, "method": "elicitation/create",
        "params": { "sessionId": "s", "mode": "form", "message": "Who?", "requestedSchema": schema } });
    let (mut agent, _) = working();
    let step = read(&mut agent, ask.clone());
    let Some(ProviderEvent::RequestOpened { native, .. }) = step.events.last() else { panic!("{step:?}") };
    let answer = agent.answer(native, &Answer::Choices { choices: vec![vec!["Ada".into()]] });
    assert_eq!(parsed(&answer[0])["result"], json!({ "action": "accept", "content": { "name": "Ada" } }));

    read(&mut agent, ask);
    assert_eq!(parsed(&agent.interrupt()[1])["result"]["action"], "cancel");
    let page =
        json!({ "id": 8, "method": "elicitation/create", "params": { "mode": "url", "url": "https://a.b" } });
    assert_eq!(parsed(&read(&mut agent, page).replies[0])["result"]["action"], "cancel");
}

#[test]
fn a_new_message_of_the_agent_is_a_new_entry() {
    let (mut agent, _) = working();
    let mut say = |message: &str, words: &str| {
        let content = json!({ "type": "text", "text": words });
        update(
            &mut agent,
            json!({ "sessionUpdate": "agent_message_chunk", "messageId": message, "content": content }),
        )
    };
    say("a", "One");
    assert!(matches!(say("a", " more")[..], [ProviderEvent::Append { .. }]));
    assert!(matches!(say("b", "Two")[..], [ProviderEvent::Item { .. }]));
}

fn done(agent: &mut Translator, prompt: &Value) -> Step {
    read(
        agent,
        json!({ "id": prompt, "result": { "stopReason": "end_turn", "usage": { "inputTokens": 1 } } }),
    )
}

#[test]
fn a_message_added_as_a_prompt_belongs_to_the_turn() {
    let meta = json!({ "steer": true });
    let more = || More { steering: Some(Steering::Prompt(meta.clone())) };
    let (mut agent, first) = working_with(more(), spec());
    let added = parsed(&agent.steer("also".into())[0]);
    assert_eq!(added["params"]["_meta"], meta);
    assert_eq!(done(&mut agent, &first), Step::default(), "the other one goes on");
    let step = done(&mut agent, &added["id"]);
    let Some(ProviderEvent::TurnEnded { how: Ended::Finished, usage: Some(usage) }) = step.events.last()
    else {
        panic!("{step:?}")
    };
    assert_eq!(usage.input, 2);

    // The turn was over before it arrived.
    let (mut agent, first) = working_with(more(), spec());
    let added = parsed(&agent.steer("also".into())[0]);
    done(&mut agent, &first);
    let refusal = json!({ "id": added["id"], "error": { "code": TOO_LATE, "message": "no turn" } });
    let step = read(&mut agent, refusal);
    let again = parsed(&step.replies[0]);
    assert_eq!(
        (&again["params"]["prompt"], &again["params"]["_meta"]),
        (&added["params"]["prompt"], &Value::Null)
    );
    assert_eq!(how(&done(&mut agent, &again["id"])), Some(&Ended::Finished));
}

#[test]
fn a_message_that_nobody_read_begins_the_next_prompt() {
    let more = || More { steering: Some(Steering::Request("_more/steer")) };
    let steer = |agent: &mut Translator, name: &str| {
        let request = parsed(&agent.steer("also".into())[0]);
        assert_eq!(request["method"], "_more/steer");
        read(agent, json!({ "id": request["id"], "result": { "queued": true, "messageId": name } }));
    };
    let (mut agent, prompt) = working_with(more(), spec());
    steer(&mut agent, "one");
    update(&mut agent, json!({ "sessionUpdate": "read", "name": "one" }));
    assert_eq!(how(&done(&mut agent, &prompt)), Some(&Ended::Finished));

    let (mut agent, prompt) = working_with(more(), spec());
    steer(&mut agent, "one");
    let step = done(&mut agent, &prompt);
    assert_eq!((how(&step), step.replies.len()), (None, 1));
    let next = parsed(&step.replies[0]);
    assert_eq!(next["params"]["prompt"][0]["text"], "also");
    assert_eq!(how(&done(&mut agent, &next["id"])), Some(&Ended::Finished));

    // Without any way to add it, it waits as well.
    let (mut agent, prompt) = working();
    assert!(agent.steer("also".into()).is_empty());
    assert_eq!(done(&mut agent, &prompt).replies.len(), 1);
}

#[test]
fn a_message_after_the_end_begins_a_turn_of_its_own() {
    let (mut agent, prompt) = working();
    done(&mut agent, &prompt);
    let late = parsed(&agent.steer("also".into())[0]);
    let begun = chunk(&mut agent, "agent_message_chunk", "Fine");
    let [ProviderEvent::OwnTurn { turn }, ProviderEvent::Working, ProviderEvent::Item { .. }] = begun[..]
    else {
        panic!("{begun:?}")
    };
    let step = done(&mut agent, &late["id"]);
    assert!(matches!(step.events[..], [ProviderEvent::OwnTurnEnded { turn: ended, .. }] if ended == turn));
}

#[test]
fn a_question_after_the_end_does_not_hide_the_next_turn_of_its_own() {
    let (mut agent, prompt) = working();
    let cost = |amount: f64| json!({ "sessionUpdate": "usage_update", "used": 9, "size": 10, "cost": { "amount": amount, "currency": "USD" } });
    update(&mut agent, cost(1.0));
    done(&mut agent, &prompt);
    let call =
        json!({ "toolCallId": "c", "title": "bash", "kind": "execute", "rawInput": { "command": "ls" } });
    let params =
        json!({ "sessionId": "s", "toolCall": call, "options": [{ "optionId": "o", "kind": "allow_once" }] });
    read(&mut agent, json!({ "id": 4, "method": "session/request_permission", "params": params }));
    let late = parsed(&agent.steer("also".into())[0]);
    let begun = chunk(&mut agent, "agent_message_chunk", "Fine");
    assert!(matches!(begun[..], [ProviderEvent::OwnTurn { .. }, ProviderEvent::Working, _]), "{begun:?}");
    // What it costs is that turn's.
    update(&mut agent, cost(1.25));
    let step = done(&mut agent, &late["id"]);
    let Some(ProviderEvent::OwnTurnEnded { usage: Some(usage), .. }) = step.events.last() else {
        panic!("{step:?}")
    };
    assert_eq!(usage.cost, Some(0.25));
}

#[test]
fn a_call_keeps_its_title_if_an_update_has_none() {
    let (mut agent, _) = working();
    update(&mut agent, json!({ "sessionUpdate": "tool_call", "toolCallId": "c", "title": "Read a.rs" }));
    let step = update(
        &mut agent,
        json!({ "sessionUpdate": "tool_call_update", "toolCallId": "c", "status": "completed" }),
    );
    let Some(ProviderEvent::Item { kind: ItemKind::Tool(tool), .. }) = step.last() else {
        panic!("{step:?}")
    };
    assert_eq!((tool.title.as_str(), tool.state), ("Read a.rs", ToolState::Done));
}

#[test]
fn a_session_branches_off_after_a_turn() {
    let (mut agent, prompt) = working_with(More::default(), spec());
    update(&mut agent, json!({ "sessionUpdate": "prompt", "name": "p1" }));
    let step = done(&mut agent, &prompt);
    assert_eq!(step.events[0], ProviderEvent::Reached { at: "p1".into() });

    let from = Point { native: "s".into(), at: "p1".into() };
    let mut agent =
        Translator::new(Box::new(More::default()), SessionSpec { from: Some(from.clone()), ..spec() });
    let fork = parsed(&hello(&mut agent).replies[0]);
    assert_eq!((&fork["method"], &fork["params"]["sessionId"]), (&json!("session/fork"), &json!("s")));
    assert_eq!(fork["params"]["_meta"], json!({ "at": "p1" }));

    let mut agent = Translator::new(Box::new(Plain), SessionSpec { from: Some(from), ..spec() });
    assert!(hello(&mut agent).fatal.is_some());
}

#[test]
fn compacting_is_a_turn() {
    let (mut agent, prompt) = working_with(More::default(), spec());
    done(&mut agent, &prompt);
    let request = parsed(&agent.send(COMPACT.into())[0]);
    assert_eq!(request["method"], "_more/compact");
    let step = read(&mut agent, json!({ "id": request["id"], "result": { "success": true } }));
    assert!(
        matches!(&step.events[0], ProviderEvent::Item { kind: ItemKind::Notice { text }, .. } if text == COMPACTED)
    );
    assert_eq!(how(&step), Some(&Ended::Finished));
    let request = parsed(&agent.send(COMPACT.into())[0]);
    let step = read(&mut agent, json!({ "id": request["id"], "result": { "success": false } }));
    assert!(matches!(how(&step), Some(Ended::Failed(_))));
}

#[test]
fn a_stop_waits_until_the_agent_began() {
    let (mut agent, _) = working_with(More::default(), spec());
    assert!(agent.interrupt().is_empty());
    assert!(agent.due().is_some());
    let params = json!({ "sessionId": "s", "update": { "sessionUpdate": "agent_message_chunk", "content": { "text": "Hi" } } });
    let step = read(&mut agent, json!({ "method": "session/update", "params": params }));
    assert_eq!(parsed(&step.replies[0])["method"], "session/cancel");
    assert_eq!(agent.due(), None);

    let (mut agent, _) = working_with(More::default(), spec());
    agent.interrupt();
    agent.held = Some(Instant::now());
    assert_eq!(parsed(&agent.wake().replies[0])["method"], "session/cancel");
    assert_eq!(agent.wake(), Step::default());
}

#[test]
fn a_late_setting_waits_for_the_model_but_not_for_ever() {
    let begun = || {
        let spec = SessionSpec { model: Some("a/two".into()), effort: Some("high".into()), ..spec() };
        let mut agent = Translator::new(Box::new(More::default()), spec);
        agent.send("go".into());
        hello(&mut agent);
        let model = parsed(&session(&mut agent).replies[0]);
        (agent, model["id"].clone())
    };
    let options = |model: &str| {
        json!([{ "id": "model", "currentValue": model, "options": [{ "value": model }] },
            { "id": "effort", "currentValue": "low", "options": [{ "value": "low" }, { "value": "high" }] }])
    };
    let (mut agent, model) = begun();
    let step = read(&mut agent, json!({ "id": model, "result": { "configOptions": options("a/one") } }));
    assert_eq!((step.replies.len(), agent.due().is_some()), (0, true));
    let told = json!({ "sessionUpdate": "config_option_update", "configOptions": options("a/two") });
    let step = read(
        &mut agent,
        json!({ "method": "session/update", "params": { "sessionId": "s", "update": told } }),
    );
    let effort = parsed(&step.replies[0]);
    assert_eq!((&effort["params"]["value"], agent.due()), (&json!("high"), None));
    // Not worth failing for.
    let step = read(&mut agent, json!({ "id": effort["id"], "error": { "message": "no" } }));
    assert_eq!((step.fatal, parsed(&step.replies[0])["method"].as_str()), (None, Some("session/prompt")));

    let (mut agent, model) = begun();
    read(&mut agent, json!({ "id": model, "result": { "configOptions": options("a/one") } }));
    agent.patience = Some(Instant::now());
    assert_eq!(parsed(&agent.wake().replies[0])["method"], "session/prompt");
}
