//! Workflows: work that an agent splits up among several others in phases.

use serde::{Deserialize, Serialize};

use crate::{Time, ToolState};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Flow {
    /// The provider's id for the call that began it.
    pub call: String,
    pub name: String,
    #[serde(default)]
    pub about: String,
    /// The program that says who does what.
    #[serde(default)]
    pub script: String,
    #[serde(default)]
    pub phases: Vec<FlowPhase>,
    #[serde(default)]
    pub agents: Vec<FlowAgent>,
    pub state: ToolState,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlowPhase {
    pub index: u32,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlowAgent {
    pub index: u32,
    pub name: String,
    /// The index of its phase.
    #[serde(default)]
    pub phase: Option<u32>,
    #[serde(default)]
    pub model: Option<String>,
    /// How often it was begun.
    #[serde(default)]
    pub attempt: u32,
    /// `None` while it waits for its turn.
    #[serde(default)]
    pub state: Option<ToolState>,
    #[serde(default)]
    pub started: Option<Time>,
    #[serde(default)]
    pub ended: Option<Time>,
    #[serde(default)]
    pub task: String,
    /// What it came back with, or why it failed.
    #[serde(default)]
    pub result: String,
}

impl FlowAgent {
    pub fn is_over(&self) -> bool {
        self.state.is_some_and(|it| it != ToolState::Running)
    }
}

impl Flow {
    /// The phases that have agents, and after them the agents without one.
    pub fn parts(&self) -> Vec<(Option<&FlowPhase>, Vec<&FlowAgent>)> {
        let of = |phase: &FlowPhase| self.agents.iter().filter(|it| it.phase == Some(phase.index)).collect();
        let known = |index| self.phases.iter().any(|it| Some(it.index) == index);
        let phases = self.phases.iter().map(|it| (Some(it), of(it)));
        let rest = (None, self.agents.iter().filter(|it| !known(it.phase)).collect());
        phases.chain([rest]).filter(|it: &(_, Vec<_>)| !it.1.is_empty()).collect()
    }

    /// No agent goes on when the whole does not.
    pub fn end(&mut self, state: ToolState, now: Option<Time>) {
        self.state = state;
        for agent in self.agents.iter_mut().filter(|it| !it.is_over()) {
            agent.ended = agent.started.and(now);
            agent.state = Some(ToolState::Cancelled);
        }
    }
}
