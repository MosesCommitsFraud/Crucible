//! Moves a long command or subagent to the background when the user sent a message meanwhile. Claude only reads it
//! between two calls.

use std::time::{Duration, Instant};

use crucible_proto::ToolClass;
use serde_json::Value;

use crate::protocol;

/// How long a call may run first. Claude Code takes about as long to know it as one it can move.
const PATIENCE: Duration = Duration::from_secs(3);
/// It may take longer to know it, so it is asked again.
const PAUSE: Duration = Duration::from_secs(1);
const TRIES: u32 = 15;
/// What the requests are called, before the id of their call.
const NAME: &str = "aside-";

/// The calls under way, in the order Claude made them.
#[derive(Default)]
pub struct Aside {
    calls: Vec<Call>,
}

struct Call {
    id: String,
    /// The message it is part of. Claude Code runs some calls of one message one after the other.
    message: String,
    movable: bool,
    next: Instant,
    tries: u32,
}

impl Aside {
    pub fn begins(&mut self, id: &str, message: &str, class: ToolClass, now: Instant) {
        let movable = matches!(class, ToolClass::Command | ToolClass::Task);
        let (id, message) = (id.to_owned(), message.to_owned());
        self.calls.push(Call { id, message, movable, next: now + PATIENCE, tries: 0 });
    }

    pub fn ends(&mut self, id: &str) {
        self.calls.retain(|it| it.id != id);
    }

    pub fn clear(&mut self) {
        self.calls.clear();
    }

    /// The user let a call through, which only starts to run now.
    pub fn starts(&mut self, now: Instant) {
        for call in &mut self.calls {
            (call.next, call.tries) = (now + PATIENCE, 0);
        }
    }

    /// Those worth moving. Where another one of the same message waits, moving would only start that one.
    fn ready(&self) -> impl Iterator<Item = usize> {
        let waits = |at: usize| self.calls[at + 1..].iter().any(|it| it.message == self.calls[at].message);
        let calls = self.calls.iter().enumerate();
        calls.filter(move |(at, it)| it.movable && it.tries < TRIES && !waits(*at)).map(|it| it.0)
    }

    pub fn due(&self) -> Option<Instant> {
        self.ready().map(|at| self.calls[at].next).min()
    }

    /// What to ask Claude Code now.
    pub fn wake(&mut self, now: Instant) -> Vec<String> {
        let due: Vec<usize> = self.ready().filter(|at| self.calls[*at].next <= now).collect();
        let ask = |at| {
            let call: &mut Call = &mut self.calls[at];
            (call.next, call.tries) = (now + PAUSE, call.tries + 1);
            protocol::background(&format!("{NAME}{}", call.id), &call.id)
        };
        due.into_iter().map(ask).collect()
    }

    /// The answer to one of those requests. It is a no while Claude Code does not know the call yet, and an error if
    /// it moves nothing in this session.
    pub fn hears(&mut self, response: &Value) {
        let id = response["request_id"].as_str().and_then(|it| it.strip_prefix(NAME));
        let call = self.calls.iter_mut().find(|it| Some(it.id.as_str()) == id);
        if let Some(call) = call.filter(|_| response["response"]["backgrounded"] != false) {
            call.movable = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn said(name: &str, moved: bool) -> Value {
        json!({ "subtype": "success", "request_id": name, "response": { "backgrounded": moved } })
    }

    #[test]
    fn a_long_command_is_moved_once_it_is_known() {
        let (mut aside, now) = (Aside::default(), Instant::now());
        aside.begins("a", "m", ToolClass::Command, now);
        assert_eq!(aside.due(), Some(now + PATIENCE));
        assert!(aside.wake(now).is_empty());
        let later = now + PATIENCE;
        let asked = aside.wake(later);
        assert!(asked[0].contains("background_tasks") && asked[0].contains("\"tool_use_id\":\"a\""));
        aside.hears(&said("aside-a", false));
        assert_eq!(aside.due(), Some(later + PAUSE));
        assert_eq!(aside.wake(later + PAUSE).len(), 1);
        aside.hears(&said("context", true));
        assert!(aside.due().is_some());
        aside.hears(&said("aside-a", true));
        assert_eq!(aside.due(), None);
    }

    #[test]
    fn it_gives_up_after_a_while() {
        let (mut aside, now) = (Aside::default(), Instant::now());
        aside.begins("a", "m", ToolClass::Task, now);
        let mut asked = 0;
        while let Some(due) = aside.due() {
            asked += aside.wake(due).len();
        }
        assert_eq!(asked, TRIES as usize);
        // The user let it through, so it runs from now on.
        aside.starts(now);
        assert!(aside.due().is_some());
        aside.ends("a");
        assert_eq!(aside.due(), None);
    }

    #[test]
    fn a_call_others_wait_for_stays() {
        let (mut aside, now) = (Aside::default(), Instant::now());
        aside.begins("a", "m", ToolClass::Command, now);
        aside.begins("b", "m", ToolClass::Read, now);
        assert_eq!(aside.due(), None);
        aside.ends("b");
        assert!(aside.due().is_some());
        aside.begins("c", "n", ToolClass::Command, now);
        assert_eq!(aside.wake(now + PATIENCE).len(), 2);
    }
}
