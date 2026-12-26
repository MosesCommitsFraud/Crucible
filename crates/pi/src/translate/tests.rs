#![allow(clippy::unwrap_used)]

use crucible_agent::prompt::Image;
use crucible_proto::{Blob, Mode, Point, RequestKind, ToolClass};

use super::*;

fn spec(mode: Mode) -> SessionSpec {
    SessionSpec {
        thread: "t".into(),
        workdir: std::env::temp_dir(),
        from: None,
        native: None,
        model: None,
        effort: None,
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

/// Pi's side of a conversation, by hand.
struct Talk {
    pi: Translator,
    said: Vec<Value>,
    events: Vec<ProviderEvent>,
}

impl Talk {
    fn new(spec: SessionSpec) -> Self {
        let mut talk = Self { pi: Translator::new(spec), said: Vec::new(), events: Vec::new() };
        let lines = talk.pi.start();
        talk.note(lines);
        talk
    }

    /// One that is ready for messages.
    fn ready(mode: Mode) -> Self {
        let mut talk = Self::new(spec(mode));
        talk.greeted();
        talk
    }

    fn greeted(&mut self) {
        self.answers("get_state", state(false));
        self.answers(
            "get_available_models",
            json!({ "models": [
            { "provider": "p", "id": "a/b", "name": "B", "contextWindow": 100 },
        ] }),
        );
        self.answers(
            "get_commands",
            json!({ "commands": [
            { "name": "skill:tidy", "description": "Tidies up", "source": "skill" },
            { "name": "compact" },
        ] }),
        );
        self.answers("get_entries", json!({ "entries": [], "leafId": "start" }));
    }

    fn note(&mut self, lines: Vec<String>) {
        self.said.extend(lines.iter().map(|it| serde_json::from_str::<Value>(it).unwrap()));
    }

    fn take(&mut self, step: Step) -> Option<String> {
        self.note(step.replies);
        self.events.extend(step.events);
        step.fatal
    }

    fn hears(&mut self, line: Value) -> Option<String> {
        let step = self.pi.read(&line.to_string());
        self.take(step)
    }

    fn asked(&mut self, kind: &str) -> Value {
        let at = self.said.iter().position(|it| it["type"] == kind);
        self.said.remove(at.unwrap_or_else(|| panic!("no {kind} in {:?}", self.said)))
    }

    fn answers(&mut self, kind: &str, data: Value) -> Option<String> {
        let id = self.asked(kind)["id"].take();
        self.hears(json!({ "type": "response", "id": id, "command": kind, "success": true, "data": data }))
    }

    fn refuses(&mut self, kind: &str, error: &str) -> Option<String> {
        let id = self.asked(kind)["id"].take();
        self.hears(json!({ "type": "response", "id": id, "command": kind, "success": false, "error": error }))
    }

    fn sends(&mut self, text: &str) {
        let lines = self.pi.send(text.into());
        self.note(lines);
    }

    fn begins(&mut self) {
        self.answers("prompt", json!({ "disposition": "started" }));
        self.hears(json!({ "type": "agent_start" }));
    }

    fn settles(&mut self) {
        self.hears(json!({ "type": "agent_settled" }));
        self.answers("get_state", state(false));
        self.answers("get_entries", json!({ "entries": [], "leafId": "end" }));
    }

    fn writes(&mut self, text: &str) {
        self.hears(json!({ "type": "message_update", "assistantMessageEvent":
            { "type": "text_delta", "contentIndex": 0, "delta": text } }));
    }

    fn ended(&self) -> Vec<&Ended> {
        let how = self.events.iter().filter_map(|it| match it {
            ProviderEvent::TurnEnded { how, .. } => Some(how),
            _ => None,
        });
        how.collect()
    }

    fn requests(&self) -> Vec<(&str, &RequestKind)> {
        let opened = self.events.iter().filter_map(|it| match it {
            ProviderEvent::RequestOpened { native, kind, .. } => Some((native.as_str(), kind)),
            _ => None,
        });
        opened.collect()
    }

    fn asks_for(&mut self, id: &str, tool: &str, input: Value) {
        let about = json!({ "crucible": { "call": "c", "tool": tool, "input": input, "builtin": true } });
        self.hears(json!({ "type": "extension_ui_request", "id": id, "method": "confirm",
            "title": "Crucible", "message": about.to_string() }));
    }
}

fn state(busy: bool) -> Value {
    json!({ "model": { "provider": "p", "id": "x", "contextWindow": 50 }, "thinkingLevel": "off",
        "sessionFile": "/s/one.jsonl", "isStreaming": busy, "isCompacting": false, "pendingMessageCount": 0 })
}

fn notices(events: &[ProviderEvent]) -> Vec<&str> {
    let notices = events.iter().filter_map(|it| match it {
        ProviderEvent::Item { kind: ItemKind::Notice { text }, .. } => Some(text.as_str()),
        _ => None,
    });
    notices.collect()
}

/// Plays a session that was recorded with the real program.
fn replay(recording: &str) -> Vec<ProviderEvent> {
    let model = "openrouter/deepseek/deepseek-v4-flash".to_owned();
    let mut talk =
        Talk::new(SessionSpec { model: Some(model), effort: Some("high".into()), ..spec(Mode::Full) });
    for line in recording.lines() {
        let mut line: Value = serde_json::from_str(line).unwrap();
        if let Some(kind) = line["user"].as_str() {
            let text = line["text"].as_str().unwrap();
            talk.sends(&if kind == "compact" { format!("{COMPACT} {text}") } else { text.to_owned() });
            continue;
        }
        if line["type"] == "response" {
            let Some(at) = talk.said.iter().position(|it| it["type"] == line["command"]) else { continue };
            line["id"] = talk.said.remove(at)["id"].take();
        }
        assert_eq!(talk.hears(line), None);
    }
    // The recording asked for no commands.
    talk.asked("get_commands");
    assert_eq!(talk.said, Vec::<Value>::new());
    talk.events
}

fn texts(events: &[ProviderEvent]) -> Vec<String> {
    let mut texts: Vec<(ItemId, String)> = Vec::new();
    for event in events {
        match event {
            ProviderEvent::Item { id, kind: ItemKind::Text { text } } => {
                match texts.iter_mut().find(|it| it.0 == *id) {
                    Some(it) => it.1.clone_from(text),
                    None => texts.push((*id, text.clone())),
                }
            }
            ProviderEvent::Append { id, text } => {
                if let Some(it) = texts.iter_mut().find(|it| it.0 == *id) {
                    it.1.push_str(text);
                }
            }
            _ => {}
        }
    }
    texts.into_iter().map(|it| it.1).collect()
}

#[test]
fn a_recorded_session_is_compacted_and_goes_on() {
    let events = replay(include_str!("../../fixtures/compaction.ndjson"));
    assert_eq!(texts(&events)[0], "compaction marker stored");
    assert!(texts(&events).last().unwrap().contains("compaction-marker-4Z7Q"));
    let ends: Vec<_> = events
        .iter()
        .filter_map(|it| match it {
            ProviderEvent::TurnEnded { how, usage } => Some((how, usage.clone().unwrap())),
            _ => None,
        })
        .collect();
    assert_eq!(ends.len(), 6);
    assert!(matches!(ends[1].0, Ended::Failed(it) if it.contains("too small")), "{:?}", ends[1]);
    assert!(ends.iter().enumerate().all(|(at, it)| at == 1 || *it.0 == Ended::Finished));
    assert_eq!((ends[0].1.input, ends[0].1.output), (1803, 36));
    assert!(ends[0].1.cost.is_some_and(|it| it > 0.0));
    assert_eq!(ends[0].1.context, Some(Context { used: 1839, size: Some(1_048_576), compacts: None }));
    assert_eq!(ends[4].1.context.unwrap().used, 1890);
    assert_eq!(notices(&events), [COMPACTED]);
    assert_eq!(events.iter().filter(|it| matches!(it, ProviderEvent::Reached { .. })).count(), 6);
}

#[test]
fn what_an_extension_says_too_late_is_left_out() {
    let events = replay(include_str!("../../fixtures/late.ndjson"));
    assert_eq!(texts(&events), ["first fixture turn complete", "second fixture turn complete"]);
    assert!(notices(&events).is_empty());
    assert!(!events.iter().any(|it| matches!(it, ProviderEvent::OwnTurn { .. })));
}

#[test]
fn settings_are_made_before_the_first_message() {
    let wanted = SessionSpec { model: Some("p/a/b".into()), effort: Some("off".into()), ..spec(Mode::Full) };
    let mut talk = Talk::new(wanted);
    talk.sends("hello");
    talk.greeted();
    let model = talk.said.last().unwrap();
    assert_eq!((&model["provider"], &model["modelId"]), (&json!("p"), &json!("a/b")));
    talk.answers("set_model", json!({ "provider": "p", "id": "a/b", "contextWindow": 100 }));
    // It was off before, but a model brings its own.
    assert_eq!(talk.said.last().unwrap()["level"], "off");
    assert!(!talk.events.iter().any(|it| matches!(it, ProviderEvent::Session { .. })));
    talk.answers("set_thinking_level", Value::Null);
    assert_eq!(talk.asked("prompt")["message"], "hello");
    let skills = talk.events.iter().find_map(|it| match it {
        ProviderEvent::Skills(skills) => Some(skills),
        _ => None,
    });
    let skills: Vec<_> = skills.unwrap().iter().map(|it| (it.name.as_str(), it.text.as_str())).collect();
    assert_eq!(skills, [("tidy", "/skill:tidy")]);
}

#[test]
fn a_branch_begins_where_the_turn_ended() {
    let from = Point { native: "/s/one.jsonl".into(), at: "b".into() };
    let entry = |id: &str, parent: &str, role: &str| json!({ "id": id, "parentId": parent, "message": { "role": role } });
    let listed = json!({ "leafId": "c", "entries": [
        entry("a", "", "user"), entry("b", "a", "assistant"), entry("c", "b", "user"),
    ] });
    let mut talk = Talk::new(SessionSpec { from: Some(from.clone()), ..spec(Mode::Full) });
    talk.answers("get_entries", listed.clone());
    assert_eq!(talk.said[0]["entryId"], "c");
    talk.answers("fork", json!({ "text": "", "cancelled": false }));
    talk.greeted();
    assert!(talk.events.iter().any(|it| matches!(it, ProviderEvent::Session { .. })));

    let mut talk = Talk::new(SessionSpec { from: Some(from.clone()), ..spec(Mode::Full) });
    talk.answers("get_entries", listed);
    assert!(talk.answers("fork", json!({ "cancelled": true })).is_some());
    let mut talk = Talk::new(SessionSpec { from: Some(from), ..spec(Mode::Full) });
    assert!(talk.answers("get_entries", json!({ "entries": [] })).is_some());
}

#[test]
fn a_turn_ends_once_nothing_more_comes() {
    let mut talk = Talk::ready(Mode::Full);
    talk.sends("go");
    talk.begins();
    talk.writes("one");
    talk.hears(json!({ "type": "agent_settled" }));
    // Something began before it answered.
    talk.hears(json!({ "type": "agent_start" }));
    talk.answers("get_state", state(false));
    assert!(talk.ended().is_empty() && talk.pi.due().is_none());
    // It says itself that it is busy, so it is asked again.
    talk.hears(json!({ "type": "agent_settled" }));
    talk.answers("get_state", state(true));
    assert!(talk.pi.due().is_some() && talk.ended().is_empty());
    talk.settles();
    assert_eq!(talk.ended(), [&Ended::Finished]);
    assert!(talk.events.iter().any(|it| matches!(it, ProviderEvent::Reached { at } if at == "end")));
    assert_eq!(talk.said, Vec::<Value>::new());
}

#[test]
fn a_command_without_an_answer_ends_the_turn() {
    let mut talk = Talk::ready(Mode::Full);
    talk.sends("/name x");
    talk.answers("prompt", json!({ "disposition": "handled" }));
    talk.answers("get_state", state(false));
    talk.answers("get_entries", json!({ "leafId": "end" }));
    assert_eq!(talk.ended(), [&Ended::Finished]);
    talk.sends("/broken");
    talk.refuses("prompt", "no such command");
    talk.answers("get_entries", Value::Null);
    assert_eq!(talk.ended()[1], &Ended::Failed("no such command".into()));
}

#[test]
fn only_the_last_failure_counts() {
    let failed = |why: &str| {
        json!({ "type": "message_end", "message":
            { "role": "assistant", "content": [], "stopReason": "error", "errorMessage": why } })
    };
    let mut talk = Talk::ready(Mode::Full);
    talk.sends("go");
    talk.begins();
    talk.hears(failed("overloaded"));
    talk.hears(json!({ "type": "message_end", "message":
        { "role": "assistant", "content": [], "stopReason": "stop" } }));
    talk.settles();
    talk.sends("go");
    talk.begins();
    talk.hears(failed("overloaded"));
    talk.hears(json!({ "type": "auto_retry_end", "success": false, "finalError": "gave up" }));
    talk.settles();
    assert_eq!(talk.ended(), [&Ended::Finished, &Ended::Failed("gave up".into())]);
}

#[test]
fn a_stop_leaves_nothing_waiting() {
    let mut talk = Talk::ready(Mode::Supervised);
    talk.sends("go");
    talk.begins();
    talk.hears(json!({ "type": "tool_execution_start", "toolCallId": "c", "toolName": "bash",
        "args": { "command": "sleep 9" } }));
    talk.asks_for("q", "bash", json!({ "command": "sleep 9" }));
    let lines = talk.pi.interrupt();
    talk.note(lines);
    let kinds: Vec<_> = talk.said.iter().map(|it| it["type"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["extension_ui_response", "clear_queue", "abort"]);
    assert_eq!(talk.said[0]["cancelled"], true);
    talk.answers("abort", Value::Null);
    talk.answers("get_state", state(false));
    talk.answers("get_entries", Value::Null);
    assert_eq!(talk.ended(), [&Ended::Stopped]);
    let tool = talk.events.iter().rev().find_map(|it| match it {
        ProviderEvent::Item { kind: ItemKind::Tool(tool), .. } => Some(tool.state),
        _ => None,
    });
    assert_eq!(tool, Some(ToolState::Cancelled));
}

#[test]
fn messages_wait_for_the_end_of_a_compaction() {
    let mut talk = Talk::ready(Mode::Full);
    talk.sends("go");
    talk.begins();
    talk.hears(json!({ "type": "compaction_start", "reason": "threshold" }));
    let lines = talk.pi.steer("more".into());
    assert!(lines.is_empty());
    talk.hears(json!({ "type": "compaction_end", "result": { "summary": "s", "estimatedTokensAfter": 7 } }));
    let more = talk.asked("prompt");
    assert_eq!((&more["message"], &more["streamingBehavior"]), (&json!("more"), &json!("steer")));
    assert_eq!(notices(&talk.events), [COMPACTED]);
    // One it does not take is lost, and the turn goes on.
    talk.said.push(more);
    talk.refuses("prompt", "not now");
    assert_eq!(notices(&talk.events), [COMPACTED, "not now"]);
    assert!(talk.ended().is_empty());
}

#[test]
fn a_stop_does_not_wait_for_a_compaction() {
    let mut talk = Talk::ready(Mode::Full);
    talk.sends(COMPACT);
    let compact = talk.asked("compact");
    assert!(talk.pi.interrupt().is_empty());
    let step = talk.pi.wake();
    talk.take(step);
    assert_eq!(talk.ended(), [&Ended::Stopped]);
    talk.sends("next");
    assert!(talk.said.is_empty(), "it would be refused");
    // It is not the next turn that failed.
    talk.said.push(compact);
    talk.refuses("compact", "too short");
    assert_eq!(talk.asked("prompt")["message"], "next");
    assert_eq!((talk.ended(), notices(&talk.events)), (vec![&Ended::Stopped], vec!["too short"]));
}

#[test]
fn it_asks_before_it_acts() {
    let inside = json!({ "path": "a.txt" });
    let mut talk = Talk::ready(Mode::AcceptEdits);
    talk.sends("go");
    talk.begins();
    talk.asks_for("1", "write", inside.clone());
    assert_eq!(talk.asked("extension_ui_response")["confirmed"], true);
    talk.asks_for("2", "write", json!({ "path": "../a.txt" }));
    talk.asks_for("3", "bash", json!({ "command": "ls" }));
    let kinds: Vec<_> = talk.requests().iter().map(|it| it.1.clone()).collect();
    let RequestKind::Permission { class, title, .. } = &kinds[1] else { panic!("{kinds:?}") };
    assert_eq!((kinds.len(), *class, title.as_str()), (2, ToolClass::Command, "ls"));
    let lines = talk.pi.answer("3", &Answer::Deny { reason: String::new() });
    talk.note(lines);
    assert_eq!(
        talk.asked("extension_ui_response"),
        json!({ "type": "extension_ui_response", "id": "3", "confirmed": false })
    );

    let mut talk = Talk::ready(Mode::ReadOnly);
    talk.sends("go");
    talk.begins();
    talk.asks_for("1", "write", inside);
    assert_eq!(talk.asked("extension_ui_response")["confirmed"], false);
    assert!(talk.requests().is_empty());
}

#[test]
fn extensions_ask_the_user() {
    let mut talk = Talk::ready(Mode::Full);
    talk.hears(json!({ "type": "extension_ui_request", "id": "0", "method": "select", "title": "Where?" }));
    assert_eq!(talk.asked("extension_ui_response")["cancelled"], true, "nobody looks");
    talk.sends("go");
    talk.begins();
    talk.hears(json!({ "type": "extension_ui_request", "id": "1", "method": "select", "title": "Where?",
        "options": ["here", "there"] }));
    talk.hears(json!({ "type": "extension_ui_request", "id": "2", "method": "input", "title": "Name",
        "placeholder": "of the file", "timeout": 1 }));
    talk.hears(json!({ "type": "extension_ui_request", "id": "3", "method": "setStatus", "text": "x" }));
    let asked: Vec<_> = talk.requests().iter().map(|it| it.1.clone()).collect();
    let [RequestKind::Question { questions: first }, RequestKind::Question { questions: second }] =
        &asked[..]
    else {
        panic!("{asked:?}")
    };
    assert_eq!((first[0].text.as_str(), first[0].options.len()), ("Where?", 2));
    assert_eq!((second[0].header.as_str(), second[0].text.as_str()), ("Name", "of the file"));
    let lines = talk.pi.answer("1", &Answer::Choices { choices: vec![vec!["there".into()]] });
    talk.note(lines);
    assert_eq!(talk.asked("extension_ui_response")["value"], "there");
    // It does not wait for the other one for ever.
    std::thread::sleep(Duration::from_millis(5));
    let step = talk.pi.wake();
    talk.take(step);
    assert!(matches!(talk.events.last(), Some(ProviderEvent::RequestClosed { .. })));
    assert!(talk.pi.answer("2", &Answer::Allow).is_empty());
}

#[test]
fn it_can_begin_by_itself() {
    let mut talk = Talk::ready(Mode::Full);
    talk.hears(json!({ "type": "agent_start" }));
    talk.writes("a reminder");
    talk.settles();
    let turns: Vec<_> = talk
        .events
        .iter()
        .filter_map(|it| match it {
            ProviderEvent::OwnTurn { turn } | ProviderEvent::OwnTurnEnded { turn, .. } => Some(*turn),
            _ => None,
        })
        .collect();
    assert!(turns.len() == 2 && turns[0] == turns[1]);
    assert_eq!(texts(&talk.events), ["a reminder"]);
}

#[test]
fn images_go_along() {
    let mut talk = Talk::ready(Mode::Full);
    let image = Image { path: "a.png".into(), media: "image/png", data: Blob(vec![0]) };
    let lines = talk.pi.send(Prompt { images: vec![image], ..Prompt::from("look") });
    talk.note(lines);
    let sent = talk.asked("prompt");
    assert_eq!(sent["images"], json!([{ "type": "image", "mimeType": "image/png", "data": "AA==" }]));
}

#[test]
fn steps_of_a_script_belong_to_it() {
    let mut talk = Talk::ready(Mode::Full);
    talk.sends("go");
    talk.begins();
    talk.hears(json!({ "type": "tool_execution_start", "toolCallId": "c", "toolName": "bash",
        "args": { "command": "ls" }, "parentToolCallId": "script" }));
    talk.hears(json!({ "type": "tool_execution_end", "toolCallId": "c", "toolName": "bash",
        "result": { "content": [{ "type": "text", "text": "a\nb\n" }] }, "isError": false }));
    let Some(ProviderEvent::Item { kind: ItemKind::Tool(tool), .. }) = talk.events.last() else { panic!() };
    assert_eq!((tool.output.as_str(), tool.state), ("a\nb", ToolState::Done));
    assert_eq!(tool.parent.as_deref(), Some("script"));
}
