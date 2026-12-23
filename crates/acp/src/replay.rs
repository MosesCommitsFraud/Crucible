//! Plays sessions that were recorded with the real programs. The agent's side comes from the recording, and what
//! Crucible says has to be what was said then.

use std::collections::{HashMap, VecDeque};

use crucible_agent::process::Dialect;
use crucible_agent::{ProviderEvent, SessionSpec};
use crucible_proto::{Answer, COMPACT, ItemId, ItemKind, Mode, Tool};
use serde_json::{Value, json};

use crate::agent::Agent;
use crate::tools::text;
use crate::translate::Translator;

pub fn spec(mode: Mode) -> SessionSpec {
    SessionSpec {
        thread: "t".into(),
        workdir: "/work".into(),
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

/// Everything that came out of it. Requests are allowed, and then counted.
pub fn replay(agent: Box<dyn Agent>, spec: SessionSpec, recording: &str) -> Vec<ProviderEvent> {
    let mut agent = Translator::new(agent, spec);
    let mut said: VecDeque<Value> = VecDeque::new();
    let mut events: Vec<ProviderEvent> = Vec::new();
    let mut asked = HashMap::new();
    let mut open = VecDeque::new();
    let parse = |lines: Vec<String>| lines.into_iter().map(|it| serde_json::from_str(&it).unwrap());
    said.extend(parse(agent.start()));
    for line in recording.lines() {
        let line: Value = serde_json::from_str(line).unwrap();
        let heard = if let Some(method) = line["asks"].as_str() {
            let params = &line["params"];
            if said.is_empty() {
                said.extend(parse(match method {
                    "session/prompt" => agent.send(text(&params["text"]).into()),
                    "session/cancel" => agent.interrupt(),
                    _ if method.ends_with("steer") => agent.steer(text(&params["message"]).into()),
                    _ if method.ends_with("compact") => agent.send(COMPACT.into()),
                    _ => Vec::new(),
                }));
            }
            let mine = said.pop_front().unwrap_or_else(|| panic!("{line} was not said"));
            assert_eq!(mine["method"], method, "{mine}");
            for key in ["configId", "value", "_meta"] {
                assert_eq!(mine["params"][key], params[key], "{mine}");
            }
            asked.insert(method.to_owned(), mine["id"].clone());
            continue;
        } else if let Some(method) = line["answers"].as_str() {
            json!({ "id": asked[method], "result": line["result"] })
        } else if line["replies"].is_object() {
            let native: String = open.pop_front().expect("nothing was asked");
            let answer = agent.answer(&native, &Answer::Allow);
            assert_eq!(serde_json::from_str::<Value>(&answer[0]).unwrap()["result"], line["replies"]);
            continue;
        } else {
            line["says"].clone()
        };
        let step = agent.read(&heard.to_string());
        assert_eq!(step.fatal, None);
        said.extend(parse(step.replies));
        open.extend(step.events.iter().filter_map(|it| match it {
            ProviderEvent::RequestOpened { native, .. } => Some(native.clone()),
            _ => None,
        }));
        events.extend(step.events);
    }
    assert!(said.is_empty(), "{said:?}");
    events
}

/// The items as they were in the end, in their order.
pub fn items(events: &[ProviderEvent]) -> Vec<ItemKind> {
    let mut items: Vec<(ItemId, ItemKind)> = Vec::new();
    for event in events {
        match event {
            ProviderEvent::Item { id, kind } => match items.iter_mut().find(|it| it.0 == *id) {
                Some(item) => item.1 = kind.clone(),
                None => items.push((*id, kind.clone())),
            },
            ProviderEvent::Append { id, text: more } => {
                if let Some((_, ItemKind::Text { text } | ItemKind::Thinking { text, .. })) =
                    items.iter_mut().find(|it| it.0 == *id)
                {
                    text.push_str(more);
                }
            }
            _ => {}
        }
    }
    items.into_iter().map(|it| it.1).collect()
}

pub fn texts(items: &[ItemKind]) -> Vec<&str> {
    let mut texts = Vec::new();
    for item in items {
        if let ItemKind::Text { text } = item {
            texts.push(text.as_str());
        }
    }
    texts
}

pub fn tools(items: &[ItemKind]) -> Vec<&Tool> {
    let mut tools = Vec::new();
    for item in items {
        if let ItemKind::Tool(tool) = item {
            tools.push(tool);
        }
    }
    tools
}
