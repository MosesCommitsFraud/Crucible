//! What is special about version 1, which speaks the Agent Client Protocol.

use crucible_acp::{Agent, Lacking, Wish};
use crucible_agent::SessionSpec;
use crucible_proto::Mode;

use crate::rights::READ_ONLY;

pub struct First;

impl Agent for First {
    fn name(&self) -> &'static str {
        "OpenCode"
    }

    fn wishes(&self, spec: &SessionSpec) -> Vec<Wish> {
        let model = spec.model.clone().map(|it| Wish::new("model", it).or(Lacking::TryKnown));
        let mode = (spec.mode == Mode::ReadOnly).then(|| Wish::new("mode", READ_ONLY).or(Lacking::Fail));
        let effort = spec.effort.clone().map(|it| Wish::new("thought_level", it).or(Lacking::TryKnown));
        model.into_iter().chain(mode).chain(effort).collect()
    }

    /// The rules it was started with already let through what the mode allows.
    fn asks_in(&self, _: Mode) -> Mode {
        Mode::Supervised
    }
}
