//! How a session begins: new, continued or branched off, with its rules, model and servers.

use std::path::Path;

use crucible_agent::process::Step;
use crucible_agent::{Crucible, Ended, Prompt, ProviderEvent, SKILL};
use crucible_proto::{Skill, SkillSource};
use serde_json::{Value, json};

use super::{About, Talk, text};
use crate::http::{Ask, escape};
use crate::{parts, rights};

/// The most messages the server lists at once.
const PAGE: usize = 200;

impl Talk {
    pub fn start(&mut self) -> Vec<Ask> {
        let mut asks = self.servers();
        asks.push(match (&self.spec.from, &self.spec.native) {
            (Some(from), _) => {
                let path = format!("/api/session/{}/message?order=desc&limit={PAGE}", from.native);
                self.ask(About::Before(None), "GET", path, None)
            }
            (None, Some(native)) => {
                let path = format!("/api/session/{native}");
                self.ask(About::Session, "GET", path, None)
            }
            (None, None) => {
                let mut body = json!({
                    "location": { "directory": self.spec.workdir },
                    "permissions": rights::rules(&self.spec),
                });
                if let Some(model) = self.model() {
                    body["model"] = model;
                }
                self.ask(About::Session, "POST", "/api/session", Some(body))
            }
        });
        // A message may begin with one of them.
        for (about, path) in [(About::Commands, "/api/command"), (About::Skills, "/api/skill")] {
            asks.push(self.ask(about, "GET", path, None));
        }
        self.settings.extend(asks.iter().map(|it| it.id));
        asks.push(self.ask(About::Models, "GET", "/api/model", None));
        asks
    }

    fn model(&self) -> Option<Value> {
        parts::model(self.spec.model.as_deref()?, self.spec.effort.as_deref())
    }

    /// Crucible's own server and those set up in Crucible. They are added over the connection, as everything the
    /// agent starts could read their secrets in the environment.
    fn servers(&mut self) -> Vec<Ask> {
        let local = |command: Vec<String>, environment: Vec<(String, String)>| {
            let environment: serde_json::Map<String, Value> =
                environment.into_iter().map(|(name, value)| (name, value.into())).collect();
            json!({ "type": "local", "command": command, "environment": environment })
        };
        let set_up = self.spec.servers.iter().map(|it| {
            let config = match &it.url {
                Some(url) => {
                    let headers = it.sent().into_iter().map(|(name, it)| (name, Value::from(it)));
                    let headers: serde_json::Map<String, Value> = headers.collect();
                    json!({ "type": "remote", "url": url, "headers": headers, "oauth": false })
                }
                None => local([vec![it.command.clone()], it.args.clone()].concat(), it.env.clone()),
            };
            (it.name.clone(), config)
        });
        let own = self.spec.crucible.as_ref().map(|it| {
            let program = it.program.to_string_lossy().into_owned();
            let config = local([vec![program], it.arguments()].concat(), it.environment());
            (Crucible::NAME.to_owned(), config)
        });
        let all: Vec<_> = set_up.chain(own).collect();
        let add = |(name, config): (String, Value)| {
            let path = format!("/api/experimental/mcp/{}", escape(&name, ""));
            self.ask(About::Extra, "PUT", path, Some(json!({ "config": config })))
        };
        all.into_iter().map(add).collect()
    }

    pub fn answered(&mut self, id: u64, answer: Result<Value, String>) -> Step<Ask> {
        let mut step = Step::default();
        let Some(about) = self.asked.remove(&id) else { return step };
        self.settings.remove(&id);
        match (about, answer) {
            (About::Session, Ok(answer)) => self.opened(&answer["data"], &mut step),
            (About::Before(next), Ok(answer)) => self.branch(next, &answer, &mut step),
            (about @ (About::Session | About::Before(_) | About::Setting), Err(error)) => {
                let continues = self.spec.native.is_some() || self.spec.from.is_some();
                step.lost = continues && !matches!(about, About::Setting) && crucible_agent::is_gone(&error);
                step.fatal = Some(error);
            }
            (About::Commands, Ok(answer)) => {
                self.commands = listed(&answer).filter_map(skill).collect();
                self.offer(&mut step);
            }
            (About::Skills, Ok(answer)) => {
                let off = |name: &str| self.spec.off.iter().any(|it| it.strip_prefix(SKILL) == Some(name));
                let skills = listed(&answer).filter_map(|it| {
                    let id = it["id"].as_str()?;
                    // Its rules go by the id, and so does the user.
                    let named = json!({ "name": id, "description": it["description"] });
                    let source = Some(SkillSource::Other);
                    let skill = Skill { switched_off: off(id), source, ..skill(&named)? };
                    Some((id.to_owned(), skill))
                });
                self.skills = skills.collect();
                self.offer(&mut step);
            }
            (About::Models, Ok(answer)) => {
                let models = parts::models(&answer);
                self.windows =
                    models.iter().filter_map(|(it, size)| Some((it.id.clone(), (*size)?))).collect();
                // They are still being looked up right after the start.
                if !models.is_empty() {
                    let models = models.into_iter().map(|(it, _)| it).collect();
                    step.replies.push(self.ask(About::Default(models), "GET", "/api/model/default", None));
                }
            }
            (About::Default(mut models), answer) => {
                parts::default_first(&mut models, &answer.unwrap_or_default());
                step.models = Some(models);
            }
            (About::Servers, Ok(answer)) => {
                step.events.push(ProviderEvent::Servers(parts::servers(&answer, &self.spec.off)));
            }
            (About::Prompt | About::Command, Err(error)) => self.finish(Ended::Failed(error), &mut step),
            // It may have done its work without the agent.
            (About::Command, Ok(_)) if !self.running => self.finish(Ended::Finished, &mut step),
            (About::Interrupt, Ok(answer)) if answer["interrupted"] == false && !self.running => {
                self.never_mind(&mut step);
            }
            (About::Form { path }, Err(error)) => {
                step.replies.push(self.withdraw(&path, &format!("The answer was not taken: {error}")));
            }
            (About::Said(shell), answer) => {
                let said = answer.unwrap_or_default();
                self.command_said(&shell, text(&said["data"]["output"]), &mut step);
            }
            (about, Err(error)) => log::warn!("OpenCode refused {about:?}: {error}"),
            (_, Ok(_)) => {}
        }
        self.begin(&mut step);
        step
    }

    /// The session exists. One that did before may have been made for other settings.
    fn opened(&mut self, session: &Value, step: &mut Step<Ask>) {
        let Some(native) = session["id"].as_str() else {
            step.fatal = Some("OpenCode does not name its session".into());
            return;
        };
        self.native = Some(native.into());
        let mut wanted = Vec::new();
        if self.spec.from.is_some() || self.spec.native.is_some() {
            let folder = text(&session["location"]["directory"]);
            if Path::new(folder) != self.spec.workdir {
                let folder = json!({ "directory": self.spec.workdir });
                wanted.push(self.ask(About::Setting, "POST", self.here("/move"), Some(folder)));
            }
            let rules = json!({ "permissions": rights::rules(&self.spec) });
            wanted.push(self.ask(About::Setting, "PATCH", self.here(""), Some(rules)));
            if let Some(model) = self.model() {
                let model = json!({ "model": model });
                wanted.push(self.ask(About::Setting, "POST", self.here("/model"), Some(model)));
            }
        }
        wanted.push(self.surround(native));
        if !self.spec.note.is_empty() {
            let path = format!("/api/experimental/session/{native}/instructions/entries/{}", Crucible::NAME);
            let note = json!({ "value": self.spec.note });
            wanted.push(self.ask(About::Extra, "PUT", path, Some(note)));
        }
        self.settings.extend(wanted.iter().map(|it| it.id));
        step.replies.extend(wanted);
    }

    /// Gives the commands of a session the environment of this daemon. Otherwise they get that of the server: with its
    /// login one could allow itself anything, and the variables of the account, often keys, are for OpenCode alone.
    pub fn surround(&mut self, session: &str) -> Ask {
        let variables: serde_json::Map<String, Value> = std::env::vars_os()
            .filter_map(|(name, value)| Some((name.into_string().ok()?, value.into_string().ok()?)))
            .chain([(crucible_agent::process::MARK.to_owned(), self.spec.thread.clone())])
            .map(|(name, value)| (name, value.into()))
            .collect();
        self.surrounded.insert(session.to_owned());
        let path = format!("/api/session/{session}/environment");
        self.ask(About::Extra, "PUT", path, Some(json!({ "variables": variables })))
    }

    /// Looks for the user's message after the place to branch off, from the latest one back.
    fn branch(&mut self, mut next: Option<String>, answer: &Value, step: &mut Step<Ask>) {
        let Some(from) = self.spec.from.clone() else { return };
        for message in listed(answer) {
            if message["id"] == *from.at {
                let body = next.map_or(json!({}), |it| json!({ "before": it }));
                let path = format!("/api/session/{}/fork", from.native);
                let ask = self.ask(About::Session, "POST", path, Some(body));
                self.settings.insert(ask.id);
                step.replies.push(ask);
                return;
            }
            if message["type"] == "user" {
                next = message["id"].as_str().map(str::to_owned);
            }
        }
        let more = answer["cursor"]["next"].as_str().filter(|_| listed(answer).next().is_some());
        let Some(more) = more else {
            step.lost = true;
            step.fatal = Some("OpenCode no longer has this place in the conversation".into());
            return;
        };
        // The cursor knows the order.
        let path = format!("/api/session/{}/message?limit={PAGE}&cursor={}", from.native, escape(more, ""));
        let ask = self.ask(About::Before(next), "GET", path, None);
        self.settings.insert(ask.id);
        step.replies.push(ask);
    }

    /// Goes to work once everything is set.
    fn begin(&mut self, step: &mut Step<Ask>) {
        let Some(native) = self.native.clone().filter(|_| self.settings.is_empty() && step.fatal.is_none())
        else {
            return;
        };
        if std::mem::replace(&mut self.ready, true) {
            return;
        }
        step.events.push(ProviderEvent::Session { native });
        step.replies.push(self.ask(About::Servers, "GET", "/api/mcp", None));
        let early = std::mem::take(&mut self.early);
        if self.interrupted {
            self.finish(Ended::Stopped, step);
        } else if !early.is_empty() {
            step.replies.push(self.prompt(&Prompt::join(early)));
        }
    }

    /// Tells what a message may begin with.
    fn offer(&self, step: &mut Step<Ask>) {
        let skills = self.skills.iter().map(|(_, it)| it);
        let own = skills.filter(|it| !self.commands.iter().any(|command| command.name == it.name));
        step.events.push(ProviderEvent::Skills(self.commands.iter().chain(own).cloned().collect()));
    }
}

fn listed(answer: &Value) -> impl Iterator<Item = &Value> {
    answer["data"].as_array().into_iter().flatten()
}

fn skill(it: &Value) -> Option<Skill> {
    let name = it["name"].as_str()?.to_owned();
    let (detail, text) = (text(&it["description"]).to_owned(), format!("/{name}"));
    Some(Skill { name, detail, text, switched_off: false, source: None })
}
