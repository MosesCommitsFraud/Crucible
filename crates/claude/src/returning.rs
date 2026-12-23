//! After a long rest Claude has forgotten what was said, and reading a long conversation again costs a lot. Claude
//! Code then asks before it goes on whether to sum it up first.

use crucible_proto::{Answer, Choice, Question, RequestKind};
use serde_json::{Value, json};

/// What Claude Code calls this question among the dialogs it can ask for.
pub const KIND: &str = "resume_return";

const COMPACT: &str = "Compact and continue";
const NEVER: &str = "Don't ask again";

/// How long the conversation rested, in minutes, and what the user is asked.
pub fn asked(payload: &Value) -> (u64, RequestKind) {
    let number = |name: &str| payload[name].as_f64().map_or(0, |it| it.max(0.0) as u64);
    let (minutes, tokens) = (number("sessionAgeMinutes"), number("estimatedTokens"));
    let age = crucible_proto::rested(minutes);
    let choice =
        |label: &str, description: &str| Choice { label: label.into(), description: description.into() };
    let question = Question {
        header: "Resume session".into(),
        text: format!(
            "This session is {age} old and uses {} tokens. Compact it before continuing?",
            grouped(tokens)
        ),
        multiple: false,
        options: vec![
            choice(COMPACT, "Resume with a summary and use fewer tokens."),
            choice("Keep full history", "Resume without changing the conversation."),
            choice(NEVER, "Keep full history and skip future resume prompts."),
        ],
    };
    (minutes, RequestKind::Question { questions: vec![question] })
}

/// What Claude Code gets, and whether it sums up now.
pub fn reply(answer: &Answer) -> (Value, bool) {
    let Answer::Choices { choices } = answer else { return (unseen(), false) };
    let chosen = |label: &str| choices.iter().flatten().any(|it| it == label);
    let compacts = chosen(COMPACT);
    let result = if compacts {
        "compact"
    } else if chosen(NEVER) {
        "never"
    } else {
        "continue"
    };
    (json!({ "behavior": "completed", "result": result }), compacts)
}

/// Nobody answered, so Claude Code does what it does by itself.
pub fn unseen() -> Value {
    json!({ "behavior": "cancelled" })
}

fn grouped(number: u64) -> String {
    let digits = number.to_string();
    let parts: Vec<&str> =
        digits.as_bytes().rchunks(3).rev().filter_map(|it| str::from_utf8(it).ok()).collect();
    parts.join(",")
}
