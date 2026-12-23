//! Messages that did not come from the user. Their first lines say so, for the agent and for whoever reads along.

use crate::ThreadId;

const MESSAGE: &str = "Message";
const TASK: &str = "Task";
const QUESTION: &str = "Question";
/// Between the kind of message and the title of the thread it is from.
const AGENT: &str = " from the agent of the thread \"";
/// Before what an advisor is asked, which comes after what was said there.
const ASKED: &str = "\n\nQuestion: ";
const OWN: &str = "Message from Crucible, not from the user:\n\n";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sender {
    Agent {
        thread: ThreadId,
        /// What the thread was called when it was sent.
        title: String,
    },
    Crucible,
}

/// The message of an agent as another one gets it.
pub fn from_agent(title: &str, from: ThreadId, text: &str) -> String {
    format!("{MESSAGE}{AGENT}{title}\" (id {from}), not from the user:\n\n{text}")
}

/// The task as the subagent gets it.
pub fn task_from(title: &str, from: ThreadId, task: &str) -> String {
    format!(
        "{TASK}{AGENT}{title}\" (id {from}), not from the user. When it is done, report the result with the tool \
         task_report.\n\n{task}"
    )
}

/// What an advisor is asked. `said` is what was said last in the thread of the one who asks.
pub fn question_from(title: &str, from: ThreadId, said: &str, question: &str) -> String {
    format!("{QUESTION}{AGENT}{title}\" (id {from}). Its newest messages:\n\n{said}{ASKED}{question}")
}

/// What Crucible itself tells an agent, such as news of its pull request.
pub fn from_crucible(text: &str) -> String {
    format!("{OWN}{text}")
}

/// Who sent a message if it was not the user, and what they wrote.
pub fn sender_of(text: &str) -> Option<(Sender, &str)> {
    if let Some(said) = text.strip_prefix(OWN) {
        return Some((Sender::Crucible, said));
    }
    // The first question to an advisor begins with what is expected of it.
    let from = if text.starts_with("You advise ") { text.split_once("\n\n")?.1 } else { text };
    let kind = [MESSAGE, TASK, QUESTION].into_iter().find(|it| from.starts_with(it))?;
    let rest = from[kind.len()..].strip_prefix(AGENT)?;
    let (title, thread, rest) = rest.match_indices("\" (id ").find_map(|(at, mark)| {
        let (id, after) = rest[at + mark.len()..].split_once(')')?;
        Some((&rest[..at], id.parse().ok()?, after))
    })?;
    let said = if kind == QUESTION { rest.rsplit_once(ASKED)?.1 } else { rest.split_once("\n\n")?.1 };
    Some((Sender::Agent { thread, title: title.to_owned() }, said))
}

/// A message without what says who sent it.
pub fn without_sender(text: &str) -> &str {
    sender_of(text).map_or(text, |it| it.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_says_who_sent_it() {
        let thread = ThreadId::new();
        let title = "Say \"hi\" (id 3) twice";
        let sender = Sender::Agent { thread, title: title.into() };
        for text in [
            from_agent(title, thread, "One\n\nTwo"),
            task_from(title, thread, "One\n\nTwo"),
            question_from(title, thread, "User: x\n\nQuestion: no", "One\n\nTwo"),
            format!("You advise the agent.\n\n{}", question_from(title, thread, "x", "One\n\nTwo")),
        ] {
            assert_eq!(sender_of(&text), Some((sender.clone(), "One\n\nTwo")), "{text}");
        }
        assert_eq!(sender_of(&from_crucible("One")), Some((Sender::Crucible, "One")));
    }

    #[test]
    fn what_the_user_writes_is_from_the_user() {
        for text in ["Message from the agent of the thread \"x\"", "You advise me?", "Task", ""] {
            assert_eq!(sender_of(text), None);
            assert_eq!(without_sender(text), text);
        }
    }
}
