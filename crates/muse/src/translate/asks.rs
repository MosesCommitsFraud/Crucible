//! What Muse asks the user: whether it may do something, and questions of the model.

use crucible_acp::tools::text;
use crucible_agent::ProviderEvent;
use crucible_agent::process::Step;
use crucible_proto::{Answer, Choice, Mode, Question, RequestId, RequestKind, ToolClass};
use serde_json::{Value, json};

use super::{Translator, name};
use crate::tools;

/// More than Muse takes of an answer in the user's own words.
const LONGEST: usize = 500;

pub struct Ask {
    pub id: RequestId,
    /// What Muse said about it last.
    params: Value,
    /// The part of it that was answered. A command of several parts asks for each.
    answered: Option<Value>,
}

impl Ask {
    pub fn answered(&self) -> bool {
        self.answered.is_some()
    }

    /// The method and what goes with it. Nothing if Muse offers no such answer.
    pub fn answer(&mut self, answer: &Answer) -> Option<(&'static str, Value)> {
        if self.params["userInputId"].is_string() {
            return Some(self.reply(answer));
        }
        let (decisions, reason): (&[&str], &str) = match answer {
            Answer::Allow | Answer::AllowSession | Answer::AllowAlways => (&["approved"], ""),
            Answer::Deny { reason } => (&["denied", "abort"], reason),
            Answer::Choices { .. } | Answer::Saved { .. } => (&["denied", "abort"], ""),
        };
        let offered = || self.params["availableChoices"].as_array().into_iter().flatten();
        let fits =
            |decision: &&str| offered().find(|it| it["decision"] == **decision && it["scope"] == "once");
        let any = |decision: &&str| offered().find(|it| it["decision"] == **decision);
        let choice = decisions.iter().find_map(|it| fits(it).or_else(|| any(it)))?;
        let mut params = json!({
            "approvalId": self.params["approvalId"],
            "requirementId": self.params["currentRequirementId"],
            "choiceId": choice["choiceId"],
        });
        if choice["acceptsFeedback"] == true && !reason.trim().is_empty() {
            params["feedback"] = reason.into();
        }
        self.answered = Some(self.params["currentRequirementId"].clone());
        Some(("approval/decide", params))
    }

    fn reply(&self, answer: &Answer) -> (&'static str, Value) {
        let input = &self.params["userInputId"];
        let Answer::Choices { choices } = answer else {
            return ("userInput/cancel", json!({ "userInputId": input }));
        };
        let questions = self.params["questions"].as_array().into_iter().flatten().enumerate();
        let answers = questions.map(|(at, question)| {
            let chosen = choices.get(at).map(Vec::as_slice).unwrap_or_default();
            let options = || question["options"].as_array().into_iter().flatten();
            let (picked, own): (Vec<&String>, Vec<&String>) =
                chosen.iter().partition(|it| options().any(|option| option["label"] == ***it));
            let own = own.into_iter().map(String::as_str).collect::<Vec<_>>().join("\n");
            let mut own: String = own.trim().chars().take(LONGEST).collect();
            if own.is_empty() && picked.is_empty() {
                // It takes no empty answer.
                own = "No answer".into();
            }
            let mut answer = json!({ "questionId": question["id"] });
            match (question["selection"]["mode"] == "multiple", picked.first()) {
                (_, None) => {}
                (true, _) => answer["selectedLabels"] = json!(picked),
                (false, Some(one)) => answer["selectedLabel"] = one.as_str().into(),
            }
            if !own.is_empty() {
                answer[if picked.is_empty() { "freeText" } else { "note" }] = own.into();
            }
            answer
        });
        let answers: Value = answers.collect();
        ("userInput/answer", json!({ "userInputId": input, "answers": answers }))
    }

    /// The whole line that says no.
    pub fn refuse(mut self, session: &str, reason: &str) -> Option<String> {
        let (method, mut params) = self.answer(&Answer::Deny { reason: reason.into() })?;
        params["sessionId"] = session.into();
        params["commandId"] = name().into();
        // Nobody waits for the answer to it.
        Some(format!("{}\n", json!({ "jsonrpc": "2.0", "id": 0, "method": method, "params": params })))
    }
}

impl Translator {
    pub(super) fn requested(&mut self, method: &str, params: &Value, step: &mut Step) {
        let native = match params["userInputId"].as_str() {
            Some(native) => native.to_owned(),
            None => text(&params["approvalId"]).to_owned(),
        };
        let known = self.asks.get_mut(&native);
        let mut params = params.clone();
        if let Some(ask) = known {
            let next = &params["currentRequirementId"];
            let answered = ask.answered.as_ref().is_some_and(|it| it == next);
            // What it leaves out stays as it was.
            if let Some((all, news)) = ask.params.as_object_mut().zip(params.as_object()) {
                all.extend(news.clone());
            }
            if answered || ask.answered.is_none() {
                return;
            }
            // The next part of the same command.
            params = ask.params.clone();
        } else if method == "approval/updated" {
            return;
        }
        let helper = !params["subagentOrigin"].is_null();
        if !helper && !self.mine(&params["turnId"]) {
            return;
        }
        let before = self.asks.remove(&native);
        step.events.extend(before.map(|it| ProviderEvent::RequestClosed { id: it.id }));
        let mut ask = Ask { id: RequestId::new(), params, answered: None };
        // Helpers do not know what the user allowed. Without a shell and without writing, what is left to ask about
        // when only looking is not looking.
        let known = match self.spec.mode {
            Mode::Full if ask.params["approvalId"].is_string() => Some(Answer::Allow),
            Mode::ReadOnly if ask.params["approvalId"].is_string() => {
                Some(Answer::Deny { reason: String::new() })
            }
            _ => None,
        };
        if let Some((method, params)) = known.and_then(|it| ask.answer(&it)) {
            self.asks.insert(native, ask);
            let line = self.ask(super::Want::Nothing, method, params);
            return step.replies.push(line);
        }
        if self.turn.is_none() {
            // A helper asks after the turn that called it. Only a turn can show that.
            self.rouse(None);
        }
        self.work(step);
        let kind = if ask.params["userInputId"].is_string() {
            questions(&ask.params)
        } else {
            self.permission(&ask.params)
        };
        step.events.push(ProviderEvent::RequestOpened { id: ask.id, native: native.clone(), kind });
        self.asks.insert(native, ask);
    }

    pub(super) fn settled(&mut self, native: &str, step: &mut Step) {
        let Some(ask) = self.asks.remove(native) else { return };
        if ask.answered.is_none() {
            step.events.push(ProviderEvent::RequestClosed { id: ask.id });
        }
        if self.asks.is_empty() && self.turn.as_ref().is_some_and(|it| it.native.is_none()) {
            self.finish(crucible_agent::Ended::Finished, step);
        }
    }

    fn permission(&self, params: &Value) -> RequestKind {
        let subject = &params["subject"];
        let mut tool = tools::call(text(&params["toolName"]), text(&params["rawArgs"]), &self.spec.workdir);
        tool.class = match (text(&subject["kind"]), text(&subject["access"])) {
            ("shell", _) => ToolClass::Command,
            ("fileAccess", "read") => ToolClass::Read,
            ("fileAccess", _) => ToolClass::Edit,
            _ => tool.class,
        };
        // What it is about, in Muse's own words. The arguments are only what the model wanted.
        let about = ["command", "path", "host", "target"].iter().find_map(|it| subject[*it].as_str());
        let title = about.map(str::to_owned).unwrap_or(tool.title);
        RequestKind::Permission {
            tool: tool.name,
            class: tool.class,
            title,
            input: tool.input,
            lasting: false,
            always: None,
        }
    }
}

fn questions(params: &Value) -> RequestKind {
    let questions = params["questions"].as_array().into_iter().flatten().map(|it| {
        let options = it["options"].as_array().into_iter().flatten().map(|it| Choice {
            label: text(&it["label"]).into(),
            description: text(&it["description"]).into(),
        });
        Question {
            header: text(&it["header"]).into(),
            text: text(&it["question"]).into(),
            multiple: it["selection"]["mode"] == "multiple",
            options: options.collect(),
        }
    });
    RequestKind::Question { questions: questions.collect() }
}
