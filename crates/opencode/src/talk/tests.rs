#![allow(clippy::unwrap_used)]

use crucible_agent::Crucible;
use crucible_agent::prompt::Image;
use crucible_proto::{Blob, McpSetup, Mode, Point, ServerState};

use super::*;

mod scripts;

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

/// What the server says about its session, commands and so on.
fn said(path: &str) -> Value {
    match path {
        "/api/command" => json!({ "data": [{ "name": "review", "description": "Looks at changes" }] }),
        "/api/skill" => json!({ "data": [{ "id": "pdf", "name": "PDF files", "description": "Reads" }] }),
        "/api/model" => {
            let model = json!({ "providerID": "a", "id": "one", "name": "One", "limit": { "context": 500 } });
            json!({ "data": [model] })
        }
        "/api/mcp" => json!({ "data": [] }),
        _ => json!({ "data": { "id": "ses_1", "location": { "directory": "/work" } } }),
    }
}

/// Answers everything until nothing more is asked, and returns what was asked and what came of it.
fn settle(talk: &mut Talk, mut asks: Vec<Ask>) -> (Vec<Ask>, Vec<ProviderEvent>) {
    let (mut all, mut events) = (Vec::new(), Vec::new());
    while !asks.is_empty() {
        let ask = asks.remove(0);
        let step = talk.answered(ask.id, Ok(said(&ask.path)));
        assert_eq!(step.fatal, None);
        asks.extend(step.replies);
        events.extend(step.events);
        all.push(ask);
    }
    (all, events)
}

fn ready() -> Talk {
    let mut talk = Talk::new(spec());
    let asks = talk.start();
    let (_, events) = settle(&mut talk, asks);
    assert!(events.contains(&ProviderEvent::Session { native: "ses_1".into() }));
    talk
}

fn tell(talk: &mut Talk, kind: &str, mut data: Value) -> Step<Ask> {
    if data["sessionID"].is_null() {
        data["sessionID"] = "ses_1".into();
    }
    talk.event(&json!({ "type": kind, "data": data }))
}

/// A session at work on a message.
fn working() -> Talk {
    let mut talk = ready();
    let ask = talk.send("go".into()).remove(0);
    assert_eq!(ask.path, "/api/session/ses_1/prompt");
    let message = ask.body.unwrap()["id"].clone();
    talk.answered(ask.id, Ok(json!({})));
    assert_eq!(tell(&mut talk, "session.execution.started", json!({})).events, []);
    let step = tell(&mut talk, "session.inbox.delivered", json!({ "inboxID": message }));
    assert_eq!(step.events, [ProviderEvent::Working]);
    talk
}

fn tool(event: &ProviderEvent) -> &Tool {
    match event {
        ProviderEvent::Item { kind: ItemKind::Tool(tool), .. } => tool,
        other => panic!("{other:?}"),
    }
}

fn part(text: &str) -> Value {
    json!({ "assistantMessageID": "msg_a", "ordinal": 0, "delta": text, "text": text })
}

fn begin(talk: &mut Talk, session: &str, call: &str, name: &str, input: Value) -> Tool {
    let started = json!({ "sessionID": session, "id": call, "name": name });
    assert_eq!(tell(talk, "session.tool.input.started", started).events.len(), 1);
    let called = json!({ "sessionID": session, "id": call, "input": input });
    tool(&tell(talk, "session.tool.called", called).events[0]).clone()
}

#[test]
fn a_message_waits_until_everything_is_set() {
    let mut talk = Talk::new(SessionSpec {
        model: Some("a/b/c".into()),
        effort: Some("high".into()),
        note: "In Crucible.".into(),
        ..spec()
    });
    assert!(talk.send("go".into()).is_empty());
    let asks = talk.start();
    let (asks, _) = settle(&mut talk, asks);
    let paths: Vec<_> = asks.iter().map(|it| it.path.as_str()).collect();
    assert_eq!(paths[0], "/api/session");
    let made = asks[0].body.as_ref().unwrap();
    assert_eq!(made["model"], json!({ "providerID": "a", "id": "b/c", "variant": "high" }));
    let at = |path: &str| paths.iter().position(|it| *it == path).unwrap();
    assert!(at("/api/session/ses_1/prompt") > at("/api/session/ses_1/environment"));
    let note = at("/api/experimental/session/ses_1/instructions/entries/crucible");
    assert_eq!(asks[note].body, Some(json!({ "value": "In Crucible." })));
    assert_eq!(asks[at("/api/session/ses_1/prompt")].body.as_ref().unwrap()["text"], "go");
}

#[test]
fn a_session_that_goes_on_gets_the_settings_of_now() {
    let mut talk =
        Talk::new(SessionSpec { native: Some("ses_1".into()), model: Some("a/b".into()), ..spec() });
    let asks = talk.start();
    let (asks, _) = settle(&mut talk, asks);
    assert_eq!((asks[0].method, asks[0].path.as_str()), ("GET", "/api/session/ses_1"));
    let wants = |method: &str, path: &str| asks.iter().any(|it| it.method == method && it.path == path);
    assert!(wants("PATCH", "/api/session/ses_1") && wants("POST", "/api/session/ses_1/model"));
    assert!(!wants("POST", "/api/session/ses_1/move"), "it is in this folder already");
}

#[test]
fn a_session_with_too_many_rights_never_starts() {
    let mut talk = Talk::new(SessionSpec { native: Some("ses_1".into()), ..spec() });
    let asks = talk.start();
    let step = talk.answered(asks[0].id, Ok(said("")));
    let rules = step.replies.iter().find(|it| it.method == "PATCH").unwrap();
    assert_eq!(talk.answered(rules.id, Err("no".into())).fatal.unwrap(), "no");
}

#[test]
fn a_fork_ends_before_the_message_that_followed() {
    let from = Point { native: "ses_0".into(), at: "msg_2".into() };
    let mut talk = Talk::new(SessionSpec { from: Some(from), ..spec() });
    let first = talk.start().remove(0);
    assert_eq!(first.path, "/api/session/ses_0/message?order=desc&limit=200");
    let page = json!({ "data": [{ "id": "msg_5", "type": "user" }, { "id": "msg_4", "type": "assistant" },
        { "id": "msg_3", "type": "user" }], "cursor": { "next": "a=" } });
    let next = talk.answered(first.id, Ok(page)).replies.remove(0);
    assert_eq!(next.path, "/api/session/ses_0/message?limit=200&cursor=a%3D");
    let page = json!({ "data": [{ "id": "msg_2", "type": "assistant" }] });
    let fork = talk.answered(next.id, Ok(page)).replies.remove(0);
    assert_eq!(
        (fork.path.as_str(), fork.body.unwrap()),
        ("/api/session/ses_0/fork", json!({ "before": "msg_3" }))
    );
    let made = json!({ "data": { "id": "ses_1", "location": { "directory": "/elsewhere" } } });
    let step = talk.answered(fork.id, Ok(made));
    assert_eq!(step.replies[0].path, "/api/session/ses_1/move");
}

#[test]
fn a_fork_of_the_latest_place_takes_everything() {
    let from = Point { native: "ses_0".into(), at: "msg_2".into() };
    let spec = SessionSpec { from: Some(from), ..spec() };
    let mut talk = Talk::new(spec.clone());
    let first = talk.start().remove(0);
    let page = json!({ "data": [{ "id": "msg_2", "type": "assistant" }], "cursor": { "next": "a" } });
    assert_eq!(talk.answered(first.id, Ok(page)).replies[0].body, Some(json!({})));
    let mut talk = Talk::new(spec);
    let first = talk.start().remove(0);
    let step = talk.answered(first.id, Ok(json!({ "data": [], "cursor": { "next": "a" } })));
    assert_eq!(step.fatal.unwrap(), "OpenCode no longer has this place in the conversation");
    assert!(step.lost);
    let lost = |said: &str| {
        let mut talk = Talk::new(SessionSpec { native: Some("ses_1".into()), ..self::spec() });
        let first = talk.start().remove(0);
        talk.answered(first.id, Err(said.into())).lost
    };
    assert!(lost("Session not found: ses_1") && !lost("connection refused"));
}

#[test]
fn servers_come_with_the_session_and_not_in_the_environment() {
    let docs = McpSetup {
        name: "docs".into(),
        url: Some("https://example.com".into()),
        token: Some("secret".into()),
        ..McpSetup::default()
    };
    let crucible = Crucible { program: "/bin/crucible".into(), data: "/data".into(), token: "tie".into() };
    let mut talk = Talk::new(SessionSpec { crucible: Some(crucible), servers: vec![docs], ..spec() });
    let asks = talk.start();
    assert_eq!(asks[0].path, "/api/experimental/mcp/docs");
    let config = &asks[0].body.as_ref().unwrap()["config"];
    assert_eq!(config["headers"]["Authorization"], "Bearer secret");
    let config = &asks[1].body.as_ref().unwrap()["config"];
    assert_eq!(config["command"], json!(["/bin/crucible", "mcp"]));
    assert_eq!(config["environment"]["CRUCIBLE_TOKEN"], "tie");
    // One that is refused does not keep the session from starting.
    let mut asks = asks;
    let refused = asks.remove(0);
    assert_eq!(talk.answered(refused.id, Err("bad address".into())).fatal, None);
    let (_, events) = settle(&mut talk, asks);
    assert!(events.contains(&ProviderEvent::Session { native: "ses_1".into() }));
}

#[test]
fn servers_say_how_they_are() {
    let mut talk = Talk::new(SessionSpec { off: vec!["docs".into()], ..spec() });
    let ask = tell(&mut talk, "mcp.status.changed", json!({ "server": "docs" })).replies.remove(0);
    let docs = json!({ "name": "docs", "status": { "status": "failed", "error": "gone" } });
    let step = talk.answered(ask.id, Ok(json!({ "data": [docs] })));
    let [ProviderEvent::Servers(servers)] = &step.events[..] else { panic!("{step:?}") };
    assert_eq!((servers[0].state, servers[0].switched_off), (ServerState::Failed, true));
    assert_eq!(servers[0].problem.as_deref(), Some("gone"));
}

#[test]
fn a_turn_has_text_and_thoughts_and_says_what_it_used() {
    let mut talk = working();
    let model = json!({ "providerID": "a", "id": "one" });
    tell(&mut talk, "session.step.started", json!({ "assistantMessageID": "msg_a", "model": model }));
    let step = tell(&mut talk, "session.reasoning.delta", part("Hm"));
    let [ProviderEvent::Item { id, kind: ItemKind::Thinking { done: false, .. } }] = &step.events[..] else {
        panic!("{step:?}")
    };
    let step = tell(&mut talk, "session.reasoning.ended", part("Hm"));
    assert_eq!(
        step.events,
        [ProviderEvent::Item { id: *id, kind: ItemKind::Thinking { text: "Hm".into(), done: true } }]
    );
    let step = tell(&mut talk, "session.text.delta", part("Yes"));
    let [ProviderEvent::Item { id, .. }] = &step.events[..] else { panic!("{step:?}") };
    let more = tell(&mut talk, "session.text.delta", part(", I do"));
    assert_eq!(more.events, [ProviderEvent::Append { id: *id, text: ", I do".into() }]);
    assert_eq!(tell(&mut talk, "session.text.ended", part("Yes, I do")).events, []);
    let tokens = json!({ "input": 10, "output": 5, "reasoning": 2, "cache": { "read": 100, "write": 3 } });
    let step = tell(&mut talk, "session.step.ended", json!({ "cost": 0.5, "tokens": tokens }));
    assert_eq!(step.events, [ProviderEvent::Context(Context { used: 120, size: Some(500), compacts: None })]);
    let step = tell(&mut talk, "session.execution.succeeded", json!({}));
    assert_eq!(step.events[0], ProviderEvent::Reached { at: "msg_a".into() });
    let ProviderEvent::TurnEnded { how: Ended::Finished, usage: Some(usage) } = &step.events[1] else {
        panic!("{step:?}")
    };
    assert_eq!((usage.input, usage.output, usage.cache_read, usage.cost), (10, 7, 100, Some(0.5)));
}

#[test]
fn a_turn_that_fails_says_why() {
    let mut talk = working();
    let step = tell(&mut talk, "session.execution.failed", json!({ "error": { "message": "no credit" } }));
    let [ProviderEvent::TurnEnded { how, .. }] = &step.events[..] else { panic!("{step:?}") };
    assert_eq!(*how, Ended::Failed("no credit".into()));
}

#[test]
fn a_message_refused_ends_its_turn() {
    let mut talk = ready();
    let ask = talk.send("go".into()).remove(0);
    let step = talk.answered(ask.id, Err("no such model".into()));
    assert!(
        matches!(&step.events[..], [ProviderEvent::TurnEnded { how: Ended::Failed(it), .. }] if it == "no such model")
    );
}

#[test]
fn a_stop_before_the_agent_begins_takes_the_message_back() {
    let mut talk = ready();
    let message = talk.send("go".into()).remove(0).body.unwrap()["id"].clone();
    let stop = talk.interrupt().remove(0);
    let step = talk.answered(stop.id, Ok(json!({ "interrupted": false })));
    assert_eq!(step.replies[0].path, format!("/api/session/ses_1/inbox/{}", text(&message)));
    assert!(matches!(&step.events[..], [ProviderEvent::TurnEnded { how: Ended::Stopped, .. }]));
}

#[test]
fn a_stop_before_the_session_is_there_counts() {
    let mut talk = Talk::new(spec());
    talk.send("go".into());
    assert!(talk.interrupt().is_empty());
    let asks = talk.start();
    let (asks, events) = settle(&mut talk, asks);
    assert!(!asks.iter().any(|it| it.path.ends_with("/prompt")));
    assert!(events.iter().any(|it| matches!(it, ProviderEvent::TurnEnded { how: Ended::Stopped, .. })));
}

#[test]
fn calls_show_what_they_do() {
    let mut talk = working();
    let call = begin(&mut talk, "ses_1", "c", "shell", json!({ "command": "ls" }));
    assert_eq!((call.class, call.title.as_str(), call.state), (ToolClass::Command, "ls", ToolState::Running));
    let done = json!({ "id": "c", "content": [{ "type": "text", "text": "a.txt\n" }],
        "metadata": { "shellID": "sh_1", "exit": 0 } });
    let step = tell(&mut talk, "session.tool.success", done);
    assert_eq!(step.events.len(), 1, "it is over, so nothing goes on in the background");
    assert_eq!(
        (tool(&step.events[0]).output.as_str(), tool(&step.events[0]).state),
        ("a.txt", ToolState::Done)
    );
    begin(&mut talk, "ses_1", "d", "edit", json!({ "path": "/work/a.txt", "newString": "b" }));
    let file = json!({ "file": "/work/a.txt", "status": "modified",
        "patch": "Index: a.txt\n--- a.txt\n+++ a.txt\n@@ -1 +1 @@\n-a\n+b\n" });
    let done = json!({ "id": "d", "content": [{ "type": "text", "text": "Edited" }],
        "metadata": { "files": [file] } });
    let step = tell(&mut talk, "session.tool.success", done);
    let edit = tool(&step.events[0]);
    assert_eq!(edit.diff.as_deref(), Some("--- a.txt\n+++ a.txt\n@@ -1 +1 @@\n-a\n+b\n"));
    assert_eq!((edit.output.as_str(), &edit.input), ("", &json!({ "path": "/work/a.txt" })));
}

#[test]
fn a_list_of_steps_stays_one_entry() {
    let mut talk = working();
    let todos =
        json!([{ "content": "One", "status": "completed" }, { "content": "Two", "status": "in_progress" }]);
    let mut ids = Vec::new();
    for call in ["c", "d"] {
        begin(&mut talk, "ses_1", call, "todowrite", json!({ "todos": todos }));
        let done = json!({ "id": call, "content": [], "metadata": { "todos": todos } });
        let step = tell(&mut talk, "session.tool.success", done);
        let ProviderEvent::Item { id, .. } = step.events.last().unwrap() else { panic!("{step:?}") };
        assert_eq!(tool(step.events.last().unwrap()).output, "- [x] One\n- [~] Two");
        ids.push(*id);
    }
    assert_eq!(ids[0], ids[1]);
}

#[test]
fn a_permission_is_asked_for_and_a_refusal_says_why() {
    let mut talk = working();
    begin(&mut talk, "ses_1", "c", "shell", json!({ "command": "rm -r x" }));
    let asked = json!({ "id": "per_1", "action": "shell", "resources": ["rm *"], "source": { "id": "c" } });
    let step = tell(&mut talk, "permission.asked", asked);
    let [ProviderEvent::RequestOpened { kind: RequestKind::Permission { title, class, .. }, .. }] =
        &step.events[..]
    else {
        panic!("{step:?}")
    };
    assert_eq!((title.as_str(), *class), ("rm -r x", ToolClass::Command));
    let asks = talk.answer("per_1", &Answer::Deny { reason: "keep it".into() });
    assert_eq!(asks[0].path, "/api/session/ses_1/synthetic");
    assert_eq!(asks[1].path, "/api/session/ses_1/permission/per_1/reply");
    assert_eq!(asks[1].body, Some(json!({ "decision": "reject", "message": "keep it" })));
    let failed = json!({ "id": "c", "error": { "type": "tool", "message": "Unable to execute" } });
    let step = tell(&mut talk, "session.tool.failed", failed);
    assert_eq!(tool(&step.events[0]).state, ToolState::Cancelled);
    assert!(talk.answer("per_1", &Answer::Allow).is_empty(), "it is answered once");
}

#[test]
fn a_second_permission_of_a_call_says_what_it_is_about() {
    let mut talk = working();
    begin(&mut talk, "ses_1", "c", "read", json!({ "path": "/etc/hosts" }));
    let asked = json!({ "id": "per_1", "action": "external_directory", "resources": ["/etc/*"], "source": { "id": "c" } });
    let step = tell(&mut talk, "permission.asked", asked);
    let [ProviderEvent::RequestOpened { id, kind: RequestKind::Permission { title, tool, .. }, .. }] =
        &step.events[..]
    else {
        panic!("{step:?}")
    };
    assert_eq!((title.as_str(), tool.as_str()), ("/etc/*", "external_directory"));
    let step = tell(&mut talk, "permission.replied", json!({ "requestID": "per_1", "reply": "once" }));
    assert_eq!(step.events, [ProviderEvent::RequestClosed { id: *id }]);
}

fn asked(talk: &mut Talk, field: Value) -> Step<Ask> {
    let form = json!({ "id": "frm_1", "sessionID": "ses_1", "title": "Question", "fields": [field] });
    tell(talk, "form.created", json!({ "form": form }))
}

#[test]
fn a_question_gets_its_answer() {
    let mut talk = working();
    let field = json!({ "key": "k", "type": "string", "options": [{ "value": "v", "label": "This" }] });
    let step = asked(&mut talk, field.clone());
    assert!(matches!(
        &step.events[..],
        [ProviderEvent::RequestOpened { kind: RequestKind::Question { .. }, .. }]
    ));
    let ask = talk.answer("frm_1", &Answer::Choices { choices: vec![vec!["This".into()]] }).remove(0);
    assert_eq!(ask.path, "/api/session/ses_1/form/frm_1/reply");
    assert_eq!(ask.body, Some(json!({ "answer": { "k": "v" } })));
    // It must not wait forever for an answer that was not taken.
    let step = talk.answered(ask.id, Err("too short".into()));
    assert_eq!(step.replies[0].method, "DELETE");
    assert!(step.replies[0].path.ends_with("message=The%20answer%20was%20not%20taken%3A%20too%20short"));
    asked(&mut talk, field);
    let ask = talk.answer("frm_1", &Answer::Deny { reason: String::new() }).remove(0);
    assert_eq!(ask.method, "DELETE");
}

#[test]
fn a_form_nobody_can_show_is_given_back() {
    let mut talk = working();
    let step = asked(&mut talk, json!({ "key": "k", "type": "something new" }));
    assert_eq!((step.events.len(), step.replies[0].method), (0, "DELETE"));
}

#[test]
fn commands_of_subagents_do_not_get_the_environment_of_the_server_either() {
    let mut talk = working();
    let around = |step: Step<Ask>| {
        let set = step.replies.into_iter().filter(|it| it.path.ends_with("/environment"));
        set.map(|it| (it.method, it.path, it.body.unwrap()["variables"]["CRUCIBLE_THREAD"].clone()))
            .collect::<Vec<_>>()
    };
    let begun = |id: &str| json!({ "sessionID": id, "parentID": "ses_1" });
    for id in ["ses_2", "ses_3"] {
        let wanted = ("PUT", format!("/api/session/{id}/environment"), json!("t"));
        assert_eq!(around(tell(&mut talk, "session.created", begun(id))), [wanted]);
        assert_eq!(around(tell(&mut talk, "session.execution.started", begun(id))), []);
    }
    assert_eq!(around(tell(&mut talk, "session.execution.started", json!({}))), []);
}

#[test]
fn a_subagent_shows_its_calls_below_its_own() {
    let mut talk = working();
    begin(&mut talk, "ses_1", "c", "subagent", json!({ "description": "Look around" }));
    // Its first call can come before anyone knows whose it is.
    let early = json!({ "sessionID": "ses_2", "id": "x", "name": "read" });
    assert_eq!(tell(&mut talk, "session.tool.input.started", early).events, []);
    let step =
        tell(&mut talk, "session.tool.progress", json!({ "id": "c", "metadata": { "sessionID": "ses_2" } }));
    assert_eq!(tool(&step.events[0]).parent.as_deref(), Some("c"));
    let words = json!({ "sessionID": "ses_2", "assistantMessageID": "m", "ordinal": 0, "text": "I look." });
    let step = tell(&mut talk, "session.text.ended", words);
    let [ProviderEvent::Item { kind: ItemKind::Said { text, parent }, .. }] = &step.events[..] else {
        panic!("{step:?}")
    };
    assert_eq!((text.as_str(), parent.as_str()), ("I look.", "c"));
    let tokens = json!({ "input": 10, "output": 5, "reasoning": 0, "cache": { "read": 0, "write": 0 } });
    let used = json!({ "sessionID": "ses_2", "cost": 0.25, "tokens": tokens });
    assert_eq!(tell(&mut talk, "session.step.ended", used).events, [], "the context is another one");
    let done = json!({ "id": "c", "content": [], "metadata": { "sessionID": "ses_2", "status": "running" } });
    let step = tell(&mut talk, "session.tool.success", done);
    let ProviderEvent::Background(background) = &step.events[1] else { panic!("{step:?}") };
    assert_eq!((background[0].id.as_str(), background[0].title.as_str()), ("ses_2", "Look around"));
    assert!(talk.busy());
    assert_eq!(talk.stop_background("ses_2")[0].path, "/api/session/ses_2/interrupt");
    let step = tell(&mut talk, "session.execution.interrupted", json!({ "sessionID": "ses_2" }));
    assert_eq!(step.events, [ProviderEvent::Background(Vec::new())]);
    let step = tell(&mut talk, "session.execution.succeeded", json!({}));
    let Some(ProviderEvent::TurnEnded { usage: Some(usage), .. }) = step.events.last() else {
        panic!("{step:?}")
    };
    assert_eq!(usage.cost, Some(0.25));
}

#[test]
fn a_command_in_the_background_wakes_the_agent_later() {
    let mut talk = working();
    begin(&mut talk, "ses_1", "c", "shell", json!({ "command": "serve" }));
    let done = json!({ "id": "c", "content": [], "metadata": { "shellID": "sh_1" } });
    let step = tell(&mut talk, "session.tool.success", done);
    let Some(ProviderEvent::Background(goes_on)) = step.events.last() else { panic!("{step:?}") };
    assert_eq!((goes_on.len(), goes_on[0].call.as_deref()), (1, Some("c")));
    assert_eq!(talk.stop_background("sh_1")[0].path, "/api/shell/sh_1");
    tell(&mut talk, "session.execution.succeeded", json!({}));
    let step = talk.event(&json!({ "type": "shell.exited", "data": { "id": "sh_1" } }));
    assert_eq!(step.events, [ProviderEvent::Background(Vec::new())]);
    tell(&mut talk, "session.execution.started", json!({}));
    let step = tell(&mut talk, "session.text.delta", part("It ended"));
    let ProviderEvent::OwnTurn { turn } = step.events[0] else { panic!("{step:?}") };
    // The user writes meanwhile. Their message waits for its own turn.
    let message = talk.send("and now?".into()).remove(0).body.unwrap()["id"].clone();
    let step = tell(&mut talk, "session.inbox.delivered", json!({ "inboxID": message }));
    assert!(
        matches!(&step.events[..], [ProviderEvent::OwnTurnEnded { turn: it, .. }, ProviderEvent::Working] if *it == turn)
    );
    let step = tell(&mut talk, "session.execution.succeeded", json!({}));
    assert!(matches!(&step.events[..], [ProviderEvent::TurnEnded { .. }]));
}

#[test]
fn a_message_may_begin_with_a_command_or_a_skill() {
    let mut talk = ready();
    let ask = talk.send("/review the last commit".into()).remove(0);
    assert!(ask.apart && ask.path.ends_with("/command"));
    assert_eq!(ask.body, Some(json!({ "name": "review", "text": "the last commit" })));
    let step = talk.answered(ask.id, Ok(Value::Null));
    assert!(matches!(&step.events[..], [ProviderEvent::TurnEnded { how: Ended::Finished, .. }]));
    let body = talk.send("/pdf a.pdf".into()).remove(0).body.unwrap();
    assert_eq!((&body["skills"], &body["text"]), (&json!([{ "id": "pdf" }]), &json!("a.pdf")));
    let body = talk.send("/tmp/a is odd".into()).remove(0).body.unwrap();
    assert_eq!(body["text"], "/tmp/a is odd");
}

#[test]
fn a_conversation_is_compacted_when_asked() {
    let mut talk = ready();
    assert_eq!(talk.send(COMPACT.into())[0].path, "/api/session/ses_1/compact");
    tell(&mut talk, "session.execution.started", json!({}));
    assert_eq!(tell(&mut talk, "session.compaction.started", json!({})).events, [ProviderEvent::Working]);
    let step = tell(&mut talk, "session.compaction.ended", json!({ "text": "…" }));
    assert!(
        matches!(&step.events[..], [ProviderEvent::Item { kind: ItemKind::Notice { text }, .. }] if text == COMPACTED)
    );
    let step = tell(&mut talk, "session.execution.succeeded", json!({}));
    assert!(matches!(&step.events[..], [ProviderEvent::TurnEnded { how: Ended::Finished, .. }]));
}

#[test]
fn what_is_added_to_a_turn_steers_it() {
    let mut talk = working();
    let image = Image { path: r"C:\a b\c.png".into(), media: "image/png", data: Blob(Vec::new()) };
    let body =
        talk.steer(Prompt { images: vec![image], ..Prompt::from("also this") }).remove(0).body.unwrap();
    assert_eq!(body["delivery"], "steer");
    assert_eq!(body["files"][0]["uri"], "file:///C:/a%20b/c.png");
    assert_eq!(tell(&mut talk, "session.inbox.delivered", json!({ "inboxID": "msg_x" })).events, []);
}

#[test]
fn trouble_is_told_once_and_kept_current() {
    let mut talk = working();
    let trouble = |attempt: u64| json!({ "attempt": attempt, "error": { "message": "overloaded" } });
    let first = tell(&mut talk, "session.retry.scheduled", trouble(1)).events;
    let second = tell(&mut talk, "session.retry.scheduled", trouble(2)).events;
    let [ProviderEvent::Item { id, .. }] = first[..] else { panic!("{first:?}") };
    let text = "Trying again, attempt 2: overloaded".into();
    assert_eq!(second, [ProviderEvent::Item { id, kind: ItemKind::Notice { text } }]);
}

/// A subagent that goes on in the background, with a command that runs. The agent itself is done.
fn left_behind() -> (Talk, ItemId) {
    let mut talk = working();
    let input = json!({ "agent": "explore", "description": "Look around", "prompt": "Look" });
    begin(&mut talk, "ses_1", "c", "subagent", input);
    let metadata = json!({ "sessionID": "ses_2", "status": "running" });
    tell(&mut talk, "session.tool.success", json!({ "id": "c", "content": [], "metadata": metadata }));
    tell(&mut talk, "session.execution.started", json!({ "sessionID": "ses_2" }));
    let call = json!({ "sessionID": "ses_2", "id": "d", "name": "shell" });
    let step = tell(&mut talk, "session.tool.input.started", call);
    let ProviderEvent::Item { id, .. } = step.events[0] else { panic!("{step:?}") };
    let step = tell(&mut talk, "session.execution.succeeded", json!({}));
    assert!(matches!(step.events.last(), Some(ProviderEvent::TurnEnded { .. })), "{step:?}");
    (talk, id)
}

#[test]
fn a_subagent_tells_how_its_steps_end_after_the_turn() {
    let (mut talk, id) = left_behind();
    let error = json!({ "type": "unknown", "message": "No such file" });
    let failed = json!({ "sessionID": "ses_2", "id": "d", "error": error });
    let step = tell(&mut talk, "session.tool.failed", failed);
    assert!(matches!(step.events[0], ProviderEvent::Item { id: it, .. } if it == id));
    let it = tool(&step.events[0]);
    assert_eq!((it.state, it.output.as_str()), (ToolState::Failed, "No such file"));

    // One that the user does not allow is no mistake, also if the turn ends in between.
    let (mut talk, _) = left_behind();
    let source = json!({ "type": "tool", "id": "d" });
    let asked = json!({ "id": "per_1", "sessionID": "ses_2", "action": "shell", "resources": ["ls"], "source": source });
    tell(&mut talk, "permission.asked", asked);
    talk.answer("per_1", &Answer::Deny { reason: String::new() });
    tell(&mut talk, "session.execution.succeeded", json!({}));
    let failed = json!({ "sessionID": "ses_2", "id": "d", "error": { "message": "Refused" } });
    let step = tell(&mut talk, "session.tool.failed", failed);
    assert_eq!(tool(&step.events[0]).state, ToolState::Cancelled);
}

#[test]
fn a_subagent_that_wakes_up_goes_on_in_the_background_again() {
    let (mut talk, _) = left_behind();
    let of_child = || json!({ "sessionID": "ses_2" });
    let step = tell(&mut talk, "session.execution.succeeded", of_child());
    assert_eq!(step.events, [ProviderEvent::Background(Vec::new())]);
    let step = tell(&mut talk, "session.execution.started", of_child());
    let [ProviderEvent::Background(now)] = &step.events[..] else { panic!("{step:?}") };
    assert_eq!((now[0].id.as_str(), now[0].call.as_deref()), ("ses_2", Some("c")));
    tell(&mut talk, "session.execution.succeeded", of_child());
    assert!(!talk.busy());
}
