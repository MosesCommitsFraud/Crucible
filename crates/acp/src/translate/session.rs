//! How a session begins: new, continued or branched off, and with its settings.

use std::time::Instant;

use crucible_agent::process::Step;
use crucible_agent::{Crucible, Ended, Prompt, ProviderEvent, SessionSpec};
use serde_json::{Value, json};

use super::{PATIENCE, Translator, line, skills, text};
use crate::agent::Lacking;
use crate::options;

pub const INITIALIZE: u64 = 0;
pub const SESSION: u64 = 1;
/// The last of the ids that are given out beforehand.
pub const LOGIN: u64 = 2;
/// What an agent answers that wants a login first.
pub const LOCKED: i64 = -32000;

fn login(method: &str) -> String {
    line(&json!({ "id": LOGIN, "method": "authenticate", "params": { "methodId": method } }))
}

impl Translator {
    /// Signs in if that is why there is no session, once.
    pub(super) fn unlocked(&mut self, id: u64, error: &Value, step: &mut Step) -> bool {
        if id != SESSION || error["code"] != LOCKED || self.unlocking {
            return false;
        }
        let Some(method) = self.agent.unlocks(&self.hello) else { return false };
        self.unlocking = true;
        step.replies.push(login(&method));
        true
    }

    /// Takes an answer that belongs to the beginning.
    pub(super) fn opened(
        &mut self,
        id: u64,
        result: &Value,
        error: Option<&String>,
        step: &mut Step,
    ) -> bool {
        match id {
            INITIALIZE | LOGIN | SESSION if error.is_some() => {
                let gone = error.is_some_and(|it| crucible_agent::is_gone(it));
                step.lost = id == SESSION && self.continues() && gone;
                step.fatal = error.cloned();
            }
            INITIALIZE => {
                self.agent.hears(result);
                self.blind =
                    result["agentCapabilities"]["promptCapabilities"]["image"] != true && !self.agent.sees();
                self.steering = self.agent.steering(result);
                self.hello = result.clone();
                match self.agent.login(result) {
                    Some(method) => step.replies.push(login(&method)),
                    None => self.open(step),
                }
            }
            LOGIN => self.open(step),
            SESSION => {
                self.loading = None;
                if self.ready {
                    // It had fallen silent before.
                    return true;
                }
                self.agent.hears(result);
                let commands = &self.hello["_meta"]["availableCommands"];
                if commands.is_array() {
                    let skills = skills(commands, &*self.agent);
                    step.events.push(ProviderEvent::Skills(skills));
                }
                // Continuing does not name it again.
                self.native = result["sessionId"].as_str().map(str::to_owned).or(self.spec.native.clone());
                if let Some(native) = &self.native {
                    self.agent.opened(native);
                }
                self.changed(result, step);
                self.settle(step);
            }
            _ => {
                let Some((_, wish, value)) = self.setting.take_if(|it| it.0 == id) else { return false };
                match error {
                    Some(error) if !wish.late => step.fatal = Some(error.clone()),
                    Some(error) => log::warn!("{} refuses {value}: {error}", self.agent.name()),
                    None => {
                        self.options.set(wish.option, &value);
                        self.changed(result, step);
                    }
                }
                self.settle(step);
            }
        }
        true
    }

    fn continues(&self) -> bool {
        self.spec.native.is_some() || self.spec.from.is_some()
    }

    /// Opens or continues the session, in the way this version offers.
    fn open(&mut self, step: &mut Step) {
        let abilities = &self.hello["agentCapabilities"];
        let http = abilities["mcpCapabilities"]["http"] == true || self.agent.http();
        let elsewhere = self.agent.appends(&self.hello) && self.spec.from.is_none();
        let servers = servers(&self.spec, http, !elsewhere);
        let mut params = json!({ "cwd": self.spec.workdir, "mcpServers": servers });
        let mut meta = self.agent.session(&self.hello, &self.spec.note);
        let method = match (&self.spec.from, &self.spec.native) {
            (Some(from), _) => {
                params["sessionId"] = from.native.as_str().into();
                match self.agent.fork(&self.hello, &from.at) {
                    Some(place) => {
                        meta = place;
                        Some("session/fork")
                    }
                    None => None,
                }
            }
            (None, None) => Some("session/new"),
            (None, Some(native)) => {
                params["sessionId"] = native.as_str().into();
                if !abilities["sessionCapabilities"]["resume"].is_null() {
                    Some("session/resume")
                } else if abilities["loadSession"] == true {
                    // Repeats the conversation first, which nobody needs.
                    Some("session/load")
                } else {
                    None
                }
            }
        };
        if !meta.is_null() {
            params["_meta"] = meta;
        }
        match method {
            Some(method) => {
                step.replies.push(line(&json!({ "id": SESSION, "method": method, "params": params })));
            }
            None => {
                let name = self.agent.name();
                step.lost = true;
                step.fatal = Some(format!("This version of {name} cannot continue this session"));
            }
        }
    }

    /// The agent offers other settings, or has others now.
    pub(super) fn changed(&mut self, said: &Value, step: &mut Step) {
        self.options.read(said);
        if self.agent.lists_models()
            && let Some(mut models) = self.options.models(self.agent.thinking())
        {
            models.iter_mut().for_each(|it| it.blind = self.blind);
            models.splice(0..0, self.agent.usual());
            step.models = Some(models);
        }
        if self.patience.is_some() {
            self.settle(step);
        }
    }

    /// Makes the next setting, or goes to work once all of them are made.
    pub(super) fn settle(&mut self, step: &mut Step) {
        if self.native.is_none() || self.ready || self.setting.is_some() || step.fatal.is_some() {
            return;
        }
        while let Some(wish) = self.wishes.front() {
            let taken = self.model.as_deref().is_none_or(|it| self.options.now("model") == Some(it));
            if wish.late && !taken {
                self.patience.get_or_insert_with(|| Instant::now() + PATIENCE);
                return;
            }
            self.patience = None;
            let Some(wish) = self.wishes.pop_front() else { break };
            let offered = wish.values.iter().find(|it| self.options.offers(wish.option, it));
            let tries = match wish.lacking {
                Lacking::Try => true,
                Lacking::TryKnown => self.options.find(wish.option).is_some(),
                Lacking::Skip | Lacking::Fail => false,
            };
            let Some(value) = offered.or(wish.values.first().filter(|_| tries)) else {
                if wish.lacking == Lacking::Fail {
                    let name = self.agent.name();
                    step.fatal = Some(format!("This version of {name} does not offer the chosen mode"));
                    return;
                }
                continue;
            };
            if wish.option == "model" {
                self.model = Some(value.clone());
            }
            if !wish.always && self.options.now(wish.option) == Some(value) {
                continue;
            }
            let value = value.clone();
            let (method, mut params) = self.options.change(wish.option, &value, self.native.as_deref());
            let chooses = self.agent.chooses(&self.spec);
            if method == options::MODEL && !chooses.is_null() {
                params["_meta"] = chooses;
            }
            let (id, line) = self.request(method, &params);
            self.setting = Some((id, wish, value));
            step.replies.push(line);
            return;
        }
        self.ready = true;
        let Some(native) = self.native.clone() else { return };
        step.events.push(ProviderEvent::Session { native });
        let early = std::mem::take(&mut self.early);
        if self.interrupted && self.open {
            self.finish(Ended::Stopped, step);
        } else if !early.is_empty() {
            step.replies.push(self.begin(&Prompt::join(early)));
        }
    }
}

/// Crucible's own server and those set up in Crucible, in the form ACP gives them. One over HTTP only goes
/// where the agent said it can reach it. With `tells`, Crucible's own one says where the agent runs.
fn servers(spec: &SessionSpec, http: bool, tells: bool) -> Value {
    let program = |name: &str, command: Value, args: Value, env: &[(String, String)]| {
        let env: Vec<Value> =
            env.iter().map(|(name, value)| json!({ "name": name, "value": value })).collect();
        json!({ "name": name, "command": command, "args": args, "env": env })
    };
    let set_up = spec.servers.iter().filter_map(|it| match &it.url {
        Some(url) => http.then(|| {
            let headers: Vec<Value> =
                it.sent().into_iter().map(|(name, value)| json!({ "name": name, "value": value })).collect();
            json!({ "type": "http", "name": it.name, "url": url, "headers": headers })
        }),
        None => Some(program(&it.name, it.command.as_str().into(), json!(it.args), &it.env)),
    });
    let own = spec.crucible.as_ref().map(|crucible| {
        let note = (tells && !spec.note.is_empty()).then(|| (Crucible::NOTE.to_owned(), spec.note.clone()));
        let env: Vec<(String, String)> = crucible.environment().into_iter().chain(note).collect();
        program(Crucible::NAME, json!(crucible.program), json!(crucible.arguments()), &env)
    });
    set_up.chain(own).filter(|it| !text(&it["name"]).is_empty()).collect()
}
