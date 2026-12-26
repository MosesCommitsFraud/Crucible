//! How a session begins: new or continued, and with its settings.

use crucible_acp::tools::text;
use crucible_agent::process::Step;
use crucible_agent::{Prompt, ProviderEvent};
use crucible_proto::{Mode, Skill, SkillSource};
use serde_json::{Value, json};

use super::{Translator, Want};

/// The id of the first message.
pub const HELLO: u64 = 1;
/// What follows the answer to it.
pub const GREETED: &str = "{\"jsonrpc\":\"2.0\",\"method\":\"initialized\"}\n";
/// That it takes MCP servers for one session.
const SERVERS: &str = "sessionMcp";

pub fn hello(servers: bool) -> String {
    let wanted: &[&str] = if servers { &[SERVERS] } else { &[] };
    let client = json!({ "name": "crucible", "title": "Crucible", "version": env!("CARGO_PKG_VERSION") });
    let params = json!({ "clientInfo": client, "capabilities": { "requestedCapabilities": wanted } });
    format!("{}\n", json!({ "jsonrpc": "2.0", "id": HELLO, "method": "initialize", "params": params }))
}

impl Translator {
    /// Whether it gets servers. One that may only look gets none, as nobody knows what their tools do.
    pub(super) fn brings(&self) -> bool {
        self.spec.mode != Mode::ReadOnly && (self.spec.crucible.is_some() || !self.spec.servers.is_empty())
    }

    /// Takes an answer that belongs to the beginning.
    pub(super) fn opened(&mut self, want: &Want, result: &Value, error: Option<String>, step: &mut Step) {
        let continues = self.spec.native.is_some() || self.spec.from.is_some();
        match want {
            Want::Skills => {
                let skills = skills(result);
                self.skills = skills.iter().map(|it| it.text[1..].to_owned()).collect();
                step.events.push(ProviderEvent::Skills(skills));
                return self.begin_early(step);
            }
            _ if error.is_some() => {
                let gone = error.as_deref().is_some_and(crucible_agent::is_gone);
                step.lost = matches!(want, Want::Open) && continues && gone;
                return step.fatal = error;
            }
            Want::Hello => self.greeted(result, step),
            Want::Open => {
                if result["session"]["sessionId"] != *self.native {
                    step.fatal = Some("Muse Code opened another session".into());
                } else if result["history"]["noneReason"] == "projectionUnavailable" {
                    step.lost = continues;
                    step.fatal = Some("Muse Code cannot say any more what happens in this session".into());
                } else {
                    let model = self.spec.model.clone().filter(|it| result["session"]["modelId"] != **it);
                    self.settle(model, step);
                }
            }
            Want::Setting => self.settings -= 1,
            _ => {}
        }
        if self.settings == 0 && matches!(want, Want::Open | Want::Setting) && step.fatal.is_none() {
            self.go(step);
        }
    }

    fn greeted(&mut self, result: &Value, step: &mut Step) {
        if result["schema"]["version"] != 1 {
            step.fatal = Some("Muse Code speaks another version of its protocol than Crucible".into());
            return;
        }
        let granted = result["grantedCapabilities"].as_array().is_some_and(|it| it.contains(&SERVERS.into()));
        if self.brings() && !granted {
            step.fatal = Some("This version of Muse Code is too old for Crucible".into());
            return;
        }
        let mut params = json!({ "permissionProfile": profile(self.spec.mode) });
        if self.brings() {
            params["config"] = json!({ "mcpServers": crate::servers(&self.spec) });
        }
        let method = if self.spec.native.is_some() {
            params["excludeItems"] = true.into();
            "session/resume"
        } else {
            params["workspaceRoot"] = json!(self.spec.workdir);
            params["providerId"] = "meta".into();
            params["approvalMode"] = approvals(self.spec.mode).into();
            if let Some(model) = &self.spec.model {
                params["modelId"] = model.as_str().into();
            }
            "session/start"
        };
        step.replies.push(GREETED.to_owned());
        let line = self.ask(Want::Open, method, params);
        step.replies.push(line);
    }

    /// A session that is continued has the settings from before.
    fn settle(&mut self, model: Option<String>, step: &mut Step) {
        if self.spec.native.is_none() {
            return;
        }
        let mode = json!({ "mode": approvals(self.spec.mode) });
        step.replies.push(self.ask(Want::Setting, "session/setApprovalMode", mode));
        self.settings = 1;
        if let Some(model) = model {
            let model = json!({ "model": { "modelId": model, "providerId": "meta" } });
            step.replies.push(self.ask(Want::Setting, "session/setModel", model));
            self.settings += 1;
        }
    }

    fn go(&mut self, step: &mut Step) {
        step.events.push(ProviderEvent::Session { native: self.native.clone() });
        let line = self.ask(Want::Skills, "skill/list", json!({ "commandId": "" }));
        step.replies.push(line);
    }

    /// Only with the skills can it be told whether the first message begins with one.
    fn begin_early(&mut self, step: &mut Step) {
        self.ready = true;
        let early = std::mem::take(&mut self.early);
        if early.is_empty() {
            return;
        }
        let lines = self.submit(Prompt::join(early));
        if self.interrupted {
            // It was stopped before it began, so nothing is sent.
            self.finish(crucible_agent::Ended::Stopped, step);
        } else {
            step.replies.extend(lines);
        }
    }
}

fn approvals(mode: Mode) -> &'static str {
    if mode == Mode::Full { "allowAll" } else { "promptUnmatched" }
}

fn profile(mode: Mode) -> &'static str {
    match mode {
        Mode::Full => ":unrestricted",
        Mode::Automatic => ":auto-review",
        _ => ":ask-me",
    }
}

fn skills(result: &Value) -> Vec<Skill> {
    let skills = result["skills"].as_array().into_iter().flatten().filter_map(|it| {
        let selector = it["selector"].as_str().filter(|it| !it.is_empty())?;
        let name = text(&it["displayName"]);
        Some(Skill {
            name: if name.is_empty() { selector } else { name }.into(),
            detail: text(&it["description"]).into(),
            text: format!("/{selector}"),
            switched_off: false,
            source: Some(SkillSource::Other),
        })
    });
    skills.collect()
}
