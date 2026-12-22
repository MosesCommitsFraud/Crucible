//! What Codex works toward on its own, over as many turns as that takes: how `/goal` is read and asked for.

use crucible_agent::Prompt;
use crucible_proto::{Goal, GoalState, GoalWish};
use serde_json::{Value, json};

use crate::items::text;

/// How long an objective may be.
const LONGEST: usize = 4_000;

/// Reads a message that only says something about the goal. One with images is a usual message.
pub fn wish(message: &Prompt) -> Option<GoalWish> {
    GoalWish::read(&message.text).filter(|_| message.images.is_empty())
}

/// Why Codex would refuse an objective.
pub fn refused(objective: &str) -> Option<String> {
    let long = objective.chars().count();
    (long > LONGEST).then(|| {
        format!("The goal has {long} characters, Codex takes at most {LONGEST}. The goal was not changed.")
    })
}

pub fn read(goal: &Value) -> Option<Goal> {
    let objective = text(&goal["objective"]).trim();
    let state = match text(&goal["status"]) {
        "active" => GoalState::Active,
        "paused" => GoalState::Paused,
        "blocked" => GoalState::Blocked,
        "usageLimited" => GoalState::UsageLimited,
        "budgetLimited" => GoalState::BudgetLimited,
        "complete" => GoalState::Complete,
        _ => GoalState::Unknown,
    };
    (!objective.is_empty()).then(|| Goal {
        objective: objective.to_owned(),
        state,
        tokens: goal["tokensUsed"].as_u64(),
        budget: goal["tokenBudget"].as_u64(),
        seconds: goal["timeUsedSeconds"].as_u64(),
        checks: None,
    })
}

/// What a thread's goal becomes. The user asked for each of these.
pub fn change(thread: Option<&str>, objective: Option<&str>, state: &str) -> Value {
    let mut params = json!({ "threadId": thread, "status": state, "origin": "user" });
    if let Some(objective) = objective {
        params["objective"] = objective.into();
    }
    params
}

/// What the agent hears when it starts on a new goal. The objective alone would only be repeated, and the word start
/// lets it set the goal once more, which Codex refuses.
pub fn starts(objective: &str) -> String {
    format!(
        "This thread's goal is already set. Do not call create_goal. Start working on it now: {objective}"
    )
}

pub fn describe(goal: &Goal) -> String {
    let state = match goal.state {
        GoalState::Active => "active",
        GoalState::Paused => "paused",
        GoalState::Blocked => "blocked",
        GoalState::UsageLimited => "usage limited",
        GoalState::BudgetLimited => "budget limited",
        GoalState::Complete => "complete",
        GoalState::Unknown => "set",
    };
    format!("Goal {state}: {}", goal.objective)
}
