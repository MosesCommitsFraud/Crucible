//! The workflows of Claude Code, which go on in the background. It tells of them with each step.

use std::collections::HashMap;

use crucible_agent::ProviderEvent;
use crucible_proto::{Flow, FlowAgent, FlowPhase, ItemId, ItemKind, Time, ToolState};
use serde_json::Value;

use crate::translate::text;

pub const TASK: &str = "local_workflow";

/// By the names Claude Code has for its tasks.
#[derive(Default)]
pub struct Flows(HashMap<String, (ItemId, Flow)>);

impl Flows {
    /// `id` and `input` are those of the call that began it.
    pub fn begin(&mut self, line: &Value, id: ItemId, input: &Value) -> ProviderEvent {
        let about = text(&line["description"]).trim();
        let named = [&line["workflow_name"], &input["name"]].map(|it| text(it).trim());
        let name = named.into_iter().find(|it| !it.is_empty()).unwrap_or(about);
        let flow = Flow {
            call: text(&line["tool_use_id"]).into(),
            name: name.into(),
            about: if about == name { String::new() } else { about.into() },
            script: text(&input["script"]).into(),
            phases: Vec::new(),
            agents: Vec::new(),
            state: ToolState::Running,
        };
        self.0.insert(text(&line["task_id"]).into(), (id, flow.clone()));
        ProviderEvent::Item { id, kind: ItemKind::Flow(flow) }
    }

    /// What `task_progress` says. `None` if that is nothing new.
    pub fn goes_on(&mut self, line: &Value) -> Option<ProviderEvent> {
        let (id, flow) = self.0.get_mut(text(&line["task_id"]))?;
        let before = flow.clone();
        for entry in line["workflow_progress"].as_array()? {
            match text(&entry["type"]) {
                "workflow_phase" => phase(flow, entry),
                "workflow_agent" => agent(flow, entry),
                _ => None,
            };
        }
        (*flow != before).then(|| ProviderEvent::Item { id: *id, kind: ItemKind::Flow(flow.clone()) })
    }

    /// Those that were stopped are told as failed, so what the last line says of the agents does not count then.
    pub fn ends(&mut self, line: &Value) -> Option<ProviderEvent> {
        let status = line["status"].as_str().or_else(|| line["patch"]["status"].as_str())?;
        let state = match status {
            "completed" => ToolState::Done,
            "failed" => ToolState::Failed,
            "stopped" | "killed" => ToolState::Cancelled,
            _ => return None,
        };
        if state != ToolState::Cancelled {
            self.goes_on(line);
        }
        let (id, mut flow) = self.0.remove(text(&line["task_id"]))?;
        flow.end(state, None);
        Some(ProviderEvent::Item { id, kind: ItemKind::Flow(flow) })
    }
}

fn number(value: &Value) -> Option<u32> {
    value.as_u64().and_then(|it| u32::try_from(it).ok())
}

fn phase(flow: &mut Flow, entry: &Value) -> Option<()> {
    let new = FlowPhase { index: number(&entry["index"])?, title: entry["title"].as_str()?.trim().into() };
    match flow.phases.binary_search_by_key(&new.index, |it| it.index) {
        Ok(at) => flow.phases[at] = new,
        Err(at) => flow.phases.insert(at, new),
    }
    Some(())
}

fn agent(flow: &mut Flow, entry: &Value) -> Option<()> {
    let time = |key: &str| entry[key].as_u64();
    let started: Option<Time> = time("startedAt");
    let state = match text(&entry["state"]) {
        "queued" => None,
        // So it is told when it is planned. It only works once it has a time.
        "start" if started.is_none() => None,
        "done" => Some(ToolState::Done),
        "error" => Some(ToolState::Failed),
        _ => Some(ToolState::Running),
    };
    let over = matches!(state, Some(ToolState::Done | ToolState::Failed));
    let new = FlowAgent {
        index: number(&entry["index"])?,
        name: entry["label"].as_str()?.trim().into(),
        phase: number(&entry["phaseIndex"]),
        model: entry["model"].as_str().map(Into::into),
        attempt: number(&entry["attempt"]).unwrap_or(0),
        state,
        started,
        ended: time("lastProgressAt").filter(|_| over),
        task: text(&entry["promptPreview"]).into(),
        result: entry["resultPreview"].as_str().unwrap_or_else(|| text(&entry["error"])).into(),
    };
    match flow.agents.binary_search_by_key(&new.index, |it| it.index) {
        Err(at) => flow.agents.insert(at, new),
        Ok(at) => {
            let old = &mut flow.agents[at];
            let attempt = new.attempt.max(1);
            let again = attempt > old.attempt.max(1);
            // Lines can come late, and what is over does not begin again without a new attempt.
            let back = old.is_over() && new.state != old.state || old.state.is_some() && new.state.is_none();
            if attempt < old.attempt.max(1) || back && !again {
                return None;
            }
            // A line leaves out what it said before.
            *old = FlowAgent {
                phase: new.phase.or(old.phase),
                model: new.model.or(old.model.take()),
                started: new.started.or(old.started.filter(|_| !again)),
                ended: new.ended.or(old.ended.filter(|_| !again)),
                task: if new.task.is_empty() { std::mem::take(&mut old.task) } else { new.task },
                result: if new.result.is_empty() && !again {
                    std::mem::take(&mut old.result)
                } else {
                    new.result
                },
                ..new
            };
        }
    }
    Some(())
}
