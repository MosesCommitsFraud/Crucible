//! What Claude Code works toward after `/goal`. It has no message for that: it is only seen in what the command answers
//! and in what the check at the end of a turn tells the agent.

use crucible_proto::{Goal, GoalState};
use serde_json::Value;

use crate::translate::text;

const SET: &str = "Goal set: ";
const CLEARED: &str = "Goal cleared: ";
const ACTIVE: &str = "Goal active: ";
const FEEDBACK: &str = "Stop hook feedback:\n";

#[derive(Default)]
pub struct Pursuit {
    pub goal: Option<Goal>,
    /// The agent worked on it in this turn, so that its end means the goal is reached.
    worked: bool,
}

impl Pursuit {
    pub fn new(goal: Option<Goal>) -> Self {
        Self { goal, worked: false }
    }

    /// Takes in a line, and says whether that changed the goal.
    pub fn hears(&mut self, line: &Value) -> bool {
        let kind = text(&line["type"]);
        if self.active() && kind == "assistant" && !by_itself(line) && line["parent_tool_use_id"].is_null() {
            self.worked = true;
        }
        // It ended the turn although the check said no, because that was said too often.
        if text(&line["subtype"]) == "notification" && line["key"] == "stop-hook-block-cap" {
            self.worked = false;
        }
        let Some(next) = next(self.goal.as_ref(), kind, line).filter(|it| *it != self.goal) else {
            return false;
        };
        self.goal = next;
        true
    }

    /// The turn is over. Says whether the goal is reached with it.
    pub fn ends(&mut self, finished: bool) -> bool {
        let reached = std::mem::take(&mut self.worked) && finished && self.active();
        if let Some(goal) = self.goal.as_mut().filter(|_| reached) {
            goal.state = GoalState::Complete;
        }
        reached
    }

    fn active(&self) -> bool {
        self.goal.as_ref().is_some_and(|it| it.state == GoalState::Active)
    }
}

/// Whether Claude Code wrote this in the place of the model.
fn by_itself(line: &Value) -> bool {
    line["message"]["model"] == "<synthetic>"
}

/// Whether this only says that the goal has changed, which is shown anyway.
pub fn confirms(line: &Value) -> bool {
    by_itself(line) && {
        let said = words(line);
        said.starts_with(SET) || said.starts_with(CLEARED)
    }
}

fn words(line: &Value) -> String {
    let content = &line["message"]["content"];
    let parts = content.as_array().into_iter().flatten().filter_map(|it| it["text"].as_str());
    content.as_str().map_or_else(|| parts.collect(), str::to_owned).trim().to_owned()
}

/// The goal after this line, if the line says something about it.
fn next(known: Option<&Goal>, kind: &str, line: &Value) -> Option<Option<Goal>> {
    let goal = |objective: &str, checks| Goal {
        objective: objective.trim().to_owned(),
        state: GoalState::Active,
        tokens: None,
        budget: None,
        seconds: None,
        checks: Some(checks),
    };
    match kind {
        "system" => {
            let gone = line["subtype"] == "informational"
                && text(&line["content"]).starts_with("Goal cleared after an unrecoverable error (");
            gone.then_some(None)
        }
        "assistant" if line["parent_tool_use_id"].is_null() && by_itself(line) => {
            let said = words(line);
            if let Some(objective) = said.strip_prefix(SET) {
                return (!objective.trim().is_empty()).then(|| Some(goal(objective, 0)));
            }
            if said.starts_with(CLEARED) || said.starts_with("No goal set") {
                return Some(None);
            }
            // As in "Goal active: all tests pass (3 turns)".
            let (objective, rest) = said.lines().next()?.strip_prefix(ACTIVE)?.rsplit_once(" (")?;
            let turns = rest.split(' ').next().and_then(|it| it.parse().ok()).unwrap_or(0);
            Some(Some(goal(objective, turns)))
        }
        // The check said that it is not reached yet, and Claude goes on.
        "user" if line["parent_tool_use_id"].is_null() && line["isSynthetic"] == true => {
            let known = known?;
            let said = words(line);
            let about = said.strip_prefix(FEEDBACK)?.strip_prefix('[')?.strip_prefix(&known.objective)?;
            about.starts_with("]: ").then(|| Some(goal(&known.objective, known.checks.unwrap_or(0) + 1)))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn says(model: &str, said: &str) -> Value {
        let content = json!([{ "type": "text", "text": said }]);
        let message = json!({ "model": model, "content": content });
        json!({ "type": "assistant", "message": message, "parent_tool_use_id": null })
    }

    #[test]
    fn a_goal_is_followed_until_it_is_reached() {
        let mut pursuit = Pursuit::default();
        assert!(!pursuit.hears(&says("claude", "Goal set: not by the model")));
        let set = says("<synthetic>", "Goal set: all tests pass");
        assert!(pursuit.hears(&set) && confirms(&set));
        assert!(!pursuit.ends(true), "nothing was done for it yet");
        pursuit.hears(&says("claude", "Looking"));
        let feedback = "Stop hook feedback:\n[all tests pass]: two fail";
        let checked = json!({ "type": "user", "isSynthetic": true, "message": { "content": feedback } });
        assert!(pursuit.hears(&checked));
        assert_eq!(pursuit.goal.as_ref().unwrap().checks, Some(1));
        assert!(!Pursuit::new(pursuit.goal.clone()).ends(true) && pursuit.ends(true));
        assert_eq!(pursuit.goal.as_ref().unwrap().state, GoalState::Complete);

        pursuit.hears(&says("<synthetic>", "Goal active: all tests (3 turns)\nLast check: no"));
        let goal = pursuit.goal.clone().unwrap();
        assert_eq!((goal.objective.as_str(), goal.checks), ("all tests", Some(3)));
        pursuit.hears(&says("claude", "Looking"));
        assert!(!pursuit.ends(false), "it was stopped");
        assert!(pursuit.hears(&says("<synthetic>", "Goal cleared: all tests")) && pursuit.goal.is_none());
    }
}
