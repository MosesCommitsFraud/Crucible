#![allow(clippy::unwrap_used)]

use crucible_agent::prompt::Image;
use crucible_proto::{Blob, Mode, RequestKind, ToolClass};

use super::*;

fn spec(mode: Mode) -> SessionSpec {
    SessionSpec {
        thread: "t".into(),
        workdir: std::env::temp_dir(),
        from: None,
        native: None,
        model: Some("spark".into()),
        effort: Some("high".into()),
        extras: Default::default(),
        mode,
        off: Vec::new(),
        crucible: None,
        servers: Vec::new(),
        asks_to_compact: false,
        goal: None,
        unsigned: false,
        note: String::new(),
    }
}

/// Muse's side of a conversation, by hand.
struct Talk {
    muse: Translator,
    said: Vec<Value>,
    events: Vec<ProviderEvent>,
}

impl Talk {
    fn new(spec: SessionSpec) -> Self {
        let mut talk = Self { muse: Translator::new(spec), said: Vec::new(), events: Vec::new() };
        let lines = talk.muse.start();
        talk.note(lines);
        talk
    }

    /// One that is ready for messages.
    fn ready(mode: Mode) -> Self {
        let mut talk = Self::new(spec(mode));
        talk.greeted();
        let session = talk.session();
        talk.answers("session/start", session);
        talk.answers("skill/list", json!({ "skills": [{ "selector": "tidy", "description": "Tidies up" }] }));
        talk
    }

    fn greeted(&mut self) -> Option<String> {
        self.answers(
            "initialize",
            json!({ "schema": { "version": 1 }, "grantedCapabilities": ["sessionMcp"] }),
        )
    }

    fn session(&self) -> Value {
        json!({ "session": { "sessionId": self.muse.native, "modelId": "spark" } })
    }

    fn note(&mut self, lines: Vec<String>) {
        self.said.extend(lines.iter().map(|it| serde_json::from_str::<Value>(it).unwrap()));
    }

    fn take(&mut self, step: Step) -> Option<String> {
        self.note(step.replies);
        self.events.extend(step.events);
        step.fatal
    }

    fn hears(&mut self, line: &Value) -> Option<String> {
        let step = self.muse.read(&line.to_string());
        self.take(step)
    }

    fn tells(&mut self, method: &str, mut params: Value) -> Option<String> {
        params["sessionId"] = self.muse.native.as_str().into();
        self.hears(&json!({ "jsonrpc": "2.0", "method": method, "params": params }))
    }

    fn item(&mut self, what: &str, item: Value) {
        self.tells(&format!("item/{what}"), json!({ "item": item }));
    }

    fn asked(&mut self, method: &str) -> Value {
        let at = self.said.iter().position(|it| it["method"] == method);
        self.said.remove(at.unwrap_or_else(|| panic!("no {method} in {:?}", self.said)))
    }

    fn answers(&mut self, method: &str, result: Value) -> Option<String> {
        let id = self.asked(method)["id"].take();
        self.hears(&json!({ "jsonrpc": "2.0", "id": id, "result": result }))
    }

    fn refuses(&mut self, method: &str, error: &str) -> Option<String> {
        let id = self.asked(method)["id"].take();
        self.hears(&json!({ "jsonrpc": "2.0", "id": id, "error": { "code": 1, "message": error } }))
    }

    fn sends(&mut self, text: &str) {
        let lines = self.muse.send(text.into());
        self.note(lines);
    }

    fn turn(&self) -> String {
        self.muse.turn.as_ref().unwrap().native.clone().unwrap()
    }

    fn begins(&mut self) -> String {
        let turn = self.turn();
        self.answers("turn/start", json!({ "turnId": turn, "disposition": "started" }));
        self.tells("turn/started", json!({ "turnId": turn }));
        turn
    }

    fn ends(&mut self, turn: &str) {
        self.tells("turn/completed", json!({ "turnId": turn, "terminal": "completed" }));
    }

    /// Plays a recorded session. What was sent then is sent again.
    fn replay(recorded: &str, mode: Mode) -> Self {
        let mut talk = Self::ready(mode);
        for line in recorded.lines() {
            let line: Value = serde_json::from_str(line).unwrap();
            if let Some(session) = line["session"].as_str() {
                session.clone_into(&mut talk.muse.native);
            } else if let Some(words) = line["user"].as_str() {
                talk.sends(words);
                talk.muse.turn.as_mut().unwrap().native = line["turn"].as_str().map(str::to_owned);
            } else if line["interrupts"].is_string() {
                let lines = talk.muse.interrupt();
                talk.note(lines);
                assert_eq!(talk.asked("turn/interrupt")["params"]["turnId"], line["interrupts"]);
            } else if let Some(choice) = line["decides"].as_str() {
                let native = talk.opened().last().unwrap().0.clone();
                let deny = Answer::Deny { reason: String::new() };
                let lines = talk.muse.answer(&native, if choice == "abort" { &deny } else { &Answer::Allow });
                talk.note(lines);
                assert_eq!(talk.asked("approval/decide")["params"]["choiceId"], choice);
            } else {
                assert_eq!(talk.hears(&line), None);
            }
        }
        talk
    }

    fn opened(&self) -> Vec<(&String, &RequestKind)> {
        let opened = self.events.iter().filter_map(|it| match it {
            ProviderEvent::RequestOpened { native, kind, .. } => Some((native, kind)),
            _ => None,
        });
        opened.collect()
    }

    fn ended(&self) -> Vec<(&Ended, Usage)> {
        let how = self.events.iter().filter_map(|it| match it {
            ProviderEvent::TurnEnded { how, usage } | ProviderEvent::OwnTurnEnded { how, usage, .. } => {
                Some((how, usage.clone().unwrap()))
            }
            _ => None,
        });
        how.collect()
    }

    /// The items as they were last.
    fn items(&self) -> Vec<ItemKind> {
        let mut items: Vec<(ItemId, ItemKind)> = Vec::new();
        for event in &self.events {
            match event {
                ProviderEvent::Item { id, kind } => match items.iter_mut().find(|it| it.0 == *id) {
                    Some(item) => item.1 = kind.clone(),
                    None => items.push((*id, kind.clone())),
                },
                ProviderEvent::Append { id, text: more } => {
                    match &mut items.iter_mut().find(|it| it.0 == *id).unwrap().1 {
                        ItemKind::Text { text } | ItemKind::Thinking { text, .. } => text.push_str(more),
                        other => panic!("{other:?}"),
                    }
                }
                _ => {}
            }
        }
        items.into_iter().map(|it| it.1).collect()
    }

    fn texts(&self) -> Vec<String> {
        let texts = self.items().into_iter().filter_map(|it| match it {
            ItemKind::Text { text } => Some(text),
            _ => None,
        });
        texts.collect()
    }

    fn tools(&self) -> Vec<crucible_proto::Tool> {
        let tools = self.items().into_iter().filter_map(|it| match it {
            ItemKind::Tool(tool) => Some(tool),
            _ => None,
        });
        tools.collect()
    }

    fn background(&self) -> usize {
        let last = self.events.iter().rev().find_map(|it| match it {
            ProviderEvent::Background(all) => Some(all.len()),
            _ => None,
        });
        last.unwrap_or(0)
    }
}

#[test]
fn it_asks_before_it_runs_something() {
    let talk = Talk::replay(include_str!("../../fixtures/permission.ndjson"), Mode::Supervised);
    let opened = talk.opened();
    // Each comes twice, as a question and as a message.
    assert_eq!(opened.len(), 2);
    let RequestKind::Permission { class, title, .. } = opened[0].1 else { panic!() };
    assert_eq!((class, title.as_str()), (&ToolClass::Command, "touch muse-approved.txt"));
    assert_eq!(talk.texts(), ["DONE", "REJECTED"]);
    let tools = talk.tools();
    assert_eq!((tools.len(), tools[0].state), (1, ToolState::Done));
    let ended = talk.ended();
    assert!(ended.len() == 2 && ended.iter().all(|it| *it.0 == Ended::Finished));
    // The cost is told for the whole session, the tokens include those it had seen before.
    assert_eq!(ended[1].1.input, 33401 - 33009 + 33631 - 33393);
    assert!((ended[1].1.cost.unwrap() - (0.0036950980000000004 - 0.0034470940000000004)).abs() < 1e-9);
}

#[test]
fn a_helper_asks_and_its_words_are_not_the_answer() {
    let talk = Talk::replay(include_str!("../../fixtures/helper.ndjson"), Mode::Supervised);
    assert_eq!(talk.opened().len(), 1);
    assert_eq!(talk.texts(), ["Written"]);
    let tools = talk.tools();
    let helper = tools.iter().find(|it| it.class == ToolClass::Task).unwrap();
    assert_eq!((helper.title.as_str(), helper.state), ("runner", ToolState::Done));
    assert!(!helper.output.is_empty() && !tools.iter().any(|it| it.name == "subagent_spawn"));
    assert_eq!((talk.background(), talk.muse.busy()), (0, false));
    let thought = talk.items().into_iter().filter_map(|it| match it {
        ItemKind::Thinking { text, done } => Some((text.matches("\n\n").count(), done)),
        _ => None,
    });
    assert_eq!(thought.collect::<Vec<_>>(), [(0, true), (1, true)]);
}

#[test]
fn helpers_are_stopped_with_the_turn() {
    let talk = Talk::replay(include_str!("../../fixtures/stopped.ndjson"), Mode::Full);
    assert_eq!(*talk.ended()[0].0, Ended::Stopped);
    assert_eq!(talk.tools().iter().map(|it| it.state).collect::<Vec<_>>(), [ToolState::Cancelled]);
    assert!(!talk.muse.busy());
}

#[test]
fn a_workflow_goes_on_after_the_turn() {
    let recorded = include_str!("../../fixtures/workflow.ndjson");
    let talk = Talk::replay(recorded, Mode::Full);
    let events = talk.events.iter().filter_map(|it| match it {
        ProviderEvent::Background(all) => Some(all.len()),
        ProviderEvent::OwnTurn { .. } => Some(10),
        ProviderEvent::OwnTurnEnded { .. } => Some(20),
        _ => None,
    });
    assert_eq!(events.collect::<Vec<_>>(), [1, 0, 10, 20]);
    assert_eq!(talk.texts(), ["The workflow with `ping` and `pong` agents is complete."]);
    assert_eq!(talk.tools()[0].title, "ping-pong");
    assert!(!talk.muse.busy());

    // Stopped by its own name.
    let half = recorded.find("turn/completed").unwrap();
    let end = half + recorded[half..].find('\n').unwrap();
    let mut talk = Talk::replay(&recorded[..end], Mode::Full);
    assert!(talk.muse.busy());
    let native = talk.muse.beyond[0].id.clone();
    let lines = talk.muse.stop_background(&native);
    talk.note(lines);
    let stop = talk.asked("workflow/cancel");
    assert!(stop["params"]["workflowRunId"].as_str().unwrap().starts_with("workflow-run"));
}

#[test]
fn a_session_begins_with_its_settings() {
    let mut given = spec(Mode::Automatic);
    let server = crucible_proto::McpSetup {
        name: "far".into(),
        project: None,
        command: String::new(),
        args: Vec::new(),
        env: Vec::new(),
        url: Some("https://example.org/mcp".into()),
        token: None,
        ..crucible_proto::McpSetup::default()
    };
    given.servers = vec![server.clone()];
    let mut talk = Talk::new(given);
    talk.sends("/tidy the attic");
    assert_eq!(talk.greeted(), None);
    let start = talk.said.iter().find(|it| it["method"] == "session/start").unwrap()["params"].clone();
    assert_eq!(
        (&start["permissionProfile"], &start["approvalMode"]),
        (&json!(":auto-review"), &json!("promptUnmatched"))
    );
    assert_eq!(start["config"]["mcpServers"]["far"]["transport"], "streamableHttp");
    assert_eq!(start["modelId"], "spark");
    let session = talk.session();
    talk.answers("session/start", session);
    // Whether it begins with a skill is only known with the skills.
    assert!(!talk.said.iter().any(|it| it["method"] == "turn/start"));
    talk.answers("skill/list", json!({ "skills": [{ "selector": "tidy", "displayName": "Tidy" }] }));
    let turn = talk.asked("turn/start");
    let skill = json!({ "type": "skill", "selector": "tidy", "arguments": "the attic" });
    assert_eq!((&turn["params"]["input"][0], &turn["params"]["reasoningEffort"]), (&skill, &json!("high")));

    // An older one takes no servers, and nothing would say so.
    let mut talk = Talk::new(SessionSpec { servers: vec![server.clone()], ..spec(Mode::Supervised) });
    assert!(talk.answers("initialize", json!({ "schema": { "version": 1 } })).unwrap().contains("too old"));
    let mut talk = Talk::new(spec(Mode::Supervised));
    assert!(
        talk.answers("initialize", json!({ "schema": { "version": 2 } }))
            .unwrap()
            .contains("another version")
    );
    // One that only looks gets none.
    let mut talk = Talk::new(SessionSpec { servers: vec![server], ..spec(Mode::ReadOnly) });
    assert_eq!(talk.answers("initialize", json!({ "schema": { "version": 1 } })), None);
    assert!(talk.asked("session/start")["params"]["config"].is_null());
}

#[test]
fn a_session_goes_on_with_todays_settings() {
    let mut talk = Talk::new(SessionSpec { native: Some("s".into()), ..spec(Mode::Full) });
    talk.sends("on");
    talk.greeted();
    talk.answers("session/resume", json!({ "session": { "sessionId": "s", "modelId": "old" } }));
    assert!(!talk.said.iter().any(|it| it["method"] == "turn/start"));
    assert_eq!(talk.asked("session/setModel")["params"]["model"]["modelId"], "spark");
    // The order of the answers does not matter.
    talk.hears(&json!({ "id": 4, "result": {} }));
    assert_eq!(talk.asked("session/setApprovalMode")["params"]["mode"], "allowAll");
    talk.hears(&json!({ "id": 3, "result": {} }));
    talk.answers("skill/list", json!({ "skills": [] }));
    let turn = talk.begins();
    talk.tells(
        "session/tokenUsage",
        json!({ "turnId": turn, "usage": {}, "cumulative": { "cost": { "usd": 5.0 } } }),
    );
    talk.ends(&turn);
    // What it cost before is not known, so nothing is said.
    assert_eq!(talk.ended()[0].1.cost, None);
    talk.sends("more");
    let turn = talk.begins();
    talk.tells(
        "session/tokenUsage",
        json!({ "turnId": turn, "usage": {}, "cumulative": { "cost": { "usd": 6.0 } } }),
    );
    talk.ends(&turn);
    assert_eq!(talk.ended()[1].1.cost, Some(1.0));

    let mut talk = Talk::new(SessionSpec { native: Some("s".into()), ..spec(Mode::Full) });
    talk.greeted();
    assert_eq!(talk.refuses("session/resume", "No such session").as_deref(), Some("No such session"));
}

#[test]
fn a_command_of_several_parts_asks_for_each() {
    let mut talk = Talk::ready(Mode::Supervised);
    talk.sends("go");
    let turn = talk.begins();
    let choice = |id: &str, decision: &str| json!({ "choiceId": id, "decision": decision, "scope": "once", "acceptsFeedback": true });
    let mut about = json!({ "approvalId": "a", "turnId": turn, "toolName": "bash", "rawArgs": "{}",
        "currentRequirementId": { "approvalId": "a", "sourceIndex": 0 },
        "availableChoices": [choice("yes", "approved"), choice("no", "denied"), choice("stop", "abort")],
        "subject": { "kind": "shell", "command": "a && b" } });
    talk.tells("approval/requested", about.clone());
    talk.tells("approval/requested", about.clone());
    let lines = talk.muse.answer("a", &Answer::Allow);
    talk.note(lines);
    assert_eq!(talk.asked("approval/decide")["params"]["requirementId"]["sourceIndex"], 0);
    // The same again changes nothing.
    talk.tells("approval/updated", about.clone());
    assert_eq!(talk.opened().len(), 1);
    about["currentRequirementId"]["sourceIndex"] = 1.into();
    talk.tells("approval/updated", about);
    assert_eq!(talk.opened().len(), 2);
    let lines = talk.muse.answer("a", &Answer::Deny { reason: "not that".into() });
    talk.note(lines);
    let no = talk.asked("approval/decide");
    assert_eq!((&no["params"]["choiceId"], &no["params"]["feedback"]), (&json!("no"), &json!("not that")));
    assert_eq!(no["params"]["requirementId"]["sourceIndex"], 1);
}

#[test]
fn a_helper_is_allowed_what_the_session_is() {
    let about = |turn: &str| {
        json!({ "approvalId": "a", "turnId": turn, "toolName": "bash", "subagentOrigin": { "subagentId": "h" },
            "currentRequirementId": { "approvalId": "a", "sourceIndex": 0 },
            "availableChoices": [{ "choiceId": "yes", "decision": "approved", "scope": "once" },
                { "choiceId": "no", "decision": "abort", "scope": "once" }],
            "subject": { "kind": "shell", "command": "ls" } })
    };
    for (mode, choice) in [(Mode::Full, "yes"), (Mode::ReadOnly, "no")] {
        let mut talk = Talk::ready(mode);
        talk.tells("approval/requested", about("child"));
        assert_eq!(talk.asked("approval/decide")["params"]["choiceId"], choice);
        assert!(talk.opened().is_empty() && talk.muse.turn.is_none());
    }
    // Outside a turn it gets one, so that the user sees it.
    let mut talk = Talk::ready(Mode::Supervised);
    talk.tells("approval/requested", about("child"));
    assert_eq!(talk.opened().len(), 1);
    let lines = talk.muse.answer("a", &Answer::Allow);
    talk.note(lines);
    assert!(talk.ended().is_empty());
    talk.tells("approval/resolved", json!({ "approvalId": "a" }));
    assert_eq!(*talk.ended()[0].0, Ended::Finished);
}

#[test]
fn questions_are_answered_in_its_words() {
    let mut talk = Talk::ready(Mode::Full);
    talk.sends("go");
    let turn = talk.begins();
    let option = |label: &str| json!({ "label": label, "description": "" });
    let question = |id: &str, mode: &str| {
        json!({ "id": id, "header": id, "question": "Which?", "options": [option("A"), option("B")],
            "selection": { "mode": mode } })
    };
    let asked = json!({ "sessionId": talk.muse.native, "userInputId": "u", "turnId": turn,
        "questions": [question("1", "single"), question("2", "multiple"), question("3", "single"), question("4", "single")] });
    talk.hears(&json!({ "jsonrpc": "2.0", "id": 9, "method": "userInput/request", "params": asked }));
    assert_eq!(talk.said.pop().unwrap(), json!({ "jsonrpc": "2.0", "id": 9, "result": {} }));
    let RequestKind::Question { questions } = talk.opened()[0].1 else { panic!() };
    assert!(questions.len() == 4 && questions[1].multiple && !questions[0].multiple);
    let choices = [vec!["A"], vec!["A", "B", "and C"], vec!["my own"], vec![]];
    let choices = choices.map(|it| it.into_iter().map(str::to_owned).collect()).into();
    let lines = talk.muse.answer("u", &Answer::Choices { choices });
    talk.note(lines);
    assert_eq!(
        talk.asked("userInput/answer")["params"]["answers"],
        json!([
            { "questionId": "1", "selectedLabel": "A" },
            { "questionId": "2", "selectedLabels": ["A", "B"], "note": "and C" },
            { "questionId": "3", "freeText": "my own" },
            { "questionId": "4", "freeText": "No answer" },
        ])
    );
}

#[test]
fn a_message_joins_the_running_turn() {
    let mut talk = Talk::ready(Mode::Full);
    talk.sends("/tidy the attic");
    let input = talk.said.last().unwrap()["params"]["input"].clone();
    assert_eq!(input, json!([{ "type": "skill", "selector": "tidy", "arguments": "the attic" }]));
    let turn = talk.begins();
    let image = Image { path: "/i.png".into(), media: "image/png", data: Blob(vec![0]) };
    let lines = talk.muse.steer(Prompt { images: vec![image], ..Prompt::from("look") });
    talk.note(lines);
    let steer = talk.said.last().unwrap()["params"].clone();
    assert_eq!((&steer["expectedTurnId"], &steer["input"][1]["base64Data"]), (&json!(turn), &json!("AA==")));
    // It came too late, so it gets a turn of its own.
    talk.refuses("turn/steer", "no such turn");
    let own = talk.asked("turn/start")["params"].clone();
    assert_eq!(own["input"][0]["text"], "look");
    talk.ends(&turn);
    talk.tells("turn/started", json!({ "turnId": own["commandId"] }));
    assert!(talk.events.iter().any(|it| matches!(it, ProviderEvent::OwnTurn { .. })));
}

#[test]
fn a_turn_of_its_own_ends_within_the_users() {
    let mut talk = Talk::ready(Mode::Full);
    talk.tells("turn/started", json!({ "turnId": "own" }));
    talk.sends("go");
    talk.item(
        "completed",
        json!({ "itemId": "1", "kind": "agentMessage", "turnId": "own", "revision": 1,
        "status": "completed", "text": "first" }),
    );
    talk.ends("own");
    assert!(talk.ended().is_empty());
    let turn = talk.begins();
    talk.ends(&turn);
    assert_eq!((talk.texts(), talk.ended().len()), (vec!["first".to_owned()], 1));
}

#[test]
fn compacting_is_a_turn() {
    let mut talk = Talk::ready(Mode::Full);
    talk.sends(COMPACT);
    talk.answers("session/compact", json!({ "status": "accepted" }));
    let item = |status: &str, outcome: &str| {
        json!({ "itemId": "c", "kind": "compaction", "revision": if status == "completed" { 2 } else { 1 },
            "status": status, "outcome": outcome, "turnId": null })
    };
    talk.item("started", item("inProgress", ""));
    talk.item("completed", item("completed", "compacted"));
    assert_eq!(*talk.ended()[0].0, Ended::Finished);
    assert!(matches!(&talk.items()[..], [ItemKind::Notice { text }] if text == COMPACTED));
    talk.sends(COMPACT);
    talk.answers("session/compact", json!({ "status": "noop", "reason": "too short" }));
    assert_eq!(*talk.ended()[1].0, Ended::Failed("too short".into()));
}

#[test]
fn a_stop_does_not_wait_forever() {
    let mut talk = Talk::ready(Mode::Full);
    talk.sends("go");
    talk.begins();
    let lines = talk.muse.interrupt();
    talk.note(lines);
    assert!(talk.muse.due().is_some() && talk.muse.wake().events.is_empty());
    talk.muse.ending = Some(Instant::now());
    let step = talk.muse.wake();
    talk.take(step);
    assert_eq!(*talk.ended()[0].0, Ended::Stopped);

    // Stopped before it was open.
    let mut talk = Talk::new(spec(Mode::Full));
    talk.sends("go");
    let lines = talk.muse.interrupt();
    assert!(lines.is_empty());
    talk.greeted();
    let session = talk.session();
    talk.answers("session/start", session);
    talk.answers("skill/list", json!({ "skills": [] }));
    assert_eq!(*talk.ended()[0].0, Ended::Stopped);
    assert!(!talk.said.iter().any(|it| it["method"] == "turn/start"));
}

#[test]
fn limits_and_todos_are_shown() {
    let mut talk = Talk::ready(Mode::Full);
    talk.sends("go");
    let turn = talk.begins();
    talk.hears(&json!({ "method": "usage/changed", "params": {
        "window": { "usedPercent": 25, "windowDurationMins": 300, "resetsAtMs": 7 },
        "weekly": { "usedPercent": 100, "resetsAtMs": 8 } } }));
    talk.tells(
        "session/todoListChanged",
        json!({ "items": [
        { "text": "One", "status": "completed" }, { "text": "Two", "status": "inProgress" },
        { "text": "Three", "status": "cancelled" },
    ] }),
    );
    talk.tells("session/contextUsage", json!({ "usedTokens": 10, "windowTokens": 100 }));
    talk.ends(&turn);
    assert_eq!(talk.tools()[0].class, ToolClass::Todo);
    let ended = talk.ended();
    let limits: Vec<_> =
        ended[0].1.limits.iter().map(|it| (it.window.as_str(), it.lasts, it.used, it.reached)).collect();
    assert_eq!(
        limits,
        [("five_hour", Some(18_000_000), Some(0.25), false), ("seven_day", Some(7 * DAY), Some(1.0), true)]
    );
    assert_eq!(ended[0].1.context, Some(Context { used: 10, size: Some(100), compacts: None }));
}
